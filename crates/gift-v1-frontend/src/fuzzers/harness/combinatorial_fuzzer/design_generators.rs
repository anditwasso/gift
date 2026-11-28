//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::helpers::{fresh_lower, fresh_upper};
use super::{FuzzCaseKind, GeneratedGiftCase, SplitMix64};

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

fn generate_invalid_string_int_mismatch_case(seed: u64, rng: &mut SplitMix64) -> GeneratedGiftCase {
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
