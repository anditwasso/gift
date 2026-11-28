//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::helpers::{
    AT_ATTR_STEMS, EFFECT_STEMS, VARIANT_STEMS, eval_cmp, fresh_lower, fresh_upper,
};
use super::{FuzzCaseKind, GeneratedGiftCase, SplitMix64};

// ============================================================================
// Combinatorial `.gift` Program Generators
// ============================================================================

/// Generates a rich multi-feature `.gift` program combining in a single file:
///
///   Nominal `Enum` (3 or 4 variants, all constructed to keep `-D warnings` clean)
///
///   Nominal `Record` holding both `Int` fields and the `Enum` field
///
///   Exhaustive `match` helper `fn` over the `Enum`
///
///   Variant-classifier helper `fn` with chained `if` / `else if` / `else`
///
///   Record-evaluator helper `fn` combining field projection, comparison branch, and `match` call
///
///   Accumulator helper `fn` combining `var`, `for` loop, record construction, and helper calls
///
///   Entry `main() -> Int` combining loop accumulation, closing record evaluation, and checked math
pub(super) fn generate_valid_multifeature_program(
    seed: u64,
    rng: &mut SplitMix64,
) -> GeneratedGiftCase {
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

    let weights: Vec<i128> = (0..variant_count).map(|_| rng.range_i128(2, 11)).collect();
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
