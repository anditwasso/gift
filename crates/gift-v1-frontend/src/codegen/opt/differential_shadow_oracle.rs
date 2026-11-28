// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)

//! Differential Shadow Verification & Cross-Project Comparison Oracle for Gift / Rust-0.
//!
//! Systematically evaluates an external legacy project's test corpus or trace log against
//! a lifted Gift / Rust-0 implementation using strictly deterministic integer arithmetic
//! (basis points `0..=10000`, zero floating-point operations) and ordered collections
//! (`BTreeMap` / `BTreeSet` exclusively).
//!
//! Each shadow case is classified into one of three mutually exclusive outcomes:
//!
//!   **Exact behavioral match**: Legacy and Gift / Rust-0 produce identical outputs with
//!    no crash, no static rejection, and no defect flagged.
//!
//!   **Static defect catch**: Legacy panicked, errored, overflowed, or corrupted state
//!    while Gift statically rejected or prevented the defect via an invariant or type bound.
//!
//!   **Behavioral divergence**: Outputs disagree (or Gift rejected a valid legacy case)
//!    without a documented static defect catch, setting `verdict_pass = false`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};

/// Basis-points denominator (`10_000` bps = `100.00%`).
pub const BPS_SCALE: u16 = 10_000;

/// Canonical defect taxonomy caught statically or prevented by Gift / Rust-0 invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DefectCategory {
    IntegerOverflow,
    OutOfBoundsAccess,
    UnhandledStateTransition,
    NullOrNilDereference,
    NonDeterministicIteration,
    UnboundedResourceGrowth,
    UnsafeFfiBoundary,
}

impl DefectCategory {
    /// All canonical defect categories in deterministic declaration order.
    pub const ALL: [Self; 7] = [
        Self::IntegerOverflow,
        Self::OutOfBoundsAccess,
        Self::UnhandledStateTransition,
        Self::NullOrNilDereference,
        Self::NonDeterministicIteration,
        Self::UnboundedResourceGrowth,
        Self::UnsafeFfiBoundary,
    ];

    /// Stable canonical string identifier used as map keys in `defects_by_category`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IntegerOverflow => "IntegerOverflow",
            Self::OutOfBoundsAccess => "OutOfBoundsAccess",
            Self::UnhandledStateTransition => "UnhandledStateTransition",
            Self::NullOrNilDereference => "NullOrNilDereference",
            Self::NonDeterministicIteration => "NonDeterministicIteration",
            Self::UnboundedResourceGrowth => "UnboundedResourceGrowth",
            Self::UnsafeFfiBoundary => "UnsafeFfiBoundary",
        }
    }

    /// Human-readable engineering summary of the defect class.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::IntegerOverflow => "Checked or bounded arithmetic prevented silent wrap/overflow",
            Self::OutOfBoundsAccess => {
                "Index bound or slice length proof prevented out-of-bounds read/write"
            }
            Self::UnhandledStateTransition => {
                "Exhaustive typestate/FSM transition check prevented illegal state"
            }
            Self::NullOrNilDereference => {
                "Non-null option/typestate invariant prevented nil dereference"
            }
            Self::NonDeterministicIteration => {
                "Ordered collection invariant eliminated non-deterministic iteration"
            }
            Self::UnboundedResourceGrowth => {
                "Bounded capacity invariant prevented unbounded memory/queue growth"
            }
            Self::UnsafeFfiBoundary => {
                "Safe zone boundary prevented unchecked raw pointer/FFI access"
            }
        }
    }
}

impl fmt::Display for DefectCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Single differential shadow test case comparing a legacy execution against Gift / Rust-0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowCase {
    pub case_id: String,
    pub domain: String,
    pub input_summary: String,
    pub legacy_output: String,
    pub gift_rust0_output: String,
    pub legacy_panicked_or_errored: bool,
    pub gift_rejected_statically: bool,
    pub defect_caught: Option<DefectCategory>,
}

/// Mutually exclusive outcome of classifying a single [`ShadowCase`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CaseOutcome {
    /// Legacy and Gift / Rust-0 produced identical outputs with no crash or static defect.
    ExactMatch,
    /// Legacy crashed/errored/corrupted state while Gift statically rejected or prevented it.
    StaticDefectCatch,
    /// Outputs diverged without a static defect catch, or Gift falsely rejected valid input.
    BehavioralDivergence,
}

/// Structural code footprint comparison between a legacy implementation and its lifted Gift form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeMetricComparison {
    pub legacy_loc: usize,
    pub gift_loc: usize,
    pub legacy_tokens: usize,
    pub gift_tokens: usize,
    pub legacy_branches: usize,
    pub gift_branches: usize,
}

impl CodeMetricComparison {
    /// Deterministic integer LOC reduction in basis points (`0..=10000`).
    /// Returns `0` when `legacy_loc == 0` or `gift_loc >= legacy_loc`.
    #[must_use]
    pub fn loc_reduction_bps(&self) -> u16 {
        reduction_to_bps(self.legacy_loc, self.gift_loc)
    }

    /// Deterministic integer token reduction in basis points (`0..=10000`).
    /// Returns `0` when `legacy_tokens == 0` or `gift_tokens >= legacy_tokens`.
    #[must_use]
    pub fn token_reduction_bps(&self) -> u16 {
        reduction_to_bps(self.legacy_tokens, self.gift_tokens)
    }

    /// Deterministic integer branch-count reduction in basis points (`0..=10000`).
    /// Returns `0` when `legacy_branches == 0` or `gift_branches >= legacy_branches`.
    #[must_use]
    pub fn branch_reduction_bps(&self) -> u16 {
        reduction_to_bps(self.legacy_branches, self.gift_branches)
    }

    /// Signed LOC delta in basis points (positive for reduction, negative for expansion).
    #[must_use]
    pub fn signed_loc_reduction_bps(&self) -> i64 {
        signed_reduction_to_bps(self.legacy_loc, self.gift_loc)
    }

    /// Signed token delta in basis points (positive for reduction, negative for expansion).
    #[must_use]
    pub fn signed_token_reduction_bps(&self) -> i64 {
        signed_reduction_to_bps(self.legacy_tokens, self.gift_tokens)
    }

    /// Signed branch delta in basis points (positive for reduction, negative for expansion).
    #[must_use]
    pub fn signed_branch_reduction_bps(&self) -> i64 {
        signed_reduction_to_bps(self.legacy_branches, self.gift_branches)
    }
}

/// Complete differential shadow verification report for a single lifted project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowOracleReport {
    pub project_name: String,
    pub total_cases: usize,
    pub exact_match_cases: usize,
    pub static_defect_catches: usize,
    pub behavioral_divergences: usize,
    pub equivalence_bps: u16, // 0..=10000
    pub defects_by_category: BTreeMap<String, usize>,
    pub metrics: CodeMetricComparison,
    pub divergence_ids: Vec<String>,
    pub verdict_pass: bool,
}

/// Per-domain aggregate summary for multi-domain shadow corpora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainShadowSummary {
    pub domain: String,
    pub total_cases: usize,
    pub exact_match_cases: usize,
    pub static_defect_catches: usize,
    pub behavioral_divergences: usize,
    pub equivalence_bps: u16,
}

/// Computes a deterministic integer ratio in basis points (`0..=10000`) using half-up rounding.
#[must_use]
pub fn ratio_to_bps(numerator: usize, denominator: usize) -> u16 {
    if denominator == 0 {
        return 0;
    }
    let scale = u128::from(BPS_SCALE);
    let num = (numerator.min(denominator)) as u128;
    let den = denominator as u128;
    let rounded = (num.saturating_mul(scale).saturating_add(den / 2)) / den;
    let clamped = rounded.min(scale);
    clamped as u16
}

/// Computes non-negative reduction in basis points (`0..=10000`) from `legacy` to `gift`.
/// Returns `0` if `legacy == 0` or `gift >= legacy`.
#[must_use]
pub fn reduction_to_bps(legacy: usize, gift: usize) -> u16 {
    if legacy == 0 || gift >= legacy {
        return 0;
    }
    ratio_to_bps(legacy - gift, legacy)
}

/// Computes signed reduction in basis points (positive = smaller Gift footprint,
/// negative = larger Gift footprint). Returns `0` when `legacy == 0`.
#[must_use]
pub fn signed_reduction_to_bps(legacy: usize, gift: usize) -> i64 {
    if legacy == 0 {
        return 0;
    }
    let scale = u128::from(BPS_SCALE);
    let den = legacy as u128;
    if legacy >= gift {
        let diff = (legacy - gift) as u128;
        let rounded = (diff.saturating_mul(scale).saturating_add(den / 2)) / den;
        rounded.min(i64::MAX as u128) as i64
    } else {
        let diff = (gift - legacy) as u128;
        let rounded = (diff.saturating_mul(scale).saturating_add(den / 2)) / den;
        let mag = rounded.min(i64::MAX as u128) as i64;
        -mag
    }
}

/// Formats an unsigned basis-points value (`0..=10000`) as a fixed two-decimal percentage string
/// (e.g., `9850` -> `"98.50%"`, `10000` -> `"100.00%"`) without floating-point arithmetic.
#[must_use]
pub fn format_bps_percent(bps: u16) -> String {
    let whole = bps / 100;
    let frac = bps % 100;
    format!("{whole}.{frac:02}%")
}

/// Formats a signed basis-points value as a fixed two-decimal percentage string
/// (e.g., `4250` -> `"+42.50%"`, `-1500` -> `"-15.00%"`, `0` -> `"0.00%"`).
#[must_use]
pub fn format_signed_bps_percent(bps: i64) -> String {
    if bps == 0 {
        return "0.00%".to_owned();
    }
    let sign = if bps > 0 { "+" } else { "-" };
    let abs = bps.unsigned_abs();
    let whole = abs / 100;
    let frac = abs % 100;
    format!("{sign}{whole}.{frac:02}%")
}

/// Classifies a single [`ShadowCase`] into an exact match, static defect catch, or divergence.
///
/// Classification rules:
///
///   **ExactMatch**: neither side crashed/rejected, no defect was flagged, and outputs match.
///
///   **StaticDefectCatch**: Gift statically rejected an erroneous/defective legacy case
///    (`gift_rejected_statically && (legacy_panicked_or_errored || defect_caught.is_some())`).
///    A self-attested `defect_caught: Some(...)` without `gift_rejected_statically == true`
///    is never accepted as a static catch.
///
///   **BehavioralDivergence**: any remaining mismatch (including `legacy_output != gift_rust0_output`
///    when `!gift_rejected_statically`), unexplained legacy crash, or false static rejection of
///    a valid legacy case.
#[must_use]
pub fn classify_shadow_case(case: &ShadowCase) -> CaseOutcome {
    if !case.legacy_panicked_or_errored
        && !case.gift_rejected_statically
        && case.defect_caught.is_none()
        && case.legacy_output == case.gift_rust0_output
    {
        return CaseOutcome::ExactMatch;
    }

    if case.gift_rejected_statically
        && (case.legacy_panicked_or_errored || case.defect_caught.is_some())
    {
        CaseOutcome::StaticDefectCatch
    } else {
        CaseOutcome::BehavioralDivergence
    }
}

/// Evaluates an entire differential shadow corpus against a lifted Gift / Rust-0 implementation.
#[must_use]
pub fn evaluate_shadow_corpus(
    project_name: &str,
    cases: &[ShadowCase],
    metrics: CodeMetricComparison,
) -> ShadowOracleReport {
    let total_cases = cases.len();
    let mut exact_match_cases: usize = 0;
    let mut static_defect_catches: usize = 0;
    let mut behavioral_divergences: usize = 0;
    let mut defects_by_category: BTreeMap<String, usize> = BTreeMap::new();
    let mut divergence_ids: Vec<String> = Vec::new();

    for case in cases {
        match classify_shadow_case(case) {
            CaseOutcome::ExactMatch => {
                exact_match_cases += 1;
            }
            CaseOutcome::StaticDefectCatch => {
                static_defect_catches += 1;
                if let Some(category) = case.defect_caught {
                    let count = defects_by_category
                        .entry(category.as_str().to_owned())
                        .or_insert(0);
                    *count += 1;
                }
            }
            CaseOutcome::BehavioralDivergence => {
                behavioral_divergences += 1;
                divergence_ids.push(case.case_id.clone());
            }
        }
    }

    let verified_cases = exact_match_cases.saturating_add(static_defect_catches);
    let equivalence_bps = ratio_to_bps(verified_cases, total_cases);
    let verdict_pass = total_cases > 0 && behavioral_divergences == 0;

    ShadowOracleReport {
        project_name: project_name.to_owned(),
        total_cases,
        exact_match_cases,
        static_defect_catches,
        behavioral_divergences,
        equivalence_bps,
        defects_by_category,
        metrics,
        divergence_ids,
        verdict_pass,
    }
}

/// Computes deterministic per-domain breakdown statistics over a corpus using `BTreeMap`.
#[must_use]
pub fn evaluate_domain_breakdown(cases: &[ShadowCase]) -> BTreeMap<String, DomainShadowSummary> {
    let mut by_domain: BTreeMap<String, DomainShadowSummary> = BTreeMap::new();

    for case in cases {
        let entry = by_domain
            .entry(case.domain.clone())
            .or_insert_with(|| DomainShadowSummary {
                domain: case.domain.clone(),
                total_cases: 0,
                exact_match_cases: 0,
                static_defect_catches: 0,
                behavioral_divergences: 0,
                equivalence_bps: 0,
            });

        entry.total_cases += 1;
        match classify_shadow_case(case) {
            CaseOutcome::ExactMatch => entry.exact_match_cases += 1,
            CaseOutcome::StaticDefectCatch => entry.static_defect_catches += 1,
            CaseOutcome::BehavioralDivergence => entry.behavioral_divergences += 1,
        }
    }

    for summary in by_domain.values_mut() {
        let verified = summary
            .exact_match_cases
            .saturating_add(summary.static_defect_catches);
        summary.equivalence_bps = ratio_to_bps(verified, summary.total_cases);
    }

    by_domain
}

/// Returns the deduplicated, deterministically sorted set of defect categories observed
/// across a slice of shadow cases.
#[must_use]
pub fn observed_defect_categories(cases: &[ShadowCase]) -> BTreeSet<DefectCategory> {
    let mut observed = BTreeSet::new();
    for case in cases {
        if classify_shadow_case(case) == CaseOutcome::StaticDefectCatch
            && let Some(category) = case.defect_caught
        {
            observed.insert(category);
        }
    }
    observed
}

/// Renders a single-project differential shadow verification scorecard in Markdown.
#[must_use]
pub fn render_shadow_scorecard_markdown(report: &ShadowOracleReport) -> String {
    let mut out = String::new();
    let verdict_label = if report.verdict_pass { "PASS" } else { "FAIL" };

    let _ = writeln!(
        out,
        "# Differential Shadow Verification Scorecard: {}",
        report.project_name
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "**Verdict:** `{verdict_label}` | **Equivalence:** `{}` (`{} / {}` bps)",
        format_bps_percent(report.equivalence_bps),
        report.equivalence_bps,
        BPS_SCALE,
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## Corpus Outcomes");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Metric | Count | Share |");
    let _ = writeln!(out, "| :--- | ---: | ---: |");
    let _ = writeln!(out, "| Total Cases | {} | 100.00% |", report.total_cases);
    let _ = writeln!(
        out,
        "| Exact Behavioral Matches | {} | {} |",
        report.exact_match_cases,
        format_bps_percent(ratio_to_bps(report.exact_match_cases, report.total_cases)),
    );
    let _ = writeln!(
        out,
        "| Static Defect Catches | {} | {} |",
        report.static_defect_catches,
        format_bps_percent(ratio_to_bps(
            report.static_defect_catches,
            report.total_cases
        )),
    );
    let _ = writeln!(
        out,
        "| Behavioral Divergences | {} | {} |",
        report.behavioral_divergences,
        format_bps_percent(ratio_to_bps(
            report.behavioral_divergences,
            report.total_cases
        )),
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## Code Footprint Comparison");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Metric | Legacy | Gift / Rust-0 | Reduction (bps) | Delta |"
    );
    let _ = writeln!(out, "| :--- | ---: | ---: | ---: | ---: |");
    let _ = writeln!(
        out,
        "| Lines of Code (LOC) | {} | {} | {} | {} |",
        report.metrics.legacy_loc,
        report.metrics.gift_loc,
        report.metrics.loc_reduction_bps(),
        format_signed_bps_percent(report.metrics.signed_loc_reduction_bps()),
    );
    let _ = writeln!(
        out,
        "| Lexical Tokens | {} | {} | {} | {} |",
        report.metrics.legacy_tokens,
        report.metrics.gift_tokens,
        report.metrics.token_reduction_bps(),
        format_signed_bps_percent(report.metrics.signed_token_reduction_bps()),
    );
    let _ = writeln!(
        out,
        "| Control-Flow Branches | {} | {} | {} | {} |",
        report.metrics.legacy_branches,
        report.metrics.gift_branches,
        report.metrics.branch_reduction_bps(),
        format_signed_bps_percent(report.metrics.signed_branch_reduction_bps()),
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## Static Defect Catches by Category");
    let _ = writeln!(out);
    if report.defects_by_category.is_empty() {
        let _ = writeln!(out, "_No static defects recorded in this corpus._");
    } else {
        let _ = writeln!(out, "| Defect Category | Catches |");
        let _ = writeln!(out, "| :--- | ---: |");
        for (category, count) in &report.defects_by_category {
            let _ = writeln!(out, "| `{category}` | {count} |");
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Behavioral Divergences");
    let _ = writeln!(out);
    if report.divergence_ids.is_empty() {
        let _ = writeln!(out, "_None — zero behavioral divergences detected._");
    } else {
        for case_id in &report.divergence_ids {
            let _ = writeln!(out, "- `{case_id}`");
        }
    }

    out
}

/// Renders a deterministic cross-project comparison Markdown table across multiple
/// [`ShadowOracleReport`] evaluations.
#[must_use]
pub fn render_cross_project_comparison_markdown(reports: &[ShadowOracleReport]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Cross-Project Differential Shadow Comparison");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Project | Cases | Exact | Defect Catches | Divergences | Equivalence | LOC Red. | Token Red. | Verdict |"
    );
    let _ = writeln!(
        out,
        "| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :---: |"
    );

    for report in reports {
        let verdict = if report.verdict_pass { "PASS" } else { "FAIL" };
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} | `{}` |",
            report.project_name,
            report.total_cases,
            report.exact_match_cases,
            report.static_defect_catches,
            report.behavioral_divergences,
            format_bps_percent(report.equivalence_bps),
            format_bps_percent(report.metrics.loc_reduction_bps()),
            format_bps_percent(report.metrics.token_reduction_bps()),
            verdict,
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_serde_bounds<T: Serialize + for<'de> Deserialize<'de>>() {}

    #[test]
    fn raft_consensus_election_exact_and_defect_catches() {
        let cases = vec![
            ShadowCase {
                case_id: "raft-001".to_owned(),
                domain: "raft-consensus".to_owned(),
                input_summary: "3-node cluster election timeout at term 1".to_owned(),
                legacy_output: "Leader(node=1, term=2, votes=2)".to_owned(),
                gift_rust0_output: "Leader(node=1, term=2, votes=2)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "raft-002".to_owned(),
                domain: "raft-consensus".to_owned(),
                input_summary: "Split vote at term 2 with randomized backoff".to_owned(),
                legacy_output: "Candidate(node=2, term=3, votes=1)".to_owned(),
                gift_rust0_output: "Candidate(node=2, term=3, votes=1)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "raft-003".to_owned(),
                domain: "raft-consensus".to_owned(),
                input_summary:
                    "Candidate transitions directly to SnapshotInstall without step-down".to_owned(),
                legacy_output: "PANIC: invalid state transition Candidate->SnapshotInstall"
                    .to_owned(),
                gift_rust0_output: "STATIC_REJECT: E-TYPESTATE-ILLEGAL-TRANSITION".to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::UnhandledStateTransition),
            },
            ShadowCase {
                case_id: "raft-004".to_owned(),
                domain: "raft-consensus".to_owned(),
                input_summary: "Broadcast AppendEntries peer iteration order".to_owned(),
                legacy_output: "Peers([3, 1, 2])".to_owned(),
                gift_rust0_output: "Peers([1, 2, 3])".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::NonDeterministicIteration),
            },
        ];

        let metrics = CodeMetricComparison {
            legacy_loc: 1_240,
            gift_loc: 520,
            legacy_tokens: 9_600,
            gift_tokens: 3_840,
            legacy_branches: 118,
            gift_branches: 44,
        };

        let report = evaluate_shadow_corpus("raft-election-core", &cases, metrics);
        assert!(report.verdict_pass);
        assert_eq!(report.total_cases, 4);
        assert_eq!(report.exact_match_cases, 2);
        assert_eq!(report.static_defect_catches, 2);
        assert_eq!(report.behavioral_divergences, 0);
        assert_eq!(report.equivalence_bps, 10_000);
        assert!(report.divergence_ids.is_empty());
        assert_eq!(
            report.defects_by_category.get("UnhandledStateTransition"),
            Some(&1)
        );
        assert_eq!(
            report.defects_by_category.get("NonDeterministicIteration"),
            Some(&1)
        );
        assert_eq!(report.metrics.loc_reduction_bps(), 5_806);
        assert_eq!(report.metrics.token_reduction_bps(), 6_000);
    }

    #[test]
    fn http11_frame_parser_oob_and_overflow_catches() {
        let cases = vec![
            ShadowCase {
                case_id: "http-001".to_owned(),
                domain: "http11-parser".to_owned(),
                input_summary: "GET /health HTTP/1.1 with Host header".to_owned(),
                legacy_output: "Request(GET, /health, len=0)".to_owned(),
                gift_rust0_output: "Request(GET, /health, len=0)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "http-002".to_owned(),
                domain: "http11-parser".to_owned(),
                input_summary: "Chunked transfer body with 2 chunks and zero terminator".to_owned(),
                legacy_output: "Body(bytes=14, eof=true)".to_owned(),
                gift_rust0_output: "Body(bytes=14, eof=true)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "http-003".to_owned(),
                domain: "http11-parser".to_owned(),
                input_summary: "Malformed Content-Length: 18446744073709551615 + 16 header bytes"
                    .to_owned(),
                legacy_output: "WrappedLength(15)".to_owned(),
                gift_rust0_output: "STATIC_REJECT: checked_add bound violation".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::IntegerOverflow),
            },
            ShadowCase {
                case_id: "http-004".to_owned(),
                domain: "http11-parser".to_owned(),
                input_summary: "Truncated CRLF boundary at buffer offset 63/64".to_owned(),
                legacy_output: "PANIC: index out of bounds: len is 64 but index is 65".to_owned(),
                gift_rust0_output: "STATIC_REJECT: slice window proof failed".to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::OutOfBoundsAccess),
            },
        ];

        let metrics = CodeMetricComparison {
            legacy_loc: 800,
            gift_loc: 420,
            legacy_tokens: 6_400,
            gift_tokens: 3_200,
            legacy_branches: 92,
            gift_branches: 46,
        };

        let report = evaluate_shadow_corpus("http11-frame-parser", &cases, metrics);
        assert!(report.verdict_pass);
        assert_eq!(report.exact_match_cases, 2);
        assert_eq!(report.static_defect_catches, 2);
        assert_eq!(report.behavioral_divergences, 0);
        assert_eq!(report.equivalence_bps, 10_000);
        assert_eq!(report.defects_by_category.get("IntegerOverflow"), Some(&1));
        assert_eq!(
            report.defects_by_category.get("OutOfBoundsAccess"),
            Some(&1)
        );
        assert_eq!(report.metrics.loc_reduction_bps(), 4_750);
        assert_eq!(report.metrics.token_reduction_bps(), 5_000);
        assert_eq!(report.metrics.branch_reduction_bps(), 5_000);
    }

    #[test]
    fn drone_pid_flight_controller_windup_and_ffi_catches() {
        let cases = vec![
            ShadowCase {
                case_id: "pid-001".to_owned(),
                domain: "drone-pid".to_owned(),
                input_summary: "Hover stabilization pitch_err=+12mrad dt=2ms".to_owned(),
                legacy_output: "MotorPwm([1480, 1520, 1480, 1520])".to_owned(),
                gift_rust0_output: "MotorPwm([1480, 1520, 1480, 1520])".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "pid-002".to_owned(),
                domain: "drone-pid".to_owned(),
                input_summary: "Sustained gust integral accumulator saturation".to_owned(),
                legacy_output: "IntegralWrap(-32768)".to_owned(),
                gift_rust0_output: "ClampedIntegral(+32767)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::IntegerOverflow),
            },
            ShadowCase {
                case_id: "pid-003".to_owned(),
                domain: "drone-pid".to_owned(),
                input_summary: "Telemetry blackbox burst 50000 frames without eviction".to_owned(),
                legacy_output: "ERR: OOM allocation failed".to_owned(),
                gift_rust0_output: "STATIC_REJECT: BoundedRing<4096> capacity invariant".to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::UnboundedResourceGrowth),
            },
            ShadowCase {
                case_id: "pid-004".to_owned(),
                domain: "drone-pid".to_owned(),
                input_summary: "Unaligned IMU DMA register pointer cast".to_owned(),
                legacy_output: "SIGBUS: unaligned raw pointer read".to_owned(),
                gift_rust0_output: "STATIC_REJECT: Zone-A forbid unsafe FFI boundary".to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::UnsafeFfiBoundary),
            },
        ];

        let metrics = CodeMetricComparison {
            legacy_loc: 650,
            gift_loc: 390,
            legacy_tokens: 5_000,
            gift_tokens: 2_750,
            legacy_branches: 60,
            gift_branches: 30,
        };

        let report = evaluate_shadow_corpus("drone-pid-controller", &cases, metrics);
        assert!(report.verdict_pass);
        assert_eq!(report.exact_match_cases, 1);
        assert_eq!(report.static_defect_catches, 3);
        assert_eq!(report.equivalence_bps, 10_000);
        assert_eq!(report.defects_by_category.len(), 3);

        let observed = observed_defect_categories(&cases);
        assert_eq!(observed.len(), 3);
        assert!(observed.contains(&DefectCategory::IntegerOverflow));
        assert!(observed.contains(&DefectCategory::UnboundedResourceGrowth));
        assert!(observed.contains(&DefectCategory::UnsafeFfiBoundary));
    }

    #[test]
    fn lsm_tree_page_allocator_nil_and_growth_catches() {
        let cases = vec![
            ShadowCase {
                case_id: "lsm-001".to_owned(),
                domain: "lsm-allocator".to_owned(),
                input_summary: "Allocate 4KiB SSTable leaf page from freelist".to_owned(),
                legacy_output: "PageId(42, bytes=4096)".to_owned(),
                gift_rust0_output: "PageId(42, bytes=4096)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "lsm-002".to_owned(),
                domain: "lsm-allocator".to_owned(),
                input_summary: "Read evicted page-table slot without presence check".to_owned(),
                legacy_output: "SIGSEGV: null page pointer dereference".to_owned(),
                gift_rust0_output: "PageLookup::Evicted(slot=19)".to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::NullOrNilDereference),
            },
            ShadowCase {
                case_id: "lsm-003".to_owned(),
                domain: "lsm-allocator".to_owned(),
                input_summary: "Compaction WAL queue under stalled disk flush".to_owned(),
                legacy_output: "ERR: unbounded WAL segment growth".to_owned(),
                gift_rust0_output: "STATIC_REJECT: WalQueue<MaxSegments=64> backpressure required"
                    .to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::UnboundedResourceGrowth),
            },
        ];

        let metrics = CodeMetricComparison {
            legacy_loc: 2_100,
            gift_loc: 1_050,
            legacy_tokens: 18_000,
            gift_tokens: 8_100,
            legacy_branches: 164,
            gift_branches: 82,
        };

        let report = evaluate_shadow_corpus("lsm-page-allocator", &cases, metrics);
        assert!(report.verdict_pass);
        assert_eq!(report.total_cases, 3);
        assert_eq!(report.exact_match_cases, 1);
        assert_eq!(report.static_defect_catches, 2);
        assert_eq!(report.equivalence_bps, 10_000);
        assert_eq!(
            report.defects_by_category.get("NullOrNilDereference"),
            Some(&1)
        );
        assert_eq!(
            report.defects_by_category.get("UnboundedResourceGrowth"),
            Some(&1)
        );
    }

    #[test]
    fn true_behavioral_divergence_sets_verdict_fail() {
        let cases = vec![
            ShadowCase {
                case_id: "raft-ok".to_owned(),
                domain: "raft-consensus".to_owned(),
                input_summary: "Heartbeat resets election timer".to_owned(),
                legacy_output: "TimerReset(term=4)".to_owned(),
                gift_rust0_output: "TimerReset(term=4)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "raft-div-output".to_owned(),
                domain: "raft-consensus".to_owned(),
                input_summary: "Log index conflict truncation".to_owned(),
                legacy_output: "TruncatedTo(index=10)".to_owned(),
                gift_rust0_output: "TruncatedTo(index=11)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "http-div-false-reject".to_owned(),
                domain: "http11-parser".to_owned(),
                input_summary: "Valid obs-fold continuation header".to_owned(),
                legacy_output: "Header(X-Trace, ab)".to_owned(),
                gift_rust0_output: "STATIC_REJECT: unexpected whitespace".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: true,
                defect_caught: None,
            },
        ];

        let metrics = CodeMetricComparison {
            legacy_loc: 500,
            gift_loc: 300,
            legacy_tokens: 4_000,
            gift_tokens: 2_500,
            legacy_branches: 50,
            gift_branches: 25,
        };

        let report = evaluate_shadow_corpus("mixed-divergence-suite", &cases, metrics);
        assert!(!report.verdict_pass);
        assert_eq!(report.total_cases, 3);
        assert_eq!(report.exact_match_cases, 1);
        assert_eq!(report.static_defect_catches, 0);
        assert_eq!(report.behavioral_divergences, 2);
        // 1 / 3 = 3333 bps with half-up integer rounding.
        assert_eq!(report.equivalence_bps, 3_333);
        assert_eq!(
            report.divergence_ids,
            vec![
                "raft-div-output".to_owned(),
                "http-div-false-reject".to_owned()
            ]
        );

        let breakdown = evaluate_domain_breakdown(&cases);
        assert_eq!(breakdown.len(), 2);
        assert_eq!(breakdown["raft-consensus"].equivalence_bps, 5_000);
        assert_eq!(breakdown["http11-parser"].equivalence_bps, 0);
    }

    #[test]
    fn empty_corpus_and_bps_arithmetic_edge_cases() {
        let metrics = CodeMetricComparison {
            legacy_loc: 100,
            gift_loc: 120, // expansion: reduction_bps = 0, signed = -2000
            legacy_tokens: 0,
            gift_tokens: 50,
            legacy_branches: 3,
            gift_branches: 1, // 2/3 reduction = 6667 bps
        };

        let report = evaluate_shadow_corpus("empty-project", &[], metrics);
        assert!(!report.verdict_pass);
        assert_eq!(report.total_cases, 0);
        assert_eq!(report.equivalence_bps, 0);
        assert_eq!(report.metrics.loc_reduction_bps(), 0);
        assert_eq!(report.metrics.signed_loc_reduction_bps(), -2_000);
        assert_eq!(report.metrics.token_reduction_bps(), 0);
        assert_eq!(report.metrics.signed_token_reduction_bps(), 0);
        assert_eq!(report.metrics.branch_reduction_bps(), 6_667);
        assert_eq!(format_bps_percent(0), "0.00%");
        assert_eq!(format_bps_percent(6_667), "66.67%");
        assert_eq!(format_bps_percent(10_000), "100.00%");
        assert_eq!(format_signed_bps_percent(-2_000), "-20.00%");
        assert_eq!(format_signed_bps_percent(6_667), "+66.67%");
        assert_eq!(format_signed_bps_percent(0), "0.00%");
    }

    #[test]
    fn markdown_scorecard_and_cross_project_rendering() {
        let cases = vec![
            ShadowCase {
                case_id: "lsm-ok".to_owned(),
                domain: "lsm-allocator".to_owned(),
                input_summary: "Sequential page commit".to_owned(),
                legacy_output: "Committed(lsn=99)".to_owned(),
                gift_rust0_output: "Committed(lsn=99)".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: None,
            },
            ShadowCase {
                case_id: "lsm-catch".to_owned(),
                domain: "lsm-allocator".to_owned(),
                input_summary: "Out-of-bounds page offset".to_owned(),
                legacy_output: "PANIC: oob".to_owned(),
                gift_rust0_output: "STATIC_REJECT: page bound".to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: true,
                defect_caught: Some(DefectCategory::OutOfBoundsAccess),
            },
        ];

        let report_a = evaluate_shadow_corpus(
            "lsm-page-allocator",
            &cases,
            CodeMetricComparison {
                legacy_loc: 1_000,
                gift_loc: 450,
                legacy_tokens: 8_000,
                gift_tokens: 3_600,
                legacy_branches: 100,
                gift_branches: 40,
            },
        );

        let md = render_shadow_scorecard_markdown(&report_a);
        assert!(md.contains("# Differential Shadow Verification Scorecard: lsm-page-allocator"));
        assert!(md.contains("**Verdict:** `PASS`"));
        assert!(md.contains("100.00%"));
        assert!(md.contains("`OutOfBoundsAccess`"));
        assert!(md.contains("+55.00%"));
        assert!(md.contains("zero behavioral divergences detected"));

        let comparison = render_cross_project_comparison_markdown(&[report_a]);
        assert!(comparison.contains("# Cross-Project Differential Shadow Comparison"));
        assert!(comparison.contains(
            "| lsm-page-allocator | 2 | 1 | 1 | 0 | 100.00% | 55.00% | 55.00% | `PASS` |"
        ));
    }

    #[test]
    fn serde_bounds_and_defect_category_taxonomy() {
        assert_serde_bounds::<DefectCategory>();
        assert_serde_bounds::<ShadowCase>();
        assert_serde_bounds::<CodeMetricComparison>();
        assert_serde_bounds::<ShadowOracleReport>();
        assert_serde_bounds::<CaseOutcome>();
        assert_serde_bounds::<DomainShadowSummary>();

        let mut names = BTreeSet::new();
        for cat in DefectCategory::ALL {
            assert!(!cat.description().is_empty());
            assert_eq!(cat.to_string(), cat.as_str());
            assert!(names.insert(cat.as_str()));
        }
        assert_eq!(names.len(), 7);
    }

    #[test]
    fn self_attested_defect_without_static_rejection_must_fail() {
        let cases = vec![
            ShadowCase {
                case_id: "loophole-001".to_owned(),
                domain: "raft-consensus".to_owned(),
                input_summary: "Divergent output self-attested as defect without static rejection"
                    .to_owned(),
                legacy_output: "Peers([3, 1, 2])".to_owned(),
                gift_rust0_output: "Peers([1, 2, 3])".to_owned(),
                legacy_panicked_or_errored: false,
                gift_rejected_statically: false,
                defect_caught: Some(DefectCategory::NonDeterministicIteration),
            },
            ShadowCase {
                case_id: "loophole-002".to_owned(),
                domain: "lsm-allocator".to_owned(),
                input_summary: "Legacy crash with defect label but no static rejection".to_owned(),
                legacy_output: "SIGSEGV: null page pointer dereference".to_owned(),
                gift_rust0_output: "PageLookup::Evicted(slot=19)".to_owned(),
                legacy_panicked_or_errored: true,
                gift_rejected_statically: false,
                defect_caught: Some(DefectCategory::NullOrNilDereference),
            },
        ];

        assert_eq!(
            classify_shadow_case(&cases[0]),
            CaseOutcome::BehavioralDivergence
        );
        assert_eq!(
            classify_shadow_case(&cases[1]),
            CaseOutcome::BehavioralDivergence
        );

        let metrics = CodeMetricComparison {
            legacy_loc: 400,
            gift_loc: 200,
            legacy_tokens: 3_000,
            gift_tokens: 1_500,
            legacy_branches: 40,
            gift_branches: 20,
        };
        let report = evaluate_shadow_corpus("self-attestation-guard", &cases, metrics);
        assert!(!report.verdict_pass);
        assert_eq!(report.exact_match_cases, 0);
        assert_eq!(report.static_defect_catches, 0);
        assert_eq!(report.behavioral_divergences, 2);
        assert_eq!(report.equivalence_bps, 0);
        assert_eq!(
            report.divergence_ids,
            vec!["loophole-001".to_owned(), "loophole-002".to_owned()]
        );
        assert!(report.defects_by_category.is_empty());
    }
}
