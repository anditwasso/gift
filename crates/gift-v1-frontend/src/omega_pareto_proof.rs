#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Executable, Reproducible Pareto Dominance & Quantitative Proof Verifier
//! for **Gift Ω (Omega)** vs **Gift v1.0 Legacy**.
//!
//! Compiles and executes 4 canonical benchmark pairs written in both **Gift Ω**
//! (via [`crate::omega_elaborator::elaborate_omega_to_core`]) and **Gift v1.0
//! Legacy** through the exact same 6-stage single-spine compiler, Wall 2 GFC1
//! verifier, `gift-vm` executor, and multi-seed DST simulator:
//! 1. `Vault` double-entry conservation entity (`always`, `keep`, `never`, DST).
//! 2. `classify_tier` string/arithmetic classification rule.
//! 3. `fee` chained-inequality & 5-operator arithmetic rule.
//! 4. `Audit` `port`/`bind` world-boundary effect rule.
//!
//! Mathematically verifies and asserts strict Pareto dominance across all 6
//! quantitative dimensions:
//! 1. Frozen global keywords: `12` (Gift Ω) vs `30` (Gift v1.0) — `-60.0%` (`6000 bps`).
//! 2. Non-whitespace token count & byte size: Gift Ω strictly smaller on every benchmark.
//! 3. Surface noise count (`@`, `;`, `+?`, `-?`, `*?`, `let`, `var`, `fn`, `design`,
//!    `spec`, `perform`, `with`): `0` in Gift Ω vs `> 0` in Gift v1.0 Legacy.
//! 4. Verification parity: identical Wall 2 GFC1 proof verdict and identical `gift-vm`
//!    return value (`bit_exact_parity == true`).
//! 5. Bit-width synthesis memory savings via [`crate::omega_bitwidth_synth`]
//!    (`memory_saved_bps >= 7500` on bounded entities).
//! 6. Determinism: repeated runs produce byte-identical JSON/report output.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//! - Rust 2024 compliant, zero warnings under `-D warnings`

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::FROZEN_KEYWORDS;
use crate::omega_bitwidth_synth::{EntityLayoutReport, ValueInterval, synthesize_entity_layout};
use crate::omega_elaborator::elaborate_omega_to_core;
use crate::omega_lexer::{FROZEN_OMEGA_KEYWORDS, lex_omega};
use crate::spine_design_dst_verifier::verify_and_simulate_design_spine;
use crate::spine_driver::{UnifiedDiagnostic, spine_build_source, spine_run_source};

/// Exact frozen global keyword count of Gift Ω.
pub const EXPECTED_OMEGA_KEYWORDS: usize = 12;

/// Exact frozen global keyword count of Gift v1.0 Legacy.
pub const EXPECTED_LEGACY_KEYWORDS: usize = 30;

/// Exact keyword reduction in basis points (`(30 - 12) / 30 = 60.00% = 6000 bps`).
pub const EXPECTED_KEYWORD_REDUCTION_BPS: u32 = 6_000;

/// Minimum required bit-width synthesis memory savings on bounded entities (`75.00%`).
pub const MIN_BOUNDED_ENTITY_MEMORY_SAVED_BPS: u32 = 7_500;

/// Default deterministic multi-seed DST seed count for stateful design benchmarks.
pub const DEFAULT_PARETO_DST_SEEDS: usize = 8;

/// Default deterministic DST step count per seed for stateful design benchmarks.
pub const DEFAULT_PARETO_DST_STEPS: usize = 50;

/// Surface noise symbol tokens tracked in Dimension 3.
const NOISE_SYMBOLS: [&str; 5] = ["@", ";", "+?", "-?", "*?"];

/// Surface noise word tokens tracked in Dimension 3.
const NOISE_WORDS: [&str; 7] = ["let", "var", "fn", "design", "spec", "perform", "with"];

// ============================================================================
// Public Data Structures
// ============================================================================

/// Execution category for a canonical Gift Ω vs Gift v1.0 benchmark pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BenchmarkKind {
    /// Stateful entity verified through Wall 2 GFC1 + multi-seed DST.
    StatefulDesignDst,
    /// Pure rule verified through Stages 0-6A and executed on `gift-vm`.
    ExecutableRuleVm,
    /// Effect/port boundary verified through Stages 0-6A and executed on `gift-vm`.
    PortBindVm,
}

/// Canonical benchmark pair comparing equivalent Gift Ω and Gift v1.0 Legacy programs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkPair {
    pub id: String,
    pub title: String,
    pub kind: BenchmarkKind,
    pub entry_fn: Option<String>,
    pub omega_source: String,
    pub legacy_source: String,
}

/// Deterministic breakdown of surface noise tokens detected outside strings and comments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceNoiseBreakdown {
    pub total: usize,
    pub by_token: BTreeMap<String, usize>,
}

/// Dimension 1 quantitative proof: frozen global keyword budget comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeywordDominanceMetrics {
    pub omega_keywords: usize,
    pub legacy_keywords: usize,
    pub keyword_reduction_bps: u32,
    pub passed: bool,
}

/// Dimension 5 quantitative proof: automatic bit-width synthesis memory savings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitwidthDominanceMetrics {
    pub entity_reports: Vec<EntityLayoutReport>,
    pub min_memory_saved_bps: u32,
    pub passed: bool,
}

/// Per-benchmark Pareto comparison across source footprint, noise, Wall 2, DST, and VM parity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkParetoResult {
    pub id: String,
    pub title: String,
    pub kind: BenchmarkKind,
    pub omega_bytes: usize,
    pub legacy_bytes: usize,
    pub byte_reduction_bps: u32,
    pub omega_tokens: usize,
    pub legacy_tokens: usize,
    pub token_reduction_bps: u32,
    pub omega_noise: SurfaceNoiseBreakdown,
    pub legacy_noise: SurfaceNoiseBreakdown,
    pub omega_wall2_designs_verified: usize,
    pub legacy_wall2_designs_verified: usize,
    pub omega_dst_all_invariants_held: Option<bool>,
    pub legacy_dst_all_invariants_held: Option<bool>,
    pub omega_dst_transitions_executed: Option<usize>,
    pub legacy_dst_transitions_executed: Option<usize>,
    pub omega_vm_result: Option<String>,
    pub legacy_vm_result: Option<String>,
    pub bit_exact_parity: bool,
    pub strictly_dominates: bool,
}

/// Per-dimension boolean verification checklist across all 6 Pareto dimensions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SixDimensionVerdict {
    pub dim1_frozen_keywords: bool,
    pub dim2_tokens_and_bytes: bool,
    pub dim3_zero_surface_noise: bool,
    pub dim4_verification_parity: bool,
    pub dim5_bitwidth_memory_savings: bool,
    pub dim6_byte_identical_determinism: bool,
}

impl SixDimensionVerdict {
    /// Returns `true` iff all 6 quantitative dominance dimensions hold simultaneously.
    pub const fn all_passed(&self) -> bool {
        self.dim1_frozen_keywords
            && self.dim2_tokens_and_bytes
            && self.dim3_zero_surface_noise
            && self.dim4_verification_parity
            && self.dim5_bitwidth_memory_savings
            && self.dim6_byte_identical_determinism
    }
}

/// Complete, reproducible Pareto dominance proof report for Gift Ω vs Gift v1.0 Legacy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmegaParetoProofReport {
    pub keyword_metrics: KeywordDominanceMetrics,
    pub benchmarks: Vec<BenchmarkParetoResult>,
    pub aggregate_omega_bytes: usize,
    pub aggregate_legacy_bytes: usize,
    pub aggregate_byte_reduction_bps: u32,
    pub aggregate_omega_tokens: usize,
    pub aggregate_legacy_tokens: usize,
    pub aggregate_token_reduction_bps: u32,
    pub aggregate_omega_noise: usize,
    pub aggregate_legacy_noise: usize,
    pub bitwidth_metrics: BitwidthDominanceMetrics,
    pub dimensions: SixDimensionVerdict,
    pub strict_pareto_dominance: bool,
    pub determinism_verified: bool,
    pub report_digest_fnv1a64: String,
}

/// Internal deterministic payload serialized twice to verify Dimension 6 byte-identical determinism.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ParetoCorePayload {
    keyword_metrics: KeywordDominanceMetrics,
    benchmarks: Vec<BenchmarkParetoResult>,
    aggregate_omega_bytes: usize,
    aggregate_legacy_bytes: usize,
    aggregate_byte_reduction_bps: u32,
    aggregate_omega_tokens: usize,
    aggregate_legacy_tokens: usize,
    aggregate_token_reduction_bps: u32,
    aggregate_omega_noise: usize,
    aggregate_legacy_noise: usize,
    bitwidth_metrics: BitwidthDominanceMetrics,
}

// ============================================================================
// Canonical Benchmark Suite
// ============================================================================

/// Returns the 4 canonical Gift Ω vs Gift v1.0 Legacy benchmark pairs:
/// 1. `Vault` double-entry conservation entity
/// 2. `classify_tier` string/arithmetic rule
/// 3. `fee` chained-inequality rule
/// 4. `Audit` port/bind boundary
pub fn canonical_pareto_benchmark_pairs() -> Vec<BenchmarkPair> {
    vec![
        BenchmarkPair {
            id: "vault_conservation".to_string(),
            title: "Vault Double-Entry Conservation Entity".to_string(),
            kind: BenchmarkKind::StatefulDesignDst,
            entry_fn: None,
            omega_source: [
                "Vault:",
                "  buyer = 100, seller = 0",
                "  always buyer >= 0",
                "  keep buyer + seller",
                "  never buyer < 0",
                "",
                "  pay(amt) when 0 < amt <= buyer:",
                "    buyer -= amt",
                "    seller += amt",
            ]
            .join("\n"),
            legacy_source: [
                "module app.vault;",
                "",
                "design Vault {",
                "  state buyer: Int = 100;",
                "  state seller: Int = 0;",
                "",
                "  on Pay(amt: Int) when 0 < amt && amt <= buyer {",
                "    buyer = buyer -? amt;",
                "    seller = seller +? amt;",
                "  }",
                "",
                "  spec must buyer >= 0;",
                "  spec conserves buyer + seller;",
                "  spec forbid buyer < 0;",
                "}",
            ]
            .join("\n"),
        },
        BenchmarkPair {
            id: "classify_tier_rule".to_string(),
            title: "classify_tier String & Arithmetic Rule".to_string(),
            kind: BenchmarkKind::ExecutableRuleVm,
            entry_fn: Some("main".to_string()),
            omega_source: [
                "classify_tier(tier) =",
                "  when tier == \"vip\": 250",
                "  else when tier != \"blocked\": 100",
                "  else: 0",
                "",
                "main() = classify_tier(\"vip\") + classify_tier(\"regular\") + classify_tier(\"blocked\")",
            ]
            .join("\n"),
            legacy_source: [
                "module app.tier;",
                "",
                "fn classify_tier(tier: String) -> Int {",
                "  if tier == \"vip\" {",
                "    250",
                "  } else {",
                "    if tier != \"blocked\" {",
                "      100",
                "    } else {",
                "      0",
                "    }",
                "  }",
                "}",
                "",
                "fn main() -> Int {",
                "  classify_tier(\"vip\") +? classify_tier(\"regular\") +? classify_tier(\"blocked\")",
                "}",
            ]
            .join("\n"),
        },
        BenchmarkPair {
            id: "fee_chained_inequality".to_string(),
            title: "fee Chained-Inequality & Checked Arithmetic Rule".to_string(),
            kind: BenchmarkKind::ExecutableRuleVm,
            entry_fn: Some("main".to_string()),
            omega_source: [
                "fee(x, y) =",
                "  s = x + y",
                "  q = s / 2",
                "  r = s % 2",
                "  scaled = q * 3 - r",
                "  when 10 < scaled <= 100: scaled",
                "  else: 0",
                "",
                "main() = fee(15, 20)",
            ]
            .join("\n"),
            legacy_source: [
                "module app.fee;",
                "",
                "fn fee(x: Int, y: Int) -> Int {",
                "  let s = x +? y;",
                "  let q = s /? 2;",
                "  let r = s %? 2;",
                "  let scaled = q *? 3 -? r;",
                "  if 10 < scaled && scaled <= 100 {",
                "    scaled",
                "  } else {",
                "    0",
                "  }",
                "}",
                "",
                "fn main() -> Int {",
                "  fee(15, 20)",
                "}",
            ]
            .join("\n"),
        },
        BenchmarkPair {
            id: "audit_port_bind".to_string(),
            title: "Audit Port/Bind World Boundary".to_string(),
            kind: BenchmarkKind::PortBindVm,
            entry_fn: Some("main".to_string()),
            omega_source: [
                "port Audit:",
                "  log(code: Int) -> Int",
                "",
                "bind Audit:",
                "  log(code) = code + 10",
                "",
                "main() = Audit.log(25)",
            ]
            .join("\n"),
            legacy_source: [
                "module app.audit;",
                "",
                "effect Audit {",
                "  fn log(code: Int) -> Int;",
                "}",
                "",
                "handle Audit {",
                "  fn log(code: Int) -> Int {",
                "    code +? 10",
                "  }",
                "}",
                "",
                "fn main() -> Int {",
                "  perform Audit.log(25)",
                "}",
            ]
            .join("\n"),
        },
    ]
}

// ============================================================================
// Quantitative Source Analyzers (Language-Agnostic, Deterministic)
// ============================================================================

/// Counts non-whitespace lexical tokens using a uniform, language-agnostic
/// scanner so Gift Ω and Gift v1.0 Legacy are measured on identical footing.
///
/// Skips whitespace and line comments (`//` and `#`), treats string literals as
/// single tokens, groups multi-character operators (`+?`, `-?`, `*?`, `/?`,
/// `%?`, `<=`, `>=`, `==`, `!=`, `&&`, `||`, `->`, `=>`, `+=`, `-=`, `*=`,
/// `|>`, `..`, `::`), and groups identifiers/numbers as single tokens.
pub fn count_non_whitespace_tokens(source: &str) -> usize {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut count = 0usize;

    while i < len {
        let ch = bytes[i];
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Skip line comments (`//` or `#`).
        if ch == b'#' || (ch == b'/' && i + 1 < len && bytes[i + 1] == b'/') {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // String literal counts as 1 token.
        if ch == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            count += 1;
            continue;
        }
        // Identifier or keyword.
        if ch.is_ascii_alphabetic() || ch == b'_' {
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            count += 1;
            continue;
        }
        // Numeric literal.
        if ch.is_ascii_digit() {
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            count += 1;
            continue;
        }
        // Two-character operators.
        if i + 1 < len {
            let pair = (ch, bytes[i + 1]);
            let is_two = matches!(
                pair,
                (b'+', b'?')
                    | (b'-', b'?')
                    | (b'*', b'?')
                    | (b'/', b'?')
                    | (b'%', b'?')
                    | (b'<', b'=')
                    | (b'>', b'=')
                    | (b'=', b'=')
                    | (b'!', b'=')
                    | (b'&', b'&')
                    | (b'|', b'|')
                    | (b'-', b'>')
                    | (b'=', b'>')
                    | (b'+', b'=')
                    | (b'-', b'=')
                    | (b'*', b'=')
                    | (b'|', b'>')
                    | (b'.', b'.')
                    | (b':', b':')
            );
            if is_two {
                i += 2;
                count += 1;
                continue;
            }
        }
        // Single-character punctuation/operator.
        i += 1;
        count += 1;
    }

    count
}

/// Counts occurrences of the 12 tracked surface noise tokens outside string
/// literals and comments:
/// `@`, `;`, `+?`, `-?`, `*?`, `let`, `var`, `fn`, `design`, `spec`, `perform`, `with`.
pub fn count_surface_noise(source: &str) -> SurfaceNoiseBreakdown {
    let mut by_token: BTreeMap<String, usize> = BTreeMap::new();
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let ch = bytes[i];
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Skip line comments (`//` or `#`).
        if ch == b'#' || (ch == b'/' && i + 1 < len && bytes[i + 1] == b'/') {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Skip string literals so quoted text never triggers false positives.
        if ch == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Identifier / keyword noise tokens.
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &source[start..i];
            if NOISE_WORDS.contains(&word) {
                *by_token.entry(word.to_string()).or_insert(0) += 1;
            }
            continue;
        }
        // Two-character symbol noise tokens (`+?`, `-?`, `*?`).
        if i + 1 < len {
            let pair = &source[i..i + 2];
            if NOISE_SYMBOLS.contains(&pair) {
                *by_token.entry(pair.to_string()).or_insert(0) += 1;
                i += 2;
                continue;
            }
        }
        // Single-character symbol noise tokens (`@`, `;`).
        if ch == b'@' || ch == b';' {
            let sym = &source[i..i + 1];
            *by_token.entry(sym.to_string()).or_insert(0) += 1;
            i += 1;
            continue;
        }
        i += 1;
    }

    let total: usize = by_token.values().copied().sum();
    SurfaceNoiseBreakdown { total, by_token }
}

// ============================================================================
// Core Pareto Dominance Verifier
// ============================================================================

/// Executes the full, reproducible 6-dimension Pareto dominance proof comparing
/// **Gift Ω** against **Gift v1.0 Legacy** across all 4 canonical benchmark pairs.
///
/// Runs two independent end-to-end passes to verify byte-identical JSON
/// determinism (Dimension 6) and returns `Err(String)` if any compilation,
/// verification, parity, bit-width, or dominance assertion fails.
pub fn run_omega_pareto_dominance_proof() -> Result<OmegaParetoProofReport, String> {
    let payload_pass_1 = execute_single_pareto_pass()?;
    let payload_pass_2 = execute_single_pareto_pass()?;

    let json_1 = serde_json::to_string_pretty(&payload_pass_1)
        .map_err(|e| format!("failed to serialize Pareto payload (pass 1): {e}"))?;
    let json_2 = serde_json::to_string_pretty(&payload_pass_2)
        .map_err(|e| format!("failed to serialize Pareto payload (pass 2): {e}"))?;

    let determinism_verified = payload_pass_1 == payload_pass_2 && json_1 == json_2;
    let report_digest_fnv1a64 = format!("{:016x}", fnv1a_64(json_1.as_bytes()));

    let dim1_frozen_keywords = payload_pass_1.keyword_metrics.passed;
    let dim2_tokens_and_bytes = !payload_pass_1.benchmarks.is_empty()
        && payload_pass_1
            .benchmarks
            .iter()
            .all(|b| b.token_reduction_bps > 0 && b.byte_reduction_bps > 0);
    let dim3_zero_surface_noise = !payload_pass_1.benchmarks.is_empty()
        && payload_pass_1
            .benchmarks
            .iter()
            .all(|b| b.omega_noise.total == 0 && b.legacy_noise.total > 0);
    let dim4_verification_parity = !payload_pass_1.benchmarks.is_empty()
        && payload_pass_1.benchmarks.iter().all(|b| b.bit_exact_parity);
    let dim5_bitwidth_memory_savings = payload_pass_1.bitwidth_metrics.passed;
    let dim6_byte_identical_determinism = determinism_verified;

    let dimensions = SixDimensionVerdict {
        dim1_frozen_keywords,
        dim2_tokens_and_bytes,
        dim3_zero_surface_noise,
        dim4_verification_parity,
        dim5_bitwidth_memory_savings,
        dim6_byte_identical_determinism,
    };

    let strict_pareto_dominance = dimensions.all_passed()
        && payload_pass_1
            .benchmarks
            .iter()
            .all(|b| b.strictly_dominates);

    if !strict_pareto_dominance {
        return Err(format!(
            "Gift Omega Pareto dominance proof failed: dimensions={dimensions:?}"
        ));
    }

    Ok(OmegaParetoProofReport {
        keyword_metrics: payload_pass_1.keyword_metrics,
        benchmarks: payload_pass_1.benchmarks,
        aggregate_omega_bytes: payload_pass_1.aggregate_omega_bytes,
        aggregate_legacy_bytes: payload_pass_1.aggregate_legacy_bytes,
        aggregate_byte_reduction_bps: payload_pass_1.aggregate_byte_reduction_bps,
        aggregate_omega_tokens: payload_pass_1.aggregate_omega_tokens,
        aggregate_legacy_tokens: payload_pass_1.aggregate_legacy_tokens,
        aggregate_token_reduction_bps: payload_pass_1.aggregate_token_reduction_bps,
        aggregate_omega_noise: payload_pass_1.aggregate_omega_noise,
        aggregate_legacy_noise: payload_pass_1.aggregate_legacy_noise,
        bitwidth_metrics: payload_pass_1.bitwidth_metrics,
        dimensions,
        strict_pareto_dominance,
        determinism_verified,
        report_digest_fnv1a64,
    })
}

fn execute_single_pareto_pass() -> Result<ParetoCorePayload, String> {
    // Dimension 1: Frozen global keywords (12 vs 30, exact 6000 bps reduction).
    let keyword_metrics = evaluate_keyword_dominance();

    let pairs = canonical_pareto_benchmark_pairs();
    let mut benchmarks = Vec::with_capacity(pairs.len());
    let mut entity_reports = Vec::new();

    let mut aggregate_omega_bytes = 0usize;
    let mut aggregate_legacy_bytes = 0usize;
    let mut aggregate_omega_tokens = 0usize;
    let mut aggregate_legacy_tokens = 0usize;
    let mut aggregate_omega_noise = 0usize;
    let mut aggregate_legacy_noise = 0usize;

    for pair in &pairs {
        let (result, maybe_layout) = evaluate_benchmark_pair(pair)?;
        aggregate_omega_bytes = aggregate_omega_bytes.saturating_add(result.omega_bytes);
        aggregate_legacy_bytes = aggregate_legacy_bytes.saturating_add(result.legacy_bytes);
        aggregate_omega_tokens = aggregate_omega_tokens.saturating_add(result.omega_tokens);
        aggregate_legacy_tokens = aggregate_legacy_tokens.saturating_add(result.legacy_tokens);
        aggregate_omega_noise = aggregate_omega_noise.saturating_add(result.omega_noise.total);
        aggregate_legacy_noise = aggregate_legacy_noise.saturating_add(result.legacy_noise.total);
        benchmarks.push(result);
        if let Some(layout) = maybe_layout {
            entity_reports.push(layout);
        }
    }

    let min_memory_saved_bps = entity_reports
        .iter()
        .map(|r| r.memory_saved_bps)
        .min()
        .unwrap_or(0);
    let bitwidth_passed =
        !entity_reports.is_empty() && min_memory_saved_bps >= MIN_BOUNDED_ENTITY_MEMORY_SAVED_BPS;

    let bitwidth_metrics = BitwidthDominanceMetrics {
        entity_reports,
        min_memory_saved_bps,
        passed: bitwidth_passed,
    };

    let aggregate_byte_reduction_bps =
        compute_reduction_bps(aggregate_legacy_bytes, aggregate_omega_bytes);
    let aggregate_token_reduction_bps =
        compute_reduction_bps(aggregate_legacy_tokens, aggregate_omega_tokens);

    Ok(ParetoCorePayload {
        keyword_metrics,
        benchmarks,
        aggregate_omega_bytes,
        aggregate_legacy_bytes,
        aggregate_byte_reduction_bps,
        aggregate_omega_tokens,
        aggregate_legacy_tokens,
        aggregate_token_reduction_bps,
        aggregate_omega_noise,
        aggregate_legacy_noise,
        bitwidth_metrics,
    })
}

fn evaluate_keyword_dominance() -> KeywordDominanceMetrics {
    let omega_unique: BTreeSet<&str> = FROZEN_OMEGA_KEYWORDS.iter().copied().collect();
    let legacy_unique: BTreeSet<&str> = FROZEN_KEYWORDS.iter().copied().collect();

    let omega_keywords = omega_unique.len();
    let legacy_keywords = legacy_unique.len();
    let keyword_reduction_bps = compute_reduction_bps(legacy_keywords, omega_keywords);

    let passed = omega_keywords == EXPECTED_OMEGA_KEYWORDS
        && legacy_keywords == EXPECTED_LEGACY_KEYWORDS
        && keyword_reduction_bps == EXPECTED_KEYWORD_REDUCTION_BPS;

    KeywordDominanceMetrics {
        omega_keywords,
        legacy_keywords,
        keyword_reduction_bps,
        passed,
    }
}

fn evaluate_benchmark_pair(
    pair: &BenchmarkPair,
) -> Result<(BenchmarkParetoResult, Option<EntityLayoutReport>), String> {
    // 1. Validate Gift Ω source strictly against the official Gift Ω lexer.
    lex_omega(&pair.omega_source)
        .map_err(|e| format!("[{}] omega_lexer rejected Gift Omega source: {e}", pair.id))?;

    // 2. Measure byte size, non-whitespace token count, and surface noise.
    let omega_bytes = pair.omega_source.len();
    let legacy_bytes = pair.legacy_source.len();
    let byte_reduction_bps = compute_reduction_bps(legacy_bytes, omega_bytes);

    let omega_tokens = count_non_whitespace_tokens(&pair.omega_source);
    let legacy_tokens = count_non_whitespace_tokens(&pair.legacy_source);
    let token_reduction_bps = compute_reduction_bps(legacy_tokens, omega_tokens);

    let omega_noise = count_surface_noise(&pair.omega_source);
    let legacy_noise = count_surface_noise(&pair.legacy_source);

    // 3. Elaborate Gift Ω -> Canonical Gift v1.0 Core.
    let elab = elaborate_omega_to_core(&pair.omega_source)
        .map_err(|e| format!("[{}] Gift Omega elaboration failed: {e}", pair.id))?;

    // 4. Compile both elaborated Gift Ω and Gift v1.0 Legacy through the SAME spine.
    let omega_crate = format!("omega_{}", pair.id);
    let legacy_crate = format!("legacy_{}", pair.id);
    let omega_file = format!("{}.omega.gift", pair.id);
    let legacy_file = format!("{}.legacy.gift", pair.id);

    let omega_build = spine_build_source(&omega_crate, &omega_file, &elab.canonical_core_source)
        .map_err(|diags| {
            format_diags(&format!("[{}] Gift Omega spine build failed", pair.id), &diags)
        })?;
    let legacy_build = spine_build_source(&legacy_crate, &legacy_file, &pair.legacy_source)
        .map_err(|diags| {
            format_diags(
                &format!("[{}] Gift v1.0 legacy spine build failed", pair.id),
                &diags,
            )
        })?;

    let omega_wall2_designs_verified = omega_build.check_report.wall2_designs_verified;
    let legacy_wall2_designs_verified = legacy_build.check_report.wall2_designs_verified;
    let stages_match =
        omega_build.check_report.stages_passed == legacy_build.check_report.stages_passed;
    let wall2_match = omega_wall2_designs_verified == legacy_wall2_designs_verified;

    // 5. Execute DST (for stateful designs) or `gift-vm` (for rules & ports) on BOTH.
    let (
        omega_dst_all_invariants_held,
        legacy_dst_all_invariants_held,
        omega_dst_transitions_executed,
        legacy_dst_transitions_executed,
        omega_vm_result,
        legacy_vm_result,
        exec_parity,
        maybe_layout,
    ) = match pair.kind {
        BenchmarkKind::StatefulDesignDst => {
            let omega_dst = verify_and_simulate_design_spine(
                &omega_file,
                &elab.canonical_core_source,
                DEFAULT_PARETO_DST_SEEDS,
                DEFAULT_PARETO_DST_STEPS,
            )
            .map_err(|diags| {
                format_diags(&format!("[{}] Gift Omega DST failed", pair.id), &diags)
            })?;
            let legacy_dst = verify_and_simulate_design_spine(
                &legacy_file,
                &pair.legacy_source,
                DEFAULT_PARETO_DST_SEEDS,
                DEFAULT_PARETO_DST_STEPS,
            )
            .map_err(|diags| {
                format_diags(&format!("[{}] Gift v1.0 legacy DST failed", pair.id), &diags)
            })?;

            // Dimension 5: synthesize padding-optimal machine layout from proven intervals.
            let field_intervals: Vec<(String, ValueInterval)> = elab
                .field_intervals
                .iter()
                .map(|(name, lo, hi)| {
                    let short_name = name
                        .rsplit_once('.')
                        .map_or_else(|| name.clone(), |(_, field)| field.to_string());
                    (short_name, ValueInterval::new(*lo, *hi))
                })
                .collect();
            let entity_name = elab
                .field_intervals
                .first()
                .and_then(|(name, _, _)| name.split_once('.').map(|(e, _)| e))
                .unwrap_or(&pair.id);
            let layout = synthesize_entity_layout(entity_name, &field_intervals, None);

            let dst_parity = omega_wall2_designs_verified >= 1
                && omega_dst.all_invariants_held
                && legacy_dst.all_invariants_held
                && omega_dst.designs_simulated == legacy_dst.designs_simulated
                && omega_dst.total_transitions_executed == legacy_dst.total_transitions_executed;

            (
                Some(omega_dst.all_invariants_held),
                Some(legacy_dst.all_invariants_held),
                Some(omega_dst.total_transitions_executed),
                Some(legacy_dst.total_transitions_executed),
                None,
                None,
                dst_parity,
                Some(layout),
            )
        }
        BenchmarkKind::ExecutableRuleVm | BenchmarkKind::PortBindVm => {
            let entry = pair.entry_fn.as_deref().unwrap_or("main");
            let omega_vm = spine_run_source(&omega_file, &elab.canonical_core_source, entry)
                .map_err(|diags| {
                    format_diags(&format!("[{}] Gift Omega VM run failed", pair.id), &diags)
                })?;
            let legacy_vm = spine_run_source(&legacy_file, &pair.legacy_source, entry).map_err(
                |diags| {
                    format_diags(
                        &format!("[{}] Gift v1.0 legacy VM run failed", pair.id),
                        &diags,
                    )
                },
            )?;

            let vm_parity = omega_vm.value == legacy_vm.value
                && omega_vm.fuel_used <= omega_vm.wcf_upper
                && legacy_vm.fuel_used <= legacy_vm.wcf_upper;

            (
                None,
                None,
                None,
                None,
                Some(format!("{:?}", omega_vm.value)),
                Some(format!("{:?}", legacy_vm.value)),
                vm_parity,
                None,
            )
        }
    };

    let bit_exact_parity = stages_match && wall2_match && exec_parity;
    let strictly_dominates = byte_reduction_bps > 0
        && token_reduction_bps > 0
        && omega_noise.total == 0
        && legacy_noise.total > 0
        && bit_exact_parity;

    Ok((
        BenchmarkParetoResult {
            id: pair.id.clone(),
            title: pair.title.clone(),
            kind: pair.kind,
            omega_bytes,
            legacy_bytes,
            byte_reduction_bps,
            omega_tokens,
            legacy_tokens,
            token_reduction_bps,
            omega_noise,
            legacy_noise,
            omega_wall2_designs_verified,
            legacy_wall2_designs_verified,
            omega_dst_all_invariants_held,
            legacy_dst_all_invariants_held,
            omega_dst_transitions_executed,
            legacy_dst_transitions_executed,
            omega_vm_result,
            legacy_vm_result,
            bit_exact_parity,
            strictly_dominates,
        },
        maybe_layout,
    ))
}

/// Computes reduction in basis points (`0..=10_000`) from `baseline` to `candidate`.
fn compute_reduction_bps(baseline: usize, candidate: usize) -> u32 {
    if baseline == 0 || candidate >= baseline {
        return 0;
    }
    let delta = (baseline - candidate) as u128;
    ((delta * 10_000) / (baseline as u128)) as u32
}

/// Deterministic 64-bit FNV-1a digest over canonical UTF-8 report bytes.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

fn format_diags(prefix: &str, diags: &[UnifiedDiagnostic]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{prefix}:");
    for diag in diags {
        out.push_str(&diag.render_human());
    }
    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::omega_bitwidth_synth::OptimalRustInt;

    #[test]
    fn pareto_dominance_proof_passes_all_six_dimensions() {
        let report = run_omega_pareto_dominance_proof()
            .expect("Gift Omega Pareto dominance proof must pass all 6 dimensions");

        assert!(report.strict_pareto_dominance);
        assert!(report.dimensions.all_passed());
        assert!(report.dimensions.dim1_frozen_keywords);
        assert!(report.dimensions.dim2_tokens_and_bytes);
        assert!(report.dimensions.dim3_zero_surface_noise);
        assert!(report.dimensions.dim4_verification_parity);
        assert!(report.dimensions.dim5_bitwidth_memory_savings);
        assert!(report.dimensions.dim6_byte_identical_determinism);
        assert!(report.determinism_verified);
        assert_eq!(report.benchmarks.len(), 4);
        assert_eq!(report.aggregate_omega_noise, 0);
        assert!(report.aggregate_legacy_noise > 0);
        assert!(report.aggregate_token_reduction_bps > 0);
        assert!(report.aggregate_byte_reduction_bps > 0);
        assert_eq!(report.report_digest_fnv1a64.len(), 16);
    }

    #[test]
    fn frozen_keyword_budget_is_12_vs_30_exact_6000_bps() {
        let metrics = evaluate_keyword_dominance();
        assert_eq!(metrics.omega_keywords, 12);
        assert_eq!(metrics.legacy_keywords, 30);
        assert_eq!(metrics.keyword_reduction_bps, 6_000);
        assert!(metrics.passed);
    }

    #[test]
    fn surface_noise_detector_counts_legacy_and_ignores_strings_and_comments() {
        let legacy = r#"
            // @ ; let var fn design spec perform with +? -? *?
            # @ ; let var fn
            design Ledger {
                let x = 1 +? 2 -? 3 *? 4;
                var y = perform Audit.log(x);
                spec must x >= 0;
            }
            fn helper() -> Int with Audit { 0 }
        "#;
        let breakdown = count_surface_noise(legacy);
        assert_eq!(breakdown.by_token.get("design"), Some(&1));
        assert_eq!(breakdown.by_token.get("let"), Some(&1));
        assert_eq!(breakdown.by_token.get("var"), Some(&1));
        assert_eq!(breakdown.by_token.get("fn"), Some(&1));
        assert_eq!(breakdown.by_token.get("spec"), Some(&1));
        assert_eq!(breakdown.by_token.get("perform"), Some(&1));
        assert_eq!(breakdown.by_token.get("with"), Some(&1));
        assert_eq!(breakdown.by_token.get("+?"), Some(&1));
        assert_eq!(breakdown.by_token.get("-?"), Some(&1));
        assert_eq!(breakdown.by_token.get("*?"), Some(&1));
        assert_eq!(breakdown.by_token.get(";"), Some(&3));
        assert_eq!(breakdown.total, 13);

        let clean_omega = r#"
            # comments with @ ; let var fn design spec perform with +? -? *?
            label() = "@ ; let var fn design spec perform with +? -? *?"
        "#;
        let clean = count_surface_noise(clean_omega);
        assert_eq!(clean.total, 0);
        assert!(clean.by_token.is_empty());
    }

    #[test]
    fn each_canonical_benchmark_has_strict_token_byte_and_parity_dominance() {
        let report = run_omega_pareto_dominance_proof()
            .expect("canonical Pareto proof must succeed");

        let by_id: BTreeMap<&str, &BenchmarkParetoResult> = report
            .benchmarks
            .iter()
            .map(|b| (b.id.as_str(), b))
            .collect();

        let vault = by_id["vault_conservation"];
        assert!(vault.strictly_dominates);
        assert!(vault.omega_tokens < vault.legacy_tokens);
        assert!(vault.omega_bytes < vault.legacy_bytes);
        assert_eq!(vault.omega_noise.total, 0);
        assert!(vault.legacy_noise.total > 0);
        assert_eq!(vault.omega_wall2_designs_verified, 1);
        assert_eq!(vault.legacy_wall2_designs_verified, 1);
        assert_eq!(vault.omega_dst_all_invariants_held, Some(true));
        assert_eq!(vault.legacy_dst_all_invariants_held, Some(true));
        assert_eq!(
            vault.omega_dst_transitions_executed,
            Some(DEFAULT_PARETO_DST_SEEDS * DEFAULT_PARETO_DST_STEPS)
        );
        assert!(vault.bit_exact_parity);

        let tier = by_id["classify_tier_rule"];
        assert!(tier.strictly_dominates);
        assert_eq!(tier.omega_vm_result.as_deref(), Some("Int(350)"));
        assert_eq!(tier.legacy_vm_result.as_deref(), Some("Int(350)"));
        assert!(tier.bit_exact_parity);

        let fee = by_id["fee_chained_inequality"];
        assert!(fee.strictly_dominates);
        assert_eq!(fee.omega_vm_result.as_deref(), Some("Int(50)"));
        assert_eq!(fee.legacy_vm_result.as_deref(), Some("Int(50)"));
        assert!(fee.bit_exact_parity);

        let audit = by_id["audit_port_bind"];
        assert!(audit.strictly_dominates);
        assert_eq!(audit.omega_vm_result.as_deref(), Some("Int(35)"));
        assert_eq!(audit.legacy_vm_result.as_deref(), Some("Int(35)"));
        assert!(audit.bit_exact_parity);
    }

    #[test]
    fn bitwidth_synthesis_achieves_at_least_7500_bps_on_vault_entity() {
        let report = run_omega_pareto_dominance_proof()
            .expect("canonical Pareto proof must succeed");

        assert!(report.bitwidth_metrics.passed);
        assert!(report.bitwidth_metrics.min_memory_saved_bps >= MIN_BOUNDED_ENTITY_MEMORY_SAVED_BPS);
        assert_eq!(report.bitwidth_metrics.entity_reports.len(), 1);

        let vault_layout = &report.bitwidth_metrics.entity_reports[0];
        assert_eq!(vault_layout.entity_name, "Vault");
        assert_eq!(vault_layout.naive_i64_bytes, 16);
        assert_eq!(vault_layout.optimal_packed_bytes, 2);
        assert_eq!(vault_layout.memory_saved_bps, 8_750);
        assert!(
            vault_layout
                .fields
                .iter()
                .all(|f| f.rust_ty == OptimalRustInt::U8)
        );
    }

    #[test]
    fn pareto_proof_report_json_is_byte_identical_across_repeated_runs() {
        let r1 = run_omega_pareto_dominance_proof().expect("first run must succeed");
        let r2 = run_omega_pareto_dominance_proof().expect("second run must succeed");

        assert_eq!(r1, r2);
        assert_eq!(r1.report_digest_fnv1a64, r2.report_digest_fnv1a64);

        let j1 = serde_json::to_string_pretty(&r1).expect("serialize r1");
        let j2 = serde_json::to_string_pretty(&r2).expect("serialize r2");
        assert_eq!(j1, j2);
    }
}
