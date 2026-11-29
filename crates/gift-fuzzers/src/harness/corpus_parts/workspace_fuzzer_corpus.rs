// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::combinatorial_fuzzer::SplitMix64;
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;

use super::GeneratedWorkspaceCase;

const ERR_E_NAM_UNDEFINED: &str = "E-NAM-UNDEFINED";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";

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
pub(super) fn generate_valid_three_file_classic(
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

    let weights: Vec<i128> = (0..variant_count).map(|_| rng.range_i128(2, 11)).collect();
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
pub(super) fn generate_valid_three_file_pipe(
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
        let rebated = if raw > threshold {
            raw - rebate_amt
        } else {
            raw
        };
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
pub(super) fn generate_valid_four_file_diamond(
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
        let capped = if gross > cap_limit {
            gross - cap_trim
        } else {
            gross
        };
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
pub(super) fn generate_valid_two_file_compact(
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
fn generate_invalid_private_visibility(seed: u64, rng: &mut SplitMix64) -> GeneratedWorkspaceCase {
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
fn generate_invalid_cyclic_dependency(seed: u64, rng: &mut SplitMix64) -> GeneratedWorkspaceCase {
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
            0..=2 => generate_valid_four_file_design_workspace(case_seed, &mut case_rng),
            3..=5 => generate_valid_three_file_design_workspace(case_seed, &mut case_rng),
            6 => generate_invalid_design_conservation_leak_workspace(case_seed, &mut case_rng),
            7 => generate_invalid_design_weak_guard_workspace(case_seed, &mut case_rng),
            8 => generate_invalid_design_private_visibility_workspace(case_seed, &mut case_rng),
            _ => generate_invalid_design_cycle_workspace(case_seed, &mut case_rng),
        };
        corpus.push(case);
    }

    corpus
}

// ============================================================================
// Cross-Module Generic & Polymorphic Workspace Generators
// ============================================================================

/// Valid Generic Template A: 3-file cross-module generic settlement DAG
/// (`src/types.gift` -> `src/engine.gift` -> `src/app.gift`) combining
/// `pub type Pair<A, B>`, `pub fn id<T>`, `pub fn first_of<A, B>`,
/// `pub fn second_of<A, B>`, cross-module `|>` pipes, record spreads
/// `{ ..base, ... }`, exhaustive `match`, and bounded `for` loops.
pub(super) fn generate_valid_cross_module_generic_settlement(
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
pub(super) fn generate_valid_cross_module_generic_selector(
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
pub(super) fn generate_valid_cross_module_generic_diamond(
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

    let eval_one =
        |a: i128, b: i128, mult: i128, reb: i128| -> i128 { ((a + eng_bump) + b) * mult - reb };
    let expected =
        eval_one(p0, q0, r0, reb0) + eval_one(p1, q1, r1, reb1) + eval_one(p2, q2, r2, reb2);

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
///
///   -> rejected with `E-TYP-MISMATCH`.
fn generate_invalid_cross_module_generic_type_conflict(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedWorkspaceCase {
    let mut used = BTreeSet::new();
    let must_match_fn = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(5, 180);
    let b_lit = if rng.next_usize(2) == 0 {
        "true"
    } else {
        "false"
    };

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
        expected_error_prefix: Some(ERR_E_TYP_MISMATCH.to_string()),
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
        expected_error_prefix: Some(ERR_E_NAM_UNDEFINED.to_string()),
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
