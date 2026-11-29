// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! Canonical Formatter Idempotence & Semantic Preservation Fuzzer for Gift v1.0.
//!
//! Verifies four invariants across deterministically generated and perturbed
//! `.gift` programs (core combinatorial, ergonomic surface syntax, and extended-operator
//! `/?`, `%?`, `&&`, `||`, `!expr`, `spec must`, `spec forbid`, `spec conserves`,
//! and compound `when` guard constructs):
//!
//!   **Idempotence Law**: `format(format(x)) == format(x)` and `check_formatted(format(x)) == true`.
//!
//!   **Stage 1-5 Check Equivalence**: Both perturbed and formatted sources pass
//!    `spine_check_source` with identical `wall2_designs_verified`.
//!
//!   **Stage 6A Rust-0 Byte-Identical Equivalence**: `spine_build_source` emits
//!    byte-identical Rust 2024 `lib_rs` before and after formatting.
//!
//!   **Stage 6B `gift-vm` Execution Equivalence**: `spine_run_source` produces
//!    identical `VmVal` results before and after formatting.

use crate::combinatorial_fuzzer::{
    FuzzCaseKind, GeneratedGiftCase, SplitMix64, generate_combinatorial_corpus,
    generate_ergonomic_combinatorial_corpus,
};
use gift_v1_frontend::formatter::{FormatConfig, check_formatted, format_gift_source};
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;
use serde::{Deserialize, Serialize};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Aggregate report produced by [`run_fmt_idempotence_and_semantic_fuzzer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FmtIdempotenceFuzzReport {
    pub total_cases: usize,
    pub idempotent_passes: usize,
    pub rust0_byte_identical_passes: usize,
    pub vm_semantic_identical_passes: usize,
    pub panics_caught: usize,
    pub failures: Vec<String>,
}

/// Deterministically perturbs a valid `.gift` source string with non-canonical
/// formatting while preserving exact language semantics:
///
///   Leading and trailing blank lines (including whitespace-only lines)
///
///   Extra consecutive blank lines between statements/declarations
///
///   Mixed tab/space indentation
///
///   Trailing horizontal spaces/tabs
///
///   Extra horizontal spaces/tabs and tightened operator spacing outside literals
///
///   Standalone `//` / `///` comment lines and safe inline `// note` comments
///
///   Occasional CRLF (`\r\n`) line endings
pub fn perturb_gift_source(src: &str, seed: u64) -> String {
    let mut rng = SplitMix64::new(seed ^ 0xF1A7_9901_22CC_44EE);
    let mut out = String::with_capacity(src.len() + 256);

    // Optional leading blank lines (formatter strips these).
    let leading_blanks = rng.next_usize(3);
    for _ in 0..leading_blanks {
        match rng.next_usize(3) {
            0 => out.push('\n'),
            1 => out.push_str("   \t \n"),
            _ => out.push_str("\t\r\n"),
        }
    }

    let lines: Vec<&str> = src.lines().collect();
    for (line_idx, raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();
        let eol = if rng.next_usize(6) == 0 { "\r\n" } else { "\n" };

        if trimmed.is_empty() {
            // Expand single blank lines into 1..=3 blank lines with mixed whitespace.
            let extra = 1 + rng.next_usize(3);
            for _ in 0..extra {
                if rng.next_usize(2) == 0 {
                    out.push_str("  \t ");
                }
                out.push_str(eol);
            }
            continue;
        }

        // Occasionally inject a standalone comment line before top-level declarations.
        if (trimmed.starts_with("fn ")
            || trimmed.starts_with("type ")
            || trimmed.starts_with("design "))
            && rng.next_usize(3) == 0
        {
            let tag = rng.next_u64() % 10_000;
            let prefix = if rng.next_usize(2) == 0 {
                "// note"
            } else {
                "/// doc note"
            };
            let comment_indent = random_indent(&mut rng);
            out.push_str(&comment_indent);
            out.push_str(prefix);
            out.push_str(" fuzz_");
            out.push_str(&tag.to_string());
            if rng.next_usize(2) == 0 {
                out.push_str("   ");
            }
            out.push_str(eol);
        }

        // Perturb indentation with random tab/space mix.
        let indent = random_indent(&mut rng);
        let perturbed_code = perturb_code_spacing(trimmed, &mut rng);

        out.push_str(&indent);
        out.push_str(&perturbed_code);

        // Safely append an inline `// note` comment only on statement/block boundary lines
        // (ending with `;`, `{`, or `}`) so multi-line pipe expressions remain intact.
        let safe_for_inline_comment =
            trimmed.ends_with(';') || trimmed.ends_with('{') || trimmed.ends_with('}');
        if safe_for_inline_comment && rng.next_usize(4) == 0 {
            let tag = rng.next_u64() % 10_000;
            let gap = match rng.next_usize(3) {
                0 => " ",
                1 => "   ",
                _ => "\t ",
            };
            out.push_str(gap);
            out.push_str("// note ");
            out.push_str(&tag.to_string());
        }

        // Append trailing horizontal whitespace.
        let trailing_ws = rng.next_usize(4);
        for _ in 0..trailing_ws {
            if rng.next_usize(2) == 0 {
                out.push(' ');
            } else {
                out.push('\t');
            }
        }
        out.push_str(eol);

        // Occasionally insert extra blank lines after closing braces or semicolons.
        if (trimmed == "}" || trimmed.ends_with(';'))
            && line_idx + 1 < lines.len()
            && rng.next_usize(5) == 0
        {
            let blanks = 1 + rng.next_usize(3);
            for _ in 0..blanks {
                if rng.next_usize(2) == 0 {
                    out.push_str("  ");
                }
                out.push_str(eol);
            }
        }
    }

    // Optional trailing blank lines (formatter strips these).
    let trailing_blanks = rng.next_usize(3);
    for _ in 0..trailing_blanks {
        out.push_str(" \t\n");
    }

    out
}

/// Generates a deterministic non-canonical indentation prefix mixing tabs and spaces.
fn random_indent(rng: &mut SplitMix64) -> String {
    let kind = rng.next_usize(5);
    match kind {
        0 => String::new(),
        1 => " ".repeat(1 + rng.next_usize(7)),
        2 => "\t".repeat(1 + rng.next_usize(3)),
        3 => format!(
            "{}{}",
            "\t".repeat(1 + rng.next_usize(2)),
            " ".repeat(1 + rng.next_usize(5))
        ),
        _ => format!("{}{}", " ".repeat(1 + rng.next_usize(4)), "\t"),
    }
}

/// Perturbs horizontal spacing around operators and tokens on a single trimmed code line
/// while leaving string literals and char literals byte-for-byte untouched.
fn perturb_code_spacing(code: &str, rng: &mut SplitMix64) -> String {
    let chars: Vec<char> = code.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(code.len() + 16);
    let mut i = 0;

    while i < len {
        let ch = chars[i];

        // Preserve string literals verbatim.
        if ch == '"' {
            out.push(ch);
            i += 1;
            while i < len {
                let sc = chars[i];
                out.push(sc);
                if sc == '\\' && i + 1 < len {
                    i += 1;
                    out.push(chars[i]);
                    i += 1;
                    continue;
                }
                i += 1;
                if sc == '"' {
                    break;
                }
            }
            continue;
        }

        // Preserve char literals verbatim.
        if ch == '\'' {
            if i + 2 < len && chars[i + 1] != '\\' && chars[i + 1] != '\'' && chars[i + 2] == '\'' {
                out.push(chars[i]);
                out.push(chars[i + 1]);
                out.push(chars[i + 2]);
                i += 3;
                continue;
            }
            if i + 3 < len && chars[i + 1] == '\\' && chars[i + 3] == '\'' {
                out.push(chars[i]);
                out.push(chars[i + 1]);
                out.push(chars[i + 2]);
                out.push(chars[i + 3]);
                i += 4;
                continue;
            }
        }

        // Tighten `" <op> "` to `<op>` for 2-char spaced operators normalized by `formatter.rs`.
        if ch == ' ' && i + 3 < len && chars[i + 3] == ' ' {
            let op = (chars[i + 1], chars[i + 2]);
            let is_two_char_op = matches!(
                op,
                ('=', '=')
                    | ('!', '=')
                    | ('<', '=')
                    | ('>', '=')
                    | ('-', '>')
                    | ('|', '>')
                    | ('=', '>')
            );
            if is_two_char_op && rng.next_usize(2) == 0 {
                out.push(op.0);
                out.push(op.1);
                i += 4;
                continue;
            }
        }

        // Tighten `": "` (single colon, not `::`) to `":"` so formatter restores `": "`.
        if ch == ':'
            && (i == 0 || chars[i - 1] != ':')
            && i + 1 < len
            && chars[i + 1] == ' '
            && rng.next_usize(2) == 0
        {
            out.push(':');
            i += 2;
            continue;
        }

        // Expand horizontal space into mixed spaces/tabs.
        if ch == ' ' {
            match rng.next_usize(4) {
                0 => out.push(' '),
                1 => out.push_str("  "),
                2 => out.push_str(" \t "),
                _ => out.push_str("   "),
            }
            i += 1;
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
}

/// Returns the `perm % 6`-th deterministic permutation of
/// `[spec_must, spec_forbid, spec_conserves]`.
fn permute_specs<'a>(
    spec_must: &'a str,
    spec_forbid: &'a str,
    spec_conserves: &'a str,
    perm: usize,
) -> [&'a str; 3] {
    match perm % 6 {
        0 => [spec_must, spec_forbid, spec_conserves],
        1 => [spec_must, spec_conserves, spec_forbid],
        2 => [spec_forbid, spec_must, spec_conserves],
        3 => [spec_forbid, spec_conserves, spec_must],
        4 => [spec_conserves, spec_must, spec_forbid],
        _ => [spec_conserves, spec_forbid, spec_must],
    }
}

/// Generates `count` deterministic valid `.gift` programs exercising extended operators and `spec forbid`:
///
///   `/?`, `%?`, `&&`, `||`, and `!expr`
///
///   `design` blocks with `spec must`, `spec forbid`, `spec conserves` across all 6 orderings
///
///   Compound `when a > 0 && a <= s` and De Morgan `when !(a <= 0 || a > s)` guards
fn generate_new_ops_and_spec_forbid_corpus(base_seed: u64, count: usize) -> Vec<GeneratedGiftCase> {
    let mut rng = SplitMix64::new(base_seed ^ 0x6970_A1B2_C3D4_E5F6);
    let mut cases = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);

        let case = match idx % 4 {
            0 => {
                // Pure expressions with `/?`, `%?`, `&&`, `||`, and `!expr`.
                let a = case_rng.range_i128(20, 500);
                let b = case_rng.range_i128(2, 19);
                let c = case_rng.range_i128(1, 30);

                let q = a / b;
                let r = a % b;
                let low_q = q < c;
                let in_band = !low_q && r < b;
                let fallback = r == 0 || !(a <= b);
                let expected = if in_band && fallback {
                    q + r
                } else if !low_q || fallback {
                    q * 2 + r
                } else {
                    r + c
                };

                let source = format!(
                    "fn eval_ops_{idx}(a: Int, b: Int, c: Int) -> Int {{\n\
                     \x20   let q = a /? b;\n\
                     \x20   let r = a %? b;\n\
                     \x20   let low_q = q < c;\n\
                     \x20   let in_band = !low_q && r < b;\n\
                     \x20   let fallback = r == 0 || !(a <= b);\n\
                     \x20   if in_band && fallback {{\n\
                     \x20       q +? r\n\
                     \x20   }} else if !low_q || fallback {{\n\
                     \x20       q *? 2 +? r\n\
                     \x20   }} else {{\n\
                     \x20       r +? c\n\
                     \x20   }}\n\
                     }}\n\n\
                     fn main() -> Int {{\n\
                     \x20   eval_ops_{idx}({a}, {b}, {c})\n\
                     }}\n"
                );

                GeneratedGiftCase {
                    seed: case_seed,
                    kind: FuzzCaseKind::ValidArithBranch,
                    expect_valid: true,
                    source,
                    expected_entry: "main".to_string(),
                    expected_int_result: Some(expected),
                }
            }
            1 => {
                // `design` block with compound `when amt > 0 && amt <= s`, all 3 spec kinds,
                // and `/?`, `%?`, `&&`, `!` in `main`.
                let hot_init = case_rng.range_i128(50, 800);
                let cold_init = case_rng.range_i128(10, 400);
                let divisor = case_rng.range_i128(2, 15);
                let [s0, s1, s2] = permute_specs(
                    "spec must hot >= 0 && cold >= 0;",
                    "spec forbid hot < 0 || cold < 0;",
                    "spec conserves hot + cold;",
                    idx / 4,
                );

                let total = hot_init + cold_init;
                let share = total / divisor;
                let rem = total % divisor;
                let balanced = share > 0 && !(rem < 0);
                let expected = if balanced { share + rem } else { total };

                let source = format!(
                    "module app.m69_vault_{idx};\n\n\
                     design Vault{idx} {{\n\
                     \x20   state hot: Int = {hot_init};\n\
                     \x20   state cold: Int = {cold_init};\n\
                     \x20   on Move(amt: Int) when amt > 0 && amt <= hot {{\n\
                     \x20       hot = hot -? amt;\n\
                     \x20       cold = cold +? amt;\n\
                     \x20   }}\n\
                     \x20   on Rebalance(amt: Int) when amt > 0 && amt <= cold {{\n\
                     \x20       cold = cold -? amt;\n\
                     \x20       hot = hot +? amt;\n\
                     \x20   }}\n\
                     \x20   {s0}\n\
                     \x20   {s1}\n\
                     \x20   {s2}\n\
                     }}\n\n\
                     fn main() -> Int {{\n\
                     \x20   let total = {hot_init} +? {cold_init};\n\
                     \x20   let buckets = {divisor};\n\
                     \x20   let share = total /? buckets;\n\
                     \x20   let rem = total %? buckets;\n\
                     \x20   let balanced = share > 0 && !(rem < 0);\n\
                     \x20   if balanced {{\n\
                     \x20       share +? rem\n\
                     \x20   }} else {{\n\
                     \x20       total\n\
                     \x20   }}\n\
                     }}\n"
                );

                GeneratedGiftCase {
                    seed: case_seed,
                    kind: FuzzCaseKind::ValidDesignVault,
                    expect_valid: true,
                    source,
                    expected_entry: "main".to_string(),
                    expected_int_result: Some(expected),
                }
            }
            2 => {
                // `design` block with De Morgan `when !(amt <= 0 || amt > buyer)` guard,
                // all 3 spec kinds, and helper function using `/?`, `%?`, `&&`, `||`, `!`.
                let buyer_init = case_rng.range_i128(100, 900);
                let seller_init = case_rng.range_i128(0, 300);
                let gross = case_rng.range_i128(40, 600);
                let fee_div = case_rng.range_i128(3, 17);
                let [s0, s1, s2] = permute_specs(
                    "spec must buyer >= 0;",
                    "spec forbid seller < 0;",
                    "spec conserves buyer + seller;",
                    (idx / 4) + 2,
                );

                let fee = gross / fee_div;
                let dust = gross % fee_div;
                let valid = !(fee < 0) && (dust >= 0 || fee > 0);
                let expected = if valid { gross - fee + dust } else { 0 };

                let source = format!(
                    "module app.m69_escrow_{idx};\n\n\
                     design Escrow{idx} {{\n\
                     \x20   state buyer: Int = {buyer_init};\n\
                     \x20   state seller: Int = {seller_init};\n\
                     \x20   on Pay(amt: Int) when !(amt <= 0 || amt > buyer) {{\n\
                     \x20       buyer = buyer -? amt;\n\
                     \x20       seller = seller +? amt;\n\
                     \x20   }}\n\
                     \x20   {s0}\n\
                     \x20   {s1}\n\
                     \x20   {s2}\n\
                     }}\n\n\
                     fn settle_{idx}(gross: Int, fee_div: Int) -> Int {{\n\
                     \x20   let fee = gross /? fee_div;\n\
                     \x20   let dust = gross %? fee_div;\n\
                     \x20   let valid = !(fee < 0) && (dust >= 0 || fee > 0);\n\
                     \x20   if valid {{\n\
                     \x20       gross -? fee +? dust\n\
                     \x20   }} else {{\n\
                     \x20       0\n\
                     \x20   }}\n\
                     }}\n\n\
                     fn main() -> Int {{\n\
                     \x20   settle_{idx}({gross}, {fee_div})\n\
                     }}\n"
                );

                GeneratedGiftCase {
                    seed: case_seed,
                    kind: FuzzCaseKind::ValidDesignVault,
                    expect_valid: true,
                    source,
                    expected_entry: "main".to_string(),
                    expected_int_result: Some(expected),
                }
            }
            _ => {
                // `design` block with compound `when` + all 3 spec kinds paired with
                // bounded `for` loop exercising `/?`, `%?`, `&&`, `||`, and `!expr`.
                let pool_init = case_rng.range_i128(80, 700);
                let reserve_init = case_rng.range_i128(20, 300);
                let base = case_rng.range_i128(15, 250);
                let step_div = case_rng.range_i128(2, 13);
                let [s0, s1, s2] = permute_specs(
                    "spec must pool >= 0 && reserve >= 0;",
                    "spec forbid pool < 0 || reserve < 0;",
                    "spec conserves pool + reserve;",
                    (idx / 4) + 4,
                );

                let mut expected = 0i128;
                for i in 1..6i128 {
                    let num = base + i * 7;
                    let q = num / step_div;
                    let r = num % step_div;
                    let keep = (r != 0 && q > 0) || !(i < 3);
                    let delta = if keep { q + r } else { r };
                    expected += delta;
                }

                let source = format!(
                    "module app.m69_ledger_{idx};\n\n\
                     design Ledger{idx} {{\n\
                     \x20   state pool: Int = {pool_init};\n\
                     \x20   state reserve: Int = {reserve_init};\n\
                     \x20   on Allocate(amt: Int) when amt > 0 && amt <= pool {{\n\
                     \x20       pool = pool -? amt;\n\
                     \x20       reserve = reserve +? amt;\n\
                     \x20   }}\n\
                     \x20   {s0}\n\
                     \x20   {s1}\n\
                     \x20   {s2}\n\
                     }}\n\n\
                     fn fold_mod_{idx}(base: Int, step_div: Int) -> Int {{\n\
                     \x20   var acc: Int = 0;\n\
                     \x20   for i in 1..6 {{\n\
                     \x20       let num = base +? i *? 7;\n\
                     \x20       let q = num /? step_div;\n\
                     \x20       let r = num %? step_div;\n\
                     \x20       let keep = (r != 0 && q > 0) || !(i < 3);\n\
                     \x20       let delta = if keep {{\n\
                     \x20           q +? r\n\
                     \x20       }} else {{\n\
                     \x20           r\n\
                     \x20       }};\n\
                     \x20       acc = acc +? delta;\n\
                     \x20   }}\n\
                     \x20   return acc;\n\
                     }}\n\n\
                     fn main() -> Int {{\n\
                     \x20   fold_mod_{idx}({base}, {step_div})\n\
                     }}\n"
                );

                GeneratedGiftCase {
                    seed: case_seed,
                    kind: FuzzCaseKind::ValidLoopVarSum,
                    expect_valid: true,
                    source,
                    expected_entry: "main".to_string(),
                    expected_int_result: Some(expected),
                }
            }
        };

        cases.push(case);
    }

    cases
}

/// Extracts canonical `spec ...;` statements (stripping optional trailing comments).
fn extract_canonical_spec_lines(src: &str) -> Vec<String> {
    src.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with("spec ") {
                let code_only = trimmed.split(" //").next().unwrap_or(trimmed).trim_end();
                Some(code_only.to_string())
            } else {
                None
            }
        })
        .collect()
}

/// Verifies that every `spec` clause (`spec must`, `spec forbid`, `spec conserves`)
/// in `formatted` has canonical 4-space indentation inside its `design` block and
/// preserves exact deterministic ordering and operator spacing relative to `original_canonical`.
fn verify_canonical_spec_formatting(
    original_canonical: &str,
    formatted: &str,
) -> Result<(), String> {
    let expected_specs = extract_canonical_spec_lines(original_canonical);
    let mut actual_specs = Vec::new();

    for line in formatted.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("spec ") {
            if !line.starts_with("    spec ") {
                return Err(format!(
                    "non-canonical spec indentation in formatted design block: `{line}`"
                ));
            }
            let code_only = line
                .split(" //")
                .next()
                .unwrap_or(line)
                .trim_start()
                .trim_end();
            actual_specs.push(code_only.to_string());
        }
    }

    if actual_specs != expected_specs {
        return Err(format!(
            "canonical spec ordering/formatting mismatch: expected {expected_specs:?}, got {actual_specs:?}"
        ));
    }

    Ok(())
}

/// Collects exactly `count` valid `.gift` programs drawn deterministically from
/// `generate_combinatorial_corpus`, `generate_ergonomic_combinatorial_corpus`,
/// and the extended-operator & `spec forbid` corpus.
fn collect_valid_corpus(base_seed: u64, count: usize) -> Vec<GeneratedGiftCase> {
    if count == 0 {
        return Vec::new();
    }

    let m69_target = count / 3;
    let remaining = count - m69_target;
    let core_target = remaining.div_ceil(2);
    let ergonomic_target = remaining - core_target;

    // `generate_combinatorial_corpus` yields 4 valid cases per 10 generated cases.
    let core_request = core_target.saturating_mul(3).saturating_add(10);
    let core_valid: Vec<GeneratedGiftCase> = generate_combinatorial_corpus(base_seed, core_request)
        .into_iter()
        .filter(|c| c.expect_valid)
        .take(core_target)
        .collect();

    // `generate_ergonomic_combinatorial_corpus` yields 4 valid cases per 6 generated cases.
    let ergo_request = ergonomic_target.saturating_mul(2).saturating_add(6);
    let ergo_valid: Vec<GeneratedGiftCase> =
        generate_ergonomic_combinatorial_corpus(base_seed ^ 0xE260_F02A_55AA_11CC, ergo_request)
            .into_iter()
            .filter(|c| c.expect_valid)
            .take(ergonomic_target)
            .collect();

    let m69_valid =
        generate_new_ops_and_spec_forbid_corpus(base_seed ^ 0x6970_C0DE_1122_3344, m69_target);

    let mut combined = Vec::with_capacity(count);
    let max_len = core_valid.len().max(ergo_valid.len()).max(m69_valid.len());
    for i in 0..max_len {
        if let Some(c) = core_valid.get(i) {
            combined.push(c.clone());
        }
        if let Some(e) = ergo_valid.get(i) {
            combined.push(e.clone());
        }
        if let Some(m) = m69_valid.get(i) {
            combined.push(m.clone());
        }
    }
    combined.truncate(count);
    combined
}

/// Per-case verification outcome across all four formatter/semantic invariants.
struct SingleCaseOutcome {
    idempotent_ok: bool,
    rust0_byte_identical_ok: bool,
    vm_semantic_identical_ok: bool,
    failure: Option<String>,
}

fn verify_single_perturbed_case(
    idx: usize,
    case: &GeneratedGiftCase,
    perturb_seed: u64,
) -> SingleCaseOutcome {
    let cfg = FormatConfig::default();
    let perturbed_src = perturb_gift_source(&case.source, perturb_seed);
    let file_name = format!("fmt_case_{idx}_{:016x}.gift", case.seed);
    let crate_name = format!("fmt_a_{idx}");

    // 1. Idempotence Law: format(format(x)) == format(x) and check_formatted(fmt1) == true.
    let fmt1_out = match format_gift_source(&perturbed_src, &cfg) {
        Ok(out) => out,
        Err(err) => {
            return SingleCaseOutcome {
                idempotent_ok: false,
                rust0_byte_identical_ok: false,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): format pass 1 failed: {err}",
                    case.seed
                )),
            };
        }
    };
    let fmt1 = fmt1_out.formatted;

    let fmt2_out = match format_gift_source(&fmt1, &cfg) {
        Ok(out) => out,
        Err(err) => {
            return SingleCaseOutcome {
                idempotent_ok: false,
                rust0_byte_identical_ok: false,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): format pass 2 failed: {err}",
                    case.seed
                )),
            };
        }
    };
    let fmt2 = fmt2_out.formatted;

    let is_already_formatted = match check_formatted(&fmt1) {
        Ok(ok) => ok,
        Err(err) => {
            return SingleCaseOutcome {
                idempotent_ok: false,
                rust0_byte_identical_ok: false,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): check_formatted failed: {err}",
                    case.seed
                )),
            };
        }
    };

    if fmt1 != fmt2 || fmt2_out.changed || !is_already_formatted {
        return SingleCaseOutcome {
            idempotent_ok: false,
            rust0_byte_identical_ok: false,
            vm_semantic_identical_ok: false,
            failure: Some(format!(
                "case #{idx} (seed=0x{:016x}): idempotence violated (changed={}, check_formatted={})",
                case.seed, fmt2_out.changed, is_already_formatted
            )),
        };
    }

    // 2. Stage 1-5 Check Equivalence: identical `wall2_designs_verified`.
    let chk_orig = match spine_check_source(&file_name, &perturbed_src) {
        Ok(rep) => rep,
        Err(diags) => {
            let msg: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return SingleCaseOutcome {
                idempotent_ok: true,
                rust0_byte_identical_ok: false,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): perturbed spine_check_source failed: {}",
                    case.seed,
                    msg.join("; ")
                )),
            };
        }
    };
    let chk_fmt = match spine_check_source(&file_name, &fmt1) {
        Ok(rep) => rep,
        Err(diags) => {
            let msg: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return SingleCaseOutcome {
                idempotent_ok: true,
                rust0_byte_identical_ok: false,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): formatted spine_check_source failed: {}",
                    case.seed,
                    msg.join("; ")
                )),
            };
        }
    };
    if chk_orig.wall2_designs_verified != chk_fmt.wall2_designs_verified {
        return SingleCaseOutcome {
            idempotent_ok: true,
            rust0_byte_identical_ok: false,
            vm_semantic_identical_ok: false,
            failure: Some(format!(
                "case #{idx} (seed=0x{:016x}): wall2_designs_verified mismatch (perturbed={}, formatted={})",
                case.seed, chk_orig.wall2_designs_verified, chk_fmt.wall2_designs_verified
            )),
        };
    }

    // 3. Stage 6A Rust-0 Byte-Identical Equivalence.
    let built_orig = match spine_build_source(&crate_name, &file_name, &perturbed_src) {
        Ok(b) => b,
        Err(diags) => {
            let msg: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return SingleCaseOutcome {
                idempotent_ok: true,
                rust0_byte_identical_ok: false,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): perturbed spine_build_source failed: {}",
                    case.seed,
                    msg.join("; ")
                )),
            };
        }
    };
    let built_fmt = match spine_build_source(&crate_name, &file_name, &fmt1) {
        Ok(b) => b,
        Err(diags) => {
            let msg: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return SingleCaseOutcome {
                idempotent_ok: true,
                rust0_byte_identical_ok: false,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): formatted spine_build_source failed: {}",
                    case.seed,
                    msg.join("; ")
                )),
            };
        }
    };
    let rust0_ok = built_orig.rust_artifact.lib_rs == built_fmt.rust_artifact.lib_rs;

    // 4. Stage 6B `gift-vm` Execution Equivalence.
    let vm_orig = match spine_run_source(&file_name, &perturbed_src, &case.expected_entry) {
        Ok(v) => v,
        Err(diags) => {
            let msg: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return SingleCaseOutcome {
                idempotent_ok: true,
                rust0_byte_identical_ok: rust0_ok,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): perturbed spine_run_source failed: {}",
                    case.seed,
                    msg.join("; ")
                )),
            };
        }
    };
    let vm_fmt = match spine_run_source(&file_name, &fmt1, &case.expected_entry) {
        Ok(v) => v,
        Err(diags) => {
            let msg: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return SingleCaseOutcome {
                idempotent_ok: true,
                rust0_byte_identical_ok: rust0_ok,
                vm_semantic_identical_ok: false,
                failure: Some(format!(
                    "case #{idx} (seed=0x{:016x}): formatted spine_run_source failed: {}",
                    case.seed,
                    msg.join("; ")
                )),
            };
        }
    };

    let oracle_ok = match case.expected_int_result {
        Some(expected) => vm_fmt.value == VmVal::Int(expected),
        None => true,
    };
    let vm_ok = vm_orig.value == vm_fmt.value && oracle_ok;

    let failure = if !rust0_ok {
        Some(format!(
            "case #{idx} (seed=0x{:016x}): Rust-0 lib_rs diverged between perturbed and formatted source",
            case.seed
        ))
    } else if !vm_ok {
        Some(format!(
            "case #{idx} (seed=0x{:016x}): VM result diverged (perturbed={:?}, formatted={:?}, expected={:?})",
            case.seed, vm_orig.value, vm_fmt.value, case.expected_int_result
        ))
    } else {
        None
    };

    SingleCaseOutcome {
        idempotent_ok: true,
        rust0_byte_identical_ok: rust0_ok,
        vm_semantic_identical_ok: vm_ok,
        failure,
    }
}

/// Runs the canonical formatter idempotence and full-spine semantic preservation fuzzer
/// over `count` deterministically generated and perturbed valid `.gift` programs.
pub fn run_fmt_idempotence_and_semantic_fuzzer(
    base_seed: u64,
    count: usize,
) -> FmtIdempotenceFuzzReport {
    let corpus = collect_valid_corpus(base_seed, count);
    let mut perturb_rng = SplitMix64::new(base_seed ^ 0xA5A5_5A5A_1357_2468);

    let mut report = FmtIdempotenceFuzzReport {
        total_cases: corpus.len(),
        idempotent_passes: 0,
        rust0_byte_identical_passes: 0,
        vm_semantic_identical_passes: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let perturb_seed = perturb_rng.next_u64();
        let caught = catch_unwind(AssertUnwindSafe(|| {
            verify_single_perturbed_case(idx, case, perturb_seed)
        }));

        match caught {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, kind={:?}): panic caught during fmt/spine verification",
                    case.seed, case.kind
                ));
            }
            Ok(outcome) => {
                if outcome.idempotent_ok {
                    report.idempotent_passes += 1;
                }
                if outcome.rust0_byte_identical_ok {
                    report.rust0_byte_identical_passes += 1;
                }
                if outcome.vm_semantic_identical_ok {
                    report.vm_semantic_identical_passes += 1;
                }
                if let Some(reason) = outcome.failure {
                    report.failures.push(reason);
                }
            }
        }
    }

    report
}

/// Verifies canonical formatter idempotence (`fmt(fmt(P)) == fmt(P)`), deterministic
/// canonical `spec` ordering/indentation inside `design` blocks, Stage 1-5 Wall 2
/// equivalence, Stage 6A Rust-0 byte-identical output, and Stage 6B `gift-vm` bit-exact
/// parity across `count` deterministically generated programs covering `/?`, `%?`,
/// `&&`, `||`, `!expr`, `spec must`, `spec forbid`, `spec conserves`, and compound `when`
/// guards.
pub fn verify_new_ops_and_spec_forbid_fmt_idempotence(
    seed: u64,
    count: usize,
) -> Result<usize, String> {
    let corpus = generate_new_ops_and_spec_forbid_corpus(seed, count);
    let mut perturb_rng = SplitMix64::new(seed ^ 0x6970_F02A_CAFE_BABE);
    let cfg = FormatConfig::default();

    for (idx, case) in corpus.iter().enumerate() {
        let perturb_seed = perturb_rng.next_u64();
        let caught = catch_unwind(AssertUnwindSafe(|| {
            let outcome = verify_single_perturbed_case(idx, case, perturb_seed);
            if let Some(reason) = outcome.failure {
                return Err(reason);
            }
            if !outcome.idempotent_ok
                || !outcome.rust0_byte_identical_ok
                || !outcome.vm_semantic_identical_ok
            {
                return Err(format!(
                    "m69/m70 case #{idx} (seed=0x{:016x}): incomplete invariant pass (idem={}, rust0={}, vm={})",
                    case.seed,
                    outcome.idempotent_ok,
                    outcome.rust0_byte_identical_ok,
                    outcome.vm_semantic_identical_ok
                ));
            }

            // Re-verify deterministic formatting and canonical `spec` ordering/indentation.
            let perturbed = perturb_gift_source(&case.source, perturb_seed);
            let fmt_a = format_gift_source(&perturbed, &cfg)
                .map_err(|err| format!("m69/m70 case #{idx}: format A failed: {err}"))?
                .formatted;
            let fmt_b = format_gift_source(&perturbed, &cfg)
                .map_err(|err| format!("m69/m70 case #{idx}: format B failed: {err}"))?
                .formatted;
            if fmt_a != fmt_b {
                return Err(format!(
                    "m69/m70 case #{idx} (seed=0x{:016x}): non-deterministic formatter output",
                    case.seed
                ));
            }
            verify_canonical_spec_formatting(&case.source, &fmt_a)?;

            if case.source.contains("design ") {
                let file_name = format!("fmt_m69_{idx}_{:016x}.gift", case.seed);
                let chk = spine_check_source(&file_name, &fmt_a).map_err(|diags| {
                    let msg: Vec<String> = diags
                        .iter()
                        .map(|d| format!("[{}] {}", d.code, d.message))
                        .collect();
                    format!(
                        "m69/m70 case #{idx} (seed=0x{:016x}): Wall 2 check failed: {}",
                        case.seed,
                        msg.join("; ")
                    )
                })?;
                if chk.wall2_designs_verified < 1 {
                    return Err(format!(
                        "m69/m70 case #{idx} (seed=0x{:016x}): expected wall2_designs_verified >= 1, got {}",
                        case.seed, chk.wall2_designs_verified
                    ));
                }
            }

            Ok(())
        }));

        match caught {
            Err(_) => {
                return Err(format!(
                    "m69/m70 case #{idx} (seed=0x{:016x}): panic caught during verification",
                    case.seed
                ));
            }
            Ok(Err(err)) => return Err(err),
            Ok(Ok(())) => {}
        }
    }

    Ok(corpus.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fmt_idempotence_and_semantic_fuzzer_300_cases() {
        let report = run_fmt_idempotence_and_semantic_fuzzer(0xF02A_2026_0000_0300, 300);
        assert_eq!(report.total_cases, 300);
        assert_eq!(report.idempotent_passes, 300);
        assert_eq!(report.rust0_byte_identical_passes, 300);
        assert_eq!(report.vm_semantic_identical_passes, 300);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "expected zero failures across 300 perturbed cases, got: {:?}",
            report.failures
        );
    }

    #[test]
    fn test_new_ops_and_spec_forbid_fmt_idempotence_60_cases() {
        let zero = verify_new_ops_and_spec_forbid_fmt_idempotence(0x0069_0070_0000_0000, 0)
            .expect("zero-case boundary must pass");
        assert_eq!(zero, 0);

        let verified = verify_new_ops_and_spec_forbid_fmt_idempotence(0x0069_0070_F02A_0060, 60)
            .expect("60 M69/M70 new-ops & spec forbid fmt idempotence cases must pass");
        assert_eq!(verified, 60);
    }

    #[test]
    fn test_canonical_spec_ordering_and_new_ops_all_six_permutations() {
        let cfg = FormatConfig::default();

        for perm in 0..6usize {
            let [s0, s1, s2] = permute_specs(
                "spec must hot >= 0 && cold >= 0;",
                "spec forbid hot < 0 || cold < 0;",
                "spec conserves hot + cold;",
                perm,
            );

            let canonical = format!(
                "module app.spec_order_{perm};\n\n\
                 design Treasury{perm} {{\n\
                 \x20   state hot: Int = 400;\n\
                 \x20   state cold: Int = 150;\n\
                 \x20   on Transfer(amt: Int) when amt > 0 && amt <= hot {{\n\
                 \x20       hot = hot -? amt;\n\
                 \x20       cold = cold +? amt;\n\
                 \x20   }}\n\
                 \x20   {s0}\n\
                 \x20   {s1}\n\
                 \x20   {s2}\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   let q = 550 /? 7;\n\
                 \x20   let r = 550 %? 7;\n\
                 \x20   let ok = (q > 0 && r >= 0) || !(q == 0);\n\
                 \x20   if ok && !(r < 0) {{\n\
                 \x20       q +? r\n\
                 \x20   }} else {{\n\
                 \x20       0\n\
                 \x20   }}\n\
                 }}\n"
            );

            let perturbed = perturb_gift_source(&canonical, 0x5EC0_0000_0000_0000 ^ (perm as u64));
            let fmt1 = format_gift_source(&perturbed, &cfg)
                .expect("pass 1 must succeed")
                .formatted;
            let fmt2 = format_gift_source(&fmt1, &cfg)
                .expect("pass 2 must succeed")
                .formatted;
            assert_eq!(fmt1, fmt2);
            assert_eq!(check_formatted(&fmt1), Ok(true));
            verify_canonical_spec_formatting(&canonical, &fmt1)
                .expect("canonical spec ordering and indentation must match");

            let file_name = format!("spec_order_{perm}.gift");
            let crate_name = format!("spec_order_a_{perm}");
            let chk_orig =
                spine_check_source(&file_name, &perturbed).expect("perturbed check must pass");
            let chk_fmt = spine_check_source(&file_name, &fmt1).expect("formatted check must pass");
            assert_eq!(chk_orig.wall2_designs_verified, 1);
            assert_eq!(chk_fmt.wall2_designs_verified, 1);

            let built_orig = spine_build_source(&crate_name, &file_name, &perturbed)
                .expect("perturbed build must pass");
            let built_fmt = spine_build_source(&crate_name, &file_name, &fmt1)
                .expect("formatted build must pass");
            assert_eq!(
                built_orig.rust_artifact.lib_rs,
                built_fmt.rust_artifact.lib_rs
            );

            let vm_orig =
                spine_run_source(&file_name, &perturbed, "main").expect("perturbed vm must pass");
            let vm_fmt =
                spine_run_source(&file_name, &fmt1, "main").expect("formatted vm must pass");
            assert_eq!(vm_orig.value, VmVal::Int(82));
            assert_eq!(vm_orig.value, vm_fmt.value);
        }
    }

    #[test]
    fn test_perturbation_is_deterministic_and_normalizes_cleanly() {
        let canonical = "\
fn add_scaled(a: Int, b: Int) -> Int {
    let sum = a +? b;
    sum *? 3
}

fn main() -> Int {
    add_scaled(10, 4)
}
";
        let p1 = perturb_gift_source(canonical, 0x1234_5678_9ABC_DEF0);
        let p2 = perturb_gift_source(canonical, 0x1234_5678_9ABC_DEF0);
        assert_eq!(p1, p2, "perturbation must be strictly deterministic");
        assert_ne!(p1, canonical, "perturbation should alter raw formatting");

        let cfg = FormatConfig::default();
        let fmt1 = format_gift_source(&p1, &cfg).expect("pass 1 must succeed");
        let fmt2 = format_gift_source(&fmt1.formatted, &cfg).expect("pass 2 must succeed");
        assert_eq!(fmt1.formatted, fmt2.formatted);
        assert!(!fmt2.changed);
        assert_eq!(check_formatted(&fmt1.formatted), Ok(true));
    }

    #[test]
    fn test_design_vault_perturbation_preserves_wall2_rust0_and_vm() {
        let src = "\
module app.vault_fmt;

design Vault {
    state hot: Int = 500;
    state cold: Int = 250;
    on Move(amt: Int) when hot >= amt {
        hot = hot -? amt;
        cold = cold +? amt;
    }
    spec conserves hot + cold;
}

fn main() -> Int {
    let total = 500 +? 250;
    total
}
";
        let perturbed = perturb_gift_source(src, 0xDEAD_BEEF_CAFE_0001);
        let cfg = FormatConfig::default();
        let fmt1 = format_gift_source(&perturbed, &cfg)
            .expect("format pass 1 must succeed")
            .formatted;
        let fmt2 = format_gift_source(&fmt1, &cfg)
            .expect("format pass 2 must succeed")
            .formatted;
        assert_eq!(fmt1, fmt2);
        assert_eq!(check_formatted(&fmt1), Ok(true));

        let chk_orig =
            spine_check_source("vault.gift", &perturbed).expect("perturbed check must pass");
        let chk_fmt = spine_check_source("vault.gift", &fmt1).expect("formatted check must pass");
        assert_eq!(chk_orig.wall2_designs_verified, 1);
        assert_eq!(
            chk_orig.wall2_designs_verified,
            chk_fmt.wall2_designs_verified
        );

        let built_orig = spine_build_source("fmt_a", "vault.gift", &perturbed)
            .expect("perturbed build must pass");
        let built_fmt =
            spine_build_source("fmt_a", "vault.gift", &fmt1).expect("formatted build must pass");
        assert_eq!(
            built_orig.rust_artifact.lib_rs,
            built_fmt.rust_artifact.lib_rs
        );

        let vm_orig =
            spine_run_source("vault.gift", &perturbed, "main").expect("perturbed vm must pass");
        let vm_fmt = spine_run_source("vault.gift", &fmt1, "main").expect("formatted vm must pass");
        assert_eq!(vm_orig.value, VmVal::Int(750));
        assert_eq!(vm_orig.value, vm_fmt.value);
    }

    #[test]
    fn test_ergonomic_surface_syntax_perturbation_preserves_semantics() {
        let src = "\
type Tier = Gold | Silver | Bronze;
type Acct = { bal: Int, tier: Tier };

fn bonus(t: Tier) -> Int {
    match t {
        .Gold | .Silver => 20,
        .Bronze => 5,
    }
}

fn bump(a: Acct, delta: Int) -> Acct {
    Acct { ..a, bal: a.bal +? delta }
}

fn main() -> Int {
    let base = Acct { bal: 100, tier: .Gold };
    let upd = base |> bump(25);
    let extra = bonus(upd.tier);
    let bal_now = upd.bal;
    let score = bal_now |> |x| x +? extra;
    score
}
";
        let perturbed = perturb_gift_source(src, 0xFACE_B00C_0042_9999);
        let cfg = FormatConfig::default();
        let fmt1 = format_gift_source(&perturbed, &cfg)
            .expect("format pass 1 must succeed")
            .formatted;
        let fmt2 = format_gift_source(&fmt1, &cfg)
            .expect("format pass 2 must succeed")
            .formatted;
        assert_eq!(fmt1, fmt2);
        assert_eq!(check_formatted(&fmt1), Ok(true));

        let chk_orig =
            spine_check_source("ergo.gift", &perturbed).expect("perturbed check must pass");
        let chk_fmt = spine_check_source("ergo.gift", &fmt1).expect("formatted check must pass");
        assert_eq!(
            chk_orig.wall2_designs_verified,
            chk_fmt.wall2_designs_verified
        );

        let built_orig = spine_build_source("fmt_a", "ergo.gift", &perturbed)
            .expect("perturbed build must pass");
        let built_fmt =
            spine_build_source("fmt_a", "ergo.gift", &fmt1).expect("formatted build must pass");
        assert_eq!(
            built_orig.rust_artifact.lib_rs,
            built_fmt.rust_artifact.lib_rs
        );

        let vm_orig =
            spine_run_source("ergo.gift", &perturbed, "main").expect("perturbed vm must pass");
        let vm_fmt = spine_run_source("ergo.gift", &fmt1, "main").expect("formatted vm must pass");
        assert_eq!(vm_orig.value, VmVal::Int(145));
        assert_eq!(vm_orig.value, vm_fmt.value);
    }

    #[test]
    fn test_fuzzer_determinism_and_zero_case_boundary() {
        let empty = run_fmt_idempotence_and_semantic_fuzzer(0x9999, 0);
        assert_eq!(empty.total_cases, 0);
        assert_eq!(empty.idempotent_passes, 0);
        assert_eq!(empty.rust0_byte_identical_passes, 0);
        assert_eq!(empty.vm_semantic_identical_passes, 0);
        assert_eq!(empty.panics_caught, 0);
        assert!(empty.failures.is_empty());

        let r1 = run_fmt_idempotence_and_semantic_fuzzer(0xABCD_EF01_2345_6789, 12);
        let r2 = run_fmt_idempotence_and_semantic_fuzzer(0xABCD_EF01_2345_6789, 12);
        assert_eq!(r1, r2);
        assert_eq!(r1.total_cases, 12);
        assert_eq!(r1.idempotent_passes, 12);
        assert_eq!(r1.rust0_byte_identical_passes, 12);
        assert_eq!(r1.vm_semantic_identical_passes, 12);
        assert_eq!(r1.panics_caught, 0);
        assert!(r1.failures.is_empty());
    }
}
