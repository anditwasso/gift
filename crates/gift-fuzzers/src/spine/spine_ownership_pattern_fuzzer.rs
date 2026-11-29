// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-Driven Maranget Pattern Decision Tree & CFG
//! Ownership/Move Combinatorial Fuzzer & 3-Way Oracle (Stages 3 & 4 Focus).
//!
//! Targets `spine_stage3_thir` (HM type inference, enum/variant checking,
//! immutability checking) and `spine_stage4_mir` (Maranget decision-tree
//! exhaustiveness & redundancy analysis, CFG ownership dataflow, constant
//! folding, and dead-statement removal) through the unified 6-stage
//! `spine_driver` and live `rustc --edition 2024 -C opt-level=3 -D warnings`
//! vs `gift-vm` differential execution.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `SplitMix64` PRNG
//!
//!   Deterministic `BTreeMap`/`BTreeSet` collections only (zero `HashMap`/`HashSet`)
//!
//!   Zero Rust 2024 reserved keyword usage (including `gen`)

const BUF_CAP_2K: usize = 2_048;
use crate::combinatorial_fuzzer::{FuzzOracleReport, LiveRustcDiffReport, SplitMix64};
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::spine_stage4_mir::{ERR_PAT_NON_EXHAUSTIVE, WARN_PAT_REDUNDANT, lower_and_optimize_mir};
use gift_v1_frontend::surface_desugarer::desugar_surface_gift;
use gift_v1_frontend::vm_full_compiler::VmVal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;

const ERR_E_MUT_IMMUTABLE: &str = "E-MUT-IMMUTABLE";
const ERR_E_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";
const ERR_PREFIX_E_PAT: &str = "E-PAT-";
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-local monotonic counter for collision-free temp directories during
/// live `rustc --edition 2024 -C opt-level=3 -D warnings` differential batches.
static OWN_PAT_LIVE_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Corpus & Oracle Types
// ============================================================================

/// A single deterministically generated `.gift` program targeting Stage 3/4
/// Maranget pattern compilation and CFG ownership/mutability invariants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnershipPatternFuzzCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub source: String,
    pub expected_int_result: Option<i128>,
    pub expected_code: Option<String>,
}

// ============================================================================
// Keyword-Free Identifier Pools (Rust 2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "alpha", "beta", "gamma", "delta", "ledger", "quota", "margin", "tally", "vault", "epoch",
    "nonce", "flux",
];

const UPPER_STEMS: [&str; 10] = [
    "Mode", "Tier", "Phase", "Route", "State", "Grade", "Signal", "Policy", "Bucket", "Lane",
];

const PRIMARY_VARIANT_STEMS: [&str; 8] = [
    "Credit", "Debit", "Fee", "Rebate", "Settle", "Hold", "Sweep", "Mint",
];

const SECONDARY_VARIANT_STEMS: [&str; 6] =
    ["Fast", "Batch", "Direct", "Queued", "Urgent", "Manual"];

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

fn make_variants(
    rng: &mut SplitMix64,
    stems: &[&str],
    count: usize,
    suffix_tag: &str,
) -> Vec<String> {
    let offset = rng.next_usize(stems.len());
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let stem = stems[(offset + idx) % stems.len()];
        out.push(format!("{stem}{suffix_tag}{idx}"));
    }
    out
}

fn render_classify_fn(
    fn_name: &str,
    idx_p: &str,
    enum_name: &str,
    variants: &[String],
    use_leading_dot: bool,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "fn {fn_name}({idx_p}: Int) -> {enum_name} {{");
    let last_idx = variants.len() - 1;
    for (idx, vname) in variants.iter().enumerate() {
        let ctor = if use_leading_dot {
            format!(".{vname}")
        } else {
            format!("{enum_name}.{vname}")
        };
        if idx == 0 {
            let _ = writeln!(out, "    if {idx_p} == 0 {{");
            let _ = writeln!(out, "        {ctor}");
        } else if idx < last_idx {
            let _ = writeln!(out, "    }} else if {idx_p} == {idx} {{");
            let _ = writeln!(out, "        {ctor}");
        } else {
            let _ = writeln!(out, "    }} else {{");
            let _ = writeln!(out, "        {ctor}");
            let _ = writeln!(out, "    }}");
        }
    }
    out.push_str("}\n");
    out
}

fn classify_index(i: i128, variant_count: usize) -> usize {
    if i < 0 {
        variant_count - 1
    } else {
        let u = i as usize;
        if u < variant_count {
            u
        } else {
            variant_count - 1
        }
    }
}

fn eval_arm_op(op_kind: usize, base: i128, weight: i128) -> i128 {
    match op_kind % 3 {
        0 => base + weight,
        1 => base * weight,
        _ => base - weight,
    }
}

fn render_arm_op(op_kind: usize, base_p: &str, weight: i128) -> String {
    match op_kind % 3 {
        0 => format!("{base_p} +? {weight}"),
        1 => format!("{base_p} *? {weight}"),
        _ => format!("{base_p} -? {weight}"),
    }
}

// ============================================================================
// Valid Case Generators (~60% of Corpus)
// ============================================================================

/// Valid Case 0: Explicit full variant coverage (3 to 6 variants) with
/// compile-time constant folding and a `for` loop updating mutable `var`.
fn generate_valid_explicit_full_match(seed: u64, rng: &mut SplitMix64) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Kind");
    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "base");
    let total_v = fresh_lower(rng, &mut used, "total");
    let fold_v = fresh_lower(rng, &mut used, "fold");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let cur_k = fresh_lower(rng, &mut used, "cur");
    let step_v = fresh_lower(rng, &mut used, "step");

    let variant_count = 3 + rng.next_usize(4); // 3..=6 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "E");
    let weights: Vec<i128> = (0..variant_count).map(|_| rng.range_i128(2, 12)).collect();

    let c1 = rng.range_i128(4, 30);
    let c2 = rng.range_i128(3, 25);
    let fold_const = c1 + c2;
    let init_acc = rng.range_i128(1, 35);
    let base_start = rng.range_i128(5, 40);
    let rounds = (variant_count as i128).max(3);

    let mut total = init_acc + fold_const;
    for i in 0..rounds {
        let v_idx = classify_index(i, variant_count);
        let b = base_start + i;
        total += eval_arm_op(v_idx, b, weights[v_idx]);
    }

    let classify_src = render_classify_fn(&classify_fn, &idx_p, &enum_name, &variants, false);
    let mut arms = String::new();
    for (idx, vname) in variants.iter().enumerate() {
        let expr = render_arm_op(idx, &base_p, weights[idx]);
        let _ = writeln!(arms, "        {enum_name}.{vname} => {expr},");
    }

    let variant_list = variants.join(" | ");
    let source = format!(
        "type {enum_name} = {variant_list};\n\n\
         {classify_src}\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {fold_v} = {c1} +? {c2};\n\
         \x20   var {total_v}: Int = {init_acc} +? {fold_v};\n\
         \x20   for {loop_i} in 0..{rounds} {{\n\
         \x20       let {cur_k}: {enum_name} = {classify_fn}({loop_i});\n\
         \x20       let {step_v} = {score_fn}({cur_k}, {base_start} +? {loop_i});\n\
         \x20       {total_v} = {total_v} +? {step_v};\n\
         \x20   }}\n\
         \x20   return {total_v};\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(total),
        expected_code: None,
    }
}

/// Valid Case 1: Or-pattern grouping (`Kind.V0 | Kind.V1 => ..., Kind.V2 | Kind.V3 => ...`)
/// across 4 to 6 variants with constant folding and mutable `var` loop accumulation.
fn generate_valid_or_pattern_grouping(seed: u64, rng: &mut SplitMix64) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "OrKind");
    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "base");
    let total_v = fresh_lower(rng, &mut used, "total");
    let fold_v = fresh_lower(rng, &mut used, "fold");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let cur_k = fresh_lower(rng, &mut used, "cur");

    let variant_count = 4 + rng.next_usize(3); // 4..=6 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "O");

    let w_g0 = rng.range_i128(3, 20);
    let w_g1 = rng.range_i128(2, 7);
    let w_g2 = rng.range_i128(1, 18);

    let c1 = rng.range_i128(2, 15);
    let c2 = rng.range_i128(2, 9);
    let fold_const = c1 * c2;
    let init_acc = rng.range_i128(0, 30);
    let base_val = rng.range_i128(10, 45);
    let rounds = variant_count as i128;

    let mut total = init_acc + fold_const;
    for i in 0..rounds {
        let v_idx = classify_index(i, variant_count);
        let b = base_val + i;
        let step = if v_idx < 2 {
            b + w_g0
        } else if v_idx < 4 {
            b * w_g1
        } else {
            b - w_g2
        };
        total += step;
    }

    let classify_src = render_classify_fn(&classify_fn, &idx_p, &enum_name, &variants, false);
    let mut arms = String::new();
    let _ = writeln!(
        arms,
        "        {enum_name}.{} | {enum_name}.{} => {base_p} +? {w_g0},",
        variants[0], variants[1]
    );
    let _ = writeln!(
        arms,
        "        {enum_name}.{} | {enum_name}.{} => {base_p} *? {w_g1},",
        variants[2], variants[3]
    );
    if variant_count == 5 {
        let _ = writeln!(
            arms,
            "        {enum_name}.{} => {base_p} -? {w_g2},",
            variants[4]
        );
    } else if variant_count == 6 {
        let _ = writeln!(
            arms,
            "        {enum_name}.{} | {enum_name}.{} => {base_p} -? {w_g2},",
            variants[4], variants[5]
        );
    }

    let variant_list = variants.join(" | ");
    let source = format!(
        "type {enum_name} = {variant_list};\n\n\
         {classify_src}\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {fold_v} = {c1} *? {c2};\n\
         \x20   var {total_v}: Int = {init_acc} +? {fold_v};\n\
         \x20   for {loop_i} in 0..{rounds} {{\n\
         \x20       let {cur_k}: {enum_name} = {classify_fn}({loop_i});\n\
         \x20       {total_v} = {total_v} +? {score_fn}({cur_k}, {base_val} +? {loop_i});\n\
         \x20   }}\n\
         \x20   return {total_v};\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(total),
        expected_code: None,
    }
}

/// Valid Case 2: Leading-dot `.V0 | .V1` inference in both expressions and
/// exhaustive `match` arms across 3 to 6 variants.
fn generate_valid_leading_dot_or_match(
    seed: u64,
    rng: &mut SplitMix64,
) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "DotKind");
    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "base");
    let fold_v = fresh_lower(rng, &mut used, "fold");
    let total_v = fresh_lower(rng, &mut used, "total");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let cur_k = fresh_lower(rng, &mut used, "cur");
    let seed_k = fresh_lower(rng, &mut used, "init_k");

    let variant_count = 3 + rng.next_usize(4); // 3..=6 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "D");

    let w_pair = rng.range_i128(3, 22);
    let w_rest: Vec<i128> = (0..variant_count).map(|_| rng.range_i128(2, 10)).collect();

    let c1 = rng.range_i128(10, 40);
    let c2 = rng.range_i128(1, 9);
    let fold_const = c1 - c2;
    let base_val = rng.range_i128(8, 36);
    let rounds = variant_count as i128;

    let score_oracle = |v_idx: usize, b: i128| -> i128 {
        if v_idx == 0 || v_idx == 1 {
            b + w_pair
        } else {
            eval_arm_op(v_idx, b, w_rest[v_idx])
        }
    };

    let mut total = fold_const + score_oracle(0, base_val);
    for i in 0..rounds {
        let v_idx = classify_index(i, variant_count);
        total += score_oracle(v_idx, base_val + i);
    }

    let classify_src = render_classify_fn(&classify_fn, &idx_p, &enum_name, &variants, true);
    let mut arms = String::new();
    let _ = writeln!(
        arms,
        "        .{} | .{} => {base_p} +? {w_pair},",
        variants[0], variants[1]
    );
    for (idx, vname) in variants.iter().enumerate().skip(2) {
        let expr = render_arm_op(idx, &base_p, w_rest[idx]);
        let _ = writeln!(arms, "        .{vname} => {expr},");
    }

    let variant_list = variants.join(" | ");
    let first_v = &variants[0];
    let source = format!(
        "type {enum_name} = {variant_list};\n\n\
         {classify_src}\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {fold_v} = {c1} -? {c2};\n\
         \x20   let {seed_k}: {enum_name} = .{first_v};\n\
         \x20   var {total_v}: Int = {fold_v} +? {score_fn}({seed_k}, {base_val});\n\
         \x20   for {loop_i} in 0..{rounds} {{\n\
         \x20       let {cur_k}: {enum_name} = {classify_fn}({loop_i});\n\
         \x20       {total_v} = {total_v} +? {score_fn}({cur_k}, {base_val} +? {loop_i});\n\
         \x20   }}\n\
         \x20   return {total_v};\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(total),
        expected_code: None,
    }
}

/// Valid Case 3: Guarded `when` arm combined with exhaustive multi-variant
/// `match` (3 to 5 variants). Surface desugaring rewrites `P when g => e` into
/// `P => if g { e } else { 0 }`, matched bit-for-bit by the analytical oracle.
fn generate_valid_guarded_when_match(seed: u64, rng: &mut SplitMix64) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "GuardKind");
    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "base");
    let fold_v = fresh_lower(rng, &mut used, "fold");
    let total_v = fresh_lower(rng, &mut used, "total");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let cur_k = fresh_lower(rng, &mut used, "cur");

    let variant_count = 3 + rng.next_usize(3); // 3..=5 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "G");
    let weights: Vec<i128> = (0..variant_count).map(|_| rng.range_i128(2, 11)).collect();

    let thresh = rng.range_i128(12, 28);
    let c1 = rng.range_i128(5, 20);
    let c2 = rng.range_i128(2, 12);
    let fold_const = c1 + c2;
    let base_start = rng.range_i128(10, 26);
    let rounds = (variant_count as i128) + 1;

    let mut total = fold_const;
    for i in 0..rounds {
        let v_idx = classify_index(i, variant_count);
        let b = base_start + i * 2;
        let step = if v_idx == 0 {
            if b >= thresh { b + weights[0] } else { 0 }
        } else {
            eval_arm_op(v_idx, b, weights[v_idx])
        };
        total += step;
    }

    let classify_src = render_classify_fn(&classify_fn, &idx_p, &enum_name, &variants, false);
    let mut arms = String::new();
    let _ = writeln!(
        arms,
        "        {enum_name}.{} when {base_p} >= {thresh} => {base_p} +? {},",
        variants[0], weights[0]
    );
    for (idx, vname) in variants.iter().enumerate().skip(1) {
        let expr = render_arm_op(idx, &base_p, weights[idx]);
        let _ = writeln!(arms, "        {enum_name}.{vname} => {expr},");
    }

    let variant_list = variants.join(" | ");
    let source = format!(
        "type {enum_name} = {variant_list};\n\n\
         {classify_src}\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {fold_v} = {c1} +? {c2};\n\
         \x20   var {total_v}: Int = {fold_v};\n\
         \x20   for {loop_i} in 0..{rounds} {{\n\
         \x20       let {cur_k}: {enum_name} = {classify_fn}({loop_i});\n\
         \x20       {total_v} = {total_v} +? {score_fn}({cur_k}, {base_start} +? ({loop_i} *? 2));\n\
         \x20   }}\n\
         \x20   return {total_v};\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(total),
        expected_code: None,
    }
}

/// Valid Case 4: Nested `match` inside `if`/`else` and inside `for i in 0..rounds`
/// updating two mutable `var` bindings across 4 to 6 variants.
fn generate_valid_nested_if_loop_match(
    seed: u64,
    rng: &mut SplitMix64,
) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "NestKind");
    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let idx_p = fresh_lower(rng, &mut used, "idx");
    let fold_v = fresh_lower(rng, &mut used, "fold");
    let acc_v = fresh_lower(rng, &mut used, "acc");
    let side_v = fresh_lower(rng, &mut used, "side");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let cur_k = fresh_lower(rng, &mut used, "cur");
    let delta_v = fresh_lower(rng, &mut used, "delta");

    let variant_count = 4 + rng.next_usize(3); // 4..=6 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "N");

    let w_hi_a = rng.range_i128(3, 18);
    let w_hi_b = rng.range_i128(2, 9);
    let w_lo_a = rng.range_i128(2, 15);
    let w_lo_b = rng.range_i128(1, 12);

    let c1 = rng.range_i128(3, 18);
    let c2 = rng.range_i128(2, 11);
    let fold_const = c1 * c2;
    let init_acc = rng.range_i128(1, 25);
    let init_side = rng.range_i128(2, 20);
    let rounds = variant_count as i128;
    let pivot = rounds / 2;

    let mut acc = init_acc + fold_const;
    let mut side = init_side;
    for i in 0..rounds {
        let v_idx = classify_index(i, variant_count);
        let delta = if i >= pivot {
            if v_idx < 2 {
                i + w_hi_a
            } else {
                (i + 1) * w_hi_b
            }
        } else if v_idx < 2 {
            w_lo_a + i
        } else {
            w_lo_b + i * 2
        };
        acc += delta;
        side += delta + 1;
    }
    let expected = acc + side;

    let classify_src = render_classify_fn(&classify_fn, &idx_p, &enum_name, &variants, true);

    let tail_or: String = variants[2..]
        .iter()
        .map(|v| format!(".{v}"))
        .collect::<Vec<String>>()
        .join(" | ");

    let variant_list = variants.join(" | ");
    let v0 = &variants[0];
    let v1 = &variants[1];
    let source = format!(
        "type {enum_name} = {variant_list};\n\n\
         {classify_src}\n\
         fn main() -> Int {{\n\
         \x20   let {fold_v} = {c1} *? {c2};\n\
         \x20   var {acc_v}: Int = {init_acc} +? {fold_v};\n\
         \x20   var {side_v}: Int = {init_side};\n\
         \x20   for {loop_i} in 0..{rounds} {{\n\
         \x20       let {cur_k}: {enum_name} = {classify_fn}({loop_i});\n\
         \x20       let {delta_v} = if {loop_i} >= {pivot} {{\n\
         \x20           match {cur_k} {{\n\
         \x20               .{v0} | .{v1} => {loop_i} +? {w_hi_a},\n\
         \x20               {tail_or} => ({loop_i} +? 1) *? {w_hi_b},\n\
         \x20           }}\n\
         \x20       }} else {{\n\
         \x20           match {cur_k} {{\n\
         \x20               .{v0} | .{v1} => {w_lo_a} +? {loop_i},\n\
         \x20               {tail_or} => {w_lo_b} +? ({loop_i} *? 2),\n\
         \x20           }}\n\
         \x20       }};\n\
         \x20       {acc_v} = {acc_v} +? {delta_v};\n\
         \x20       {side_v} = {side_v} +? {delta_v} +? 1;\n\
         \x20   }}\n\
         \x20   {acc_v} +? {side_v}\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
        expected_code: None,
    }
}

/// Valid Case 5: Multi-enum (two independent enums of 3..=5 variants each) with
/// nested `match` inside `match` arms, or-patterns, leading-dot inference, and
/// `for`-loop mutable `var` updates.
fn generate_valid_multi_enum_nested_match(
    seed: u64,
    rng: &mut SplitMix64,
) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_a = fresh_upper(rng, &mut used, "Primary");
    let enum_b = fresh_upper(rng, &mut used, "Lane");
    let cls_a = fresh_lower(rng, &mut used, "cls_a");
    let cls_b = fresh_lower(rng, &mut used, "cls_b");
    let combine_fn = fresh_lower(rng, &mut used, "combine");
    let idx_a = fresh_lower(rng, &mut used, "ia");
    let idx_b = fresh_lower(rng, &mut used, "ib");
    let pa = fresh_lower(rng, &mut used, "a");
    let pb = fresh_lower(rng, &mut used, "b");
    let base_p = fresh_lower(rng, &mut used, "base");
    let fold_v = fresh_lower(rng, &mut used, "fold");
    let acc_v = fresh_lower(rng, &mut used, "acc");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let ka = fresh_lower(rng, &mut used, "ka");
    let kb = fresh_lower(rng, &mut used, "kb");

    let count_a = 3 + rng.next_usize(3); // 3..=5
    let count_b = 3 + rng.next_usize(2); // 3..=4
    let vars_a = make_variants(rng, &PRIMARY_VARIANT_STEMS, count_a, "A");
    let vars_b = make_variants(rng, &SECONDARY_VARIANT_STEMS, count_b, "B");

    let w_a0 = rng.range_i128(2, 14);
    let w_a_rest = rng.range_i128(3, 16);
    let w_b0 = rng.range_i128(2, 8);
    let w_b_rest = rng.range_i128(1, 12);

    let c1 = rng.range_i128(6, 28);
    let c2 = rng.range_i128(2, 10);
    let fold_const = c1 + c2;
    let base_val = rng.range_i128(5, 25);
    let rounds = (count_a.max(count_b)) as i128;

    let mut total = fold_const;
    for i in 0..rounds {
        let ia = classify_index(i, count_a);
        let ib = classify_index(i, count_b);
        let b = base_val + i;
        let inner = if ib == 0 { b * w_b0 } else { b + w_b_rest };
        let step = if ia == 0 || ia == 1 {
            inner + w_a0
        } else {
            inner + w_a_rest
        };
        total += step;
    }

    let cls_a_src = render_classify_fn(&cls_a, &idx_a, &enum_a, &vars_a, false);
    let cls_b_src = render_classify_fn(&cls_b, &idx_b, &enum_b, &vars_b, true);

    let a_tail_or: String = vars_a[2..]
        .iter()
        .map(|v| format!("{enum_a}.{v}"))
        .collect::<Vec<String>>()
        .join(" | ");
    let b_tail_or: String = vars_b[1..]
        .iter()
        .map(|v| format!(".{v}"))
        .collect::<Vec<String>>()
        .join(" | ");

    let list_a = vars_a.join(" | ");
    let list_b = vars_b.join(" | ");
    let va0 = &vars_a[0];
    let va1 = &vars_a[1];
    let vb0 = &vars_b[0];

    let source = format!(
        "type {enum_a} = {list_a};\n\
         type {enum_b} = {list_b};\n\n\
         {cls_a_src}\n\
         {cls_b_src}\n\
         fn {combine_fn}({pa}: {enum_a}, {pb}: {enum_b}, {base_p}: Int) -> Int {{\n\
         \x20   match {pa} {{\n\
         \x20       {enum_a}.{va0} | {enum_a}.{va1} => match {pb} {{\n\
         \x20           .{vb0} => ({base_p} *? {w_b0}) +? {w_a0},\n\
         \x20           {b_tail_or} => ({base_p} +? {w_b_rest}) +? {w_a0},\n\
         \x20       }},\n\
         \x20       {a_tail_or} => match {pb} {{\n\
         \x20           .{vb0} => ({base_p} *? {w_b0}) +? {w_a_rest},\n\
         \x20           {b_tail_or} => ({base_p} +? {w_b_rest}) +? {w_a_rest},\n\
         \x20       }},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let {fold_v} = {c1} +? {c2};\n\
         \x20   var {acc_v}: Int = {fold_v};\n\
         \x20   for {loop_i} in 0..{rounds} {{\n\
         \x20       let {ka}: {enum_a} = {cls_a}({loop_i});\n\
         \x20       let {kb}: {enum_b} = {cls_b}({loop_i});\n\
         \x20       {acc_v} = {acc_v} +? {combine_fn}({ka}, {kb}, {base_val} +? {loop_i});\n\
         \x20   }}\n\
         \x20   return {acc_v};\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(total),
        expected_code: None,
    }
}

// ============================================================================
// Invalid Case Generators (~40% of Corpus)
// ============================================================================

/// Invalid Case 6: Non-exhaustive `match` missing 1 or 2 enum variants.
/// Expected rejection: `E-PAT-NON-EXHAUSTIVE` with `diag.witness.is_some()`
/// naming the missing variant(s).
fn generate_invalid_non_exhaustive_match(
    seed: u64,
    rng: &mut SplitMix64,
) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "MissKind");
    let fn_name = fresh_lower(rng, &mut used, "eval");
    let k_p = fresh_lower(rng, &mut used, "k");

    let variant_count = 3 + rng.next_usize(4); // 3..=6 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "M");
    let drop_count = if variant_count >= 4 {
        1 + rng.next_usize(2) // drop 1 or 2 variants
    } else {
        1
    };
    let kept = &variants[..variant_count - drop_count];
    let use_or_dot = kept.len() >= 2 && rng.next_usize(2) == 1;

    let mut arms = String::new();
    if use_or_dot {
        let a = rng.range_i128(1, 30);
        let _ = writeln!(arms, "        .{} | .{} => {a},", kept[0], kept[1]);
        for v in kept.iter().skip(2) {
            let val = rng.range_i128(1, 30);
            let _ = writeln!(arms, "        .{v} => {val},");
        }
    } else {
        for v in kept {
            let val = rng.range_i128(1, 30);
            let _ = writeln!(arms, "        {enum_name}.{v} => {val},");
        }
    }

    let variant_list = variants.join(" | ");
    let first_v = &variants[0];
    let source = format!(
        "type {enum_name} = {variant_list};\n\n\
         fn {fn_name}({k_p}: {enum_name}) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}({enum_name}.{first_v})\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_code: Some(ERR_PAT_NON_EXHAUSTIVE.to_string()),
    }
}

/// Invalid Case 7: Duplicate enum variant arm in `match`.
/// Stage 4 Maranget decision-tree compilation (`spine_stage4_mir`) detects the
/// shadowed/unreachable arm, records it in `PatternCompileReport::unreachable_arms`,
/// and emits `W-PAT-REDUNDANT`.
fn generate_invalid_duplicate_match_arm(
    seed: u64,
    rng: &mut SplitMix64,
) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "DupKind");
    let fn_name = fresh_lower(rng, &mut used, "eval");
    let k_p = fresh_lower(rng, &mut used, "k");

    let variant_count = 3 + rng.next_usize(3); // 3..=5 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "R");
    let dup_idx = rng.next_usize(variant_count);

    let mut arms = String::new();
    for (idx, vname) in variants.iter().enumerate() {
        let val = rng.range_i128(1, 40);
        let _ = writeln!(arms, "        {enum_name}.{vname} => {val},");
        if idx == dup_idx {
            let shadow_val = rng.range_i128(41, 90);
            let _ = writeln!(arms, "        {enum_name}.{vname} => {shadow_val},");
        }
    }

    let variant_list = variants.join(" | ");
    let first_v = &variants[0];
    let source = format!(
        "type {enum_name} = {variant_list};\n\n\
         fn {fn_name}({k_p}: {enum_name}) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {fn_name}({enum_name}.{first_v})\n\
         }}\n"
    );

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_code: Some(WARN_PAT_REDUNDANT.to_string()),
    }
}

/// Invalid Case 8: Reassigning an immutable `let` binding.
/// Expected rejection: `E-MUT-IMMUTABLE`.
fn generate_invalid_immutable_let_assign(
    seed: u64,
    rng: &mut SplitMix64,
) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let x_v = fresh_lower(rng, &mut used, "x");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let init_val = rng.range_i128(5, 50);
    let next_val = rng.range_i128(51, 120);
    let rounds = rng.range_i128(2, 5);

    let source = match rng.next_usize(3) {
        0 => format!(
            "fn main() -> Int {{\n\
             \x20   let {x_v}: Int = {init_val};\n\
             \x20   {x_v} = {next_val};\n\
             \x20   {x_v}\n\
             }}\n"
        ),
        1 => format!(
            "fn main() -> Int {{\n\
             \x20   let {x_v}: Int = {init_val};\n\
             \x20   for {loop_i} in 0..{rounds} {{\n\
             \x20       {x_v} = {x_v} +? {loop_i};\n\
             \x20   }}\n\
             \x20   {x_v}\n\
             }}\n"
        ),
        _ => format!(
            "fn main() -> Int {{\n\
             \x20   let {x_v}: Int = {init_val};\n\
             \x20   if {init_val} < {next_val} {{\n\
             \x20       {x_v} = {next_val};\n\
             \x20       {x_v}\n\
             \x20   }} else {{\n\
             \x20       {x_v}\n\
             \x20   }}\n\
             }}\n"
        ),
    };

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_code: Some(ERR_E_MUT_IMMUTABLE.to_string()),
    }
}

/// Invalid Case 9: Accessing an unknown enum variant `Kind.GhostVariant`
/// either as an expression or in a `match` arm.
/// Expected rejection: `E-TYP-UNKNOWN-VARIANT`.
fn generate_invalid_unknown_variant(seed: u64, rng: &mut SplitMix64) -> OwnershipPatternFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Kind");
    let fn_name = fresh_lower(rng, &mut used, "eval");
    let k_p = fresh_lower(rng, &mut used, "k");
    let ghost_tag = rng.next_u64() % 1000;
    let ghost_variant = format!("GhostVariant{ghost_tag}");

    let variant_count = 3 + rng.next_usize(3); // 3..=5 variants
    let variants = make_variants(rng, &PRIMARY_VARIANT_STEMS, variant_count, "U");
    let variant_list = variants.join(" | ");

    let mut arms = String::new();
    for (idx, vname) in variants.iter().enumerate() {
        let val = (idx as i128) + 1;
        let _ = writeln!(arms, "        {enum_name}.{vname} => {val},");
    }

    let source = if rng.next_usize(2) == 0 {
        format!(
            "type {enum_name} = {variant_list};\n\n\
             fn {fn_name}({k_p}: {enum_name}) -> Int {{\n\
             \x20   match {k_p} {{\n\
             {arms}\
             \x20   }}\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {fn_name}({enum_name}.{ghost_variant})\n\
             }}\n"
        )
    } else {
        let first_v = &variants[0];
        let ghost_val = rng.range_i128(10, 99);
        format!(
            "type {enum_name} = {variant_list};\n\n\
             fn {fn_name}({k_p}: {enum_name}) -> Int {{\n\
             \x20   match {k_p} {{\n\
             {arms}\
             \x20       {enum_name}.{ghost_variant} => {ghost_val},\n\
             \x20   }}\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {fn_name}({enum_name}.{first_v})\n\
             }}\n"
        )
    };

    OwnershipPatternFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
        expected_code: Some(ERR_E_TYP_UNKNOWN_VARIANT.to_string()),
    }
}

// ============================================================================
// Public Corpus Generator
// ============================================================================

/// Deterministically generate `count` diverse `.gift` programs targeting Stage 3
/// & Stage 4 Maranget pattern compilation and CFG ownership/mutability checks.
///
/// Distribution: 60% valid (6 valid categories) / 40% invalid (4 invalid categories).
pub fn generate_ownership_pattern_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<OwnershipPatternFuzzCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x57A9_E340_0F02_7711);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let item = match idx % 10 {
            0 => generate_valid_explicit_full_match(case_seed, &mut case_rng),
            1 => generate_valid_or_pattern_grouping(case_seed, &mut case_rng),
            2 => generate_valid_leading_dot_or_match(case_seed, &mut case_rng),
            3 => generate_valid_guarded_when_match(case_seed, &mut case_rng),
            4 => generate_valid_nested_if_loop_match(case_seed, &mut case_rng),
            5 => generate_valid_multi_enum_nested_match(case_seed, &mut case_rng),
            6 => generate_invalid_non_exhaustive_match(case_seed, &mut case_rng),
            7 => generate_invalid_duplicate_match_arm(case_seed, &mut case_rng),
            8 => generate_invalid_immutable_let_assign(case_seed, &mut case_rng),
            _ => generate_invalid_unknown_variant(case_seed, &mut case_rng),
        };
        corpus.push(item);
    }

    corpus
}

// ============================================================================
// 3-Way Stage 3/4 Oracle Execution Harness
// ============================================================================

enum CaseVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

/// Extracts all declared enum variant names from a `.gift` source that are
/// omitted from every `match` arm in the source (used to verify witness naming
/// on `E-PAT-NON-EXHAUSTIVE` diagnostics).
fn extract_missing_enum_variants(source: &str) -> Vec<String> {
    let mut declared = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("type ")
            && let Some((_, rhs)) = rest.split_once('=')
        {
            let rhs = rhs.trim().trim_end_matches(';').trim();
            if !rhs.starts_with('{') && rhs.contains('|') {
                for part in rhs.split('|') {
                    let v = part.trim();
                    if !v.is_empty() {
                        declared.push(v.to_string());
                    }
                }
            }
        }
    }

    let mut arm_text = String::new();
    for line in source.lines() {
        if let Some((lhs, _)) = line.split_once("=>") {
            arm_text.push_str(lhs);
            arm_text.push(' ');
        }
    }

    declared
        .into_iter()
        .filter(|v| !arm_text.contains(v.as_str()))
        .collect()
}

fn evaluate_single_case(case: &OwnershipPatternFuzzCase) -> CaseVerdict {
    let file_name = format!("own_pat_{:016x}.gift", case.seed);
    let crate_name = format!("own_pat_{:016x}", case.seed);

    // Special Stage 4 Maranget redundancy check for duplicate enum arms (`W-PAT-REDUNDANT`).
    if !case.expect_valid && case.expected_code.as_deref() == Some(WARN_PAT_REDUNDANT) {
        let canonical = match desugar_surface_gift(&case.source) {
            Ok(rep) => rep.canonical_source,
            Err(_) => case.source.clone(),
        };
        let prog = match gift_v1_frontend::parse(&canonical) {
            Ok(p) => p,
            Err(err) => {
                return CaseVerdict::Failed(format!("duplicate-arm case failed to parse: {err}"));
            }
        };
        match lower_and_optimize_mir(&prog) {
            Ok(mir_prog) => {
                let has_warn = mir_prog.functions.values().any(|f| {
                    f.opt_stats
                        .warnings
                        .iter()
                        .any(|w| w.starts_with(WARN_PAT_REDUNDANT))
                });
                let has_unreachable = mir_prog.functions.values().any(|f| {
                    f.pattern_reports
                        .iter()
                        .any(|r| !r.unreachable_arms.is_empty())
                });
                if !has_warn || !has_unreachable {
                    return CaseVerdict::Failed(format!(
                        "duplicate-arm case did not emit `{WARN_PAT_REDUNDANT}` with non-empty `unreachable_arms`"
                    ));
                }
                // Also verify full 6-stage `spine_check_source` handles it without panicking.
                let _ = spine_check_source(&file_name, &case.source);
                return CaseVerdict::InvalidRejected;
            }
            Err(diags) => {
                let has_pat_err = diags
                    .iter()
                    .any(|d| d.code.starts_with(ERR_PREFIX_E_PAT) || d.code == WARN_PAT_REDUNDANT);
                return if has_pat_err {
                    CaseVerdict::InvalidRejected
                } else {
                    CaseVerdict::Failed(format!(
                        "duplicate-arm case rejected with unexpected MIR diagnostics: {diags:?}"
                    ))
                };
            }
        }
    }

    // Oracle Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2).
    match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if !case.expect_valid {
                if let Some(expected_code) = case.expected_code.as_deref() {
                    let matching_diag = diags.iter().find(|d| d.code == expected_code);
                    let Some(diag) = matching_diag else {
                        let got: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                        return CaseVerdict::Failed(format!(
                            "expected diagnostic `{expected_code}`, got {got:?}"
                        ));
                    };

                    if expected_code == ERR_PAT_NON_EXHAUSTIVE {
                        let Some(witness_text) = diag.witness.as_deref() else {
                            return CaseVerdict::Failed(
                                "non-exhaustive match diagnostic missing `witness`".to_string(),
                            );
                        };
                        let missing = extract_missing_enum_variants(&case.source);
                        if !missing.is_empty()
                            && !missing.iter().any(|m| witness_text.contains(m.as_str()))
                        {
                            return CaseVerdict::Failed(format!(
                                "non-exhaustive match witness `{witness_text}` did not name any missing variant from {missing:?}"
                            ));
                        }

                        // Also confirm Stage 4 Maranget `lower_and_optimize_mir` directly synthesizes
                        // a concrete witness naming the missing variant(s).
                        let canonical = desugar_surface_gift(&case.source)
                            .map(|r| r.canonical_source)
                            .unwrap_or_else(|_| case.source.clone());
                        if let Ok(prog) = gift_v1_frontend::parse(&canonical) {
                            match lower_and_optimize_mir(&prog) {
                                Err(mir_diags) => {
                                    let mir_pat =
                                        mir_diags.iter().find(|d| d.code == ERR_PAT_NON_EXHAUSTIVE);
                                    let Some(md) = mir_pat else {
                                        return CaseVerdict::Failed(
                                            "Stage 4 MIR did not emit E-PAT-NON-EXHAUSTIVE"
                                                .to_string(),
                                        );
                                    };
                                    let Some(mw) = md.witness.as_deref() else {
                                        return CaseVerdict::Failed(
                                            "Stage 4 MIR E-PAT-NON-EXHAUSTIVE missing witness"
                                                .to_string(),
                                        );
                                    };
                                    if !missing.is_empty()
                                        && !missing.iter().any(|m| mw.contains(m.as_str()))
                                    {
                                        return CaseVerdict::Failed(format!(
                                            "Stage 4 MIR witness `{mw}` did not name any missing variant from {missing:?}"
                                        ));
                                    }
                                }
                                Ok(_) => {
                                    return CaseVerdict::Failed(
                                        "Stage 4 MIR unexpectedly accepted non-exhaustive match"
                                            .to_string(),
                                    );
                                }
                            }
                        }
                    }

                    return CaseVerdict::InvalidRejected;
                }

                let has_canonical = diags
                    .iter()
                    .any(|d| !d.code.is_empty() && d.code.starts_with("E-"));
                return if has_canonical {
                    CaseVerdict::InvalidRejected
                } else {
                    CaseVerdict::Failed(
                        "invalid case rejected without canonical E-* diagnostic".to_string(),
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
                return CaseVerdict::Failed(format!(
                    "invalid case (expected {:?}) unexpectedly passed spine_check_source",
                    case.expected_code
                ));
            }
            if check_report.stages_passed.len() < 4 {
                return CaseVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
            if check_report.checked_expr_count == 0 {
                return CaseVerdict::Failed(
                    "valid case reported checked_expr_count == 0".to_string(),
                );
            }
            if check_report.constants_folded == 0 {
                return CaseVerdict::Failed(
                    "valid case reported constants_folded == 0".to_string(),
                );
            }
        }
    }

    // Oracle Leg 2: Stage 6A Rust-0 codegen.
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
    if !built
        .rust_artifact
        .lib_rs
        .contains("#![forbid(unsafe_code)]")
    {
        return CaseVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]` header".to_string(),
        );
    }
    if !built
        .rust_artifact
        .cargo_toml
        .contains("edition = \"2024\"")
    {
        return CaseVerdict::Failed("Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string());
    }
    if !built.rust_artifact.lib_rs.contains("pub fn main") {
        return CaseVerdict::Failed("Rust-0 output missing `pub fn main`".to_string());
    }

    // Oracle Leg 3: Stage 6B `gift-vm` execution vs exact analytical `i128` oracle.
    if let Some(expected_val) = case.expected_int_result {
        match spine_run_source(&file_name, &case.source, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    return CaseVerdict::Failed(format!(
                        "VM fuel {} exceeded static wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }
                match vm_run.value {
                    VmVal::Int(actual) if actual == expected_val => CaseVerdict::ValidPassed,
                    VmVal::Int(actual) => CaseVerdict::Failed(format!(
                        "VM result mismatch: expected {expected_val}, got {actual}"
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

/// Runs the 3-way combinatorial oracle (`spine_check_source`, `spine_build_source`,
/// `spine_run_source`, plus Stage 4 Maranget witness & redundancy verification)
/// across `count` deterministically generated ownership/pattern `.gift` cases.
pub fn run_ownership_pattern_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_ownership_pattern_corpus(base_seed, count);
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
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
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

/// Generates `valid_count` valid ownership & Maranget pattern `.gift` programs
/// spanning all 6 valid categories, executes each on `gift-vm`, emits Rust-0 via
/// `spine_build_source`, compiles all modules in ONE live
/// `rustc --edition 2024 -C opt-level=3 -D warnings` invocation, runs the native
/// binary, and verifies 100% bit-exact parity across native `rustc -O3`,
/// `gift-vm`, and the analytical `i128` oracle.
pub fn run_ownership_pattern_live_rustc_batch(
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

    let mut master_rng = SplitMix64::new(base_seed ^ 0xA41B_77C3_2026_0404);
    let mut bundled_rs = String::with_capacity(valid_count * BUF_CAP_2K + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = match idx % 6 {
            0 => generate_valid_explicit_full_match(case_seed, &mut case_rng),
            1 => generate_valid_or_pattern_grouping(case_seed, &mut case_rng),
            2 => generate_valid_leading_dot_or_match(case_seed, &mut case_rng),
            3 => generate_valid_guarded_when_match(case_seed, &mut case_rng),
            4 => generate_valid_nested_if_loop_match(case_seed, &mut case_rng),
            _ => generate_valid_multi_enum_nested_match(case_seed, &mut case_rng),
        };

        let file_name = format!("own_pat_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("own_pat_live_{idx}_{:016x}", case.seed);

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

    let run_id = OWN_PAT_LIVE_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_own_pat_live_diff_{}_{:016x}_{}_{}",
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

    let rs_path = tmp_dir.join("own_pat_batch_driver.rs");
    let bin_path = tmp_dir.join("own_pat_batch_driver_bin");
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
    use gift_v1_frontend::cfg_dataflow_ownership::{
        CfgNode, CfgOp, ERR_OWN_MOVE_IN_LOOP, ERR_OWN_PARTIAL_MOVE, ERR_OWN_UNINIT,
        ERR_OWN_USE_AFTER_MOVE, analyze_cfg_ownership,
    };
    use gift_v1_frontend::pattern_decision_tree::{
        CtorSig, MatchArm as PatMatchArm, Pat, TypeConstructors, compile_match_arms,
    };

    #[test]
    fn ownership_pattern_corpus_is_deterministic_with_60_40_split() {
        let c1 = generate_ownership_pattern_corpus(0x5014_0010, 50);
        let c2 = generate_ownership_pattern_corpus(0x5014_0010, 50);
        assert_eq!(c1, c2);
        assert_eq!(c1.len(), 50);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(valid_count, 30);
        assert_eq!(invalid_count, 20);

        let codes: BTreeSet<String> = c1.iter().filter_map(|c| c.expected_code.clone()).collect();
        assert!(codes.contains(ERR_PAT_NON_EXHAUSTIVE));
        assert!(codes.contains(WARN_PAT_REDUNDANT));
        assert!(codes.contains(ERR_E_MUT_IMMUTABLE));
        assert!(codes.contains(ERR_E_TYP_UNKNOWN_VARIANT));
    }

    #[test]
    fn ownership_pattern_oracle_smoke_8_cases_zero_panics_and_zero_failures() {
        let report = run_ownership_pattern_oracle(0x5014_0250, 8);
        assert_eq!(report.total_cases, 8);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 8-case ownership/pattern smoke oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 6);
        assert_eq!(report.invalid_rejected_with_diag, 2);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn ownership_pattern_oracle_250_cases_zero_panics_and_zero_failures() {
        let report = run_ownership_pattern_oracle(0x5014_0250, 250);
        assert_eq!(report.total_cases, 250);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 250-case ownership/pattern oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 150);
        assert_eq!(report.invalid_rejected_with_diag, 100);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn ownership_pattern_live_rustc_batch_25_cases_bit_exact_parity() {
        let report = run_ownership_pattern_live_rustc_batch(0x5014_0025, 25);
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
    fn direct_maranget_wildcard_and_cfg_ownership_invariants() {
        // 1. Maranget wildcard catchall (`k < N` explicit variants + `_`) is exhaustive
        //    with zero unreachable arms, while any arm placed after `_` is unreachable.
        let mut ctors = TypeConstructors::new();
        ctors.insert(
            "Kind".to_string(),
            vec![
                CtorSig {
                    name: "V0".to_string(),
                    arity: 0,
                },
                CtorSig {
                    name: "V1".to_string(),
                    arity: 0,
                },
                CtorSig {
                    name: "V2".to_string(),
                    arity: 0,
                },
                CtorSig {
                    name: "V3".to_string(),
                    arity: 0,
                },
            ],
        );

        let wildcard_ok = compile_match_arms(
            "k",
            "Kind",
            &[
                PatMatchArm {
                    pat: Pat::Or(vec![
                        Pat::Ctor {
                            ty: "Kind".to_string(),
                            name: "V0".to_string(),
                            subpats: Vec::new(),
                        },
                        Pat::Ctor {
                            ty: "Kind".to_string(),
                            name: "V1".to_string(),
                            subpats: Vec::new(),
                        },
                    ]),
                    guard: None,
                    body_rust: "10".to_string(),
                },
                PatMatchArm {
                    pat: Pat::Wildcard,
                    guard: None,
                    body_rust: "20".to_string(),
                },
            ],
            &ctors,
        );
        assert!(wildcard_ok.exhaustive);
        assert!(wildcard_ok.missing_witnesses.is_empty());
        assert!(wildcard_ok.unreachable_arms.is_empty());

        let arm_after_wildcard = compile_match_arms(
            "k",
            "Kind",
            &[
                PatMatchArm {
                    pat: Pat::Ctor {
                        ty: "Kind".to_string(),
                        name: "V0".to_string(),
                        subpats: Vec::new(),
                    },
                    guard: None,
                    body_rust: "1".to_string(),
                },
                PatMatchArm {
                    pat: Pat::Wildcard,
                    guard: None,
                    body_rust: "2".to_string(),
                },
                PatMatchArm {
                    pat: Pat::Ctor {
                        ty: "Kind".to_string(),
                        name: "V3".to_string(),
                        subpats: Vec::new(),
                    },
                    guard: None,
                    body_rust: "3".to_string(),
                },
            ],
            &ctors,
        );
        assert!(arm_after_wildcard.exhaustive);
        assert_eq!(arm_after_wildcard.unreachable_arms, vec![2]);

        // 2. CFG ownership fixed-point dataflow rejects use-after-move, move-in-loop,
        //    maybe-uninit branch merge, and partial-move whole use.
        let use_after_move = analyze_cfg_ownership(
            &[CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("buf".to_string()),
                    CfgOp::Init("buf".to_string()),
                    CfgOp::Move("buf".to_string()),
                    CfgOp::Read("buf".to_string()),
                ],
                succs: vec![],
                is_loop_header: false,
            }],
            0,
        );
        assert!(!use_after_move.passed);
        assert!(
            use_after_move
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_OWN_USE_AFTER_MOVE && d.var == "buf")
        );

        let move_in_loop = analyze_cfg_ownership(
            &[
                CfgNode {
                    id: 0,
                    ops: vec![
                        CfgOp::Declare("tok".to_string()),
                        CfgOp::Init("tok".to_string()),
                    ],
                    succs: vec![1],
                    is_loop_header: false,
                },
                CfgNode {
                    id: 1,
                    ops: vec![],
                    succs: vec![2, 3],
                    is_loop_header: true,
                },
                CfgNode {
                    id: 2,
                    ops: vec![CfgOp::Move("tok".to_string())],
                    succs: vec![1],
                    is_loop_header: false,
                },
                CfgNode {
                    id: 3,
                    ops: vec![],
                    succs: vec![],
                    is_loop_header: false,
                },
            ],
            0,
        );
        assert!(!move_in_loop.passed);
        assert!(
            move_in_loop
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_OWN_MOVE_IN_LOOP && d.var == "tok")
        );

        let partial_and_uninit = analyze_cfg_ownership(
            &[CfgNode {
                id: 0,
                ops: vec![
                    CfgOp::Declare("rec".to_string()),
                    CfgOp::Init("rec".to_string()),
                    CfgOp::MoveField("rec".to_string(), "f1".to_string()),
                    CfgOp::Read("rec".to_string()),
                    CfgOp::Declare("ghost".to_string()),
                    CfgOp::Read("ghost".to_string()),
                ],
                succs: vec![],
                is_loop_header: false,
            }],
            0,
        );
        assert!(!partial_and_uninit.passed);
        assert!(
            partial_and_uninit
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_OWN_PARTIAL_MOVE && d.var == "rec")
        );
        assert!(
            partial_and_uninit
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_OWN_UNINIT && d.var == "ghost")
        );
    }

    #[test]
    fn non_exhaustive_witness_names_exact_missing_variants_in_stage3_and_stage4() {
        let src = r#"
            type Route = Alpha | Beta | Gamma | Delta;
            fn eval(r: Route) -> Int {
                match r {
                    .Alpha | .Beta => 10,
                }
            }
            fn main() -> Int {
                eval(.Alpha)
            }
        "#;
        let diags = spine_check_source("witness_test.gift", src).unwrap_err();
        let pat_diag = diags
            .iter()
            .find(|d| d.code == ERR_PAT_NON_EXHAUSTIVE)
            .expect("must emit E-PAT-NON-EXHAUSTIVE");
        let witness = pat_diag
            .witness
            .as_deref()
            .expect("E-PAT-NON-EXHAUSTIVE must carry witness");
        assert!(witness.contains("Gamma"));
        assert!(witness.contains("Delta"));
    }
}
