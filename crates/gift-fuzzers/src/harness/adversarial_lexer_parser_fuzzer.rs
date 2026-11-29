// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M1)

//! Deterministic Adversarial Lexer, CST, Desugarer, and Single-Spine Parser Fuzzer
//! for Gift v1.0.
//!
//! Stress-tests the complete Gift v1.0 frontend pipeline:
//!
//!   `gift_v1_frontend::surface_desugarer::desugar_surface_gift`
//!
//!   `gift_v1_frontend::error_recovering_cst::{parse_lossless_cst, reconstruct_source}`
//!
//!   `gift_v1_frontend::spine_driver::{spine_check_source, spine_build_source, spine_run_source}`
//!
//!   `gift_v1_frontend::diagnostics_constitution::{RenderedDiagnostic, contains_banned_jargon}`
//!
//! Guarantees verified across 500+ and 1,000-case deterministic adversarial mutations:
//!
//!   **Zero Panics**: Every entrypoint executes safely under `std::panic::catch_unwind`.
//!
//!   **100% Lossless CST Roundtrip**: `reconstruct_source(&parse_lossless_cst(src).root) == src`
//!    holds byte-for-byte on arbitrary, truncated, deeply nested, and multi-byte UTF-8 inputs.
//!
//!   **Proof-Grade Rejection**: Every malformed input is rejected with at least one
//!    `UnifiedDiagnostic` carrying a non-empty canonical code, valid stage, 1-based
//!    `line >= 1` and `col >= 1`, non-empty `derivation`, and non-empty `fix_hint` —
//!    and never silently succeeds in `spine_check_source`, `spine_build_source`, or
//!    `spine_run_source`.
//!
//!   **Zero-Jargon & SARIF v2.1.0 Audit**: Every diagnostic emitted across 1,000 adversarial
//!    cases is free of banned academic jargon and round-trips through valid SARIF v2.1.0 JSON.

use gift_v1_frontend::diagnostics_constitution::{RenderedDiagnostic, contains_banned_jargon};
use gift_v1_frontend::error_recovering_cst::{parse_lossless_cst, reconstruct_source};
use gift_v1_frontend::spine_driver::{
    STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, STAGE_6_RUST0, STAGE_6_VM, UnifiedDiagnostic,
    spine_build_source, spine_check_source, spine_run_source,
};
use gift_v1_frontend::surface_desugarer::desugar_surface_gift;
use serde::{Deserialize, Serialize};
use std::panic::{AssertUnwindSafe, catch_unwind};

// ============================================================================
// Deterministic SplitMix64 PRNG
// ============================================================================

/// Deterministic 64-bit `SplitMix64` pseudo-random number generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, upper: usize) -> usize {
        debug_assert!(upper > 0);
        (self.next_u64() as usize) % upper
    }

    fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let idx = self.next_usize(items.len());
        &items[idx]
    }
}

// ============================================================================
// Public Adversarial Fuzzer API
// ============================================================================

/// Ten distinct adversarial syntax, lexer, desugarer, and boundary mutation families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AdversarialCategory {
    TruncatedPrefix,
    UnclosedDelimiters,
    ForbiddenAtAttributes,
    UnterminatedStringAndEscape,
    MalformedDurationAndDecimal,
    DanglingPipeAndClosure,
    MalformedRecordSpread,
    MalformedMatchAndOrPattern,
    UnexpectedControlTokens,
    UnicodeAndCommentChaos,
}

impl AdversarialCategory {
    /// Canonical ordered list of all 10 adversarial mutation families.
    pub const ALL: [AdversarialCategory; 10] = [
        Self::TruncatedPrefix,
        Self::UnclosedDelimiters,
        Self::ForbiddenAtAttributes,
        Self::UnterminatedStringAndEscape,
        Self::MalformedDurationAndDecimal,
        Self::DanglingPipeAndClosure,
        Self::MalformedRecordSpread,
        Self::MalformedMatchAndOrPattern,
        Self::UnexpectedControlTokens,
        Self::UnicodeAndCommentChaos,
    ];
}

/// A single deterministically generated malformed `.gift` source mutation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdversarialCase {
    pub seed: u64,
    pub category: AdversarialCategory,
    pub mutated_source: String,
}

/// Aggregate verification report from running the adversarial frontend fuzzer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdversarialFuzzReport {
    pub total_cases: usize,
    pub rejected_with_proof_diag: usize,
    pub cst_lossless_roundtrips: usize,
    pub panics_caught: usize,
    pub unexpected_accepts: usize,
    pub failures: Vec<String>,
}

/// Aggregate verification report from running the 1,000-case adversarial
/// byte-splice, deep-nesting, zero-jargon, and SARIF v2.1.0 roundtrip audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdversarialSarifAuditReport {
    pub total_cases: usize,
    pub panics_caught: usize,
    pub unexpected_accepts: usize,
    pub cst_lossless_roundtrips: usize,
    pub rejected_with_proof_diag: usize,
    pub sarif_documents_validated: usize,
    pub zero_jargon_leaks_verified: bool,
    pub failures: Vec<String>,
}

// ============================================================================
// Deterministic Adversarial Corpus Generator
// ============================================================================

/// Deterministically generates `count` adversarial `.gift` cases distributed across
/// all 10 [`AdversarialCategory`] mutation families using `SplitMix64`.
///
/// Every generated case is guaranteed to be syntactically or semantically invalid.
pub fn generate_adversarial_corpus(base_seed: u64, count: usize) -> Vec<AdversarialCase> {
    let mut master_rng = SplitMix64::new(base_seed);
    let mut cases = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64() ^ ((idx as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let category = AdversarialCategory::ALL[idx % AdversarialCategory::ALL.len()];
        let mutated_source = build_mutated_source(case_seed, idx, category);
        cases.push(AdversarialCase {
            seed: case_seed,
            category,
            mutated_source,
        });
    }

    cases
}

fn build_mutated_source(seed: u64, idx: usize, category: AdversarialCategory) -> String {
    let mut rng = SplitMix64::new(seed);
    let tag = (rng.next_u64() % 100_000) as usize;
    let id = idx;

    match category {
        AdversarialCategory::TruncatedPrefix => build_truncated_prefix(&mut rng, id, tag),
        AdversarialCategory::UnclosedDelimiters => build_unclosed_delimiters(&mut rng, id, tag),
        AdversarialCategory::ForbiddenAtAttributes => {
            build_forbidden_at_attributes(&mut rng, id, tag)
        }
        AdversarialCategory::UnterminatedStringAndEscape => {
            build_unterminated_string_and_escape(&mut rng, id, tag)
        }
        AdversarialCategory::MalformedDurationAndDecimal => {
            build_malformed_duration_and_decimal(&mut rng, id, tag)
        }
        AdversarialCategory::DanglingPipeAndClosure => {
            build_dangling_pipe_and_closure(&mut rng, id, tag)
        }
        AdversarialCategory::MalformedRecordSpread => {
            build_malformed_record_spread(&mut rng, id, tag)
        }
        AdversarialCategory::MalformedMatchAndOrPattern => {
            build_malformed_match_and_or_pattern(&mut rng, id, tag)
        }
        AdversarialCategory::UnexpectedControlTokens => {
            build_unexpected_control_tokens(&mut rng, id, tag)
        }
        AdversarialCategory::UnicodeAndCommentChaos => {
            build_unicode_and_comment_chaos(&mut rng, id, tag)
        }
    }
}

///
///   `TruncatedPrefix`: Valid `.gift` program truncated at an arbitrary UTF-8 character
/// boundary strictly inside the function body before the final closing `}`, guaranteeing
/// the brace depth remains >= 1 (or cuts inside a string/comment/keyword/expression).
fn build_truncated_prefix(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    let extra = (rng.next_u64() % 97) + 1;
    let base = match rng.next_usize(3) {
        0 => format!(
            "module fuzz.trunc_{id};\n\n\
             fn compute_{tag}(a: Int, b: Int) -> Int {{\n\
                 // deterministic audit calculation {tag}\n\
                 let label = \"gift_payload_{tag}\";\n\
                 let total = a +? b;\n\
                 if total > {extra} {{\n\
                     total +? {extra}\n\
                 }} else {{\n\
                     total -? 1\n\
                 }}\n\
             }}"
        ),
        1 => format!(
            "module fuzz.trunc_{id};\n\n\
             fn fold_{tag}(limit: Int) -> Int {{\n\
                 /* nested /* block */ comment {tag} */\n\
                 var acc = 0;\n\
                 for step in 0..limit {{\n\
                     acc = acc +? step;\n\
                 }}\n\
                 acc +? {extra}\n\
             }}"
        ),
        _ => format!(
            "module fuzz.trunc_{id};\n\n\
             fn ledger_{tag}(x: Int, y: Int) -> Int {{\n\
                 let memo = \"entry_ok_{tag}\";\n\
                 let diff = x -? y;\n\
                 let scaled = diff *? {extra};\n\
                 scaled +? 42\n\
             }}"
        ),
    };

    let first_lbrace = base.find('{').unwrap_or(0);
    let last_rbrace = base.rfind('}').unwrap_or(base.len());
    let cut_points: Vec<usize> = base
        .char_indices()
        .map(|(byte_idx, _)| byte_idx)
        .filter(|&b| b > first_lbrace && b < last_rbrace)
        .collect();

    let cut = *rng.choose(&cut_points);
    base[..cut].to_string()
}

///
///   `UnclosedDelimiters`: Nested `(((`, `{{{`, `[[[` without matching closing delimiters.
fn build_unclosed_delimiters(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    let depth = 3 + rng.next_usize(24);
    match rng.next_usize(4) {
        0 => {
            let opens = "(".repeat(depth);
            format!(
                "module fuzz.delim_{id};\n\
                 fn paren_{tag}(x: Int) -> Int {{ {opens}x +? 1 }}"
            )
        }
        1 => {
            let opens = "{".repeat(depth);
            format!(
                "module fuzz.delim_{id};\n\
                 fn brace_{tag}(x: Int) -> Int {{ {opens} let y = x +? 1; y"
            )
        }
        2 => {
            let opens = "[".repeat(depth);
            format!(
                "module fuzz.delim_{id};\n\
                 fn bracket_{tag}(x: Int) -> Int {{ {opens}x }}"
            )
        }
        _ => {
            let mut mixed = String::with_capacity(depth * 2);
            let delims = ['(', '{', '['];
            for step in 0..depth {
                mixed.push(delims[(step + tag) % delims.len()]);
            }
            format!(
                "module fuzz.delim_{id};\n\
                 fn mixed_{tag}(x: Int) -> Int {{ {mixed} x +? 7"
            )
        }
    }
}

///
///   `ForbiddenAtAttributes`: Injected `@inline`, `@derive(Debug)`, `@route("/api")`,
/// `@pure`, `@test`, `@dst` at top-level, inside records, or before functions.
fn build_forbidden_at_attributes(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    const ATTRS: [&str; 6] = [
        "@inline",
        "@derive(Debug)",
        "@route(\"/api\")",
        "@pure",
        "@test",
        "@dst",
    ];
    let attr = *rng.choose(&ATTRS);
    match rng.next_usize(3) {
        0 => format!(
            "module fuzz.attr_{id};\n\
             {attr}\n\
             fn guarded_{tag}(x: Int) -> Int {{ x +? 1 }}"
        ),
        1 => format!(
            "{attr}\n\
             module fuzz.attr_{id};\n\
             fn top_{tag}() -> Int {{ 42 }}"
        ),
        _ => format!(
            "module fuzz.attr_{id};\n\
             type Rec_{tag} = {{\n\
                 {attr}\n\
                 bal: Int,\n\
             }};\n\
             fn read_{tag}(r: Rec_{tag}) -> Int {{ r.bal }}"
        ),
    }
}

///
///   `UnterminatedStringAndEscape`: Unclosed `"hello...` string literals, trailing
/// backslash escapes, or invalid escape sequences.
fn build_unterminated_string_and_escape(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    match rng.next_usize(5) {
        0 => format!(
            "module fuzz.str_{id};\n\
             fn f_{tag}() -> Int {{ let s = \"hello_unclosed_{tag}; 1 }}"
        ),
        1 => format!(
            "module fuzz.str_{id};\n\
             fn f_{tag}() -> Int {{ let s = \"trailing_escape_{tag}\\"
        ),
        2 => format!(
            "module fuzz.str_{id};\n\
             fn f_{tag}() -> Int {{ let s = \"escaped_quote_{tag}\\\"; 1 }}"
        ),
        3 => {
            let bad_esc = *rng.choose(&['q', 'x', 'z', 'a', 'k']);
            format!(
                "module fuzz.str_{id};\n\
                 fn f_{tag}() -> Int {{ let s = \"bad_escape_\\{bad_esc}_{tag}\"; 1 }}"
            )
        }
        _ => format!(
            "module fuzz.str_{id};\n\
             fn f_{tag}() -> Int {{ let s = \"multiline\\nstill_open_{tag}"
        ),
    }
}

///
///   `MalformedDurationAndDecimal`: Forbidden day duration `15d` (`E-LIT-DURATION-NO-DAYS`),
/// `i128` integer overflow, malformed decimal literals, invalid duration units, and broken ops.
fn build_malformed_duration_and_decimal(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    match rng.next_usize(6) {
        0 => {
            let days = 1 + (rng.next_u64() % 365);
            format!(
                "module fuzz.lit_{id};\n\
                 fn dur_{tag}() -> Int {{ let t = {days}d; 1 }}"
            )
        }
        1 => {
            let extra_digits = "9".repeat(48 + rng.next_usize(16));
            format!(
                "module fuzz.lit_{id};\n\
                 fn big_{tag}() -> Int {{ {extra_digits} }}"
            )
        }
        2 => format!(
            "module fuzz.lit_{id};\n\
             fn dec_{tag}() -> Int {{ let d = 10.50; 1 }}"
        ),
        3 => format!(
            "module fuzz.lit_{id};\n\
             fn dec_{tag}() -> Int {{ let d = 10.50xyz; 1 }}"
        ),
        4 => {
            let bad_unit = *rng.choose(&["w", "yr", "wk", "mo", "ns"]);
            let qty = 1 + (rng.next_u64() % 60);
            format!(
                "module fuzz.lit_{id};\n\
                 fn dur_{tag}() -> Int {{ let t = {qty}{bad_unit}; 1 }}"
            )
        }
        _ => {
            let bad_op = *rng.choose(&["+??", "-??", "*??", "==="]);
            format!(
                "module fuzz.lit_{id};\n\
                 fn op_{tag}(a: Int, b: Int) -> Int {{ a {bad_op} b }}"
            )
        }
    }
}

///
///   `DanglingPipeAndClosure`: `x |>`, `|> f`, `x |> | |`, `x |> |123|`, `x |> |a|`, `x |> |> f`.
fn build_dangling_pipe_and_closure(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    let body = match rng.next_usize(6) {
        0 => "x |>".to_string(),
        1 => format!("|> inc_{tag}"),
        2 => "x |> | |".to_string(),
        3 => "x |> |123| 1".to_string(),
        4 => "x |> |a|".to_string(),
        _ => format!("x |> |> inc_{tag}"),
    };
    format!(
        "module fuzz.pipe_{id};\n\
         fn inc_{tag}(n: Int) -> Int {{ n +? 1 }}\n\
         fn run_{tag}(x: Int) -> Int {{\n\
             {body}\n\
         }}"
    )
}

///
///   `MalformedRecordSpread`: `Acct { .. }`, `Acct { ..a, ..b }`, `Acct { 123: 1 }`,
/// `UnknownRec { ..r, f: 1 }`, and missing field value after spread.
fn build_malformed_record_spread(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    let body = match rng.next_usize(5) {
        0 => "Acct { .. }".to_string(),
        1 => "Acct { ..a, ..b }".to_string(),
        2 => "Acct { 123: 1, tag: 2 }".to_string(),
        3 => format!("UnknownRec_{tag} {{ ..a, f: 1 }}"),
        _ => "Acct { ..a, bal: }".to_string(),
    };
    format!(
        "module fuzz.spread_{id};\n\
         type Acct = {{ bal: Int, tag: Int }};\n\
         fn upd_{tag}(a: Acct, b: Acct) -> Acct {{\n\
             {body}\n\
         }}"
    )
}

///
///   `MalformedMatchAndOrPattern`: `match x { | A => 1 }`, `match x { A | => 1 }`,
/// `match x { }`, missing arm body, missing guard expression, or double `| |`.
fn build_malformed_match_and_or_pattern(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    let body = match rng.next_usize(6) {
        0 => "match x { | Kind.A => 1, Kind.B => 2 }".to_string(),
        1 => "match x { Kind.A | => 1, Kind.B => 2 }".to_string(),
        2 => "match x { }".to_string(),
        3 => "match x { Kind.A => , Kind.B => 2 }".to_string(),
        4 => "match x { Kind.A when => 1, Kind.B => 2 }".to_string(),
        _ => "match x { Kind.A | | Kind.B => 1 }".to_string(),
    };
    format!(
        "module fuzz.match_{id};\n\
         type Kind = A | B | C;\n\
         fn classify_{tag}(x: Kind) -> Int {{\n\
             {body}\n\
         }}"
    )
}

///
///   `UnexpectedControlTokens`: Stray `;`, `=>`, `..`, `::`, `!?` at top-level or
/// inside parameter lists.
fn build_unexpected_control_tokens(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    const TOKENS: [&str; 5] = [";", "=>", "..", "::", "!?"];
    let tok = *rng.choose(&TOKENS);
    match rng.next_usize(3) {
        0 => format!(
            "module fuzz.ctrl_{id};\n\
             {tok}\n\
             fn f_{tag}(a: Int) -> Int {{ a +? 1 }}"
        ),
        1 => format!(
            "module fuzz.ctrl_{id};\n\
             fn f_{tag}(a: Int, {tok} b: Int) -> Int {{ a +? b }}"
        ),
        _ => format!(
            "module fuzz.ctrl_{id};\n\
             fn f_{tag}({tok} a: Int) -> Int {{ a }}"
        ),
    }
}

///
///   `UnicodeAndCommentChaos`: Multi-byte UTF-8 identifiers/comments (`// <UTF-8> αβγ 🚀`),
/// nested block/line comment edges paired with guaranteed syntax/lex errors.
fn build_unicode_and_comment_chaos(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    match rng.next_usize(5) {
        0 => format!(
            "// \u{793C}\u{8BB0}\u{7F16}\u{8BD1}\u{5668} αβγ 🚀 case {id}\n\
             module fuzz.uni_{id};\n\
             fn \u{793C}\u{8BB0}_{tag}() -> Int {{ 1 }}"
        ),
        1 => format!(
            "/* \u{793C}\u{8BB0}\u{7F16}\u{8BD1}\u{5668} /* nested αβγ 🚀 */ unclosed outer {id}\n\
             module fuzz.uni_{id};\n\
             fn f_{tag}(x: Int) -> Int {{ x +? 1 }}"
        ),
        2 => format!(
            "// αβγ 🚀 café \u{65E5}\u{672C}\u{8A9E}\n\
             module fuzz.uni_{id};\n\
             fn f_{tag}(x: Int) -> Int {{ let αβγ = x +? 1; αβγ }}"
        ),
        3 => format!(
            "/* outer /* inner \u{793C}\u{8BB0} */ */ // 🚀 {tag}\n\
             module fuzz.uni_{id};\n\
             fn f_{tag}(x: Int) -> Int {{ let s = \"\u{793C}\u{8BB0}\u{7F16}\u{8BD1}\u{5668} αβγ 🚀; x }}"
        ),
        _ => format!(
            "// \u{793C}\u{8BB0}\u{7F16}\u{8BD1}\u{5668} αβγ 🚀\n\
             module fuzz.uni_{id};\n\
             fn f_{tag}(x: Int) -> Int {{ /* nested /* 🚀 */ x +? "
        ),
    }
}

///
///   `TokenDeletion`: Deterministically deletes a mandatory structural token (`fn`, `->`,
/// `:`, `=`, `(`, `{`, `module`, `,`) from a valid Gift v1.0 program.
fn build_token_deletion_mutation(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    let extra = (rng.next_u64() % 89) + 1;
    match rng.next_usize(8) {
        0 => format!(
            "module fuzz.tokdel_{id};\n\n\
             compute_{tag}(a: Int, b: Int) -> Int {{ let total = a +? b; total +? {extra} }}"
        ),
        1 => format!(
            "module fuzz.tokdel_{id};\n\n\
             fn compute_{tag}(a: Int, b: Int) Int {{ let total = a +? b; total +? {extra} }}"
        ),
        2 => format!(
            "module fuzz.tokdel_{id};\n\n\
             fn compute_{tag}(a Int, b: Int) -> Int {{ a +? b }}"
        ),
        3 => format!(
            "module fuzz.tokdel_{id};\n\n\
             fn compute_{tag}(a: Int, b: Int) -> Int {{ let total a +? b; total }}"
        ),
        4 => format!(
            "module fuzz.tokdel_{id};\n\n\
             fn compute_{tag} a: Int, b: Int) -> Int {{ a +? b }}"
        ),
        5 => format!(
            "module fuzz.tokdel_{id};\n\n\
             fn compute_{tag}(a: Int, b: Int) -> Int  let total = a +? b; total }}"
        ),
        6 => format!(
            "fuzz.tokdel_{id};\n\n\
             fn compute_{tag}(a: Int) -> Int {{ a +? {extra} }}"
        ),
        _ => format!(
            "module fuzz.tokdel_{id};\n\n\
             fn compute_{tag}(a: Int b: Int) -> Int {{ a +? b }}"
        ),
    }
}

///
///   `OperatorDuplication`: Duplicates a binary or structural operator token (`+? +?`,
/// `-? -?`, `*? *?`, `== ==`, `-> ->`, `= =`, `=> =>`, `|> |>`).
fn build_operator_duplication_mutation(rng: &mut SplitMix64, id: usize, tag: usize) -> String {
    match rng.next_usize(8) {
        0 => format!(
            "module fuzz.opdup_{id};\n\
             fn opdup_{tag}(a: Int, b: Int) -> Int {{ a +? +? b }}"
        ),
        1 => format!(
            "module fuzz.opdup_{id};\n\
             fn opdup_{tag}(a: Int, b: Int) -> Int {{ a -? -? b }}"
        ),
        2 => format!(
            "module fuzz.opdup_{id};\n\
             fn opdup_{tag}(a: Int, b: Int) -> Int {{ a *? *? b }}"
        ),
        3 => format!(
            "module fuzz.opdup_{id};\n\
             fn opdup_{tag}(a: Int, b: Int) -> Int {{ if a == == b {{ a }} else {{ b }} }}"
        ),
        4 => format!(
            "module fuzz.opdup_{id};\n\
             fn opdup_{tag}(a: Int, b: Int) -> -> Int {{ a +? b }}"
        ),
        5 => format!(
            "module fuzz.opdup_{id};\n\
             fn opdup_{tag}(a: Int, b: Int) -> Int {{ let total = = a +? b; total }}"
        ),
        6 => format!(
            "module fuzz.opdup_{id};\n\
             type Kind = A | B;\n\
             fn opdup_{tag}(x: Kind) -> Int {{ match x {{ Kind.A => => 1, Kind.B => 2 }} }}"
        ),
        _ => format!(
            "module fuzz.opdup_{id};\n\
             fn inc_{tag}(n: Int) -> Int {{ n +? 1 }}\n\
             fn opdup_{tag}(x: Int) -> Int {{ x |> |> inc_{tag} }}"
        ),
    }
}

///
///   `DeepDelimiterAndByteSplice`: Deep delimiter nesting (24..=64 levels) and
/// UTF-8 char-boundary byte splices across two distinct `.gift` programs with
/// guaranteed brace imbalance (`+2` net open braces, zero closing braces).
fn build_deep_delimiter_and_byte_splice_mutation(
    rng: &mut SplitMix64,
    id: usize,
    tag: usize,
) -> String {
    match rng.next_usize(4) {
        0 => {
            let depth = 24 + rng.next_usize(41);
            let opens = "(".repeat(depth);
            format!(
                "module fuzz.deep_{id};\n\
                 fn deep_paren_{tag}(x: Int) -> Int {{ {opens}x +? 1 }}"
            )
        }
        1 => {
            let depth = 24 + rng.next_usize(33);
            let opens = "{".repeat(depth);
            format!(
                "module fuzz.deep_{id};\n\
                 fn deep_brace_{tag}(x: Int) -> Int {{ {opens} let y = x +? 1; y"
            )
        }
        2 => {
            let depth = 24 + rng.next_usize(33);
            let mut mixed = String::with_capacity(depth);
            let delims = ['(', '{', '['];
            for step in 0..depth {
                mixed.push(delims[(step + tag) % delims.len()]);
            }
            format!(
                "module fuzz.deep_{id};\n\
                 fn deep_mixed_{tag}(x: Int) -> Int {{ {mixed} x +? 7"
            )
        }
        _ => {
            let extra = (rng.next_u64() % 73) + 1;
            let prog_a = format!(
                "// \u{793C}\u{8BB0} {tag}\n\
                 module fuzz.splice_{id};\n\
                 fn lhs_{tag}(a: Int, b: Int) -> Int {{\n\
                     let msg = \"splice_a_{tag}\";\n\
                     let sum = a +? b;\n\
                     sum +? {extra}\n\
                 }}"
            );
            let prog_b = format!(
                "module fuzz.splice_b_{id};\n\
                 fn rhs_{tag}(x: Int, y: Int) -> Int {{\n\
                     // αβγ 🚀 {tag}\n\
                     let diff = x -? y;\n\
                     diff *? {extra}\n\
                 }}"
            );
            let first_lbrace_a = prog_a.find('{').unwrap_or(0);
            let last_rbrace_a = prog_a.rfind('}').unwrap_or(prog_a.len());
            let cuts_a: Vec<usize> = prog_a
                .char_indices()
                .map(|(byte_idx, _)| byte_idx)
                .filter(|&b| b > first_lbrace_a && b < last_rbrace_a)
                .collect();
            let cut_a = *rng.choose(&cuts_a);

            let first_lbrace_b = prog_b.find('{').unwrap_or(0);
            let last_rbrace_b = prog_b.rfind('}').unwrap_or(prog_b.len());
            let cuts_b: Vec<usize> = prog_b
                .char_indices()
                .map(|(byte_idx, _)| byte_idx)
                .filter(|&b| b > 0 && b < first_lbrace_b)
                .collect();
            let cut_b = *rng.choose(&cuts_b);

            format!("{}{}", &prog_a[..cut_a], &prog_b[cut_b..last_rbrace_b])
        }
    }
}

// ============================================================================
// Proof-Grade Diagnostic Validation & Adversarial Fuzzer Harness
// ============================================================================

fn is_valid_stage(stage: &str) -> bool {
    matches!(
        stage,
        STAGE_1_2 | STAGE_3 | STAGE_4 | STAGE_5 | STAGE_6_RUST0 | STAGE_6_VM
    )
}

fn is_proof_grade_diag(d: &UnifiedDiagnostic) -> bool {
    !d.code.is_empty()
        && is_valid_stage(&d.stage)
        && d.line >= 1
        && d.col >= 1
        && !d.derivation.is_empty()
        && !d.fix_hint.is_empty()
}

fn validate_sarif_v2_1_0_payload(sarif_json: &str) -> Result<(), String> {
    let value: serde_json::Value =
        serde_json::from_str(sarif_json).map_err(|e| format!("invalid SARIF JSON: {e}"))?;
    let version = value.get("version").and_then(|v| v.as_str());
    if version != Some("2.1.0") {
        return Err(format!("expected SARIF version \"2.1.0\", got {version:?}"));
    }
    let results_non_empty = value
        .get("runs")
        .and_then(|runs| runs.as_array())
        .and_then(|runs| runs.first())
        .and_then(|run| run.get("results"))
        .and_then(|results| results.as_array())
        .is_some_and(|results| !results.is_empty());
    if !results_non_empty {
        return Err("SARIF runs[0].results is missing or empty".to_string());
    }
    Ok(())
}

/// Generates `count` deterministic adversarial `.gift` mutations from `base_seed` and
/// stress-tests `desugar_surface_gift`, `parse_lossless_cst`, `spine_check_source`,
/// `spine_build_source`, and `spine_run_source` under `std::panic::catch_unwind`.
pub fn run_adversarial_syntax_fuzzer(base_seed: u64, count: usize) -> AdversarialFuzzReport {
    let cases = generate_adversarial_corpus(base_seed, count);
    let mut report = AdversarialFuzzReport {
        total_cases: cases.len(),
        rejected_with_proof_diag: 0,
        cst_lossless_roundtrips: 0,
        panics_caught: 0,
        unexpected_accepts: 0,
        failures: Vec::new(),
    };

    for (idx, case) in cases.iter().enumerate() {
        let file_name = format!("adv_{idx}.gift");
        let crate_name = format!("adv_crate_{idx}");
        let src = case.mutated_source.as_str();
        let mut case_panicked = false;
        let mut case_unexpected_accept = false;

        // 1. Surface desugarer panic check
        if catch_unwind(AssertUnwindSafe(|| desugar_surface_gift(src))).is_err() {
            report.panics_caught += 1;
            case_panicked = true;
            report.failures.push(format!(
                "case #{idx} ({:?}, seed={}) panicked in desugar_surface_gift",
                case.category, case.seed
            ));
        }

        // 2. Lossless CST parser panic + byte-exact roundtrip invariant
        match catch_unwind(AssertUnwindSafe(|| {
            let cst = parse_lossless_cst(src);
            reconstruct_source(&cst.root)
        })) {
            Ok(reconstructed) => {
                if reconstructed == src {
                    report.cst_lossless_roundtrips += 1;
                } else {
                    report.failures.push(format!(
                        "case #{idx} ({:?}, seed={}) violated CST lossless roundtrip (orig {} bytes, got {} bytes)",
                        case.category,
                        case.seed,
                        src.len(),
                        reconstructed.len()
                    ));
                }
            }
            Err(_) => {
                report.panics_caught += 1;
                case_panicked = true;
                report.failures.push(format!(
                    "case #{idx} ({:?}, seed={}) panicked in parse_lossless_cst",
                    case.category, case.seed
                ));
            }
        }

        // 3. Stage 1-5 single-spine check: must reject with proof-grade UnifiedDiagnostic
        let mut check_rejected_with_proof = false;
        match catch_unwind(AssertUnwindSafe(|| spine_check_source(&file_name, src))) {
            Ok(Ok(_)) => {
                report.unexpected_accepts += 1;
                case_unexpected_accept = true;
                report.failures.push(format!(
                    "case #{idx} ({:?}, seed={}) unexpectedly passed spine_check_source",
                    case.category, case.seed
                ));
            }
            Ok(Err(diags)) => {
                if diags.iter().any(is_proof_grade_diag) {
                    check_rejected_with_proof = true;
                } else {
                    report.failures.push(format!(
                        "case #{idx} ({:?}, seed={}) rejected without proof-grade UnifiedDiagnostic: {:?}",
                        case.category, case.seed, diags
                    ));
                }
            }
            Err(_) => {
                report.panics_caught += 1;
                case_panicked = true;
                report.failures.push(format!(
                    "case #{idx} ({:?}, seed={}) panicked in spine_check_source",
                    case.category, case.seed
                ));
            }
        }

        // 4. Stage 6A Rust-0 build: must never panic or emit Rust code on malformed input
        match catch_unwind(AssertUnwindSafe(|| {
            spine_build_source(&crate_name, &file_name, src)
        })) {
            Ok(Ok(_)) => {
                if !case_unexpected_accept {
                    report.unexpected_accepts += 1;
                    case_unexpected_accept = true;
                }
                report.failures.push(format!(
                    "case #{idx} ({:?}, seed={}) unexpectedly passed spine_build_source",
                    case.category, case.seed
                ));
            }
            Ok(Err(_)) => {}
            Err(_) => {
                report.panics_caught += 1;
                case_panicked = true;
                report.failures.push(format!(
                    "case #{idx} ({:?}, seed={}) panicked in spine_build_source",
                    case.category, case.seed
                ));
            }
        }

        // 5. Stage 6B VM execution: must never panic or execute malformed input
        match catch_unwind(AssertUnwindSafe(|| {
            spine_run_source(&file_name, src, "main")
        })) {
            Ok(Ok(_)) => {
                if !case_unexpected_accept {
                    report.unexpected_accepts += 1;
                    case_unexpected_accept = true;
                }
                report.failures.push(format!(
                    "case #{idx} ({:?}, seed={}) unexpectedly passed spine_run_source",
                    case.category, case.seed
                ));
            }
            Ok(Err(_)) => {}
            Err(_) => {
                report.panics_caught += 1;
                case_panicked = true;
                report.failures.push(format!(
                    "case #{idx} ({:?}, seed={}) panicked in spine_run_source",
                    case.category, case.seed
                ));
            }
        }

        if check_rejected_with_proof && !case_panicked && !case_unexpected_accept {
            report.rejected_with_proof_diag += 1;
        }
    }

    report
}

/// Generates 1,000 deterministic adversarial `.gift` cases across all 10 existing
/// [`AdversarialCategory`] mutation families plus random token-deletion, operator-duplication,
/// and deep-delimiter / UTF-8 byte-splice stress mutations.
///
/// For every single case, verifies:
///
///   100% lossless CST roundtrip (`reconstruct_source(&parse_lossless_cst(src).root) == src`).
///
///   Zero-panic rejection in `spine_check_source` with proof-grade [`UnifiedDiagnostic`]s.
///
///   Zero banned academic/internal compiler jargon in every diagnostic message, derivation
///    step, and fix hint via [`contains_banned_jargon`].
///
///   Valid SARIF v2.1.0 JSON serialization roundtrip (`version == "2.1.0"` and non-empty
///    `runs[0].results`).
pub fn run_1000_case_adversarial_and_sarif_fuzzer(base_seed: u64) -> AdversarialSarifAuditReport {
    const TOTAL_CASES: usize = 1_000;
    const BASE_CATEGORY_CASES: usize = 700;

    let mut master_rng = SplitMix64::new(base_seed);
    let mut report = AdversarialSarifAuditReport {
        total_cases: TOTAL_CASES,
        panics_caught: 0,
        unexpected_accepts: 0,
        cst_lossless_roundtrips: 0,
        rejected_with_proof_diag: 0,
        sarif_documents_validated: 0,
        zero_jargon_leaks_verified: true,
        failures: Vec::new(),
    };

    for idx in 0..TOTAL_CASES {
        let case_seed = master_rng.next_u64() ^ ((idx as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let (label, mutated_source) = if idx < BASE_CATEGORY_CASES {
            let category = AdversarialCategory::ALL[idx % AdversarialCategory::ALL.len()];
            (
                format!("{category:?}"),
                build_mutated_source(case_seed, idx, category),
            )
        } else {
            let mut rng = SplitMix64::new(case_seed);
            let tag = (rng.next_u64() % 100_000) as usize;
            match (idx - BASE_CATEGORY_CASES) % 3 {
                0 => (
                    "TokenDeletion".to_string(),
                    build_token_deletion_mutation(&mut rng, idx, tag),
                ),
                1 => (
                    "OperatorDuplication".to_string(),
                    build_operator_duplication_mutation(&mut rng, idx, tag),
                ),
                _ => (
                    "DeepDelimiterAndByteSplice".to_string(),
                    build_deep_delimiter_and_byte_splice_mutation(&mut rng, idx, tag),
                ),
            }
        };

        let file_name = format!("adv_sarif_{idx}.gift");
        let src = mutated_source.as_str();
        let mut case_panicked = false;

        // 1. Lossless CST parser panic + byte-exact roundtrip invariant
        match catch_unwind(AssertUnwindSafe(|| {
            let cst = parse_lossless_cst(src);
            reconstruct_source(&cst.root)
        })) {
            Ok(reconstructed) => {
                if reconstructed == src {
                    report.cst_lossless_roundtrips += 1;
                } else {
                    report.failures.push(format!(
                        "case #{idx} ({label}, seed={case_seed}) violated CST lossless roundtrip (orig {} bytes, got {} bytes)",
                        src.len(),
                        reconstructed.len()
                    ));
                }
            }
            Err(_) => {
                report.panics_caught += 1;
                case_panicked = true;
                report.failures.push(format!(
                    "case #{idx} ({label}, seed={case_seed}) panicked in parse_lossless_cst"
                ));
            }
        }

        // 2. Single-spine check: reject with proof-grade diagnostics, zero jargon, valid SARIF v2.1.0
        match catch_unwind(AssertUnwindSafe(|| spine_check_source(&file_name, src))) {
            Ok(Ok(_)) => {
                report.unexpected_accepts += 1;
                report.failures.push(format!(
                    "case #{idx} ({label}, seed={case_seed}) unexpectedly passed spine_check_source"
                ));
            }
            Ok(Err(diags)) => {
                if diags.iter().any(is_proof_grade_diag) && !case_panicked {
                    report.rejected_with_proof_diag += 1;
                } else {
                    report.failures.push(format!(
                        "case #{idx} ({label}, seed={case_seed}) rejected without proof-grade UnifiedDiagnostic: {:?}",
                        diags
                    ));
                }

                // 3. Zero-jargon leak audit across message, derivation steps, and fix_hint
                for (diag_idx, diag) in diags.iter().enumerate() {
                    if let Some(term) = contains_banned_jargon(&diag.message) {
                        report.zero_jargon_leaks_verified = false;
                        report.failures.push(format!(
                            "case #{idx} ({label}, diag #{diag_idx}) leaked banned jargon `{term}` in message"
                        ));
                    }
                    if let Some(term) = contains_banned_jargon(&diag.fix_hint) {
                        report.zero_jargon_leaks_verified = false;
                        report.failures.push(format!(
                            "case #{idx} ({label}, diag #{diag_idx}) leaked banned jargon `{term}` in fix_hint"
                        ));
                    }
                    for (step_idx, step) in diag.derivation.iter().enumerate() {
                        if let Some(term) = contains_banned_jargon(step) {
                            report.zero_jargon_leaks_verified = false;
                            report.failures.push(format!(
                                "case #{idx} ({label}, diag #{diag_idx}, step #{step_idx}) leaked banned jargon `{term}` in derivation"
                            ));
                        }
                    }
                }

                // 4. SARIF v2.1.0 JSON serialization & schema roundtrip audit
                let mut all_sarif_valid = !diags.is_empty();
                for (diag_idx, diag) in diags.iter().enumerate() {
                    let sarif_json = RenderedDiagnostic::render_sarif_json(
                        &file_name,
                        src,
                        diag.line,
                        diag.col,
                        &diag.code,
                        &diag.message,
                    );
                    if let Err(err) = validate_sarif_v2_1_0_payload(&sarif_json) {
                        all_sarif_valid = false;
                        report.failures.push(format!(
                            "case #{idx} ({label}, diag #{diag_idx}) failed SARIF v2.1.0 validation: {err}"
                        ));
                    }
                }
                if all_sarif_valid {
                    report.sarif_documents_validated += 1;
                }
            }
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} ({label}, seed={case_seed}) panicked in spine_check_source"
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
    use std::collections::BTreeMap;

    #[test]
    fn adversarial_fuzzer_fast_smoke_10_cases_all_categories() {
        let report = run_adversarial_syntax_fuzzer(0xAD0E_5A21_0001_2026, 10);
        assert_eq!(report.total_cases, 10);
        assert_eq!(report.panics_caught, 0);
        assert_eq!(report.unexpected_accepts, 0);
        assert_eq!(report.cst_lossless_roundtrips, 10);
        assert_eq!(report.rejected_with_proof_diag, 10);
        assert!(
            report.failures.is_empty(),
            "unexpected 10-case adversarial smoke failures: {:?}",
            report.failures
        );
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn adversarial_fuzzer_500_cases_zero_panics_and_lossless_cst() {
        let report = run_adversarial_syntax_fuzzer(0xAD0E_5A21_0001_2026, 500);
        assert_eq!(report.total_cases, 500);
        assert_eq!(report.panics_caught, 0);
        assert_eq!(report.unexpected_accepts, 0);
        assert_eq!(report.cst_lossless_roundtrips, 500);
        assert_eq!(report.rejected_with_proof_diag, 500);
        assert!(
            report.failures.is_empty(),
            "unexpected adversarial fuzz failures: {:?}",
            report.failures
        );
    }

    #[test]
    #[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
    fn adversarial_1000_case_stress_and_sarif_v2_1_0_roundtrip_audit() {
        let report = run_1000_case_adversarial_and_sarif_fuzzer(0xD66_1000_AD5F);
        assert_eq!(report.total_cases, 1_000);
        assert_eq!(report.panics_caught, 0);
        assert_eq!(report.unexpected_accepts, 0);
        assert_eq!(report.cst_lossless_roundtrips, 1_000);
        assert_eq!(report.rejected_with_proof_diag, 1_000);
        assert_eq!(report.sarif_documents_validated, 1_000);
        assert!(report.zero_jargon_leaks_verified);
        assert!(
            report.failures.is_empty(),
            "unexpected 1000-case adversarial/SARIF audit failures: {:?}",
            report.failures
        );
    }

    #[test]
    fn corpus_generation_is_deterministic_and_covers_all_10_categories() {
        let first = generate_adversarial_corpus(0x5EED_CAFE_BEEF_1001, 100);
        let second = generate_adversarial_corpus(0x5EED_CAFE_BEEF_1001, 100);
        assert_eq!(first, second);
        assert_eq!(first.len(), 100);

        let mut counts: BTreeMap<AdversarialCategory, usize> = BTreeMap::new();
        for case in &first {
            *counts.entry(case.category).or_insert(0) += 1;
            assert!(!case.mutated_source.is_empty());
        }
        assert_eq!(counts.len(), 10);
        for cat in AdversarialCategory::ALL {
            assert_eq!(counts.get(&cat).copied(), Some(10));
        }
    }

    #[test]
    fn forbidden_at_attributes_emit_canonical_e_syn_no_at_attr() {
        let corpus = generate_adversarial_corpus(0xA77A_B17E_0000_0007, 50);
        let at_cases: Vec<&AdversarialCase> = corpus
            .iter()
            .filter(|c| c.category == AdversarialCategory::ForbiddenAtAttributes)
            .collect();
        assert_eq!(at_cases.len(), 5);

        for case in at_cases {
            let cst = parse_lossless_cst(&case.mutated_source);
            assert_eq!(reconstruct_source(&cst.root), case.mutated_source);

            let diags = spine_check_source("at_attr.gift", &case.mutated_source)
                .expect_err("forbidden '@' attribute must be rejected");
            assert!(
                diags
                    .iter()
                    .any(|d| d.code == gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_SYN_NO_AT_ATTR),
                "expected E-SYN-NO-AT-ATTR, got: {:?}",
                diags
            );
            assert!(diags.iter().any(is_proof_grade_diag));
        }
    }

    #[test]
    fn truncated_prefix_preserves_lossless_cst_and_always_rejects() {
        let corpus = generate_adversarial_corpus(0x720C_A7ED_0000_0042, 60);
        let trunc_cases: Vec<&AdversarialCase> = corpus
            .iter()
            .filter(|c| c.category == AdversarialCategory::TruncatedPrefix)
            .collect();
        assert_eq!(trunc_cases.len(), 6);

        for case in trunc_cases {
            assert!(case.mutated_source.contains('{'));
            let cst = parse_lossless_cst(&case.mutated_source);
            assert_eq!(reconstruct_source(&cst.root), case.mutated_source);

            let diags = spine_check_source("trunc.gift", &case.mutated_source)
                .expect_err("truncated prefix inside fn body must be rejected");
            assert!(diags.iter().any(is_proof_grade_diag));
        }
    }

    #[test]
    fn unicode_and_comment_chaos_roundtrips_multibyte_utf8_losslessly() {
        let corpus = generate_adversarial_corpus(0x00C0_FFEE_2026_0009, 50);
        let uni_cases: Vec<&AdversarialCase> = corpus
            .iter()
            .filter(|c| c.category == AdversarialCategory::UnicodeAndCommentChaos)
            .collect();
        assert_eq!(uni_cases.len(), 5);

        for case in uni_cases {
            assert!(!case.mutated_source.is_ascii());
            let cst = parse_lossless_cst(&case.mutated_source);
            assert_eq!(reconstruct_source(&cst.root), case.mutated_source);

            let diags = spine_check_source("unicode.gift", &case.mutated_source)
                .expect_err("unicode/comment chaos case must be rejected");
            assert!(diags.iter().any(is_proof_grade_diag));
        }
    }
}
