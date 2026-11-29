// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-Driven Polymorphic & Generic `.gift` Program Fuzzer,
//! Idempotent Generic Call Pre-Normalizer, 3-Way Single-Spine Oracle, and Live
//! `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Batch Differential
//! Verifier.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules (`combinatorial_fuzzer`,
//!   `spine_driver`, `surface_desugarer`, `vm_full_compiler`)
//!
//!   Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//!
//!   Zero `gen` keyword usage (Rust 2024 compliant)
//!
//!   Zero `unused_variables` or `dead_code` warnings under live `rustc -O3 -D warnings`

use crate::combinatorial_fuzzer::{FuzzOracleReport, LiveRustcDiffReport, SplitMix64};
use gift_v1_frontend::rust_codegen_quality_auditor::audit_emitted_rust_artifact;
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
static LIVE_GENERICS_DIFF_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Types
// ============================================================================

/// A single deterministically generated polymorphic/generic `.gift` test case
/// with its validity expectation and exact analytical `i128` oracle value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenericFuzzCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub source: String,
    pub expected_int_result: Option<i128>,
}

// ============================================================================
// Identifier Pools (Guaranteed Keyword-Free & Rust-2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "alpha", "beta", "gamma", "delta", "ledger", "quota", "margin", "tally", "vault", "epoch",
    "nonce", "flux",
];

const UPPER_STEMS: [&str; 10] = [
    "Ledger", "Vault", "Escrow", "Order", "Clearing", "Custody", "Coupon", "Batch", "Pocket",
    "Relay",
];

const VARIANT_STEMS: [&str; 8] = [
    "Credit", "Debit", "Fee", "Rebate", "Settle", "Hold", "Sweep", "Mint",
];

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

#[path = "../harness/corpus_parts/generics_fuzzer_normalizer.rs"]
mod generics_fuzzer_normalizer;

pub use generics_fuzzer_normalizer::normalize_generic_calls_for_spine;

// ============================================================================
// Valid Polymorphic & Generic `.gift` Program Generators (~65% of Corpus)
// ============================================================================

/// Template 1: Single-parameter generics (`id<T>`, `apply_twice<T>`) instantiated
/// across `Int`, `Bool`, nominal `Rec`, and nominal `Kind` using explicit type args,
/// inferred type args, pipes (`|>`), record spreads (`..base`), bounded `for` loops,
/// exhaustive `match`, and checked arithmetic (`+?`, `-?`, `*?`).
fn generate_valid_single_param_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Kind");
    let rec_name = fresh_upper(rng, &mut used, "Rec");
    let f1 = fresh_lower(rng, &mut used, "gross");
    let f2 = fresh_lower(rng, &mut used, "basis");
    let f3 = fresh_lower(rng, &mut used, "tag");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let twice_fn = fresh_lower(rng, &mut used, "apply_twice");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let classify_fn = fresh_lower(rng, &mut used, "classify");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 12);
    let w1 = rng.range_i128(2, 9);
    let w2 = rng.range_i128(1, 15);

    let init_x = rng.range_i128(10, 60);
    let base_g = rng.range_i128(15, 70);
    let base_b = rng.range_i128(5, 40);
    let bump = rng.range_i128(2, 18);
    let rounds = rng.range_i128(3, 6);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, init_x, base_b);
    let bonus = rng.range_i128(3, 25);

    let score_oracle = |v_idx: usize, val: i128| -> i128 {
        match v_idx {
            0 => val + w0,
            1 => val * w1,
            _ => val - w2,
        }
    };

    let mut total = init_x;
    for i in 0..rounds {
        let v_idx = if i == 0 {
            0
        } else if i == 1 {
            1
        } else {
            2
        };
        let step_rec_f1 = base_g + i * bump;
        let step_rec_f2 = base_b + i;
        let upd_f1 = step_rec_f1 + bump;
        let s = score_oracle(v_idx, upd_f1 - step_rec_f2);
        total += s;
    }
    let flag_bonus = if cmp_holds { bonus * 2 } else { bonus };
    let tail_k0 = score_oracle(0, init_x);
    let tail_k1 = score_oracle(1, base_b);
    let tail_k2 = score_oracle(2, bump);
    let expected = total + flag_bonus + tail_k0 + tail_k1 + tail_k2;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {twice_fn}<T>(x: T) -> T {{\n\
         \x20   {id_fn}({id_fn}(x))\n\
         }}\n\n\
         fn {classify_fn}(idx: Int) -> {enum_name} {{\n\
         \x20   if idx == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if idx == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}(k: {enum_name}, val: Int) -> Int {{\n\
         \x20   match k {{\n\
         \x20       {enum_name}.{v0} => val +? {w0},\n\
         \x20       {enum_name}.{v1} => val *? {w1},\n\
         \x20       {enum_name}.{v2} => val -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let start_v = {id_fn}<Int>({init_x});\n\
         \x20   var acc: Int = start_v |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let k_cur = {classify_fn}(i);\n\
         \x20       let r_base = {rec_name} {{ {f1}: {base_g} +? (i *? {bump}), {f2}: {base_b} +? i, {f3}: k_cur }};\n\
         \x20       let r_echo = {twice_fn}<{rec_name}>(r_base);\n\
         \x20       let r_upd = {rec_name} {{ ..r_echo, {f1}: r_echo.{f1} +? {bump} }};\n\
         \x20       let diff = r_upd.{f1} -? r_upd.{f2};\n\
         \x20       let step_s = {score_fn}(r_upd.{f3}, diff);\n\
         \x20       acc = acc +? {id_fn}(step_s);\n\
         \x20   }}\n\
         \x20   let cond_flag = {id_fn}<Bool>(start_v {cmp_op} {base_b});\n\
         \x20   let flag_adj = if {twice_fn}(cond_flag) {{ {bonus} *? 2 }} else {{ {bonus} }};\n\
         \x20   let k0 = {id_fn}<{enum_name}>({enum_name}.{v0});\n\
         \x20   let k1 = {twice_fn}({enum_name}.{v1});\n\
         \x20   let k2 = {enum_name}.{v2} |> {id_fn};\n\
         \x20   let tail = {score_fn}(k0, start_v) +? {score_fn}(k1, {base_b}) +? {score_fn}(k2, {bump});\n\
         \x20   acc +? flag_adj +? tail\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Template 2: Multi-parameter generics (`select_left<A, B>`, `fold_pair<A, B>`)
/// with `_`-prefixed unused type-carrier parameters (zero `unused_variables` warnings
/// under `rustc -D warnings`), explicit & inferred type args, pipes, spreads, and match.
fn generate_valid_multi_param_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Mode");
    let rec_name = fresh_upper(rng, &mut used, "Entry");
    let f1 = fresh_lower(rng, &mut used, "amt");
    let f2 = fresh_lower(rng, &mut used, "fee");
    let f3 = fresh_lower(rng, &mut used, "mode");

    let sel_fn = fresh_lower(rng, &mut used, "select_left");
    let fold_fn = fresh_lower(rng, &mut used, "fold_pair");
    let id_fn = fresh_lower(rng, &mut used, "id");
    let eval_fn = fresh_lower(rng, &mut used, "eval_mode");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(3, 15);
    let w1 = rng.range_i128(2, 8);
    let w2 = rng.range_i128(1, 14);
    let fold_mult = rng.range_i128(2, 5);
    let fold_bias = rng.range_i128(1, 11);

    let x0 = rng.range_i128(12, 80);
    let fee0 = rng.range_i128(2, 20);
    let extra = rng.range_i128(3, 25);
    let rounds = rng.range_i128(2, 5);

    let eval_oracle = |v_idx: usize, amt: i128| -> i128 {
        match v_idx {
            0 => amt + w0,
            1 => amt * w1,
            _ => amt - w2,
        }
    };

    let mut acc = x0;
    for i in 0..rounds {
        let cur_amt = x0 + i * extra;
        let upd_fee = fee0 + i;
        let fold_v = (cur_amt - upd_fee) * fold_mult + fold_bias;
        acc += fold_v;
    }
    let m0 = eval_oracle(0, x0);
    let m1 = eval_oracle(1, fee0 + extra);
    let m2 = eval_oracle(2, x0 + extra);
    let expected = acc + m0 + m1 + m2;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn {fold_fn}<A, B>(_a: A, _b: B, weight: Int) -> Int {{\n\
         \x20   (weight *? {fold_mult}) +? {fold_bias}\n\
         }}\n\n\
         fn {eval_fn}(m: {enum_name}, v: Int) -> Int {{\n\
         \x20   match m {{\n\
         \x20       {enum_name}.{v0} => v +? {w0},\n\
         \x20       {enum_name}.{v1} => v *? {w1},\n\
         \x20       {enum_name}.{v2} => v -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let left_i = {sel_fn}<Int, Bool>({x0}, true);\n\
         \x20   var total: Int = left_i |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let r0 = {rec_name} {{ {f1}: {x0} +? (i *? {extra}), {f2}: {fee0}, {f3}: {enum_name}.{v0} }};\n\
         \x20       let r1 = {sel_fn}(r0, false);\n\
         \x20       let r2 = {rec_name} {{ ..r1, {f2}: r1.{f2} +? i }};\n\
         \x20       let net = r2.{f1} -? r2.{f2};\n\
         \x20       let fp = {fold_fn}<{rec_name}, {enum_name}>(r2, {enum_name}.{v1}, net);\n\
         \x20       total = total +? fp;\n\
         \x20   }}\n\
         \x20   let k0 = {sel_fn}<{enum_name}, Int>({enum_name}.{v0}, {x0});\n\
         \x20   let k1 = {sel_fn}({enum_name}.{v1}, true);\n\
         \x20   let k2 = {enum_name}.{v2} |> {id_fn};\n\
         \x20   let s0 = {eval_fn}(k0, left_i);\n\
         \x20   let s1 = {eval_fn}(k1, {fee0} +? {extra});\n\
         \x20   let s2 = {eval_fn}(k2, {x0} +? {extra});\n\
         \x20   total +? s0 +? s1 +? s2\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Template 3: Generic conditional selector `pick_if<T>(cond: Bool, a: T, b: T) -> T`
/// combined with `id<T>` across `Int`, `Bool`, `Rec`, and `Kind`, exercising all
/// branches, record spreads, bounded loops, and exhaustive match.
fn generate_valid_branching_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Tier");
    let rec_name = fresh_upper(rng, &mut used, "Slot");
    let f1 = fresh_lower(rng, &mut used, "hi");
    let f2 = fresh_lower(rng, &mut used, "lo");
    let f3 = fresh_lower(rng, &mut used, "tier");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let pick_fn = fresh_lower(rng, &mut used, "pick_if");
    let rate_fn = fresh_lower(rng, &mut used, "rate");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 10);
    let w1 = rng.range_i128(2, 7);
    let w2 = rng.range_i128(1, 12);

    let a_val = rng.range_i128(20, 75);
    let b_val = rng.range_i128(10, 65);
    let delta = rng.range_i128(2, 14);
    let rounds = rng.range_i128(2, 5);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, a_val, b_val);

    let rate_oracle = |v_idx: usize, x: i128| -> i128 {
        match v_idx {
            0 => x + w0,
            1 => x * w1,
            _ => x - w2,
        }
    };

    let chosen_int = if cmp_holds { a_val } else { b_val };
    let chosen_bool = cmp_holds;
    let mut acc = chosen_int;
    for i in 0..rounds {
        let is_zero = i == 0;
        let rec_hi = if is_zero { a_val + delta } else { b_val + i };
        let rec_lo = if is_zero { b_val } else { a_val };
        let rec_v = if is_zero { 0 } else { 1 };
        let upd_hi = rec_hi + delta;
        acc += rate_oracle(rec_v, upd_hi + rec_lo);
    }
    let tail_v = if chosen_bool { 0 } else { 2 };
    let expected = acc + rate_oracle(tail_v, chosen_int) + rate_oracle(2, delta);

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {pick_fn}<T>(cond: Bool, a: T, b: T) -> T {{\n\
         \x20   if cond {{\n\
         \x20       a\n\
         \x20   }} else {{\n\
         \x20       b\n\
         \x20   }}\n\
         }}\n\n\
         fn {rate_fn}(t: {enum_name}, x: Int) -> Int {{\n\
         \x20   match t {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let flag = {a_val} {cmp_op} {b_val};\n\
         \x20   let chosen_i = {pick_fn}<Int>(flag, {a_val}, {b_val});\n\
         \x20   let chosen_b = {pick_fn}<Bool>(flag, true, false);\n\
         \x20   var acc: Int = chosen_i |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let r_left = {rec_name} {{ {f1}: {a_val} +? {delta}, {f2}: {b_val}, {f3}: {enum_name}.{v0} }};\n\
         \x20       let r_right = {rec_name} {{ {f1}: {b_val} +? i, {f2}: {a_val}, {f3}: {enum_name}.{v1} }};\n\
         \x20       let r_sel = {pick_fn}<{rec_name}>(i == 0, r_left, r_right);\n\
         \x20       let r_upd = {rec_name} {{ ..r_sel, {f1}: r_sel.{f1} +? {delta} }};\n\
         \x20       acc = acc +? {rate_fn}(r_upd.{f3}, r_upd.{f1} +? r_upd.{f2});\n\
         \x20   }}\n\
         \x20   let k_sel = {pick_fn}(chosen_b, {enum_name}.{v0}, {enum_name}.{v2});\n\
         \x20   let k_tail = {id_fn}<{enum_name}>({enum_name}.{v2});\n\
         \x20   acc +? {rate_fn}(k_sel, chosen_i) +? {rate_fn}(k_tail, {delta})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Template 4: Kitchen-sink polymorphic program combining `id<T>`, `apply_twice<T>`,
/// `select_left<A, B>`, `fold_pair<A, B>`, pipes, record spreads, bounded loops,
/// and exhaustive match over all 3 enum variants.
fn generate_valid_kitchen_sink_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "State");
    let rec_name = fresh_upper(rng, &mut used, "Ticket");
    let f1 = fresh_lower(rng, &mut used, "prin");
    let f2 = fresh_lower(rng, &mut used, "coupon");
    let f3 = fresh_lower(rng, &mut used, "state");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let twice_fn = fresh_lower(rng, &mut used, "apply_twice");
    let sel_fn = fresh_lower(rng, &mut used, "select_left");
    let fold_fn = fresh_lower(rng, &mut used, "fold_pair");
    let score_fn = fresh_lower(rng, &mut used, "score");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(1, 12);
    let w1 = rng.range_i128(2, 6);
    let w2 = rng.range_i128(1, 10);
    let base_p = rng.range_i128(15, 60);
    let base_y = rng.range_i128(5, 30);
    let bump = rng.range_i128(2, 12);
    let rounds = rng.range_i128(2, 5);
    let fold_k = rng.range_i128(2, 4);

    let score_oracle = |v_idx: usize, x: i128| -> i128 {
        match v_idx {
            0 => x + w0,
            1 => x * w1,
            _ => x - w2,
        }
    };

    let mut total = base_p * fold_k;
    for i in 0..rounds {
        let p_i = base_p + i * bump;
        let y_i = base_y + bump;
        let s_i = score_oracle(if i == 0 { 0 } else { 1 }, p_i + y_i);
        total += s_i;
    }
    let tail = score_oracle(2, base_p - base_y) + score_oracle(0, bump);
    let expected = total + tail;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {twice_fn}<T>(x: T) -> T {{\n\
         \x20   {id_fn}({id_fn}(x))\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn {fold_fn}<A, B>(_a: A, _b: B, weight: Int) -> Int {{\n\
         \x20   weight *? {fold_k}\n\
         }}\n\n\
         fn {score_fn}(s: {enum_name}, x: Int) -> Int {{\n\
         \x20   match s {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let seed_i = {fold_fn}<Int, Bool>({base_p}, true, {base_p});\n\
         \x20   var total: Int = seed_i |> {twice_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let st = if i == 0 {{ {enum_name}.{v0} }} else {{ {enum_name}.{v1} }};\n\
         \x20       let r0 = {rec_name} {{ {f1}: {base_p} +? (i *? {bump}), {f2}: {base_y}, {f3}: st }};\n\
         \x20       let r1 = {sel_fn}<{rec_name}, Int>({twice_fn}(r0), i);\n\
         \x20       let r2 = {rec_name} {{ ..r1, {f2}: r1.{f2} +? {bump} }};\n\
         \x20       total = total +? {score_fn}(r2.{f3}, r2.{f1} +? r2.{f2});\n\
         \x20   }}\n\
         \x20   let k_end = {sel_fn}({enum_name}.{v2}, false) |> {id_fn};\n\
         \x20   let k_zero = {id_fn}<{enum_name}>({enum_name}.{v0});\n\
         \x20   total +? {score_fn}(k_end, {base_p} -? {base_y}) +? {score_fn}(k_zero, {bump})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

// ============================================================================
// Invalid Generic `.gift` Program Generators (~35% of Corpus)
// ============================================================================

/// Invalid Case 1: Conflicting type parameter instantiation
/// (`fn must_match<T>(a: T, _b: T) -> T { a }` called as `must_match(10, true)`).
fn generate_invalid_conflicting_type_param(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let fn_name = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 {
        "true"
    } else {
        "false"
    };

    let source = if rng.next_usize(2) == 0 {
        format!(
            "fn {fn_name}<T>(a: T, _b: T) -> T {{\n\
             \x20   a\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {fn_name}({n}, {b_lit})\n\
             }}\n"
        )
    } else {
        let rec_name = fresh_upper(rng, &mut used, "Box");
        let f1 = fresh_lower(rng, &mut used, "val");
        format!(
            "type {rec_name} = {{ {f1}: Int }};\n\n\
             fn {fn_name}<T>(a: T, _b: T) -> T {{\n\
             \x20   a\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   let r = {rec_name} {{ {f1}: {n} }};\n\
             \x20   let out = {fn_name}(r, {n});\n\
             \x20   out.{f1}\n\
             }}\n"
        )
    };

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Case 2: Explicit type argument mismatch (`id<Int>(true)` or `select_left<Int, Bool>(true, 10)`).
fn generate_invalid_explicit_type_arg_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 {
        "true"
    } else {
        "false"
    };

    let source = if rng.next_usize(2) == 0 {
        let id_fn = fresh_lower(rng, &mut used, "id");
        format!(
            "fn {id_fn}<T>(x: T) -> T {{\n\
             \x20   x\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {id_fn}<Int>({b_lit})\n\
             }}\n"
        )
    } else {
        let sel_fn = fresh_lower(rng, &mut used, "select_left");
        format!(
            "fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
             \x20   a\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {sel_fn}<Int, Bool>({b_lit}, {n})\n\
             }}\n"
        )
    };

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Case 3: Arity mismatch on generic function call (`id(1, 2)` or `select_left<Int, Bool>(1)`).
fn generate_invalid_generic_arity_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let n1 = rng.range_i128(1, 100);
    let n2 = rng.range_i128(1, 100);

    let source = match rng.next_usize(3) {
        0 => {
            let id_fn = fresh_lower(rng, &mut used, "id");
            format!(
                "fn {id_fn}<T>(x: T) -> T {{\n\
                 \x20   x\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   {id_fn}({n1}, {n2})\n\
                 }}\n"
            )
        }
        1 => {
            let id_fn = fresh_lower(rng, &mut used, "id");
            format!(
                "fn {id_fn}<T>(x: T) -> T {{\n\
                 \x20   x\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   {id_fn}<Int>({n1}, {n2})\n\
                 }}\n"
            )
        }
        _ => {
            let sel_fn = fresh_lower(rng, &mut used, "select_left");
            format!(
                "fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
                 \x20   a\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   {sel_fn}<Int, Bool>({n1})\n\
                 }}\n"
            )
        }
    };

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

// ============================================================================
// Public Corpus Generator & 3-Way Single-Spine Oracle
// ============================================================================

/// Deterministically generate `count` polymorphic & generic `.gift` programs
/// (~65% valid multi-type generic programs, ~35% invalid generic type/arity mutations).
pub fn generate_generics_corpus(base_seed: u64, count: usize) -> Vec<GenericFuzzCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x6E3E_71C5_A5A5_5A5A);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // 13 valid + 7 invalid per 20 cases => exact 65% valid / 35% invalid balance
        let slot = idx % 20;
        let case = if slot < 13 {
            match slot % 4 {
                0 => generate_valid_single_param_poly(case_seed, &mut case_rng),
                1 => generate_valid_multi_param_poly(case_seed, &mut case_rng),
                2 => generate_valid_branching_poly(case_seed, &mut case_rng),
                _ => generate_valid_kitchen_sink_poly(case_seed, &mut case_rng),
            }
        } else {
            match (slot - 13) % 3 {
                0 => generate_invalid_conflicting_type_param(case_seed, &mut case_rng),
                1 => generate_invalid_explicit_type_arg_mismatch(case_seed, &mut case_rng),
                _ => generate_invalid_generic_arity_mismatch(case_seed, &mut case_rng),
            }
        };
        corpus.push(case);
    }

    corpus
}

enum GenericVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

fn evaluate_single_generic_case(case: &GenericFuzzCase) -> GenericVerdict {
    let file_name = format!("gen_fuzz_{:016x}.gift", case.seed);
    let crate_name = format!("gen_fuzz_{:016x}", case.seed);
    let normalized = normalize_generic_calls_for_spine(&case.source);

    // Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2)
    match spine_check_source(&file_name, &normalized) {
        Err(diags) => {
            if !case.expect_valid {
                let has_type_diag = diags.iter().any(|d| d.code.starts_with("E-TYP-"));
                return if has_type_diag {
                    GenericVerdict::InvalidRejected
                } else {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    GenericVerdict::Failed(format!(
                        "invalid generic case rejected without E-TYP-* code: {codes:?}"
                    ))
                };
            }
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return GenericVerdict::Failed(format!(
                "valid generic case failed spine_check_source: {}",
                rendered.join("; ")
            ));
        }
        Ok(report) => {
            if !case.expect_valid {
                return GenericVerdict::Failed(
                    "invalid generic case unexpectedly passed spine_check_source".to_string(),
                );
            }
            if report.stages_passed.len() < 4 {
                return GenericVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    report.stages_passed
                ));
            }
        }
    }

    // Leg 2: Stage 6A Rust-0 codegen
    let built = match spine_build_source(&crate_name, &file_name, &normalized) {
        Ok(b) => b,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return GenericVerdict::Failed(format!(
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
        return GenericVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]`".to_string(),
        );
    }
    if !built
        .rust_artifact
        .cargo_toml
        .contains("edition = \"2024\"")
    {
        return GenericVerdict::Failed(
            "Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string(),
        );
    }
    if !built.rust_artifact.lib_rs.contains("pub fn main") {
        return GenericVerdict::Failed("Rust-0 output missing `pub fn main`".to_string());
    }

    // Leg 3: Stage 6B full-feature `gift-vm` execution vs analytical `i128` oracle
    if let Some(expected_val) = case.expected_int_result {
        match spine_run_source(&file_name, &normalized, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    return GenericVerdict::Failed(format!(
                        "VM fuel {} exceeded static wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }
                match vm_run.value {
                    VmVal::Int(actual) if actual == expected_val => GenericVerdict::ValidPassed,
                    VmVal::Int(actual) => GenericVerdict::Failed(format!(
                        "VM result mismatch: expected {expected_val}, got {actual}"
                    )),
                    other => GenericVerdict::Failed(format!(
                        "VM returned non-Int value: expected Int({expected_val}), got {other:?}"
                    )),
                }
            }
            Err(diags) => {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                GenericVerdict::Failed(format!("spine_run_source failed: {}", rendered.join("; ")))
            }
        }
    } else {
        GenericVerdict::ValidPassed
    }
}

/// Runs the 3-way single-spine oracle over `count` deterministically generated
/// polymorphic/generic `.gift` programs.
pub fn run_generics_combinatorial_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_generics_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_generic_case(case)));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(GenericVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(GenericVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(GenericVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` Batch Differential Oracle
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

/// Compiles `valid_count` valid polymorphic `.gift` programs via `spine_build_source`,
/// bundles them as `pub mod case_k { ... }` into a single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` binary, executes it, and verifies
/// 100% bit-exact parity across native `rustc -O3`, `gift-vm`, and the analytical `i128` oracle.
pub fn run_generics_live_rustc_differential_batch(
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

    let mut master_rng = SplitMix64::new(base_seed ^ 0xD1FF_6E3E_1234_5678);
    let mut bundled_rs = String::with_capacity(valid_count * 2560 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = match idx % 4 {
            0 => generate_valid_single_param_poly(case_seed, &mut case_rng),
            1 => generate_valid_multi_param_poly(case_seed, &mut case_rng),
            2 => generate_valid_branching_poly(case_seed, &mut case_rng),
            _ => generate_valid_kitchen_sink_poly(case_seed, &mut case_rng),
        };
        let file_name = format!("gen_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("gen_live_{idx}_{:016x}", case.seed);
        let normalized = normalize_generic_calls_for_spine(&case.source);

        let Some(expected_oracle) = case.expected_int_result else {
            report.parity_mismatches.push(format!(
                "case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            ));
            continue;
        };

        let vm_val = match spine_run_source(&file_name, &normalized, "main") {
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

        let built = match spine_build_source(&crate_name, &file_name, &normalized) {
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
        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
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

    let run_id = LIVE_GENERICS_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_generics_live_rustc_diff_{}_{:016x}_{}_{}",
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

    let rs_path = tmp_dir.join("generics_batch_driver.rs");
    let bin_path = tmp_dir.join("generics_batch_driver_bin");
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
// Nested Generics & Generic Records Corpus, 3-Way Oracle, and Live `rustc` Batch
// ============================================================================

/// Valid Nested Template A: Exercises nested generic calls (`id(id(v))`,
/// `select_left(id(v1), id(v2))`), chained pipes into generic functions
/// (`v |> id |> id`), explicit `Pair<Int, Bool> { ... }` -> `PairMonoIntBool`,
/// and inferred `Boxed { ... }` -> `BoxedMonoInt` + `Pair { ... }`.
fn generate_valid_nested_calls_and_pipes(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let sel_fn = fresh_lower(rng, &mut used, "select_left");

    let init_v = rng.range_i128(10, 60);
    let thresh = rng.range_i128(15, 55);
    let bonus = rng.range_i128(3, 25);
    let step_base = rng.range_i128(5, 40);
    let step_mul = rng.range_i128(2, 9);
    let first_mul = rng.range_i128(2, 5);
    let rest_add = rng.range_i128(1, 15);
    let rounds = rng.range_i128(2, 5);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, init_v, thresh);

    let mut acc = if cmp_holds { init_v + bonus } else { init_v };
    for i in 0..rounds {
        let step_v = step_base + i * step_mul;
        let term = if i == 0 {
            step_v * first_mul
        } else {
            step_v + rest_add
        };
        acc += term;
    }

    let source = format!(
        "type Boxed<T> = {{ val: T }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let base_v = {init_v} |> {id_fn} |> {id_fn};\n\
         \x20   let flag = {id_fn}({id_fn}(base_v {cmp_op} {thresh}));\n\
         \x20   let p_exp = Pair<Int, Bool> {{ first: {sel_fn}({id_fn}(base_v), {id_fn}(flag)), second: flag }};\n\
         \x20   let p_echo = {id_fn}({id_fn}(p_exp));\n\
         \x20   var acc: Int = if p_echo.second {{ p_echo.first +? {bonus} }} else {{ p_echo.first }};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let step_v = ({step_base} +? (i *? {step_mul})) |> {id_fn} |> {id_fn};\n\
         \x20       let b_inf = Boxed {{ val: {id_fn}({id_fn}(step_v)) }};\n\
         \x20       let b_echo = {sel_fn}({id_fn}(b_inf), {id_fn}(i));\n\
         \x20       let p_inf = Pair {{ first: b_echo.val, second: i == 0 }};\n\
         \x20       let term = if p_inf.second {{ p_inf.first *? {first_mul} }} else {{ p_inf.first +? {rest_add} }};\n\
         \x20       acc = acc +? term;\n\
         \x20   }}\n\
         \x20   acc\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(acc),
    }
}

/// Valid Nested Template B: Multi-instantiation generic records (`Pair<Int, Enum>`,
/// `Pair<Int, Bool>`, `Boxed<Bool>`, `Boxed<Int>`, `Boxed<Enum>`) with nested
/// `pick_if(flag_box.val, id(p_a), id(p_b))`, pipes, and exhaustive enum match.
fn generate_valid_generic_records_and_enum_poly(
    seed: u64,
    rng: &mut SplitMix64,
) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Kind");
    let id_fn = fresh_lower(rng, &mut used, "id");
    let pick_fn = fresh_lower(rng, &mut used, "pick_if");
    let score_fn = fresh_lower(rng, &mut used, "score");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 12);
    let w1 = rng.range_i128(2, 7);
    let w2 = rng.range_i128(1, 10);
    let a_val = rng.range_i128(15, 70);
    let b_val = rng.range_i128(10, 65);
    let step_v = rng.range_i128(6, 30);
    let delta = rng.range_i128(2, 12);
    let rounds = rng.range_i128(2, 5);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, a_val, b_val);

    let mut total = if cmp_holds { a_val + w0 } else { b_val * w1 };
    for i in 0..rounds {
        let cur = step_v + i * delta;
        let add_v = if i == 0 { cur + w0 } else { cur };
        total += add_v;
    }
    let expected = total + (delta - w2);

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type Boxed<T> = {{ val: T }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {pick_fn}<T>(cond: Bool, a: T, b: T) -> T {{\n\
         \x20   if cond {{\n\
         \x20       a\n\
         \x20   }} else {{\n\
         \x20       b\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}(k: {enum_name}, x: Int) -> Int {{\n\
         \x20   match k {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let p_a = Pair {{ first: {a_val} |> {id_fn} |> {id_fn}, second: {enum_name}.{v0} }};\n\
         \x20   let p_b = Pair<Int, {enum_name}> {{ first: {id_fn}({id_fn}({b_val})), second: {enum_name}.{v1} }};\n\
         \x20   let flag_box = Boxed<Bool> {{ val: {id_fn}({a_val} {cmp_op} {b_val}) }};\n\
         \x20   let chosen = {pick_fn}(flag_box.val, {id_fn}(p_a), {id_fn}(p_b));\n\
         \x20   let tail_box = Boxed {{ val: {enum_name}.{v2} |> {id_fn} |> {id_fn} }};\n\
         \x20   var total: Int = {score_fn}(chosen.second, chosen.first);\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let cur_b = Boxed {{ val: {step_v} +? (i *? {delta}) }};\n\
         \x20       let cur_p = Pair<Int, Bool> {{ first: cur_b.val, second: i == 0 }};\n\
         \x20       let add_v = if cur_p.second {{ cur_p.first +? {w0} }} else {{ cur_p.first }};\n\
         \x20       total = total +? {id_fn}({id_fn}(add_v));\n\
         \x20   }}\n\
         \x20   total +? {score_fn}(tail_box.val, {delta})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Valid Nested Template C: Triple-nested generic calls (`id(id(id(v)))`),
/// nested `select_left(id(v1), select_left(id(v2), id(true)))`, generic record
/// spread (`Pair { ..p0, first: p0.first +? bump }`), nested generic record
/// wrapping (`Boxed { val: p1 }`), and piped generic calls.
fn generate_valid_deep_nested_poly_and_record_spread(
    seed: u64,
    rng: &mut SplitMix64,
) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let sel_fn = fresh_lower(rng, &mut used, "select_left");

    let init_v = rng.range_i128(12, 75);
    let other_v = rng.range_i128(4, 35);
    let bump = rng.range_i128(2, 18);
    let rounds = rng.range_i128(2, 5);

    let mut acc = init_v + bump + bump;
    for i in 0..rounds {
        acc += i + other_v;
    }

    let source = format!(
        "type Boxed<T> = {{ val: T }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let seed_v = {init_v} |> {id_fn} |> {id_fn};\n\
         \x20   let deep_v = {id_fn}({id_fn}({id_fn}(seed_v)));\n\
         \x20   let p0 = Pair {{ first: {sel_fn}({id_fn}(deep_v), {sel_fn}({id_fn}({other_v}), {id_fn}(true))), second: false }};\n\
         \x20   let p1 = Pair {{ ..p0, first: p0.first +? {bump} }};\n\
         \x20   let wrapped = Boxed {{ val: p1 }};\n\
         \x20   let unwrapped = {id_fn}(wrapped.val);\n\
         \x20   var acc: Int = if unwrapped.second {{ unwrapped.first *? 2 }} else {{ unwrapped.first +? {bump} }};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let cur = (i +? {other_v}) |> {id_fn} |> {sel_fn}(true);\n\
         \x20       let b = Boxed<Int> {{ val: cur }};\n\
         \x20       acc = acc +? {id_fn}(b.val);\n\
         \x20   }}\n\
         \x20   acc\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(acc),
    }
}

/// Invalid Nested Case 1: Nested type mismatch `id(must_match(10, true))` -> `E-TYP-MISMATCH`.
fn generate_invalid_nested_type_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let mm_fn = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 {
        "true"
    } else {
        "false"
    };

    let source = format!(
        "fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {mm_fn}<T>(a: T, _b: T) -> T {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {id_fn}({mm_fn}({n}, {b_lit}))\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Nested Case 2: Explicit generic record field type mismatch -> `E-TYP-MISMATCH`.
fn generate_invalid_generic_record_field_mismatch(
    seed: u64,
    rng: &mut SplitMix64,
) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 {
        "true"
    } else {
        "false"
    };

    let source = format!(
        "type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let p = Pair<Int, Bool> {{ first: {b_lit}, second: {n} }};\n\
         \x20   let q = {id_fn}(p);\n\
         \x20   q.first\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Nested Case 3: Piped nested generic call type mismatch
/// (`n |> id |> must_match(true)`) -> `E-TYP-MISMATCH`.
fn generate_invalid_piped_nested_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let mm_fn = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 {
        "true"
    } else {
        "false"
    };

    let source = format!(
        "fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {mm_fn}<T>(a: T, _b: T) -> T {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {n} |> {id_fn} |> {mm_fn}({b_lit})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Deterministically generate `count` nested-generics & generic-records `.gift`
/// programs (~65% valid nested calls, generic records, and pipes; ~35% negative
/// type-mismatch cases rejected with `E-TYP-MISMATCH`).
pub fn generate_nested_generics_and_records_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<GenericFuzzCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x4E57_6E3E_C0DE_5A5A);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // 13 valid + 7 invalid per 20 cases => exact 65% valid / 35% invalid balance
        let slot = idx % 20;
        let case = if slot < 13 {
            match slot % 3 {
                0 => generate_valid_nested_calls_and_pipes(case_seed, &mut case_rng),
                1 => generate_valid_generic_records_and_enum_poly(case_seed, &mut case_rng),
                _ => generate_valid_deep_nested_poly_and_record_spread(case_seed, &mut case_rng),
            }
        } else {
            match (slot - 13) % 3 {
                0 => generate_invalid_nested_type_mismatch(case_seed, &mut case_rng),
                1 => generate_invalid_generic_record_field_mismatch(case_seed, &mut case_rng),
                _ => generate_invalid_piped_nested_mismatch(case_seed, &mut case_rng),
            }
        };
        corpus.push(case);
    }

    corpus
}

/// Runs the 3-way single-spine oracle over `count` deterministically generated
/// nested-generics and generic-records `.gift` programs.
pub fn run_nested_generics_and_records_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_nested_generics_and_records_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_generic_case(case)));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "nested case #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(GenericVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(GenericVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(GenericVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "nested case #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

/// Compiles `valid_count` valid nested-generics & generic-records `.gift` programs
/// via `spine_build_source`, bundles them into a single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` binary, executes it, and verifies
/// 100% bit-exact parity across native `rustc -O3`, `gift-vm`, and the analytical `i128` oracle.
pub fn run_nested_generics_live_rustc_batch(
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

    let mut master_rng = SplitMix64::new(base_seed ^ 0xD1FF_4E57_9876_5432);
    let mut bundled_rs = String::with_capacity(valid_count * 2560 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = match idx % 3 {
            0 => generate_valid_nested_calls_and_pipes(case_seed, &mut case_rng),
            1 => generate_valid_generic_records_and_enum_poly(case_seed, &mut case_rng),
            _ => generate_valid_deep_nested_poly_and_record_spread(case_seed, &mut case_rng),
        };
        let file_name = format!("nested_gen_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("nested_gen_live_{idx}_{:016x}", case.seed);
        let normalized = normalize_generic_calls_for_spine(&case.source);

        let Some(expected_oracle) = case.expected_int_result else {
            report.parity_mismatches.push(format!(
                "nested case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            ));
            continue;
        };

        let vm_val = match spine_run_source(&file_name, &normalized, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "nested case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "nested case #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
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
                    "nested case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &normalized) {
            Ok(b) => b,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "nested case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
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
                "nested case #{idx} (seed=0x{:016x}): generated Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_module(&built.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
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

    let run_id = LIVE_GENERICS_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_nested_generics_live_rustc_diff_{}_{:016x}_{}_{}",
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

    let rs_path = tmp_dir.join("nested_generics_batch_driver.rs");
    let bin_path = tmp_dir.join("nested_generics_batch_driver_bin");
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
                    "nested case #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "nested case #{idx} (seed=0x{seed:016x}): missing native output line for CASE:{idx}"
                ));
            }
        }
    }

    report
}

// ============================================================================
// Generic Enums, Top-Level Effect Handlers & Checked Operators Fuzzer + Oracle
// ============================================================================

/// Deterministically generates a `.gift` program combining:
///
///   Generic unit-variant enum `type Outcome<T, E> = Ok | Err;` in type
///   positions (`Outcome<Int, String>`) and variant expressions/patterns
///   (`Outcome.Ok`, `Outcome.Err`),
///
///   Generic record `type Boxed<T> = { val: T };`,
///
///   Generic helper `fn unwrap_or<T>(b: Boxed<T>, ok: Bool, fallback: T) -> T`,
///
///   `effect Audit { fn tag(x: Int) -> Int; }` with a top-level
///   `handle Audit { fn tag(x: Int) -> Int { x +? k } }` block and
///   `perform Audit.tag(...)` calls,
///
///   Checked integer and boolean operators (`/?`, `%?`, `&&`, `||`, `!`),
/// alongside its independent exact `i128` Rust arithmetic oracle.
fn generate_generic_enum_and_handle_case(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let base_a = rng.range_i128(20, 400);
    let base_b = rng.range_i128(10, 250);
    let divisor = rng.range_i128(2, 19);
    let mod_div = rng.range_i128(2, 17);
    let audit_k = rng.range_i128(1, 29);
    let fallback_v = rng.range_i128(5, 95);
    let thresh_lo = rng.range_i128(10, 120);
    let thresh_hi = rng.range_i128(121, 350);
    let step_inc = rng.range_i128(3, 23);
    let rounds = rng.range_i128(2, 5);
    let use_alt_logic = rng.next_usize(2) == 0;

    // Independent Rust arithmetic oracle
    let quot = base_a / divisor;
    let rem = base_b % mod_div;
    let audited = (quot + rem) + audit_k;
    let in_band = (base_a >= thresh_lo) && (base_a <= thresh_hi);
    let mod_ok = !(rem == 0);
    let ok_flag = if use_alt_logic {
        (in_band || mod_ok) && !(quot < 0)
    } else {
        (in_band && mod_ok) || (quot > fallback_v)
    };
    let picked = if ok_flag { audited } else { fallback_v };
    let mut total = if ok_flag { picked } else { fallback_v + rem };

    for i in 0..rounds {
        let step_num = (base_a + (i * step_inc)) + base_b;
        let step_q = step_num / divisor;
        let step_r = step_num % mod_div;
        let step_tag = (step_q + step_r) + audit_k;
        let step_ok = !((step_r == 0) && (i == 0)) || (step_q >= thresh_lo);
        let step_val = if step_ok { step_tag } else { fallback_v + i };
        let step_contrib = if step_ok { step_val } else { step_val - step_r };
        total += step_contrib;
    }

    let ok_flag_expr = if use_alt_logic {
        "(in_band || mod_ok) && !(quot < 0)".to_string()
    } else {
        format!("(in_band && mod_ok) || (quot > {fallback_v})")
    };

    let source = format!(
        "type Outcome<T, E> = Ok | Err;\n\
         type Boxed<T> = {{ val: T }};\n\n\
         effect Audit {{\n\
         \x20   fn tag(x: Int) -> Int;\n\
         }}\n\n\
         handle Audit {{\n\
         \x20   fn tag(x: Int) -> Int {{\n\
         \x20       x +? {audit_k}\n\
         \x20   }}\n\
         }}\n\n\
         fn unwrap_or<T>(b: Boxed<T>, ok: Bool, fallback: T) -> T {{\n\
         \x20   if ok {{\n\
         \x20       b.val\n\
         \x20   }} else {{\n\
         \x20       fallback\n\
         \x20   }}\n\
         }}\n\n\
         fn classify_outcome(ok: Bool) -> Outcome<Int, String> {{\n\
         \x20   if ok {{\n\
         \x20       Outcome.Ok\n\
         \x20   }} else {{\n\
         \x20       Outcome.Err\n\
         \x20   }}\n\
         }}\n\n\
         fn fold_outcome(o: Outcome<Int, String>, ok_val: Int, err_val: Int) -> Int {{\n\
         \x20   match o {{\n\
         \x20       Outcome.Ok => ok_val,\n\
         \x20       Outcome.Err => err_val,\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let quot = {base_a} /? {divisor};\n\
         \x20   let rem = {base_b} %? {mod_div};\n\
         \x20   let audited = perform Audit.tag(quot +? rem);\n\
         \x20   let in_band = ({base_a} >= {thresh_lo}) && ({base_a} <= {thresh_hi});\n\
         \x20   let mod_ok = !(rem == 0);\n\
         \x20   let ok_flag = {ok_flag_expr};\n\
         \x20   let boxed_v = Boxed<Int> {{ val: audited }};\n\
         \x20   let picked = unwrap_or<Int>(boxed_v, ok_flag, {fallback_v});\n\
         \x20   let status: Outcome<Int, String> = classify_outcome(ok_flag);\n\
         \x20   var total: Int = fold_outcome(status, picked, {fallback_v} +? rem);\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let step_num = ({base_a} +? (i *? {step_inc})) +? {base_b};\n\
         \x20       let step_q = step_num /? {divisor};\n\
         \x20       let step_r = step_num %? {mod_div};\n\
         \x20       let step_tag = perform Audit.tag(step_q +? step_r);\n\
         \x20       let step_ok = !((step_r == 0) && (i == 0)) || (step_q >= {thresh_lo});\n\
         \x20       let step_box = Boxed<Int> {{ val: step_tag }};\n\
         \x20       let step_val = unwrap_or<Int>(step_box, step_ok, {fallback_v} +? i);\n\
         \x20       let step_status: Outcome<Int, String> = if step_ok {{ Outcome.Ok }} else {{ Outcome.Err }};\n\
         \x20       total = total +? fold_outcome(step_status, step_val, step_val -? step_r);\n\
         \x20   }}\n\
         \x20   total\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(total),
    }
}

/// Runs `count` deterministically generated `.gift` programs combining generic
/// enums (`Outcome<T, E>`), generic records (`Boxed<T>`), generic helpers
/// (`unwrap_or<T>`), top-level `handle Audit` + `perform Audit.tag(...)`, and
/// checked/boolean operators (`/?`, `%?`, `&&`, `||`, `!`) through both
/// `spine_build_source` and `spine_run_source`.
///
/// Verifies zero panics, zero diagnostics, a 100% (`10,000 bps`) Phase D Rust
/// codegen quality audit score, bounded VM fuel, and exact agreement with the
/// independent Rust `i128` arithmetic oracle.
pub fn run_generic_enum_and_handle_fuzzer(base_seed: u64, count: usize) -> Result<usize, String> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0xE40C_A0D1_7000_0001);
    let mut passed = 0usize;

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = generate_generic_enum_and_handle_case(case_seed, &mut case_rng);
        let expected_val = case.expected_int_result.ok_or_else(|| {
            format!(
                "case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            )
        })?;
        let file_name = format!("gen_enum_handle_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("gen_enum_handle_{idx}_{:016x}", case.seed);

        let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            let built =
                spine_build_source(&crate_name, &file_name, &case.source).map_err(|diags| {
                    let rendered: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                        .collect();
                    format!(
                        "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                        case.seed,
                        rendered.join("; ")
                    )
                })?;

            if !built.check_report.diagnostics.is_empty() {
                let rendered: Vec<String> = built
                    .check_report
                    .diagnostics
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): non-empty check diagnostics: {}",
                    case.seed,
                    rendered.join("; ")
                ));
            }

            let audit = audit_emitted_rust_artifact(&built.rust_artifact, false);
            if audit.quality_score_bps != 10_000 || !audit.violations.is_empty() {
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): Rust quality audit failed ({} bps, expected 10000 bps): {:?}",
                    case.seed, audit.quality_score_bps, audit.violations
                ));
            }

            let vm_run = spine_run_source(&file_name, &case.source, "main").map_err(|diags| {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                format!(
                    "case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    rendered.join("; ")
                )
            })?;

            if vm_run.fuel_used > vm_run.wcf_upper {
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                    case.seed, vm_run.fuel_used, vm_run.wcf_upper
                ));
            }

            match vm_run.value {
                VmVal::Int(actual) if actual == expected_val => Ok(()),
                VmVal::Int(actual) => Err(format!(
                    "case #{idx} (seed=0x{:016x}): VM oracle mismatch: expected {expected_val}, got {actual}",
                    case.seed
                )),
                other => Err(format!(
                    "case #{idx} (seed=0x{:016x}): VM returned non-Int value: expected Int({expected_val}), got {other:?}",
                    case.seed
                )),
            }
        }));

        match outcome {
            Err(_) => {
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): compiler panicked",
                    case.seed
                ));
            }
            Ok(Err(err)) => return Err(err),
            Ok(Ok(())) => passed += 1,
        }
    }

    Ok(passed)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[path = "../harness/corpus_parts/tests/generics_fuzzer_tests.rs"]
mod tests;
