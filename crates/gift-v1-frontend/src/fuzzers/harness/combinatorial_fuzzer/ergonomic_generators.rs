//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::helpers::{VARIANT_STEMS, eval_cmp, fresh_lower, fresh_upper};
use super::{FuzzCaseKind, GeneratedGiftCase, SplitMix64};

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
        let adj = if cond {
            v1_val + v2_val
        } else {
            v1_val - v2_val
        };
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

fn generate_invalid_ergonomic_spread_or_pipe(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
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
