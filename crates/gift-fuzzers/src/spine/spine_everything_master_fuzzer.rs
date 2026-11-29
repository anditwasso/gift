// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Phase Ω "Everything-At-Once" 10-Dimension Orthogonal Feature Intersection Fuzzer,
//! 3-Way Single-Spine Oracle (500 Cases), and Live
//! `rustc --edition 2024 -C opt-level=3 -D warnings` Batch Differential Verifier.
//!
//! Unlike single-domain fuzzers, EVERY valid generated `.gift` program in this module
//! simultaneously weaves together all 10 orthogonal Gift v1.0 dimensions in one
//! cohesive, `-D warnings`-clean, 10,000-bps quality program:
//!
//!   `module` declaration + frozen 30-module catalog `use std.math;` / `use std.time;` /
//!    `use std.collections;` imports.
//!
//!   Nominal `Enum` (`type Tier... = V0 | V1 | V2;`), nominal `Record`
//!    (`type Quote... = { base: Int, fee: Int, tier: Tier... };`), and Generic Record
//!    (`type Pair<A, B> = { first: A, second: B };`).
//!
//!   Generic Functions (`fn id<T>(x: T) -> T { x }` and
//!    `fn select_left<A, B>(a: A, _b: B) -> A { a }`) instantiated with nested calls
//!    (`id(id(...))`) across `Int`, `Bool`, `Tier`, and `Quote`.
//!
//!   Full ergonomic surface syntax: `|>` pipes, `|x|` inline pipe closures,
//!    `A | B` or-patterns, `.Variant` dot-shorthand inference, and
//!    `Quote { ..q, fee: ... }` record spread functional updates.
//!
//!   Fixed-point `Decimal` (`e.g. 12.50d`) and civil-safe SI `Duration` (`e.g. 500ms`, `2s`)
//!    literals combined with checked arithmetic (`+?`, `-?`, `*?`).
//!
//!   Bounded `for i in 0..rounds` total loop updating a mutable `var acc: Int`.
//!
//!   Conserving `design` state machine (alternating 2-party `spec conserves buyer + seller;`
//!    and 3-party N-ary `spec conserves buyer + escrow + seller;` with `spec must ... >= 0;`)
//!    certified by live Wall 2 `GFC1`.
//!
//! Invalid cases (~35% of the corpus) take a full valid 10-dimension program and inject
//! one surgical violation across all 8 canonical error categories (`E-SYN-NO-AT-ATTR`,
//! `E-PAT-NON-EXHAUSTIVE`, `E-TYP-MISMATCH`, `E-MUT-IMMUTABLE`, `E-LIT-DURATION-NO-DAYS`,
//! `E-COL-NONDETERMINISTIC`, `E-EFF-*`, and `E-VER-*` N-ary conservation leak),
//! asserting 100% proof-grade rejection and zero panics.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//!
//!   Zero `gen` keyword usage (Rust 2024 compliant)
//!
//!   Zero `rustc --edition 2024 -C opt-level=3 -D warnings` warnings and 10,000 bps quality

const BUF_CAP_4K: usize = 4_096;
use crate::combinatorial_fuzzer::{FuzzOracleReport, LiveRustcDiffReport, SplitMix64};
use gift_v1_frontend::rust_codegen_quality_auditor::audit_emitted_rust_artifact;
use gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-local monotonic counter guaranteeing collision-free temp directories when
/// multiple live `rustc` differential batches run concurrently.
static EVERYTHING_LIVE_BATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Report & Corpus Types
// ============================================================================

/// Surgical violation categories injected into full 10-dimension programs (~35% of corpus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EverythingMutationKind {
    /// Prepends forbidden `@inline` attribute -> `E-SYN-NO-AT-ATTR`.
    AtAttribute,
    /// Drops `.V2` match arm -> `E-PAT-NON-EXHAUSTIVE`.
    NonExhaustiveMatch,
    /// Swaps `Bool`/`Int` fields in `Pair<Int, Bool>` -> `E-TYP-MISMATCH`.
    GenericTypeMismatch,
    /// Reassigns immutable `let` binding -> `E-MUT-IMMUTABLE*`.
    ImmutableLetAssign,
    /// Injects forbidden civil-unsafe `1d` duration -> `E-LIT-DURATION-NO-DAYS`.
    DayDurationLiteral,
    /// Injects forbidden non-deterministic `HashMap<Int, Int>` -> `E-COL-NONDETERMINISTIC`.
    NonDeterministicHashMap,
    /// Invokes undeclared effect inside pure `main` -> `E-EFF-*`.
    UnhandledEffectInPureFn,
    /// Injects `+1` conservation leak into 3-party N-ary `design` -> `E-VER-*`.
    NaryConservationLeak,
}

impl EverythingMutationKind {
    /// Canonical ordered list of all 8 surgical violation categories.
    pub const ALL: [EverythingMutationKind; 8] = [
        Self::AtAttribute,
        Self::NonExhaustiveMatch,
        Self::GenericTypeMismatch,
        Self::ImmutableLetAssign,
        Self::DayDurationLiteral,
        Self::NonDeterministicHashMap,
        Self::UnhandledEffectInPureFn,
        Self::NaryConservationLeak,
    ];

    /// Canonical diagnostic prefix expected when this surgical mutation is checked.
    pub const fn expected_prefix(self) -> &'static str {
        match self {
            Self::AtAttribute => "E-SYN-",
            Self::NonExhaustiveMatch => "E-PAT-",
            Self::GenericTypeMismatch => "E-TYP-",
            Self::ImmutableLetAssign => "E-MUT-",
            Self::DayDurationLiteral => "E-LIT-",
            Self::NonDeterministicHashMap => "E-COL-",
            Self::UnhandledEffectInPureFn => "E-EFF-",
            Self::NaryConservationLeak => "E-VER-",
        }
    }
}

/// Metadata describing the conserving `design` inside a valid 10-dimension program so
/// the live `rustc -O3 -D warnings` batch driver can natively execute `step_in_place`
/// with zero dead-code warnings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EverythingDesignMeta {
    pub design_name: String,
    pub is_three_party: bool,
    pub init_buyer: i128,
    pub init_escrow: i128,
    pub init_seller: i128,
    pub step_amt: i128,
}

/// A single deterministically generated 10-dimension "Everything-At-Once" `.gift`
/// test case with its analytical `i128` or diagnostic-prefix oracle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EverythingMasterCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub mutation: Option<EverythingMutationKind>,
    pub source: String,
    pub expected_int_result: Option<i128>,
    pub design_meta: EverythingDesignMeta,
}

/// Aggregated Phase Ω 10-dimension master oracle report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EverythingMasterReport {
    pub oracle_report: FuzzOracleReport,
    pub wall2_designs_certified: usize,
    pub ten_thousand_bps_quality_verified: usize,
    pub wcf_fuel_bounds_verified: usize,
}

// ============================================================================
// Deterministic Identifier & Literal Helpers (Keyword-Free & Rust-2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "alpha", "beta", "gamma", "delta", "ledger", "quota", "margin", "tally", "vault", "epoch",
    "nonce", "flux",
];

const EXTRA_STD_MODULES: [&str; 4] = ["std.collections", "std.bytes", "std.codec", "std.crypto"];

const AT_ATTR_STEMS: [&str; 4] = ["inline", "derive", "test", "dst"];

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

/// Formats a fixed-point `Decimal` literal (`whole.fracd`, scale 2) and returns
/// `(raw, mantissa_i128)` matching `gift_v1_frontend::decimal_units_lowering::parse_decimal_literal`.
fn random_decimal_scale2(rng: &mut SplitMix64, max_whole: i128) -> (String, i128) {
    let whole = rng.range_i128(1, max_whole);
    let frac = rng.range_i128(0, 99);
    let mantissa = whole * 100 + frac;
    (format!("{whole}.{frac:02}d"), mantissa)
}

/// Formats a civil-safe SI `Duration` literal (`ms` or `s`) and returns `(raw, millis_i128)`.
fn random_duration_ms_or_s(rng: &mut SplitMix64, use_seconds: bool) -> (String, i128) {
    if use_seconds {
        let secs = rng.range_i128(1, 20);
        (format!("{secs}s"), secs * 1_000)
    } else {
        let ms = rng.range_i128(50, 950);
        (format!("{ms}ms"), ms)
    }
}

// ============================================================================
// Valid 10-Dimension "Everything-At-Once" `.gift` Program Generator
// ============================================================================

struct GeneratedParts {
    case: EverythingMasterCase,
    dur_a_raw: String,
    dec_sum_line: String,
    pair_ctor_line: String,
    v2_arm_line: String,
    design_lock_line: String,
}

fn generate_valid_everything_parts(
    seed: u64,
    rng: &mut SplitMix64,
    force_three_party: Option<bool>,
) -> GeneratedParts {
    let mut used = BTreeSet::new();
    let tag = rng.next_u64() % 100_000;
    let mod_leaf = fresh_lower(rng, &mut used, "omega");
    let enum_name = format!("Tier{tag}");
    let rec_name = format!("Quote{tag}");
    let design_name = format!("Vault{tag}");

    let classify_fn = fresh_lower(rng, &mut used, "classify");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let add_fee_fn = fresh_lower(rng, &mut used, "add_fee");
    let bump_quote_fn = fresh_lower(rng, &mut used, "bump_quote");
    let eval_quote_fn = fresh_lower(rng, &mut used, "eval_quote");

    let extra_std = *rng.choose(&EXTRA_STD_MODULES);
    let is_three_party = force_three_party.unwrap_or_else(|| rng.next_usize(2) == 0);

    // Design state initial balances and safe transition amount.
    let init_buyer = rng.range_i128(250, 900);
    let init_escrow = if is_three_party {
        rng.range_i128(150, 500)
    } else {
        0
    };
    let init_seller = rng.range_i128(50, 400);
    let step_amt = rng.range_i128(10, 90);

    // Fixed-point Decimal (scale 2) and civil-safe SI Duration (ms + s).
    let (dec_a_raw, dec_a_m) = random_decimal_scale2(rng, 120);
    let (dec_b_raw, dec_b_m) = random_decimal_scale2(rng, 40);
    let (dur_a_raw, dur_a_ms) = random_duration_ms_or_s(rng, false);
    let (dur_b_raw, dur_b_ms) = random_duration_ms_or_s(rng, true);

    let dec_sum = dec_a_m + dec_b_m;
    let dur_sum = dur_a_ms + dur_b_ms;

    // Weights, bonuses, comparison threshold, and bounded loop parameters.
    let w01 = rng.range_i128(3, 25);
    let w2 = rng.range_i128(2, 5);
    let eval_bonus = rng.range_i128(2, 18);
    let pipe_bonus = rng.range_i128(1, 15);
    let pair_bonus = rng.range_i128(5, 35);
    let base_step = rng.range_i128(4, 24);
    let base_fee = rng.range_i128(2, 20);
    let spread_bump = rng.range_i128(1, 12);
    let rounds = rng.range_i128(3, 5); // >= 3 ensures V0, V1, V2 all hit inside the loop
    let tail_a = rng.range_i128(5, 45);
    let tail_b = rng.range_i128(5, 45);
    let tail_c = rng.range_i128(5, 45);

    let thresh = rng.range_i128(500, 12_000);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, dec_sum, thresh);

    // Exact analytical i128 oracle matching Stage 6A Rust-0 and Stage 6B gift-vm bit-for-bit.
    let pair_adj = if cmp_holds {
        dur_sum + pair_bonus
    } else {
        dur_sum - pair_bonus
    };
    let mut acc = dec_sum + pair_adj;
    for i in 0..rounds {
        let step_base = dec_sum + i * base_step;
        let gross = step_base + (base_fee + spread_bump);
        let scored = if i == 0 || i == 1 {
            gross + w01
        } else {
            gross * w2
        };
        let step_val = (scored + eval_bonus) + pipe_bonus + i;
        acc += step_val;
    }
    let tail_v0 = tail_a + w01;
    let tail_v1 = tail_b + w01;
    let tail_v2 = tail_c * w2;
    let expected = acc + tail_v0 + tail_v1 + tail_v2;

    let design_lock_line = "        escrow = escrow +? amt;".to_string();
    let design_block = if is_three_party {
        format!(
            "design {design_name} {{\n\
             \x20   state buyer: Int = {init_buyer};\n\
             \x20   state escrow: Int = {init_escrow};\n\
             \x20   state seller: Int = {init_seller};\n\
             \x20   on Lock(amt: Int) when if amt <= buyer {{ amt > 0 }} else {{ false }} {{\n\
             \x20       buyer = buyer -? amt;\n\
             {design_lock_line}\n\
             \x20   }}\n\
             \x20   on Release(amt: Int) when if amt <= escrow {{ amt > 0 }} else {{ false }} {{\n\
             \x20       escrow = escrow -? amt;\n\
             \x20       seller = seller +? amt;\n\
             \x20   }}\n\
             \x20   spec must buyer >= 0;\n\
             \x20   spec must escrow >= 0;\n\
             \x20   spec must seller >= 0;\n\
             \x20   spec conserves buyer + escrow + seller;\n\
             }}"
        )
    } else {
        format!(
            "design {design_name} {{\n\
             \x20   state buyer: Int = {init_buyer};\n\
             \x20   state seller: Int = {init_seller};\n\
             \x20   on Transfer(amt: Int) when if amt <= buyer {{ amt > 0 }} else {{ false }} {{\n\
             \x20       buyer = buyer -? amt;\n\
             \x20       seller = seller +? amt;\n\
             \x20   }}\n\
             \x20   spec must buyer >= 0;\n\
             \x20   spec must seller >= 0;\n\
             \x20   spec conserves buyer + seller;\n\
             }}"
        )
    };

    let v2_arm_line = format!("        .V2 => amt *? {w2},");
    let dec_sum_line = format!("    let dec_sum: Int = {dec_a_raw} +? {dec_b_raw};");
    let pair_ctor_line =
        "    let p_box = Pair<Int, Bool> { first: dur_sum, second: flag };".to_string();

    let source = format!(
        "module app.{mod_leaf};\n\
         use std.math;\n\
         use std.time;\n\
         use std.collections;\n\
         use {extra_std};\n\n\
         type {enum_name} = V0 | V1 | V2;\n\
         type {rec_name} = {{ base: Int, fee: Int, tier: {enum_name} }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         {design_block}\n\n\
         fn id<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn select_left<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn {classify_fn}(idx: Int) -> {enum_name} {{\n\
         \x20   if idx == 0 {{\n\
         \x20       .V0\n\
         \x20   }} else if idx == 1 {{\n\
         \x20       .V1\n\
         \x20   }} else {{\n\
         \x20       .V2\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}(t: {enum_name}, amt: Int) -> Int {{\n\
         \x20   match t {{\n\
         \x20       .V0 | .V1 => amt +? {w01},\n\
         {v2_arm_line}\n\
         \x20   }}\n\
         }}\n\n\
         fn {add_fee_fn}(x: Int, delta: Int) -> Int {{\n\
         \x20   x +? delta\n\
         }}\n\n\
         fn {bump_quote_fn}(q: {rec_name}, extra: Int) -> {rec_name} {{\n\
         \x20   {rec_name} {{ ..q, fee: q.fee +? extra }}\n\
         }}\n\n\
         fn {eval_quote_fn}(q: {rec_name}) -> Int {{\n\
         \x20   let gross = q.base +? q.fee;\n\
         \x20   {score_fn}(q.tier, gross) |> |c| c +? {eval_bonus}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         {dec_sum_line}\n\
         \x20   let dur_sum: Int = {dur_a_raw} +? {dur_b_raw};\n\
         \x20   let seed_amt: Int = id(id(dec_sum));\n\
         \x20   let flag_raw: Bool = seed_amt {cmp_op} {thresh};\n\
         \x20   let flag: Bool = id(id(flag_raw));\n\
         \x20   let t0: {enum_name} = {classify_fn}(0);\n\
         \x20   let t0_echo: {enum_name} = id(id(t0));\n\
         \x20   let t1: {enum_name} = {classify_fn}(1);\n\
         \x20   let t2: {enum_name} = {classify_fn}(2);\n\
         {pair_ctor_line}\n\
         \x20   let p_first: Int = p_box.first;\n\
         \x20   let p_second: Bool = p_box.second;\n\
         \x20   let sel_dur: Int = select_left(id(p_first), id(p_second));\n\
         \x20   let pair_adj: Int = if p_second {{ sel_dur +? {pair_bonus} }} else {{ sel_dur -? {pair_bonus} }};\n\
         \x20   var acc: Int = seed_amt +? pair_adj;\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let step_base: Int = seed_amt +? (i *? {base_step});\n\
         \x20       let base_q = {rec_name} {{ base: step_base, fee: {base_fee}, tier: {classify_fn}(i) }};\n\
         \x20       let upd_q: {rec_name} = base_q |> {bump_quote_fn}({spread_bump});\n\
         \x20       let echo_q: {rec_name} = id(id(upd_q));\n\
         \x20       let step_val: Int = echo_q |> {eval_quote_fn} |> {add_fee_fn}({pipe_bonus}) |> |x| x +? i;\n\
         \x20       acc = acc +? step_val;\n\
         \x20   }}\n\
         \x20   let tail_v0 = {score_fn}(t0_echo, {tail_a});\n\
         \x20   let tail_v1 = {score_fn}(t1, {tail_b});\n\
         \x20   let tail_v2 = {score_fn}(t2, {tail_c});\n\
         \x20   acc +? tail_v0 +? tail_v1 +? tail_v2\n\
         }}\n"
    );

    let design_meta = EverythingDesignMeta {
        design_name,
        is_three_party,
        init_buyer,
        init_escrow,
        init_seller,
        step_amt,
    };

    GeneratedParts {
        case: EverythingMasterCase {
            seed,
            expect_valid: true,
            mutation: None,
            source,
            expected_int_result: Some(expected),
            design_meta,
        },
        dur_a_raw,
        dec_sum_line,
        pair_ctor_line,
        v2_arm_line,
        design_lock_line,
    }
}

/// Injects one surgical violation into a full valid 10-dimension "Everything-At-Once"
/// program across the 8 canonical error categories.
fn generate_invalid_everything_case(
    seed: u64,
    rng: &mut SplitMix64,
    mutation: EverythingMutationKind,
) -> EverythingMasterCase {
    let force_nary = if mutation == EverythingMutationKind::NaryConservationLeak {
        Some(true)
    } else {
        None
    };
    let parts = generate_valid_everything_parts(seed, rng, force_nary);
    let mut source = parts.case.source;

    match mutation {
        EverythingMutationKind::AtAttribute => {
            let attr = *rng.choose(&AT_ATTR_STEMS);
            source = source.replacen(
                "fn main() -> Int {",
                &format!("@{attr}\nfn main() -> Int {{"),
                1,
            );
        }
        EverythingMutationKind::NonExhaustiveMatch => {
            let line_with_nl = format!("{}\n", parts.v2_arm_line);
            source = source.replacen(&line_with_nl, "", 1);
        }
        EverythingMutationKind::GenericTypeMismatch => {
            source = source.replacen(
                &parts.pair_ctor_line,
                "    let p_box = Pair<Int, Bool> { first: flag, second: dur_sum };",
                1,
            );
        }
        EverythingMutationKind::ImmutableLetAssign => {
            let mutated = format!("{}\n    dec_sum = dec_sum +? 1;", parts.dec_sum_line);
            source = source.replacen(&parts.dec_sum_line, &mutated, 1);
        }
        EverythingMutationKind::DayDurationLiteral => {
            source = source.replacen(&parts.dur_a_raw, "1d", 1);
        }
        EverythingMutationKind::NonDeterministicHashMap => {
            let probe = "fn bad_hashmap_probe(m: HashMap<Int, Int>) -> Int {\n    0\n}\n\nfn main() -> Int {";
            source = source.replacen("fn main() -> Int {", probe, 1);
        }
        EverythingMutationKind::UnhandledEffectInPureFn => {
            let eff_decl =
                "effect AuditSink {\n    fn emit(v: Int) -> Int;\n}\n\nfn main() -> Int {";
            source = source.replacen("fn main() -> Int {", eff_decl, 1);
            let call_inject = format!(
                "{}\n    let _eff_probe = AuditSink.emit(dec_sum);",
                parts.dec_sum_line
            );
            source = source.replacen(&parts.dec_sum_line, &call_inject, 1);
        }
        EverythingMutationKind::NaryConservationLeak => {
            let leaked = format!("{}\n        seller = seller +? 1;", parts.design_lock_line);
            source = source.replacen(&parts.design_lock_line, &leaked, 1);
        }
    }

    EverythingMasterCase {
        seed,
        expect_valid: false,
        mutation: Some(mutation),
        source,
        expected_int_result: None,
        design_meta: parts.case.design_meta,
    }
}

/// Deterministically generates `count` 10-dimension "Everything-At-Once" `.gift` cases
/// with an exact 65% valid / 35% invalid split (13 valid + 7 invalid per 20-case cycle),
/// cycling evenly through all 8 canonical error-prefix surgical mutations.
pub fn generate_everything_at_once_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<EverythingMasterCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x0E6A_10D1_55AA_9933);
    let mut corpus = Vec::with_capacity(count);
    let mut invalid_ordinal: usize = 0;

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // 13 valid + 7 invalid per 20 cases => exact 65% valid / 35% invalid
        let slot = idx % 20;
        let case = if slot < 13 {
            generate_valid_everything_parts(case_seed, &mut case_rng, None).case
        } else {
            let mut_kind =
                EverythingMutationKind::ALL[invalid_ordinal % EverythingMutationKind::ALL.len()];
            invalid_ordinal += 1;
            generate_invalid_everything_case(case_seed, &mut case_rng, mut_kind)
        };
        corpus.push(case);
    }

    corpus
}

// ============================================================================
// 500-Case 3-Way Single-Spine Master Oracle
// ============================================================================

enum MasterCaseVerdict {
    ValidPassed {
        wall2_certified: usize,
        ten_thousand_bps: bool,
        wcf_bound_ok: bool,
    },
    InvalidRejected,
    Failed(String),
}

fn evaluate_single_everything_case(case: &EverythingMasterCase) -> MasterCaseVerdict {
    let file_name = format!("omega_master_{:016x}.gift", case.seed);
    let crate_name = format!("omega_master_{:016x}", case.seed);

    // Leg 1: Stages 1–5 (`spine_check_source`, including Stage 0 surface desugaring + Wall 2 GFC1).
    let wall2_certified = match spine_check_source(&file_name, &case.source) {
        Err(diags) => {
            if case.expect_valid {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return MasterCaseVerdict::Failed(format!(
                    "valid 10-dim program failed spine_check_source: {}",
                    summary.join("; ")
                ));
            }
            if diags.is_empty() {
                return MasterCaseVerdict::Failed(
                    "invalid mutation rejected with empty diagnostic list".to_string(),
                );
            }
            if let Some(mut_kind) = case.mutation {
                let expected_prefix = mut_kind.expected_prefix();
                let matching = diags.iter().find(|d| d.code.starts_with(expected_prefix));
                let Some(diag) = matching else {
                    let got: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    return MasterCaseVerdict::Failed(format!(
                        "mutation {:?} expected prefix `{expected_prefix}`, got {:?}",
                        mut_kind, got
                    ));
                };
                if diag.message.trim().is_empty()
                    || diag.derivation.is_empty()
                    || diag.fix_hint.trim().is_empty()
                    || diag.line == 0
                    || diag.col == 0
                {
                    return MasterCaseVerdict::Failed(format!(
                        "mutation {:?} diagnostic `{}` is not proof-grade: {diag:?}",
                        mut_kind, diag.code
                    ));
                }
            }
            return MasterCaseVerdict::InvalidRejected;
        }
        Ok(check_report) => {
            if !case.expect_valid {
                return MasterCaseVerdict::Failed(format!(
                    "invalid mutation {:?} unexpectedly passed 6-stage spine_check_source",
                    case.mutation
                ));
            }
            if check_report.stages_passed.len() < 4 {
                return MasterCaseVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    check_report.stages_passed
                ));
            }
            if check_report.wall2_designs_verified == 0 {
                return MasterCaseVerdict::Failed(
                    "valid 10-dim program reported wall2_designs_verified == 0".to_string(),
                );
            }
            check_report.wall2_designs_verified
        }
    };

    // Leg 2: Stage 6A Rust-0 emission (`spine_build_source`) + 10,000 bps static quality audit.
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let summary: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return MasterCaseVerdict::Failed(format!(
                "valid 10-dim program failed spine_build_source: {}",
                summary.join("; ")
            ));
        }
    };

    let quality = audit_emitted_rust_artifact(&built.rust_artifact, true);
    if quality.quality_score_bps != 10_000 {
        return MasterCaseVerdict::Failed(format!(
            "Stage 6A quality score {} bps != 10,000 bps: {:?}",
            quality.quality_score_bps, quality.violations
        ));
    }

    // Leg 3: Stage 6B deterministic `gift-vm` execution vs analytical `i128` oracle + WCF bound.
    let Some(expected_val) = case.expected_int_result else {
        return MasterCaseVerdict::Failed(
            "valid 10-dim program missing expected_int_result".to_string(),
        );
    };

    let vm_run = match spine_run_source(&file_name, &case.source, "main") {
        Ok(r) => r,
        Err(diags) => {
            let summary: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return MasterCaseVerdict::Failed(format!(
                "valid 10-dim program failed spine_run_source: {}",
                summary.join("; ")
            ));
        }
    };

    if vm_run.fuel_used > vm_run.wcf_upper {
        return MasterCaseVerdict::Failed(format!(
            "VM fuel_used {} exceeded static wcf_upper {}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }

    match vm_run.value {
        VmVal::Int(actual) if actual == expected_val => MasterCaseVerdict::ValidPassed {
            wall2_certified,
            ten_thousand_bps: true,
            wcf_bound_ok: true,
        },
        VmVal::Int(actual) => MasterCaseVerdict::Failed(format!(
            "gift-vm analytical oracle mismatch: expected {expected_val}, got {actual}"
        )),
        other => MasterCaseVerdict::Failed(format!(
            "gift-vm returned non-Int value: expected Int({expected_val}), got {other:?}"
        )),
    }
}

/// Runs the Phase Ω 10-dimension "Everything-At-Once" 3-way single-spine oracle over
/// `count` deterministically generated `.gift` programs (default 500 cases: 65% valid
/// 10-dimension programs, 35% surgical 8-prefix invalid mutations).
pub fn run_everything_at_once_500_oracle(base_seed: u64, count: usize) -> EverythingMasterReport {
    let corpus = generate_everything_at_once_corpus(base_seed, count);
    let mut oracle_report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };
    let mut wall2_designs_certified: usize = 0;
    let mut ten_thousand_bps_quality_verified: usize = 0;
    let mut wcf_fuel_bounds_verified: usize = 0;

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_everything_case(case)));
        match outcome {
            Err(_) => {
                oracle_report.panics_caught += 1;
                oracle_report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}, mutation={:?}): compiler panicked",
                    case.seed, case.expect_valid, case.mutation
                ));
            }
            Ok(MasterCaseVerdict::ValidPassed {
                wall2_certified,
                ten_thousand_bps,
                wcf_bound_ok,
            }) => {
                oracle_report.valid_passed += 1;
                wall2_designs_certified += wall2_certified;
                if ten_thousand_bps {
                    ten_thousand_bps_quality_verified += 1;
                }
                if wcf_bound_ok {
                    wcf_fuel_bounds_verified += 1;
                }
            }
            Ok(MasterCaseVerdict::InvalidRejected) => {
                oracle_report.invalid_rejected_with_diag += 1;
            }
            Ok(MasterCaseVerdict::Failed(reason)) => {
                oracle_report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}, mutation={:?}): {reason}",
                    case.seed, case.expect_valid, case.mutation
                ));
            }
        }
    }

    EverythingMasterReport {
        oracle_report,
        wall2_designs_certified,
        ten_thousand_bps_quality_verified,
        wcf_fuel_bounds_verified,
    }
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

/// Generates `valid_count` full 10-dimension "Everything-At-Once" `.gift` programs,
/// executes each on `gift-vm`, lowers each through Stage 6A Rust-0 (auditing 10,000 bps
/// quality), bundles all modules into ONE `rustc --edition 2024 -C opt-level=3 -D warnings`
/// compilation (exercising BOTH `gift_main()` AND every `design` state machine's
/// `step_in_place` natively with zero warnings), and verifies 100% bit-exact parity
/// across `native rustc -O3 == gift-vm == analytical i128 oracle`.
pub fn run_everything_at_once_live_rustc_batch(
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

    let mut master_rng = SplitMix64::new(base_seed ^ 0x0E6A_D1FF_A5A5_5A5A);
    let mut bundled_rs = String::with_capacity(valid_count * BUF_CAP_4K + 1024);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128, EverythingDesignMeta)> =
        Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let force_nary = Some(idx % 2 == 0);
        let case = generate_valid_everything_parts(case_seed, &mut case_rng, force_nary).case;

        let file_name = format!("omega_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("omega_live_{idx}_{:016x}", case.seed);

        let Some(expected_oracle) = case.expected_int_result else {
            report.parity_mismatches.push(format!(
                "case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            ));
            continue;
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
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    summary.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &case.source) {
            Ok(b) => b,
            Err(diags) => {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    summary.join("; ")
                ));
                continue;
            }
        };

        let quality = audit_emitted_rust_artifact(&built.rust_artifact, true);
        if quality.quality_score_bps != 10_000 {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): quality {} bps != 10,000 bps: {:?}",
                case.seed, quality.quality_score_bps, quality.violations
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_module(&built.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle, case.design_meta));
    }

    if expected_cases.is_empty() {
        return report;
    }

    // Emit single driver `main()` exercising BOTH `gift_main()` AND every `design` state
    // machine's `step_in_place` natively (guaranteeing zero `dead_code` warnings and
    // live conservation verification at `-O3`).
    bundled_rs.push_str("fn main() {\n");
    for (idx, _, _, _, dmeta) in &expected_cases {
        let dname = &dmeta.design_name;
        let ib = dmeta.init_buyer;
        let ie = dmeta.init_escrow;
        let is = dmeta.init_seller;
        let amt = dmeta.step_amt;
        if dmeta.is_three_party {
            let total = ib + ie + is;
            let _ = writeln!(bundled_rs, "    {{");
            let _ = writeln!(
                bundled_rs,
                "        let mut st = case_{idx}::{dname}State::default();"
            );
            let _ = writeln!(bundled_rs, "        st.buyer = {ib};");
            let _ = writeln!(bundled_rs, "        st.escrow = {ie};");
            let _ = writeln!(bundled_rs, "        st.seller = {is};");
            let _ = writeln!(
                bundled_rs,
                "        let mut scratch = case_{idx}::StepScratch::default();"
            );
            let _ = writeln!(
                bundled_rs,
                "        st.step_in_place(case_{idx}::{dname}Event::Lock({amt}), &mut scratch);"
            );
            let _ = writeln!(
                bundled_rs,
                "        st.step_in_place(case_{idx}::{dname}Event::Release({amt}), &mut scratch);"
            );
            let _ = writeln!(
                bundled_rs,
                "        assert_eq!(st.buyer + st.escrow + st.seller, {total});"
            );
            let _ = writeln!(
                bundled_rs,
                "        let _ = (st.__conserved_sum, st.__conserved_sink, scratch.transitions, scratch.last_event_tag, scratch.status_code);"
            );
            let _ = writeln!(bundled_rs, "    }}");
        } else {
            let total = ib + is;
            let _ = writeln!(bundled_rs, "    {{");
            let _ = writeln!(
                bundled_rs,
                "        let mut st = case_{idx}::{dname}State::default();"
            );
            let _ = writeln!(bundled_rs, "        st.buyer = {ib};");
            let _ = writeln!(bundled_rs, "        st.seller = {is};");
            let _ = writeln!(
                bundled_rs,
                "        let mut scratch = case_{idx}::StepScratch::default();"
            );
            let _ = writeln!(
                bundled_rs,
                "        st.step_in_place(case_{idx}::{dname}Event::Transfer({amt}), &mut scratch);"
            );
            let _ = writeln!(
                bundled_rs,
                "        assert_eq!(st.buyer + st.seller, {total});"
            );
            let _ = writeln!(
                bundled_rs,
                "        let _ = (scratch.transitions, scratch.last_event_tag, scratch.status_code);"
            );
            let _ = writeln!(bundled_rs, "    }}");
        }
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = EVERYTHING_LIVE_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_everything_master_rustc_diff_{}_{:016x}_{}_{}",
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

    let rs_path = tmp_dir.join("everything_batch_driver.rs");
    let bin_path = tmp_dir.join("everything_batch_driver_bin");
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

    for (idx, seed, vm_val, expected_oracle, _) in &expected_cases {
        match native_results.get(idx).copied() {
            Some(native_val) if native_val == *vm_val && native_val == *expected_oracle => {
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
// 12-Dimension Full-Surface Generator, Spine + VM + DST Oracle & Live rustc Diff
// ============================================================================

/// Aggregated 12-dimension full-surface master oracle + real DST report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Everything12dReport {
    pub oracle_report: FuzzOracleReport,
    pub wall2_designs_certified: usize,
    pub dst_designs_simulated: usize,
    pub dst_transitions_executed: usize,
    pub ten_thousand_bps_quality_verified: usize,
    pub wcf_fuel_bounds_verified: usize,
}

fn generate_full_12d_everything_case_inner(
    seed: u64,
    force_three_party: Option<bool>,
) -> EverythingMasterCase {
    let mut rng = SplitMix64::new(seed ^ 0x12D0_C45E_9977_3311);
    let mut used = BTreeSet::new();
    let tag = rng.next_u64() % 100_000;
    let mod_leaf = fresh_lower(&mut rng, &mut used, "full12d");
    let enum_name = format!("Tier{tag}");
    let rec_name = format!("Quote{tag}");
    let design_name = format!("Vault{tag}");

    let classify_fn = fresh_lower(&mut rng, &mut used, "classify");
    let score_fn = fresh_lower(&mut rng, &mut used, "score");
    let add_fee_fn = fresh_lower(&mut rng, &mut used, "add_fee");
    let bump_quote_fn = fresh_lower(&mut rng, &mut used, "bump_quote");
    let eval_quote_fn = fresh_lower(&mut rng, &mut used, "eval_quote");
    let calc_12d_fn = fresh_lower(&mut rng, &mut used, "calc_quota");
    let label_bonus_fn = fresh_lower(&mut rng, &mut used, "label_bonus");

    let extra_std = *rng.choose(&EXTRA_STD_MODULES);
    let is_three_party = force_three_party.unwrap_or_else(|| rng.next_usize(2) == 0);

    // Dimension 12: Conserving design with compound `when amt > 0 && amt <= vault`
    // guards and `spec forbid vault < 0;` invariants.
    let init_vault = rng.range_i128(250, 900);
    let init_escrow = if is_three_party {
        rng.range_i128(150, 500)
    } else {
        0
    };
    let init_seller = rng.range_i128(50, 400);
    let step_amt = rng.range_i128(10, 90);

    // Fixed-point Decimal (scale 2) and civil-safe SI Duration (ms + s).
    let (dec_a_raw, dec_a_m) = random_decimal_scale2(&mut rng, 120);
    let (dec_b_raw, dec_b_m) = random_decimal_scale2(&mut rng, 40);
    let (dur_a_raw, dur_a_ms) = random_duration_ms_or_s(&mut rng, false);
    let (dur_b_raw, dur_b_ms) = random_duration_ms_or_s(&mut rng, true);

    let dec_sum = dec_a_m + dec_b_m;
    let dur_sum = dur_a_ms + dur_b_ms;

    // Weights, bonuses, comparisons, bounded loop, and Dimension 11 parameters.
    let w01 = rng.range_i128(3, 25);
    let w2 = rng.range_i128(2, 5);
    let eval_bonus = rng.range_i128(2, 18);
    let pipe_bonus = rng.range_i128(1, 15);
    let pair_bonus = rng.range_i128(5, 35);
    let base_step = rng.range_i128(4, 24);
    let base_fee = rng.range_i128(2, 20);
    let spread_bump = rng.range_i128(1, 12);
    let rounds = rng.range_i128(3, 5);
    let tail_a = rng.range_i128(5, 45);
    let tail_b = rng.range_i128(5, 45);
    let tail_c = rng.range_i128(5, 45);

    let d11_divisor = rng.range_i128(2, 13);
    let d11_both_bonus = rng.range_i128(7, 29);
    let d11_one_bonus = rng.range_i128(3, 19);
    let vip_bonus = rng.range_i128(11, 55);
    let pro_bonus = rng.range_i128(5, 25);

    let thresh = rng.range_i128(500, 12_000);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, dec_sum, thresh);
    let dur_thresh = rng.range_i128(2_000, 15_000);
    let dur_flag = dur_sum >= dur_thresh;

    // Exact analytical i128 oracle covering all 12 dimensions.
    let total_d11 = dec_sum + dur_sum;
    let quot = total_d11 / d11_divisor;
    let rem = total_d11 % d11_divisor;
    let both_ok = cmp_holds && dur_flag;
    let any_ok = cmp_holds || dur_flag;
    let neither_ok = !any_ok;
    let d11_calc = if both_ok {
        quot + rem + d11_both_bonus
    } else if !both_ok && any_ok {
        quot + rem + d11_one_bonus
    } else if neither_ok {
        quot + rem
    } else {
        quot
    };
    let str_adj = if cmp_holds {
        d11_calc + vip_bonus
    } else {
        d11_calc
    };

    let pair_adj = if cmp_holds {
        dur_sum + pair_bonus
    } else {
        dur_sum - pair_bonus
    };
    let mut acc = dec_sum + pair_adj + str_adj;
    for i in 0..rounds {
        let step_base = dec_sum + i * base_step;
        let gross = step_base + (base_fee + spread_bump);
        let scored = if i == 0 || i == 1 {
            gross + w01
        } else {
            gross * w2
        };
        let step_val = (scored + eval_bonus) + pipe_bonus + i;
        acc += step_val;
    }
    let tail_v0 = tail_a + w01;
    let tail_v1 = tail_b + w01;
    let tail_v2 = tail_c * w2;
    let expected = acc + tail_v0 + tail_v1 + tail_v2;

    let design_block = if is_three_party {
        format!(
            "design {design_name} {{\n\
             \x20   state vault: Int = {init_vault};\n\
             \x20   state escrow: Int = {init_escrow};\n\
             \x20   state seller: Int = {init_seller};\n\
             \x20   on Lock(amt: Int) when amt > 0 && amt <= vault {{\n\
             \x20       vault = vault -? amt;\n\
             \x20       escrow = escrow +? amt;\n\
             \x20   }}\n\
             \x20   on Release(amt: Int) when amt > 0 && amt <= escrow {{\n\
             \x20       escrow = escrow -? amt;\n\
             \x20       seller = seller +? amt;\n\
             \x20   }}\n\
             \x20   spec forbid vault < 0;\n\
             \x20   spec forbid escrow < 0;\n\
             \x20   spec forbid seller < 0;\n\
             \x20   spec must vault >= 0;\n\
             \x20   spec conserves vault + escrow + seller;\n\
             }}"
        )
    } else {
        format!(
            "design {design_name} {{\n\
             \x20   state vault: Int = {init_vault};\n\
             \x20   state seller: Int = {init_seller};\n\
             \x20   on Transfer(amt: Int) when amt > 0 && amt <= vault {{\n\
             \x20       vault = vault -? amt;\n\
             \x20       seller = seller +? amt;\n\
             \x20   }}\n\
             \x20   spec forbid vault < 0;\n\
             \x20   spec forbid seller < 0;\n\
             \x20   spec must vault >= 0;\n\
             \x20   spec conserves vault + seller;\n\
             }}"
        )
    };

    let source = format!(
        "module app.{mod_leaf};\n\
         use std.math;\n\
         use std.time;\n\
         use std.collections;\n\
         use {extra_std};\n\n\
         type {enum_name} = V0 | V1 | V2;\n\
         type {rec_name} = {{ base: Int, fee: Int, tier: {enum_name} }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         {design_block}\n\n\
         fn id<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn select_left<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn {classify_fn}(idx: Int) -> {enum_name} {{\n\
         \x20   if idx == 0 {{\n\
         \x20       .V0\n\
         \x20   }} else if idx == 1 {{\n\
         \x20       .V1\n\
         \x20   }} else {{\n\
         \x20       .V2\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}(t: {enum_name}, amt: Int) -> Int {{\n\
         \x20   match t {{\n\
         \x20       .V0 | .V1 => amt +? {w01},\n\
         \x20       .V2 => amt *? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn {add_fee_fn}(x: Int, delta: Int) -> Int {{\n\
         \x20   x +? delta\n\
         }}\n\n\
         fn {bump_quote_fn}(q: {rec_name}, extra: Int) -> {rec_name} {{\n\
         \x20   {rec_name} {{ ..q, fee: q.fee +? extra }}\n\
         }}\n\n\
         fn {eval_quote_fn}(q: {rec_name}) -> Int {{\n\
         \x20   let gross = q.base +? q.fee;\n\
         \x20   {score_fn}(q.tier, gross) |> |c| c +? {eval_bonus}\n\
         }}\n\n\
         fn {calc_12d_fn}(total: Int, divisor: Int, flag_a: Bool, flag_b: Bool) -> Int {{\n\
         \x20   let quot: Int = total /? divisor;\n\
         \x20   let rem: Int = total %? divisor;\n\
         \x20   let both_ok: Bool = flag_a && flag_b;\n\
         \x20   let any_ok: Bool = flag_a || flag_b;\n\
         \x20   let neither_ok: Bool = !any_ok;\n\
         \x20   if both_ok {{\n\
         \x20       quot +? rem +? {d11_both_bonus}\n\
         \x20   }} else if !both_ok && any_ok {{\n\
         \x20       quot +? rem +? {d11_one_bonus}\n\
         \x20   }} else if neither_ok {{\n\
         \x20       quot +? rem\n\
         \x20   }} else {{\n\
         \x20       quot\n\
         \x20   }}\n\
         }}\n\n\
         fn {label_bonus_fn}(label: String, base_amt: Int) -> Int {{\n\
         \x20   if label == \"vip\" {{\n\
         \x20       base_amt +? {vip_bonus}\n\
         \x20   }} else if label == \"pro\" {{\n\
         \x20       base_amt +? {pro_bonus}\n\
         \x20   }} else {{\n\
         \x20       base_amt\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let dec_sum: Int = {dec_a_raw} +? {dec_b_raw};\n\
         \x20   let dur_sum: Int = {dur_a_raw} +? {dur_b_raw};\n\
         \x20   let seed_amt: Int = id(id(dec_sum));\n\
         \x20   let flag_raw: Bool = seed_amt {cmp_op} {thresh};\n\
         \x20   let flag: Bool = id(id(flag_raw));\n\
         \x20   let dur_flag: Bool = dur_sum >= {dur_thresh};\n\
         \x20   let d11_calc: Int = {calc_12d_fn}(seed_amt +? dur_sum, {d11_divisor}, flag, dur_flag);\n\
         \x20   let label = if flag {{ \"vip\" }} else {{ \"std\" }};\n\
         \x20   let str_adj: Int = if label == \"vip\" {{\n\
         \x20       {label_bonus_fn}(\"vip\", d11_calc)\n\
         \x20   }} else {{\n\
         \x20       {label_bonus_fn}(\"std\", d11_calc)\n\
         \x20   }};\n\
         \x20   let t0: {enum_name} = {classify_fn}(0);\n\
         \x20   let t0_echo: {enum_name} = id(id(t0));\n\
         \x20   let t1: {enum_name} = {classify_fn}(1);\n\
         \x20   let t2: {enum_name} = {classify_fn}(2);\n\
         \x20   let p_box = Pair<Int, Bool> {{ first: dur_sum, second: flag }};\n\
         \x20   let p_first: Int = p_box.first;\n\
         \x20   let p_second: Bool = p_box.second;\n\
         \x20   let sel_dur: Int = select_left(id(p_first), id(p_second));\n\
         \x20   let pair_adj: Int = if p_second {{ sel_dur +? {pair_bonus} }} else {{ sel_dur -? {pair_bonus} }};\n\
         \x20   var acc: Int = seed_amt +? pair_adj +? str_adj;\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let step_base: Int = seed_amt +? (i *? {base_step});\n\
         \x20       let base_q = {rec_name} {{ base: step_base, fee: {base_fee}, tier: {classify_fn}(i) }};\n\
         \x20       let upd_q: {rec_name} = base_q |> {bump_quote_fn}({spread_bump});\n\
         \x20       let echo_q: {rec_name} = id(id(upd_q));\n\
         \x20       let step_val: Int = echo_q |> {eval_quote_fn} |> {add_fee_fn}({pipe_bonus}) |> |x| x +? i;\n\
         \x20       acc = acc +? step_val;\n\
         \x20   }}\n\
         \x20   let tail_v0 = {score_fn}(t0_echo, {tail_a});\n\
         \x20   let tail_v1 = {score_fn}(t1, {tail_b});\n\
         \x20   let tail_v2 = {score_fn}(t2, {tail_c});\n\
         \x20   acc +? tail_v0 +? tail_v1 +? tail_v2\n\
         }}\n"
    );

    // Note: in 12D cases `init_buyer` stores the initial `vault` state balance.
    let design_meta = EverythingDesignMeta {
        design_name,
        is_three_party,
        init_buyer: init_vault,
        init_escrow,
        init_seller,
        step_amt,
    };

    EverythingMasterCase {
        seed,
        expect_valid: true,
        mutation: None,
        source,
        expected_int_result: Some(expected),
        design_meta,
    }
}

/// Deterministically generates a single valid 12-dimension full-surface `.gift`
/// program combining all 10 Phase Omega dimensions plus:
///
///   Dimension 11: checked division `/?`, checked modulo `%?`, logical `&&`, `||`,
///   unary `!`, and `String` literal equality (`if label == "vip" { ... } else { ... }`)
///   executed on both `gift-vm` (`VmVal::Str`) and Stage 6A Rust-0.
///
///   Dimension 12: conserving `design` state machines with compound
///   `when amt > 0 && amt <= vault` guards and `spec forbid vault < 0;` invariants
///   verified by Stage 5 Wall 2 and real DST simulation.
pub fn generate_full_12d_everything_case(seed: u64) -> EverythingMasterCase {
    generate_full_12d_everything_case_inner(seed, None)
}

enum Full12dCaseVerdict {
    Passed {
        wall2_certified: usize,
        dst_designs: usize,
        dst_transitions: usize,
        ten_thousand_bps: bool,
        wcf_bound_ok: bool,
    },
    Failed(String),
}

fn evaluate_single_12d_everything_case(case: &EverythingMasterCase) -> Full12dCaseVerdict {
    let file_name = format!("full_12d_{:016x}.gift", case.seed);
    let crate_name = format!("full_12d_{:016x}", case.seed);

    // Leg 1 + Leg 2: Full 6-stage Spine static check (Stage 0-5 + Wall 2 GFC1)
    // AND real multi-seed DST simulation (`verify_and_simulate_design_spine`).
    let dst_report = match verify_and_simulate_design_spine(&file_name, &case.source, 4, 25) {
        Ok(r) => r,
        Err(diags) => {
            let summary: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return Full12dCaseVerdict::Failed(format!(
                "valid 12-dim program failed verify_and_simulate_design_spine: {}",
                summary.join("; ")
            ));
        }
    };

    if dst_report.check_report.stages_passed.len() < 4 {
        return Full12dCaseVerdict::Failed(format!(
            "12-dim spine_check_source passed fewer than 4 stages: {:?}",
            dst_report.check_report.stages_passed
        ));
    }
    if dst_report.check_report.wall2_designs_verified == 0 {
        return Full12dCaseVerdict::Failed(
            "valid 12-dim program reported wall2_designs_verified == 0".to_string(),
        );
    }
    if dst_report.designs_simulated == 0 {
        return Full12dCaseVerdict::Failed(
            "valid 12-dim program reported dst designs_simulated == 0".to_string(),
        );
    }
    if !dst_report.all_invariants_held {
        return Full12dCaseVerdict::Failed(format!(
            "valid 12-dim program failed DST invariants: {}",
            dst_report.dst_summary
        ));
    }

    // Leg 3: Stage 6A Rust-0 emission + 10,000 bps static quality audit.
    let built = match spine_build_source(&crate_name, &file_name, &case.source) {
        Ok(b) => b,
        Err(diags) => {
            let summary: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return Full12dCaseVerdict::Failed(format!(
                "valid 12-dim program failed spine_build_source: {}",
                summary.join("; ")
            ));
        }
    };

    let quality = audit_emitted_rust_artifact(&built.rust_artifact, true);
    if quality.quality_score_bps != 10_000 {
        return Full12dCaseVerdict::Failed(format!(
            "12-dim Stage 6A quality score {} bps != 10,000 bps: {:?}",
            quality.quality_score_bps, quality.violations
        ));
    }

    // Leg 4: Stage 6B deterministic `gift-vm` execution vs analytical `i128` oracle + WCF bound.
    let Some(expected_val) = case.expected_int_result else {
        return Full12dCaseVerdict::Failed(
            "valid 12-dim program missing expected_int_result".to_string(),
        );
    };

    let vm_run = match spine_run_source(&file_name, &case.source, "main") {
        Ok(r) => r,
        Err(diags) => {
            let summary: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return Full12dCaseVerdict::Failed(format!(
                "valid 12-dim program failed spine_run_source: {}",
                summary.join("; ")
            ));
        }
    };

    if vm_run.fuel_used > vm_run.wcf_upper {
        return Full12dCaseVerdict::Failed(format!(
            "12-dim VM fuel_used {} exceeded static wcf_upper {}",
            vm_run.fuel_used, vm_run.wcf_upper
        ));
    }

    match vm_run.value {
        VmVal::Int(actual) if actual == expected_val => Full12dCaseVerdict::Passed {
            wall2_certified: dst_report.check_report.wall2_designs_verified,
            dst_designs: dst_report.designs_simulated,
            dst_transitions: dst_report.total_transitions_executed,
            ten_thousand_bps: true,
            wcf_bound_ok: true,
        },
        VmVal::Int(actual) => Full12dCaseVerdict::Failed(format!(
            "12-dim gift-vm analytical oracle mismatch: expected {expected_val}, got {actual}"
        )),
        other => Full12dCaseVerdict::Failed(format!(
            "12-dim gift-vm returned non-Int value: expected Int({expected_val}), got {other:?}"
        )),
    }
}

/// Runs the 12-dimension full-surface fuzzer over `count` deterministically generated
/// `.gift` programs, verifying every case through the 6-stage Spine (including Stage 5
/// Wall 2 `GFC1`), real multi-seed DST simulation (`verify_and_simulate_design_spine`),
/// Stage 6A Rust-0 10,000 bps quality audit, and Stage 6B `gift-vm` execution against
/// the analytical `i128` oracle.
pub fn run_full_12d_everything_fuzzer(base_seed: u64, count: usize) -> Everything12dReport {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x12D0_F001_55AA_7711);
    let mut oracle_report = FuzzOracleReport {
        total_cases: count,
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };
    let mut wall2_designs_certified: usize = 0;
    let mut dst_designs_simulated: usize = 0;
    let mut dst_transitions_executed: usize = 0;
    let mut ten_thousand_bps_quality_verified: usize = 0;
    let mut wcf_fuel_bounds_verified: usize = 0;

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let case = generate_full_12d_everything_case(case_seed);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            evaluate_single_12d_everything_case(&case)
        }));
        match outcome {
            Err(_) => {
                oracle_report.panics_caught += 1;
                oracle_report.failures.push(format!(
                    "12d case #{idx} (seed=0x{:016x}): compiler/DST panicked",
                    case.seed
                ));
            }
            Ok(Full12dCaseVerdict::Passed {
                wall2_certified,
                dst_designs,
                dst_transitions,
                ten_thousand_bps,
                wcf_bound_ok,
            }) => {
                oracle_report.valid_passed += 1;
                wall2_designs_certified += wall2_certified;
                dst_designs_simulated += dst_designs;
                dst_transitions_executed += dst_transitions;
                if ten_thousand_bps {
                    ten_thousand_bps_quality_verified += 1;
                }
                if wcf_bound_ok {
                    wcf_fuel_bounds_verified += 1;
                }
            }
            Ok(Full12dCaseVerdict::Failed(reason)) => {
                oracle_report.failures.push(format!(
                    "12d case #{idx} (seed=0x{:016x}): {reason}",
                    case.seed
                ));
            }
        }
    }

    Everything12dReport {
        oracle_report,
        wall2_designs_certified,
        dst_designs_simulated,
        dst_transitions_executed,
        ten_thousand_bps_quality_verified,
        wcf_fuel_bounds_verified,
    }
}

/// Generates `valid_count` full 12-dimension `.gift` programs, executes each on
/// `gift-vm`, verifies each `design` via Stage 5 Wall 2 + real DST simulation, lowers
/// each through Stage 6A Rust-0 (auditing 10,000 bps quality), bundles all modules into
/// ONE `rustc --edition 2024 -C opt-level=3 -D warnings` compilation (exercising BOTH
/// `gift_main()` AND every 12D `design`'s `step_in_place` natively with conservation &
/// non-negativity assertions), and verifies 100% bit-exact parity across
/// `native rustc -O3 == gift-vm == analytical i128 oracle`.
pub fn run_full_12d_everything_live_rustc_batch(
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

    let mut master_rng = SplitMix64::new(base_seed ^ 0x12D0_D1FF_A5A5_5A5A);
    let mut bundled_rs = String::with_capacity(valid_count * 4608 + 1024);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128, EverythingDesignMeta)> =
        Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let force_nary = Some(idx % 2 == 0);
        let case = generate_full_12d_everything_case_inner(case_seed, force_nary);

        let file_name = format!("full_12d_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("full_12d_live_{idx}_{:016x}", case.seed);

        let Some(expected_oracle) = case.expected_int_result else {
            report.parity_mismatches.push(format!(
                "12d case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            ));
            continue;
        };

        // Verify Stage 5 Wall 2 + real DST simulation on every bundled 12D program.
        match verify_and_simulate_design_spine(&file_name, &case.source, 2, 20) {
            Ok(dst_rep) => {
                if !dst_rep.all_invariants_held
                    || dst_rep.designs_simulated == 0
                    || dst_rep.check_report.wall2_designs_verified == 0
                {
                    report.parity_mismatches.push(format!(
                        "12d case #{idx} (seed=0x{:016x}): DST/Wall2 failed: {}",
                        case.seed, dst_rep.dst_summary
                    ));
                    continue;
                }
            }
            Err(diags) => {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "12d case #{idx} (seed=0x{:016x}): verify_and_simulate_design_spine failed: {}",
                    case.seed,
                    summary.join("; ")
                ));
                continue;
            }
        }

        let vm_val = match spine_run_source(&file_name, &case.source, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "12d case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "12d case #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
                            case.seed
                        ));
                        continue;
                    }
                }
            }
            Err(diags) => {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "12d case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    summary.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &case.source) {
            Ok(b) => b,
            Err(diags) => {
                let summary: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "12d case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    summary.join("; ")
                ));
                continue;
            }
        };

        let quality = audit_emitted_rust_artifact(&built.rust_artifact, true);
        if quality.quality_score_bps != 10_000 {
            report.rustc_warnings_or_errors.push(format!(
                "12d case #{idx} (seed=0x{:016x}): quality {} bps != 10,000 bps: {:?}",
                case.seed, quality.quality_score_bps, quality.violations
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_module(&built.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle, case.design_meta));
    }

    if expected_cases.is_empty() {
        return report;
    }

    bundled_rs.push_str("fn main() {\n");
    for (idx, _, _, _, dmeta) in &expected_cases {
        let dname = &dmeta.design_name;
        let iv = dmeta.init_buyer;
        let ie = dmeta.init_escrow;
        let is = dmeta.init_seller;
        let amt = dmeta.step_amt;
        if dmeta.is_three_party {
            let total = iv + ie + is;
            let _ = writeln!(bundled_rs, "    {{");
            let _ = writeln!(
                bundled_rs,
                "        let mut st = case_{idx}::{dname}State::default();"
            );
            let _ = writeln!(bundled_rs, "        st.vault = {iv};");
            let _ = writeln!(bundled_rs, "        st.escrow = {ie};");
            let _ = writeln!(bundled_rs, "        st.seller = {is};");
            let _ = writeln!(
                bundled_rs,
                "        let mut scratch = case_{idx}::StepScratch::default();"
            );
            let _ = writeln!(
                bundled_rs,
                "        st.step_in_place(case_{idx}::{dname}Event::Lock({amt}), &mut scratch);"
            );
            let _ = writeln!(
                bundled_rs,
                "        st.step_in_place(case_{idx}::{dname}Event::Release({amt}), &mut scratch);"
            );
            let _ = writeln!(
                bundled_rs,
                "        assert_eq!(st.vault + st.escrow + st.seller, {total});"
            );
            let _ = writeln!(
                bundled_rs,
                "        assert!(st.vault >= 0 && st.escrow >= 0 && st.seller >= 0);"
            );
            let _ = writeln!(
                bundled_rs,
                "        let _ = (st.__conserved_sum, st.__conserved_sink, scratch.transitions, scratch.last_event_tag, scratch.status_code);"
            );
            let _ = writeln!(bundled_rs, "    }}");
        } else {
            let total = iv + is;
            let _ = writeln!(bundled_rs, "    {{");
            let _ = writeln!(
                bundled_rs,
                "        let mut st = case_{idx}::{dname}State::default();"
            );
            let _ = writeln!(bundled_rs, "        st.vault = {iv};");
            let _ = writeln!(bundled_rs, "        st.seller = {is};");
            let _ = writeln!(
                bundled_rs,
                "        let mut scratch = case_{idx}::StepScratch::default();"
            );
            let _ = writeln!(
                bundled_rs,
                "        st.step_in_place(case_{idx}::{dname}Event::Transfer({amt}), &mut scratch);"
            );
            let _ = writeln!(
                bundled_rs,
                "        assert_eq!(st.vault + st.seller, {total});"
            );
            let _ = writeln!(
                bundled_rs,
                "        assert!(st.vault >= 0 && st.seller >= 0);"
            );
            let _ = writeln!(
                bundled_rs,
                "        let _ = (scratch.transitions, scratch.last_event_tag, scratch.status_code);"
            );
            let _ = writeln!(bundled_rs, "    }}");
        }
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = EVERYTHING_LIVE_BATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_full_12d_rustc_diff_{}_{:016x}_{}_{}",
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

    let rs_path = tmp_dir.join("full_12d_batch_driver.rs");
    let bin_path = tmp_dir.join("full_12d_batch_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to write bundled 12D Rust source: {err}"));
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
            report.parity_mismatches.push(format!(
                "failed to execute compiled 12D batch binary: {err}"
            ));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled 12D batch binary exited with {}: {}",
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

    for (idx, seed, vm_val, expected_oracle, _) in &expected_cases {
        match native_results.get(idx).copied() {
            Some(native_val) if native_val == *vm_val && native_val == *expected_oracle => {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "12d case #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "12d case #{idx} (seed=0x{seed:016x}): missing native output line for CASE:{idx}"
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
    fn everything_at_once_corpus_is_deterministic_and_covers_all_dimensions() {
        let c1 = generate_everything_at_once_corpus(0x0E6A_2026, 60);
        let c2 = generate_everything_at_once_corpus(0x0E6A_2026, 60);
        assert_eq!(c1, c2, "SplitMix64 corpus must be strictly deterministic");

        let valid_cases: Vec<&EverythingMasterCase> =
            c1.iter().filter(|c| c.expect_valid).collect();
        let invalid_cases: Vec<&EverythingMasterCase> =
            c1.iter().filter(|c| !c.expect_valid).collect();
        assert_eq!(valid_cases.len(), 39); // 65%
        assert_eq!(invalid_cases.len(), 21); // 35%

        for vc in &valid_cases {
            assert!(vc.source.contains("module app."));
            assert!(vc.source.contains("use std.math;"));
            assert!(vc.source.contains("use std.time;"));
            assert!(vc.source.contains("use std.collections;"));
            assert!(vc.source.contains("type Pair<A, B>"));
            assert!(vc.source.contains("fn id<T>(x: T) -> T"));
            assert!(vc.source.contains("fn select_left<A, B>(a: A, _b: B) -> A"));
            assert!(vc.source.contains("id(id("));
            assert!(vc.source.contains("|>"));
            assert!(vc.source.contains("|c|"));
            assert!(vc.source.contains(".V0 | .V1"));
            assert!(vc.source.contains("..q"));
            assert!(vc.source.contains("ms"));
            assert!(vc.source.contains("for i in 0.."));
            assert!(vc.source.contains("var acc: Int"));
            assert!(vc.source.contains("design "));
            assert!(vc.source.contains("spec conserves "));
            assert!(vc.source.contains("spec must buyer >= 0;"));
        }

        let covered_mutations: BTreeSet<EverythingMutationKind> =
            invalid_cases.iter().filter_map(|c| c.mutation).collect();
        assert_eq!(covered_mutations.len(), EverythingMutationKind::ALL.len());
    }

    #[test]
    fn everything_at_once_all_8_surgical_mutations_reject_with_proof_grade_diags() {
        let mut rng = SplitMix64::new(0x0E6A_BAD8);
        for (idx, &mut_kind) in EverythingMutationKind::ALL.iter().enumerate() {
            let case = generate_invalid_everything_case(0x1000 + idx as u64, &mut rng, mut_kind);
            assert!(!case.expect_valid);
            let diags = spine_check_source(&format!("mut_{idx}.gift"), &case.source)
                .expect_err("surgical mutation must be rejected by spine_check_source");
            let prefix = mut_kind.expected_prefix();
            assert!(
                diags.iter().any(|d| d.code.starts_with(prefix)
                    && !d.derivation.is_empty()
                    && !d.fix_hint.trim().is_empty()),
                "mutation {:?} expected proof-grade `{prefix}*` diagnostic, got: {diags:?}",
                mut_kind
            );
        }
    }

    #[test]
    fn everything_at_once_fast_smoke_valid_10d_and_12d_spine_vm() {
        let report_10d = run_everything_at_once_500_oracle(0x0E6A_2026, 4);
        assert_eq!(report_10d.oracle_report.total_cases, 4);
        assert_eq!(report_10d.oracle_report.panics_caught, 0);
        assert!(
            report_10d.oracle_report.failures.is_empty(),
            "unexpected 4-case 10D smoke failures: {:?}",
            report_10d.oracle_report.failures
        );
        assert_eq!(report_10d.oracle_report.valid_passed, 4);
        assert_eq!(report_10d.wall2_designs_certified, 4);
        assert_eq!(report_10d.ten_thousand_bps_quality_verified, 4);
        assert_eq!(report_10d.wcf_fuel_bounds_verified, 4);

        let report_12d = run_full_12d_everything_fuzzer(0x12D0_2026, 2);
        assert_eq!(report_12d.oracle_report.total_cases, 2);
        assert_eq!(report_12d.oracle_report.panics_caught, 0);
        assert!(
            report_12d.oracle_report.failures.is_empty(),
            "unexpected 2-case 12D smoke failures: {:?}",
            report_12d.oracle_report.failures
        );
        assert_eq!(report_12d.oracle_report.valid_passed, 2);
        assert_eq!(report_12d.wall2_designs_certified, 2);
        assert_eq!(report_12d.dst_designs_simulated, 2);
        assert_eq!(report_12d.ten_thousand_bps_quality_verified, 2);
        assert_eq!(report_12d.wcf_fuel_bounds_verified, 2);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn everything_at_once_500_case_oracle_zero_panics_and_zero_failures() {
        let report = run_everything_at_once_500_oracle(0x0E6A_2026, 500);
        assert_eq!(report.oracle_report.total_cases, 500);
        assert_eq!(report.oracle_report.panics_caught, 0);
        assert!(
            report.oracle_report.failures.is_empty(),
            "unexpected 500-case Phase Omega oracle failures: {:?}",
            report.oracle_report.failures
        );
        assert_eq!(report.oracle_report.valid_passed, 325);
        assert_eq!(report.oracle_report.invalid_rejected_with_diag, 175);
        assert_eq!(report.wall2_designs_certified, 325);
        assert_eq!(report.ten_thousand_bps_quality_verified, 325);
        assert_eq!(report.wcf_fuel_bounds_verified, 325);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn everything_at_once_live_rustc_batch_25_cases_zero_warnings_and_bit_exact() {
        let report = run_everything_at_once_live_rustc_batch(0x0E6A_D1FF, 25);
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
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn full_12d_everything_100_cases_spine_vm_and_dst_zero_panics_zero_failures() {
        let sample_a = generate_full_12d_everything_case(0x12D0_2026);
        let sample_b = generate_full_12d_everything_case(0x12D0_2026);
        assert_eq!(
            sample_a, sample_b,
            "12-dimension generator must be strictly deterministic"
        );
        // Verify Dimensions 11 and 12 are present alongside the 10 base dimensions.
        assert!(sample_a.source.contains("/?"));
        assert!(sample_a.source.contains("%?"));
        assert!(sample_a.source.contains("&&"));
        assert!(sample_a.source.contains("||"));
        assert!(sample_a.source.contains("!any_ok"));
        assert!(sample_a.source.contains("if label == \"vip\""));
        assert!(sample_a.source.contains("when amt > 0 && amt <= vault"));
        assert!(sample_a.source.contains("spec forbid vault < 0;"));
        assert!(sample_a.source.contains("type Pair<A, B>"));
        assert!(sample_a.source.contains("id(id("));

        let report = run_full_12d_everything_fuzzer(0x12D0_2026, 100);
        assert_eq!(report.oracle_report.total_cases, 100);
        assert_eq!(report.oracle_report.panics_caught, 0);
        assert!(
            report.oracle_report.failures.is_empty(),
            "unexpected 100-case 12-dimension oracle failures: {:?}",
            report.oracle_report.failures
        );
        assert_eq!(report.oracle_report.valid_passed, 100);
        assert_eq!(report.wall2_designs_certified, 100);
        assert_eq!(report.dst_designs_simulated, 100);
        assert_eq!(report.dst_transitions_executed, 100 * 4 * 25);
        assert_eq!(report.ten_thousand_bps_quality_verified, 100);
        assert_eq!(report.wcf_fuel_bounds_verified, 100);
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn full_12d_everything_live_rustc_batch_20_cases_zero_warnings_and_bit_exact() {
        let report = run_full_12d_everything_live_rustc_batch(0x12D0_D1FF, 20);
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "unexpected 12D rustc warnings/errors: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "unexpected 12D parity mismatches: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.cases_compiled, 20);
        assert_eq!(report.bit_exact_matches, 20);
    }
}
