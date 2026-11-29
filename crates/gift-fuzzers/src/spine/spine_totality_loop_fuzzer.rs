// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-Driven Bounded Loop Totality, Static `WCF_upper`
//! Fuel-Bound & Stack-Bound Combinatorial Fuzzer and 3-Way Oracle.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules (`combinatorial_fuzzer`,
//!   `spine_driver`, `vm_full_compiler`)
//!
//!   Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//!   (zero `HashMap`/`HashSet`)
//!
//!   Zero `gen` keyword usage (Rust 2024 compliant)
//!
//!   End-to-end 3-way oracle over REAL `.gift` source text through the unified 6-stage spine:
//!
//!   `gift_v1_frontend::spine_driver::spine_check_source` (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2)
//!
//!   `gift_v1_frontend::spine_driver::spine_build_source` (Stage 6A: `#![forbid(unsafe_code)]` Rust 2024)
//!
//!   `gift_v1_frontend::spine_driver::spine_run_source` (Stage 6B: full-feature `gift-vm` verifying
//!      exact `i128` oracle parity AND the Static WCF Soundness Theorem:
//!      `0 < vm_run.fuel_used <= vm_run.wcf_upper`)
//!
//!   Live batch differential oracle compiling N generated valid bounded-loop programs in a
//!   single `rustc --edition 2024 -C opt-level=3 -D warnings` invocation and checking 100%
//!   bit-exact parity against `gift-vm`.

const BUF_CAP_2K: usize = 2_048;
const ERR_PREFIX_ARITH: &str = "E-ARITH-";
const ERR_E_LIT_ZERO_DIVISOR: &str = "E-LIT-ZERO-DIVISOR";
const ERR_E_MIR_CONST_DIV_ZERO: &str = "E-MIR-CONST-DIV-ZERO";
const ERR_E_MIR_DIV_ZERO: &str = "E-MIR-DIV-ZERO";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_VER_DIV_ZERO: &str = "E-VER-DIV-ZERO";
const ERR_E_VM_RECURSION_LIMIT: &str = "E-VM-RECURSION-LIMIT";

use crate::combinatorial_fuzzer::{FuzzOracleReport, LiveRustcDiffReport, SplitMix64};
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-local monotonic counter to guarantee collision-free temp directories
/// when multiple live `rustc` differential batches execute concurrently.
static TOTALITY_LIVE_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Totality, Loop & WCF Fuzzing Types
// ============================================================================

/// All 10 bounded-loop totality, static `WCF_upper`, arithmetic, and recursion
/// fuzzing categories (6 valid = 60%, 4 invalid = 40%).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TotalityLoopCaseKind {
    /// Sequential bounded `for` loops with `var` accumulators, branches, and helper calls.
    ValidSequentialLoops,
    /// Nested rectangular 2D bounded `for` loops with branch-weighted accumulation.
    ValidNestedRectangularLoops,
    /// Triangular nested bounded `for` loops (`for j in start..i`) exercising strict `fuel < wcf_upper`.
    ValidTriangularNestedLoops,
    /// Chained helper functions containing bounded `for` loops called inside outer bounded loops.
    ValidLoopHelperChained,
    /// Bounded `for` loops constructing and scoring nominal records + enums with exhaustive `match`.
    ValidLoopRecordEnumUpdate,
    /// Multi-stage chained bounded loops combining sequential, nested, helper, and record/enum steps.
    ValidChainedMultiStageLoops,
    /// Direct recursion (`fn rec(x: Int) -> Int { rec(x -? 1) }`) rejected by totality / VM recursion guard.
    InvalidDirectRecursion,
    /// Mutual recursion (`a -> b -> a`) rejected by totality / VM recursion guard.
    InvalidMutualRecursion,
    /// Static division by literal zero (`div(x, 0)` / `checked_div(x, 0)`) rejected at Stage 4 MIR.
    InvalidStaticDivByZero,
    /// Non-`Int` `for` loop range bounds (`true..10` / `0..false`) rejected with `E-TYP-MISMATCH`.
    InvalidLoopRangeBounds,
}

impl TotalityLoopCaseKind {
    /// Canonical 10-slot cycle: 6 valid (60%) + 4 invalid (40%).
    pub const ALL: [TotalityLoopCaseKind; 10] = [
        Self::ValidSequentialLoops,
        Self::ValidNestedRectangularLoops,
        Self::ValidTriangularNestedLoops,
        Self::ValidLoopHelperChained,
        Self::ValidLoopRecordEnumUpdate,
        Self::ValidChainedMultiStageLoops,
        Self::InvalidDirectRecursion,
        Self::InvalidMutualRecursion,
        Self::InvalidStaticDivByZero,
        Self::InvalidLoopRangeBounds,
    ];

    /// The 6 valid bounded-loop categories used for live `rustc -O3 -D warnings` differential batches.
    pub const VALID_KINDS: [TotalityLoopCaseKind; 6] = [
        Self::ValidSequentialLoops,
        Self::ValidNestedRectangularLoops,
        Self::ValidTriangularNestedLoops,
        Self::ValidLoopHelperChained,
        Self::ValidLoopRecordEnumUpdate,
        Self::ValidChainedMultiStageLoops,
    ];

    /// Whether programs of this category are expected to pass the full 6-stage spine.
    pub const fn expect_valid(self) -> bool {
        matches!(
            self,
            Self::ValidSequentialLoops
                | Self::ValidNestedRectangularLoops
                | Self::ValidTriangularNestedLoops
                | Self::ValidLoopHelperChained
                | Self::ValidLoopRecordEnumUpdate
                | Self::ValidChainedMultiStageLoops
        )
    }
}

/// A single deterministically generated bounded-loop / totality `.gift` test case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedTotalityCase {
    pub seed: u64,
    pub kind: TotalityLoopCaseKind,
    pub expect_valid: bool,
    pub source: String,
    pub expected_entry: String,
    pub expected_int_result: Option<i128>,
}

/// Aggregate result of running the bounded-loop totality, static `WCF_upper` soundness,
/// and 3-way combinatorial oracle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotalityLoopFuzzReport {
    pub oracle_report: FuzzOracleReport,
    pub wcf_bounds_verified: usize,
    pub max_fuel_observed: u64,
    pub max_wcf_upper_observed: u64,
    pub wcf_violations: Vec<String>,
}

// ============================================================================
// Keyword-Free, Rust-2024-Safe Identifier Pools
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "alpha", "beta", "gamma", "delta", "epoch", "stride", "tally", "quota", "batch", "sweep",
    "nonce", "ledger",
];

const UPPER_STEMS: [&str; 10] = [
    "Frame", "Bucket", "Slice", "Ledger", "Cycle", "Epoch", "Stage", "Meter", "Batch", "Quota",
];

const VARIANT_STEMS: [&str; 6] = ["Fast", "Normal", "Heavy", "Audit", "Boost", "Settle"];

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
// Valid Bounded-Loop Program Generators (60% of Corpus)
// ============================================================================

fn generate_valid_sequential_loops(seed: u64, rng: &mut SplitMix64) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let step_fn = fresh_lower(rng, &mut used, "step");
    let px = fresh_lower(rng, &mut used, "x");
    let py = fresh_lower(rng, &mut used, "y");
    let acc1 = fresh_lower(rng, &mut used, "acc");
    let acc2 = fresh_lower(rng, &mut used, "bonus");
    let i_var = fresh_lower(rng, &mut used, "i");
    let j_var = fresh_lower(rng, &mut used, "j");
    let contrib = fresh_lower(rng, &mut used, "delta");

    let start1 = rng.range_i128(0, 4);
    let end1 = start1 + rng.range_i128(2, 8);
    let start2 = rng.range_i128(0, 3);
    let end2 = start2 + rng.range_i128(2, 7);
    let init1 = rng.range_i128(1, 30);
    let init2 = rng.range_i128(1, 20);
    let scale = rng.range_i128(2, 6);
    let bias = rng.range_i128(1, 12);
    let pivot = start1 + rng.range_i128(1, 5);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_cmp(cmp_idx, 0, 0);

    let step_oracle = |x: i128, y: i128| -> i128 { x * scale + y + bias };

    let mut total1 = init1;
    for i in start1..end1 {
        let (_, cond) = eval_cmp(cmp_idx, i, pivot);
        let d = if cond {
            step_oracle(i, init2)
        } else {
            step_oracle(i, bias)
        };
        total1 += d;
    }

    let mut total2 = init2;
    for j in start2..end2 {
        total2 += step_oracle(j, j + bias);
    }
    let expected = total1 + total2;

    let source = format!(
        "fn {step_fn}({px}: Int, {py}: Int) -> Int {{\n\
         \x20   ({px} *? {scale}) +? {py} +? {bias}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var {acc1}: Int = {init1};\n\
         \x20   for {i_var} in {start1}..{end1} {{\n\
         \x20       let {contrib} = if {i_var} {cmp_op} {pivot} {{\n\
         \x20           {step_fn}({i_var}, {init2})\n\
         \x20       }} else {{\n\
         \x20           {step_fn}({i_var}, {bias})\n\
         \x20       }};\n\
         \x20       {acc1} = {acc1} +? {contrib};\n\
         \x20   }}\n\
         \x20   var {acc2}: Int = {init2};\n\
         \x20   for {j_var} in {start2}..{end2} {{\n\
         \x20       {acc2} = {acc2} +? {step_fn}({j_var}, {j_var} +? {bias});\n\
         \x20   }}\n\
         \x20   {acc1} +? {acc2}\n\
         }}\n"
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::ValidSequentialLoops,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_nested_rectangular_loops(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let mix_fn = fresh_lower(rng, &mut used, "mix");
    let pa = fresh_lower(rng, &mut used, "a");
    let pb = fresh_lower(rng, &mut used, "b");
    let acc = fresh_lower(rng, &mut used, "total");
    let i_var = fresh_lower(rng, &mut used, "row");
    let j_var = fresh_lower(rng, &mut used, "col");
    let cell = fresh_lower(rng, &mut used, "cell");

    let r_start = rng.range_i128(0, 2);
    let r_end = r_start + rng.range_i128(2, 5);
    let c_start = rng.range_i128(0, 2);
    let c_end = c_start + rng.range_i128(2, 5);
    let init = rng.range_i128(0, 25);
    let w1 = rng.range_i128(2, 5);
    let w2 = rng.range_i128(1, 7);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_cmp(cmp_idx, 0, 0);

    let mut expected = init;
    for i in r_start..r_end {
        for j in c_start..c_end {
            let (_, cond) = eval_cmp(cmp_idx, i, j);
            let c = if cond {
                (i + 1) * w1 + j + w2
            } else {
                (j + 1) * w1 + i
            };
            expected += c;
        }
    }

    let source = format!(
        "fn {mix_fn}({pa}: Int, {pb}: Int) -> Int {{\n\
         \x20   if {pa} {cmp_op} {pb} {{\n\
         \x20       (({pa} +? 1) *? {w1}) +? {pb} +? {w2}\n\
         \x20   }} else {{\n\
         \x20       (({pb} +? 1) *? {w1}) +? {pa}\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var {acc}: Int = {init};\n\
         \x20   for {i_var} in {r_start}..{r_end} {{\n\
         \x20       for {j_var} in {c_start}..{c_end} {{\n\
         \x20           let {cell} = {mix_fn}({i_var}, {j_var});\n\
         \x20           {acc} = {acc} +? {cell};\n\
         \x20       }}\n\
         \x20   }}\n\
         \x20   return {acc};\n\
         }}\n"
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::ValidNestedRectangularLoops,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_triangular_nested_loops(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let acc = fresh_lower(rng, &mut used, "tri");
    let i_var = fresh_lower(rng, &mut used, "outer");
    let j_var = fresh_lower(rng, &mut used, "inner");
    let k_var = fresh_lower(rng, &mut used, "zero_trip");
    let prod = fresh_lower(rng, &mut used, "prod");
    let step_v = fresh_lower(rng, &mut used, "step");

    let start = rng.range_i128(0, 2);
    let end = start + rng.range_i128(3, 7);
    let init = rng.range_i128(1, 20);
    let offset = rng.range_i128(1, 9);
    let include_empty_trip = rng.next_usize(2) == 0;

    let mut expected = init;
    for i in start..end {
        for j in start..i {
            let p = (i + 1) * (j + 1);
            let step = if p > offset { p + offset } else { p + 1 };
            expected += step;
        }
    }

    let empty_loop_snippet = if include_empty_trip {
        format!(
            "\x20   for {k_var} in {end}..{end} {{\n\
             \x20       {acc} = {acc} +? {k_var};\n\
             \x20   }}\n"
        )
    } else {
        String::new()
    };

    let source = format!(
        "fn main() -> Int {{\n\
         \x20   var {acc}: Int = {init};\n\
         \x20   for {i_var} in {start}..{end} {{\n\
         \x20       for {j_var} in {start}..{i_var} {{\n\
         \x20           let {prod} = ({i_var} +? 1) *? ({j_var} +? 1);\n\
         \x20           let {step_v} = if {prod} > {offset} {{\n\
         \x20               {prod} +? {offset}\n\
         \x20           }} else {{\n\
         \x20               {prod} +? 1\n\
         \x20           }};\n\
         \x20           {acc} = {acc} +? {step_v};\n\
         \x20       }}\n\
         \x20   }}\n\
         {empty_loop_snippet}\
         \x20   return {acc};\n\
         }}\n"
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::ValidTriangularNestedLoops,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_loop_helper_chained(seed: u64, rng: &mut SplitMix64) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let inner_fn = fresh_lower(rng, &mut used, "inner_sum");
    let outer_fn = fresh_lower(rng, &mut used, "outer_fold");
    let p_base = fresh_lower(rng, &mut used, "base");
    let p_lim = fresh_lower(rng, &mut used, "lim");
    let p_rounds = fresh_lower(rng, &mut used, "rounds");
    let p_inner = fresh_lower(rng, &mut used, "inner_n");
    let s1 = fresh_lower(rng, &mut used, "s");
    let s2 = fresh_lower(rng, &mut used, "total");
    let i1 = fresh_lower(rng, &mut used, "k");
    let i2 = fresh_lower(rng, &mut used, "r");
    let lim_let = fresh_lower(rng, &mut used, "bound");

    let base_val = rng.range_i128(2, 25);
    let rounds = rng.range_i128(2, 5);
    let inner_n = rng.range_i128(2, 5);
    let mult = rng.range_i128(2, 5);
    let tail_add = rng.range_i128(1, 15);

    let mut expected = 0_i128;
    for r in 0..rounds {
        let mut s = base_val + r;
        for k in 0..inner_n {
            s += (k + 1) * mult;
        }
        expected += s;
    }
    expected += tail_add;

    let source = format!(
        "fn {inner_fn}({p_base}: Int, {p_lim}: Int) -> Int {{\n\
         \x20   var {s1}: Int = {p_base};\n\
         \x20   for {i1} in 0..{p_lim} {{\n\
         \x20       {s1} = {s1} +? (({i1} +? 1) *? {mult});\n\
         \x20   }}\n\
         \x20   return {s1};\n\
         }}\n\n\
         fn {outer_fn}({p_rounds}: Int, {p_inner}: Int) -> Int {{\n\
         \x20   var {s2}: Int = 0;\n\
         \x20   for {i2} in 0..{p_rounds} {{\n\
         \x20       {s2} = {s2} +? {inner_fn}({base_val} +? {i2}, {p_inner});\n\
         \x20   }}\n\
         \x20   return {s2};\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {lim_let} = {inner_n};\n\
         \x20   {outer_fn}({rounds}, {lim_let}) +? {tail_add}\n\
         }}\n"
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::ValidLoopHelperChained,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_loop_record_enum_update(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Mode");
    let rec_name = fresh_upper(rng, &mut used, "Tick");
    let f_val = fresh_lower(rng, &mut used, "val");
    let f_weight = fresh_lower(rng, &mut used, "wt");
    let f_mode = fresh_lower(rng, &mut used, "mode");
    let pick_fn = fresh_lower(rng, &mut used, "pick");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let p_idx = fresh_lower(rng, &mut used, "idx");
    let p_rec = fresh_lower(rng, &mut used, "t");
    let mult_v = fresh_lower(rng, &mut used, "m");
    let acc = fresh_lower(rng, &mut used, "sum");
    let i_var = fresh_lower(rng, &mut used, "i");
    let item_v = fresh_lower(rng, &mut used, "entry");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(1, 6);
    let w1 = rng.range_i128(2, 7);
    let w2 = rng.range_i128(1, 5);
    let base_v = rng.range_i128(5, 30);
    let base_w = rng.range_i128(1, 8);
    let rounds = rng.range_i128(3, 7);
    let init = rng.range_i128(0, 20);

    let mut expected = init;
    for i in 0..rounds {
        let v = base_v + i * 2;
        let wt = base_w + i;
        let m = if i == 0 {
            w0
        } else if i == 1 {
            w1
        } else {
            w2
        };
        expected += v * m + wt;
    }

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f_val}: Int, {f_weight}: Int, {f_mode}: {enum_name} }};\n\n\
         fn {pick_fn}({p_idx}: Int) -> {enum_name} {{\n\
         \x20   if {p_idx} == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if {p_idx} == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}({p_rec}: {rec_name}) -> Int {{\n\
         \x20   let {mult_v} = match {p_rec}.{f_mode} {{\n\
         \x20       {enum_name}.{v0} => {w0},\n\
         \x20       {enum_name}.{v1} => {w1},\n\
         \x20       {enum_name}.{v2} => {w2},\n\
         \x20   }};\n\
         \x20   ({p_rec}.{f_val} *? {mult_v}) +? {p_rec}.{f_weight}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var {acc}: Int = {init};\n\
         \x20   for {i_var} in 0..{rounds} {{\n\
         \x20       let {item_v} = {rec_name} {{\n\
         \x20           {f_val}: {base_v} +? ({i_var} *? 2),\n\
         \x20           {f_weight}: {base_w} +? {i_var},\n\
         \x20           {f_mode}: {pick_fn}({i_var}),\n\
         \x20       }};\n\
         \x20       {acc} = {acc} +? {score_fn}({item_v});\n\
         \x20   }}\n\
         \x20   return {acc};\n\
         }}\n"
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::ValidLoopRecordEnumUpdate,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

fn generate_valid_chained_multistage_loops(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "Pair");
    let f_a = fresh_lower(rng, &mut used, "lo");
    let f_b = fresh_lower(rng, &mut used, "hi");
    let eval_fn = fresh_lower(rng, &mut used, "eval_pair");
    let p_rec = fresh_lower(rng, &mut used, "p");
    let acc = fresh_lower(rng, &mut used, "total");
    let i1_var = fresh_lower(rng, &mut used, "i");
    let i2_var = fresh_lower(rng, &mut used, "r");
    let j_var = fresh_lower(rng, &mut used, "j");
    let k_var = fresh_lower(rng, &mut used, "k");
    let pair_v = fresh_lower(rng, &mut used, "pair");

    let n1 = rng.range_i128(2, 5);
    let n2 = rng.range_i128(2, 4);
    let n3 = rng.range_i128(2, 5);
    let init = rng.range_i128(1, 20);
    let factor = rng.range_i128(2, 5);

    let mut expected = init;
    for i in 0..n1 {
        expected += (i + 1) * factor;
    }
    for i in 0..n2 {
        for j in 0..n3 {
            let a = i + factor;
            let b = j + 1;
            let v = if a >= b { a * 2 + b } else { b * 2 + a };
            expected += v;
        }
    }
    for k in 1..(n1 + 1) {
        expected += k;
    }

    let source = format!(
        "type {rec_name} = {{ {f_a}: Int, {f_b}: Int }};\n\n\
         fn {eval_fn}({p_rec}: {rec_name}) -> Int {{\n\
         \x20   if {p_rec}.{f_a} >= {p_rec}.{f_b} {{\n\
         \x20       ({p_rec}.{f_a} *? 2) +? {p_rec}.{f_b}\n\
         \x20   }} else {{\n\
         \x20       ({p_rec}.{f_b} *? 2) +? {p_rec}.{f_a}\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   var {acc}: Int = {init};\n\
         \x20   for {i1_var} in 0..{n1} {{\n\
         \x20       {acc} = {acc} +? (({i1_var} +? 1) *? {factor});\n\
         \x20   }}\n\
         \x20   for {i2_var} in 0..{n2} {{\n\
         \x20       for {j_var} in 0..{n3} {{\n\
         \x20           let {pair_v} = {rec_name} {{ {f_a}: {i2_var} +? {factor}, {f_b}: {j_var} +? 1 }};\n\
         \x20           {acc} = {acc} +? {eval_fn}({pair_v});\n\
         \x20       }}\n\
         \x20   }}\n\
         \x20   for {k_var} in 1..{n1_plus_1} {{\n\
         \x20       {acc} = {acc} +? {k_var};\n\
         \x20   }}\n\
         \x20   return {acc};\n\
         }}\n",
        n1_plus_1 = n1 + 1
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::ValidChainedMultiStageLoops,
        expect_valid: true,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: Some(expected),
    }
}

// ============================================================================
// Invalid Totality, Recursion, Div-by-Zero & Loop-Bound Generators (40%)
// ============================================================================

fn generate_invalid_direct_recursion(seed: u64, rng: &mut SplitMix64) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let rec_fn = fresh_lower(rng, &mut used, "rec");
    let px = fresh_lower(rng, &mut used, "x");
    let start_n = rng.range_i128(3, 15);
    let step = rng.range_i128(1, 3);

    let source = if rng.next_usize(2) == 0 {
        format!(
            "fn {rec_fn}({px}: Int) -> Int {{\n\
             \x20   if {px} <= 0 {{\n\
             \x20       0\n\
             \x20   }} else {{\n\
             \x20       {rec_fn}({px} -? {step}) +? 1\n\
             \x20   }}\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {rec_fn}({start_n})\n\
             }}\n"
        )
    } else {
        format!(
            "fn {rec_fn}({px}: Int) -> Int {{\n\
             \x20   return {rec_fn}({px} -? {step});\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   return {rec_fn}({start_n});\n\
             }}\n"
        )
    };

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::InvalidDirectRecursion,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_mutual_recursion(seed: u64, rng: &mut SplitMix64) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let fn_a = fresh_lower(rng, &mut used, "ping");
    let fn_b = fresh_lower(rng, &mut used, "pong");
    let px = fresh_lower(rng, &mut used, "x");
    let py = fresh_lower(rng, &mut used, "y");
    let start_n = rng.range_i128(2, 12);

    let source = format!(
        "fn {fn_a}({px}: Int) -> Int {{\n\
         \x20   if {px} <= 0 {{\n\
         \x20       0\n\
         \x20   }} else {{\n\
         \x20       {fn_b}({px} -? 1)\n\
         \x20   }}\n\
         }}\n\n\
         fn {fn_b}({py}: Int) -> Int {{\n\
         \x20   {fn_a}({py} -? 1) +? 1\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_a}({start_n})\n\
         }}\n"
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::InvalidMutualRecursion,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_static_div_by_zero(seed: u64, rng: &mut SplitMix64) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let dividend = rng.range_i128(1, 500);
    let rounds = rng.range_i128(2, 5);
    let acc = fresh_lower(rng, &mut used, "acc");
    let i_var = fresh_lower(rng, &mut used, "i");
    let tmp = fresh_lower(rng, &mut used, "q");

    // Stage 3 THIR checks signatures while Stage 4 MIR intercepts `div(_, 0)` /
    // `checked_div(_, 0)` and rejects with `E-MIR-DIV-ZERO` / `E-MIR-CONST-DIV-ZERO`.
    let helper_name = if rng.next_usize(2) == 0 {
        "div"
    } else {
        "checked_div"
    };

    let source = match rng.next_usize(3) {
        0 => format!(
            "fn {helper_name}(a: Int, b: Int) -> Int {{\n\
             \x20   a +? b\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   let {tmp} = {helper_name}({dividend}, 0);\n\
             \x20   {tmp}\n\
             }}\n"
        ),
        1 => format!(
            "fn {helper_name}(a: Int, b: Int) -> Int {{\n\
             \x20   a +? b\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   var {acc}: Int = 0;\n\
             \x20   for {i_var} in 0..{rounds} {{\n\
             \x20       {acc} = {acc} +? {helper_name}({dividend} +? {i_var}, 0);\n\
             \x20   }}\n\
             \x20   return {acc};\n\
             }}\n"
        ),
        _ => format!(
            "fn {helper_name}(a: Int, b: Int) -> Int {{\n\
             \x20   a +? b\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   if {dividend} > 0 {{\n\
             \x20       {helper_name}({dividend}, 0)\n\
             \x20   }} else {{\n\
             \x20       {dividend}\n\
             \x20   }}\n\
             }}\n"
        ),
    };

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::InvalidStaticDivByZero,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_invalid_loop_range_bounds(seed: u64, rng: &mut SplitMix64) -> GeneratedTotalityCase {
    let mut used = BTreeSet::new();
    let acc = fresh_lower(rng, &mut used, "acc");
    let i_var = fresh_lower(rng, &mut used, "i");
    let bound = rng.range_i128(3, 15);

    let (start_expr, end_expr) = match rng.next_usize(3) {
        0 => ("true".to_string(), bound.to_string()),
        1 => ("0".to_string(), "false".to_string()),
        _ => ("true".to_string(), "false".to_string()),
    };

    let source = format!(
        "fn main() -> Int {{\n\
         \x20   var {acc}: Int = 0;\n\
         \x20   for {i_var} in {start_expr}..{end_expr} {{\n\
         \x20       {acc} = {acc} +? 1;\n\
         \x20   }}\n\
         \x20   return {acc};\n\
         }}\n"
    );

    GeneratedTotalityCase {
        seed,
        kind: TotalityLoopCaseKind::InvalidLoopRangeBounds,
        expect_valid: false,
        source,
        expected_entry: "main".to_string(),
        expected_int_result: None,
    }
}

fn generate_case_for_kind(
    kind: TotalityLoopCaseKind,
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedTotalityCase {
    match kind {
        TotalityLoopCaseKind::ValidSequentialLoops => generate_valid_sequential_loops(seed, rng),
        TotalityLoopCaseKind::ValidNestedRectangularLoops => {
            generate_valid_nested_rectangular_loops(seed, rng)
        }
        TotalityLoopCaseKind::ValidTriangularNestedLoops => {
            generate_valid_triangular_nested_loops(seed, rng)
        }
        TotalityLoopCaseKind::ValidLoopHelperChained => {
            generate_valid_loop_helper_chained(seed, rng)
        }
        TotalityLoopCaseKind::ValidLoopRecordEnumUpdate => {
            generate_valid_loop_record_enum_update(seed, rng)
        }
        TotalityLoopCaseKind::ValidChainedMultiStageLoops => {
            generate_valid_chained_multistage_loops(seed, rng)
        }
        TotalityLoopCaseKind::InvalidDirectRecursion => {
            generate_invalid_direct_recursion(seed, rng)
        }
        TotalityLoopCaseKind::InvalidMutualRecursion => {
            generate_invalid_mutual_recursion(seed, rng)
        }
        TotalityLoopCaseKind::InvalidStaticDivByZero => {
            generate_invalid_static_div_by_zero(seed, rng)
        }
        TotalityLoopCaseKind::InvalidLoopRangeBounds => {
            generate_invalid_loop_range_bounds(seed, rng)
        }
    }
}

/// Deterministically generate `count` bounded-loop totality & WCF `.gift` test cases
/// (~60% valid bounded loops, ~40% invalid recursion / div-by-zero / loop-range bounds).
pub fn generate_totality_loop_corpus(base_seed: u64, count: usize) -> Vec<GeneratedTotalityCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x707A_117E_B00D_F001);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let kind = TotalityLoopCaseKind::ALL[idx % TotalityLoopCaseKind::ALL.len()];
        corpus.push(generate_case_for_kind(kind, case_seed, &mut case_rng));
    }

    corpus
}

// ============================================================================
// 3-Way Totality, Loop & Static WCF Soundness Oracle Harness
// ============================================================================

enum TotalityCaseVerdict {
    ValidPassed {
        fuel_used: u64,
        wcf_upper: u64,
    },
    InvalidRejected,
    WcfViolation {
        reason: String,
        fuel_used: u64,
        wcf_upper: u64,
    },
    Failed(String),
}

fn evaluate_single_totality_case(case: &GeneratedTotalityCase) -> TotalityCaseVerdict {
    let file_name = format!("totality_case_{:016x}.gift", case.seed);
    let crate_name = format!("totality_case_{:016x}", case.seed);

    // Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2).
    match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if !case.expect_valid {
                let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                let matches_expected = match case.kind {
                    TotalityLoopCaseKind::InvalidStaticDivByZero => diags.iter().any(|d| {
                        d.code == ERR_E_MIR_DIV_ZERO
                            || d.code == ERR_E_MIR_CONST_DIV_ZERO
                            || d.code == ERR_E_VER_DIV_ZERO
                            || d.code == ERR_E_LIT_ZERO_DIVISOR
                            || d.code.starts_with(ERR_PREFIX_ARITH)
                    }),
                    TotalityLoopCaseKind::InvalidLoopRangeBounds => {
                        diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH)
                    }
                    TotalityLoopCaseKind::InvalidDirectRecursion
                    | TotalityLoopCaseKind::InvalidMutualRecursion => diags
                        .iter()
                        .any(|d| !d.code.is_empty() && d.code.starts_with("E-")),
                    _ => false,
                };
                return if matches_expected {
                    TotalityCaseVerdict::InvalidRejected
                } else {
                    TotalityCaseVerdict::Failed(format!(
                        "invalid case rejected with unexpected diagnostic codes: {codes:?}"
                    ))
                };
            }
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return TotalityCaseVerdict::Failed(format!(
                "valid case failed spine_check_source: {}",
                rendered.join("; ")
            ));
        }
        Ok(check_report) => {
            if !case.expect_valid {
                // Direct and mutual recursion cycles are rejected by the exact-WCF VM
                // totality/recursion guard (`E-VM-RECURSION-LIMIT`) in Stage 6B if Stage 3
                // permitted monomorphic recursive signatures.
                if matches!(
                    case.kind,
                    TotalityLoopCaseKind::InvalidDirectRecursion
                        | TotalityLoopCaseKind::InvalidMutualRecursion
                ) {
                    return match spine_run_source(&file_name, &case.source, &case.expected_entry) {
                        Err(diags) => {
                            let has_recursion_guard = diags.iter().any(|d| {
                                d.code.starts_with("E-")
                                    && (d.message.contains(ERR_E_VM_RECURSION_LIMIT)
                                        || d.code.contains("RECURSION")
                                        || d.code.contains("STACK"))
                            });
                            if has_recursion_guard {
                                TotalityCaseVerdict::InvalidRejected
                            } else {
                                let rendered: Vec<String> = diags
                                    .iter()
                                    .map(|d| format!("[{}] {}", d.code, d.message))
                                    .collect();
                                TotalityCaseVerdict::Failed(format!(
                                    "recursive case rejected without recursion/stack code: {}",
                                    rendered.join("; ")
                                ))
                            }
                        }
                        Ok(vm_run) => TotalityCaseVerdict::Failed(format!(
                            "recursive case unexpectedly succeeded on VM: {vm_run:?}"
                        )),
                    };
                }
                return TotalityCaseVerdict::Failed(
                    "invalid case unexpectedly passed 6-stage spine_check_source".to_string(),
                );
            }
            if check_report.stages_passed.len() < 4 {
                return TotalityCaseVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
        }
    }

    // Leg 2: Stage 6A Rust-0 codegen must emit `#![forbid(unsafe_code)]` Rust 2024 source.
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return TotalityCaseVerdict::Failed(format!(
                "spine_build_source failed: {}",
                rendered.join("; ")
            ));
        }
    };
    if !built
        .rust_artifact
        .lib_rs
        .contains("#![forbid(unsafe_code)]")
    {
        return TotalityCaseVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
        );
    }
    if !built
        .rust_artifact
        .cargo_toml
        .contains("edition = \"2024\"")
    {
        return TotalityCaseVerdict::Failed(
            "Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string(),
        );
    }
    let expected_fn_sig = format!("pub fn {}", case.expected_entry);
    if !built.rust_artifact.lib_rs.contains(&expected_fn_sig) {
        return TotalityCaseVerdict::Failed(format!(
            "Rust-0 output missing expected entry `{expected_fn_sig}`"
        ));
    }

    // Leg 3: Stage 6B `gift-vm` execution verifying bit-exact `expected_oracle`
    // AND the Static WCF Soundness Theorem (`0 < fuel_used <= wcf_upper`).
    let expected_val = match case.expected_int_result {
        Some(v) => v,
        None => {
            return TotalityCaseVerdict::Failed(
                "valid case missing expected_int_result oracle value".to_string(),
            );
        }
    };

    match spine_run_source(&file_name, &case.source, &case.expected_entry) {
        Ok(vm_run) => {
            if vm_run.fuel_used == 0 || vm_run.fuel_used > vm_run.wcf_upper {
                return TotalityCaseVerdict::WcfViolation {
                    reason: format!(
                        "WCF soundness violation: fuel_used={} vs wcf_upper={}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ),
                    fuel_used: vm_run.fuel_used,
                    wcf_upper: vm_run.wcf_upper,
                };
            }
            match vm_run.value {
                VmVal::Int(actual_val) if actual_val == expected_val => {
                    TotalityCaseVerdict::ValidPassed {
                        fuel_used: vm_run.fuel_used,
                        wcf_upper: vm_run.wcf_upper,
                    }
                }
                VmVal::Int(actual_val) => TotalityCaseVerdict::Failed(format!(
                    "VM result mismatch: expected {expected_val}, got {actual_val}"
                )),
                other => TotalityCaseVerdict::Failed(format!(
                    "VM returned non-Int value: expected Int({expected_val}), got {other:?}"
                )),
            }
        }
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            TotalityCaseVerdict::Failed(format!("spine_run_source failed: {}", rendered.join("; ")))
        }
    }
}

/// Runs the deterministic bounded-loop totality, static `WCF_upper` soundness, and
/// 3-way combinatorial oracle across `count` generated `.gift` programs seeded by `base_seed`.
pub fn run_totality_loop_and_wcf_oracle(base_seed: u64, count: usize) -> TotalityLoopFuzzReport {
    let corpus = generate_totality_loop_corpus(base_seed, count);
    let mut oracle_report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };
    let mut wcf_bounds_verified: usize = 0;
    let mut max_fuel_observed: u64 = 0;
    let mut max_wcf_upper_observed: u64 = 0;
    let mut wcf_violations: Vec<String> = Vec::new();

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_totality_case(case)));

        match outcome {
            Err(_) => {
                oracle_report.panics_caught += 1;
                oracle_report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): compiler panicked",
                    case.seed, case.kind
                ));
            }
            Ok(TotalityCaseVerdict::ValidPassed {
                fuel_used,
                wcf_upper,
            }) => {
                oracle_report.valid_passed += 1;
                wcf_bounds_verified += 1;
                if fuel_used > max_fuel_observed {
                    max_fuel_observed = fuel_used;
                }
                if wcf_upper > max_wcf_upper_observed {
                    max_wcf_upper_observed = wcf_upper;
                }
            }
            Ok(TotalityCaseVerdict::InvalidRejected) => {
                oracle_report.invalid_rejected_with_diag += 1;
            }
            Ok(TotalityCaseVerdict::WcfViolation {
                reason,
                fuel_used,
                wcf_upper,
            }) => {
                if fuel_used > max_fuel_observed {
                    max_fuel_observed = fuel_used;
                }
                if wcf_upper > max_wcf_upper_observed {
                    max_wcf_upper_observed = wcf_upper;
                }
                let msg = format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                );
                wcf_violations.push(msg.clone());
                oracle_report.failures.push(msg);
            }
            Ok(TotalityCaseVerdict::Failed(reason)) => {
                oracle_report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): {reason}",
                    case.seed, case.kind
                ));
            }
        }
    }

    TotalityLoopFuzzReport {
        oracle_report,
        wcf_bounds_verified,
        max_fuel_observed,
        max_wcf_upper_observed,
        wcf_violations,
    }
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Batch
// ============================================================================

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

/// Generates `valid_count` diverse valid bounded-loop `.gift` programs spanning all 6
/// valid loop categories, verifies each on `spine_run_source` (`gift-vm`) including
/// `0 < fuel_used <= wcf_upper`, emits Rust 2024 via `spine_build_source`, compiles all
/// modules together in ONE `rustc --edition 2024 -C opt-level=3 -D warnings` invocation,
/// runs the native binary, and verifies 100% bit-exact parity against `gift-vm`.
pub fn run_totality_loop_live_rustc_batch(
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

    let mut master_rng = SplitMix64::new(base_seed ^ 0x707A_117E_D1FF_2026);
    let mut bundled_rs = String::with_capacity(valid_count * BUF_CAP_2K + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let kind = TotalityLoopCaseKind::VALID_KINDS[idx % TotalityLoopCaseKind::VALID_KINDS.len()];
        let case = generate_case_for_kind(kind, case_seed, &mut case_rng);
        let file_name = format!("totality_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("totality_live_{idx}_{:016x}", case.seed);

        let expected_oracle = match case.expected_int_result {
            Some(v) => v,
            None => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): missing expected_int_result",
                    case.seed, case.kind
                ));
                continue;
            }
        };

        let vm_val = match spine_run_source(&file_name, &case.source, &case.expected_entry) {
            Ok(vm_run) => {
                if vm_run.fuel_used == 0 || vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "case #{idx} (seed=0x{:016x}, kind={:?}): WCF violation fuel_used={} vs wcf_upper={}",
                        case.seed, case.kind, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "case #{idx} (seed=0x{:016x}, kind={:?}): expected VmVal::Int, got {other:?}",
                            case.seed, case.kind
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
                    "case #{idx} (seed=0x{:016x}, kind={:?}): spine_run_source failed: {}",
                    case.seed,
                    case.kind,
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
                    "case #{idx} (seed=0x{:016x}, kind={:?}): spine_build_source failed: {}",
                    case.seed,
                    case.kind,
                    msg.join("; ")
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

    let run_id = TOTALITY_LIVE_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_totality_live_diff_{}_{:016x}_{}_{}",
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

    let rs_path = tmp_dir.join("totality_batch_driver.rs");
    let bin_path = tmp_dir.join("totality_batch_driver_bin");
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
    fn totality_loop_corpus_is_deterministic_and_balanced_60_40() {
        let c1 = generate_totality_loop_corpus(0x2026_707A, 50);
        let c2 = generate_totality_loop_corpus(0x2026_707A, 50);
        assert_eq!(c1, c2);
        assert_eq!(c1.len(), 50);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(valid_count, 30);
        assert_eq!(invalid_count, 20);

        let mut hist: BTreeMap<TotalityLoopCaseKind, usize> = BTreeMap::new();
        for case in &c1 {
            *hist.entry(case.kind).or_insert(0) += 1;
        }
        assert_eq!(hist.len(), TotalityLoopCaseKind::ALL.len());
        for kind in TotalityLoopCaseKind::ALL {
            assert_eq!(hist.get(&kind), Some(&5));
        }
    }

    #[test]
    fn totality_loop_and_wcf_oracle_smoke_8_cases_zero_panics_and_zero_violations() {
        let report = run_totality_loop_and_wcf_oracle(0x2026_707A, 8);
        assert_eq!(report.oracle_report.total_cases, 8);
        assert_eq!(report.oracle_report.panics_caught, 0);
        assert!(
            report.oracle_report.failures.is_empty(),
            "unexpected totality/WCF smoke oracle failures: {:?}",
            report.oracle_report.failures
        );
        assert!(
            report.wcf_violations.is_empty(),
            "unexpected WCF soundness violations: {:?}",
            report.wcf_violations
        );
        assert_eq!(report.wcf_bounds_verified, 6);
        assert_eq!(report.oracle_report.valid_passed, 6);
        assert_eq!(report.oracle_report.invalid_rejected_with_diag, 2);
        assert!(report.max_fuel_observed > 0);
        assert!(report.max_wcf_upper_observed >= report.max_fuel_observed);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn totality_loop_and_wcf_oracle_250_cases_zero_panics_and_zero_violations() {
        let report = run_totality_loop_and_wcf_oracle(0x2026_707A, 250);
        assert_eq!(report.oracle_report.total_cases, 250);
        assert_eq!(report.oracle_report.panics_caught, 0);
        assert!(
            report.oracle_report.failures.is_empty(),
            "unexpected totality/WCF oracle failures: {:?}",
            report.oracle_report.failures
        );
        assert!(
            report.wcf_violations.is_empty(),
            "unexpected WCF soundness violations: {:?}",
            report.wcf_violations
        );
        assert!(
            report.wcf_bounds_verified >= 140,
            "expected at least 140 WCF bounds verified, got {}",
            report.wcf_bounds_verified
        );
        assert_eq!(report.wcf_bounds_verified, 150);
        assert_eq!(report.oracle_report.valid_passed, 150);
        assert_eq!(report.oracle_report.invalid_rejected_with_diag, 100);
        assert!(report.max_fuel_observed > 0);
        assert!(report.max_wcf_upper_observed >= report.max_fuel_observed);
    }

    #[test]
    fn totality_loop_invalid_categories_rejected_cleanly() {
        let mut rng = SplitMix64::new(0xBAD0_C0DE_2026);
        let invalid_kinds = [
            TotalityLoopCaseKind::InvalidDirectRecursion,
            TotalityLoopCaseKind::InvalidMutualRecursion,
            TotalityLoopCaseKind::InvalidStaticDivByZero,
            TotalityLoopCaseKind::InvalidLoopRangeBounds,
        ];

        for kind in invalid_kinds {
            for _ in 0..5 {
                let seed = rng.next_u64();
                let mut case_rng = SplitMix64::new(seed);
                let case = generate_case_for_kind(kind, seed, &mut case_rng);
                assert!(!case.expect_valid);
                match evaluate_single_totality_case(&case) {
                    TotalityCaseVerdict::InvalidRejected => {}
                    TotalityCaseVerdict::Failed(reason) => {
                        panic!("expected InvalidRejected for {kind:?}, got Failed: {reason}");
                    }
                    TotalityCaseVerdict::ValidPassed { .. } => {
                        panic!("invalid case {kind:?} unexpectedly passed");
                    }
                    TotalityCaseVerdict::WcfViolation { reason, .. } => {
                        panic!("invalid case {kind:?} returned WcfViolation: {reason}");
                    }
                }
            }
        }
    }

    #[test]
    fn totality_loop_triangular_nested_loops_preserve_strict_wcf_upper_bound() {
        let mut rng = SplitMix64::new(0x721A_061E_55AA);
        let mut saw_strict_slack = false;

        for _ in 0..10 {
            let seed = rng.next_u64();
            let mut case_rng = SplitMix64::new(seed);
            let case = generate_valid_triangular_nested_loops(seed, &mut case_rng);
            let file_name = format!("tri_{:016x}.gift", seed);
            let vm_run = spine_run_source(&file_name, &case.source, &case.expected_entry)
                .expect("triangular bounded loop should execute cleanly on gift-vm");

            assert_eq!(
                vm_run.value,
                VmVal::Int(case.expected_int_result.expect("expected oracle value"))
            );
            assert!(vm_run.fuel_used > 0);
            assert!(
                vm_run.fuel_used <= vm_run.wcf_upper,
                "fuel_used {} exceeded wcf_upper {}",
                vm_run.fuel_used,
                vm_run.wcf_upper
            );
            if vm_run.fuel_used < vm_run.wcf_upper {
                saw_strict_slack = true;
            }
        }

        assert!(
            saw_strict_slack,
            "expected triangular nested loops to exhibit strict fuel_used < wcf_upper"
        );
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn totality_loop_live_rustc_batch_25_cases_bit_exact_parity() {
        let report = run_totality_loop_live_rustc_batch(0x2026_707A, 25);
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
}
