#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Deterministic Grammar-Guided Multi-File `.gift` Workspace Combinatorial Fuzzer,
//! 3-Way Workspace Oracle, and Live `rustc --edition 2024 -C opt-level=3 -D warnings`
//! vs `gift-vm` Batch Differential Harness.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing `gift-v1-frontend` modules (`spine_workspace_compiler`,
//!   `spine_stage1_cst_hir`, `combinatorial_fuzzer`, `vm_full_compiler`)
//! - Strictly deterministic `SplitMix64` PRNG
//! - Deterministic `BTreeMap` / `BTreeSet` collections only (zero `HashMap` / `HashSet`)
//! - Zero `gen` keyword usage (Rust 2024 compliant)
//! - Zero `#[allow(dead_code)]` in emitted Rust-0 differential batches: every generated
//!   enum variant, record field, and cross-module helper function is constructed and
//!   referenced from `pub fn main() -> Int`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::combinatorial_fuzzer::{LiveRustcDiffReport, SplitMix64};
use crate::spine_driver::UnifiedDiagnostic;
use crate::spine_incremental_salsa_bridge::SpineIncrementalSession;
use crate::spine_stage1_cst_hir::SourceFile;
use crate::spine_workspace_compiler::{compile_workspace_spine, run_workspace_on_vm};
use crate::vm_full_compiler::VmVal;

/// Process-local monotonic counter for collision-free temporary directories during
/// concurrent live `rustc` workspace differential batches.
static WS_LIVE_DIFF_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Workspace Fuzzer & Oracle Types
// ============================================================================

/// A deterministically generated multi-file `.gift` workspace test case and its
/// expected compile/execution oracle verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWorkspaceCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub files: Vec<SourceFile>,
    pub expected_int_result: Option<i128>,
    pub expected_error_prefix: Option<String>,
}

/// Aggregate result of running the 3-way multi-file workspace oracle across a
/// deterministically generated workspace corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceFuzzReport {
    pub total_workspaces: usize,
    pub valid_passed: usize,
    pub invalid_rejected_with_diag: usize,
    pub panics_caught: usize,
    pub failures: Vec<String>,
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
// Valid Multi-File Workspace Generators (2 to 4 `.gift` files)
// ============================================================================

/// Generates a 3-file workspace DAG (`types.gift` -> `engine.gift` -> `app.gift`)
/// exercising cross-module `pub type` enums & records, exhaustive `match`, checked
/// arithmetic (`+?`, `-?`, `*?`), bounded `for` loops with `var`, and `if/else`.
fn generate_valid_three_file_classic(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Tier");
    let rec_name = fresh_upper(rng, &mut used, "Entry");
    let f1 = fresh_lower(rng, &mut used, "gross");
    let f2 = fresh_lower(rng, &mut used, "basis");
    let f3 = fresh_lower(rng, &mut used, "tier");

    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let bias_fn = fresh_lower(rng, &mut used, "seed_bias");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let eval_fn = fresh_lower(rng, &mut used, "eval");
    let accum_fn = fresh_lower(rng, &mut used, "accum");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let bx_p = fresh_lower(rng, &mut used, "x");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "b");
    let rec_p = fresh_lower(rng, &mut used, "rec");
    let adj_v = fresh_lower(rng, &mut used, "adj");
    let scored_v = fresh_lower(rng, &mut used, "scored");

    let start_p = fresh_lower(rng, &mut used, "start");
    let step_p = fresh_lower(rng, &mut used, "step");
    let rounds_p = fresh_lower(rng, &mut used, "rounds");
    let total_v = fresh_lower(rng, &mut used, "total");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let delta_v = fresh_lower(rng, &mut used, "delta");
    let g_v = fresh_lower(rng, &mut used, "g");
    let h_delta_v = fresh_lower(rng, &mut used, "hd");
    let h_v = fresh_lower(rng, &mut used, "h");
    let item_v = fresh_lower(rng, &mut used, "item");

    let batch_v = fresh_lower(rng, &mut used, "batch");
    let closing_v = fresh_lower(rng, &mut used, "closing");
    let tail_v = fresh_lower(rng, &mut used, "tail");

    let variant_count = 3 + rng.next_usize(2); // 3 or 4 variants
    let offset = rng.next_usize(VARIANT_STEMS.len());
    let mut variants = Vec::with_capacity(variant_count);
    for i in 0..variant_count {
        let stem = VARIANT_STEMS[(offset + i) % VARIANT_STEMS.len()];
        variants.push(format!("{stem}{i}"));
    }

    let weights: Vec<i128> = (0..variant_count)
        .map(|_| rng.range_i128(2, 11))
        .collect();
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_cmp(cmp_idx, 0, 0);
    let bonus = rng.range_i128(1, 25);
    let bias_const = rng.range_i128(3, 19);

    let init_acc = rng.range_i128(0, 40);
    let base_gross = rng.range_i128(10, 75);
    let step_inc = rng.range_i128(2, 16);
    let h_scale = rng.range_i128(1, 8);
    let rounds = rng.range_i128(2, 6);

    let close_f1 = rng.range_i128(15, 85);
    let close_f2 = rng.range_i128(5, 55);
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
    let biased_batch = total + bias_const;
    let expected = if tail_is_add {
        biased_batch + closing_score
    } else {
        biased_batch - closing_score
    };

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
            v2 = variants[2],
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
            v3 = variants[3],
        )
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

    let variant_list = variants.join(" | ");
    let close_variant = &variants[close_variant_idx];

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {variant_list};\n\
         pub type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         pub fn {classify_fn}({idx_p}: Int) -> {enum_name} {{\n\
         {classify_body}\n\
         }}\n\n\
         pub fn {bias_fn}({bx_p}: Int) -> Int {{\n\
         \x20   {bx_p} +? {bias_const}\n\
         }}\n"
    );

    let engine_src = format!(
        "module pkg.engine;\n\n\
         use pkg.types;\n\n\
         pub fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         pub fn {eval_fn}({rec_p}: {rec_name}) -> Int {{\n\
         \x20   let {adj_v} = if {rec_p}.{f1} {cmp_op} {rec_p}.{f2} {{\n\
         \x20       {rec_p}.{f1} +? {rec_p}.{f2}\n\
         \x20   }} else {{\n\
         \x20       {rec_p}.{f1} -? {rec_p}.{f2}\n\
         \x20   }};\n\
         \x20   let {scored_v} = {score_fn}({rec_p}.{f3}, {adj_v});\n\
         \x20   {scored_v} +? {bonus}\n\
         }}\n\n\
         pub fn {accum_fn}({start_p}: Int, {step_p}: Int, {rounds_p}: Int) -> Int {{\n\
         \x20   var {total_v}: Int = {init_acc};\n\
         \x20   for {loop_i} in 0..{rounds_p} {{\n\
         \x20       let {delta_v} = {loop_i} *? {step_p};\n\
         \x20       let {g_v} = {start_p} +? {delta_v};\n\
         \x20       let {h_delta_v} = {loop_i} *? {h_scale};\n\
         \x20       let {h_v} = {step_p} +? {h_delta_v};\n\
         \x20       let {item_v} = {rec_name} {{ {f1}: {g_v}, {f2}: {h_v}, {f3}: {classify_fn}({loop_i}) }};\n\
         \x20       {total_v} = {total_v} +? {eval_fn}({item_v});\n\
         \x20   }}\n\
         \x20   return {total_v};\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.engine;\n\n\
         pub fn main() -> Int {{\n\
         \x20   let {batch_v} = {bias_fn}({accum_fn}({base_gross}, {step_inc}, {rounds}));\n\
         \x20   let {closing_v} = {rec_name} {{ {f1}: {close_f1}, {f2}: {close_f2}, {f3}: {enum_name}.{close_variant} }};\n\
         \x20   let {tail_v} = {eval_fn}({closing_v});\n\
         \x20   {batch_v} {tail_op} {tail_v}\n\
         }}\n"
    );

    let types_file = SourceFile {
        path: "src/types.gift".to_string(),
        content: types_src,
    };
    let engine_file = SourceFile {
        path: "src/engine.gift".to_string(),
        content: engine_src,
    };
    let app_file = SourceFile {
        path: "src/app.gift".to_string(),
        content: app_src,
    };

    // Alternate input ordering to exercise deterministic topological DAG sorting.
    let files = if rng.next_usize(2) == 0 {
        vec![app_file, engine_file, types_file]
    } else {
        vec![types_file, engine_file, app_file]
    };

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Generates a 3-file ergonomic workspace DAG (`types.gift` -> `engine.gift` -> `app.gift`)
/// exercising cross-module `|>` pipe chains, bounded `for` loops with `var`, record
/// construction, and exhaustive `match`.
fn generate_valid_three_file_pipe(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Lane");
    let rec_name = fresh_upper(rng, &mut used, "Order");
    let f1 = fresh_lower(rng, &mut used, "amount");
    let f2 = fresh_lower(rng, &mut used, "units");
    let f3 = fresh_lower(rng, &mut used, "lane");

    let pick_fn = fresh_lower(rng, &mut used, "pick_lane");
    let bump_fn = fresh_lower(rng, &mut used, "bump_fee");
    let mult_fn = fresh_lower(rng, &mut used, "lane_mult");
    let price_fn = fresh_lower(rng, &mut used, "price_order");
    let rebate_fn = fresh_lower(rng, &mut used, "apply_rebate");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let x_p = fresh_lower(rng, &mut used, "x");
    let l_p = fresh_lower(rng, &mut used, "lane");
    let r_p = fresh_lower(rng, &mut used, "ord");
    let v_p = fresh_lower(rng, &mut used, "val");
    let m_v = fresh_lower(rng, &mut used, "m");
    let acc_v = fresh_lower(rng, &mut used, "acc");
    let i_v = fresh_lower(rng, &mut used, "i");
    let ord_v = fresh_lower(rng, &mut used, "ord");
    let step_v = fresh_lower(rng, &mut used, "step");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 6);
    let w1 = rng.range_i128(3, 8);
    let w2 = rng.range_i128(1, 5);
    let bump_add = rng.range_i128(5, 25);
    let threshold = rng.range_i128(80, 180);
    let rebate_amt = rng.range_i128(10, 40);

    let init_acc = rng.range_i128(0, 30);
    let base_amt = rng.range_i128(15, 60);
    let step_amt = rng.range_i128(4, 15);
    let base_units = rng.range_i128(2, 9);
    let rounds = rng.range_i128(3, 6);

    let mut expected = init_acc;
    for i in 0..rounds {
        let amt = base_amt + i * step_amt;
        let units = base_units + i;
        let mult = if i == 0 {
            w0
        } else if i == 1 {
            w1
        } else {
            w2
        };
        let raw = amt * mult + units;
        let rebated = if raw > threshold { raw - rebate_amt } else { raw };
        let final_step = rebated + bump_add;
        expected += final_step;
    }

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {v0} | {v1} | {v2};\n\
         pub type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         pub fn {pick_fn}({idx_p}: Int) -> {enum_name} {{\n\
         \x20   if {idx_p} == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if {idx_p} == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         pub fn {bump_fn}({x_p}: Int) -> Int {{\n\
         \x20   {x_p} +? {bump_add}\n\
         }}\n"
    );

    let engine_src = format!(
        "module pkg.engine;\n\n\
         use pkg.types;\n\n\
         pub fn {mult_fn}({l_p}: {enum_name}) -> Int {{\n\
         \x20   match {l_p} {{\n\
         \x20       {enum_name}.{v0} => {w0},\n\
         \x20       {enum_name}.{v1} => {w1},\n\
         \x20       {enum_name}.{v2} => {w2},\n\
         \x20   }}\n\
         }}\n\n\
         pub fn {price_fn}({r_p}: {rec_name}) -> Int {{\n\
         \x20   let {m_v} = {mult_fn}({r_p}.{f3});\n\
         \x20   ({r_p}.{f1} *? {m_v}) +? {r_p}.{f2}\n\
         }}\n\n\
         pub fn {rebate_fn}({v_p}: Int) -> Int {{\n\
         \x20   if {v_p} > {threshold} {{\n\
         \x20       {v_p} -? {rebate_amt}\n\
         \x20   }} else {{\n\
         \x20       {v_p}\n\
         \x20   }}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.engine;\n\n\
         pub fn main() -> Int {{\n\
         \x20   var {acc_v}: Int = {init_acc};\n\
         \x20   for {i_v} in 0..{rounds} {{\n\
         \x20       let {ord_v} = {rec_name} {{\n\
         \x20           {f1}: {base_amt} +? ({i_v} *? {step_amt}),\n\
         \x20           {f2}: {base_units} +? {i_v},\n\
         \x20           {f3}: {pick_fn}({i_v}),\n\
         \x20       }};\n\
         \x20       let {step_v} = {ord_v} |> {price_fn} |> {rebate_fn} |> {bump_fn};\n\
         \x20       {acc_v} = {acc_v} +? {step_v};\n\
         \x20   }}\n\
         \x20   return {acc_v};\n\
         }}\n"
    );

    let files = vec![
        SourceFile {
            path: "src/engine.gift".to_string(),
            content: engine_src,
        },
        SourceFile {
            path: "src/app.gift".to_string(),
            content: app_src,
        },
        SourceFile {
            path: "src/types.gift".to_string(),
            content: types_src,
        },
    ];

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Generates a 4-file diamond DAG (`types.gift` -> `engine.gift` & `policy.gift` -> `app.gift`)
/// testing multi-branch topological resolution and cross-module pipes/matches.
fn generate_valid_four_file_diamond(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Class");
    let rec_name = fresh_upper(rng, &mut used, "Ticket");
    let f1 = fresh_lower(rng, &mut used, "principal");
    let f2 = fresh_lower(rng, &mut used, "spread");
    let f3 = fresh_lower(rng, &mut used, "class");

    let pick_fn = fresh_lower(rng, &mut used, "pick_class");
    let rate_fn = fresh_lower(rng, &mut used, "class_rate");
    let gross_fn = fresh_lower(rng, &mut used, "gross_charge");
    let rebate_fn = fresh_lower(rng, &mut used, "class_rebate");
    let cap_fn = fresh_lower(rng, &mut used, "apply_cap");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let c_p1 = fresh_lower(rng, &mut used, "c");
    let r_p = fresh_lower(rng, &mut used, "t");
    let c_p2 = fresh_lower(rng, &mut used, "c");
    let v_p = fresh_lower(rng, &mut used, "v");

    let sum_v = fresh_lower(rng, &mut used, "sum");
    let i_v = fresh_lower(rng, &mut used, "i");
    let tier_v = fresh_lower(rng, &mut used, "tier");
    let tkt_v = fresh_lower(rng, &mut used, "tkt");
    let net_v = fresh_lower(rng, &mut used, "net");
    let reb_v = fresh_lower(rng, &mut used, "reb");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let r0 = rng.range_i128(2, 6);
    let r1 = rng.range_i128(3, 7);
    let r2 = rng.range_i128(1, 5);
    let reb0 = rng.range_i128(1, 9);
    let reb1 = rng.range_i128(2, 12);
    let reb2 = rng.range_i128(3, 15);
    let cap_limit = rng.range_i128(120, 260);
    let cap_trim = rng.range_i128(5, 25);

    let init_sum = rng.range_i128(5, 35);
    let base_p = rng.range_i128(20, 55);
    let base_s = rng.range_i128(3, 18);
    let rounds = rng.range_i128(3, 5);

    let mut expected = init_sum;
    for i in 0..rounds {
        let p = base_p + i * 7;
        let s = base_s + i * 2;
        let (rate, reb) = if i == 0 {
            (r0, reb0)
        } else if i == 1 {
            (r1, reb1)
        } else {
            (r2, reb2)
        };
        let gross = p * rate + s;
        let capped = if gross > cap_limit { gross - cap_trim } else { gross };
        expected += capped - reb;
    }

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {v0} | {v1} | {v2};\n\
         pub type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         pub fn {pick_fn}({idx_p}: Int) -> {enum_name} {{\n\
         \x20   if {idx_p} == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if {idx_p} == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n"
    );

    let engine_src = format!(
        "module pkg.engine;\n\n\
         use pkg.types;\n\n\
         pub fn {rate_fn}({c_p1}: {enum_name}) -> Int {{\n\
         \x20   match {c_p1} {{\n\
         \x20       {enum_name}.{v0} => {r0},\n\
         \x20       {enum_name}.{v1} => {r1},\n\
         \x20       {enum_name}.{v2} => {r2},\n\
         \x20   }}\n\
         }}\n\n\
         pub fn {gross_fn}({r_p}: {rec_name}) -> Int {{\n\
         \x20   ({r_p}.{f1} *? {rate_fn}({r_p}.{f3})) +? {r_p}.{f2}\n\
         }}\n"
    );

    let policy_src = format!(
        "module pkg.policy;\n\n\
         use pkg.types;\n\n\
         pub fn {rebate_fn}({c_p2}: {enum_name}) -> Int {{\n\
         \x20   match {c_p2} {{\n\
         \x20       {enum_name}.{v0} => {reb0},\n\
         \x20       {enum_name}.{v1} => {reb1},\n\
         \x20       {enum_name}.{v2} => {reb2},\n\
         \x20   }}\n\
         }}\n\n\
         pub fn {cap_fn}({v_p}: Int) -> Int {{\n\
         \x20   if {v_p} > {cap_limit} {{\n\
         \x20       {v_p} -? {cap_trim}\n\
         \x20   }} else {{\n\
         \x20       {v_p}\n\
         \x20   }}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.engine;\n\
         use pkg.policy;\n\n\
         pub fn main() -> Int {{\n\
         \x20   var {sum_v}: Int = {init_sum};\n\
         \x20   for {i_v} in 0..{rounds} {{\n\
         \x20       let {tier_v} = {pick_fn}({i_v});\n\
         \x20       let {tkt_v} = {rec_name} {{\n\
         \x20           {f1}: {base_p} +? ({i_v} *? 7),\n\
         \x20           {f2}: {base_s} +? ({i_v} *? 2),\n\
         \x20           {f3}: {tier_v},\n\
         \x20       }};\n\
         \x20       let {net_v} = {tkt_v} |> {gross_fn} |> {cap_fn};\n\
         \x20       let {reb_v} = {rebate_fn}({tier_v});\n\
         \x20       {sum_v} = {sum_v} +? ({net_v} -? {reb_v});\n\
         \x20   }}\n\
         \x20   return {sum_v};\n\
         }}\n"
    );

    let files = vec![
        SourceFile {
            path: "src/app.gift".to_string(),
            content: app_src,
        },
        SourceFile {
            path: "src/policy.gift".to_string(),
            content: policy_src,
        },
        SourceFile {
            path: "src/engine.gift".to_string(),
            content: engine_src,
        },
        SourceFile {
            path: "src/types.gift".to_string(),
            content: types_src,
        },
    ];

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Generates a 2-file compact workspace DAG (`types.gift` -> `app.gift`) combining
/// cross-module records, enums, exhaustive `match`, pipes, and bounded `for` loops.
fn generate_valid_two_file_compact(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Mode");
    let rec_name = fresh_upper(rng, &mut used, "Cell");
    let f1 = fresh_lower(rng, &mut used, "left");
    let f2 = fresh_lower(rng, &mut used, "right");
    let f3 = fresh_lower(rng, &mut used, "mode");

    let pick_fn = fresh_lower(rng, &mut used, "pick_mode");
    let eval_fn = fresh_lower(rng, &mut used, "eval_cell");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let c_p = fresh_lower(rng, &mut used, "cell");
    let acc_v = fresh_lower(rng, &mut used, "acc");
    let i_v = fresh_lower(rng, &mut used, "i");
    let cur_v = fresh_lower(rng, &mut used, "cur");
    let val_v = fresh_lower(rng, &mut used, "val");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let k0 = rng.range_i128(2, 12);
    let k1 = rng.range_i128(2, 6);
    let k2 = rng.range_i128(1, 10);
    let init_acc = rng.range_i128(1, 25);
    let base_l = rng.range_i128(10, 45);
    let base_r = rng.range_i128(4, 20);
    let rounds = rng.range_i128(3, 6);

    let mut expected = init_acc;
    for i in 0..rounds {
        let l = base_l + i * 3;
        let r = base_r + i;
        let score = if i == 0 {
            l + r + k0
        } else if i == 1 {
            (l - r) * k1
        } else {
            l + r * k2
        };
        expected += score;
    }

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {v0} | {v1} | {v2};\n\
         pub type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         pub fn {pick_fn}({idx_p}: Int) -> {enum_name} {{\n\
         \x20   if {idx_p} == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if {idx_p} == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         pub fn {eval_fn}({c_p}: {rec_name}) -> Int {{\n\
         \x20   match {c_p}.{f3} {{\n\
         \x20       {enum_name}.{v0} => ({c_p}.{f1} +? {c_p}.{f2}) +? {k0},\n\
         \x20       {enum_name}.{v1} => ({c_p}.{f1} -? {c_p}.{f2}) *? {k1},\n\
         \x20       {enum_name}.{v2} => {c_p}.{f1} +? ({c_p}.{f2} *? {k2}),\n\
         \x20   }}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\n\
         pub fn main() -> Int {{\n\
         \x20   var {acc_v}: Int = {init_acc};\n\
         \x20   for {i_v} in 0..{rounds} {{\n\
         \x20       let {cur_v} = {rec_name} {{\n\
         \x20           {f1}: {base_l} +? ({i_v} *? 3),\n\
         \x20           {f2}: {base_r} +? {i_v},\n\
         \x20           {f3}: {pick_fn}({i_v}),\n\
         \x20       }};\n\
         \x20       let {val_v} = {cur_v} |> {eval_fn};\n\
         \x20       {acc_v} = {acc_v} +? {val_v};\n\
         \x20   }}\n\
         \x20   return {acc_v};\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

// ============================================================================
// Invalid Multi-File Workspace Generators (4 Cross-Module Error Categories)
// ============================================================================

/// Category 1: Cross-module private visibility violation (`E-PKG-PRIVATE-ACCESS`).
/// File 1 declares both a `pub fn` (activating strict `Pub` vs `Private` lattice)
/// and a private `fn` (or private `type`), and File 2 explicitly imports the private symbol.
fn generate_invalid_private_visibility(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let pub_fn = fresh_lower(rng, &mut used, "public_api");
    let priv_fn = fresh_lower(rng, &mut used, "secret_calc");
    let x_p = fresh_lower(rng, &mut used, "x");
    let k1 = rng.range_i128(1, 30);
    let k2 = rng.range_i128(2, 20);
    let arg = rng.range_i128(5, 50);

    let types_src = format!(
        "module pkg.vault;\n\n\
         pub fn {pub_fn}({x_p}: Int) -> Int {{\n\
         \x20   {x_p} +? {k1}\n\
         }}\n\n\
         fn {priv_fn}({x_p}: Int) -> Int {{\n\
         \x20   {x_p} *? {k2}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.vault.{priv_fn};\n\n\
         pub fn main() -> Int {{\n\
         \x20   {priv_fn}({arg})\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/vault.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-PKG-".to_string()),
    }
}

/// Category 2: Cyclic module dependency (`E-PKG-CYCLE`), alternating 2-file and
/// 3-file dependency rings.
fn generate_invalid_cyclic_dependency(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let fa = fresh_lower(rng, &mut used, "step_a");
    let fb = fresh_lower(rng, &mut used, "step_b");

    let files = if rng.next_usize(2) == 0 {
        // 2-module cycle: pkg.ring_a -> pkg.ring_b -> pkg.ring_a
        vec![
            SourceFile {
                path: "src/ring_a.gift".to_string(),
                content: format!(
                    "module pkg.ring_a;\nuse pkg.ring_b.{fb};\npub fn {fa}() -> Int {{ {fb}() }}\n"
                ),
            },
            SourceFile {
                path: "src/ring_b.gift".to_string(),
                content: format!(
                    "module pkg.ring_b;\nuse pkg.ring_a.{fa};\npub fn {fb}() -> Int {{ {fa}() }}\n"
                ),
            },
        ]
    } else {
        // 3-module cycle: pkg.ring_a -> pkg.ring_b -> pkg.ring_c -> pkg.ring_a
        let fc = fresh_lower(rng, &mut used, "step_c");
        vec![
            SourceFile {
                path: "src/ring_a.gift".to_string(),
                content: format!(
                    "module pkg.ring_a;\nuse pkg.ring_b.{fb};\npub fn {fa}() -> Int {{ {fb}() }}\n"
                ),
            },
            SourceFile {
                path: "src/ring_b.gift".to_string(),
                content: format!(
                    "module pkg.ring_b;\nuse pkg.ring_c.{fc};\npub fn {fb}() -> Int {{ {fc}() }}\n"
                ),
            },
            SourceFile {
                path: "src/ring_c.gift".to_string(),
                content: format!(
                    "module pkg.ring_c;\nuse pkg.ring_a.{fa};\npub fn {fc}() -> Int {{ {fa}() }}\n"
                ),
            },
        ]
    };

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files,
        expected_int_result: None,
        expected_error_prefix: Some("E-PKG-".to_string()),
    }
}

/// Category 3: Cross-module type or arity mismatch (`E-TYP-*`).
/// File 1 exports a typed `pub fn`, and File 2 passes either a wrong argument type
/// (`Bool` instead of `Int`) or wrong arity (1 arg instead of 2).
fn generate_invalid_cross_module_type_mismatch(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let helper_fn = fresh_lower(rng, &mut used, "combine");
    let p1 = fresh_lower(rng, &mut used, "a");
    let p2 = fresh_lower(rng, &mut used, "b");
    let n1 = rng.range_i128(1, 50);
    let n2 = rng.range_i128(1, 50);

    let engine_src = format!(
        "module pkg.engine;\n\n\
         pub fn {helper_fn}({p1}: Int, {p2}: Int) -> Int {{\n\
         \x20   {p1} +? {p2}\n\
         }}\n"
    );

    let app_body = match rng.next_usize(3) {
        0 => format!("    {helper_fn}(true, {n2})"),
        1 => format!("    {helper_fn}({n1})"),
        _ => format!("    {helper_fn}({n1}, {n2}) == {n1}"),
    };

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.engine;\n\n\
         pub fn main() -> Int {{\n\
         {app_body}\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/engine.gift".to_string(),
                content: engine_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-TYP-".to_string()),
    }
}

/// Category 4: Cross-module non-exhaustive `match` on an imported `pub type` enum
/// (`E-PAT-NON-EXHAUSTIVE`).
fn generate_invalid_cross_module_non_exhaustive(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Status");
    let eval_fn = fresh_lower(rng, &mut used, "score_status");
    let k_p = fresh_lower(rng, &mut used, "s");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);
    let a0 = rng.range_i128(1, 30);
    let a1 = rng.range_i128(1, 30);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {v0} | {v1} | {v2};\n"
    );

    let engine_src = format!(
        "module pkg.engine;\n\n\
         use pkg.types;\n\n\
         pub fn {eval_fn}({k_p}: {enum_name}) -> Int {{\n\
         \x20   match {k_p} {{\n\
         \x20       {enum_name}.{v0} => {a0},\n\
         \x20       {enum_name}.{v1} => {a1},\n\
         \x20   }}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.engine;\n\n\
         pub fn main() -> Int {{\n\
         \x20   {eval_fn}({enum_name}.{v0})\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/engine.gift".to_string(),
                content: engine_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-PAT-".to_string()),
    }
}

// ============================================================================
// Public Corpus Generator
// ============================================================================

/// Deterministically generate `count` multi-file `.gift` workspaces (60% valid
/// 2-to-4 file DAGs, 40% invalid cross-module visibility, cycle, type-mismatch,
/// and non-exhaustive match workspaces).
pub fn generate_workspace_corpus(base_seed: u64, count: usize) -> Vec<GeneratedWorkspaceCase> {
    let mut master_rng = SplitMix64::new(base_seed);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = match idx % 10 {
            0 | 1 => generate_valid_three_file_classic(case_seed, &mut case_rng),
            2 | 3 => generate_valid_three_file_pipe(case_seed, &mut case_rng),
            4 => generate_valid_four_file_diamond(case_seed, &mut case_rng),
            5 => generate_valid_two_file_compact(case_seed, &mut case_rng),
            6 => generate_invalid_private_visibility(case_seed, &mut case_rng),
            7 => generate_invalid_cyclic_dependency(case_seed, &mut case_rng),
            8 => generate_invalid_cross_module_type_mismatch(case_seed, &mut case_rng),
            _ => generate_invalid_cross_module_non_exhaustive(case_seed, &mut case_rng),
        };
        corpus.push(case);
    }

    corpus
}

// ============================================================================
// 3-Way Multi-File Workspace Oracle
// ============================================================================

enum WorkspaceVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

fn is_proof_grade_diag(d: &UnifiedDiagnostic) -> bool {
    !d.code.is_empty()
        && !d.stage.is_empty()
        && !d.file.is_empty()
        && d.line >= 1
        && d.col >= 1
        && !d.derivation.is_empty()
        && !d.fix_hint.is_empty()
}

fn evaluate_single_workspace(idx: usize, case: &GeneratedWorkspaceCase) -> WorkspaceVerdict {
    let crate_name = format!("ws_fuzz_{idx}_{:016x}", case.seed);

    match compile_workspace_spine(&crate_name, &case.files) {
        Err(diags) => {
            if case.expect_valid {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return WorkspaceVerdict::Failed(format!(
                    "valid workspace failed compile_workspace_spine: {}",
                    rendered.join("; ")
                ));
            }

            if diags.is_empty() {
                return WorkspaceVerdict::Failed(
                    "invalid workspace returned Err with empty diagnostics".to_string(),
                );
            }

            for d in &diags {
                if !is_proof_grade_diag(d) {
                    return WorkspaceVerdict::Failed(format!(
                        "non-proof-grade diagnostic: code=`{}` stage=`{}` file=`{}` line={} col={} derivation_len={} fix_hint_empty={}",
                        d.code,
                        d.stage,
                        d.file,
                        d.line,
                        d.col,
                        d.derivation.len(),
                        d.fix_hint.is_empty()
                    ));
                }
            }

            if let Some(ref prefix) = case.expected_error_prefix {
                if !diags.iter().any(|d| d.code.starts_with(prefix.as_str())) {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    return WorkspaceVerdict::Failed(format!(
                        "expected diagnostic prefix `{prefix}`, got {codes:?}"
                    ));
                }
            }

            // Verify VM path rejects the invalid workspace consistently.
            if run_workspace_on_vm(&case.files, "main").is_ok() {
                return WorkspaceVerdict::Failed(
                    "invalid workspace rejected by compile_workspace_spine but accepted by run_workspace_on_vm"
                        .to_string(),
                );
            }

            WorkspaceVerdict::InvalidRejected
        }
        Ok(output) => {
            if !case.expect_valid {
                return WorkspaceVerdict::Failed(
                    "invalid workspace unexpectedly passed compile_workspace_spine".to_string(),
                );
            }

            if !output
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
            {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `#![forbid(unsafe_code)]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("pub fn main(") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `pub fn main(` entry".to_string(),
                );
            }

            let expected = match case.expected_int_result {
                Some(v) => v,
                None => {
                    return WorkspaceVerdict::Failed(
                        "valid workspace missing expected_int_result".to_string(),
                    );
                }
            };

            match run_workspace_on_vm(&case.files, "main") {
                Ok(vm_run) => {
                    if vm_run.fuel_used > vm_run.wcf_upper {
                        return WorkspaceVerdict::Failed(format!(
                            "VM fuel {} exceeded static wcf_upper {}",
                            vm_run.fuel_used, vm_run.wcf_upper
                        ));
                    }
                    match vm_run.value {
                        VmVal::Int(actual) if actual == expected => WorkspaceVerdict::ValidPassed,
                        VmVal::Int(actual) => WorkspaceVerdict::Failed(format!(
                            "VM result mismatch: expected {expected}, got {actual}"
                        )),
                        other => WorkspaceVerdict::Failed(format!(
                            "VM returned non-Int value: expected Int({expected}), got {other:?}"
                        )),
                    }
                }
                Err(diags) => {
                    let rendered: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                        .collect();
                    WorkspaceVerdict::Failed(format!(
                        "valid workspace failed run_workspace_on_vm: {}",
                        rendered.join("; ")
                    ))
                }
            }
        }
    }
}

/// Evaluates `count` deterministically generated multi-file `.gift` workspaces
/// through `compile_workspace_spine` and `run_workspace_on_vm` inside
/// `std::panic::catch_unwind`.
pub fn run_workspace_combinatorial_oracle(base_seed: u64, count: usize) -> WorkspaceFuzzReport {
    let corpus = generate_workspace_corpus(base_seed, count);
    let mut report = WorkspaceFuzzReport {
        total_workspaces: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_workspace(idx, case)));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "workspace #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(WorkspaceVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(WorkspaceVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(WorkspaceVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "workspace #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` Workspace Batch Oracle
// ============================================================================

/// Strips crate-level `#![forbid(unsafe_code)]` and inner doc comments `//!` so a
/// generated workspace `lib.rs` can be embedded cleanly inside `pub mod ws_N { ... }`
/// while the enclosing batch driver crate enforces `#![forbid(unsafe_code)]` globally.
fn strip_crate_header_for_ws_module(lib_rs: &str) -> String {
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

/// Generates `valid_workspace_count` valid multi-file `.gift` workspaces (spanning
/// 2-, 3-, and 4-file DAGs), runs each on `run_workspace_on_vm`, compiles each with
/// `compile_workspace_spine`, bundles all emitted Rust-0 libraries into
/// `pub mod ws_0 { ... } pub mod ws_1 { ... }` in a single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` invocation, executes the compiled
/// native binary, and verifies 100% bit-exact parity with `gift-vm` and the oracle.
pub fn run_workspace_live_rustc_differential_batch(
    base_seed: u64,
    valid_workspace_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_workspace_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed ^ 0x5753_D1FF_2026_1125);
    let mut bundled_rs = String::with_capacity(valid_workspace_count * 2400 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    // (ws_index, ws_seed, vm_value, expected_oracle_value)
    let mut expected_cases: Vec<(usize, u64, i128, i128)> =
        Vec::with_capacity(valid_workspace_count);

    for idx in 0..valid_workspace_count {
        let ws_seed = master_rng.next_u64();
        let mut ws_rng = SplitMix64::new(ws_seed);
        let case = match idx % 4 {
            0 => generate_valid_three_file_classic(ws_seed, &mut ws_rng),
            1 => generate_valid_three_file_pipe(ws_seed, &mut ws_rng),
            2 => generate_valid_four_file_diamond(ws_seed, &mut ws_rng),
            _ => generate_valid_two_file_compact(ws_seed, &mut ws_rng),
        };
        let crate_name = format!("ws_live_diff_{idx}_{:016x}", case.seed);

        let expected_oracle = match case.expected_int_result {
            Some(v) => v,
            None => {
                report.parity_mismatches.push(format!(
                    "workspace #{idx} (seed=0x{:016x}): missing expected_int_result",
                    case.seed
                ));
                continue;
            }
        };

        let vm_val = match run_workspace_on_vm(&case.files, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "workspace #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "workspace #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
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
                    "workspace #{idx} (seed=0x{:016x}): run_workspace_on_vm failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let compiled = match compile_workspace_spine(&crate_name, &case.files) {
            Ok(out) => out,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "workspace #{idx} (seed=0x{:016x}): compile_workspace_spine failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !compiled
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
        {
            report.rustc_warnings_or_errors.push(format!(
                "workspace #{idx} (seed=0x{:016x}): emitted Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_ws_module(&compiled.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod ws_{idx} {{");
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
            "    println!(\"WS:{idx}:{{}}\", ws_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = WS_LIVE_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_ws_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_workspace_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to create temp dir {}: {err}", tmp_dir.display()));
        return report;
    }

    let rs_path = tmp_dir.join("ws_batch_driver.rs");
    let bin_path = tmp_dir.join("ws_batch_driver_bin");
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
                .push(format!("failed to execute compiled workspace batch binary: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled workspace batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("WS:") {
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
                    "workspace #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "workspace #{idx} (seed=0x{seed:016x}): missing native output line for WS:{idx}"
                ));
            }
        }
    }

    report
}


// ============================================================================
// 5-Module Diamond DAG Workspace Generator & Incremental GFI1 Edit Fuzzer
// ============================================================================

/// Aggregate result of running deterministic 3-step incremental `GFI1` edit sequences
/// (cold build -> body-only edit -> signature edit) across 5-module diamond workspaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncrementalWorkspaceFuzzReport {
    pub sequences_tested: usize,
    pub body_edit_early_cutoffs_verified: usize,
    pub signature_edit_rechecks_verified: usize,
    pub vm_parity_after_edits_verified: usize,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone)]
struct DiamondWorkspaceParams {
    left_w0: i128,
    left_w1: i128,
    left_w2: i128,
    left_bias: i128,
    right_w0: i128,
    right_w1: i128,
    right_w2: i128,
    right_bias: i128,
    p0: i128,
    f0: i128,
    p1: i128,
    f1: i128,
    p2: i128,
    f2: i128,
    body_edit_delta: i128,
}

impl DiamondWorkspaceParams {
    fn from_seed(seed: u64) -> Self {
        let mut rng = SplitMix64::new(seed ^ 0xD1A0_0005_2026_1125);
        Self {
            left_w0: rng.range_i128(2, 8),
            left_w1: rng.range_i128(2, 8),
            left_w2: rng.range_i128(2, 8),
            left_bias: rng.range_i128(1, 35),
            right_w0: rng.range_i128(1, 7),
            right_w1: rng.range_i128(1, 7),
            right_w2: rng.range_i128(1, 7),
            right_bias: rng.range_i128(1, 30),
            p0: rng.range_i128(10, 75),
            f0: rng.range_i128(1, 25),
            p1: rng.range_i128(10, 75),
            f1: rng.range_i128(1, 25),
            p2: rng.range_i128(10, 75),
            f2: rng.range_i128(1, 25),
            body_edit_delta: rng.range_i128(1, 25),
        }
    }

    fn eval_left(&self, principal: i128, fee: i128, tier: usize, left_bias: i128) -> i128 {
        let w = match tier {
            0 => self.left_w0,
            1 => self.left_w1,
            _ => self.left_w2,
        };
        (principal * w) + (fee + left_bias)
    }

    fn eval_right(&self, principal: i128, fee: i128, tier: usize) -> i128 {
        let w = match tier {
            0 => self.right_w0,
            1 => self.right_w1,
            _ => self.right_w2,
        };
        (principal + fee) * w + self.right_bias
    }

    fn expected_sum(&self, left_bias: i128) -> i128 {
        let q0 = self.eval_left(self.p0, self.f0, 0, left_bias)
            + self.eval_right(self.p0, self.f0, 0);
        let q1 = self.eval_left(self.p1, self.f1, 1, left_bias)
            + self.eval_right(self.p1, self.f1, 1);
        let q2 = self.eval_left(self.p2, self.f2, 2, left_bias)
            + self.eval_right(self.p2, self.f2, 2);
        q0 + q1 + q2
    }
}

fn build_diamond_workspace_files(
    params: &DiamondWorkspaceParams,
    left_bias: i128,
    include_extra_left_marker: bool,
) -> Vec<SourceFile> {
    let types_src = "module pkg.types;\n\n\
        pub type Tier = V0 | V1 | V2;\n\
        pub type Order = { principal: Int, fee: Int, tier: Tier };\n"
        .to_string();

    let extra_marker = if include_extra_left_marker {
        "\npub fn extra_left_marker() -> Int {\n    1\n}\n"
    } else {
        ""
    };

    let left_src = format!(
        "module pkg.left;\n\n\
         use pkg.types;\n\n\
         pub fn compute_left_quote(o: Order) -> Int {{\n\
         \x20   let adjusted_fee = o.fee +? {left_bias};\n\
         \x20   match o.tier {{\n\
         \x20       Tier.V0 => (o.principal *? {lw0}) +? adjusted_fee,\n\
         \x20       Tier.V1 => (o.principal *? {lw1}) +? adjusted_fee,\n\
         \x20       Tier.V2 => (o.principal *? {lw2}) +? adjusted_fee,\n\
         \x20   }}\n\
         }}\n\
         {extra_marker}",
        lw0 = params.left_w0,
        lw1 = params.left_w1,
        lw2 = params.left_w2,
    );

    let right_src = format!(
        "module pkg.right;\n\n\
         use pkg.types;\n\n\
         pub fn compute_right_risk(o: Order) -> Int {{\n\
         \x20   let base_exposure = o.principal +? o.fee;\n\
         \x20   match o.tier {{\n\
         \x20       Tier.V0 => (base_exposure *? {rw0}) +? {rb},\n\
         \x20       Tier.V1 => (base_exposure *? {rw1}) +? {rb},\n\
         \x20       Tier.V2 => (base_exposure *? {rw2}) +? {rb},\n\
         \x20   }}\n\
         }}\n",
        rw0 = params.right_w0,
        rw1 = params.right_w1,
        rw2 = params.right_w2,
        rb = params.right_bias,
    );

    let agg_src = "module pkg.agg;\n\n\
        use pkg.types;\n\
        use pkg.left;\n\
        use pkg.right;\n\n\
        pub fn aggregate_order(o: Order) -> Int {\n\
        \x20   compute_left_quote(o) +? compute_right_risk(o)\n\
        }\n"
        .to_string();

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.agg;\n\n\
         pub fn main() -> Int {{\n\
         \x20   let o0 = Order {{ principal: {p0}, fee: {f0}, tier: Tier.V0 }};\n\
         \x20   let o1 = Order {{ principal: {p1}, fee: {f1}, tier: Tier.V1 }};\n\
         \x20   let o2 = Order {{ principal: {p2}, fee: {f2}, tier: Tier.V2 }};\n\
         \x20   let s0 = aggregate_order(o0);\n\
         \x20   let s1 = aggregate_order(o1);\n\
         \x20   let s2 = aggregate_order(o2);\n\
         \x20   (s0 +? s1) +? s2\n\
         }}\n",
        p0 = params.p0,
        f0 = params.f0,
        p1 = params.p1,
        f1 = params.f1,
        p2 = params.p2,
        f2 = params.f2,
    );

    vec![
        SourceFile {
            path: "src/app.gift".to_string(),
            content: app_src,
        },
        SourceFile {
            path: "src/aggregator.gift".to_string(),
            content: agg_src,
        },
        SourceFile {
            path: "src/right_risk.gift".to_string(),
            content: right_src,
        },
        SourceFile {
            path: "src/left_pricing.gift".to_string(),
            content: left_src,
        },
        SourceFile {
            path: "src/types.gift".to_string(),
            content: types_src,
        },
    ]
}

/// Deterministically generates a 5-module diamond dependency DAG workspace:
/// `src/types.gift` -> `{src/left_pricing.gift, src/right_risk.gift}` ->
/// `src/aggregator.gift` -> `src/app.gift`.
///
/// Every `Tier` variant (`V0`, `V1`, `V2`), every `Order` field (`principal`, `fee`, `tier`),
/// and every cross-module function is constructed and referenced from `pub fn main() -> Int`,
/// guaranteeing zero warnings under `rustc --edition 2024 -C opt-level=3 -D warnings`.
pub fn generate_diamond_workspace_case(seed: u64) -> GeneratedWorkspaceCase {
    let params = DiamondWorkspaceParams::from_seed(seed);
    let expected = params.expected_sum(params.left_bias);
    let files = build_diamond_workspace_files(&params, params.left_bias, false);

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

struct DiamondSequenceOutcome {
    body_edit_early_cutoff_ok: bool,
    vm_parity_after_edit_ok: bool,
    signature_edit_recheck_ok: bool,
    failures: Vec<String>,
}

fn evaluate_incremental_diamond_sequence(seq_idx: usize, seq_seed: u64) -> DiamondSequenceOutcome {
    let mut outcome = DiamondSequenceOutcome {
        body_edit_early_cutoff_ok: false,
        vm_parity_after_edit_ok: false,
        signature_edit_recheck_ok: false,
        failures: Vec::new(),
    };

    let params = DiamondWorkspaceParams::from_seed(seq_seed);
    let initial_files = build_diamond_workspace_files(&params, params.left_bias, false);
    let initial_expected = params.expected_sum(params.left_bias);

    let mut session = SpineIncrementalSession::new();

    // Step 1: Cold Build — all 5 modules must be checked.
    let run1 = match session.check_workspace_incremental(&initial_files) {
        Ok(run) => run,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 cold build failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    };

    if run1.modules_rechecked.len() != 5 {
        outcome.failures.push(format!(
            "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 expected 5 modules_rechecked, got {} ({:?})",
            run1.modules_rechecked.len(),
            run1.modules_rechecked
        ));
        return outcome;
    }

    match run_workspace_on_vm(&initial_files, "main") {
        Ok(vm_run) => {
            if vm_run.fuel_used > vm_run.wcf_upper {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 VM fuel {} exceeded wcf_upper {}",
                    vm_run.fuel_used, vm_run.wcf_upper
                ));
                return outcome;
            }
            if vm_run.value != VmVal::Int(initial_expected) {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 VM mismatch: expected Int({initial_expected}), got {:?}",
                    vm_run.value
                ));
                return outcome;
            }
        }
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 1 VM execution failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    }

    // Step 2: Body-Only Edit in `src/left_pricing.gift` — mutate arithmetic constant
    // without changing the signature. Downstream `src/app.gift` and `src/aggregator.gift`
    // must be shielded by `GFI1` early cutoff, and VM execution must match the updated oracle.
    let edited_left_bias = params.left_bias + params.body_edit_delta;
    let edited_files = build_diamond_workspace_files(&params, edited_left_bias, false);
    let expected_after_body_edit = params.expected_sum(edited_left_bias);

    let run2 = match session.check_workspace_incremental(&edited_files) {
        Ok(run) => run,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 body edit failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    };

    let only_left_rechecked = run2.modules_rechecked == vec!["src/left_pricing.gift".to_string()];
    let app_early_cutoff = !run2.modules_early_cutoff.is_empty()
        && run2.modules_early_cutoff.iter().any(|p| p == "src/app.gift")
        && run2
            .modules_early_cutoff
            .iter()
            .any(|p| p == "src/aggregator.gift");

    if only_left_rechecked && app_early_cutoff {
        outcome.body_edit_early_cutoff_ok = true;
    } else {
        outcome.failures.push(format!(
            "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 GFI1 early cutoff mismatch: rechecked={:?}, early_cutoff={:?}",
            run2.modules_rechecked, run2.modules_early_cutoff
        ));
    }

    match run_workspace_on_vm(&edited_files, "main") {
        Ok(vm_run) => {
            if vm_run.fuel_used > vm_run.wcf_upper {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 VM fuel {} exceeded wcf_upper {}",
                    vm_run.fuel_used, vm_run.wcf_upper
                ));
            } else if vm_run.value == VmVal::Int(expected_after_body_edit) {
                outcome.vm_parity_after_edit_ok = true;
            } else {
                outcome.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 VM parity mismatch: expected Int({expected_after_body_edit}), got {:?}",
                    vm_run.value
                ));
            }
        }
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 2 VM execution failed: {}",
                rendered.join("; ")
            ));
        }
    }

    // Step 3: Signature Edit in `src/left_pricing.gift` — add `pub fn extra_left_marker() -> Int { 1 }`
    // changing the `GFI1` export signature hash. Downstream dependents (`src/aggregator.gift` and
    // `src/app.gift`) must be invalidated and rechecked.
    let sig_edited_files = build_diamond_workspace_files(&params, edited_left_bias, true);
    let run3 = match session.check_workspace_incremental(&sig_edited_files) {
        Ok(run) => run,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            outcome.failures.push(format!(
                "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 3 signature edit failed: {}",
                rendered.join("; ")
            ));
            return outcome;
        }
    };

    let rechecked_left = run3
        .modules_rechecked
        .iter()
        .any(|p| p == "src/left_pricing.gift");
    let rechecked_agg = run3
        .modules_rechecked
        .iter()
        .any(|p| p == "src/aggregator.gift");
    let rechecked_app = run3.modules_rechecked.iter().any(|p| p == "src/app.gift");
    let no_early_cutoff = run3.modules_early_cutoff.is_empty();

    if rechecked_left && rechecked_agg && rechecked_app && no_early_cutoff {
        outcome.signature_edit_recheck_ok = true;
    } else {
        outcome.failures.push(format!(
            "seq #{seq_idx} (seed=0x{seq_seed:016x}) step 3 signature edit invalidation mismatch: rechecked={:?}, early_cutoff={:?}",
            run3.modules_rechecked, run3.modules_early_cutoff
        ));
    }

    outcome
}

/// Runs `sequence_count` deterministic 3-step incremental edit sequences over 5-module
/// diamond workspaces (`types` -> `{left_pricing, right_risk}` -> `aggregator` -> `app`):
/// 1. Cold build: verifies all 5 modules are checked.
/// 2. Body-only edit in `src/left_pricing.gift`: verifies `GFI1` early cutoff shields
///    downstream `src/aggregator.gift` and `src/app.gift`, and verifies `gift-vm` parity
///    against the updated analytical oracle.
/// 3. Signature edit in `src/left_pricing.gift` (`pub fn extra_left_marker() -> Int { 1 }`):
///    verifies downstream dependents are invalidated and rechecked.
pub fn run_incremental_diamond_workspace_fuzzer(
    base_seed: u64,
    sequence_count: usize,
) -> IncrementalWorkspaceFuzzReport {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x1A2C_D1A0_2026_1125);
    let mut report = IncrementalWorkspaceFuzzReport {
        sequences_tested: 0,
        body_edit_early_cutoffs_verified: 0,
        signature_edit_rechecks_verified: 0,
        vm_parity_after_edits_verified: 0,
        failures: Vec::new(),
    };

    for seq_idx in 0..sequence_count {
        let seq_seed = master_rng.next_u64();
        report.sequences_tested += 1;

        match catch_unwind(AssertUnwindSafe(|| {
            evaluate_incremental_diamond_sequence(seq_idx, seq_seed)
        })) {
            Err(_) => {
                report.failures.push(format!(
                    "seq #{seq_idx} (seed=0x{seq_seed:016x}): incremental fuzzer panicked"
                ));
            }
            Ok(outcome) => {
                if outcome.body_edit_early_cutoff_ok {
                    report.body_edit_early_cutoffs_verified += 1;
                }
                if outcome.vm_parity_after_edit_ok {
                    report.vm_parity_after_edits_verified += 1;
                }
                if outcome.signature_edit_recheck_ok {
                    report.signature_edit_rechecks_verified += 1;
                }
                report.failures.extend(outcome.failures);
            }
        }
    }

    report
}


// ============================================================================
// Multi-Module Stateful `design` Workspace Corpus & 3-Way Oracle
// ============================================================================

/// Generates a valid 4-file stateful `design` workspace (`types.gift`,
/// `vault_design.gift`, `settlement.gift`, `app.gift`) combining a Wall 2
/// verified `pub design` (`state buyer`, `state escrow`, guarded `on Deposit` /
/// `on Refund`, `spec must`, `spec conserves`) with cross-module pure settlement
/// functions, exhaustive `match`, `|>` pipes, and bounded `for` loops.
fn generate_valid_four_file_design_workspace(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let tier_enum = fresh_upper(rng, &mut used, "Tier");
    let order_rec = fresh_upper(rng, &mut used, "EscrowOrder");
    let design_name = fresh_upper(rng, &mut used, "VaultDesign");

    let f_buyer = fresh_lower(rng, &mut used, "buyer_bal");
    let f_escrow = fresh_lower(rng, &mut used, "escrow_bal");
    let f_amt = fresh_lower(rng, &mut used, "move_amt");
    let f_tier = fresh_lower(rng, &mut used, "tier");

    let pick_fn = fresh_lower(rng, &mut used, "pick_tier");
    let tier_fee_fn = fresh_lower(rng, &mut used, "vault_tier_fee");
    let settle_fn = fresh_lower(rng, &mut used, "settle_order");
    let reconcile_fn = fresh_lower(rng, &mut used, "reconcile_cap");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let t_p = fresh_lower(rng, &mut used, "t");
    let ord_p = fresh_lower(rng, &mut used, "ord");
    let v_p = fresh_lower(rng, &mut used, "val");

    let next_buyer_v = fresh_lower(rng, &mut used, "nb");
    let next_escrow_v = fresh_lower(rng, &mut used, "ne");
    let fee_v = fresh_lower(rng, &mut used, "fee");
    let acc_v = fresh_lower(rng, &mut used, "acc");
    let i_v = fresh_lower(rng, &mut used, "i");
    let amt_v = fresh_lower(rng, &mut used, "amt");
    let ord_v = fresh_lower(rng, &mut used, "ord");
    let step_v = fresh_lower(rng, &mut used, "step");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let init_buyer = rng.range_i128(300, 950);
    let init_escrow = rng.range_i128(50, 450);
    let base_amt = rng.range_i128(10, 60);
    let step_amt = rng.range_i128(3, 15);
    let rounds = rng.range_i128(3, 6);

    let fee0 = rng.range_i128(2, 25);
    let fee1 = rng.range_i128(2, 25);
    let fee2 = rng.range_i128(2, 25);
    let cap_thresh = rng.range_i128(500, 1200);
    let cap_rebate = rng.range_i128(5, 35);
    let init_acc = rng.range_i128(0, 40);

    let mut expected = init_acc;
    for i in 0..rounds {
        let amt = base_amt + i * step_amt;
        let next_buyer = init_buyer - amt;
        let next_escrow = init_escrow + amt;
        let fee = if i == 0 {
            fee0
        } else if i == 1 {
            fee1
        } else {
            fee2
        };
        let settled = (next_buyer + next_escrow) + fee;
        let reconciled = if settled > cap_thresh {
            settled - cap_rebate
        } else {
            settled
        };
        expected += reconciled;
    }

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {tier_enum} = {v0} | {v1} | {v2};\n\
         pub type {order_rec} = {{ {f_buyer}: Int, {f_escrow}: Int, {f_amt}: Int, {f_tier}: {tier_enum} }};\n\n\
         pub fn {pick_fn}({idx_p}: Int) -> {tier_enum} {{\n\
         \x20   if {idx_p} == 0 {{\n\
         \x20       {tier_enum}.{v0}\n\
         \x20   }} else if {idx_p} == 1 {{\n\
         \x20       {tier_enum}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {tier_enum}.{v2}\n\
         \x20   }}\n\
         }}\n"
    );

    let vault_design_src = format!(
        "module pkg.vault_design;\n\n\
         use pkg.types;\n\n\
         pub design {design_name} {{\n\
         \x20   state buyer: Int = {init_buyer};\n\
         \x20   state escrow: Int = {init_escrow};\n\n\
         \x20   on Deposit(amt: Int) when if amt <= buyer {{ amt > 0 }} else {{ false }} {{\n\
         \x20       buyer = buyer -? amt;\n\
         \x20       escrow = escrow +? amt;\n\
         \x20   }}\n\n\
         \x20   on Refund(amt: Int) when if amt <= escrow {{ amt > 0 }} else {{ false }} {{\n\
         \x20       escrow = escrow -? amt;\n\
         \x20       buyer = buyer +? amt;\n\
         \x20   }}\n\n\
         \x20   spec must buyer >= 0;\n\
         \x20   spec must escrow >= 0;\n\
         \x20   spec conserves buyer + escrow;\n\
         }}\n\n\
         pub fn {tier_fee_fn}({t_p}: {tier_enum}) -> Int {{\n\
         \x20   match {t_p} {{\n\
         \x20       {tier_enum}.{v0} => {fee0},\n\
         \x20       {tier_enum}.{v1} => {fee1},\n\
         \x20       {tier_enum}.{v2} => {fee2},\n\
         \x20   }}\n\
         }}\n"
    );

    let settlement_src = format!(
        "module pkg.settlement;\n\n\
         use pkg.types;\n\
         use pkg.vault_design;\n\n\
         pub fn {settle_fn}({ord_p}: {order_rec}) -> Int {{\n\
         \x20   let {next_buyer_v} = {ord_p}.{f_buyer} -? {ord_p}.{f_amt};\n\
         \x20   let {next_escrow_v} = {ord_p}.{f_escrow} +? {ord_p}.{f_amt};\n\
         \x20   let {fee_v} = {tier_fee_fn}({ord_p}.{f_tier});\n\
         \x20   ({next_buyer_v} +? {next_escrow_v}) +? {fee_v}\n\
         }}\n\n\
         pub fn {reconcile_fn}({v_p}: Int) -> Int {{\n\
         \x20   if {v_p} > {cap_thresh} {{\n\
         \x20       {v_p} -? {cap_rebate}\n\
         \x20   }} else {{\n\
         \x20       {v_p}\n\
         \x20   }}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.vault_design;\n\
         use pkg.settlement;\n\n\
         pub fn main() -> Int {{\n\
         \x20   var {acc_v}: Int = {init_acc};\n\
         \x20   for {i_v} in 0..{rounds} {{\n\
         \x20       let {amt_v} = {base_amt} +? ({i_v} *? {step_amt});\n\
         \x20       let {ord_v} = {order_rec} {{\n\
         \x20           {f_buyer}: {init_buyer},\n\
         \x20           {f_escrow}: {init_escrow},\n\
         \x20           {f_amt}: {amt_v},\n\
         \x20           {f_tier}: {pick_fn}({i_v}),\n\
         \x20       }};\n\
         \x20       let {step_v} = {ord_v} |> {settle_fn} |> {reconcile_fn};\n\
         \x20       {acc_v} = {acc_v} +? {step_v};\n\
         \x20   }}\n\
         \x20   return {acc_v};\n\
         }}\n"
    );

    let types_file = SourceFile {
        path: "src/types.gift".to_string(),
        content: types_src,
    };
    let vault_file = SourceFile {
        path: "src/vault_design.gift".to_string(),
        content: vault_design_src,
    };
    let settlement_file = SourceFile {
        path: "src/settlement.gift".to_string(),
        content: settlement_src,
    };
    let app_file = SourceFile {
        path: "src/app.gift".to_string(),
        content: app_src,
    };

    let files = if rng.next_usize(2) == 0 {
        vec![app_file, settlement_file, vault_file, types_file]
    } else {
        vec![types_file, vault_file, settlement_file, app_file]
    };

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Generates a valid 3-file stateful `design` workspace (`types.gift`,
/// `vault_design.gift`, `app.gift`) exercising cross-module `pub design`
/// conservation verification and pure transfer helpers.
fn generate_valid_three_file_design_workspace(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "TransferReq");
    let design_name = fresh_upper(rng, &mut used, "EscrowVault");

    let f_buyer = fresh_lower(rng, &mut used, "buyer_bal");
    let f_escrow = fresh_lower(rng, &mut used, "escrow_bal");
    let f_delta = fresh_lower(rng, &mut used, "delta");

    let bias_fn = fresh_lower(rng, &mut used, "apply_bias");
    let transfer_fn = fresh_lower(rng, &mut used, "apply_transfer");
    let x_p = fresh_lower(rng, &mut used, "x");
    let r_p = fresh_lower(rng, &mut used, "req");
    let nb_v = fresh_lower(rng, &mut used, "nb");
    let ne_v = fresh_lower(rng, &mut used, "ne");
    let r1_v = fresh_lower(rng, &mut used, "r1");
    let r2_v = fresh_lower(rng, &mut used, "r2");
    let s1_v = fresh_lower(rng, &mut used, "s1");
    let s2_v = fresh_lower(rng, &mut used, "s2");

    let init_buyer = rng.range_i128(250, 950);
    let init_escrow = rng.range_i128(50, 450);
    let delta1 = rng.range_i128(10, 120);
    let delta2 = rng.range_i128(5, 90);
    let bias_const = rng.range_i128(3, 45);

    let s1 = (init_buyer - delta1) + (init_escrow + delta1) + bias_const;
    let s2 = (init_buyer - delta2) + (init_escrow + delta2);
    let expected = s1 + s2;

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {rec_name} = {{ {f_buyer}: Int, {f_escrow}: Int, {f_delta}: Int }};\n\n\
         pub fn {bias_fn}({x_p}: Int) -> Int {{\n\
         \x20   {x_p} +? {bias_const}\n\
         }}\n"
    );

    let vault_design_src = format!(
        "module pkg.vault_design;\n\n\
         use pkg.types;\n\n\
         pub design {design_name} {{\n\
         \x20   state buyer: Int = {init_buyer};\n\
         \x20   state escrow: Int = {init_escrow};\n\n\
         \x20   on Deposit(amt: Int) when if amt <= buyer {{ amt > 0 }} else {{ false }} {{\n\
         \x20       buyer = buyer -? amt;\n\
         \x20       escrow = escrow +? amt;\n\
         \x20   }}\n\n\
         \x20   on Refund(amt: Int) when if amt <= escrow {{ amt > 0 }} else {{ false }} {{\n\
         \x20       escrow = escrow -? amt;\n\
         \x20       buyer = buyer +? amt;\n\
         \x20   }}\n\n\
         \x20   spec must buyer >= 0;\n\
         \x20   spec must escrow >= 0;\n\
         \x20   spec conserves buyer + escrow;\n\
         }}\n\n\
         pub fn {transfer_fn}({r_p}: {rec_name}) -> Int {{\n\
         \x20   let {nb_v} = {r_p}.{f_buyer} -? {r_p}.{f_delta};\n\
         \x20   let {ne_v} = {r_p}.{f_escrow} +? {r_p}.{f_delta};\n\
         \x20   {nb_v} +? {ne_v}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.vault_design;\n\n\
         pub fn main() -> Int {{\n\
         \x20   let {r1_v} = {rec_name} {{ {f_buyer}: {init_buyer}, {f_escrow}: {init_escrow}, {f_delta}: {delta1} }};\n\
         \x20   let {r2_v} = {rec_name} {{ {f_buyer}: {init_buyer}, {f_escrow}: {init_escrow}, {f_delta}: {delta2} }};\n\
         \x20   let {s1_v} = {r1_v} |> {transfer_fn} |> {bias_fn};\n\
         \x20   let {s2_v} = {transfer_fn}({r2_v});\n\
         \x20   {s1_v} +? {s2_v}\n\
         }}\n"
    );

    let types_file = SourceFile {
        path: "src/types.gift".to_string(),
        content: types_src,
    };
    let vault_file = SourceFile {
        path: "src/vault_design.gift".to_string(),
        content: vault_design_src,
    };
    let app_file = SourceFile {
        path: "src/app.gift".to_string(),
        content: app_src,
    };

    let files = if rng.next_usize(2) == 0 {
        vec![app_file, vault_file, types_file]
    } else {
        vec![types_file, vault_file, app_file]
    };

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Invalid Design Category 1: Cross-module `design` conservation leak
/// (`escrow = escrow +? amt +? 1;`) rejected by Wall 2 (`E-VER-*`).
fn generate_invalid_design_conservation_leak_workspace(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "LeakOrder");
    let design_name = fresh_upper(rng, &mut used, "LeakVault");
    let settle_fn = fresh_lower(rng, &mut used, "settle_leak");
    let f_a = fresh_lower(rng, &mut used, "a");
    let f_b = fresh_lower(rng, &mut used, "b");
    let r_p = fresh_lower(rng, &mut used, "ord");

    let init_buyer = rng.range_i128(200, 900);
    let init_escrow = rng.range_i128(50, 400);
    let leak = if rng.next_usize(2) == 0 {
        1
    } else {
        rng.range_i128(1, 7)
    };

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {rec_name} = {{ {f_a}: Int, {f_b}: Int }};\n"
    );

    let vault_design_src = format!(
        "module pkg.vault_design;\n\n\
         use pkg.types;\n\n\
         pub design {design_name} {{\n\
         \x20   state buyer: Int = {init_buyer};\n\
         \x20   state escrow: Int = {init_escrow};\n\n\
         \x20   on Deposit(amt: Int) when if amt <= buyer {{ amt > 0 }} else {{ false }} {{\n\
         \x20       buyer = buyer -? amt;\n\
         \x20       escrow = escrow +? amt +? {leak};\n\
         \x20   }}\n\n\
         \x20   on Refund(amt: Int) when if amt <= escrow {{ amt > 0 }} else {{ false }} {{\n\
         \x20       escrow = escrow -? amt;\n\
         \x20       buyer = buyer +? amt;\n\
         \x20   }}\n\n\
         \x20   spec must buyer >= 0;\n\
         \x20   spec must escrow >= 0;\n\
         \x20   spec conserves buyer + escrow;\n\
         }}\n"
    );

    let settlement_src = format!(
        "module pkg.settlement;\n\n\
         use pkg.types;\n\
         use pkg.vault_design;\n\n\
         pub fn {settle_fn}({r_p}: {rec_name}) -> Int {{\n\
         \x20   {r_p}.{f_a} +? {r_p}.{f_b}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.settlement;\n\n\
         pub fn main() -> Int {{\n\
         \x20   {settle_fn}({rec_name} {{ {f_a}: {init_buyer}, {f_b}: {init_escrow} }})\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/vault_design.gift".to_string(),
                content: vault_design_src,
            },
            SourceFile {
                path: "src/settlement.gift".to_string(),
                content: settlement_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-VER-".to_string()),
    }
}

/// Invalid Design Category 2: Cross-module `design` weak guard (`when amt > 0`
/// without `amt <= buyer`) rejected by Wall 2 (`E-VER-*`).
fn generate_invalid_design_weak_guard_workspace(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "WeakOrder");
    let design_name = fresh_upper(rng, &mut used, "WeakVault");
    let settle_fn = fresh_lower(rng, &mut used, "settle_weak");
    let f_a = fresh_lower(rng, &mut used, "a");
    let f_b = fresh_lower(rng, &mut used, "b");
    let r_p = fresh_lower(rng, &mut used, "ord");

    let init_buyer = rng.range_i128(200, 900);
    let init_escrow = rng.range_i128(50, 400);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {rec_name} = {{ {f_a}: Int, {f_b}: Int }};\n"
    );

    let vault_design_src = format!(
        "module pkg.vault_design;\n\n\
         use pkg.types;\n\n\
         pub design {design_name} {{\n\
         \x20   state buyer: Int = {init_buyer};\n\
         \x20   state escrow: Int = {init_escrow};\n\n\
         \x20   on Deposit(amt: Int) when amt > 0 {{\n\
         \x20       buyer = buyer -? amt;\n\
         \x20       escrow = escrow +? amt;\n\
         \x20   }}\n\n\
         \x20   on Refund(amt: Int) when if amt <= escrow {{ amt > 0 }} else {{ false }} {{\n\
         \x20       escrow = escrow -? amt;\n\
         \x20       buyer = buyer +? amt;\n\
         \x20   }}\n\n\
         \x20   spec must buyer >= 0;\n\
         \x20   spec must escrow >= 0;\n\
         \x20   spec conserves buyer + escrow;\n\
         }}\n"
    );

    let settlement_src = format!(
        "module pkg.settlement;\n\n\
         use pkg.types;\n\
         use pkg.vault_design;\n\n\
         pub fn {settle_fn}({r_p}: {rec_name}) -> Int {{\n\
         \x20   {r_p}.{f_a} +? {r_p}.{f_b}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.settlement;\n\n\
         pub fn main() -> Int {{\n\
         \x20   {settle_fn}({rec_name} {{ {f_a}: {init_buyer}, {f_b}: {init_escrow} }})\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/vault_design.gift".to_string(),
                content: vault_design_src,
            },
            SourceFile {
                path: "src/settlement.gift".to_string(),
                content: settlement_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-VER-".to_string()),
    }
}

/// Invalid Design Category 3: Cross-module private visibility violation paired
/// with a `design` module (`E-PKG-PRIVATE-ACCESS`).
fn generate_invalid_design_private_visibility_workspace(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "VaultEntry");
    let design_name = fresh_upper(rng, &mut used, "GuardedVault");
    let pub_fn = fresh_lower(rng, &mut used, "public_quote");
    let priv_fn = fresh_lower(rng, &mut used, "private_audit");
    let x_p = fresh_lower(rng, &mut used, "x");
    let f_val = fresh_lower(rng, &mut used, "val");

    let init_buyer = rng.range_i128(200, 900);
    let init_escrow = rng.range_i128(50, 400);
    let k1 = rng.range_i128(1, 25);
    let k2 = rng.range_i128(2, 15);
    let arg = rng.range_i128(10, 60);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {rec_name} = {{ {f_val}: Int }};\n"
    );

    let vault_design_src = format!(
        "module pkg.vault_design;\n\n\
         use pkg.types;\n\n\
         pub design {design_name} {{\n\
         \x20   state buyer: Int = {init_buyer};\n\
         \x20   state escrow: Int = {init_escrow};\n\n\
         \x20   on Deposit(amt: Int) when if amt <= buyer {{ amt > 0 }} else {{ false }} {{\n\
         \x20       buyer = buyer -? amt;\n\
         \x20       escrow = escrow +? amt;\n\
         \x20   }}\n\n\
         \x20   spec must buyer >= 0;\n\
         \x20   spec must escrow >= 0;\n\
         \x20   spec conserves buyer + escrow;\n\
         }}\n\n\
         pub fn {pub_fn}({x_p}: Int) -> Int {{\n\
         \x20   {x_p} +? {k1}\n\
         }}\n\n\
         fn {priv_fn}({x_p}: Int) -> Int {{\n\
         \x20   {x_p} *? {k2}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.vault_design.{priv_fn};\n\n\
         pub fn main() -> Int {{\n\
         \x20   {priv_fn}({arg})\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/vault_design.gift".to_string(),
                content: vault_design_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-PKG-".to_string()),
    }
}

/// Invalid Design Category 4: Cross-module cyclic dependency paired with a
/// `design` module (`E-PKG-CYCLE`).
fn generate_invalid_design_cycle_workspace(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let rec_name = fresh_upper(rng, &mut used, "CycleEntry");
    let design_name = fresh_upper(rng, &mut used, "CyclicVault");
    let vault_fn = fresh_lower(rng, &mut used, "vault_step");
    let settle_fn = fresh_lower(rng, &mut used, "settle_step");
    let f_val = fresh_lower(rng, &mut used, "val");

    let init_buyer = rng.range_i128(200, 900);
    let init_escrow = rng.range_i128(50, 400);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {rec_name} = {{ {f_val}: Int }};\n"
    );

    let vault_design_src = format!(
        "module pkg.vault_design;\n\n\
         use pkg.types;\n\
         use pkg.settlement.{settle_fn};\n\n\
         pub design {design_name} {{\n\
         \x20   state buyer: Int = {init_buyer};\n\
         \x20   state escrow: Int = {init_escrow};\n\n\
         \x20   on Deposit(amt: Int) when if amt <= buyer {{ amt > 0 }} else {{ false }} {{\n\
         \x20       buyer = buyer -? amt;\n\
         \x20       escrow = escrow +? amt;\n\
         \x20   }}\n\n\
         \x20   spec must buyer >= 0;\n\
         \x20   spec must escrow >= 0;\n\
         \x20   spec conserves buyer + escrow;\n\
         }}\n\n\
         pub fn {vault_fn}() -> Int {{\n\
         \x20   {settle_fn}()\n\
         }}\n"
    );

    let settlement_src = format!(
        "module pkg.settlement;\n\n\
         use pkg.vault_design.{vault_fn};\n\n\
         pub fn {settle_fn}() -> Int {{\n\
         \x20   {vault_fn}()\n\
         }}\n\n\
         pub fn main() -> Int {{\n\
         \x20   {settle_fn}()\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/vault_design.gift".to_string(),
                content: vault_design_src,
            },
            SourceFile {
                path: "src/settlement.gift".to_string(),
                content: settlement_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-PKG-".to_string()),
    }
}

/// Deterministically generate `count` multi-file stateful `design` `.gift`
/// workspaces (60% valid 3-to-4 module DAGs with Wall 2 verified `design`
/// state machines + cross-module pure settlement functions; 40% invalid
/// cross-module conservation leak, weak guard, private visibility, and cycle
/// workspaces).
pub fn generate_stateful_design_workspace_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<GeneratedWorkspaceCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0xD67_D501_2026_1125);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = match idx % 10 {
            0 | 1 | 2 => generate_valid_four_file_design_workspace(case_seed, &mut case_rng),
            3 | 4 | 5 => generate_valid_three_file_design_workspace(case_seed, &mut case_rng),
            6 => generate_invalid_design_conservation_leak_workspace(case_seed, &mut case_rng),
            7 => generate_invalid_design_weak_guard_workspace(case_seed, &mut case_rng),
            8 => generate_invalid_design_private_visibility_workspace(case_seed, &mut case_rng),
            _ => generate_invalid_design_cycle_workspace(case_seed, &mut case_rng),
        };
        corpus.push(case);
    }

    corpus
}

fn evaluate_single_stateful_design_workspace(
    idx: usize,
    case: &GeneratedWorkspaceCase,
) -> WorkspaceVerdict {
    let crate_name = format!("ws_design_fuzz_{idx}_{:016x}", case.seed);

    match compile_workspace_spine(&crate_name, &case.files) {
        Err(diags) => {
            if case.expect_valid {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return WorkspaceVerdict::Failed(format!(
                    "valid stateful design workspace failed compile_workspace_spine: {}",
                    rendered.join("; ")
                ));
            }

            if diags.is_empty() {
                return WorkspaceVerdict::Failed(
                    "invalid stateful design workspace returned Err with empty diagnostics"
                        .to_string(),
                );
            }

            for d in &diags {
                if !is_proof_grade_diag(d) {
                    return WorkspaceVerdict::Failed(format!(
                        "non-proof-grade diagnostic: code=`{}` stage=`{}` file=`{}` line={} col={} derivation_len={} fix_hint_empty={}",
                        d.code,
                        d.stage,
                        d.file,
                        d.line,
                        d.col,
                        d.derivation.len(),
                        d.fix_hint.is_empty()
                    ));
                }
            }

            if let Some(ref prefix) = case.expected_error_prefix {
                if !diags.iter().any(|d| d.code.starts_with(prefix.as_str())) {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    return WorkspaceVerdict::Failed(format!(
                        "expected diagnostic prefix `{prefix}`, got {codes:?}"
                    ));
                }
            }

            if run_workspace_on_vm(&case.files, "main").is_ok() {
                return WorkspaceVerdict::Failed(
                    "invalid stateful design workspace rejected by compile_workspace_spine but accepted by run_workspace_on_vm"
                        .to_string(),
                );
            }

            WorkspaceVerdict::InvalidRejected
        }
        Ok(output) => {
            if !case.expect_valid {
                return WorkspaceVerdict::Failed(
                    "invalid stateful design workspace unexpectedly passed compile_workspace_spine"
                        .to_string(),
                );
            }

            if output.check_report.wall2_designs_verified < 1 {
                return WorkspaceVerdict::Failed(format!(
                    "valid stateful design workspace reported wall2_designs_verified = {} (expected >= 1)",
                    output.check_report.wall2_designs_verified
                ));
            }

            if !output
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
            {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `#![forbid(unsafe_code)]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("#[repr(C)]") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 design artifact missing `#[repr(C)]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("#[repr(align(64))]") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 design artifact missing `#[repr(align(64))]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("step_in_place") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 design artifact missing `step_in_place`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("pub fn main(") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `pub fn main(` entry".to_string(),
                );
            }

            let expected = match case.expected_int_result {
                Some(v) => v,
                None => {
                    return WorkspaceVerdict::Failed(
                        "valid stateful design workspace missing expected_int_result".to_string(),
                    );
                }
            };

            match run_workspace_on_vm(&case.files, "main") {
                Ok(vm_run) => {
                    if vm_run.fuel_used > vm_run.wcf_upper {
                        return WorkspaceVerdict::Failed(format!(
                            "VM fuel {} exceeded static wcf_upper {}",
                            vm_run.fuel_used, vm_run.wcf_upper
                        ));
                    }
                    match vm_run.value {
                        VmVal::Int(actual) if actual == expected => WorkspaceVerdict::ValidPassed,
                        VmVal::Int(actual) => WorkspaceVerdict::Failed(format!(
                            "VM result mismatch: expected {expected}, got {actual}"
                        )),
                        other => WorkspaceVerdict::Failed(format!(
                            "VM returned non-Int value: expected Int({expected}), got {other:?}"
                        )),
                    }
                }
                Err(diags) => {
                    let rendered: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                        .collect();
                    WorkspaceVerdict::Failed(format!(
                        "valid stateful design workspace failed run_workspace_on_vm: {}",
                        rendered.join("; ")
                    ))
                }
            }
        }
    }
}

/// Evaluates `count` deterministically generated multi-file stateful `design`
/// `.gift` workspaces through the 3-way oracle (`compile_workspace_spine` with
/// Wall 2 `wall2_designs_verified >= 1` + `#[repr(C)] #[repr(align(64))]`
/// Rust-0 verification, `run_workspace_on_vm`, and analytical `i128` parity)
/// inside `std::panic::catch_unwind`.
pub fn run_stateful_design_workspace_oracle(
    base_seed: u64,
    count: usize,
) -> WorkspaceFuzzReport {
    let corpus = generate_stateful_design_workspace_corpus(base_seed, count);
    let mut report = WorkspaceFuzzReport {
        total_workspaces: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_stateful_design_workspace(idx, case)
        }));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "stateful design workspace #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(WorkspaceVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(WorkspaceVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(WorkspaceVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "stateful design workspace #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

// ============================================================================
// Cross-Module Generic & Polymorphic Workspace Pre-Normalizer, Corpus & Oracle
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WsTokKind {
    Trivia,
    StrLit,
    Number,
    Ident,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WsTok {
    kind: WsTokKind,
    text: String,
}

impl WsTok {
    fn is_trivia(&self) -> bool {
        self.kind == WsTokKind::Trivia
    }

    fn is_ident(&self, s: &str) -> bool {
        self.kind == WsTokKind::Ident && self.text == s
    }

    fn is_punct(&self, s: &str) -> bool {
        self.kind == WsTokKind::Punct && self.text == s
    }
}

fn ws_lex_simple(src: &str) -> Vec<WsTok> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < len {
        let ch = bytes[i];
        let start = i;

        if ch.is_ascii_whitespace() {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(WsTok {
                kind: WsTokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if ch == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::StrLit,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if ch.is_ascii_digit() {
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::Number,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::Ident,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if i + 1 < len {
            let two = matches!(
                (ch, bytes[i + 1]),
                (b'+', b'?')
                    | (b'-', b'?')
                    | (b'*', b'?')
                    | (b'-', b'>')
                    | (b'=', b'>')
                    | (b'=', b'=')
                    | (b'!', b'=')
                    | (b'<', b'=')
                    | (b'>', b'=')
                    | (b':', b':')
                    | (b'.', b'.')
                    | (b'|', b'>')
            );
            if two {
                i += 2;
                out.push(WsTok {
                    kind: WsTokKind::Punct,
                    text: src[start..i].to_string(),
                });
                continue;
            }
        }

        let c = src[i..].chars().next().unwrap_or('?');
        i += c.len_utf8();
        out.push(WsTok {
            kind: WsTokKind::Punct,
            text: src[start..i].to_string(),
        });
    }

    out
}

fn ws_next_sig(toks: &[WsTok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn ws_prev_sig(toks: &[WsTok], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !toks[i].is_trivia() {
            return Some(i);
        }
    }
    None
}

fn ws_find_matching(toks: &[WsTok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, t) in toks.iter().enumerate().skip(open_idx) {
        if t.is_punct(open) {
            depth += 1;
        } else if t.is_punct(close) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn ws_find_matching_backward(
    toks: &[WsTok],
    close_idx: usize,
    open: &str,
    close: &str,
) -> Option<usize> {
    let mut depth = 0usize;
    let mut idx = close_idx;
    loop {
        if toks[idx].is_punct(close) {
            depth += 1;
        } else if toks[idx].is_punct(open) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
        if idx == 0 {
            break;
        }
        idx -= 1;
    }
    None
}

fn ws_render_toks(toks: &[WsTok]) -> String {
    let mut out = String::new();
    for t in toks {
        out.push_str(&t.text);
    }
    out
}

fn ws_split_top_level_args(toks: &[WsTok]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;

    for (idx, t) in toks.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if t.is_punct("<") && paren == 0 && brace == 0 {
            let looks_like_type_arg = ws_prev_sig(toks, idx)
                .is_some_and(|p| toks[p].kind == WsTokKind::Ident);
            if looks_like_type_arg {
                angle += 1;
            }
        } else if t.is_punct(">") && paren == 0 && brace == 0 && angle > 0 {
            angle -= 1;
        } else if t.is_punct(",") && paren == 0 && brace == 0 && angle == 0 {
            if ws_next_sig(&toks[start..idx], 0).is_some() {
                spans.push((start, idx));
            }
            start = idx + 1;
        }
    }
    if ws_next_sig(&toks[start..], 0).is_some() {
        spans.push((start, toks.len()));
    }
    spans
}

fn ws_split_type_args_top_level(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut angle = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            ',' if angle == 0 => {
                let seg = inner[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg.to_string());
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn ws_parse_params(param_toks: &[WsTok]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (s, e) in ws_split_top_level_args(param_toks) {
        let slice = &param_toks[s..e];
        let Some(name_idx) = ws_next_sig(slice, 0) else {
            continue;
        };
        if slice[name_idx].kind != WsTokKind::Ident {
            continue;
        }
        let pname = slice[name_idx].text.clone();
        let Some(colon_idx) = ws_next_sig(slice, name_idx + 1) else {
            continue;
        };
        if !slice[colon_idx].is_punct(":") {
            continue;
        }
        let pty = ws_render_toks(&slice[colon_idx + 1..]).trim().to_string();
        if !pty.is_empty() {
            out.push((pname, pty));
        }
    }
    out
}

fn ws_is_pipe_boundary_keyword(s: &str) -> bool {
    matches!(
        s,
        "let" | "var" | "if" | "else" | "match" | "return" | "for" | "in" | "while"
    )
}

fn ws_find_pipe_lhs_start(out_toks: &[WsTok]) -> Option<usize> {
    let mut pos = ws_prev_sig(out_toks, out_toks.len())?;
    let mut lhs_start: Option<usize> = None;

    loop {
        if out_toks[pos].is_punct(")") {
            let lp = ws_find_matching_backward(out_toks, pos, "(", ")")?;
            lhs_start = Some(lp);
            let Some(p) = ws_prev_sig(out_toks, lp) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = ws_find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = ws_prev_sig(out_toks, lt) {
                        if out_toks[head].kind == WsTokKind::Ident
                            && !ws_is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                            pos = head;
                            if let Some(before) = ws_prev_sig(out_toks, pos) {
                                if out_toks[before].is_punct(".") {
                                    pos = before;
                                    continue;
                                }
                            }
                            break;
                        }
                    }
                }
                break;
            }
            if out_toks[p].kind == WsTokKind::Ident
                && !ws_is_pipe_boundary_keyword(&out_toks[p].text)
            {
                lhs_start = Some(p);
                pos = p;
                if let Some(before) = ws_prev_sig(out_toks, pos) {
                    if out_toks[before].is_punct(".") {
                        pos = before;
                        continue;
                    }
                }
                break;
            }
            break;
        } else if out_toks[pos].is_punct("}") {
            let lb = ws_find_matching_backward(out_toks, pos, "{", "}")?;
            lhs_start = Some(lb);
            let Some(p) = ws_prev_sig(out_toks, lb) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = ws_find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = ws_prev_sig(out_toks, lt) {
                        if out_toks[head].kind == WsTokKind::Ident
                            && !ws_is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                        }
                    }
                }
                break;
            }
            if out_toks[p].kind == WsTokKind::Ident
                && !ws_is_pipe_boundary_keyword(&out_toks[p].text)
            {
                lhs_start = Some(p);
            }
            break;
        } else if out_toks[pos].kind == WsTokKind::Ident
            || out_toks[pos].kind == WsTokKind::Number
            || out_toks[pos].kind == WsTokKind::StrLit
        {
            if out_toks[pos].kind == WsTokKind::Ident
                && ws_is_pipe_boundary_keyword(&out_toks[pos].text)
            {
                break;
            }
            lhs_start = Some(pos);
            let Some(before) = ws_prev_sig(out_toks, pos) else {
                break;
            };
            if out_toks[before].is_punct(".") {
                if let Some(prev_obj) = ws_prev_sig(out_toks, before) {
                    pos = prev_obj;
                    continue;
                }
            }
            break;
        } else {
            break;
        }
    }

    lhs_start
}

fn ws_desugar_pipes_in_source(src: &str) -> String {
    if !src.contains("|>") {
        return src.to_string();
    }
    let toks = ws_lex_simple(src);
    let mut out_toks: Vec<WsTok> = Vec::with_capacity(toks.len());
    let mut i = 0usize;

    while i < toks.len() {
        if toks[i].is_punct("|>") {
            if let Some(lhs_start) = ws_find_pipe_lhs_start(&out_toks) {
                if let Some(rhs_idx) = ws_next_sig(&toks, i + 1) {
                    if toks[rhs_idx].kind == WsTokKind::Ident {
                        let callee_name = toks[rhs_idx].text.clone();
                        let mut cursor = rhs_idx + 1;
                        let mut type_arg_suffix = String::new();

                        if let Some(after_name) = ws_next_sig(&toks, cursor) {
                            if toks[after_name].is_punct("<") {
                                if let Some(gt_idx) =
                                    ws_find_matching(&toks, after_name, "<", ">")
                                {
                                    type_arg_suffix =
                                        ws_render_toks(&toks[after_name..=gt_idx]);
                                    cursor = gt_idx + 1;
                                }
                            }
                        }

                        let mut extra_args: Option<String> = None;
                        if let Some(after_ty) = ws_next_sig(&toks, cursor) {
                            if toks[after_ty].is_punct("(") {
                                if let Some(rp_idx) =
                                    ws_find_matching(&toks, after_ty, "(", ")")
                                {
                                    let inner =
                                        ws_render_toks(&toks[after_ty + 1..rp_idx])
                                            .trim()
                                            .to_string();
                                    extra_args = Some(inner);
                                    cursor = rp_idx + 1;
                                }
                            }
                        }

                        let lhs_slice: Vec<WsTok> = out_toks.drain(lhs_start..).collect();
                        let lhs_str = ws_render_toks(&lhs_slice).trim().to_string();
                        let call_str = match extra_args {
                            Some(args) if !args.is_empty() => {
                                format!("{callee_name}{type_arg_suffix}({lhs_str}, {args})")
                            }
                            _ => format!("{callee_name}{type_arg_suffix}({lhs_str})"),
                        };
                        out_toks.extend(ws_lex_simple(&call_str));
                        i = cursor;
                        continue;
                    }
                }
            }
        }
        out_toks.push(toks[i].clone());
        i += 1;
    }

    ws_render_toks(&out_toks)
}

#[derive(Debug, Clone)]
struct WsGenericRecordDef {
    owner_file: usize,
    owner_mod: Option<String>,
    is_pub: bool,
    name: String,
    type_params: Vec<String>,
    fields: Vec<(String, String)>,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct WsGenericFnDef {
    owner_file: usize,
    owner_mod: Option<String>,
    is_pub: bool,
    name: String,
    type_params: Vec<String>,
    params: Vec<(String, String)>,
    ret_ty: String,
    body_toks: Vec<WsTok>,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct WsMonoFnSpan {
    params: Vec<(String, String)>,
    sig_start: usize,
    sig_end: usize,
    body_start: usize,
    body_end: usize,
}

#[derive(Debug, Default)]
struct WsDeclIndex {
    file_mods: Vec<Option<String>>,
    file_imports: Vec<BTreeSet<String>>,
    enums: BTreeMap<String, Vec<String>>,
    records: BTreeMap<String, Vec<(String, String)>>,
    generic_records: BTreeMap<String, WsGenericRecordDef>,
    generic_fns: BTreeMap<String, WsGenericFnDef>,
    mono_fn_rets: BTreeMap<String, String>,
    file_mono_fns: Vec<Vec<WsMonoFnSpan>>,
}

impl WsDeclIndex {
    fn is_accessible(
        &self,
        caller_file: usize,
        owner_file: usize,
        owner_mod: Option<&str>,
        sym_name: &str,
        is_pub: bool,
    ) -> bool {
        if caller_file == owner_file {
            return true;
        }
        if !is_pub {
            return false;
        }
        let Some(omod) = owner_mod else {
            return true;
        };
        let imports = &self.file_imports[caller_file];
        let qualified = format!("{omod}.{sym_name}");
        imports.contains(omod) || imports.contains(&qualified)
    }
}

fn ws_collect_workspace_decls(file_toks: &[Vec<WsTok>]) -> WsDeclIndex {
    let mut index = WsDeclIndex {
        file_mods: vec![None; file_toks.len()],
        file_imports: vec![BTreeSet::new(); file_toks.len()],
        file_mono_fns: vec![Vec::new(); file_toks.len()],
        ..WsDeclIndex::default()
    };

    for (file_idx, toks) in file_toks.iter().enumerate() {
        let mut i = 0usize;
        while i < toks.len() {
            if toks[i].is_trivia() {
                i += 1;
                continue;
            }

            // `module pkg.types;`
            if toks[i].is_ident("module") {
                let mut scan = i + 1;
                let mut parts = Vec::new();
                while scan < toks.len() && !toks[scan].is_punct(";") {
                    if toks[scan].kind == WsTokKind::Ident {
                        parts.push(toks[scan].text.clone());
                    }
                    scan += 1;
                }
                if !parts.is_empty() {
                    index.file_mods[file_idx] = Some(parts.join("."));
                }
                i = (scan + 1).min(toks.len());
                continue;
            }

            // `use pkg.types;` or `use pkg.types.sym;`
            if toks[i].is_ident("use") {
                let mut scan = i + 1;
                let mut parts = Vec::new();
                while scan < toks.len() && !toks[scan].is_punct(";") {
                    if toks[scan].kind == WsTokKind::Ident {
                        parts.push(toks[scan].text.clone());
                    }
                    scan += 1;
                }
                if !parts.is_empty() {
                    index.file_imports[file_idx].insert(parts.join("."));
                }
                i = (scan + 1).min(toks.len());
                continue;
            }

            let is_pub = toks[i].is_ident("pub");
            let decl_start = i;
            let kw_idx = if is_pub {
                match ws_next_sig(toks, i + 1) {
                    Some(k) => k,
                    None => break,
                }
            } else {
                i
            };

            // `type ...`
            if toks[kw_idx].is_ident("type") {
                if let Some(name_idx) = ws_next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == WsTokKind::Ident {
                        let tname = toks[name_idx].text.clone();
                        if let Some(after_name) = ws_next_sig(toks, name_idx + 1) {
                            // Generic record: `pub type Pair<A, B> = { first: A, second: B };`
                            if toks[after_name].is_punct("<") {
                                if let Some(gt_idx) =
                                    ws_find_matching(toks, after_name, "<", ">")
                                {
                                    let type_params: Vec<String> = toks[after_name + 1..gt_idx]
                                        .iter()
                                        .filter(|t| t.kind == WsTokKind::Ident)
                                        .map(|t| t.text.clone())
                                        .collect();
                                    if !type_params.is_empty() {
                                        if let Some(eq_idx) = ws_next_sig(toks, gt_idx + 1) {
                                            if toks[eq_idx].is_punct("=") {
                                                if let Some(rhs_idx) =
                                                    ws_next_sig(toks, eq_idx + 1)
                                                {
                                                    if toks[rhs_idx].is_punct("{") {
                                                        if let Some(rb_idx) = ws_find_matching(
                                                            toks, rhs_idx, "{", "}",
                                                        ) {
                                                            let fields = ws_parse_params(
                                                                &toks[rhs_idx + 1..rb_idx],
                                                            );
                                                            let decl_end =
                                                                ws_next_sig(toks, rb_idx + 1)
                                                                    .filter(|&s| {
                                                                        toks[s].is_punct(";")
                                                                    })
                                                                    .unwrap_or(rb_idx);
                                                            let owner_mod =
                                                                index.file_mods[file_idx].clone();
                                                            index.generic_records.insert(
                                                                tname.clone(),
                                                                WsGenericRecordDef {
                                                                    owner_file: file_idx,
                                                                    owner_mod,
                                                                    is_pub,
                                                                    name: tname,
                                                                    type_params,
                                                                    fields,
                                                                    decl_start,
                                                                    decl_end,
                                                                },
                                                            );
                                                            i = decl_end + 1;
                                                            continue;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if toks[after_name].is_punct("=") {
                                if let Some(rhs_idx) = ws_next_sig(toks, after_name + 1) {
                                    if toks[rhs_idx].is_punct("{") {
                                        if let Some(rb_idx) =
                                            ws_find_matching(toks, rhs_idx, "{", "}")
                                        {
                                            let fields =
                                                ws_parse_params(&toks[rhs_idx + 1..rb_idx]);
                                            index.records.insert(tname, fields);
                                            let decl_end = ws_next_sig(toks, rb_idx + 1)
                                                .filter(|&s| toks[s].is_punct(";"))
                                                .unwrap_or(rb_idx);
                                            i = decl_end + 1;
                                            continue;
                                        }
                                    } else {
                                        // Enum type: `pub type Tier = V0 | V1 | V2;`
                                        let mut scan = rhs_idx;
                                        let mut variants = Vec::new();
                                        while scan < toks.len() && !toks[scan].is_punct(";") {
                                            if toks[scan].kind == WsTokKind::Ident {
                                                variants.push(toks[scan].text.clone());
                                            }
                                            scan += 1;
                                        }
                                        if !variants.is_empty() {
                                            index.enums.insert(tname, variants);
                                        }
                                        i = (scan + 1).min(toks.len());
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // `fn ...`
            if toks[kw_idx].is_ident("fn") {
                if let Some(name_idx) = ws_next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == WsTokKind::Ident {
                        let fn_name = toks[name_idx].text.clone();
                        let mut cursor = name_idx + 1;
                        let mut type_params = Vec::new();

                        if let Some(after_name) = ws_next_sig(toks, cursor) {
                            if toks[after_name].is_punct("<") {
                                if let Some(gt_idx) =
                                    ws_find_matching(toks, after_name, "<", ">")
                                {
                                    type_params = toks[after_name + 1..gt_idx]
                                        .iter()
                                        .filter(|t| t.kind == WsTokKind::Ident)
                                        .map(|t| t.text.clone())
                                        .collect();
                                    cursor = gt_idx + 1;
                                }
                            }
                        }

                        if let Some(lp_idx) = ws_next_sig(toks, cursor) {
                            if toks[lp_idx].is_punct("(") {
                                if let Some(rp_idx) =
                                    ws_find_matching(toks, lp_idx, "(", ")")
                                {
                                    let params = ws_parse_params(&toks[lp_idx + 1..rp_idx]);
                                    if let Some(arrow_idx) = ws_next_sig(toks, rp_idx + 1) {
                                        if toks[arrow_idx].is_punct("->") {
                                            let ret_start = arrow_idx + 1;
                                            let mut scan = ret_start;
                                            let mut lb_opt = None;
                                            while scan < toks.len() {
                                                if toks[scan].is_punct("{") {
                                                    lb_opt = Some(scan);
                                                    break;
                                                }
                                                scan += 1;
                                            }
                                            if let Some(lb_idx) = lb_opt {
                                                if let Some(rb_idx) = ws_find_matching(
                                                    toks, lb_idx, "{", "}",
                                                ) {
                                                    let mut ret_end = lb_idx;
                                                    for (k, tok) in toks
                                                        .iter()
                                                        .enumerate()
                                                        .take(lb_idx)
                                                        .skip(ret_start)
                                                    {
                                                        if tok.is_ident("with") {
                                                            ret_end = k;
                                                            break;
                                                        }
                                                    }
                                                    let ret_ty =
                                                        ws_render_toks(&toks[ret_start..ret_end])
                                                            .trim()
                                                            .to_string();

                                                    if !type_params.is_empty() {
                                                        let owner_mod =
                                                            index.file_mods[file_idx].clone();
                                                        index.generic_fns.insert(
                                                            fn_name.clone(),
                                                            WsGenericFnDef {
                                                                owner_file: file_idx,
                                                                owner_mod,
                                                                is_pub,
                                                                name: fn_name,
                                                                type_params,
                                                                params,
                                                                ret_ty,
                                                                body_toks: toks
                                                                    [lb_idx + 1..rb_idx]
                                                                    .to_vec(),
                                                                decl_start,
                                                                decl_end: rb_idx,
                                                            },
                                                        );
                                                    } else {
                                                        index.mono_fn_rets.insert(fn_name, ret_ty);
                                                        index.file_mono_fns[file_idx].push(
                                                            WsMonoFnSpan {
                                                                params,
                                                                sig_start: lp_idx,
                                                                sig_end: lb_idx,
                                                                body_start: lb_idx + 1,
                                                                body_end: rb_idx,
                                                            },
                                                        );
                                                    }
                                                    i = rb_idx + 1;
                                                    continue;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            i += 1;
        }
    }

    index
}

fn ws_to_pascal_segment(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut cap_next = true;
    for ch in ty.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    out
}

fn ws_mangle_generic_record(rec_name: &str, type_args: &[String]) -> String {
    let suffix: String = type_args.iter().map(|t| ws_to_pascal_segment(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

fn ws_mangle_generic_fn(fn_name: &str, type_args: &[String]) -> String {
    let suffix = type_args
        .iter()
        .map(|t| {
            t.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("_");
    format!("{fn_name}_mono_{suffix}")
}

fn ws_subst_type_name(ty: &str, subst: &BTreeMap<String, String>) -> String {
    let trimmed = ty.trim();
    if subst.is_empty() {
        return trimmed.to_string();
    }
    if let Some(direct) = subst.get(trimmed) {
        return direct.clone();
    }
    let toks = ws_lex_simple(trimmed);
    let mut out = String::with_capacity(trimmed.len());
    for t in &toks {
        if t.kind == WsTokKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
                continue;
            }
        }
        out.push_str(&t.text);
    }
    out
}

struct WsRecordMonoWorklist {
    ordered: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    concrete_fields: BTreeMap<String, Vec<(String, String)>>,
    mangled_origin: BTreeMap<String, (String, Vec<String>)>,
}

impl WsRecordMonoWorklist {
    fn new() -> Self {
        Self {
            ordered: Vec::new(),
            seen: BTreeSet::new(),
            concrete_fields: BTreeMap::new(),
            mangled_origin: BTreeMap::new(),
        }
    }

    fn request(
        &mut self,
        tmpl: &WsGenericRecordDef,
        type_args: Vec<String>,
        info: &WsDeclIndex,
    ) -> String {
        let mangled = ws_mangle_generic_record(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let mut resolved_fields = Vec::with_capacity(tmpl.fields.len());
            for (fname, fty) in &tmpl.fields {
                let sub_ty = ws_subst_type_name(fty, &subst);
                let concrete_ty = ws_resolve_type_expr(&sub_ty, info, self);
                resolved_fields.push((fname.clone(), concrete_ty));
            }
            self.concrete_fields.insert(mangled.clone(), resolved_fields);
            self.mangled_origin
                .insert(mangled.clone(), (tmpl.name.clone(), type_args.clone()));
            self.ordered.push((tmpl.name.clone(), type_args));
        }
        mangled
    }
}

fn ws_resolve_type_expr(
    ty_str: &str,
    info: &WsDeclIndex,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> String {
    let trimmed = ty_str.trim();
    if let Some(lt) = trimmed.find('<') {
        if trimmed.ends_with('>') {
            let head = trimmed[..lt].trim();
            if let Some(rec_tmpl) = info.generic_records.get(head) {
                let inner = &trimmed[lt + 1..trimmed.len() - 1];
                let mut resolved_args: Vec<String> = ws_split_type_args_top_level(inner)
                    .into_iter()
                    .map(|arg| ws_resolve_type_expr(&arg, info, rec_worklist))
                    .collect();
                while resolved_args.len() < rec_tmpl.type_params.len() {
                    resolved_args.push("Int".to_string());
                }
                resolved_args.truncate(rec_tmpl.type_params.len());
                return rec_worklist.request(rec_tmpl, resolved_args, info);
            }
        }
    }
    trimmed.to_string()
}

fn ws_bind_type_pattern(
    param_ty: &str,
    arg_ty: &str,
    type_params: &[String],
    subst: &mut BTreeMap<String, String>,
    rec_worklist: &WsRecordMonoWorklist,
) {
    let p = param_ty.trim();
    let a = arg_ty.trim();
    if p.is_empty() || a.is_empty() {
        return;
    }
    if type_params.iter().any(|tp| tp == p) {
        subst.entry(p.to_string()).or_insert_with(|| a.to_string());
        return;
    }
    if let Some(p_lt) = p.find('<') {
        if p.ends_with('>') {
            let p_head = p[..p_lt].trim();
            let p_args = ws_split_type_args_top_level(&p[p_lt + 1..p.len() - 1]);
            if let Some((origin_name, origin_args)) = rec_worklist.mangled_origin.get(a) {
                if origin_name == p_head {
                    for (pa, aa) in p_args.iter().zip(origin_args.iter()) {
                        ws_bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                    return;
                }
            }
            if let Some(a_lt) = a.find('<') {
                if a.ends_with('>') && a[..a_lt].trim() == p_head {
                    let a_args = ws_split_type_args_top_level(&a[a_lt + 1..a.len() - 1]);
                    for (pa, aa) in p_args.iter().zip(a_args.iter()) {
                        ws_bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                }
            }
        }
    }
}

fn ws_lookup_record_fields<'a>(
    rec_name: &str,
    info: &'a WsDeclIndex,
    rec_worklist: &'a WsRecordMonoWorklist,
) -> Option<&'a Vec<(String, String)>> {
    info.records
        .get(rec_name)
        .or_else(|| rec_worklist.concrete_fields.get(rec_name))
}

fn ws_infer_expr_type(
    expr_toks: &[WsTok],
    local_env: &BTreeMap<String, String>,
    info: &WsDeclIndex,
    mono_rets: &BTreeMap<String, String>,
    rec_worklist: &WsRecordMonoWorklist,
) -> Option<String> {
    let first = ws_next_sig(expr_toks, 0)?;
    let last = ws_prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    if slice.first().is_some_and(|t| t.is_punct("("))
        && ws_find_matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        return ws_infer_expr_type(
            &slice[1..slice.len() - 1],
            local_env,
            info,
            mono_rets,
            rec_worklist,
        );
    }

    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    let mut has_arith = false;
    for (idx, t) in slice.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 {
            if t.is_punct("<") {
                let is_generic_head = ws_prev_sig(slice, idx).is_some_and(|p| {
                    slice[p].kind == WsTokKind::Ident
                        && (info.generic_fns.contains_key(&slice[p].text)
                            || info.generic_records.contains_key(&slice[p].text))
                });
                if is_generic_head {
                    angle += 1;
                } else if angle == 0 {
                    return Some("Bool".to_string());
                }
            } else if t.is_punct(">") {
                if angle > 0 {
                    angle -= 1;
                } else {
                    return Some("Bool".to_string());
                }
            } else if angle == 0 && matches!(t.text.as_str(), "==" | "!=" | "<=" | ">=") {
                return Some("Bool".to_string());
            } else if angle == 0
                && matches!(t.text.as_str(), "+" | "-" | "*" | "+?" | "-?" | "*?")
            {
                has_arith = true;
            }
        }
    }

    if slice.len() == 1 {
        let t = &slice[0];
        if t.kind == WsTokKind::Number {
            return Some("Int".to_string());
        }
        if t.kind == WsTokKind::StrLit {
            return Some("String".to_string());
        }
        if t.is_ident("true") || t.is_ident("false") {
            return Some("Bool".to_string());
        }
        if t.kind == WsTokKind::Ident {
            if let Some(ty) = local_env.get(&t.text) {
                return Some(ty.clone());
            }
        }
    }

    if slice[0].is_ident("if") {
        let mut scan = 1usize;
        while scan < slice.len() {
            if slice[scan].is_punct("{") {
                if let Some(rb) = ws_find_matching(slice, scan, "{", "}") {
                    return ws_infer_expr_type(
                        &slice[scan + 1..rb],
                        local_env,
                        info,
                        mono_rets,
                        rec_worklist,
                    );
                }
                break;
            }
            scan += 1;
        }
    }

    if slice[0].is_ident("match") {
        for idx in 1..slice.len() {
            if slice[idx].is_punct("=>") {
                let mut end = idx + 1;
                let mut p = 0usize;
                let mut b = 0usize;
                while end < slice.len() {
                    if slice[end].is_punct("(") {
                        p += 1;
                    } else if slice[end].is_punct(")") {
                        p = p.saturating_sub(1);
                    } else if slice[end].is_punct("{") {
                        b += 1;
                    } else if slice[end].is_punct("}") {
                        if b == 0 {
                            break;
                        }
                        b -= 1;
                    } else if slice[end].is_punct(",") && p == 0 && b == 0 {
                        break;
                    }
                    end += 1;
                }
                return ws_infer_expr_type(
                    &slice[idx + 1..end],
                    local_env,
                    info,
                    mono_rets,
                    rec_worklist,
                );
            }
        }
    }

    if slice.len() >= 3 && slice[slice.len() - 1].kind == WsTokKind::Ident {
        if let Some(dot_idx) = ws_prev_sig(slice, slice.len() - 1) {
            if slice[dot_idx].is_punct(".") {
                let field_name = &slice[slice.len() - 1].text;
                if dot_idx == 1
                    && slice[0].kind == WsTokKind::Ident
                    && info.enums.contains_key(&slice[0].text)
                {
                    return Some(slice[0].text.clone());
                }
                if let Some(base_ty) = ws_infer_expr_type(
                    &slice[..dot_idx],
                    local_env,
                    info,
                    mono_rets,
                    rec_worklist,
                ) {
                    if let Some(fields) = ws_lookup_record_fields(&base_ty, info, rec_worklist) {
                        for (fname, fty) in fields {
                            if fname == field_name {
                                return Some(fty.clone());
                            }
                        }
                    }
                }
            }
        }
    }

    if slice[0].kind == WsTokKind::Ident
        && ws_lookup_record_fields(&slice[0].text, info, rec_worklist).is_some()
    {
        if let Some(lb) = ws_next_sig(slice, 1) {
            if slice[lb].is_punct("{")
                && ws_find_matching(slice, lb, "{", "}") == Some(slice.len() - 1)
            {
                return Some(slice[0].text.clone());
            }
        }
    }

    if slice[0].kind == WsTokKind::Ident {
        let callee = &slice[0].text;
        if let Some(after_callee) = ws_next_sig(slice, 1) {
            if slice[after_callee].is_punct("<") {
                if let Some(gt) = ws_find_matching(slice, after_callee, "<", ">") {
                    if let Some(lp) = ws_next_sig(slice, gt + 1) {
                        if slice[lp].is_punct("(")
                            && ws_find_matching(slice, lp, "(", ")") == Some(slice.len() - 1)
                        {
                            if let Some(tmpl) = info.generic_fns.get(callee) {
                                let targs = ws_split_type_args_top_level(&ws_render_toks(
                                    &slice[after_callee + 1..gt],
                                ));
                                let mut subst = BTreeMap::new();
                                for (tp, ta) in tmpl.type_params.iter().zip(targs.iter()) {
                                    subst.insert(tp.clone(), ta.clone());
                                }
                                return Some(ws_subst_type_name(&tmpl.ret_ty, &subst));
                            }
                        }
                    }
                }
            } else if slice[after_callee].is_punct("(")
                && ws_find_matching(slice, after_callee, "(", ")") == Some(slice.len() - 1)
            {
                if let Some(ret) = mono_rets.get(callee) {
                    return Some(ret.clone());
                }
                if let Some(tmpl) = info.generic_fns.get(callee) {
                    let inner = &slice[after_callee + 1..slice.len() - 1];
                    let arg_spans = ws_split_top_level_args(inner);
                    let mut subst = BTreeMap::new();
                    for (idx, (as_, ae)) in arg_spans.iter().enumerate() {
                        if let Some((_, pty)) = tmpl.params.get(idx) {
                            if let Some(inferred) = ws_infer_expr_type(
                                &inner[*as_..*ae],
                                local_env,
                                info,
                                mono_rets,
                                rec_worklist,
                            ) {
                                ws_bind_type_pattern(
                                    pty,
                                    &inferred,
                                    &tmpl.type_params,
                                    &mut subst,
                                    rec_worklist,
                                );
                            }
                        }
                    }
                    return Some(ws_subst_type_name(&tmpl.ret_ty, &subst));
                }
            }
        }
    }

    if has_arith {
        return Some("Int".to_string());
    }

    None
}

struct WsFnMonoWorklist {
    queue: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    mono_rets: BTreeMap<String, String>,
}

impl WsFnMonoWorklist {
    fn new(initial_mono_rets: BTreeMap<String, String>) -> Self {
        Self {
            queue: Vec::new(),
            seen: BTreeSet::new(),
            mono_rets: initial_mono_rets,
        }
    }

    fn request(
        &mut self,
        tmpl: &WsGenericFnDef,
        type_args: Vec<String>,
        info: &WsDeclIndex,
        rec_worklist: &mut WsRecordMonoWorklist,
    ) -> String {
        let mangled = ws_mangle_generic_fn(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let raw_ret = ws_subst_type_name(&tmpl.ret_ty, &subst);
            let concrete_ret = ws_resolve_type_expr(&raw_ret, info, rec_worklist);
            self.mono_rets.insert(mangled.clone(), concrete_ret);
            self.queue.push((tmpl.name.clone(), type_args));
        }
        mangled
    }
}

fn ws_expand_concrete_spread_fields(
    inner_fields: &[WsTok],
    declared_fields: &[(String, String)],
    caller_file: usize,
    env: &BTreeMap<String, String>,
    type_subst: &BTreeMap<String, String>,
    info: &WsDeclIndex,
    fn_worklist: &mut WsFnMonoWorklist,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> Option<String> {
    let field_spans = ws_split_top_level_args(inner_fields);
    let mut base_expr: Option<String> = None;
    let mut explicit_fields: BTreeMap<String, String> = BTreeMap::new();

    for (fs, fe) in field_spans {
        let fslice = &inner_fields[fs..fe];
        let Some(first_idx) = ws_next_sig(fslice, 0) else {
            continue;
        };
        if fslice[first_idx].is_punct("..") {
            let rewritten_base = ws_rewrite_body_tokens(
                &fslice[first_idx + 1..],
                caller_file,
                env,
                type_subst,
                info,
                fn_worklist,
                rec_worklist,
            );
            base_expr = Some(rewritten_base.trim().to_string());
        } else if fslice[first_idx].kind == WsTokKind::Ident {
            let fname = fslice[first_idx].text.clone();
            if let Some(colon_idx) = ws_next_sig(fslice, first_idx + 1) {
                if fslice[colon_idx].is_punct(":") {
                    let rewritten_val = ws_rewrite_body_tokens(
                        &fslice[colon_idx + 1..],
                        caller_file,
                        env,
                        type_subst,
                        info,
                        fn_worklist,
                        rec_worklist,
                    );
                    explicit_fields.insert(fname, rewritten_val.trim().to_string());
                }
            }
        }
    }

    let base = base_expr?;
    let mut rendered_fields = Vec::with_capacity(declared_fields.len());
    for (fname, _) in declared_fields {
        if let Some(val) = explicit_fields.get(fname) {
            rendered_fields.push(format!("{fname}: {val}"));
        } else {
            rendered_fields.push(format!("{fname}: {base}.{fname}"));
        }
    }
    Some(rendered_fields.join(", "))
}

fn ws_rewrite_body_tokens(
    body: &[WsTok],
    caller_file: usize,
    initial_env: &BTreeMap<String, String>,
    type_subst: &BTreeMap<String, String>,
    info: &WsDeclIndex,
    fn_worklist: &mut WsFnMonoWorklist,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> String {
    let mut env = initial_env.clone();
    let mut out = String::with_capacity(body.len() * 4);
    let mut i = 0usize;

    while i < body.len() {
        // Track `for var in ...` loop variables as `Int`
        if body[i].is_ident("for") {
            if let Some(v_idx) = ws_next_sig(body, i + 1) {
                if body[v_idx].kind == WsTokKind::Ident {
                    env.insert(body[v_idx].text.clone(), "Int".to_string());
                }
            }
            out.push_str(&body[i].text);
            i += 1;
            continue;
        }

        // Track `let name [: Ty] = expr;` and `var name [: Ty] = expr;`
        if body[i].is_ident("let") || body[i].is_ident("var") {
            if let Some(name_idx) = ws_next_sig(body, i + 1) {
                if body[name_idx].kind == WsTokKind::Ident {
                    let var_name = body[name_idx].text.clone();
                    if let Some(after_name) = ws_next_sig(body, name_idx + 1) {
                        let mut explicit_ty: Option<String> = None;
                        let eq_idx_opt = if body[after_name].is_punct(":") {
                            let mut scan = after_name + 1;
                            let mut found_eq = None;
                            let mut angle = 0usize;
                            while scan < body.len() {
                                if body[scan].is_punct("<") {
                                    angle += 1;
                                } else if body[scan].is_punct(">") {
                                    angle = angle.saturating_sub(1);
                                } else if angle == 0 && body[scan].is_punct("=") {
                                    found_eq = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }
                            if let Some(eq_idx) = found_eq {
                                explicit_ty = Some(
                                    ws_render_toks(&body[after_name + 1..eq_idx])
                                        .trim()
                                        .to_string(),
                                );
                            }
                            found_eq
                        } else if body[after_name].is_punct("=") {
                            Some(after_name)
                        } else {
                            None
                        };

                        if let Some(eq_idx) = eq_idx_opt {
                            let mut scan = eq_idx + 1;
                            let mut p = 0usize;
                            let mut b = 0usize;
                            let mut semi_idx = None;
                            while scan < body.len() {
                                if body[scan].is_punct("(") {
                                    p += 1;
                                } else if body[scan].is_punct(")") {
                                    p = p.saturating_sub(1);
                                } else if body[scan].is_punct("{") {
                                    b += 1;
                                } else if body[scan].is_punct("}") {
                                    b = b.saturating_sub(1);
                                } else if body[scan].is_punct(";") && p == 0 && b == 0 {
                                    semi_idx = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }

                            if let Some(semi) = semi_idx {
                                let rhs_slice = &body[eq_idx + 1..semi];
                                let resolved_explicit = explicit_ty.map(|ty| {
                                    let sub = ws_subst_type_name(&ty, type_subst);
                                    ws_resolve_type_expr(&sub, info, rec_worklist)
                                });
                                let rewritten_rhs = ws_rewrite_body_tokens(
                                    rhs_slice,
                                    caller_file,
                                    &env,
                                    type_subst,
                                    info,
                                    fn_worklist,
                                    rec_worklist,
                                );
                                let inferred = resolved_explicit.clone().or_else(|| {
                                    let rtoks = ws_lex_simple(&rewritten_rhs);
                                    ws_infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &fn_worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        ws_infer_expr_type(
                                            rhs_slice,
                                            &env,
                                            info,
                                            &fn_worklist.mono_rets,
                                            rec_worklist,
                                        )
                                    })
                                });
                                if let Some(ty) = inferred {
                                    env.insert(var_name.clone(), ty);
                                }
                                if let Some(ref cty) = resolved_explicit {
                                    let kw = &body[i].text;
                                    out.push_str(&format!("{kw} {var_name}: {cty} ="));
                                } else {
                                    out.push_str(&ws_render_toks(&body[i..=eq_idx]));
                                }
                                out.push_str(&rewritten_rhs);
                                out.push(';');
                                i = semi + 1;
                                continue;
                            }
                        }
                    }
                }
            }
            out.push_str(&body[i].text);
            i += 1;
            continue;
        }

        // Cross-module concrete record spread: `RecName { ..base, f1: v1 }`
        if body[i].kind == WsTokKind::Ident {
            if let Some(declared_fields) = info.records.get(&body[i].text) {
                if let Some(lb_idx) = ws_next_sig(body, i + 1) {
                    if body[lb_idx].is_punct("{") {
                        if let Some(rb_idx) = ws_find_matching(body, lb_idx, "{", "}") {
                            let inner_fields = &body[lb_idx + 1..rb_idx];
                            if inner_fields.iter().any(|t| t.is_punct("..")) {
                                if let Some(expanded) = ws_expand_concrete_spread_fields(
                                    inner_fields,
                                    declared_fields,
                                    caller_file,
                                    &env,
                                    type_subst,
                                    info,
                                    fn_worklist,
                                    rec_worklist,
                                ) {
                                    out.push_str(&body[i].text);
                                    out.push_str(" { ");
                                    out.push_str(&expanded);
                                    out.push_str(" }");
                                    i = rb_idx + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Generic record literal: `Pair<A, B> { ... }` or `Pair { ... }`
        if body[i].kind == WsTokKind::Ident {
            if let Some(rec_tmpl) = info.generic_records.get(&body[i].text) {
                if info.is_accessible(
                    caller_file,
                    rec_tmpl.owner_file,
                    rec_tmpl.owner_mod.as_deref(),
                    &rec_tmpl.name,
                    rec_tmpl.is_pub,
                ) {
                    if let Some(after_name) = ws_next_sig(body, i + 1) {
                        if body[after_name].is_punct("<") {
                            if let Some(gt_idx) = ws_find_matching(body, after_name, "<", ">") {
                                if let Some(lb_idx) = ws_next_sig(body, gt_idx + 1) {
                                    if body[lb_idx].is_punct("{") {
                                        if let Some(rb_idx) =
                                            ws_find_matching(body, lb_idx, "{", "}")
                                        {
                                            let raw_args = ws_split_type_args_top_level(
                                                &ws_render_toks(&body[after_name + 1..gt_idx]),
                                            );
                                            let mut targs: Vec<String> = raw_args
                                                .into_iter()
                                                .map(|a| {
                                                    let sub = ws_subst_type_name(&a, type_subst);
                                                    ws_resolve_type_expr(&sub, info, rec_worklist)
                                                })
                                                .collect();
                                            while targs.len() < rec_tmpl.type_params.len() {
                                                targs.push("Int".to_string());
                                            }
                                            targs.truncate(rec_tmpl.type_params.len());

                                            let mangled =
                                                rec_worklist.request(rec_tmpl, targs, info);
                                            let inner_fields = &body[lb_idx + 1..rb_idx];
                                            let rewritten_fields = ws_rewrite_body_tokens(
                                                inner_fields,
                                                caller_file,
                                                &env,
                                                type_subst,
                                                info,
                                                fn_worklist,
                                                rec_worklist,
                                            );
                                            out.push_str(&mangled);
                                            out.push_str(" {");
                                            out.push_str(&rewritten_fields);
                                            out.push('}');
                                            i = rb_idx + 1;
                                            continue;
                                        }
                                    }
                                }
                            }
                        } else if body[after_name].is_punct("{") {
                            if let Some(rb_idx) = ws_find_matching(body, after_name, "{", "}") {
                                let inner_fields = &body[after_name + 1..rb_idx];
                                let field_spans = ws_split_top_level_args(inner_fields);
                                let mut inferred_subst: BTreeMap<String, String> = BTreeMap::new();
                                let mut rewritten_parts: Vec<String> =
                                    Vec::with_capacity(field_spans.len());

                                for (fs, fe) in field_spans {
                                    let fslice = &inner_fields[fs..fe];
                                    let Some(first_idx) = ws_next_sig(fslice, 0) else {
                                        continue;
                                    };
                                    if fslice[first_idx].kind == WsTokKind::Ident {
                                        let fname = fslice[first_idx].text.clone();
                                        if let Some(colon_idx) = ws_next_sig(fslice, first_idx + 1)
                                        {
                                            if fslice[colon_idx].is_punct(":") {
                                                let val_slice = &fslice[colon_idx + 1..];
                                                let rewritten_val = ws_rewrite_body_tokens(
                                                    val_slice,
                                                    caller_file,
                                                    &env,
                                                    type_subst,
                                                    info,
                                                    fn_worklist,
                                                    rec_worklist,
                                                );
                                                if let Some((_, field_ty_pat)) = rec_tmpl
                                                    .fields
                                                    .iter()
                                                    .find(|(n, _)| n == &fname)
                                                {
                                                    let rtoks = ws_lex_simple(&rewritten_val);
                                                    let val_ty = ws_infer_expr_type(
                                                        &rtoks,
                                                        &env,
                                                        info,
                                                        &fn_worklist.mono_rets,
                                                        rec_worklist,
                                                    )
                                                    .or_else(|| {
                                                        ws_infer_expr_type(
                                                            val_slice,
                                                            &env,
                                                            info,
                                                            &fn_worklist.mono_rets,
                                                            rec_worklist,
                                                        )
                                                    });
                                                    if let Some(vt) = val_ty {
                                                        ws_bind_type_pattern(
                                                            field_ty_pat,
                                                            &vt,
                                                            &rec_tmpl.type_params,
                                                            &mut inferred_subst,
                                                            rec_worklist,
                                                        );
                                                    }
                                                }
                                                rewritten_parts.push(format!(
                                                    "{fname}: {}",
                                                    rewritten_val.trim()
                                                ));
                                            }
                                        }
                                    }
                                }

                                let targs: Vec<String> = rec_tmpl
                                    .type_params
                                    .iter()
                                    .map(|tp| {
                                        inferred_subst
                                            .get(tp)
                                            .cloned()
                                            .unwrap_or_else(|| "Int".to_string())
                                    })
                                    .collect();
                                let mangled = rec_worklist.request(rec_tmpl, targs, info);
                                out.push_str(&mangled);
                                out.push_str(" { ");
                                out.push_str(&rewritten_parts.join(", "));
                                out.push_str(" }");
                                i = rb_idx + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        // Generic function call: `callee<T1, T2>(args...)` or `callee(args...)`
        if body[i].kind == WsTokKind::Ident {
            if let Some(tmpl) = info.generic_fns.get(&body[i].text) {
                if info.is_accessible(
                    caller_file,
                    tmpl.owner_file,
                    tmpl.owner_mod.as_deref(),
                    &tmpl.name,
                    tmpl.is_pub,
                ) {
                    if let Some(after_name) = ws_next_sig(body, i + 1) {
                        // Explicit type args `callee<T1, T2>(args...)`
                        if body[after_name].is_punct("<") {
                            if let Some(gt_idx) = ws_find_matching(body, after_name, "<", ">") {
                                if let Some(lp_idx) = ws_next_sig(body, gt_idx + 1) {
                                    if body[lp_idx].is_punct("(") {
                                        if let Some(rp_idx) =
                                            ws_find_matching(body, lp_idx, "(", ")")
                                        {
                                            let raw_targs = ws_split_type_args_top_level(
                                                &ws_render_toks(&body[after_name + 1..gt_idx]),
                                            );
                                            let mut targs: Vec<String> = raw_targs
                                                .into_iter()
                                                .map(|a| {
                                                    let sub = ws_subst_type_name(&a, type_subst);
                                                    ws_resolve_type_expr(&sub, info, rec_worklist)
                                                })
                                                .collect();
                                            while targs.len() < tmpl.type_params.len() {
                                                targs.push("Int".to_string());
                                            }
                                            targs.truncate(tmpl.type_params.len());

                                            let inner_args = &body[lp_idx + 1..rp_idx];
                                            let arg_spans = ws_split_top_level_args(inner_args);
                                            let mut rewritten_parts =
                                                Vec::with_capacity(arg_spans.len());
                                            for (as_, ae) in arg_spans {
                                                let r = ws_rewrite_body_tokens(
                                                    &inner_args[as_..ae],
                                                    caller_file,
                                                    &env,
                                                    type_subst,
                                                    info,
                                                    fn_worklist,
                                                    rec_worklist,
                                                );
                                                rewritten_parts.push(r.trim().to_string());
                                            }

                                            let mangled = fn_worklist.request(
                                                tmpl,
                                                targs,
                                                info,
                                                rec_worklist,
                                            );
                                            out.push_str(&mangled);
                                            out.push('(');
                                            out.push_str(&rewritten_parts.join(", "));
                                            out.push(')');
                                            i = rp_idx + 1;
                                            continue;
                                        }
                                    }
                                }
                            }
                        } else if body[after_name].is_punct("(") {
                            if let Some(rp_idx) = ws_find_matching(body, after_name, "(", ")") {
                                let inner_args = &body[after_name + 1..rp_idx];
                                let arg_spans = ws_split_top_level_args(inner_args);
                                let mut subst: BTreeMap<String, String> = BTreeMap::new();
                                let mut rewritten_parts = Vec::with_capacity(arg_spans.len());

                                for (arg_idx, (as_, ae)) in arg_spans.iter().enumerate() {
                                    let arg_slice = &inner_args[*as_..*ae];
                                    let rewritten_arg = ws_rewrite_body_tokens(
                                        arg_slice,
                                        caller_file,
                                        &env,
                                        type_subst,
                                        info,
                                        fn_worklist,
                                        rec_worklist,
                                    );
                                    if let Some((_, pty)) = tmpl.params.get(arg_idx) {
                                        let rtoks = ws_lex_simple(&rewritten_arg);
                                        let inferred = ws_infer_expr_type(
                                            &rtoks,
                                            &env,
                                            info,
                                            &fn_worklist.mono_rets,
                                            rec_worklist,
                                        )
                                        .or_else(|| {
                                            ws_infer_expr_type(
                                                arg_slice,
                                                &env,
                                                info,
                                                &fn_worklist.mono_rets,
                                                rec_worklist,
                                            )
                                        });
                                        if let Some(ty) = inferred {
                                            ws_bind_type_pattern(
                                                pty,
                                                &ty,
                                                &tmpl.type_params,
                                                &mut subst,
                                                rec_worklist,
                                            );
                                        }
                                    }
                                    rewritten_parts.push(rewritten_arg.trim().to_string());
                                }

                                let targs: Vec<String> = tmpl
                                    .type_params
                                    .iter()
                                    .map(|tp| {
                                        subst
                                            .get(tp)
                                            .cloned()
                                            .unwrap_or_else(|| "Int".to_string())
                                    })
                                    .collect();
                                let mangled =
                                    fn_worklist.request(tmpl, targs, info, rec_worklist);
                                out.push_str(&mangled);
                                out.push('(');
                                out.push_str(&rewritten_parts.join(", "));
                                out.push(')');
                                i = rp_idx + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        out.push_str(&body[i].text);
        i += 1;
    }

    out
}

fn ws_rewrite_sig_types(
    sig_toks: &[WsTok],
    info: &WsDeclIndex,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < sig_toks.len() {
        if sig_toks[i].kind == WsTokKind::Ident && info.generic_records.contains_key(&sig_toks[i].text)
        {
            if let Some(lt) = ws_next_sig(sig_toks, i + 1) {
                if sig_toks[lt].is_punct("<") {
                    if let Some(gt) = ws_find_matching(sig_toks, lt, "<", ">") {
                        let full_ty = ws_render_toks(&sig_toks[i..=gt]);
                        let resolved = ws_resolve_type_expr(&full_ty, info, rec_worklist);
                        out.push_str(&resolved);
                        i = gt + 1;
                        continue;
                    }
                }
            }
        }
        out.push_str(&sig_toks[i].text);
        i += 1;
    }
    out
}

/// Idempotently normalizes cross-module generic declarations (`pub type Pair<A, B>`
/// and `pub fn id<T>`), cross-module `|>` pipe chains, and cross-module record
/// spreads (`Rec { ..base, field: val }`) across a multi-file `.gift` workspace.
///
/// Guarantees:
/// - Respects module export visibility: private (non-`pub`) generic functions are
///   never exported or monomorphized for cross-module callers.
/// - Emits each concrete monomorphized type and function exactly once in its
///   owning module so `merge_resolved_workspace` never sees symbol collisions.
/// - Idempotent: running twice produces byte-identical output.
pub fn normalize_cross_module_generics_in_workspace(files: &[SourceFile]) -> Vec<SourceFile> {
    if files.is_empty() {
        return Vec::new();
    }

    // Step 1: Desugar `|>` pipes per file so generic callees behind pipes are visible.
    let pipe_desugared: Vec<SourceFile> = files
        .iter()
        .map(|f| SourceFile {
            path: f.path.clone(),
            content: ws_desugar_pipes_in_source(&f.content),
        })
        .collect();

    let file_toks: Vec<Vec<WsTok>> = pipe_desugared
        .iter()
        .map(|f| ws_lex_simple(&f.content))
        .collect();
    let info = ws_collect_workspace_decls(&file_toks);

    let any_spread = pipe_desugared.iter().any(|f| f.content.contains(".."));
    if info.generic_records.is_empty() && info.generic_fns.is_empty() && !any_spread {
        return pipe_desugared;
    }

    let mut rec_worklist = WsRecordMonoWorklist::new();
    let mut fn_worklist = WsFnMonoWorklist::new(info.mono_fn_rets.clone());
    let empty_subst: BTreeMap<String, String> = BTreeMap::new();

    // Collect token ranges of generic declarations to omit per file.
    let mut omit_ranges: Vec<Vec<(usize, usize)>> = vec![Vec::new(); files.len()];
    for rec in info.generic_records.values() {
        omit_ranges[rec.owner_file].push((rec.decl_start, rec.decl_end));
    }
    for func in info.generic_fns.values() {
        omit_ranges[func.owner_file].push((func.decl_start, func.decl_end));
    }
    for ranges in &mut omit_ranges {
        ranges.sort_unstable();
    }

    // Step 2: Rewrite every non-generic function signature & body in every file.
    let mut base_file_sources: Vec<String> = Vec::with_capacity(files.len());
    for (file_idx, toks) in file_toks.iter().enumerate() {
        let mut replacements: BTreeMap<usize, (usize, String)> = BTreeMap::new();
        for &(s, e) in &omit_ranges[file_idx] {
            replacements.insert(s, (e + 1, String::new()));
        }

        for mono in &info.file_mono_fns[file_idx] {
            let rewritten_sig =
                ws_rewrite_sig_types(&toks[mono.sig_start..mono.sig_end], &info, &mut rec_worklist);
            let mut init_env: BTreeMap<String, String> = BTreeMap::new();
            for (pname, pty) in &mono.params {
                let resolved_pty = ws_resolve_type_expr(pty, &info, &mut rec_worklist);
                init_env.insert(pname.clone(), resolved_pty);
            }
            let rewritten_body = ws_rewrite_body_tokens(
                &toks[mono.body_start..mono.body_end],
                file_idx,
                &init_env,
                &empty_subst,
                &info,
                &mut fn_worklist,
                &mut rec_worklist,
            );
            replacements.insert(mono.sig_start, (mono.sig_end, rewritten_sig));
            replacements.insert(mono.body_start, (mono.body_end, rewritten_body));
        }

        let mut rebuilt = String::with_capacity(pipe_desugared[file_idx].content.len());
        let mut cursor = 0usize;
        while cursor < toks.len() {
            if let Some((end_idx, repl)) = replacements.get(&cursor) {
                rebuilt.push_str(repl);
                cursor = *end_idx;
            } else {
                rebuilt.push_str(&toks[cursor].text);
                cursor += 1;
            }
        }
        base_file_sources.push(rebuilt);
    }

    // Step 3: Drain monomorphized generic functions to fixed point, routing each
    // emitted specialization to its owning module file.
    let mut extra_fn_decls: Vec<Vec<String>> = vec![Vec::new(); files.len()];
    let mut q_idx = 0usize;
    while q_idx < fn_worklist.queue.len() {
        let (fn_name, type_args) = fn_worklist.queue[q_idx].clone();
        q_idx += 1;
        let Some(tmpl) = info.generic_fns.get(&fn_name) else {
            continue;
        };

        let mut subst = BTreeMap::new();
        for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
            subst.insert(tp.clone(), ta.clone());
        }

        let mangled = ws_mangle_generic_fn(&tmpl.name, &type_args);
        let mut param_strs = Vec::with_capacity(tmpl.params.len());
        let mut fn_env = BTreeMap::new();
        for (pname, pty) in &tmpl.params {
            let sub_pty = ws_subst_type_name(pty, &subst);
            let concrete_pty = ws_resolve_type_expr(&sub_pty, &info, &mut rec_worklist);
            fn_env.insert(pname.clone(), concrete_pty.clone());
            param_strs.push(format!("{pname}: {concrete_pty}"));
        }
        let raw_ret = ws_subst_type_name(&tmpl.ret_ty, &subst);
        let concrete_ret = ws_resolve_type_expr(&raw_ret, &info, &mut rec_worklist);

        let rewritten_body = ws_rewrite_body_tokens(
            &tmpl.body_toks,
            tmpl.owner_file,
            &fn_env,
            &subst,
            &info,
            &mut fn_worklist,
            &mut rec_worklist,
        );

        let vis = if tmpl.is_pub { "pub " } else { "" };
        let emitted_fn = format!(
            "\n{vis}fn {mangled}({}) -> {concrete_ret} {{{rewritten_body}}}\n",
            param_strs.join(", ")
        );
        extra_fn_decls[tmpl.owner_file].push(emitted_fn);
    }

    // Step 4: Emit each concrete monomorphized generic record once in its owning file.
    let mut extra_rec_decls: Vec<Vec<String>> = vec![Vec::new(); files.len()];
    for (rec_name, type_args) in &rec_worklist.ordered {
        let Some(tmpl) = info.generic_records.get(rec_name) else {
            continue;
        };
        let mangled = ws_mangle_generic_record(rec_name, type_args);
        let Some(fields) = rec_worklist.concrete_fields.get(&mangled) else {
            continue;
        };
        let field_strs: Vec<String> = fields.iter().map(|(n, ty)| format!("{n}: {ty}")).collect();
        let vis = if tmpl.is_pub { "pub " } else { "" };
        extra_rec_decls[tmpl.owner_file].push(format!(
            "\n{vis}type {mangled} = {{ {} }};\n",
            field_strs.join(", ")
        ));
    }

    // Step 5: Assemble final normalized workspace files.
    let mut out_files = Vec::with_capacity(files.len());
    for file_idx in 0..files.len() {
        let mut content = base_file_sources[file_idx].clone();
        for rec_decl in &extra_rec_decls[file_idx] {
            content.push_str(rec_decl);
        }
        for fn_decl in &extra_fn_decls[file_idx] {
            content.push_str(fn_decl);
        }
        out_files.push(SourceFile {
            path: files[file_idx].path.clone(),
            content,
        });
    }

    out_files
}

// ============================================================================
// Cross-Module Generic & Polymorphic Workspace Generators
// ============================================================================

/// Valid Generic Template A: 3-file cross-module generic settlement DAG
/// (`src/types.gift` -> `src/engine.gift` -> `src/app.gift`) combining
/// `pub type Pair<A, B>`, `pub fn id<T>`, `pub fn first_of<A, B>`,
/// `pub fn second_of<A, B>`, cross-module `|>` pipes, record spreads
/// `{ ..base, ... }`, exhaustive `match`, and bounded `for` loops.
fn generate_valid_cross_module_generic_settlement(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Tier");
    let rec_name = fresh_upper(rng, &mut used, "Entry");
    let pair_name = fresh_upper(rng, &mut used, "Pair");
    let f1 = fresh_lower(rng, &mut used, "gross");
    let f2 = fresh_lower(rng, &mut used, "basis");
    let f3 = fresh_lower(rng, &mut used, "tier");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let first_fn = fresh_lower(rng, &mut used, "first_of");
    let second_fn = fresh_lower(rng, &mut used, "second_of");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let settle_fn = fresh_lower(rng, &mut used, "settle");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 14);
    let w1 = rng.range_i128(2, 6);
    let w2 = rng.range_i128(1, 11);
    let bonus = rng.range_i128(3, 25);
    let boost = rng.range_i128(2, 18);

    let init_acc = rng.range_i128(1, 35);
    let base_f1 = rng.range_i128(15, 65);
    let step_f1 = rng.range_i128(3, 12);
    let base_f2 = rng.range_i128(5, 30);
    let rounds = rng.range_i128(2, 5);
    let c1_f1 = rng.range_i128(20, 75);
    let c1_f2 = rng.range_i128(6, 35);
    let c2_f1 = rng.range_i128(18, 70);
    let c2_f2 = rng.range_i128(4, 28);

    let score_oracle = |v_idx: usize, x: i128| -> i128 {
        match v_idx {
            0 => x + w0,
            1 => x * w1,
            _ => x - w2,
        }
    };
    let settle_oracle = |v1_i: i128, v2_i: i128, v_idx: usize, active: bool| -> i128 {
        let net = (v1_i + boost) + v2_i;
        let scored = score_oracle(v_idx, net);
        if active { scored + bonus } else { scored }
    };

    let mut expected = init_acc;
    for i in 0..rounds {
        expected += settle_oracle(base_f1 + i * step_f1, base_f2 + i, 0, i == 0);
    }
    expected += settle_oracle(c1_f1, c1_f2, 1, true);
    expected += settle_oracle(c2_f1, c2_f2, 2, false);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {v0} | {v1} | {v2};\n\
         pub type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\
         pub type {pair_name}<A, B> = {{ first: A, second: B }};\n\n\
         pub fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         pub fn {first_fn}<A, B>(p: {pair_name}<A, B>) -> A {{\n\
         \x20   p.first\n\
         }}\n\n\
         pub fn {second_fn}<A, B>(p: {pair_name}<A, B>) -> B {{\n\
         \x20   p.second\n\
         }}\n"
    );

    let engine_src = format!(
        "module pkg.engine;\n\n\
         use pkg.types;\n\n\
         pub fn {score_fn}(t: {enum_name}, x: Int) -> Int {{\n\
         \x20   match t {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         pub fn {settle_fn}(base: {rec_name}, boost: Int, active: Bool) -> Int {{\n\
         \x20   let b_id = active |> {id_fn};\n\
         \x20   let upd = {rec_name} {{ ..base, {f1}: base.{f1} +? boost }};\n\
         \x20   let upd_id = {id_fn}<{rec_name}>(upd);\n\
         \x20   let net = (upd_id.{f1} +? upd_id.{f2}) |> {id_fn};\n\
         \x20   let tag_p = {pair_name}<Int, Bool> {{ first: net, second: b_id }};\n\
         \x20   let val = {first_fn}(tag_p);\n\
         \x20   let flag = {second_fn}(tag_p);\n\
         \x20   let t_id = upd_id.{f3} |> {id_fn};\n\
         \x20   let scored = {score_fn}(t_id, val);\n\
         \x20   if flag {{\n\
         \x20       scored +? {bonus}\n\
         \x20   }} else {{\n\
         \x20       scored\n\
         \x20   }}\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.engine;\n\n\
         pub fn main() -> Int {{\n\
         \x20   var acc: Int = {init_acc} |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let r0 = {rec_name} {{\n\
         \x20           {f1}: {base_f1} +? (i *? {step_f1}),\n\
         \x20           {f2}: {base_f2} +? i,\n\
         \x20           {f3}: {enum_name}.{v0},\n\
         \x20       }};\n\
         \x20       let s0 = {settle_fn}(r0, {boost}, i == 0);\n\
         \x20       acc = acc +? s0;\n\
         \x20   }}\n\
         \x20   let r1 = {rec_name} {{ {f1}: {c1_f1}, {f2}: {c1_f2}, {f3}: {enum_name}.{v1} }};\n\
         \x20   let r2 = {rec_name} {{ {f1}: {c2_f1}, {f2}: {c2_f2}, {f3}: {enum_name}.{v2} }};\n\
         \x20   let s1 = {settle_fn}(r1, {boost}, true);\n\
         \x20   let s2 = {settle_fn}(r2, {boost}, false);\n\
         \x20   (acc +? s1) +? s2\n\
         }}\n"
    );

    let types_file = SourceFile {
        path: "src/types.gift".to_string(),
        content: types_src,
    };
    let engine_file = SourceFile {
        path: "src/engine.gift".to_string(),
        content: engine_src,
    };
    let app_file = SourceFile {
        path: "src/app.gift".to_string(),
        content: app_src,
    };

    let files = if rng.next_usize(2) == 0 {
        vec![app_file, engine_file, types_file]
    } else {
        vec![types_file, engine_file, app_file]
    };

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files,
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Valid Generic Template B: 3-file cross-module polymorphic selector workspace
/// (`src/types.gift` -> `src/engine.gift` -> `src/app.gift`) exercising
/// `id<T>`, `select_left<A, B>`, `pick_if<T>` across `Int`, `Bool`, imported
/// enums, and imported records with record spreads and `|>` pipes.
fn generate_valid_cross_module_generic_selector(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Lane");
    let rec_name = fresh_upper(rng, &mut used, "Slot");
    let f1 = fresh_lower(rng, &mut used, "hi");
    let f2 = fresh_lower(rng, &mut used, "lo");
    let f3 = fresh_lower(rng, &mut used, "lane");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let sel_fn = fresh_lower(rng, &mut used, "select_left");
    let pick_fn = fresh_lower(rng, &mut used, "pick_if");
    let rate_fn = fresh_lower(rng, &mut used, "rate");
    let process_fn = fresh_lower(rng, &mut used, "process");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 12);
    let w1 = rng.range_i128(2, 6);
    let w2 = rng.range_i128(1, 10);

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

    let chosen_i = if cmp_holds { a_val } else { b_val };
    let chosen_b = cmp_holds;
    let mut acc = chosen_i;
    for i in 0..rounds {
        let is_zero = i == 0;
        let f1_v = if is_zero { a_val + delta } else { b_val + i };
        let f2_v = if is_zero { b_val } else { a_val };
        let v_idx = if is_zero { 0 } else { 1 };
        acc += rate_oracle(v_idx, (f1_v + delta) + f2_v);
    }
    let tail_v = if chosen_b { 0 } else { 2 };
    let expected = acc + rate_oracle(tail_v, chosen_i) + rate_oracle(2, delta);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {v0} | {v1} | {v2};\n\
         pub type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         pub fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         pub fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         pub fn {pick_fn}<T>(cond: Bool, a: T, b: T) -> T {{\n\
         \x20   if cond {{\n\
         \x20       a\n\
         \x20   }} else {{\n\
         \x20       b\n\
         \x20   }}\n\
         }}\n"
    );

    let engine_src = format!(
        "module pkg.engine;\n\n\
         use pkg.types;\n\n\
         pub fn {rate_fn}(t: {enum_name}, x: Int) -> Int {{\n\
         \x20   match t {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         pub fn {process_fn}(left_r: {rec_name}, right_r: {rec_name}, flag: Bool, delta: Int) -> Int {{\n\
         \x20   let chosen = {pick_fn}<{rec_name}>(flag, left_r, right_r);\n\
         \x20   let upd = {rec_name} {{ ..chosen, {f1}: chosen.{f1} +? delta }};\n\
         \x20   let sum_v = {sel_fn}<Int, Bool>(upd.{f1} +? upd.{f2}, flag) |> {id_fn};\n\
         \x20   let t_v = {sel_fn}(upd.{f3}, delta);\n\
         \x20   {rate_fn}(t_v, sum_v)\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.engine;\n\n\
         pub fn main() -> Int {{\n\
         \x20   let flag = {a_val} {cmp_op} {b_val};\n\
         \x20   let chosen_i = {pick_fn}<Int>(flag, {a_val}, {b_val});\n\
         \x20   let chosen_b = {pick_fn}<Bool>(flag, true, false);\n\
         \x20   var acc: Int = chosen_i |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let r_left = {rec_name} {{ {f1}: {a_val} +? {delta}, {f2}: {b_val}, {f3}: {enum_name}.{v0} }};\n\
         \x20       let r_right = {rec_name} {{ {f1}: {b_val} +? i, {f2}: {a_val}, {f3}: {enum_name}.{v1} }};\n\
         \x20       acc = acc +? {process_fn}(r_left, r_right, i == 0, {delta});\n\
         \x20   }}\n\
         \x20   let k_sel = {pick_fn}(chosen_b, {enum_name}.{v0}, {enum_name}.{v2});\n\
         \x20   let k_tail = {id_fn}<{enum_name}>({enum_name}.{v2});\n\
         \x20   (acc +? {rate_fn}(k_sel, chosen_i)) +? {rate_fn}(k_tail, {delta})\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files: vec![
            SourceFile {
                path: "src/engine.gift".to_string(),
                content: engine_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
        ],
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Valid Generic Template C: 4-file diamond DAG (`src/types.gift` ->
/// `{src/engine.gift, src/policy.gift}` -> `src/app.gift`) where sibling
/// modules independently instantiate shared generic `Pair<Int, Enum>` and
/// `id<T>` without symbol collision.
fn generate_valid_cross_module_generic_diamond(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Class");
    let rec_name = fresh_upper(rng, &mut used, "Ticket");
    let pair_name = fresh_upper(rng, &mut used, "Pair");
    let f1 = fresh_lower(rng, &mut used, "principal");
    let f2 = fresh_lower(rng, &mut used, "spread");
    let f3 = fresh_lower(rng, &mut used, "class");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let first_fn = fresh_lower(rng, &mut used, "first_of");
    let second_fn = fresh_lower(rng, &mut used, "second_of");
    let gross_fn = fresh_lower(rng, &mut used, "gross_charge");
    let rebate_fn = fresh_lower(rng, &mut used, "apply_rebate");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let eng_bump = rng.range_i128(2, 16);
    let r0 = rng.range_i128(2, 6);
    let r1 = rng.range_i128(2, 7);
    let r2 = rng.range_i128(1, 5);
    let reb0 = rng.range_i128(1, 9);
    let reb1 = rng.range_i128(2, 12);
    let reb2 = rng.range_i128(3, 15);

    let p0 = rng.range_i128(15, 55);
    let q0 = rng.range_i128(4, 22);
    let p1 = rng.range_i128(15, 55);
    let q1 = rng.range_i128(4, 22);
    let p2 = rng.range_i128(15, 55);
    let q2 = rng.range_i128(4, 22);

    let eval_one = |a: i128, b: i128, mult: i128, reb: i128| -> i128 {
        ((a + eng_bump) + b) * mult - reb
    };
    let expected = eval_one(p0, q0, r0, reb0)
        + eval_one(p1, q1, r1, reb1)
        + eval_one(p2, q2, r2, reb2);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub type {enum_name} = {v0} | {v1} | {v2};\n\
         pub type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\
         pub type {pair_name}<A, B> = {{ first: A, second: B }};\n\n\
         pub fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         pub fn {first_fn}<A, B>(p: {pair_name}<A, B>) -> A {{\n\
         \x20   p.first\n\
         }}\n\n\
         pub fn {second_fn}<A, B>(p: {pair_name}<A, B>) -> B {{\n\
         \x20   p.second\n\
         }}\n"
    );

    let engine_src = format!(
        "module pkg.engine;\n\n\
         use pkg.types;\n\n\
         pub fn {gross_fn}(r: {rec_name}) -> Int {{\n\
         \x20   let upd = {rec_name} {{ ..r, {f1}: r.{f1} +? {eng_bump} }};\n\
         \x20   let base_v = (upd.{f1} +? upd.{f2}) |> {id_fn};\n\
         \x20   match upd.{f3} {{\n\
         \x20       {enum_name}.{v0} => base_v *? {r0},\n\
         \x20       {enum_name}.{v1} => base_v *? {r1},\n\
         \x20       {enum_name}.{v2} => base_v *? {r2},\n\
         \x20   }}\n\
         }}\n"
    );

    let policy_src = format!(
        "module pkg.policy;\n\n\
         use pkg.types;\n\n\
         pub fn {rebate_fn}(p: {pair_name}<Int, {enum_name}>) -> Int {{\n\
         \x20   let amt = {first_fn}(p) |> {id_fn};\n\
         \x20   let tier = {second_fn}(p);\n\
         \x20   let ded = match tier {{\n\
         \x20       {enum_name}.{v0} => {reb0},\n\
         \x20       {enum_name}.{v1} => {reb1},\n\
         \x20       {enum_name}.{v2} => {reb2},\n\
         \x20   }};\n\
         \x20   amt -? ded\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\
         use pkg.engine;\n\
         use pkg.policy;\n\n\
         pub fn main() -> Int {{\n\
         \x20   let o0 = {rec_name} {{ {f1}: {p0}, {f2}: {q0}, {f3}: {enum_name}.{v0} }};\n\
         \x20   let o1 = {rec_name} {{ {f1}: {p1}, {f2}: {q1}, {f3}: {enum_name}.{v1} }};\n\
         \x20   let o2 = {rec_name} {{ {f1}: {p2}, {f2}: {q2}, {f3}: {enum_name}.{v2} }};\n\
         \x20   let g0 = o0 |> {gross_fn};\n\
         \x20   let g1 = o1 |> {gross_fn};\n\
         \x20   let g2 = o2 |> {gross_fn};\n\
         \x20   let pair0 = {pair_name}<Int, {enum_name}> {{ first: g0, second: o0.{f3} }};\n\
         \x20   let pair1 = {pair_name}<Int, {enum_name}> {{ first: g1, second: o1.{f3} }};\n\
         \x20   let pair2 = {pair_name}<Int, {enum_name}> {{ first: g2, second: o2.{f3} }};\n\
         \x20   let n0 = pair0 |> {rebate_fn} |> {id_fn};\n\
         \x20   let n1 = pair1 |> {rebate_fn} |> {id_fn};\n\
         \x20   let n2 = pair2 |> {rebate_fn} |> {id_fn};\n\
         \x20   (n0 +? n1) +? n2\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: true,
        files: vec![
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
            SourceFile {
                path: "src/policy.gift".to_string(),
                content: policy_src,
            },
            SourceFile {
                path: "src/engine.gift".to_string(),
                content: engine_src,
            },
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
        ],
        expected_int_result: Some(expected),
        expected_error_prefix: None,
    }
}

/// Invalid Generic Category 1: Calling an imported generic function with
/// conflicting type arguments (`must_match(10, true)` across module boundaries)
/// -> rejected with `E-TYP-MISMATCH`.
fn generate_invalid_cross_module_generic_type_conflict(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let must_match_fn = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(5, 180);
    let b_lit = if rng.next_usize(2) == 0 { "true" } else { "false" };

    let types_src = format!(
        "module pkg.types;\n\n\
         pub fn {must_match_fn}<T>(a: T, _b: T) -> T {{\n\
         \x20   a\n\
         }}\n"
    );

    let call_expr = if rng.next_usize(2) == 0 {
        format!("{must_match_fn}({n}, {b_lit})")
    } else {
        format!("{must_match_fn}<Int>({n}, {b_lit})")
    };

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\n\
         pub fn main() -> Int {{\n\
         \x20   {call_expr}\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-TYP-MISMATCH".to_string()),
    }
}

/// Invalid Generic Category 2: Calling a private (non-`pub`) generic function
/// from another module -> rejected with `E-VIS-PRIVATE` / `E-NAM-UNDEFINED`.
fn generate_invalid_cross_module_private_generic(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let pub_fn = fresh_lower(rng, &mut used, "pub_id");
    let priv_fn = fresh_lower(rng, &mut used, "secret_id");
    let n = rng.range_i128(5, 180);

    let types_src = format!(
        "module pkg.types;\n\n\
         pub fn {pub_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {priv_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n"
    );

    let app_src = format!(
        "module pkg.app;\n\n\
         use pkg.types;\n\n\
         pub fn main() -> Int {{\n\
         \x20   {priv_fn}({n})\n\
         }}\n"
    );

    GeneratedWorkspaceCase {
        seed,
        expect_valid: false,
        files: vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: types_src,
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: app_src,
            },
        ],
        expected_int_result: None,
        expected_error_prefix: Some("E-NAM-UNDEFINED".to_string()),
    }
}

/// Deterministically generate `count` cross-module generic & polymorphic `.gift`
/// workspaces (65% valid 3-to-4 module DAGs with `pub fn id<T>`, `pub type Pair<A, B>`,
/// pipes `|>`, record spreads `{ ..base, ... }`, and `match`; 35% invalid
/// cross-module conflicting type arguments and private generic visibility calls).
pub fn generate_cross_module_generics_workspace_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<GeneratedWorkspaceCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0xD68_C601_2026_1125);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // 13 valid + 7 invalid per 20 cases => exact 65% valid / 35% invalid balance
        let slot = idx % 20;
        let case = if slot < 13 {
            match slot % 3 {
                0 => generate_valid_cross_module_generic_settlement(case_seed, &mut case_rng),
                1 => generate_valid_cross_module_generic_selector(case_seed, &mut case_rng),
                _ => generate_valid_cross_module_generic_diamond(case_seed, &mut case_rng),
            }
        } else if (slot - 13) % 2 == 0 {
            generate_invalid_cross_module_generic_type_conflict(case_seed, &mut case_rng)
        } else {
            generate_invalid_cross_module_private_generic(case_seed, &mut case_rng)
        };
        corpus.push(case);
    }

    corpus
}

fn evaluate_single_cross_module_generics_workspace(
    idx: usize,
    case: &GeneratedWorkspaceCase,
) -> WorkspaceVerdict {
    let crate_name = format!("ws_gen_fuzz_{idx}_{:016x}", case.seed);
    let normalized = normalize_cross_module_generics_in_workspace(&case.files);

    match compile_workspace_spine(&crate_name, &normalized) {
        Err(diags) => {
            if case.expect_valid {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return WorkspaceVerdict::Failed(format!(
                    "valid cross-module generic workspace failed compile_workspace_spine: {}",
                    rendered.join("; ")
                ));
            }

            if diags.is_empty() {
                return WorkspaceVerdict::Failed(
                    "invalid cross-module generic workspace returned Err with empty diagnostics"
                        .to_string(),
                );
            }

            for d in &diags {
                if !is_proof_grade_diag(d) {
                    return WorkspaceVerdict::Failed(format!(
                        "non-proof-grade diagnostic: code=`{}` stage=`{}` file=`{}` line={} col={} derivation_len={} fix_hint_empty={}",
                        d.code,
                        d.stage,
                        d.file,
                        d.line,
                        d.col,
                        d.derivation.len(),
                        d.fix_hint.is_empty()
                    ));
                }
            }

            if let Some(ref prefix) = case.expected_error_prefix {
                let matched = if prefix == "E-NAM-UNDEFINED" {
                    diags.iter().any(|d| {
                        d.code.starts_with("E-NAM-UNDEFINED")
                            || d.code.starts_with("E-VIS-PRIVATE")
                            || d.code.starts_with("E-PKG-PRIVATE-ACCESS")
                    })
                } else {
                    diags.iter().any(|d| d.code.starts_with(prefix.as_str()))
                };
                if !matched {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    return WorkspaceVerdict::Failed(format!(
                        "expected diagnostic prefix `{prefix}`, got {codes:?}"
                    ));
                }
            }

            if run_workspace_on_vm(&normalized, "main").is_ok() {
                return WorkspaceVerdict::Failed(
                    "invalid cross-module generic workspace rejected by compile_workspace_spine but accepted by run_workspace_on_vm"
                        .to_string(),
                );
            }

            WorkspaceVerdict::InvalidRejected
        }
        Ok(output) => {
            if !case.expect_valid {
                return WorkspaceVerdict::Failed(
                    "invalid cross-module generic workspace unexpectedly passed compile_workspace_spine"
                        .to_string(),
                );
            }

            if !output
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
            {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `#![forbid(unsafe_code)]`".to_string(),
                );
            }

            if !output.rust_artifact.lib_rs.contains("pub fn main(") {
                return WorkspaceVerdict::Failed(
                    "Rust-0 artifact missing `pub fn main(` entry".to_string(),
                );
            }

            let expected = match case.expected_int_result {
                Some(v) => v,
                None => {
                    return WorkspaceVerdict::Failed(
                        "valid cross-module generic workspace missing expected_int_result"
                            .to_string(),
                    );
                }
            };

            match run_workspace_on_vm(&normalized, "main") {
                Ok(vm_run) => {
                    if vm_run.fuel_used > vm_run.wcf_upper {
                        return WorkspaceVerdict::Failed(format!(
                            "VM fuel {} exceeded static wcf_upper {}",
                            vm_run.fuel_used, vm_run.wcf_upper
                        ));
                    }
                    match vm_run.value {
                        VmVal::Int(actual) if actual == expected => WorkspaceVerdict::ValidPassed,
                        VmVal::Int(actual) => WorkspaceVerdict::Failed(format!(
                            "VM result mismatch: expected {expected}, got {actual}"
                        )),
                        other => WorkspaceVerdict::Failed(format!(
                            "VM returned non-Int value: expected Int({expected}), got {other:?}"
                        )),
                    }
                }
                Err(diags) => {
                    let rendered: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                        .collect();
                    WorkspaceVerdict::Failed(format!(
                        "valid cross-module generic workspace failed run_workspace_on_vm: {}",
                        rendered.join("; ")
                    ))
                }
            }
        }
    }
}

/// Evaluates `count` deterministically generated cross-module generic `.gift`
/// workspaces through `normalize_cross_module_generics_in_workspace`,
/// `compile_workspace_spine`, and `run_workspace_on_vm` inside
/// `std::panic::catch_unwind`.
pub fn run_cross_module_generics_workspace_oracle(
    base_seed: u64,
    count: usize,
) -> WorkspaceFuzzReport {
    let corpus = generate_cross_module_generics_workspace_corpus(base_seed, count);
    let mut report = WorkspaceFuzzReport {
        total_workspaces: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_cross_module_generics_workspace(idx, case)
        }));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(WorkspaceVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(WorkspaceVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(WorkspaceVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

/// Generates `valid_count` valid cross-module generic `.gift` workspaces,
/// normalizes cross-module generics, runs each on `run_workspace_on_vm`,
/// compiles each with `compile_workspace_spine`, bundles all emitted Rust-0
/// libraries into a single `rustc --edition 2024 -C opt-level=3 -D warnings`
/// native binary, executes it, and verifies 100% bit-exact parity across
/// native `rustc -O3`, `gift-vm`, and the analytical `i128` oracle.
pub fn run_cross_module_generics_workspace_live_rustc_batch(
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

    let mut master_rng = SplitMix64::new(base_seed ^ 0xD68_C602_2026_1125);
    let mut bundled_rs = String::with_capacity(valid_count * 2600 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let ws_seed = master_rng.next_u64();
        let mut ws_rng = SplitMix64::new(ws_seed);
        let case = match idx % 3 {
            0 => generate_valid_cross_module_generic_settlement(ws_seed, &mut ws_rng),
            1 => generate_valid_cross_module_generic_selector(ws_seed, &mut ws_rng),
            _ => generate_valid_cross_module_generic_diamond(ws_seed, &mut ws_rng),
        };
        let normalized = normalize_cross_module_generics_in_workspace(&case.files);
        let crate_name = format!("ws_gen_live_diff_{idx}_{:016x}", case.seed);

        let expected_oracle = match case.expected_int_result {
            Some(v) => v,
            None => {
                report.parity_mismatches.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}): missing expected_int_result",
                    case.seed
                ));
                continue;
            }
        };

        let vm_val = match run_workspace_on_vm(&normalized, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "cross-module generic workspace #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "cross-module generic workspace #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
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
                    "cross-module generic workspace #{idx} (seed=0x{:016x}): run_workspace_on_vm failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let compiled = match compile_workspace_spine(&crate_name, &normalized) {
            Ok(out) => out,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{:016x}): compile_workspace_spine failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !compiled
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
        {
            report.rustc_warnings_or_errors.push(format!(
                "cross-module generic workspace #{idx} (seed=0x{:016x}): emitted Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_ws_module(&compiled.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod ws_gen_{idx} {{");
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
            "    println!(\"WSG:{idx}:{{}}\", ws_gen_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = WS_LIVE_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_ws_gen_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to create temp dir {}: {err}", tmp_dir.display()));
        return report;
    }

    let rs_path = tmp_dir.join("ws_gen_batch_driver.rs");
    let bin_path = tmp_dir.join("ws_gen_batch_driver_bin");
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
            report.parity_mismatches.push(format!(
                "failed to execute compiled cross-module generic batch binary: {err}"
            ));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled cross-module generic batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("WSG:") {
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
                    "cross-module generic workspace #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "cross-module generic workspace #{idx} (seed=0x{seed:016x}): missing native output line for WSG:{idx}"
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
    fn workspace_corpus_is_deterministic_with_60_40_split_and_multi_file_dags() {
        let c1 = generate_workspace_corpus(0x2026_1125, 40);
        let c2 = generate_workspace_corpus(0x2026_1125, 40);
        assert_eq!(c1, c2);
        assert_eq!(c1.len(), 40);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(valid_count, 24);
        assert_eq!(invalid_count, 16);

        let mut file_counts: BTreeSet<usize> = BTreeSet::new();
        for case in &c1 {
            assert!(
                (2..=4).contains(&case.files.len()),
                "workspace must contain 2 to 4 .gift files, got {}",
                case.files.len()
            );
            file_counts.insert(case.files.len());
        }
        assert!(file_counts.contains(&2));
        assert!(file_counts.contains(&3));
        assert!(file_counts.contains(&4));
    }

    #[test]
    fn workspace_oracle_150_workspaces_zero_panics_and_zero_failures() {
        let report = run_workspace_combinatorial_oracle(0x2026_1125, 150);
        assert_eq!(report.total_workspaces, 150);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected workspace oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 90);
        assert_eq!(report.invalid_rejected_with_diag, 60);
    }

    #[test]
    fn invalid_workspace_categories_emit_proof_grade_diagnostics() {
        let corpus = generate_workspace_corpus(0xCAFE_BABE, 20);
        let invalid_cases: Vec<&GeneratedWorkspaceCase> =
            corpus.iter().filter(|c| !c.expect_valid).collect();
        assert_eq!(invalid_cases.len(), 8);

        let mut seen_prefixes: BTreeSet<String> = BTreeSet::new();
        for (idx, case) in invalid_cases.iter().enumerate() {
            let errs = compile_workspace_spine(&format!("inv_ws_{idx}"), &case.files)
                .expect_err("invalid workspace must be rejected");
            assert!(!errs.is_empty());
            for d in &errs {
                assert!(
                    is_proof_grade_diag(d),
                    "expected proof-grade diagnostic, got: {d:?}"
                );
            }
            if let Some(ref prefix) = case.expected_error_prefix {
                assert!(
                    errs.iter().any(|d| d.code.starts_with(prefix.as_str())),
                    "expected prefix `{prefix}`, got: {errs:?}"
                );
                seen_prefixes.insert(prefix.clone());
            }
        }
        assert!(seen_prefixes.contains("E-PKG-"));
        assert!(seen_prefixes.contains("E-TYP-"));
        assert!(seen_prefixes.contains("E-PAT-"));
    }

    #[test]
    fn workspace_live_rustc_differential_batch_15_bit_exact_parity() {
        let report = run_workspace_live_rustc_differential_batch(0x2026_1125, 15);
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "unexpected rustc warnings/errors: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "unexpected workspace parity mismatches: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.cases_compiled, 15);
        assert_eq!(report.bit_exact_matches, 15);
    }

    #[test]
    fn diamond_workspace_case_5_module_dag_and_live_rustc_o3_parity() {
        let c1 = generate_diamond_workspace_case(0xD1A0_0001);
        let c2 = generate_diamond_workspace_case(0xD1A0_0001);
        assert_eq!(c1, c2);
        assert!(c1.expect_valid);
        assert_eq!(c1.files.len(), 5);

        let paths: BTreeSet<&str> = c1.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains("src/types.gift"));
        assert!(paths.contains("src/left_pricing.gift"));
        assert!(paths.contains("src/right_risk.gift"));
        assert!(paths.contains("src/aggregator.gift"));
        assert!(paths.contains("src/app.gift"));

        let seeds = [0xD1A0_0001_u64, 0xD1A0_0002, 0xD1A0_0003, 0xD1A0_0004, 0xD1A0_0005];
        let mut bundled_rs = String::from("#![forbid(unsafe_code)]\n\n");
        let mut expected_cases: Vec<(usize, i128, i128)> = Vec::with_capacity(seeds.len());

        for (idx, &seed) in seeds.iter().enumerate() {
            let case = generate_diamond_workspace_case(seed);
            let expected_oracle = case
                .expected_int_result
                .expect("diamond workspace must carry expected_int_result");

            let vm_run = run_workspace_on_vm(&case.files, "main")
                .expect("diamond workspace must execute on gift-vm");
            assert!(vm_run.fuel_used <= vm_run.wcf_upper);
            let vm_val = match vm_run.value {
                VmVal::Int(n) => n,
                other => panic!("expected VmVal::Int, got {other:?}"),
            };
            assert_eq!(vm_val, expected_oracle);

            let compiled = compile_workspace_spine(&format!("diamond_ws_{idx}"), &case.files)
                .expect("diamond workspace must compile through 6-stage spine");
            assert!(compiled
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]"));

            let mod_body = strip_crate_header_for_ws_module(&compiled.rust_artifact.lib_rs);
            let _ = writeln!(bundled_rs, "pub mod diamond_{idx} {{");
            bundled_rs.push_str(&mod_body);
            let _ = writeln!(bundled_rs, "}}\n");
            expected_cases.push((idx, vm_val, expected_oracle));
        }

        bundled_rs.push_str("fn main() {\n");
        for &(idx, _, _) in &expected_cases {
            let _ = writeln!(
                bundled_rs,
                "    println!(\"DM:{idx}:{{}}\", diamond_{idx}::gift_main());"
            );
        }
        bundled_rs.push_str("}\n");

        let run_id = WS_LIVE_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_dir = std::env::temp_dir().join(format!(
            "gift_diamond_live_rustc_{}_{}",
            std::process::id(),
            run_id
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).expect("create temp dir for diamond live rustc test");

        let rs_path = tmp_dir.join("diamond_batch.rs");
        let bin_path = tmp_dir.join("diamond_batch_bin");
        fs::write(&rs_path, &bundled_rs).expect("write diamond batch rust source");

        let compile_out = Command::new("rustc")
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
            .expect("invoke rustc for diamond batch");

        let stderr_text = String::from_utf8_lossy(&compile_out.stderr)
            .trim()
            .to_string();
        assert!(
            compile_out.status.success(),
            "diamond live rustc -O3 -D warnings failed: {stderr_text}"
        );
        assert!(
            stderr_text.is_empty(),
            "diamond live rustc emitted unexpected warnings: {stderr_text}"
        );

        let run_out = Command::new(&bin_path)
            .output()
            .expect("execute compiled diamond batch binary");
        let _ = fs::remove_dir_all(&tmp_dir);
        assert!(run_out.status.success());

        let stdout_text = String::from_utf8_lossy(&run_out.stdout);
        let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
        for line in stdout_text.lines() {
            if let Some(rest) = line.strip_prefix("DM:") {
                let mut parts = rest.splitn(2, ':');
                if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next()) {
                    if let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>())
                    {
                        native_results.insert(idx, val);
                    }
                }
            }
        }

        for &(idx, vm_val, expected_oracle) in &expected_cases {
            let native_val = native_results
                .get(&idx)
                .copied()
                .expect("missing native output line for diamond case");
            assert_eq!(native_val, vm_val);
            assert_eq!(native_val, expected_oracle);
        }
    }

    #[test]
    fn incremental_diamond_workspace_fuzzer_40_sequences_verified() {
        let report = run_incremental_diamond_workspace_fuzzer(0xD66_5501, 40);
        assert_eq!(report.sequences_tested, 40);
        assert_eq!(report.body_edit_early_cutoffs_verified, 40);
        assert_eq!(report.signature_edit_rechecks_verified, 40);
        assert_eq!(report.vm_parity_after_edits_verified, 40);
        assert!(
            report.failures.is_empty(),
            "unexpected incremental diamond workspace fuzzer failures: {:?}",
            report.failures
        );
    }

    #[test]
    fn diamond_workspace_incremental_edits_isolate_unrelated_sibling_branch() {
        let params = DiamondWorkspaceParams::from_seed(0xD66_5502);
        let cold_files = build_diamond_workspace_files(&params, params.left_bias, false);
        let mut session = SpineIncrementalSession::new();

        let cold_run = session
            .check_workspace_incremental(&cold_files)
            .expect("cold diamond build must succeed");
        assert_eq!(cold_run.modules_rechecked.len(), 5);
        assert!(cold_run.modules_early_cutoff.is_empty());

        let edited_bias = params.left_bias + params.body_edit_delta;
        let body_files = build_diamond_workspace_files(&params, edited_bias, false);
        let body_run = session
            .check_workspace_incremental(&body_files)
            .expect("body-only edit must succeed");
        assert_eq!(
            body_run.modules_rechecked,
            vec!["src/left_pricing.gift".to_string()]
        );
        assert_eq!(
            body_run.modules_early_cutoff,
            vec![
                "src/aggregator.gift".to_string(),
                "src/app.gift".to_string(),
            ]
        );

        let sig_files = build_diamond_workspace_files(&params, edited_bias, true);
        let sig_run = session
            .check_workspace_incremental(&sig_files)
            .expect("signature edit must succeed");
        assert_eq!(
            sig_run.modules_rechecked,
            vec![
                "src/aggregator.gift".to_string(),
                "src/app.gift".to_string(),
                "src/left_pricing.gift".to_string(),
            ]
        );
        assert!(sig_run.modules_early_cutoff.is_empty());
    }

    #[test]
    fn stateful_design_workspace_corpus_is_deterministic_with_3_to_4_module_dags() {
        let c1 = generate_stateful_design_workspace_corpus(0xD67_D501, 40);
        let c2 = generate_stateful_design_workspace_corpus(0xD67_D501, 40);
        assert_eq!(c1, c2);
        assert_eq!(c1.len(), 40);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(valid_count, 24);
        assert_eq!(invalid_count, 16);

        let mut file_counts: BTreeSet<usize> = BTreeSet::new();
        for case in &c1 {
            assert!(
                (3..=4).contains(&case.files.len()),
                "stateful design workspace must contain 3 to 4 .gift files, got {}",
                case.files.len()
            );
            file_counts.insert(case.files.len());
            let vault_file = case
                .files
                .iter()
                .find(|f| f.path == "src/vault_design.gift")
                .expect("every stateful design workspace must include src/vault_design.gift");
            assert!(vault_file.content.contains("pub design "));
            assert!(vault_file.content.contains("spec conserves buyer + escrow;"));
        }
        assert!(file_counts.contains(&3));
        assert!(file_counts.contains(&4));
    }

    #[test]
    fn stateful_design_workspace_oracle_100_workspaces_zero_panics_and_zero_failures() {
        let report = run_stateful_design_workspace_oracle(0xD67_D501, 100);
        assert_eq!(report.total_workspaces, 100);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected stateful design workspace oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 60);
        assert_eq!(report.invalid_rejected_with_diag, 40);
    }

    #[test]
    fn stateful_design_invalid_categories_emit_wall2_and_pkg_diagnostics() {
        let corpus = generate_stateful_design_workspace_corpus(0xD67_D502, 20);
        let mut seen_codes: BTreeSet<String> = BTreeSet::new();

        for (idx, case) in corpus.iter().enumerate() {
            if case.expect_valid {
                let compiled =
                    compile_workspace_spine(&format!("valid_design_ws_{idx}"), &case.files)
                        .expect("valid stateful design workspace must compile");
                assert!(compiled.check_report.wall2_designs_verified >= 1);
                assert!(compiled.rust_artifact.lib_rs.contains("#[repr(C)]"));
                assert!(compiled.rust_artifact.lib_rs.contains("#[repr(align(64))]"));
            } else {
                let errs =
                    compile_workspace_spine(&format!("invalid_design_ws_{idx}"), &case.files)
                        .expect_err("invalid stateful design workspace must be rejected");
                assert!(!errs.is_empty());
                for d in &errs {
                    assert!(
                        is_proof_grade_diag(d),
                        "expected proof-grade diagnostic, got: {d:?}"
                    );
                    seen_codes.insert(d.code.clone());
                }
            }
        }

        assert!(
            seen_codes.iter().any(|c| c.starts_with("E-VER-")),
            "expected Wall 2 E-VER-* rejection diagnostics, got: {seen_codes:?}"
        );
        assert!(
            seen_codes.iter().any(|c| c.starts_with("E-PKG-")),
            "expected cross-module E-PKG-* rejection diagnostics, got: {seen_codes:?}"
        );
    }

    #[test]
    fn cross_module_generics_workspace_corpus_is_deterministic_and_normalizer_idempotent() {
        let c1 = generate_cross_module_generics_workspace_corpus(0xD68_C601, 40);
        let c2 = generate_cross_module_generics_workspace_corpus(0xD68_C601, 40);
        assert_eq!(c1, c2);
        assert_eq!(c1.len(), 40);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(valid_count, 26);
        assert_eq!(invalid_count, 14);

        for case in c1.iter().take(6) {
            let once = normalize_cross_module_generics_in_workspace(&case.files);
            let twice = normalize_cross_module_generics_in_workspace(&once);
            assert_eq!(
                once, twice,
                "normalize_cross_module_generics_in_workspace must be idempotent"
            );
        }
    }

    #[test]
    fn cross_module_generics_workspace_oracle_80_workspaces_zero_panics_and_zero_failures() {
        let report = run_cross_module_generics_workspace_oracle(0xD68_C601, 80);
        assert_eq!(report.total_workspaces, 80);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected cross-module generic workspace oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 52);
        assert_eq!(report.invalid_rejected_with_diag, 28);
    }

    #[test]
    fn cross_module_generics_workspace_live_rustc_batch_15_bit_exact_parity() {
        let report = run_cross_module_generics_workspace_live_rustc_batch(0xD68_C602, 15);
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "unexpected rustc warnings/errors: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "unexpected cross-module generic workspace parity mismatches: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.cases_compiled, 15);
        assert_eq!(report.bit_exact_matches, 15);
    }
}
