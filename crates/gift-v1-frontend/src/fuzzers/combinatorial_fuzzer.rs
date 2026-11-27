// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic Grammar-Guided `.gift` Source Text Combinatorial Program
//! Generator, 6-Stage Single-Spine 3-Way Oracle Harness, and Live
//! `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Batch
//! Differential Oracle.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing `gift-v1-frontend` modules (`spine_driver`, `vm_full_compiler`,
//!   `parse`, `check_program`)
//! - Strictly deterministic `SplitMix64` PRNG
//! - Deterministic `BTreeMap`/`BTreeSet` collections only (zero `HashMap`/`HashSet`)
//! - Zero `gen` keyword usage (Rust 2024 compliant)
//! - End-to-end 3-way oracle over REAL `.gift` source text through the unified 6-stage spine:
//!   1. `crate::spine_driver::spine_check_source` (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2)
//!   2. `crate::spine_driver::spine_build_source` (Stage 6A: `#![forbid(unsafe_code)]` Rust-0)
//!   3. `crate::spine_driver::spine_run_source` (Stage 6B: full-feature `gift-vm` vs exact `i128` oracle)
//! - Live batch differential oracle compiling N generated multi-feature modules in a single
//!   `rustc --edition 2024 -C opt-level=3 -D warnings` invocation and checking 100% bit-exact
//!   parity against `gift-vm`.

use crate::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use crate::vm_full_compiler::VmVal;
use crate::{Program, check_program, parse};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-local monotonic counter to guarantee collision-free temp directories
/// when multiple live `rustc` differential batches execute concurrently.
static LIVE_DIFF_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Deterministic SplitMix64 PRNG
// ============================================================================

/// Deterministic 64-bit `SplitMix64` pseudo-random number generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Construct a new deterministic `SplitMix64` seeded with `seed`.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advance the PRNG state and return the next uniformly distributed `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Return a deterministic integer in `[lo, hi]` (inclusive).
    pub fn range_i128(&mut self, lo: i128, hi: i128) -> i128 {
        debug_assert!(lo <= hi);
        let span = (hi - lo) as u128 + 1;
        let offset = (self.next_u64() as u128) % span;
        lo + (offset as i128)
    }

    /// Return a deterministic index in `0..upper`.
    pub fn next_usize(&mut self, upper: usize) -> usize {
        debug_assert!(upper > 0);
        (self.next_u64() as usize) % upper
    }

    /// Pick a deterministic element from a non-empty slice.
    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let idx = self.next_usize(items.len());
        &items[idx]
    }
}

// ============================================================================
// Public Combinatorial Corpus, Oracle & Live Differential Types
// ============================================================================

/// All 10 grammar-guided valid and invalid `.gift` fuzzing categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FuzzCaseKind {
    ValidArithBranch,
    ValidLoopVarSum,
    ValidRecordMatch,
    ValidDesignVault,
    InvalidAtAttribute,
    InvalidTypeMismatch,
    InvalidNonExhaustiveMatch,
    InvalidPureEffectViolation,
    InvalidUnknownField,
    InvalidMalformedSyntax,
}

impl FuzzCaseKind {
    /// Canonical ordered list of all 10 `FuzzCaseKind` categories.
    pub const ALL: [FuzzCaseKind; 10] = [
        Self::ValidArithBranch,
        Self::ValidLoopVarSum,
        Self::ValidRecordMatch,
        Self::ValidDesignVault,
        Self::InvalidAtAttribute,
        Self::InvalidTypeMismatch,
        Self::InvalidNonExhaustiveMatch,
        Self::InvalidPureEffectViolation,
        Self::InvalidUnknownField,
        Self::InvalidMalformedSyntax,
    ];

    /// Whether programs of this category are expected to pass parsing, checking,
    /// Rust-0 codegen, and VM execution.
    pub const fn expect_valid(self) -> bool {
        matches!(
            self,
            Self::ValidArithBranch
                | Self::ValidLoopVarSum
                | Self::ValidRecordMatch
                | Self::ValidDesignVault
        )
    }
}

/// A single deterministically generated `.gift` test program and its oracle expectations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedGiftCase {
    pub seed: u64,
    pub kind: FuzzCaseKind,
    pub expect_valid: bool,
    pub source: String,
    pub expected_entry: String,
    pub expected_int_result: Option<i128>,
}

/// Aggregate result of running the 3-way combinatorial oracle over a generated corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FuzzOracleReport {
    pub total_cases: usize,
    pub valid_passed: usize,
    pub invalid_rejected_with_diag: usize,
    pub panics_caught: usize,
    pub failures: Vec<String>,
}

/// Aggregate result of compiling a batch of generated multi-feature `.gift` programs
/// through a single live `rustc --edition 2024 -C opt-level=3 -D warnings` invocation
/// and comparing native execution against `gift-vm`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRustcDiffReport {
    pub cases_compiled: usize,
    pub bit_exact_matches: usize,
    pub rustc_warnings_or_errors: Vec<String>,
    pub parity_mismatches: Vec<String>,
}

// ============================================================================
// Identifier Pools (Guaranteed Keyword-Free & Rust-2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "alpha", "beta", "gamma", "delta", "ledger", "quota", "margin", "tally", "vault", "epoch",
    "nonce", "flux",
];

const UPPER_STEMS: [&str; 12] = [
    "Ledger", "Vault", "Escrow", "Order", "Clearing", "Custody", "Coupon", "Batch", "Pocket",
    "Relay", "Ticket", "Journal",
];

const VARIANT_STEMS: [&str; 8] = [
    "Credit", "Debit", "Fee", "Rebate", "Settle", "Hold", "Sweep", "Mint",
];

const EFFECT_STEMS: [&str; 6] = ["AuditIo", "NetRpc", "DiskLog", "ClockSys", "DbStore", "KeyHsm"];

const AT_ATTR_STEMS: [&str; 6] = ["derive", "inline", "test", "dst", "cap", "cold"];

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

fn eval_cmp(cmp_idx: usize, lhs: i128, rhs: i128) -> (&'static str, bool) {
    match cmp_idx % 6 {
        0 => ("==", lhs == rhs),
        1 => ("!=", lhs != rhs),
        2 => ("<", lhs < rhs),
        3 => ("<=", lhs <= rhs),
        4 => (">", lhs > rhs),
        _ => (">=", lhs >= rhs),
    }
}

// ============================================================================
// Combinatorial `.gift` Program Generators
// ============================================================================

/// Generates a rich multi-feature `.gift` program combining in a single file:
/// - Nominal `Enum` (3 or 4 variants, all constructed to keep `-D warnings` clean)
/// - Nominal `Record` holding both `Int` fields and the `Enum` field
/// - Exhaustive `match` helper `fn` over the `Enum`
/// - Variant-classifier helper `fn` with chained `if` / `else if` / `else`
/// - Record-evaluator helper `fn` combining field projection, comparison branch, and `match` call
/// - Accumulator helper `fn` combining `var`, `for` loop, record construction, and helper calls
/// - Entry `main() -> Int` combining loop accumulation, closing record evaluation, and checked math
fn generate_valid_multifeature_program(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "Rec");
    let enum_name = fresh_upper(rng, &mut used, "Kind");
    let f1 = fresh_lower(rng, &mut used, "gross");
    let f2 = fresh_lower(rng, &mut used, "basis");
    let f3 = fresh_lower(rng, &mut used, "state");

    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let eval_fn = fresh_lower(rng, &mut used, "eval");
    let acc_fn = fresh_lower(rng, &mut used, "accum");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "b");
    let rec_p = fresh_lower(rng, &mut used, "entry");
    let adj_v = fresh_lower(rng, &mut used, "adj");
    let mult_v = fresh_lower(rng, &mut used, "scored");

    let seed_p = fresh_lower(rng, &mut used, "base");
    let step_p = fresh_lower(rng, &mut used, "step");
    let rounds_p = fresh_lower(rng, &mut used, "rounds");
    let total_v = fresh_lower(rng, &mut used, "total");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let delta_v = fresh_lower(rng, &mut used, "delta");
    let g_v = fresh_lower(rng, &mut used, "g");
    let h_delta_v = fresh_lower(rng, &mut used, "hd");
    let h_v = fresh_lower(rng, &mut used, "h");
    let entry_v = fresh_lower(rng, &mut used, "item");

    let batch_v = fresh_lower(rng, &mut used, "batch");
    let closing_v = fresh_lower(rng, &mut used, "closing");
    let tail_v = fresh_lower(rng, &mut used, "tail");

    let variant_count = 3 + rng.next_usize(2); // 3 or 4 variants
    let mut variants = Vec::with_capacity(variant_count);
    let offset = rng.next_usize(VARIANT_STEMS.len());
    for idx in 0..variant_count {
        let stem = VARIANT_STEMS[(idx + offset) % VARIANT_STEMS.len()];
        variants.push(format!("{stem}{idx}"));
    }

    let weights: Vec<i128> = (0..variant_count)
        .map(|_| rng.range_i128(2, 11))
        .collect();
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_cmp(cmp_idx, 0, 0);
    let bonus = rng.range_i128(1, 25);

    let init_acc = rng.range_i128(0, 40);
    let base_gross = rng.range_i128(10, 80);
    let step_inc = rng.range_i128(2, 18);
    let h_scale = rng.range_i128(1, 9);
    let rounds = rng.range_i128(2, 6);

    let close_f1 = rng.range_i128(15, 90);
    let close_f2 = rng.range_i128(5, 60);
    let close_variant_idx = rng.next_usize(variant_count);
    let tail_is_add = rng.next_usize(2) == 0;
    let tail_op = if tail_is_add { "+?" } else { "-?" };

    let eval_record = |v1: i128, v2: i128, v_idx: usize| -> i128 {
        let (_, cond) = eval_cmp(cmp_idx, v1, v2);
        let adj = if cond { v1 + v2 } else { v1 - v2 };
        let w = weights[v_idx];
        let scored = match v_idx % 3 {
            0 => adj + w,
            1 => adj * w,
            _ => adj - w,
        };
        scored + bonus
    };

    let classify_oracle = |i: i128| -> usize {
        if i == 0 {
            0
        } else if i == 1 {
            1
        } else if variant_count == 4 && i == 2 {
            2
        } else {
            variant_count - 1
        }
    };

    let mut total = init_acc;
    for i in 0..rounds {
        let g = base_gross + i * step_inc;
        let h = step_inc + i * h_scale;
        let v_idx = classify_oracle(i);
        total += eval_record(g, h, v_idx);
    }
    let closing_score = eval_record(close_f1, close_f2, close_variant_idx);
    let expected = if tail_is_add {
        total + closing_score
    } else {
        total - closing_score
    };

    let mut arms = String::new();
    for (idx, vname) in variants.iter().enumerate() {
        let w = weights[idx];
        let arm_expr = match idx % 3 {
            0 => format!("{base_p} +? {w}"),
            1 => format!("{base_p} *? {w}"),
            _ => format!("{base_p} -? {w}"),
        };
        let _ = writeln!(arms, "        {enum_name}.{vname} => {arm_expr},");
    }

    let classify_body = if variant_count == 3 {
        format!(
            "    if {idx_p} == 0 {{\n\
             \x20       {enum_name}.{v0}\n\
             \x20   }} else if {idx_p} == 1 {{\n\
             \x20       {enum_name}.{v1}\n\
             \x20   }} else {{\n\
             \x20       {enum_name}.{v2}\n\
             \x20   }}",
            v0 = variants[0],
            v1 = variants[1],
            v2 = variants[2]
        )
    } else {
        format!(
            "    if {idx_p} == 0 {{\n\
             \x20       {enum_name}.{v0}\n\
             \x20   }} else if {idx_p} == 1 {{\n\
             \x20       {enum_name}.{v1}\n\
             \x20   }} else if {idx_p} == 2 {{\n\
             \x20       {enum_name}.{v2}\n\
             \x20   }} else {{\n\
             \x20       {enum_name}.{v3}\n\
             \x20   }}",
            v0 = variants[0],
            v1 = variants[1],
            v2 = variants[2],
            v3 = variants[3]
        )
    };

    let variant_list = variants.join(" | ");
    let close_variant = &variants[close_variant_idx];

    let source = format!(
        "type {enum_name} = {variant_list};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {classify_fn}({idx_p}: Int) -> {enum_name} {{\n\
         {classify_body}\n\
         }}\n\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn {eval_fn}({rec_p}: {rec_name}) -> Int {{\n\
         \x20   let {adj_v} = if {rec_p}.{f1} {cmp_op} {rec_p}.{f2} {{\n\
         \x20       {rec_p}.{f1} +? {rec_p}.{f2}\n\
         \x20   }} else {{\n\
         \x20       {rec_p}.{f1} -? {rec_p}.{f2}\n\
         \x20   }};\n\
         \x20   let {mult_v} = {score_fn}({rec_p}.{f3}, {adj_v});\n\
         \x20   {mult_v} +? {bonus}\n\
         }}\n\n\
         fn {acc_fn}({seed_p}: Int, {step_p}: Int, {rounds_p}: Int) -> Int {{\n\
         \x20   var {total_v}: Int = {init_acc};\n\
         \x20   for {loop_i} in 0..{rounds_p} {{\n\
         \x20       let {delta_v} = {loop_i} *? {step_p};\n\
         \x20       let {g_v} = {seed_p} +? {delta_v};\n\
         \x20       let {h_delta_v} = {loop_i} *? {h_scale};\n\
         \x20       let {h_v} = {step_p} +? {h_delta_v};\n\
         \x20       let {entry_v} = {rec_name} {{ {f1}: {g_v}, {f2}: {h_v}, {f3}: {classify_fn}({loop_i}) }};\n\
         \x20       {total_v} = {total_v} +? {eval_fn}({entry_v});\n\
         \x20   }}\n\
         \x20   return {total_v};\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {batch_v} = {acc_fn}({base_gross}, {step_inc}, {rounds});\n\
         \x20   let {closing_v} = {rec_name} {{ {f1}: {close_f1}, {f2}: {close_f2}, {f3}: {enum_name}.{close_variant} }};\n\
         \x20   let {tail_v} = {eval_fn}({closing_v});\n\
         \x20   {batch_v} {tail_op} {tail_v}\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidRecordMatch,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_arith_branch(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let helper = fresh_lower(rng, &mut used, "calc");
    let p1 = fresh_lower(rng, &mut used, "p");
    let p2 = fresh_lower(rng, &mut used, "q");
    let tmp = fresh_lower(rng, &mut used, "t");
    let v1 = fresh_lower(rng, &mut used, "lhs");
    let v2 = fresh_lower(rng, &mut used, "rhs");
    let v3 = fresh_lower(rng, &mut used, "res");

    let a = rng.range_i128(5, 60);
    let b = rng.range_i128(1, 40);
    let c = rng.range_i128(30, 95);
    let d = rng.range_i128(1, 25);
    let mult = rng.range_i128(2, 7);
    let e = rng.range_i128(1, 30);
    let f = rng.range_i128(1, 30);
    let tail_adj = rng.range_i128(1, 20);
    let tail_is_add = rng.next_usize(2) == 0;
    let use_loop_combo = rng.next_usize(2) == 1;

    let lhs_val = a + b;
    let rhs_val = c - d;
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cond_holds) = eval_cmp(cmp_idx, lhs_val, rhs_val);
    let tail_op = if tail_is_add { "+?" } else { "-?" };

    if use_loop_combo {
        let acc = fresh_lower(rng, &mut used, "acc");
        let idx = fresh_lower(rng, &mut used, "i");
        let cur = fresh_lower(rng, &mut used, "cur");
        let rounds = rng.range_i128(2, 6);

        let mut acc_val = if cond_holds {
            lhs_val * mult + e
        } else {
            rhs_val * mult + f
        };
        for i in 0..rounds {
            let cur_val = lhs_val + i;
            let (_, iter_cond) = eval_cmp(cmp_idx, cur_val, rhs_val);
            if iter_cond {
                acc_val += cur_val * mult + e;
            } else {
                acc_val += rhs_val * mult + f;
            }
        }
        let expected = if tail_is_add {
            acc_val + tail_adj
        } else {
            acc_val - tail_adj
        };

        let source = format!(
            "fn {helper}({p1}: Int, {p2}: Int) -> Int {{\n\
             \x20   let {tmp} = {p1} *? {mult};\n\
             \x20   {tmp} +? {p2}\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   let {v1} = {a} +? {b};\n\
             \x20   let {v2} = {c} -? {d};\n\
             \x20   var {acc}: Int = if {v1} {cmp_op} {v2} {{\n\
             \x20       {helper}({v1}, {e})\n\
             \x20   }} else {{\n\
             \x20       {helper}({v2}, {f})\n\
             \x20   }};\n\
             \x20   for {idx} in 0..{rounds} {{\n\
             \x20       let {cur} = {v1} +? {idx};\n\
             \x20       let {v3} = if {cur} {cmp_op} {v2} {{\n\
             \x20           {helper}({cur}, {e})\n\
             \x20       }} else {{\n\
             \x20           {helper}({v2}, {f})\n\
             \x20       }};\n\
             \x20       {acc} = {acc} +? {v3};\n\
             \x20   }}\n\
             \x20   {acc} {tail_op} {tail_adj}\n\
             }}\n"
        );

        return GeneratedGiftCase {
            seed,
            kind: FuzzCaseKind::ValidArithBranch,
            expect_valid: true,
            source,
            expected_entry: "main".to_string(),
            expected_int_result: Some(expected),
        };
    }

    let branch_val = if cond_holds {
        lhs_val * mult + e
    } else {
        rhs_val * mult + f
    };
    let expected = if tail_is_add {
        branch_val + tail_adj
    } else {
        branch_val - tail_adj
    };

    let source = format!(
        "fn {helper}({p1}: Int, {p2}: Int) -> Int {{\n\
         \x20   let {tmp} = {p1} *? {mult};\n\
         \x20   {tmp} +? {p2}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {v1} = {a} +? {b};\n\
         \x20   let {v2} = {c} -? {d};\n\
         \x20   let {v3} = if {v1} {cmp_op} {v2} {{\n\
         \x20       {helper}({v1}, {e})\n\
         \x20   }} else {{\n\
         \x20       {helper}({v2}, {f})\n\
         \x20   }};\n\
         \x20   {v3} {tail_op} {tail_adj}\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidArithBranch,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_loop_var_sum(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let acc = fresh_lower(rng, &mut used, "acc");
    let idx = fresh_lower(rng, &mut used, "idx");
    let step = fresh_lower(rng, &mut used, "step");

    let init = rng.range_i128(0, 50);
    let start = rng.range_i128(0, 5);
    let trip_count = rng.range_i128(1, 10);
    let end = start + trip_count;
    let scale = rng.range_i128(1, 6);
    let bias = rng.range_i128(0, 9);
    let use_record_combo = rng.next_usize(2) == 1;

    if use_record_combo {
        let rec_name = fresh_upper(rng, &mut used, "Pair");
        let f1 = fresh_lower(rng, &mut used, "lo");
        let f2 = fresh_lower(rng, &mut used, "hi");
        let combine_fn = fresh_lower(rng, &mut used, "fold");
        let rec_p = fresh_lower(rng, &mut used, "p");
        let item_v = fresh_lower(rng, &mut used, "item");

        let mut expected = init;
        for i in start..end {
            let s = i * scale;
            expected += s + bias + (i + bias);
        }

        let source = format!(
            "type {rec_name} = {{ {f1}: Int, {f2}: Int }};\n\n\
             fn {combine_fn}({rec_p}: {rec_name}) -> Int {{\n\
             \x20   {rec_p}.{f1} +? {rec_p}.{f2}\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   var {acc}: Int = {init};\n\
             \x20   for {idx} in {start}..{end} {{\n\
             \x20       let {step} = {idx} *? {scale};\n\
             \x20       let {item_v} = {rec_name} {{ {f1}: {step} +? {bias}, {f2}: {idx} +? {bias} }};\n\
             \x20       {acc} = {acc} +? {combine_fn}({item_v});\n\
             \x20   }}\n\
             \x20   return {acc};\n\
             }}\n"
        );

        return GeneratedGiftCase {
            seed,
            kind: FuzzCaseKind::ValidLoopVarSum,
            expect_valid: true,
            source,
            expected_entry: "main".to_string(),
            expected_int_result: Some(expected),
        };
    }

    let mut expected = init;
    for i in start..end {
        expected += i * scale + bias;
    }

    let source = format!(
        "fn main() -> Int {{\n\
         \x20   var {acc}: Int = {init};\n\
         \x20   for {idx} in {start}..{end} {{\n\
         \x20       let {step} = {idx} *? {scale};\n\
         \x20       {acc} = {acc} +? {step} +? {bias};\n\
         \x20   }}\n\
         \x20   return {acc};\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidLoopVarSum,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_record_match(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    generate_valid_multifeature_program(seed, rng)
}

fn generate_valid_design_vault(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let mod_leaf = fresh_lower(rng, &mut used, "mod");
    let spec_name = fresh_lower(rng, &mut used, "law");
    let design_name = fresh_upper(rng, &mut used, "Vault");
    let s1 = fresh_lower(rng, &mut used, "hot");
    let s2 = fresh_lower(rng, &mut used, "cold");
    let cmd_name = fresh_upper(rng, &mut used, "Move");
    let amt_param = fresh_lower(rng, &mut used, "amt");
    let helper_fn = fresh_lower(rng, &mut used, "transfer_sum");
    let p_a = fresh_lower(rng, &mut used, "src");
    let p_b = fresh_lower(rng, &mut used, "dst");
    let p_d = fresh_lower(rng, &mut used, "delta");
    let a_var = fresh_lower(rng, &mut used, "a");
    let b_var = fresh_lower(rng, &mut used, "b");

    let init1 = rng.range_i128(100, 900);
    let init2 = rng.range_i128(100, 900);
    let delta = rng.range_i128(1, 90);
    let expected = init1 + init2;

    // Guard `{s1} >= {amt_param}` satisfies Stage 5 Wall 2 non-negativity + conservation VCGen.
    let source = format!(
        "module app.{mod_leaf};\n\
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
         fn {helper_fn}({p_a}: Int, {p_b}: Int, {p_d}: Int) -> Int {{\n\
         \x20   let {a_var} = {p_a} -? {p_d};\n\
         \x20   let {b_var} = {p_b} +? {p_d};\n\
         \x20   {a_var} +? {b_var}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {helper_fn}({init1}, {init2}, {delta})\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidDesignVault,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_invalid_at_attribute(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let attr = *rng.choose(&AT_ATTR_STEMS);
    let arg = fresh_upper(rng, &mut used, "Tag");
    let val = rng.range_i128(1, 500);

    let source = if rng.next_usize(2) == 0 {
        format!("@{attr}({arg})\nfn main() -> Int {{ {val} }}\n")
    } else {
        format!("@{attr}\nfn main() -> Int {{ {val} +? 1 }}\n")
    };

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidAtAttribute,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_type_mismatch(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let v = fresh_lower(rng, &mut used, "x");
    let n1 = rng.range_i128(1, 50);
    let n2 = rng.range_i128(1, 50);

    let source = match rng.next_usize(4) {
        0 => format!(
            "fn main() -> Int {{\n\
             \x20   let {v} = {n1};\n\
             \x20   if {v} {{ {n1} }} else {{ {n2} }}\n\
             }}\n"
        ),
        1 => format!(
            "fn main() -> Int {{\n\
             \x20   let {v}: Int = true;\n\
             \x20   {v}\n\
             }}\n"
        ),
        2 => format!(
            "fn main() -> Int {{\n\
             \x20   let {v} = false;\n\
             \x20   {v} +? {n1}\n\
             }}\n"
        ),
        _ => format!(
            "fn main() -> Int {{\n\
             \x20   let {v} = {n1} == {n2};\n\
             \x20   {v}\n\
             }}\n"
        ),
    };

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidTypeMismatch,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_non_exhaustive_match(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Mode");
    let fn_name = fresh_lower(rng, &mut used, "eval");
    let k = fresh_lower(rng, &mut used, "k");
    let a = rng.range_i128(1, 30);
    let b = rng.range_i128(1, 30);

    let v0 = format!("{}0", VARIANT_STEMS[rng.next_usize(VARIANT_STEMS.len())]);
    let v1 = format!("{}1", VARIANT_STEMS[rng.next_usize(VARIANT_STEMS.len())]);
    let v2 = format!("{}2", VARIANT_STEMS[rng.next_usize(VARIANT_STEMS.len())]);

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\n\
         fn {fn_name}({k}: {enum_name}) -> Int {{\n\
         \x20   match {k} {{\n\
         \x20       {enum_name}.{v0} => {a},\n\
         \x20       {enum_name}.{v1} => {b},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}({enum_name}.{v0})\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidNonExhaustiveMatch,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_pure_effect_violation(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let eff_stem = *rng.choose(&EFFECT_STEMS);
    let eff_name = format!("{eff_stem}{}", rng.next_u64() % 1000);
    let op_name = fresh_lower(rng, &mut used, "emit");
    let helper = fresh_lower(rng, &mut used, "impure");
    let p = fresh_lower(rng, &mut used, "x");
    let v = rng.range_i128(1, 100);

    let source = if rng.next_usize(2) == 0 {
        format!(
            "effect {eff_name};\n\n\
             fn {helper}({p}: Int) -> Int with {eff_name} {{\n\
             \x20   {eff_name}.{op_name}({p})\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {helper}({v})\n\
             }}\n"
        )
    } else {
        format!(
            "effect {eff_name};\n\n\
             fn main() -> Int {{\n\
             \x20   {eff_name}.{op_name}({v})\n\
             }}\n"
        )
    };

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidPureEffectViolation,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_unknown_field(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "Rec");
    let f1 = fresh_lower(rng, &mut used, "bal");
    let f2 = fresh_lower(rng, &mut used, "lim");
    let bogus = fresh_lower(rng, &mut used, "ghost");
    let fn_name = fresh_lower(rng, &mut used, "read");
    let p = fresh_lower(rng, &mut used, "r");
    let v = rng.range_i128(1, 100);

    let source = if rng.next_usize(2) == 0 {
        format!(
            "type {rec_name} = {{ {f1}: Int, {f2}: Int }};\n\n\
             fn {fn_name}({p}: {rec_name}) -> Int {{\n\
             \x20   {p}.{bogus}\n\
             }}\n\n\
             fn main() -> Int {{ {v} }}\n"
        )
    } else {
        format!(
            "type {rec_name} = {{ {f1}: Int, {f2}: Int }};\n\n\
             fn {fn_name}({p}: Int) -> {rec_name} {{\n\
             \x20   {rec_name} {{ {f1}: {p}, {bogus}: {p} }}\n\
             }}\n\n\
             fn main() -> Int {{ {v} }}\n"
        )
    };

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidUnknownField,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_malformed_syntax(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let v = fresh_lower(rng, &mut used, "x");
    let a = rng.range_i128(1, 50);
    let b = rng.range_i128(1, 50);

    let source = match rng.next_usize(6) {
        0 => format!("fn main() -> Int {{ let {v} = {a} +? {b}; {v}\n"),
        1 => format!("let {v} = {a};\n"),
        2 => format!("fn main() Int {{ {a} +? {b} }}\n"),
        3 => format!("fn main() -> Int {{ let {v} = \"unterminated_{a}; {b} }}\n"),
        4 => format!("/* unclosed block comment {a} fn main() -> Int {{ {b} }}\n"),
        _ => format!("fn main() -> Int {{ let {v} = {a} let y = {b}; {v} +? y }}\n"),
    };

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidMalformedSyntax,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

/// Deterministically generate `count` diverse real `.gift` programs spanning
/// all 10 `FuzzCaseKind` categories.
pub fn generate_combinatorial_corpus(base_seed: u64, count: usize) -> Vec<GeneratedGiftCase> {
    let mut master_rng = SplitMix64::new(base_seed);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let kind = FuzzCaseKind::ALL[idx % FuzzCaseKind::ALL.len()];

        let item = match kind {
            FuzzCaseKind::ValidArithBranch => generate_valid_arith_branch(case_seed, &mut case_rng),
            FuzzCaseKind::ValidLoopVarSum => generate_valid_loop_var_sum(case_seed, &mut case_rng),
            FuzzCaseKind::ValidRecordMatch => generate_valid_record_match(case_seed, &mut case_rng),
            FuzzCaseKind::ValidDesignVault => generate_valid_design_vault(case_seed, &mut case_rng),
            FuzzCaseKind::InvalidAtAttribute => {
                generate_invalid_at_attribute(case_seed, &mut case_rng)
            }
            FuzzCaseKind::InvalidTypeMismatch => {
                generate_invalid_type_mismatch(case_seed, &mut case_rng)
            }
            FuzzCaseKind::InvalidNonExhaustiveMatch => {
                generate_invalid_non_exhaustive_match(case_seed, &mut case_rng)
            }
            FuzzCaseKind::InvalidPureEffectViolation => {
                generate_invalid_pure_effect_violation(case_seed, &mut case_rng)
            }
            FuzzCaseKind::InvalidUnknownField => {
                generate_invalid_unknown_field(case_seed, &mut case_rng)
            }
            FuzzCaseKind::InvalidMalformedSyntax => {
                generate_invalid_malformed_syntax(case_seed, &mut case_rng)
            }
        };
        corpus.push(item);
    }

    corpus
}

// ============================================================================
// Ergonomic Surface Syntax Combinatorial Generators
// (`|>`, `|x|`, `A | B` or-patterns, `.Variant`, `{ ..base, field: val }`)
// ============================================================================

fn generate_valid_ergonomic_pipe_closure(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let double_fn = fresh_lower(rng, &mut used, "dbl");
    let add_fn = fresh_lower(rng, &mut used, "add");
    let sub_fn = fresh_lower(rng, &mut used, "sub");
    let px1 = fresh_lower(rng, &mut used, "x");
    let px2 = fresh_lower(rng, &mut used, "x");
    let py2 = fresh_lower(rng, &mut used, "y");
    let px3 = fresh_lower(rng, &mut used, "x");
    let py3 = fresh_lower(rng, &mut used, "y");
    let v_start = fresh_lower(rng, &mut used, "start");
    let v_pipe1 = fresh_lower(rng, &mut used, "stage");
    let v_pipe2 = fresh_lower(rng, &mut used, "adj");
    let c1 = fresh_lower(rng, &mut used, "c");
    let c2 = fresh_lower(rng, &mut used, "c");

    let a = rng.range_i128(5, 45);
    let b = rng.range_i128(2, 25);
    let m = rng.range_i128(2, 6);
    let k = rng.range_i128(3, 30);
    let d = rng.range_i128(1, 20);
    let threshold = rng.range_i128(20, 120);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_cmp(cmp_idx, 0, 0);

    let start_val = a + b;
    let pipe1_val = ((start_val * 2) * m + k) + d;
    let (_, cond) = eval_cmp(cmp_idx, pipe1_val, threshold);
    let pipe2_val = if cond { pipe1_val - d } else { pipe1_val + d };
    let expected = pipe2_val * 2;

    let source = format!(
        "fn {double_fn}({px1}: Int) -> Int {{\n\
         \x20   {px1} *? 2\n\
         }}\n\n\
         fn {add_fn}({px2}: Int, {py2}: Int) -> Int {{\n\
         \x20   {px2} +? {py2}\n\
         }}\n\n\
         fn {sub_fn}({px3}: Int, {py3}: Int) -> Int {{\n\
         \x20   {px3} -? {py3}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {v_start} = {a} +? {b};\n\
         \x20   let {v_pipe1} = {v_start}\n\
         \x20       |> {double_fn}\n\
         \x20       |> |{c1}| {c1} *? {m}\n\
         \x20       |> {add_fn}({k})\n\
         \x20       |> |{c2}| {c2} +? {d};\n\
         \x20   let {v_pipe2} = if {v_pipe1} {cmp_op} {threshold} {{\n\
         \x20       {v_pipe1} |> {sub_fn}({d})\n\
         \x20   }} else {{\n\
         \x20       {v_pipe1} |> {add_fn}({d})\n\
         \x20   }};\n\
         \x20   {v_pipe2} |> {double_fn}\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidArithBranch,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_ergonomic_or_dot_match(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Mode");
    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "base");
    let k0 = fresh_lower(rng, &mut used, "k");
    let k1 = fresh_lower(rng, &mut used, "k");
    let k2 = fresh_lower(rng, &mut used, "k");
    let s0 = fresh_lower(rng, &mut used, "s");
    let s1 = fresh_lower(rng, &mut used, "s");
    let s2 = fresh_lower(rng, &mut used, "s");
    let s3 = fresh_lower(rng, &mut used, "s");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);
    let v3 = format!("{}3", VARIANT_STEMS[(offset + 3) % VARIANT_STEMS.len()]);

    let w01 = rng.range_i128(3, 25);
    let w2 = rng.range_i128(2, 8);
    let w3 = rng.range_i128(1, 20);
    let pick1 = rng.range_i128(0, 3);
    let pick2 = rng.range_i128(0, 3);
    let b0 = rng.range_i128(10, 60);
    let b1 = rng.range_i128(10, 60);
    let b2 = rng.range_i128(10, 60);
    let b3 = rng.range_i128(10, 60);

    let classify_oracle = |i: i128| -> usize {
        if i == 0 {
            0
        } else if i == 1 {
            1
        } else if i == 2 {
            2
        } else {
            3
        }
    };
    let score_oracle = |v_idx: usize, base: i128| -> i128 {
        if v_idx == 0 || v_idx == 1 {
            base + w01
        } else if v_idx == 2 {
            base * w2
        } else {
            base - w3
        }
    };

    let expected = score_oracle(0, b0)
        + score_oracle(classify_oracle(pick1), b1)
        + score_oracle(classify_oracle(pick2), b2)
        + score_oracle(3, b3);

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2} | {v3};\n\n\
         fn {classify_fn}({idx_p}: Int) -> {enum_name} {{\n\
         \x20   if {idx_p} == 0 {{\n\
         \x20       .{v0}\n\
         \x20   }} else if {idx_p} == 1 {{\n\
         \x20       .{v1}\n\
         \x20   }} else if {idx_p} == 2 {{\n\
         \x20       .{v2}\n\
         \x20   }} else {{\n\
         \x20       .{v3}\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         \x20       .{v0} | .{v1} => {base_p} +? {w01},\n\
         \x20       .{v2} => {base_p} *? {w2},\n\
         \x20       .{v3} => {base_p} -? {w3},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {k0}: {enum_name} = .{v0};\n\
         \x20   let {k1}: {enum_name} = {classify_fn}({pick1});\n\
         \x20   let {k2}: {enum_name} = {classify_fn}({pick2});\n\
         \x20   let {s0} = {score_fn}({k0}, {b0});\n\
         \x20   let {s1} = {score_fn}({k1}, {b1});\n\
         \x20   let {s2} = {score_fn}({k2}, {b2});\n\
         \x20   let {s3} = {score_fn}(.{v3}, {b3});\n\
         \x20   {s0} +? {s1} +? {s2} +? {s3}\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidRecordMatch,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_ergonomic_record_spread_pipe(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "Acct");
    let f1 = fresh_lower(rng, &mut used, "bal");
    let f2 = fresh_lower(rng, &mut used, "cap");
    let f3 = fresh_lower(rng, &mut used, "fee");
    let bump_fn = fresh_lower(rng, &mut used, "bump");
    let rebalance_fn = fresh_lower(rng, &mut used, "rebal");
    let sum_fn = fresh_lower(rng, &mut used, "sum");
    let r_p = fresh_lower(rng, &mut used, "r");
    let d_p = fresh_lower(rng, &mut used, "d");
    let r_p2 = fresh_lower(rng, &mut used, "r");
    let m_p = fresh_lower(rng, &mut used, "m");
    let b_p = fresh_lower(rng, &mut used, "b");
    let r_p3 = fresh_lower(rng, &mut used, "r");
    let acc = fresh_lower(rng, &mut used, "acc");
    let i_v = fresh_lower(rng, &mut used, "i");
    let base_v = fresh_lower(rng, &mut used, "base");
    let upd_v = fresh_lower(rng, &mut used, "upd");
    let final_v = fresh_lower(rng, &mut used, "fin");
    let step_score = fresh_lower(rng, &mut used, "step");
    let c_v = fresh_lower(rng, &mut used, "c");

    let init_acc = rng.range_i128(0, 30);
    let rounds = rng.range_i128(2, 5);
    let base1 = rng.range_i128(5, 40);
    let base2 = rng.range_i128(3, 25);
    let base3 = rng.range_i128(1, 20);
    let delta = rng.range_i128(2, 15);
    let mult = rng.range_i128(2, 5);
    let bias = rng.range_i128(1, 12);
    let bonus = rng.range_i128(1, 15);

    let mut expected = init_acc;
    for i in 0..rounds {
        let v1 = (base1 + i) + delta;
        let v2 = base2 * mult;
        let v3 = base3 + bias + bonus;
        expected += (v1 + v2 + v3) + i;
    }

    let source = format!(
        "type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: Int }};\n\n\
         fn {bump_fn}({r_p}: {rec_name}, {d_p}: Int) -> {rec_name} {{\n\
         \x20   {rec_name} {{ ..{r_p}, {f1}: {r_p}.{f1} +? {d_p} }}\n\
         }}\n\n\
         fn {rebalance_fn}({r_p2}: {rec_name}, {m_p}: Int, {b_p}: Int) -> {rec_name} {{\n\
         \x20   {rec_name} {{ ..{r_p2}, {f2}: {r_p2}.{f2} *? {m_p}, {f3}: {r_p2}.{f3} +? {b_p} }}\n\
         }}\n\n\
         fn {sum_fn}({r_p3}: {rec_name}) -> Int {{\n\
         \x20   {r_p3}.{f1} +? {r_p3}.{f2} +? {r_p3}.{f3}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var {acc}: Int = {init_acc};\n\
         \x20   for {i_v} in 0..{rounds} {{\n\
         \x20       let {base_v} = {rec_name} {{ {f1}: {base1} +? {i_v}, {f2}: {base2}, {f3}: {base3} }};\n\
         \x20       let {upd_v} = {base_v}\n\
         \x20           |> {bump_fn}({delta})\n\
         \x20           |> {rebalance_fn}({mult}, {bias});\n\
         \x20       let {final_v} = {rec_name} {{ ..{upd_v}, {f3}: {upd_v}.{f3} +? {bonus} }};\n\
         \x20       let {step_score} = {final_v} |> {sum_fn} |> |{c_v}| {c_v} +? {i_v};\n\
         \x20       {acc} = {acc} +? {step_score};\n\
         \x20   }}\n\
         \x20   return {acc};\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidLoopVarSum,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_ergonomic_kitchen_sink(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Tier");
    let rec_name = fresh_upper(rng, &mut used, "Entry");
    let f1 = fresh_lower(rng, &mut used, "gross");
    let f2 = fresh_lower(rng, &mut used, "basis");
    let f3 = fresh_lower(rng, &mut used, "tier");

    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let upgrade_fn = fresh_lower(rng, &mut used, "upgrade");
    let eval_fn = fresh_lower(rng, &mut used, "eval");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "b");
    let rec_p = fresh_lower(rng, &mut used, "rec");
    let bump_p = fresh_lower(rng, &mut used, "bump");
    let entry_p = fresh_lower(rng, &mut used, "entry");
    let adj_v = fresh_lower(rng, &mut used, "adj");
    let c_v = fresh_lower(rng, &mut used, "c");

    let total_v = fresh_lower(rng, &mut used, "total");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let item_v = fresh_lower(rng, &mut used, "item");
    let step_v = fresh_lower(rng, &mut used, "step");
    let closing_v = fresh_lower(rng, &mut used, "closing");
    let upgraded_v = fresh_lower(rng, &mut used, "upgraded");
    let tail_v = fresh_lower(rng, &mut used, "tail");
    let c2_v = fresh_lower(rng, &mut used, "c");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);
    let v3 = format!("{}3", VARIANT_STEMS[(offset + 3) % VARIANT_STEMS.len()]);

    let w01 = rng.range_i128(3, 20);
    let w23 = rng.range_i128(2, 7);
    let bonus = rng.range_i128(1, 18);
    let tail_bonus = rng.range_i128(2, 16);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_cmp(cmp_idx, 0, 0);

    let init_acc = rng.range_i128(0, 35);
    let rounds = rng.range_i128(2, 5);
    let base_f1 = rng.range_i128(10, 50);
    let base_f2 = rng.range_i128(5, 45);
    let close_f1 = rng.range_i128(12, 60);
    let close_f2 = rng.range_i128(5, 40);
    let bump = rng.range_i128(2, 20);

    let eval_oracle = |v1_val: i128, v2_val: i128, v_idx: usize| -> i128 {
        let (_, cond) = eval_cmp(cmp_idx, v1_val, v2_val);
        let adj = if cond { v1_val + v2_val } else { v1_val - v2_val };
        let scored = if v_idx == 0 || v_idx == 1 {
            adj + w01
        } else {
            adj * w23
        };
        scored + bonus
    };

    let mut total = init_acc;
    for i in 0..rounds {
        let v_idx = if i == 0 {
            0
        } else if i == 1 {
            1
        } else if i == 2 {
            2
        } else {
            3
        };
        total += eval_oracle(base_f1 + i, base_f2, v_idx);
    }
    let tail = eval_oracle(close_f1 + bump, close_f2, 2) + tail_bonus;
    let expected = total + tail;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2} | {v3};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {classify_fn}({idx_p}: Int) -> {enum_name} {{\n\
         \x20   if {idx_p} == 0 {{\n\
         \x20       .{v0}\n\
         \x20   }} else if {idx_p} == 1 {{\n\
         \x20       .{v1}\n\
         \x20   }} else if {idx_p} == 2 {{\n\
         \x20       .{v2}\n\
         \x20   }} else {{\n\
         \x20       .{v3}\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         \x20       .{v0} | .{v1} => {base_p} +? {w01},\n\
         \x20       .{v2} | .{v3} => {base_p} *? {w23},\n\
         \x20   }}\n\
         }}\n\n\
         fn {upgrade_fn}({rec_p}: {rec_name}, {bump_p}: Int) -> {rec_name} {{\n\
         \x20   {rec_name} {{ ..{rec_p}, {f1}: {rec_p}.{f1} +? {bump_p}, {f3}: .{v2} }}\n\
         }}\n\n\
         fn {eval_fn}({entry_p}: {rec_name}) -> Int {{\n\
         \x20   let {adj_v} = if {entry_p}.{f1} {cmp_op} {entry_p}.{f2} {{\n\
         \x20       {entry_p}.{f1} +? {entry_p}.{f2}\n\
         \x20   }} else {{\n\
         \x20       {entry_p}.{f1} -? {entry_p}.{f2}\n\
         \x20   }};\n\
         \x20   {score_fn}({entry_p}.{f3}, {adj_v}) |> |{c_v}| {c_v} +? {bonus}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var {total_v}: Int = {init_acc};\n\
         \x20   for {loop_i} in 0..{rounds} {{\n\
         \x20       let {item_v} = {rec_name} {{ {f1}: {base_f1} +? {loop_i}, {f2}: {base_f2}, {f3}: {classify_fn}({loop_i}) }};\n\
         \x20       let {step_v} = {item_v} |> {eval_fn};\n\
         \x20       {total_v} = {total_v} +? {step_v};\n\
         \x20   }}\n\
         \x20   let {closing_v} = {rec_name} {{ {f1}: {close_f1}, {f2}: {close_f2}, {f3}: .{v0} }};\n\
         \x20   let {upgraded_v} = {closing_v} |> {upgrade_fn}({bump});\n\
         \x20   let {tail_v} = {upgraded_v} |> {eval_fn} |> |{c2_v}| {c2_v} +? {tail_bonus};\n\
         \x20   {total_v} +? {tail_v}\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidRecordMatch,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_invalid_ergonomic_non_exhaustive_or(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Mode");
    let fn_name = fresh_lower(rng, &mut used, "eval");
    let k = fresh_lower(rng, &mut used, "k");
    let a = rng.range_i128(1, 30);
    let b = rng.range_i128(1, 30);

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);
    let v3 = format!("{}3", VARIANT_STEMS[(offset + 3) % VARIANT_STEMS.len()]);

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2} | {v3};\n\n\
         fn {fn_name}({k}: {enum_name}) -> Int {{\n\
         \x20   match {k} {{\n\
         \x20       .{v0} | .{v1} => {a},\n\
         \x20       .{v2} => {b},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}(.{v0})\n\
         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidNonExhaustiveMatch,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_ergonomic_spread_or_pipe(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    match rng.next_usize(3) {
        0 => {
            let rec_name = fresh_upper(rng, &mut used, "Rec");
            let f1 = fresh_lower(rng, &mut used, "bal");
            let f2 = fresh_lower(rng, &mut used, "lim");
            let ghost = fresh_lower(rng, &mut used, "ghost");
            let fn_name = fresh_lower(rng, &mut used, "patch");
            let r_p = fresh_lower(rng, &mut used, "r");
            let v = rng.range_i128(1, 100);

            let source = format!(
                "type {rec_name} = {{ {f1}: Int, {f2}: Int }};\n\n\
                 fn {fn_name}({r_p}: {rec_name}) -> {rec_name} {{\n\
                 \x20   {rec_name} {{ ..{r_p}, {ghost}: {v} }}\n\
                 }}\n\n\
                 fn main() -> Int {{ {v} }}\n"
            );

            GeneratedGiftCase {
                seed,
                kind: FuzzCaseKind::InvalidUnknownField,
                expect_valid: false,
                source,
                expected_entry: "main".to_string(),
                expected_int_result: None,
            }
        }
        1 => {
            let v_name = fresh_lower(rng, &mut used, "x");
            let a = rng.range_i128(1, 50);
            let source = format!(
                "fn main() -> Int {{\n\
                 \x20   let {v_name} = {a} |>;\n\
                 \x20   {v_name}\n\
                 }}\n"
            );
            GeneratedGiftCase {
                seed,
                kind: FuzzCaseKind::InvalidMalformedSyntax,
                expect_valid: false,
                source,
                expected_entry: "main".to_string(),
                expected_int_result: None,
            }
        }
        _ => {
            let v_name = fresh_lower(rng, &mut used, "x");
            let p_name = fresh_lower(rng, &mut used, "p");
            let a = rng.range_i128(1, 50);
            let source = format!(
                "fn main() -> Int {{\n\
                 \x20   let {v_name} = {a} |> |{p_name}| ;\n\
                 \x20   {v_name}\n\
                 }}\n"
            );
            GeneratedGiftCase {
                seed,
                kind: FuzzCaseKind::InvalidMalformedSyntax,
                expect_valid: false,
                source,
                expected_entry: "main".to_string(),
                expected_int_result: None,
            }
        }
    }
}

/// Deterministically generate `count` diverse ergonomic `.gift` programs exercising
/// `|>` pipes, `|x|` inline pipe closures, `A | B` or-patterns, `.Variant` leading-dot
/// inference, and `Type { ..base, field: val }` record spreads (plus invalid ergonomic mutations).
pub fn generate_ergonomic_combinatorial_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<GeneratedGiftCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0xE260_0001_55AA_33CC);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let item = match idx % 6 {
            0 => generate_valid_ergonomic_pipe_closure(case_seed, &mut case_rng),
            1 => generate_valid_ergonomic_or_dot_match(case_seed, &mut case_rng),
            2 => generate_valid_ergonomic_record_spread_pipe(case_seed, &mut case_rng),
            3 => generate_valid_ergonomic_kitchen_sink(case_seed, &mut case_rng),
            4 => generate_invalid_ergonomic_non_exhaustive_or(case_seed, &mut case_rng),
            _ => generate_invalid_ergonomic_spread_or_pipe(case_seed, &mut case_rng),
        };
        corpus.push(item);
    }

    corpus
}

// ============================================================================
// Stateful `design` & Borrow-First `String` Combinatorial Generators
// ============================================================================

const TIER_LABELS: [&str; 4] = ["gold", "silver", "platinum", "bronze"];

fn generate_valid_stateful_design_case(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let mod_leaf = fresh_lower(rng, &mut used, "mod");
    let design_name = fresh_upper(rng, &mut used, "Ledger");
    let a = fresh_lower(rng, &mut used, "a");
    let b = fresh_lower(rng, &mut used, "b");
    let cmd_name = fresh_upper(rng, &mut used, "Transfer");
    let amt = fresh_lower(rng, &mut used, "amt");
    let helper_fn = fresh_lower(rng, &mut used, "reconcile");
    let p_a = fresh_lower(rng, &mut used, "pa");
    let p_b = fresh_lower(rng, &mut used, "pb");
    let p_amt = fresh_lower(rng, &mut used, "pamt");
    let next_a = fresh_lower(rng, &mut used, "na");
    let next_b = fresh_lower(rng, &mut used, "nb");

    let init_a = rng.range_i128(100, 950);
    let init_b = rng.range_i128(50, 950);
    let delta = rng.range_i128(1, 95);
    let expected = init_a + init_b;

    let source = format!(
        "module app.{mod_leaf};\n\n         design {design_name} {{\n         \x20   state {a}: Int = {init_a};\n         \x20   state {b}: Int = {init_b};\n         \x20   on {cmd_name}({amt}: Int) when if {amt} <= {a} {{ {amt} > 0 }} else {{ false }} {{\n         \x20       {a} = {a} -? {amt};\n         \x20       {b} = {b} +? {amt};\n         \x20   }}\n         \x20   spec must {a} >= 0;\n         \x20   spec must {b} >= 0;\n         \x20   spec conserves {a} + {b};\n         }}\n\n         fn {helper_fn}({p_a}: Int, {p_b}: Int, {p_amt}: Int) -> Int {{\n         \x20   let {next_a} = {p_a} -? {p_amt};\n         \x20   let {next_b} = {p_b} +? {p_amt};\n         \x20   {next_a} +? {next_b}\n         }}\n\n         fn main() -> Int {{\n         \x20   {helper_fn}({init_a}, {init_b}, {delta})\n         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidDesignVault,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_borrow_first_string_case(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    used.insert("label".to_string());
    let classify_fn = fresh_lower(rng, &mut used, "classify_tier");
    let base_p = fresh_lower(rng, &mut used, "base");
    let bonus_p = fresh_lower(rng, &mut used, "bonus");
    let pure_fn = fresh_lower(rng, &mut used, "score_pure");
    let x_p = fresh_lower(rng, &mut used, "x");
    let y_p = fresh_lower(rng, &mut used, "y");
    let sum_v = fresh_lower(rng, &mut used, "sum");

    let tier_lit = *rng.choose(&TIER_LABELS);
    let v1 = rng.range_i128(10, 90);
    let v2 = rng.range_i128(5, 75);
    let scale = rng.range_i128(2, 6);
    let expected = (v1 + v2) * scale;

    let source = format!(
        "fn {classify_fn}(label: String, {base_p}: Int, {bonus_p}: Int) -> Int {{\n         \x20   if label == \"{tier_lit}\" {{\n         \x20       {base_p} +? {bonus_p}\n         \x20   }} else {{\n         \x20       {base_p} *? 2\n         \x20   }}\n         }}\n\n         fn {pure_fn}({x_p}: Int, {y_p}: Int) -> Int {{\n         \x20   let {sum_v} = {x_p} +? {y_p};\n         \x20   {sum_v} *? {scale}\n         }}\n\n         fn main() -> Int {{\n         \x20   {pure_fn}({v1}, {v2})\n         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::ValidArithBranch,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_invalid_leaking_design_case(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let mod_leaf = fresh_lower(rng, &mut used, "mod");
    let design_name = fresh_upper(rng, &mut used, "LeakVault");
    let a = fresh_lower(rng, &mut used, "a");
    let b = fresh_lower(rng, &mut used, "b");
    let cmd_name = fresh_upper(rng, &mut used, "Transfer");
    let amt = fresh_lower(rng, &mut used, "amt");

    let init_a = rng.range_i128(100, 900);
    let init_b = rng.range_i128(50, 900);
    let leak = rng.range_i128(1, 9);

    let source = format!(
        "module app.{mod_leaf};\n\n         design {design_name} {{\n         \x20   state {a}: Int = {init_a};\n         \x20   state {b}: Int = {init_b};\n         \x20   on {cmd_name}({amt}: Int) when if {amt} <= {a} {{ {amt} > 0 }} else {{ false }} {{\n         \x20       {a} = {a} -? {amt};\n         \x20       {b} = {b} +? {amt} +? {leak};\n         \x20   }}\n         \x20   spec must {a} >= 0;\n         \x20   spec must {b} >= 0;\n         \x20   spec conserves {a} + {b};\n         }}\n\n         fn main() -> Int {{\n         \x20   {init_a} +? {init_b}\n         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidPureEffectViolation,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_weak_guard_design_case(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    let mod_leaf = fresh_lower(rng, &mut used, "mod");
    let design_name = fresh_upper(rng, &mut used, "WeakVault");
    let a = fresh_lower(rng, &mut used, "a");
    let b = fresh_lower(rng, &mut used, "b");
    let cmd_name = fresh_upper(rng, &mut used, "Transfer");
    let amt = fresh_lower(rng, &mut used, "amt");

    let init_a = rng.range_i128(100, 900);
    let init_b = rng.range_i128(50, 900);

    let source = format!(
        "module app.{mod_leaf};\n\n         design {design_name} {{\n         \x20   state {a}: Int = {init_a};\n         \x20   state {b}: Int = {init_b};\n         \x20   on {cmd_name}({amt}: Int) when {amt} > 0 {{\n         \x20       {a} = {a} -? {amt};\n         \x20       {b} = {b} +? {amt};\n         \x20   }}\n         \x20   spec must {a} >= 0;\n         \x20   spec must {b} >= 0;\n         \x20   spec conserves {a} + {b};\n         }}\n\n         fn main() -> Int {{\n         \x20   {init_a} +? {init_b}\n         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidPureEffectViolation,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_string_int_mismatch_case(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedGiftCase {
    let mut used = BTreeSet::new();
    used.insert("label".to_string());
    let classify_fn = fresh_lower(rng, &mut used, "classify_bad");
    let base_p = fresh_lower(rng, &mut used, "base");
    let bonus_p = fresh_lower(rng, &mut used, "bonus");
    let bad_int = rng.range_i128(1, 99);
    let v1 = rng.range_i128(5, 50);
    let v2 = rng.range_i128(5, 50);

    let source = format!(
        "fn {classify_fn}(label: String, {base_p}: Int, {bonus_p}: Int) -> Int {{\n         \x20   if label == {bad_int} {{\n         \x20       {base_p} +? {bonus_p}\n         \x20   }} else {{\n         \x20       {base_p} *? 2\n         \x20   }}\n         }}\n\n         fn main() -> Int {{\n         \x20   {v1} +? {v2}\n         }}\n"
    );

    GeneratedGiftCase {
        seed,
        kind: FuzzCaseKind::InvalidTypeMismatch,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

/// Deterministically generate `count` diverse `.gift` programs combining stateful `design`
/// state machines (with Wall 2 `spec must` + `spec conserves` invariants), borrow-first
/// `String` (`&str` in Rust-0) helpers, and targeted invalid Wall 2 / type-mismatch mutations.
pub fn generate_design_and_borrow_corpus(base_seed: u64, count: usize) -> Vec<GeneratedGiftCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0xD65B_0220_7711_99EE);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let item = match idx % 5 {
            0 => generate_valid_stateful_design_case(case_seed, &mut case_rng),
            1 => generate_valid_borrow_first_string_case(case_seed, &mut case_rng),
            2 => generate_invalid_leaking_design_case(case_seed, &mut case_rng),
            3 => generate_invalid_weak_guard_design_case(case_seed, &mut case_rng),
            _ => generate_invalid_string_int_mismatch_case(case_seed, &mut case_rng),
        };
        corpus.push(item);
    }

    corpus
}

// ============================================================================
// 6-Stage Single-Spine 3-Way Oracle Execution Harness
// ============================================================================

enum CaseVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

/// Evaluates a single `.gift` fuzz case through the unified 6-stage single spine:
/// `spine_check_source` (Stages 1-5) -> `spine_build_source` (Stage 6A Rust-0) ->
/// `spine_run_source` (Stage 6B full-feature `gift-vm` with `wcf_upper` fuel bound).
fn evaluate_single_case_spine(case: &GeneratedGiftCase) -> CaseVerdict {
    let file_name = format!("fuzz_case_{:016x}.gift", case.seed);
    let crate_name = format!("fuzz_case_{:016x}", case.seed);

    // Oracle Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2).
    match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if !case.expect_valid {
                let has_canonical_code = diags
                    .iter()
                    .any(|d| !d.code.is_empty() && d.code.starts_with("E-"));
                return if has_canonical_code {
                    CaseVerdict::InvalidRejected
                } else {
                    CaseVerdict::Failed(
                        "invalid case rejected by spine_check_source without canonical E-* code"
                            .to_string(),
                    )
                };
            }
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "valid case failed spine_check_source: {}",
                rendered.join("; ")
            ));
        }
        Ok(check_report) => {
            if !case.expect_valid {
                return CaseVerdict::Failed(
                    "invalid case unexpectedly passed 6-stage spine_check_source".to_string(),
                );
            }
            if check_report.stages_passed.len() < 4 {
                return CaseVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
        }
    }

    // Oracle Leg 2: Stage 6A Rust-0 codegen must emit `#![forbid(unsafe_code)]` Rust 2024 source.
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "spine_build_source failed: {}",
                rendered.join("; ")
            ));
        }
    };
    if !built.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]") {
        return CaseVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
        );
    }
    if !built.rust_artifact.cargo_toml.contains("edition = \"2024\"") {
        return CaseVerdict::Failed(
            "Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string(),
        );
    }
    let expected_fn_sig = format!("pub fn {}", case.expected_entry);
    if !built.rust_artifact.lib_rs.contains(&expected_fn_sig) {
        return CaseVerdict::Failed(format!(
            "Rust-0 output missing expected entry `{expected_fn_sig}`"
        ));
    }

    // Oracle Leg 3: Stage 6B full-feature `gift-vm` execution must stay within `wcf_upper`
    // and match `expected_int_result` bit-for-bit.
    if let Some(expected_val) = case.expected_int_result {
        match spine_run_source(&file_name, &case.source, &case.expected_entry) {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    return CaseVerdict::Failed(format!(
                        "VM fuel {} exceeded static wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }
                match vm_run.value {
                    VmVal::Int(actual_val) if actual_val == expected_val => {
                        CaseVerdict::ValidPassed
                    }
                    VmVal::Int(actual_val) => CaseVerdict::Failed(format!(
                        "VM result mismatch: expected {expected_val}, got {actual_val}"
                    )),
                    other => CaseVerdict::Failed(format!(
                        "VM returned non-Int value: expected Int({expected_val}), got {other:?}"
                    )),
                }
            }
            Err(diags) => {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                CaseVerdict::Failed(format!("spine_run_source failed: {}", rendered.join("; ")))
            }
        }
    } else {
        CaseVerdict::ValidPassed
    }
}

/// Run the 3-way combinatorial oracle with caller-supplied Rust-0 emitter and VM
/// runner closures (preserved for pluggable backend harnesses).
pub fn run_combinatorial_oracle_with_backend<FRust, FVm>(
    base_seed: u64,
    count: usize,
    mut emit_rust0: FRust,
    mut run_vm: FVm,
) -> FuzzOracleReport
where
    FRust: FnMut(&Program) -> Result<String, String>,
    FVm: FnMut(&Program, &str) -> Result<i128, String>,
{
    let corpus = generate_combinatorial_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_case_custom(case, &mut emit_rust0, &mut run_vm)
        }));

        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): compiler panicked",
                    case.seed, case.kind
                ));
            }
            Ok(CaseVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(CaseVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(CaseVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                ));
            }
        }
    }

    report
}

fn evaluate_single_case_custom<FRust, FVm>(
    case: &GeneratedGiftCase,
    emit_rust0: &mut FRust,
    run_vm: &mut FVm,
) -> CaseVerdict
where
    FRust: FnMut(&Program) -> Result<String, String>,
    FVm: FnMut(&Program, &str) -> Result<i128, String>,
{
    match parse(&case.source) {
        Err(parse_diag) => {
            if !case.expect_valid {
                if !parse_diag.code.is_empty() && parse_diag.code.starts_with("E-") {
                    CaseVerdict::InvalidRejected
                } else {
                    CaseVerdict::Failed(format!(
                        "invalid case rejected at parse without canonical E-* code: `{}`",
                        parse_diag.code
                    ))
                }
            } else {
                CaseVerdict::Failed(format!("valid case failed to parse: {parse_diag}"))
            }
        }
        Ok(prog) => match check_program(&prog) {
            Err(diags) => {
                if !case.expect_valid {
                    let has_canonical_code = diags
                        .iter()
                        .any(|d| !d.code.is_empty() && d.code.starts_with("E-"));
                    if has_canonical_code {
                        CaseVerdict::InvalidRejected
                    } else {
                        CaseVerdict::Failed(
                            "invalid case rejected by check_program without canonical E-* diagnostic code"
                                .to_string(),
                        )
                    }
                } else {
                    let joined: Vec<String> = diags.iter().map(ToString::to_string).collect();
                    CaseVerdict::Failed(format!(
                        "valid case failed static check: {}",
                        joined.join("; ")
                    ))
                }
            }
            Ok(summary) => {
                if !case.expect_valid {
                    return CaseVerdict::Failed(
                        "invalid case unexpectedly passed both parse and check_program".to_string(),
                    );
                }
                if !summary.checked_ok {
                    return CaseVerdict::Failed(
                        "check_program returned Ok but summary.checked_ok == false".to_string(),
                    );
                }

                let rust0_src = match emit_rust0(&prog) {
                    Ok(src) => src,
                    Err(err) => {
                        return CaseVerdict::Failed(format!("Rust-0 codegen failed: {err}"));
                    }
                };
                if !rust0_src.contains("#![forbid(unsafe_code)]") {
                    return CaseVerdict::Failed(
                        "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
                    );
                }
                let expected_fn_sig = format!("pub fn {}", case.expected_entry);
                if !rust0_src.contains(&expected_fn_sig) {
                    return CaseVerdict::Failed(format!(
                        "Rust-0 output missing expected entry `{expected_fn_sig}`"
                    ));
                }

                if let Some(expected_val) = case.expected_int_result {
                    match run_vm(&prog, &case.expected_entry) {
                        Ok(actual_val) if actual_val == expected_val => CaseVerdict::ValidPassed,
                        Ok(actual_val) => CaseVerdict::Failed(format!(
                            "VM result mismatch: expected {expected_val}, got {actual_val}"
                        )),
                        Err(err) => CaseVerdict::Failed(format!("VM execution failed: {err}")),
                    }
                } else {
                    CaseVerdict::ValidPassed
                }
            }
        },
    }
}

fn evaluate_corpus_spine(corpus: &[GeneratedGiftCase]) -> FuzzOracleReport {
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_case_spine(case)));

        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): compiler panicked",
                    case.seed, case.kind
                ));
            }
            Ok(CaseVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(CaseVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(CaseVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                ));
            }
        }
    }

    report
}

/// Run the end-to-end 3-way combinatorial oracle over `count` deterministically
/// generated `.gift` programs seeded from `base_seed`.
///
/// Pipeline per generated `.gift` source:
/// `catch_unwind` -> `spine_check_source` (Stages 1-5) -> `spine_build_source` (Stage 6A Rust-0)
/// -> `spine_run_source` (Stage 6B full-feature `gift-vm`).
pub fn run_combinatorial_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_combinatorial_corpus(base_seed, count);
    evaluate_corpus_spine(&corpus)
}

/// Run the end-to-end 3-way combinatorial oracle over `count` deterministically
/// generated ergonomic `.gift` programs (`|>` pipes, `|x|` inline pipe closures,
/// `A | B` or-patterns, `.Variant` leading-dot inference, and `{ ..base, field: val }`
/// record spreads) desugared and verified through the unified 6-stage `spine_driver`.
pub fn run_ergonomic_combinatorial_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_ergonomic_combinatorial_corpus(base_seed, count);
    evaluate_corpus_spine(&corpus)
}

fn evaluate_single_design_or_borrow_case(case: &GeneratedGiftCase) -> CaseVerdict {
    let file_name = format!("design_borrow_case_{:016x}.gift", case.seed);
    let crate_name = format!("design_borrow_case_{:016x}", case.seed);
    let is_design_case = case.source.contains("design ");
    let is_borrow_string_case = case.source.contains(": String");

    // Oracle Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, live Wall 2).
    match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if !case.expect_valid {
                let expected_diag_ok = if case.kind == FuzzCaseKind::InvalidTypeMismatch {
                    diags.iter().any(|d| d.code == "E-TYP-MISMATCH")
                } else {
                    diags.iter().any(|d| d.code.starts_with("E-VER-"))
                };
                return if expected_diag_ok {
                    CaseVerdict::InvalidRejected
                } else {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    CaseVerdict::Failed(format!(
                        "invalid design/borrow case rejected with unexpected diagnostic codes: {codes:?}"
                    ))
                };
            }
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "valid design/borrow case failed spine_check_source: {}",
                rendered.join("; ")
            ));
        }
        Ok(check_report) => {
            if !case.expect_valid {
                return CaseVerdict::Failed(
                    "invalid design/borrow case unexpectedly passed 6-stage spine_check_source"
                        .to_string(),
                );
            }
            if check_report.stages_passed.len() < 4 {
                return CaseVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
            if is_design_case && check_report.wall2_designs_verified == 0 {
                return CaseVerdict::Failed(
                    "valid design case reported wall2_designs_verified == 0".to_string(),
                );
            }
        }
    }

    // Oracle Leg 2: Stage 6A Rust-0 codegen checks `#![forbid(unsafe_code)]`,
    // cache-line-aligned `#[repr(C)] #[repr(align(64))]` + `step_in_place` for `design`,
    // and borrow-first `label: &str` for `String` parameters.
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return CaseVerdict::Failed(format!(
                "spine_build_source failed: {}",
                rendered.join("; ")
            ));
        }
    };
    if !built.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]") {
        return CaseVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
        );
    }
    if !built.rust_artifact.cargo_toml.contains("edition = \"2024\"") {
        return CaseVerdict::Failed(
            "Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string(),
        );
    }
    let expected_fn_sig = format!("pub fn {}", case.expected_entry);
    if !built.rust_artifact.lib_rs.contains(&expected_fn_sig) {
        return CaseVerdict::Failed(format!(
            "Rust-0 output missing expected entry `{expected_fn_sig}`"
        ));
    }
    if is_design_case {
        if !built.rust_artifact.lib_rs.contains("#[repr(C)]") {
            return CaseVerdict::Failed(
                "Rust-0 design output missing `#[repr(C)]`".to_string(),
            );
        }
        if !built.rust_artifact.lib_rs.contains("#[repr(align(64))]") {
            return CaseVerdict::Failed(
                "Rust-0 design output missing `#[repr(align(64))]`".to_string(),
            );
        }
        if !built.rust_artifact.lib_rs.contains("step_in_place") {
            return CaseVerdict::Failed(
                "Rust-0 design output missing `step_in_place`".to_string(),
            );
        }
    }
    if is_borrow_string_case && !built.rust_artifact.lib_rs.contains("label: &str") {
        return CaseVerdict::Failed(
            "Rust-0 borrow-first String output missing `label: &str`".to_string(),
        );
    }

    // Oracle Leg 3: Stage 6B full-feature `gift-vm` execution on `main`.
    if let Some(expected_val) = case.expected_int_result {
        match spine_run_source(&file_name, &case.source, &case.expected_entry) {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    return CaseVerdict::Failed(format!(
                        "VM fuel {} exceeded static wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }
                match vm_run.value {
                    VmVal::Int(actual_val) if actual_val == expected_val => {
                        CaseVerdict::ValidPassed
                    }
                    VmVal::Int(actual_val) => CaseVerdict::Failed(format!(
                        "VM result mismatch: expected {expected_val}, got {actual_val}"
                    )),
                    other => CaseVerdict::Failed(format!(
                        "VM returned non-Int value: expected Int({expected_val}), got {other:?}"
                    )),
                }
            }
            Err(diags) => {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                CaseVerdict::Failed(format!("spine_run_source failed: {}", rendered.join("; ")))
            }
        }
    } else {
        CaseVerdict::ValidPassed
    }
}

/// Run the end-to-end 3-way combinatorial oracle over `count` deterministically generated
/// stateful `design` (Wall 2 conservation/non-negativity + `#[repr(C)] #[repr(align(64))]`
/// `step_in_place`) and borrow-first `String` (`label: &str`) `.gift` programs.
pub fn run_design_and_borrow_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_design_and_borrow_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome =
            catch_unwind(AssertUnwindSafe(|| evaluate_single_design_or_borrow_case(case)));

        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): compiler panicked",
                    case.seed, case.kind
                ));
            }
            Ok(CaseVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(CaseVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(CaseVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                ));
            }
        }
    }

    report
}

/// Run the Phase D+ high-scale 2,000-case deterministic multi-feature combinatorial oracle
/// combining 1,500 core combinatorial `.gift` cases and 500 ergonomic sugar `.gift` cases
/// through the unified 6-stage single spine.
pub fn run_phase_d_plus_2000_case_oracle(base_seed: u64) -> FuzzOracleReport {
    const CORE_COUNT: usize = 1_500;
    const ERGONOMIC_COUNT: usize = 500;

    let core_report = run_combinatorial_oracle(base_seed, CORE_COUNT);
    let ergonomic_report =
        run_ergonomic_combinatorial_oracle(base_seed ^ 0xD650_0500_A5A5_5A5A, ERGONOMIC_COUNT);

    let mut failures = Vec::with_capacity(
        core_report.failures.len() + ergonomic_report.failures.len(),
    );
    for f in core_report.failures {
        failures.push(format!("[core] {f}"));
    }
    for f in ergonomic_report.failures {
        failures.push(format!("[ergonomic] {f}"));
    }

    FuzzOracleReport {
        total_cases: core_report.total_cases + ergonomic_report.total_cases,
        valid_passed: core_report.valid_passed + ergonomic_report.valid_passed,
        invalid_rejected_with_diag: core_report.invalid_rejected_with_diag
            + ergonomic_report.invalid_rejected_with_diag,
        panics_caught: core_report.panics_caught + ergonomic_report.panics_caught,
        failures,
    }
}

/// Count how many generated cases fall into each `FuzzCaseKind` bucket (deterministic `BTreeMap`).
pub fn corpus_kind_histogram(cases: &[GeneratedGiftCase]) -> BTreeMap<FuzzCaseKind, usize> {
    let mut counts = BTreeMap::new();
    for case in cases {
        *counts.entry(case.kind).or_insert(0) += 1;
    }
    counts
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Batch Oracle
// ============================================================================

/// Strips crate-level `#![forbid(unsafe_code)]` and inner doc comments `//!` so a
/// generated `lib.rs` can be embedded cleanly inside an inline `mod case_N { ... }`
/// while the enclosing batch driver crate enforces `#![forbid(unsafe_code)]` globally.
fn strip_crate_header_for_module(lib_rs: &str) -> String {
    let mut body = String::with_capacity(lib_rs.len());
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if trimmed == "#![forbid(unsafe_code)]" || trimmed.starts_with("//!") {
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    body.replace("pub fn main(", "pub fn gift_main(")
}

/// Generates `valid_case_count` diverse valid multi-feature `.gift` programs (each combining
/// arithmetic, branches, `var`/`for` loops, records, enums, `match`, and helper calls),
/// executes each on `spine_run_source` (`gift-vm`), emits Rust-0 via `spine_build_source`,
/// bundles all generated modules into ONE single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` compilation invocation, executes the
/// compiled native binary, and verifies 100% bit-exact output agreement between native
/// `rustc -O3` and `gift-vm` across every generated program.
pub fn run_live_rustc_differential_batch(
    base_seed: u64,
    valid_case_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_case_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed);
    let mut bundled_rs = String::with_capacity(valid_case_count * 2048 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    // (case_index, case_seed, vm_value, expected_oracle_value)
    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_case_count);

    for idx in 0..valid_case_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = generate_valid_multifeature_program(case_seed, &mut case_rng);
        let file_name = format!("live_diff_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("live_diff_{idx}_{:016x}", case.seed);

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

        let vm_val = match spine_run_source(&file_name, &case.source, &case.expected_entry) {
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
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &case.source) {
            Ok(b) => b,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !built.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]") {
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

    // Emit single driver `main()` executing every bundled module and printing bit-exact results.
    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = LIVE_DIFF_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_case_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to create temp dir {}: {err}", tmp_dir.display()));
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

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr).trim().to_string();
    if !compile_out.status.success() {
        report.rustc_warnings_or_errors.push(if stderr_text.is_empty() {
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
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next()) {
                if let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>()) {
                    native_results.insert(idx, val);
                }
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
    fn combinatorial_oracle_100_cases_zero_panics_and_zero_failures() {
        let report = run_combinatorial_oracle(0x2026_1125, 100);
        assert_eq!(report.total_cases, 100);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 40);
        assert_eq!(report.invalid_rejected_with_diag, 60);
    }

    #[test]
    fn combinatorial_oracle_500_cases_zero_panics_and_zero_failures() {
        let report = run_combinatorial_oracle(0x2026_1125, 500);
        assert_eq!(report.total_cases, 500);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 500-case oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 200);
        assert_eq!(report.invalid_rejected_with_diag, 300);
    }

    #[test]
    fn combinatorial_corpus_is_deterministic_and_covers_all_10_kinds() {
        let c1 = generate_combinatorial_corpus(0x2026_1125, 30);
        let c2 = generate_combinatorial_corpus(0x2026_1125, 30);
        assert_eq!(c1, c2);

        let hist = corpus_kind_histogram(&c1);
        assert_eq!(hist.len(), FuzzCaseKind::ALL.len());
        for kind in FuzzCaseKind::ALL {
            assert_eq!(hist.get(&kind), Some(&3));
        }
    }

    #[test]
    fn live_rustc_differential_batch_bit_exact_parity_with_gift_vm() {
        let report = run_live_rustc_differential_batch(0x2026_1125, 25);
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "unexpected rustc warnings/errors: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "unexpected parity mismatches: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.cases_compiled, 25);
        assert_eq!(report.bit_exact_matches, 25);
    }

    #[test]
    fn combinatorial_oracle_1000_cases_and_ergonomic_200_cases_zero_panics_and_zero_failures() {
        let report = run_combinatorial_oracle(0x2026_1125, 1000);
        assert_eq!(report.total_cases, 1000);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 1000-case oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 400);
        assert_eq!(report.invalid_rejected_with_diag, 600);

        let ergo = run_ergonomic_combinatorial_oracle(0x2026_1125, 200);
        assert_eq!(ergo.total_cases, 200);
        assert_eq!(ergo.panics_caught, 0);
        assert!(
            ergo.failures.is_empty(),
            "unexpected 200-case ergonomic oracle failures: {:?}",
            ergo.failures
        );
        assert_eq!(ergo.valid_passed + ergo.invalid_rejected_with_diag, 200);
        assert!(ergo.valid_passed > 0);
        assert!(ergo.invalid_rejected_with_diag > 0);
    }

    #[test]
    fn design_and_borrow_oracle_100_cases_zero_panics_and_zero_failures() {
        let report = run_design_and_borrow_oracle(0xD65_DB01, 100);
        assert_eq!(report.total_cases, 100);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 100-case design/borrow oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 40);
        assert_eq!(report.invalid_rejected_with_diag, 60);
    }

    #[test]
    fn phase_d_plus_2000_case_oracle_zero_panics_and_zero_failures() {
        let report = run_phase_d_plus_2000_case_oracle(0xD65_2000);
        assert_eq!(report.total_cases, 2_000);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 2000-case Phase D+ oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed + report.invalid_rejected_with_diag, 2_000);
        assert!(report.valid_passed > 0);
        assert!(report.invalid_rejected_with_diag > 0);
    }
}
