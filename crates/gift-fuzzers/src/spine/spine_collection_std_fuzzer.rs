// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-driven Standard Library (`use std.*` 30-Module Registry)
//! & Deterministic Collections (`Option<T>`, `Vec<T>`, `BTreeMap<K, V>`, `BTreeSet<T>`
//! vs Forbidden `HashMap`/`HashSet`) Combinatorial Fuzzer, 3-Way Single-Spine Oracle,
//! and Live `rustc --edition 2024 -C opt-level=3 -D warnings` Differential Batch Harness.
//!
//! Exercises how `.gift` programs importing 1..=4 frozen `std.*` modules from
//! [`gift_v1_frontend::std_prelude_registry::CANONICAL_STD_MODULES`] and declaring deterministic
//! collection types (`Option<T>`, `Vec<T>`, `BTreeMap<K, V>`, `BTreeSet<T>`) interact
//! with nominal records, enums, exhaustive `match`, `|>` pipes, bounded `for` loops,
//! and helper functions across all 6 stages of the unified single spine:
//!
//!   Stage 1-5: `gift_v1_frontend::spine_driver::spine_check_source`
//!
//!   Stage 6A:  `gift_v1_frontend::spine_driver::spine_build_source` (`#![forbid(unsafe_code)]` Rust 2024)
//!
//!   Stage 6B:  `gift_v1_frontend::spine_driver::spine_run_source` (`gift-vm` vs exact `i128` oracle)
//!
//! Invalid corpus (~40%) verifies hard determinism and module registry rejections:
//!
//!   Forbidden `HashMap` / `HashSet` -> `E-COL-NONDETERMINISTIC`
//!
//!   Unknown `use std.<bogus>;` module -> `E-MOD-UNKNOWN-STD`
//!
//!   Unknown `use std.<mod>.<bogus>;` symbol -> `E-MOD-UNKNOWN-SYMBOL`
//!
//!   Forbidden floating-point collection element (`Vec<f64>`, `BTreeMap<Int, Float>`,
//!   `Option<f32>`, `BTreeSet<Float64>`) -> `E-TYP-NO-FLOAT`
//!
//!   Malformed collection type arity (`BTreeMap<Int>`, `BTreeSet<Int, Int>`,
//!   `Vec<Int, Int>`, `Option<Int, Int>`) -> `E-COL-INVALID-TYPE`
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//!
//!   Rust 2024 edition compliant (zero `gen` identifier usage, `-D warnings` clean)

use crate::combinatorial_fuzzer::{FuzzOracleReport, LiveRustcDiffReport, SplitMix64};
use gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_COL_NONDETERMINISTIC;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::std_prelude_registry::{CANONICAL_STD_MODULES, STD_FN_SIGNATURES};
use gift_v1_frontend::vm_full_compiler::VmVal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const ERR_E_COL_INVALID_TYPE: &str = "E-COL-INVALID-TYPE";
const ERR_E_MOD_UNKNOWN_STD: &str = "E-MOD-UNKNOWN-STD";
const ERR_E_MOD_UNKNOWN_SYMBOL: &str = "E-MOD-UNKNOWN-SYMBOL";
const ERR_E_TYP_NO_FLOAT: &str = "E-TYP-NO-FLOAT";

/// Process-local monotonic counter for collision-free temp directories during
/// concurrent live `rustc` differential batch executions.
static COLLECTION_STD_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Corpus Struct
// ============================================================================

/// A single deterministically generated Standard Library & Deterministic Collections
/// `.gift` fuzzing case together with its analytical `i128` or diagnostic-prefix oracle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionStdFuzzCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub source: String,
    pub expected_int_result: Option<i128>,
    pub expected_code_prefix: Option<String>,
}

// ============================================================================
// Internal Helper Metadata for Live `rustc -D warnings` Batch Parity
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColHelperAbi {
    /// `(opt: &Option<i128>, xs: &[i128], mp: &BTreeMap<i128, i128>, st: &BTreeSet<i128>, seed_v: i128) -> i128`
    FlatFour,
    /// `(opt_xs: &Option<Vec<i128>>, nested_mp: &BTreeMap<i128, Vec<i128>>, flags: &BTreeSet<bool>, seed_v: i128) -> i128`
    NestedThree,
    /// `(opt: &Option<i128>, mp_bool: &BTreeMap<bool, i128>, xs_opt: &[Option<i128>], st: &BTreeSet<i128>, seed_v: i128) -> i128`
    MixedFour,
}

#[derive(Debug, Clone)]
struct ValidStdColProgram {
    case: CollectionStdFuzzCase,
    col_helper_name: String,
    col_helper_abi: ColHelperAbi,
    col_helper_input: i128,
    col_helper_expected: i128,
}

// ============================================================================
// Deterministic Identifier & Registry Pools (Keyword-Free & Rust-2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "ledger", "bucket", "index", "cursor", "cache", "shard", "quota", "batch", "entry", "token",
    "window", "epoch",
];

const UPPER_STEMS: [&str; 10] = [
    "Catalog", "Ledger", "Registry", "Bucket", "Manifest", "Snapshot", "Envelope", "Record",
    "Journal", "Archive",
];

const VARIANT_STEMS: [&str; 8] = [
    "Insert", "Lookup", "Prune", "Compact", "Verify", "Commit", "Audit", "Flush",
];

const UNKNOWN_STD_MODULES: [&str; 8] = [
    "std.bogus_quantum_ai",
    "std.nonexistent",
    "std.quantum_net",
    "std.magic_oracle",
    "std.unsafe_raw_ptr",
    "std.random_hash",
    "std.floating_math",
    "std.unregistered_mod",
];

const UNKNOWN_STD_SYMBOLS: [&str; 6] = [
    "nonexistent_op",
    "quantum_eval",
    "unsafe_transmute",
    "random_seed_now",
    "float_div_nan",
    "bogus_symbol",
];

const BANNED_FLOAT_TYPES: [&str; 4] = ["f64", "f32", "Float", "Float64"];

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

/// Selects `1..=4` distinct canonical `std.*` modules from the frozen 30-module catalog,
/// anchoring the first module to `valid_idx % 30` so every module is guaranteed coverage.
fn pick_canonical_std_imports(valid_idx: usize, rng: &mut SplitMix64) -> Vec<&'static str> {
    let import_count = 1 + rng.next_usize(4); // 1..=4 imports
    let mut chosen: Vec<&'static str> = Vec::with_capacity(import_count);
    let mut seen: BTreeSet<&'static str> = BTreeSet::new();

    let primary = CANONICAL_STD_MODULES[valid_idx % CANONICAL_STD_MODULES.len()];
    seen.insert(primary);
    chosen.push(primary);

    while chosen.len() < import_count {
        let candidate = CANONICAL_STD_MODULES[rng.next_usize(CANONICAL_STD_MODULES.len())];
        if seen.insert(candidate) {
            chosen.push(candidate);
        }
    }
    chosen
}

/// Picks a valid qualified `(module, fn_name)` from `STD_FN_SIGNATURES` belonging to
/// one of the 30 canonical `std.*` modules.
fn pick_canonical_std_fn_import(
    valid_idx: usize,
    rng: &mut SplitMix64,
) -> (&'static str, &'static str) {
    let canonical_sigs: Vec<(&'static str, &'static str)> = STD_FN_SIGNATURES
        .iter()
        .filter(|sig| CANONICAL_STD_MODULES.contains(&sig.module))
        .map(|sig| (sig.module, sig.name))
        .collect();
    let idx = (valid_idx + rng.next_usize(canonical_sigs.len())) % canonical_sigs.len();
    canonical_sigs[idx]
}

// ============================================================================
// Valid Program Generators (60% of Corpus)
// ============================================================================

/// Generates a valid `.gift` program combining:
///
///   `1..=4` canonical `use std.<module>;` imports (plus optional `use std.<mod>.<fn>;`)
///
///   Nominal 3-or-4-variant `Enum` and `Record`
///
///   Exhaustive `match` helper `fn`
///
///   Surface `|>` pipe chain helper `fn`s
///
///   Deterministic collection-typed helper `fn` (`Option<T>`, `Vec<T>`, `BTreeMap<K, V>`, `BTreeSet<T>`)
///
///   Bounded `for` loop accumulator and `main() -> Int` with exact analytical `i128` oracle
fn generate_valid_std_collection_program(
    seed: u64,
    valid_idx: usize,
    rng: &mut SplitMix64,
) -> ValidStdColProgram {
    let family = valid_idx % 3;
    let mut used = BTreeSet::new();

    let mod_tag = rng.next_u64() % 100_000;
    let enum_name = fresh_upper(rng, &mut used, "Op");
    let rec_name = fresh_upper(rng, &mut used, "Slot");
    let f1 = fresh_lower(rng, &mut used, "weight");
    let f2 = fresh_lower(rng, &mut used, "offset");
    let f3 = fresh_lower(rng, &mut used, "mode");

    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let pipe_step_a = fresh_lower(rng, &mut used, "normalize");
    let pipe_step_b = fresh_lower(rng, &mut used, "adjust");
    let eval_fn = fresh_lower(rng, &mut used, "eval");
    let acc_fn = fresh_lower(rng, &mut used, "fold");
    let col_fn = fresh_lower(rng, &mut used, "col_guard");

    let idx_p = fresh_lower(rng, &mut used, "idx");
    let k_p = fresh_lower(rng, &mut used, "k");
    let base_p = fresh_lower(rng, &mut used, "base");
    let x_p = fresh_lower(rng, &mut used, "x");
    let y_p = fresh_lower(rng, &mut used, "y");
    let d_p = fresh_lower(rng, &mut used, "delta");
    let rec_p = fresh_lower(rng, &mut used, "slot");

    let seed_p = fresh_lower(rng, &mut used, "init");
    let step_p = fresh_lower(rng, &mut used, "step");
    let rounds_p = fresh_lower(rng, &mut used, "rounds");
    let total_v = fresh_lower(rng, &mut used, "total");
    let loop_i = fresh_lower(rng, &mut used, "i");
    let g_v = fresh_lower(rng, &mut used, "g");
    let h_v = fresh_lower(rng, &mut used, "h");
    let item_v = fresh_lower(rng, &mut used, "item");

    let opt_p = fresh_lower(rng, &mut used, "opt");
    let vec_p = fresh_lower(rng, &mut used, "xs");
    let map_p = fresh_lower(rng, &mut used, "mp");
    let set_p = fresh_lower(rng, &mut used, "st");
    let col_seed_p = fresh_lower(rng, &mut used, "fallback");

    // Pick 1..=4 canonical `std.*` imports (+ optional qualified symbol import in family 2).
    let std_imports = pick_canonical_std_imports(valid_idx, rng);
    let mut use_block = String::new();
    for m in &std_imports {
        let _ = writeln!(use_block, "use {m};");
    }
    if family == 2 {
        let (sym_mod, sym_fn) = pick_canonical_std_fn_import(valid_idx, rng);
        let _ = writeln!(use_block, "use {sym_mod}.{sym_fn};");
    }

    // Build 3-or-4-variant Enum
    let variant_count = 3 + rng.next_usize(2);
    let mut variants = Vec::with_capacity(variant_count);
    let offset = rng.next_usize(VARIANT_STEMS.len());
    for idx in 0..variant_count {
        let stem = VARIANT_STEMS[(idx + offset) % VARIANT_STEMS.len()];
        variants.push(format!("{stem}{idx}"));
    }

    let weights: Vec<i128> = (0..variant_count).map(|_| rng.range_i128(2, 11)).collect();
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, _) = eval_cmp(cmp_idx, 0, 0);
    let pipe_bias = rng.range_i128(1, 19);
    let pipe_scale = rng.range_i128(2, 5);
    let bonus = rng.range_i128(3, 27);

    let init_acc = rng.range_i128(0, 35);
    let base_val = rng.range_i128(8, 70);
    let step_inc = rng.range_i128(2, 14);
    let h_scale = rng.range_i128(1, 7);
    let rounds = rng.range_i128(2, 5);

    let close_f1 = rng.range_i128(12, 85);
    let close_f2 = rng.range_i128(4, 55);
    let close_variant_idx = rng.next_usize(variant_count);
    let tail_is_add = rng.next_usize(2) == 0;
    let tail_op = if tail_is_add { "+?" } else { "-?" };

    let col_add = rng.range_i128(5, 45);
    let col_input = rng.range_i128(10, 90);
    let col_expected = col_input + col_add;

    // Exact analytical i128 oracle
    let pipe_oracle = |v: i128| -> i128 {
        let stepped = v * pipe_scale + pipe_bias;
        stepped + bonus
    };

    let eval_record = |v1: i128, v2: i128, v_idx: usize| -> i128 {
        let (_, cond) = eval_cmp(cmp_idx, v1, v2);
        let adj = if cond { v1 + v2 } else { v1 - v2 };
        let w = weights[v_idx];
        let scored = match v_idx % 3 {
            0 => adj + w,
            1 => adj * w,
            _ => adj - w,
        };
        pipe_oracle(scored)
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
        let g = base_val + i * step_inc;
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

    // Emit match arms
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

    // Deterministic collection-typed helper signature (varies across the 3 families)
    let (col_helper_abi, col_helper_sig) = match family {
        0 => (
            ColHelperAbi::FlatFour,
            format!(
                "fn {col_fn}({opt_p}: Option<Int>, {vec_p}: Vec<Int>, {map_p}: BTreeMap<Int, Int>, {set_p}: BTreeSet<Int>, {col_seed_p}: Int) -> Int {{\n\
                 \x20   {col_seed_p} +? {col_add}\n\
                 }}"
            ),
        ),
        1 => (
            ColHelperAbi::NestedThree,
            format!(
                "fn {col_fn}({opt_p}: Option<Vec<Int>>, {map_p}: BTreeMap<Int, Vec<Int>>, {set_p}: BTreeSet<Bool>, {col_seed_p}: Int) -> Int {{\n\
                 \x20   {col_seed_p} +? {col_add}\n\
                 }}"
            ),
        ),
        _ => (
            ColHelperAbi::MixedFour,
            format!(
                "fn {col_fn}({opt_p}: Option<Int>, {map_p}: BTreeMap<Bool, Int>, {vec_p}: Vec<Option<Int>>, {set_p}: BTreeSet<Int>, {col_seed_p}: Int) -> Int {{\n\
                 \x20   {col_seed_p} +? {col_add}\n\
                 }}"
            ),
        ),
    };

    let variant_list = variants.join(" | ");
    let close_variant = &variants[close_variant_idx];

    let source = format!(
        "module std_col_valid_{mod_tag};\n\
         {use_block}\n\
         type {enum_name} = {variant_list};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         {col_helper_sig}\n\n\
         fn {classify_fn}({idx_p}: Int) -> {enum_name} {{\n\
         {classify_body}\n\
         }}\n\n\
         fn {score_fn}({k_p}: {enum_name}, {base_p}: Int) -> Int {{\n\
         \x20   match {k_p} {{\n\
         {arms}\
         \x20   }}\n\
         }}\n\n\
         fn {pipe_step_a}({x_p}: Int) -> Int {{\n\
         \x20   let scaled = {x_p} *? {pipe_scale};\n\
         \x20   scaled +? {pipe_bias}\n\
         }}\n\n\
         fn {pipe_step_b}({y_p}: Int, {d_p}: Int) -> Int {{\n\
         \x20   {y_p} +? {d_p}\n\
         }}\n\n\
         fn {eval_fn}({rec_p}: {rec_name}) -> Int {{\n\
         \x20   let adj = if {rec_p}.{f1} {cmp_op} {rec_p}.{f2} {{\n\
         \x20       {rec_p}.{f1} +? {rec_p}.{f2}\n\
         \x20   }} else {{\n\
         \x20       {rec_p}.{f1} -? {rec_p}.{f2}\n\
         \x20   }};\n\
         \x20   let raw = {score_fn}({rec_p}.{f3}, adj);\n\
         \x20   raw |> {pipe_step_a} |> {pipe_step_b}({bonus})\n\
         }}\n\n\
         fn {acc_fn}({seed_p}: Int, {step_p}: Int, {rounds_p}: Int) -> Int {{\n\
         \x20   var {total_v}: Int = {init_acc};\n\
         \x20   for {loop_i} in 0..{rounds_p} {{\n\
         \x20       let step_delta = {loop_i} *? {step_p};\n\
         \x20       let {g_v} = {seed_p} +? step_delta;\n\
         \x20       let h_delta = {loop_i} *? {h_scale};\n\
         \x20       let {h_v} = {step_p} +? h_delta;\n\
         \x20       let {item_v} = {rec_name} {{ {f1}: {g_v}, {f2}: {h_v}, {f3}: {classify_fn}({loop_i}) }};\n\
         \x20       {total_v} = {total_v} +? {eval_fn}({item_v});\n\
         \x20   }}\n\
         \x20   {total_v}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let batch = {acc_fn}({base_val}, {step_inc}, {rounds});\n\
         \x20   let closing = {rec_name} {{ {f1}: {close_f1}, {f2}: {close_f2}, {f3}: {enum_name}.{close_variant} }};\n\
         \x20   let tail = {eval_fn}(closing);\n\
         \x20   batch {tail_op} tail\n\
         }}\n"
    );

    ValidStdColProgram {
        case: CollectionStdFuzzCase {
            seed,
            expect_valid: true,
            source,
            expected_int_result: Some(expected),
            expected_code_prefix: None,
        },
        col_helper_name: col_fn,
        col_helper_abi,
        col_helper_input: col_input,
        col_helper_expected: col_expected,
    }
}

// ============================================================================
// Invalid Program Generators (40% of Corpus)
// ============================================================================

/// Generates an invalid `.gift` program exercising one of 5 hard rejection paths:
///
///   Forbidden `HashMap` / `HashSet` -> `E-COL-NONDETERMINISTIC`
///
///   Unknown `use std.<bogus>;` module -> `E-MOD-UNKNOWN-STD`
///
///   Forbidden floating-point collection element (`Vec<f64>`, `BTreeMap<Int, Float>`, ...) -> `E-TYP-NO-FLOAT`
///
///   Unknown symbol in valid `use std.<mod>.<bogus>;` -> `E-MOD-UNKNOWN-SYMBOL`
///
///   Invalid collection generic arity (`BTreeMap<Int>`, `BTreeSet<Int, Int>`, ...) -> `E-COL-INVALID-TYPE`
fn generate_invalid_std_collection_case(
    seed: u64,
    invalid_idx: usize,
    rng: &mut SplitMix64,
) -> CollectionStdFuzzCase {
    let mut used = BTreeSet::new();
    let mod_tag = rng.next_u64() % 100_000;
    let rec_name = fresh_upper(rng, &mut used, "Bad");
    let fn_name = fresh_lower(rng, &mut used, "reject");
    let field_name = fresh_lower(rng, &mut used, "store");
    let param_name = fresh_lower(rng, &mut used, "arg");
    let valid_std_mod = CANONICAL_STD_MODULES[rng.next_usize(CANONICAL_STD_MODULES.len())];
    let ret_val = rng.range_i128(1, 99);

    match invalid_idx % 5 {
        // 0: Forbidden non-deterministic HashMap / HashSet
        0 => {
            let banned_ty = match rng.next_usize(4) {
                0 => "HashMap<Int, Int>",
                1 => "HashSet<Int>",
                2 => "Vec<HashMap<Int, Bool>>",
                _ => "Option<HashSet<Int>>",
            };
            let source = if rng.next_usize(2) == 0 {
                format!(
                    "module bad_col_nondet_{mod_tag};\n\
                     use {valid_std_mod};\n\n\
                     type {rec_name} = {{ {field_name}: {banned_ty} }};\n\n\
                     fn {fn_name}() -> Int {{\n\
                     \x20   {ret_val}\n\
                     }}\n"
                )
            } else {
                format!(
                    "module bad_col_nondet_{mod_tag};\n\
                     use {valid_std_mod};\n\n\
                     fn {fn_name}({param_name}: {banned_ty}) -> Int {{\n\
                     \x20   {ret_val}\n\
                     }}\n"
                )
            };
            CollectionStdFuzzCase {
                seed,
                expect_valid: false,
                source,
                expected_int_result: None,
                expected_code_prefix: Some(ERR_E_COL_NONDETERMINISTIC.to_string()),
            }
        }
        // 1: Unknown standard library module `use std.bogus_quantum_ai;`
        1 => {
            let bogus_mod = UNKNOWN_STD_MODULES[rng.next_usize(UNKNOWN_STD_MODULES.len())];
            let source = format!(
                "module bad_std_mod_{mod_tag};\n\
                 use {valid_std_mod};\n\
                 use {bogus_mod};\n\n\
                 fn {fn_name}(x: Int) -> Int {{\n\
                 \x20   x +? {ret_val}\n\
                 }}\n"
            );
            CollectionStdFuzzCase {
                seed,
                expect_valid: false,
                source,
                expected_int_result: None,
                expected_code_prefix: Some(ERR_E_MOD_UNKNOWN_STD.to_string()),
            }
        }
        // 2: Forbidden floating-point collection element (`Vec<f64>`, `BTreeMap<Int, Float>`, ...)
        2 => {
            let float_ty = BANNED_FLOAT_TYPES[rng.next_usize(BANNED_FLOAT_TYPES.len())];
            let bad_col = match rng.next_usize(4) {
                0 => format!("Vec<{float_ty}>"),
                1 => format!("BTreeMap<Int, {float_ty}>"),
                2 => format!("Option<{float_ty}>"),
                _ => format!("BTreeSet<{float_ty}>"),
            };
            let source = if rng.next_usize(2) == 0 {
                format!(
                    "module bad_col_float_{mod_tag};\n\
                     use {valid_std_mod};\n\n\
                     type {rec_name} = {{ {field_name}: {bad_col} }};\n\n\
                     fn {fn_name}() -> Int {{\n\
                     \x20   {ret_val}\n\
                     }}\n"
                )
            } else {
                format!(
                    "module bad_col_float_{mod_tag};\n\
                     use {valid_std_mod};\n\n\
                     fn {fn_name}({param_name}: {bad_col}) -> Int {{\n\
                     \x20   {ret_val}\n\
                     }}\n"
                )
            };
            CollectionStdFuzzCase {
                seed,
                expect_valid: false,
                source,
                expected_int_result: None,
                expected_code_prefix: Some(ERR_E_TYP_NO_FLOAT.to_string()),
            }
        }
        // 3: Unknown symbol inside a valid canonical `std.<mod>.<bogus_sym>;`
        3 => {
            let bogus_sym = UNKNOWN_STD_SYMBOLS[rng.next_usize(UNKNOWN_STD_SYMBOLS.len())];
            let source = format!(
                "module bad_std_sym_{mod_tag};\n\
                 use {valid_std_mod}.{bogus_sym};\n\n\
                 fn {fn_name}(x: Int) -> Int {{\n\
                 \x20   x +? {ret_val}\n\
                 }}\n"
            );
            CollectionStdFuzzCase {
                seed,
                expect_valid: false,
                source,
                expected_int_result: None,
                expected_code_prefix: Some(ERR_E_MOD_UNKNOWN_SYMBOL.to_string()),
            }
        }
        // 4: Malformed collection generic arity (`BTreeMap<Int>`, `BTreeSet<Int, Int>`, ...)
        _ => {
            let bad_arity_col = match rng.next_usize(4) {
                0 => "BTreeMap<Int>",
                1 => "BTreeSet<Int, Int>",
                2 => "Vec<Int, Bool>",
                _ => "Option<Int, Int>",
            };
            let source = format!(
                "module bad_col_arity_{mod_tag};\n\
                 use {valid_std_mod};\n\n\
                 type {rec_name} = {{ {field_name}: {bad_arity_col} }};\n\n\
                 fn {fn_name}() -> Int {{\n\
                 \x20   {ret_val}\n\
                 }}\n"
            );
            CollectionStdFuzzCase {
                seed,
                expect_valid: false,
                source,
                expected_int_result: None,
                expected_code_prefix: Some(ERR_E_COL_INVALID_TYPE.to_string()),
            }
        }
    }
}

// ============================================================================
// Public Corpus Generator, 3-Way Oracle & Live `rustc` Batch Parity Harness
// ============================================================================

/// Deterministically generates `count` Standard Library (`use std.*`) and Deterministic
/// Collections `.gift` fuzz cases (~60% valid, ~40% invalid).
pub fn generate_collection_std_corpus(base_seed: u64, count: usize) -> Vec<CollectionStdFuzzCase> {
    let mut master_rng = SplitMix64::new(base_seed);
    let mut corpus = Vec::with_capacity(count);
    let mut valid_idx = 0usize;
    let mut invalid_idx = 0usize;

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // Exact 60% valid / 40% invalid split (3 valid, 2 invalid per 5-case stride).
        if idx % 5 < 3 {
            let generated =
                generate_valid_std_collection_program(case_seed, valid_idx, &mut case_rng);
            valid_idx += 1;
            corpus.push(generated.case);
        } else {
            let generated =
                generate_invalid_std_collection_case(case_seed, invalid_idx, &mut case_rng);
            invalid_idx += 1;
            corpus.push(generated);
        }
    }

    corpus
}

/// Runs the 3-way Single-Spine Oracle over `count` generated Standard Library &
/// Deterministic Collections `.gift` programs:
///
///   `spine_check_source` (Stages 1-5)
///
///   `spine_build_source` (Stage 6A: `#![forbid(unsafe_code)]` Rust-0)
///
///   `spine_run_source` (Stage 6B: `gift-vm` vs exact analytical `i128` oracle)
pub fn run_collection_std_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_collection_std_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let file_name = format!("std_col_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("std_col_{idx}_{:016x}", case.seed);

        let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<bool, String> {
            if case.expect_valid {
                // Stage 1-5: Check
                spine_check_source(&file_name, &case.source).map_err(|diags| {
                    let summary: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] {}", d.code, d.message))
                        .collect();
                    format!(
                        "valid case failed spine_check_source: {}",
                        summary.join("; ")
                    )
                })?;

                // Stage 6A: Build `#![forbid(unsafe_code)]` Rust-0
                let built =
                    spine_build_source(&crate_name, &file_name, &case.source).map_err(|diags| {
                        let summary: Vec<String> = diags
                            .iter()
                            .map(|d| format!("[{}] {}", d.code, d.message))
                            .collect();
                        format!(
                            "valid case failed spine_build_source: {}",
                            summary.join("; ")
                        )
                    })?;
                if !built
                    .rust_artifact
                    .lib_rs
                    .contains("#![forbid(unsafe_code)]")
                {
                    return Err("generated Rust-0 missing `#![forbid(unsafe_code)]`".to_string());
                }

                // Stage 6B: Execute on `gift-vm` and check exact analytical i128 oracle
                let vm_run =
                    spine_run_source(&file_name, &case.source, "main").map_err(|diags| {
                        let summary: Vec<String> = diags
                            .iter()
                            .map(|d| format!("[{}] {}", d.code, d.message))
                            .collect();
                        format!("valid case failed spine_run_source: {}", summary.join("; "))
                    })?;

                if vm_run.fuel_used > vm_run.wcf_upper {
                    return Err(format!(
                        "VM fuel {} exceeded wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }

                let expected = case
                    .expected_int_result
                    .ok_or_else(|| "missing expected_int_result on valid case".to_string())?;
                match vm_run.value {
                    VmVal::Int(actual) if actual == expected => Ok(true),
                    VmVal::Int(actual) => Err(format!(
                        "oracle mismatch: expected {expected}, gift-vm returned {actual}"
                    )),
                    other => Err(format!("expected VmVal::Int({expected}), got {other:?}")),
                }
            } else {
                match spine_check_source(&file_name, &case.source) {
                    Ok(_) => Err("invalid case unexpectedly passed spine_check_source".to_string()),
                    Err(diags) => {
                        if diags.is_empty() {
                            return Err(
                                "invalid case rejected with empty diagnostic list".to_string()
                            );
                        }
                        for d in &diags {
                            if d.code.trim().is_empty()
                                || d.message.trim().is_empty()
                                || d.fix_hint.trim().is_empty()
                            {
                                return Err(format!(
                                    "incomplete diagnostic metadata (code/message/fix_hint): {d:?}"
                                ));
                            }
                        }
                        if let Some(ref prefix) = case.expected_code_prefix
                            && !diags.iter().any(|d| d.code.starts_with(prefix.as_str()))
                        {
                            let actual_codes: Vec<&str> =
                                diags.iter().map(|d| d.code.as_str()).collect();
                            return Err(format!(
                                "expected diagnostic starting with `{prefix}`, got {:?}",
                                actual_codes
                            ));
                        }
                        Ok(false)
                    }
                }
            }
        }));

        match outcome {
            Ok(Ok(true)) => report.valid_passed += 1,
            Ok(Ok(false)) => report.invalid_rejected_with_diag += 1,
            Ok(Err(msg)) => report.failures.push(format!(
                "case #{idx} (seed=0x{:016x}, valid={}): {msg}",
                case.seed, case.expect_valid
            )),
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

/// Strips crate-level `#![forbid(unsafe_code)]` and inner doc comments `//!` so a
/// generated `lib.rs` can be embedded cleanly inside an inline `mod case_N { ... }`.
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

/// Generates `valid_count` valid Standard Library & Deterministic Collections `.gift`
/// programs, runs each through `spine_run_source` (`gift-vm`) and `spine_build_source`
/// (Rust-0), compiles all modules in ONE `rustc --edition 2024 -C opt-level=3 -D warnings`
/// invocation (also exercising each lowered collection-typed helper signature at runtime),
/// and verifies 100% bit-exact parity across `rustc -O3`, `gift-vm`, and the `i128` oracle.
pub fn run_collection_std_live_rustc_batch(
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
    let mut bundled_rs = String::with_capacity(valid_count * 2560 + 1024);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    struct BatchEntry {
        idx: usize,
        seed: u64,
        vm_val: i128,
        expected_oracle: i128,
        col_helper_name: String,
        col_helper_abi: ColHelperAbi,
        col_helper_input: i128,
        col_helper_expected: i128,
    }

    let mut expected_cases: Vec<BatchEntry> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let generated = generate_valid_std_collection_program(case_seed, idx, &mut case_rng);
        let case = &generated.case;
        let file_name = format!("live_std_col_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("live_std_col_{idx}_{:016x}", case.seed);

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

        expected_cases.push(BatchEntry {
            idx,
            seed: case.seed,
            vm_val,
            expected_oracle,
            col_helper_name: generated.col_helper_name,
            col_helper_abi: generated.col_helper_abi,
            col_helper_input: generated.col_helper_input,
            col_helper_expected: generated.col_helper_expected,
        });
    }

    if expected_cases.is_empty() {
        return report;
    }

    bundled_rs.push_str("fn main() {\n");
    bundled_rs.push_str("    let opt_int: Option<i128> = Some(1);\n");
    bundled_rs.push_str("    let vec_int: Vec<i128> = vec![1, 2];\n");
    bundled_rs.push_str("    let map_ii: std::collections::BTreeMap<i128, i128> = std::collections::BTreeMap::new();\n");
    bundled_rs.push_str(
        "    let set_i: std::collections::BTreeSet<i128> = std::collections::BTreeSet::new();\n",
    );
    bundled_rs.push_str("    let opt_vec: Option<Vec<i128>> = Some(vec![3]);\n");
    bundled_rs.push_str("    let map_iv: std::collections::BTreeMap<i128, Vec<i128>> = std::collections::BTreeMap::new();\n");
    bundled_rs.push_str(
        "    let set_b: std::collections::BTreeSet<bool> = std::collections::BTreeSet::new();\n",
    );
    bundled_rs.push_str("    let map_bi: std::collections::BTreeMap<bool, i128> = std::collections::BTreeMap::new();\n");
    bundled_rs.push_str("    let vec_opt: Vec<Option<i128>> = vec![Some(4), None];\n");
    bundled_rs.push_str("    let _ = (&opt_int, &vec_int, &map_ii, &set_i, &opt_vec, &map_iv, &set_b, &map_bi, &vec_opt);\n");

    for entry in &expected_cases {
        let idx = entry.idx;
        let col_fn = &entry.col_helper_name;
        let col_in = entry.col_helper_input;
        let col_exp = entry.col_helper_expected;
        match entry.col_helper_abi {
            ColHelperAbi::FlatFour => {
                let _ = writeln!(
                    bundled_rs,
                    "    assert_eq!(case_{idx}::{col_fn}(&opt_int, &vec_int, &map_ii, &set_i, {col_in}), {col_exp});"
                );
            }
            ColHelperAbi::NestedThree => {
                let _ = writeln!(
                    bundled_rs,
                    "    assert_eq!(case_{idx}::{col_fn}(&opt_vec, &map_iv, &set_b, {col_in}), {col_exp});"
                );
            }
            ColHelperAbi::MixedFour => {
                let _ = writeln!(
                    bundled_rs,
                    "    assert_eq!(case_{idx}::{col_fn}(&opt_int, &map_bi, &vec_opt, &set_i, {col_in}), {col_exp});"
                );
            }
        }
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = COLLECTION_STD_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_std_col_live_diff_{}_{:016x}_{}_{}",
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

    for entry in &expected_cases {
        match native_results.get(&entry.idx).copied() {
            Some(native_val)
                if native_val == entry.vm_val && native_val == entry.expected_oracle =>
            {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "case #{} (seed=0x{:016x}): native rustc -O3={native_val}, gift-vm={}, oracle={}",
                    entry.idx, entry.seed, entry.vm_val, entry.expected_oracle
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "case #{} (seed=0x{:016x}): missing native output line for CASE:{}",
                    entry.idx, entry.seed, entry.idx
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
    fn collection_std_corpus_is_deterministic_balanced_and_covers_all_30_std_modules() {
        let c1 = generate_collection_std_corpus(0x57D0_C011_0001, 100);
        let c2 = generate_collection_std_corpus(0x57D0_C011_0001, 100);
        assert_eq!(
            c1, c2,
            "SplitMix64 corpus generation must be strictly deterministic"
        );
        assert_eq!(c1.len(), 100);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(
            valid_count, 60,
            "expected exact 60% valid ratio on 100 cases"
        );
        assert_eq!(
            invalid_count, 40,
            "expected exact 40% invalid ratio on 100 cases"
        );

        // All 30 frozen canonical `std.*` modules must appear across valid cases.
        for std_mod in CANONICAL_STD_MODULES {
            let needle = format!("use {std_mod};");
            assert!(
                c1.iter()
                    .any(|c| c.expect_valid && c.source.contains(&needle)),
                "expected canonical module `{std_mod}` to appear in valid corpus"
            );
        }

        // Deterministic collection types, pipes, match, and loops must appear in valid cases.
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("Option<"))
        );
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("Vec<"))
        );
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("BTreeMap<"))
        );
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("BTreeSet<"))
        );
        assert!(c1.iter().any(|c| c.expect_valid && c.source.contains("|>")));
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("match "))
        );
        assert!(
            c1.iter()
                .any(|c| c.expect_valid && c.source.contains("for "))
        );

        let prefixes: BTreeSet<&str> = c1
            .iter()
            .filter_map(|c| c.expected_code_prefix.as_deref())
            .collect();
        assert!(prefixes.contains(ERR_E_COL_NONDETERMINISTIC));
        assert!(prefixes.contains(ERR_E_MOD_UNKNOWN_STD));
        assert!(prefixes.contains(ERR_E_MOD_UNKNOWN_SYMBOL));
        assert!(prefixes.contains(ERR_E_TYP_NO_FLOAT));
        assert!(prefixes.contains(ERR_E_COL_INVALID_TYPE));
    }

    #[test]
    fn collection_std_invalid_guards_emit_exact_diagnostic_codes() {
        // 1. Forbidden HashMap / HashSet -> E-COL-NONDETERMINISTIC
        let hash_map_src = r#"
            module bad_hm;
            use std.collections;
            type BadCache = { entries: HashMap<Int, Int> };
            fn main() -> Int { 1 }
        "#;
        let hm_diags = spine_check_source("bad_hm.gift", hash_map_src)
            .expect_err("HashMap must be rejected as non-deterministic");
        assert!(
            hm_diags
                .iter()
                .any(|d| d.code == ERR_E_COL_NONDETERMINISTIC),
            "expected {}, got: {hm_diags:?}",
            ERR_E_COL_NONDETERMINISTIC
        );

        let hash_set_src = r#"
            module bad_hs;
            use std.collections;
            fn f(s: HashSet<Int>) -> Int { 1 }
        "#;
        let hs_diags = spine_check_source("bad_hs.gift", hash_set_src)
            .expect_err("HashSet must be rejected as non-deterministic");
        assert!(
            hs_diags
                .iter()
                .any(|d| d.code == ERR_E_COL_NONDETERMINISTIC),
            "expected {}, got: {hs_diags:?}",
            ERR_E_COL_NONDETERMINISTIC
        );

        // 2. Unknown std module -> E-MOD-UNKNOWN-STD
        let bogus_std_src = r#"
            module bad_std;
            use std.bogus_quantum_ai;
            fn main() -> Int { 1 }
        "#;
        let std_diags = spine_check_source("bad_std.gift", bogus_std_src)
            .expect_err("unknown std module must be rejected");
        assert!(
            std_diags.iter().any(|d| d.code == ERR_E_MOD_UNKNOWN_STD),
            "expected {}, got: {std_diags:?}",
            ERR_E_MOD_UNKNOWN_STD
        );

        // 3. Unknown std symbol -> E-MOD-UNKNOWN-SYMBOL
        let bogus_sym_src = r#"
            module bad_sym;
            use std.math.nonexistent_quantum_fn;
            fn main() -> Int { 1 }
        "#;
        let sym_diags = spine_check_source("bad_sym.gift", bogus_sym_src)
            .expect_err("unknown std symbol must be rejected");
        assert!(
            sym_diags.iter().any(|d| d.code == ERR_E_MOD_UNKNOWN_SYMBOL),
            "expected {}, got: {sym_diags:?}",
            ERR_E_MOD_UNKNOWN_SYMBOL
        );

        // 4. Floating-point collection element -> E-TYP-NO-FLOAT
        let float_col_src = r#"
            module bad_float_col;
            use std.collections;
            type BadPrices = { vec_f: Vec<f64>, map_f: BTreeMap<Int, Float> };
            fn main() -> Int { 1 }
        "#;
        let fl_diags = spine_check_source("bad_float_col.gift", float_col_src)
            .expect_err("Vec<f64> and BTreeMap<Int, Float> must be rejected as forbidden floats");
        assert!(
            fl_diags.iter().any(|d| d.code == ERR_E_TYP_NO_FLOAT),
            "expected {}, got: {fl_diags:?}",
            ERR_E_TYP_NO_FLOAT
        );
    }

    #[test]
    fn all_30_canonical_std_modules_pass_full_6_stage_spine() {
        for (idx, std_mod) in CANONICAL_STD_MODULES.iter().enumerate() {
            let expected = (idx as i128) * 3 + 7;
            let src = format!(
                "module canon_mod_{idx};\n\
                 use {std_mod};\n\
                 fn helper(x: Int) -> Int {{ x *? 3 }}\n\
                 fn main() -> Int {{\n\
                 \x20   let base = helper({idx});\n\
                 \x20   base +? 7\n\
                 }}\n"
            );
            let file_name = format!("canon_mod_{idx}.gift");
            let crate_name = format!("canon_mod_{idx}");

            spine_check_source(&file_name, &src)
                .unwrap_or_else(|e| panic!("canonical module `{std_mod}` failed check: {e:?}"));
            let built = spine_build_source(&crate_name, &file_name, &src)
                .unwrap_or_else(|e| panic!("canonical module `{std_mod}` failed build: {e:?}"));
            assert!(
                built
                    .rust_artifact
                    .lib_rs
                    .contains("#![forbid(unsafe_code)]")
            );
            let vm_run = spine_run_source(&file_name, &src, "main")
                .unwrap_or_else(|e| panic!("canonical module `{std_mod}` failed VM run: {e:?}"));
            assert_eq!(vm_run.value, VmVal::Int(expected));
        }
    }

    #[test]
    fn collection_std_oracle_smoke_5_cases_zero_panics_zero_failures() {
        let report = run_collection_std_oracle(0x57D0_C011_2026_0250, 5);
        assert_eq!(report.total_cases, 5);
        assert_eq!(
            report.panics_caught, 0,
            "zero compiler panics allowed across 5 smoke cases; failures: {:?}",
            report.failures
        );
        assert!(
            report.failures.is_empty(),
            "expected zero oracle failures across 5 smoke cases, got: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 3);
        assert_eq!(report.invalid_rejected_with_diag, 2);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn collection_std_oracle_250_cases_zero_panics_zero_failures() {
        let report = run_collection_std_oracle(0x57D0_C011_2026_0250, 250);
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
        assert_eq!(report.valid_passed, 150);
        assert_eq!(report.invalid_rejected_with_diag, 100);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn collection_std_live_rustc_25_case_differential_batch() {
        let report = run_collection_std_live_rustc_batch(0x57D0_C011_2026_CAFE, 25);
        assert_eq!(
            report.cases_compiled, 25,
            "all 25 std/collection cases must compile under rustc --edition 2024 -C opt-level=3 -D warnings; errors: {:?}",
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
