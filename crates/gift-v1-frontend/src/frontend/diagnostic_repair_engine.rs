// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
// @adr(ADR-072, ADR-073, ADR-074)

//! Unified P-1 Diagnostic Engine, `MachineApplicable` Fix-It Applicator, and
//! AI 1-Step Deterministic JSON Repair Protocol (`SPEC-M5`).
//!
//! Design invariants:
//!
//!   Strictly memory-safe Rust 2024 (enforced at crate root).
//!
//!   Strictly deterministic ordered collections (`BTreeMap` / `BTreeSet`).
//!
//!   Covers all 8 canonical Gift P-1 diagnostic prefixes:
//!   `E-LEX-*`, `E-SYN-*`, `E-TYP-*`, `E-OWN-*`, `E-PAT-*`, `E-TOT-*`,
//!   `E-VER-*`, and `E-ZON-*`.
//!
//!   Every repairable diagnostic emits exact UTF-8 byte/line/column
//!   [`DiagnosticSpan`] coordinates, deterministic [`FixItEdit`] patches, and
//!   minimal constructive [`CounterexampleWitness`] payloads where applicable.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::unified_cst::ParseDiagnostic;
use crate::unified_direct_lower::LowerDiagnostic;
use crate::unified_lexer::{LexDiagnostic, Span};

use crate::diagnostic_catalog_ssot::{
    ERR_E_LEX_BIDI,
    ERR_E_LEX_NO_BLOCK_COMMENT,
    ERR_E_SYN_LEGACY_LET,
    ERR_E_SYN_NO_SEMICOLON,
    ERR_E_TYP_CHECK_ELSE_NOT_NEVER,
    ERR_E_TYP_MISSING_UNIT,
};

const ERR_DOMAIN_E_LEX: &str = "E-LEX";
const ERR_PREFIX_E_LEX: &str = "E-LEX-";
const ERR_DOMAIN_E_OWN: &str = "E-OWN";
const ERR_PREFIX_E_OWN: &str = "E-OWN-";
const ERR_E_OWN_USE_AFTER_MOVE: &str = "E-OWN-USE-AFTER-MOVE";
const ERR_DOMAIN_E_PAT: &str = "E-PAT";
const ERR_PREFIX_E_PAT: &str = "E-PAT-";
const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
const ERR_DOMAIN_E_SYN: &str = "E-SYN";
const ERR_PREFIX_E_SYN: &str = "E-SYN-";
const ERR_DOMAIN_E_TOT: &str = "E-TOT";
const ERR_PREFIX_E_TOT: &str = "E-TOT-";
const ERR_E_TOT_UNBOUNDED_LOOP: &str = "E-TOT-UNBOUNDED-LOOP";
const ERR_DOMAIN_E_TYP: &str = "E-TYP";
const ERR_PREFIX_E_TYP: &str = "E-TYP-";
const ERR_DOMAIN_E_VER: &str = "E-VER";
const ERR_PREFIX_E_VER: &str = "E-VER-";
const ERR_E_VER_INVARIANT_VIOLATION: &str = "E-VER-INVARIANT-VIOLATION";
const ERR_DOMAIN_E_ZON: &str = "E-ZON";
const ERR_PREFIX_E_ZON: &str = "E-ZON-";
const ERR_E_ZON_FFI_IN_ZONE_A: &str = "E-ZON-FFI-IN-ZONE-A";

/// Versioned schema identifier for the AI 1-step deterministic JSON repair protocol.
pub const AI_REPAIR_PROTOCOL_SCHEMA: &str = "gift.p1.ai-repair/1";

/// All 8 canonical Gift P-1 diagnostic domains (`SPEC-M5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DiagnosticDomain {
    /// Lexical and physical source errors (`E-LEX-*`).
    Lex,
    /// Syntax and LL(1) surface grammar errors (`E-SYN-*`).
    Syn,
    /// Type, effect-row, and physical unit/dimension errors (`E-TYP-*`).
    Typ,
    /// Ownership, borrowing, lease, and move-after-use errors (`E-OWN-*`).
    Own,
    /// Pattern exhaustiveness and unreachable-arm errors (`E-PAT-*`).
    Pat,
    /// Totality, fuel-bound, and termination errors (`E-TOT-*`).
    Tot,
    /// Formal verification, `always`/`keep`/`never` invariant, and Wall 2 errors (`E-VER-*`).
    Ver,
    /// Zone A/B/C isolation and FFI boundary errors (`E-ZON-*`).
    Zon,
}

impl DiagnosticDomain {
    /// All 8 canonical diagnostic domains in deterministic declaration order.
    pub const ALL: [DiagnosticDomain; 8] = [
        Self::Lex,
        Self::Syn,
        Self::Typ,
        Self::Own,
        Self::Pat,
        Self::Tot,
        Self::Ver,
        Self::Zon,
    ];

    /// Canonical 5-character diagnostic prefix (without trailing hyphen).
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Lex => ERR_DOMAIN_E_LEX,
            Self::Syn => ERR_DOMAIN_E_SYN,
            Self::Typ => ERR_DOMAIN_E_TYP,
            Self::Own => ERR_DOMAIN_E_OWN,
            Self::Pat => ERR_DOMAIN_E_PAT,
            Self::Tot => ERR_DOMAIN_E_TOT,
            Self::Ver => ERR_DOMAIN_E_VER,
            Self::Zon => ERR_DOMAIN_E_ZON,
        }
    }

    /// Human-readable label for this diagnostic domain.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lex => "Lexical",
            Self::Syn => "Syntax",
            Self::Typ => "Type & Dimension",
            Self::Own => "Ownership",
            Self::Pat => "Pattern Exhaustiveness",
            Self::Tot => "Totality & Fuel Bounds",
            Self::Ver => "Verification & Invariants",
            Self::Zon => "Zone Isolation",
        }
    }

    /// Resolve a diagnostic code (e.g., `"E-TYP-MISSING-UNIT"`) into its canonical domain.
    pub fn from_code(code: &str) -> Option<Self> {
        if code.starts_with(ERR_PREFIX_E_LEX) {
            Some(Self::Lex)
        } else if code.starts_with(ERR_PREFIX_E_SYN) {
            Some(Self::Syn)
        } else if code.starts_with(ERR_PREFIX_E_TYP) {
            Some(Self::Typ)
        } else if code.starts_with(ERR_PREFIX_E_OWN) {
            Some(Self::Own)
        } else if code.starts_with(ERR_PREFIX_E_PAT) {
            Some(Self::Pat)
        } else if code.starts_with(ERR_PREFIX_E_TOT) {
            Some(Self::Tot)
        } else if code.starts_with(ERR_PREFIX_E_VER) {
            Some(Self::Ver)
        } else if code.starts_with(ERR_PREFIX_E_ZON) {
            Some(Self::Zon)
        } else {
            None
        }
    }
}

impl fmt::Display for DiagnosticDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.prefix())
    }
}

/// Diagnostic severity level aligned with LSP and CLI exit semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Note,
    Help,
}

/// Exact UTF-8 byte range and 1-based line/column span.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DiagnosticSpan {
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl DiagnosticSpan {
    /// Construct a span directly from precomputed byte and 1-based line/col coordinates.
    pub fn new(
        file: impl Into<String>,
        start_byte: usize,
        end_byte: usize,
        start_line: u32,
        start_col: u32,
        end_line: u32,
        end_col: u32,
    ) -> Self {
        Self {
            file: file.into(),
            start_byte,
            end_byte,
            start_line,
            start_col,
            end_line,
            end_col,
        }
    }
}

/// Precomputed UTF-8 line-start offset index for O(log L) byte-to-line/col lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    /// Build a line index for `source`.
    pub fn new(source: &str) -> Self {
        let mut line_starts = vec![0usize];
        for (idx, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self { line_starts }
    }

    /// Resolve a byte offset into 1-based `(line, col)` in UTF-8 scalar values.
    pub fn line_col(&self, source: &str, byte_offset: usize) -> (u32, u32) {
        let clamped = clamp_to_char_boundary(source, byte_offset.min(source.len()));
        let line_idx = self
            .line_starts
            .partition_point(|&start| start <= clamped)
            .saturating_sub(1);
        let line_start = self.line_starts[line_idx];
        let col_chars = source[line_start..clamped].chars().count();
        ((line_idx + 1) as u32, (col_chars + 1) as u32)
    }

    /// Construct an exact [`DiagnosticSpan`] from half-open byte offsets `[start_byte, end_byte)`.
    pub fn span_from_bytes(
        &self,
        file: &str,
        source: &str,
        start_byte: usize,
        end_byte: usize,
    ) -> DiagnosticSpan {
        let safe_start = clamp_to_char_boundary(source, start_byte.min(source.len()));
        let safe_end = clamp_to_char_boundary(source, end_byte.max(safe_start).min(source.len()));
        let (start_line, start_col) = self.line_col(source, safe_start);
        let (end_line, end_col) = self.line_col(source, safe_end);
        DiagnosticSpan {
            file: file.to_string(),
            start_byte: safe_start,
            end_byte: safe_end,
            start_line,
            start_col,
            end_line,
            end_col,
        }
    }

    /// Convert a lexer [`Span`] into a full [`DiagnosticSpan`].
    pub fn from_lexer_span(&self, file: &str, source: &str, span: Span) -> DiagnosticSpan {
        self.span_from_bytes(file, source, span.start as usize, span.end as usize)
    }
}

/// Confidence level governing whether a [`FixItEdit`] may be applied automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FixApplicability {
    /// Semantics-preserving deterministic edit safe for 1-step automatic application.
    MachineApplicable,
    /// Plausible fix that may alter user intent and requires confirmation.
    MaybeIncorrect,
    /// Template edit containing placeholders that a human or LLM must fill.
    HasPlaceholders,
    /// Applicability not statically classified.
    Unspecified,
}

/// Deterministic byte-range source replacement patch.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FixItEdit {
    pub start_byte: usize,
    pub end_byte: usize,
    pub replacement: String,
    pub applicability: FixApplicability,
}

impl FixItEdit {
    /// Construct a `MachineApplicable` fix edit.
    pub fn machine_applicable(
        start_byte: usize,
        end_byte: usize,
        replacement: impl Into<String>,
    ) -> Self {
        Self {
            start_byte,
            end_byte,
            replacement: replacement.into(),
            applicability: FixApplicability::MachineApplicable,
        }
    }

    /// Construct a `MaybeIncorrect` fix edit.
    pub fn maybe_incorrect(
        start_byte: usize,
        end_byte: usize,
        replacement: impl Into<String>,
    ) -> Self {
        Self {
            start_byte,
            end_byte,
            replacement: replacement.into(),
            applicability: FixApplicability::MaybeIncorrect,
        }
    }

    /// Construct a `HasPlaceholders` fix edit.
    pub fn has_placeholders(
        start_byte: usize,
        end_byte: usize,
        replacement: impl Into<String>,
    ) -> Self {
        Self {
            start_byte,
            end_byte,
            replacement: replacement.into(),
            applicability: FixApplicability::HasPlaceholders,
        }
    }
}

/// Classification of constructive counterexample witnesses (`TR-24`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WitnessKind {
    /// Concrete state/input assignment violating an `always`/`keep`/`never` invariant.
    InvariantViolation,
    /// Missing or mismatched physical unit/currency dimension.
    DimensionMismatch,
    /// Uncovered constructor/pattern path in a `match` expression.
    MissingPattern,
    /// Unbounded loop or missing fuel bound violating totality.
    TotalityDivergence,
    /// Illegal cross-zone call or FFI boundary crossing.
    ZoneBoundaryBreach,
}

/// Minimal constructive counterexample witness attached to semantic/verification diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterexampleWitness {
    pub kind: WitnessKind,
    pub summary: String,
    /// Ordered variable/field assignments witnessing the failure.
    pub assignments: BTreeMap<String, String>,
    /// Minimal missing constructor/pattern expressions (for `E-PAT-*`).
    pub missing_patterns: Vec<String>,
    /// Expected physical/currency dimension (for `E-TYP-*`).
    pub expected_dimension: Option<String>,
    /// Observed physical/currency dimension (for `E-TYP-*`).
    pub actual_dimension: Option<String>,
    /// Violated law or verification obligation (for `E-VER-*`).
    pub violated_obligation: Option<String>,
}

impl CounterexampleWitness {
    /// Construct a minimal invariant-violation witness with ordered variable assignments.
    pub fn invariant_violation(
        obligation: impl Into<String>,
        summary: impl Into<String>,
        assignments: BTreeMap<String, String>,
    ) -> Self {
        Self {
            kind: WitnessKind::InvariantViolation,
            summary: summary.into(),
            assignments,
            missing_patterns: Vec::new(),
            expected_dimension: None,
            actual_dimension: None,
            violated_obligation: Some(obligation.into()),
        }
    }

    /// Construct a minimal dimensional/unit mismatch witness.
    pub fn dimension_mismatch(
        expected: impl Into<String>,
        actual: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            kind: WitnessKind::DimensionMismatch,
            summary: summary.into(),
            assignments: BTreeMap::new(),
            missing_patterns: Vec::new(),
            expected_dimension: Some(expected.into()),
            actual_dimension: Some(actual.into()),
            violated_obligation: None,
        }
    }

    /// Construct a minimal non-exhaustive pattern witness.
    pub fn missing_pattern(missing_patterns: Vec<String>, summary: impl Into<String>) -> Self {
        Self {
            kind: WitnessKind::MissingPattern,
            summary: summary.into(),
            assignments: BTreeMap::new(),
            missing_patterns,
            expected_dimension: None,
            actual_dimension: None,
            violated_obligation: None,
        }
    }

    /// Construct a minimal totality/fuel-bound divergence witness.
    pub fn totality_divergence(
        summary: impl Into<String>,
        assignments: BTreeMap<String, String>,
    ) -> Self {
        Self {
            kind: WitnessKind::TotalityDivergence,
            summary: summary.into(),
            assignments,
            missing_patterns: Vec::new(),
            expected_dimension: None,
            actual_dimension: None,
            violated_obligation: None,
        }
    }

    /// Construct a minimal zone-isolation breach witness.
    pub fn zone_boundary_breach(
        summary: impl Into<String>,
        assignments: BTreeMap<String, String>,
    ) -> Self {
        Self {
            kind: WitnessKind::ZoneBoundaryBreach,
            summary: summary.into(),
            assignments,
            missing_patterns: Vec::new(),
            expected_dimension: None,
            actual_dimension: None,
            violated_obligation: None,
        }
    }

    /// Render a single-line compact witness string suitable for `--llm-compact`.
    pub fn compact_summary(&self) -> String {
        match self.kind {
            WitnessKind::InvariantViolation => {
                let mut pairs = Vec::new();
                for (k, v) in &self.assignments {
                    pairs.push(format!("{k}={v}"));
                }
                let ob = self.violated_obligation.as_deref().unwrap_or("invariant");
                if pairs.is_empty() {
                    format!("violates {ob}")
                } else {
                    format!("{} violates {ob}", pairs.join(","))
                }
            }
            WitnessKind::DimensionMismatch => {
                let exp = self.expected_dimension.as_deref().unwrap_or("?");
                let act = self.actual_dimension.as_deref().unwrap_or("?");
                format!("expected={exp},actual={act}")
            }
            WitnessKind::MissingPattern => {
                if self.missing_patterns.is_empty() {
                    self.summary.replace('\n', " ")
                } else {
                    format!("missing {}", self.missing_patterns.join("|"))
                }
            }
            WitnessKind::TotalityDivergence | WitnessKind::ZoneBoundaryBreach => {
                self.summary.replace('\n', " ")
            }
        }
    }
}

/// Unified structured diagnostic across all 8 canonical Gift P-1 domains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1StructuredDiagnostic {
    pub code: String,
    pub domain: DiagnosticDomain,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub span: DiagnosticSpan,
    pub help: Option<String>,
    pub fixes: Vec<FixItEdit>,
    pub counterexample: Option<CounterexampleWitness>,
}

impl P1StructuredDiagnostic {
    /// Construct a new structured diagnostic.
    pub fn new(
        code: impl Into<String>,
        domain: DiagnosticDomain,
        severity: DiagnosticSeverity,
        message: impl Into<String>,
        span: DiagnosticSpan,
    ) -> Self {
        Self {
            code: code.into(),
            domain,
            severity,
            message: message.into(),
            span,
            help: None,
            fixes: Vec::new(),
            counterexample: None,
        }
    }

    /// Attach a plain-language help hint.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Attach a [`FixItEdit`] patch.
    pub fn with_fix(mut self, fix: FixItEdit) -> Self {
        self.fixes.push(fix);
        self
    }

    /// Attach a minimal constructive [`CounterexampleWitness`].
    pub fn with_counterexample(mut self, witness: CounterexampleWitness) -> Self {
        self.counterexample = Some(witness);
        self
    }

    /// Verify that `self.code` starts with `self.domain.prefix()` + `"-"`.
    pub fn is_prefix_consistent(&self) -> bool {
        DiagnosticDomain::from_code(&self.code) == Some(self.domain)
    }

    /// Returns `true` if at least one attached fix is [`FixApplicability::MachineApplicable`].
    pub fn has_machine_applicable_fix(&self) -> bool {
        for fix in &self.fixes {
            if fix.applicability == FixApplicability::MachineApplicable {
                return true;
            }
        }
        false
    }

    /// Render the `SPEC-M5` `--llm-compact` 4-segment single-line diagnostic:
    /// `CODE | file:line:col | counterexample | patch`.
    pub fn render_llm_compact(&self) -> String {
        let witness = match &self.counterexample {
            Some(w) => w.compact_summary(),
            None => self.message.replace('\n', " "),
        };
        let mut patch = String::from("manual");
        for fix in &self.fixes {
            if fix.applicability == FixApplicability::MachineApplicable {
                patch = format!(
                    "replace[{}..{}]={:?}",
                    fix.start_byte, fix.end_byte, fix.replacement
                );
                break;
            }
        }
        format!(
            "{} | {}:{}:{} | {} | {}",
            self.code, self.span.file, self.span.start_line, self.span.start_col, witness, patch
        )
    }

    /// Lift a canonical lexer diagnostic into [`P1StructuredDiagnostic`].
    pub fn from_lex_diagnostic(
        file: &str,
        source: &str,
        line_index: &LineIndex,
        diag: &LexDiagnostic,
    ) -> Self {
        let domain = DiagnosticDomain::from_code(diag.code).unwrap_or(DiagnosticDomain::Lex);
        let span = line_index.from_lexer_span(file, source, diag.span);
        Self::new(
            diag.code,
            domain,
            DiagnosticSeverity::Error,
            diag.message.clone(),
            span,
        )
    }

    /// Lift a canonical CST parser diagnostic into [`P1StructuredDiagnostic`].
    pub fn from_parse_diagnostic(
        file: &str,
        source: &str,
        line_index: &LineIndex,
        diag: &ParseDiagnostic,
    ) -> Self {
        let domain = DiagnosticDomain::from_code(diag.code).unwrap_or(DiagnosticDomain::Syn);
        let span = line_index.from_lexer_span(file, source, diag.span);
        Self::new(
            diag.code,
            domain,
            DiagnosticSeverity::Error,
            diag.message.clone(),
            span,
        )
    }

    /// Lift a canonical direct-lowerer diagnostic into [`P1StructuredDiagnostic`].
    pub fn from_lower_diagnostic(
        file: &str,
        source: &str,
        line_index: &LineIndex,
        diag: &LowerDiagnostic,
    ) -> Self {
        let domain = DiagnosticDomain::from_code(diag.code).unwrap_or(DiagnosticDomain::Typ);
        let span = line_index.from_lexer_span(file, source, diag.span);
        Self::new(
            diag.code,
            domain,
            DiagnosticSeverity::Error,
            diag.message.clone(),
            span,
        )
    }
}

/// Top-level JSON envelope for the AI 1-step deterministic repair protocol (`SPEC-M5`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRepairEnvelope {
    pub schema: String,
    pub total_diagnostics: usize,
    pub machine_applicable_count: usize,
    pub deterministic_one_step_ready: bool,
    pub domain_counts: BTreeMap<String, usize>,
    pub diagnostics: Vec<P1StructuredDiagnostic>,
    pub compact_lines: Vec<String>,
}

/// Apply all valid, non-overlapping [`FixApplicability::MachineApplicable`] edits in one
/// deterministic pass, returning the repaired source string.
///
/// Guarantees:
///
///   Ignores non-`MachineApplicable` edits (`MaybeIncorrect`, `HasPlaceholders`, `Unspecified`).
///
///   Validates UTF-8 char boundaries and source length bounds (never panics on malformed spans).
///
///   Deduplicates identical edits and resolves overlapping spans deterministically in ascending
///   byte-offset order.
pub fn apply_machine_applicable_fixes(
    source: &str,
    diagnostics: &[P1StructuredDiagnostic],
) -> String {
    let mut unique_edits: BTreeSet<(usize, usize, String)> = BTreeSet::new();
    for diag in diagnostics {
        for edit in &diag.fixes {
            if edit.applicability != FixApplicability::MachineApplicable {
                continue;
            }
            if edit.start_byte > edit.end_byte || edit.end_byte > source.len() {
                continue;
            }
            if !source.is_char_boundary(edit.start_byte) || !source.is_char_boundary(edit.end_byte)
            {
                continue;
            }
            unique_edits.insert((edit.start_byte, edit.end_byte, edit.replacement.clone()));
        }
    }

    if unique_edits.is_empty() {
        return source.to_string();
    }

    let mut accepted: Vec<(usize, usize, String)> = Vec::with_capacity(unique_edits.len());
    let mut last_span: Option<(usize, usize)> = None;
    for (start, end, replacement) in unique_edits {
        if let Some((prev_start, prev_end)) = last_span {
            let overlaps = start < prev_end || (start == prev_start && end == prev_end);
            if overlaps {
                continue;
            }
        }
        accepted.push((start, end, replacement));
        last_span = Some((start, end));
    }

    let mut repaired = String::with_capacity(source.len());
    let mut cursor = 0usize;
    for (start, end, replacement) in accepted {
        repaired.push_str(&source[cursor..start]);
        repaired.push_str(&replacement);
        cursor = end;
    }
    repaired.push_str(&source[cursor..]);
    repaired
}

/// Render diagnostics into the deterministic AI 1-step repair JSON protocol (`SPEC-M5`).
///
/// Diagnostics are canonically sorted by `(file, start_byte, end_byte, code, message)`
/// and domain counters are stored in a `BTreeMap` so output bytes are 100% deterministic.
pub fn render_ai_repair_json(diagnostics: &[P1StructuredDiagnostic]) -> String {
    let mut sorted = diagnostics.to_vec();
    sorted.sort_by(|a, b| {
        a.span
            .file
            .cmp(&b.span.file)
            .then_with(|| a.span.start_byte.cmp(&b.span.start_byte))
            .then_with(|| a.span.end_byte.cmp(&b.span.end_byte))
            .then_with(|| a.code.cmp(&b.code))
            .then_with(|| a.message.cmp(&b.message))
    });

    let mut domain_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut machine_applicable_count = 0usize;
    let mut error_count = 0usize;
    let mut repairable_error_count = 0usize;
    let mut compact_lines = Vec::with_capacity(sorted.len());

    for diag in &sorted {
        *domain_counts
            .entry(diag.domain.prefix().to_string())
            .or_insert(0) += 1;
        let has_ma = diag.has_machine_applicable_fix();
        if has_ma {
            machine_applicable_count += 1;
        }
        if diag.severity == DiagnosticSeverity::Error {
            error_count += 1;
            if has_ma {
                repairable_error_count += 1;
            }
        }
        compact_lines.push(diag.render_llm_compact());
    }

    let envelope = AiRepairEnvelope {
        schema: AI_REPAIR_PROTOCOL_SCHEMA.to_string(),
        total_diagnostics: sorted.len(),
        machine_applicable_count,
        deterministic_one_step_ready: error_count > 0 && repairable_error_count == error_count,
        domain_counts,
        diagnostics: sorted,
        compact_lines,
    };

    serde_json::to_string_pretty(&envelope).unwrap_or_else(|_| "{}".to_string())
}

// ============================================================================
// P-1 Unified Diagnostic & Deterministic 1-Step Repair Engine
// ============================================================================

/// Stateless unified P-1 diagnostic analyzer and 1-step repair planner.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct P1DiagnosticRepairEngine;

impl P1DiagnosticRepairEngine {
    /// Construct a new unified diagnostic repair engine.
    pub const fn new() -> Self {
        Self
    }

    /// Analyze a Gift P-1 source file and emit structured diagnostics with
    /// deterministic [`FixItEdit`] patches and minimal [`CounterexampleWitness`] data.
    pub fn diagnose_source(&self, file: &str, source: &str) -> Vec<P1StructuredDiagnostic> {
        let line_index = LineIndex::new(source);
        let code_mask = build_code_byte_mask(source);
        let mut out = Vec::new();

        self.scan_bidi_controls(file, source, &line_index, &mut out);
        self.scan_block_comments(file, source, &line_index, &code_mask, &mut out);
        self.scan_legacy_semicolons(file, source, &line_index, &code_mask, &mut out);
        self.scan_legacy_let_keywords(file, source, &line_index, &code_mask, &mut out);
        self.scan_missing_units(file, source, &line_index, &code_mask, &mut out);
        self.scan_check_else_err_non_never(file, source, &line_index, &code_mask, &mut out);
        self.scan_unbounded_for_loops(file, source, &line_index, &code_mask, &mut out);

        out.sort_by(|a, b| {
            a.span
                .start_byte
                .cmp(&b.span.start_byte)
                .then_with(|| a.span.end_byte.cmp(&b.span.end_byte))
                .then_with(|| a.code.cmp(&b.code))
        });
        out
    }

    /// Run diagnosis and immediately apply all `MachineApplicable` fixes in 1 step.
    pub fn repair_once(&self, file: &str, source: &str) -> (String, Vec<P1StructuredDiagnostic>) {
        let diagnostics = self.diagnose_source(file, source);
        let repaired = apply_machine_applicable_fixes(source, &diagnostics);
        (repaired, diagnostics)
    }

    /// Construct a canonical ownership (`E-OWN-USE-AFTER-MOVE`) diagnostic.
    pub fn emit_ownership_use_after_move(
        &self,
        file: &str,
        source: &str,
        start_byte: usize,
        end_byte: usize,
        binding: &str,
    ) -> P1StructuredDiagnostic {
        let line_index = LineIndex::new(source);
        let span = line_index.span_from_bytes(file, source, start_byte, end_byte);
        P1StructuredDiagnostic::new(
            ERR_E_OWN_USE_AFTER_MOVE,
            DiagnosticDomain::Own,
            DiagnosticSeverity::Error,
            format!("binding `{binding}` was already moved along an earlier path"),
            span,
        )
        .with_help(format!(
            "borrow `{binding}` by value semantics or pass a separate owned binding"
        ))
    }

    /// Construct a canonical pattern exhaustiveness (`E-PAT-NON-EXHAUSTIVE`) diagnostic
    /// with a minimal missing-constructor witness and a `MachineApplicable` stub arm patch.
    pub fn emit_non_exhaustive_match(
        &self,
        file: &str,
        source: &str,
        match_close_brace_byte: usize,
        missing_patterns: Vec<String>,
    ) -> P1StructuredDiagnostic {
        let line_index = LineIndex::new(source);
        let span = line_index.span_from_bytes(
            file,
            source,
            match_close_brace_byte,
            (match_close_brace_byte + 1).min(source.len()),
        );
        let mut arm_stub = String::new();
        for pat in &missing_patterns {
            arm_stub.push_str(&format!("  {pat} => decide(\"handle {pat}\")\n"));
        }
        let witness = CounterexampleWitness::missing_pattern(
            missing_patterns.clone(),
            format!("uncovered pattern(s): {}", missing_patterns.join(", ")),
        );
        P1StructuredDiagnostic::new(
            ERR_E_PAT_NON_EXHAUSTIVE,
            DiagnosticDomain::Pat,
            DiagnosticSeverity::Error,
            format!(
                "non-exhaustive `match`: missing pattern(s) {}",
                missing_patterns.join(", ")
            ),
            span,
        )
        .with_help("add explicit arms for every missing variant or bind a `decide(...)` hole")
        .with_fix(FixItEdit::machine_applicable(
            match_close_brace_byte,
            match_close_brace_byte,
            arm_stub,
        ))
        .with_counterexample(witness)
    }

    /// Construct a canonical verification (`E-VER-INVARIANT-VIOLATION`) diagnostic
    /// with a minimal constructive state assignment witness.
    pub fn emit_invariant_violation(
        &self,
        file: &str,
        source: &str,
        start_byte: usize,
        end_byte: usize,
        obligation: &str,
        assignments: BTreeMap<String, String>,
        guard_fix: Option<FixItEdit>,
    ) -> P1StructuredDiagnostic {
        let line_index = LineIndex::new(source);
        let span = line_index.span_from_bytes(file, source, start_byte, end_byte);
        let witness = CounterexampleWitness::invariant_violation(
            obligation,
            format!("counterexample violates `{obligation}`"),
            assignments,
        );
        let mut diag = P1StructuredDiagnostic::new(
            ERR_E_VER_INVARIANT_VIOLATION,
            DiagnosticDomain::Ver,
            DiagnosticSeverity::Error,
            format!("invariant `{obligation}` can be violated"),
            span,
        )
        .with_help("add a `check` precondition before mutating state")
        .with_counterexample(witness);
        if let Some(fix) = guard_fix {
            diag = diag.with_fix(fix);
        }
        diag
    }

    /// Construct a canonical zone-isolation (`E-ZON-FFI-IN-ZONE-A`) diagnostic.
    pub fn emit_zone_ffi_breach(
        &self,
        file: &str,
        source: &str,
        start_byte: usize,
        end_byte: usize,
        symbol: &str,
    ) -> P1StructuredDiagnostic {
        let line_index = LineIndex::new(source);
        let span = line_index.span_from_bytes(file, source, start_byte, end_byte);
        let mut assignments = BTreeMap::new();
        assignments.insert("caller_zone".to_string(), "ZoneACoreM0".to_string());
        assignments.insert("callee_symbol".to_string(), symbol.to_string());
        let witness = CounterexampleWitness::zone_boundary_breach(
            format!("Zone A pure core cannot invoke host FFI symbol `{symbol}`"),
            assignments,
        );
        P1StructuredDiagnostic::new(
            ERR_E_ZON_FFI_IN_ZONE_A,
            DiagnosticDomain::Zon,
            DiagnosticSeverity::Error,
            format!("direct FFI call `{symbol}` is forbidden in Zone A (`core_m0`)"),
            span,
        )
        .with_help("route host interaction through a typed `port` adapter in Zone C")
        .with_counterexample(witness)
    }

    // ------------------------------------------------------------------------
    // Internal deterministic scanners
    // ------------------------------------------------------------------------

    fn scan_bidi_controls(
        &self,
        file: &str,
        source: &str,
        line_index: &LineIndex,
        out: &mut Vec<P1StructuredDiagnostic>,
    ) {
        for (byte_idx, ch) in source.char_indices() {
            if is_bidi_control(ch) {
                let end = byte_idx + ch.len_utf8();
                let span = line_index.span_from_bytes(file, source, byte_idx, end);
                out.push(
                    P1StructuredDiagnostic::new(
                        ERR_E_LEX_BIDI,
                        DiagnosticDomain::Lex,
                        DiagnosticSeverity::Error,
                        format!(
                            "forbidden Unicode Bidi control character U+{:04X}",
                            ch as u32
                        ),
                        span,
                    )
                    .with_help("remove the invisible bidirectional control character")
                    .with_fix(FixItEdit::machine_applicable(byte_idx, end, "")),
                );
            }
        }
    }

    fn scan_block_comments(
        &self,
        file: &str,
        source: &str,
        line_index: &LineIndex,
        code_mask: &[bool],
        out: &mut Vec<P1StructuredDiagnostic>,
    ) {
        let bytes = source.as_bytes();
        let mut i = 0usize;
        while i + 1 < bytes.len() {
            if code_mask[i] && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                let start = i;
                let mut end = start + 2;
                let mut closed = false;
                while end + 1 < bytes.len() {
                    if bytes[end] == b'*' && bytes[end + 1] == b'/' {
                        end += 2;
                        closed = true;
                        break;
                    }
                    end += 1;
                }
                if !closed {
                    end = bytes.len();
                }
                let span = line_index.span_from_bytes(file, source, start, end);
                let mut diag = P1StructuredDiagnostic::new(
                    ERR_E_LEX_NO_BLOCK_COMMENT,
                    DiagnosticDomain::Lex,
                    DiagnosticSeverity::Error,
                    "block comments `/* ... */` are forbidden in Gift P-1; use `//` line comments",
                    span,
                )
                .with_help("replace the block comment with `//`");
                if closed && !source[start..end].contains('\n') {
                    let inner = source[start + 2..end - 2].trim();
                    let repl = if inner.is_empty() {
                        "//".to_string()
                    } else {
                        format!("// {inner}")
                    };
                    diag = diag.with_fix(FixItEdit::machine_applicable(start, end, repl));
                }
                out.push(diag);
                i = end;
                continue;
            }
            i += 1;
        }
    }

    fn scan_legacy_semicolons(
        &self,
        file: &str,
        source: &str,
        line_index: &LineIndex,
        code_mask: &[bool],
        out: &mut Vec<P1StructuredDiagnostic>,
    ) {
        for (idx, &b) in source.as_bytes().iter().enumerate() {
            if b == b';' && code_mask[idx] {
                let span = line_index.span_from_bytes(file, source, idx, idx + 1);
                out.push(
                    P1StructuredDiagnostic::new(
                        ERR_E_SYN_NO_SEMICOLON,
                        DiagnosticDomain::Syn,
                        DiagnosticSeverity::Error,
                        "semicolon `;` is forbidden in Gift P-1 newline-delimited syntax",
                        span,
                    )
                    .with_help("remove the trailing `;`")
                    .with_fix(FixItEdit::machine_applicable(idx, idx + 1, "")),
                );
            }
        }
    }

    fn scan_legacy_let_keywords(
        &self,
        file: &str,
        source: &str,
        line_index: &LineIndex,
        code_mask: &[bool],
        out: &mut Vec<P1StructuredDiagnostic>,
    ) {
        let words = collect_code_identifiers(source, code_mask);
        for &(start, end) in &words {
            if &source[start..end] == "let" {
                let span = line_index.span_from_bytes(file, source, start, end);
                out.push(
                    P1StructuredDiagnostic::new(
                        ERR_E_SYN_LEGACY_LET,
                        DiagnosticDomain::Syn,
                        DiagnosticSeverity::Error,
                        "legacy `let` keyword is retired in Gift P-1; use `bind`",
                        span,
                    )
                    .with_help("replace `let` with `bind`")
                    .with_fix(FixItEdit::machine_applicable(start, end, "bind")),
                );
            }
        }
    }

    fn scan_missing_units(
        &self,
        file: &str,
        source: &str,
        line_index: &LineIndex,
        code_mask: &[bool],
        out: &mut Vec<P1StructuredDiagnostic>,
    ) {
        let declared_units = collect_declared_units(source, code_mask);
        if declared_units.is_empty() {
            return;
        }
        let var_units = collect_unit_typed_bindings(source, code_mask, &declared_units);
        let mut reported_offsets: BTreeSet<usize> = BTreeSet::new();

        // Case 1: Inline typed declaration `name: USD = 100` (bare numeric literal on RHS).
        let bytes = source.as_bytes();
        let mut idx = 0usize;
        while idx < bytes.len() {
            if !code_mask[idx] || !is_ident_start(bytes[idx]) {
                idx += 1;
                continue;
            }
            let ident_end = scan_ident_end(bytes, idx);
            let mut pos = skip_inline_ws(bytes, ident_end);
            if pos < bytes.len() && code_mask[pos] && bytes[pos] == b':' {
                pos = skip_inline_ws(bytes, pos + 1);
                if pos < bytes.len() && code_mask[pos] && is_ident_start(bytes[pos]) {
                    let ty_end = scan_ident_end(bytes, pos);
                    let ty_name = &source[pos..ty_end];
                    if declared_units.contains(ty_name) {
                        let after_ty = skip_inline_ws(bytes, ty_end);
                        if after_ty < bytes.len()
                            && code_mask[after_ty]
                            && bytes[after_ty] == b'='
                            && (after_ty + 1 >= bytes.len() || bytes[after_ty + 1] != b'=')
                        {
                            let rhs = skip_inline_ws(bytes, after_ty + 1);
                            if let Some((num_start, num_end)) =
                                scan_bare_numeric_literal(bytes, code_mask, rhs)
                                && reported_offsets.insert(num_start)
                            {
                                emit_missing_unit_diag(
                                    file, source, line_index, num_start, num_end, ty_name, out,
                                );
                            }
                        }
                    }
                }
            }
            idx = ident_end;
        }

        // Case 2: Operations against a known unit-typed identifier:
        // `buyer <- 100`, `buyer += 50`, `buyer -= 20`, `buyer >= 0`, `buyer == 0`.
        let mut scan = 0usize;
        while scan < bytes.len() {
            if !code_mask[scan] || !is_ident_start(bytes[scan]) {
                scan += 1;
                continue;
            }
            let ident_end = scan_ident_end(bytes, scan);
            let ident = &source[scan..ident_end];
            if let Some(expected_unit) = var_units.get(ident) {
                let op_pos = skip_inline_ws(bytes, ident_end);
                if let Some(after_op) = match_unit_rhs_operator(bytes, code_mask, op_pos) {
                    let rhs = skip_inline_ws(bytes, after_op);
                    if let Some((num_start, num_end)) =
                        scan_bare_numeric_literal(bytes, code_mask, rhs)
                        && reported_offsets.insert(num_start)
                    {
                        emit_missing_unit_diag(
                            file,
                            source,
                            line_index,
                            num_start,
                            num_end,
                            expected_unit,
                            out,
                        );
                    }
                }
            }
            scan = ident_end;
        }
    }

    fn scan_check_else_err_non_never(
        &self,
        file: &str,
        source: &str,
        line_index: &LineIndex,
        code_mask: &[bool],
        out: &mut Vec<P1StructuredDiagnostic>,
    ) {
        let words = collect_code_identifiers(source, code_mask);
        let bytes = source.as_bytes();
        for &(start, end) in &words {
            if &source[start..end] != "else" {
                continue;
            }
            let brace_pos = skip_all_ws(bytes, end);
            if brace_pos >= bytes.len() || !code_mask[brace_pos] || bytes[brace_pos] != b'{' {
                continue;
            }
            let err_start = skip_all_ws(bytes, brace_pos + 1);
            if err_start + 3 > bytes.len() || !code_mask[err_start] {
                continue;
            }
            if &source[err_start..err_start + 3] != "Err" {
                continue;
            }
            let paren_open = skip_inline_ws(bytes, err_start + 3);
            if paren_open >= bytes.len() || !code_mask[paren_open] || bytes[paren_open] != b'(' {
                continue;
            }
            let Some(paren_close) = find_matching_paren(bytes, code_mask, paren_open) else {
                continue;
            };
            let after_paren = skip_inline_ws(bytes, paren_close + 1);
            if after_paren < bytes.len() && code_mask[after_paren] && bytes[after_paren] == b'?' {
                continue;
            }
            let insert_at = paren_close + 1;
            let span = line_index.span_from_bytes(file, source, err_start, insert_at);
            out.push(
                P1StructuredDiagnostic::new(
                    ERR_E_TYP_CHECK_ELSE_NOT_NEVER,
                    DiagnosticDomain::Typ,
                    DiagnosticSeverity::Error,
                    "`check ... else { Err(...) }` branch has type `Outcome`/`Result` instead of `Never`; missing `?`",
                    span,
                )
                .with_help("append `?` after `Err(...)` so the `else` block diverges with type `Never`")
                .with_fix(FixItEdit::machine_applicable(insert_at, insert_at, "?")),
            );
        }
    }

    fn scan_unbounded_for_loops(
        &self,
        file: &str,
        source: &str,
        line_index: &LineIndex,
        code_mask: &[bool],
        out: &mut Vec<P1StructuredDiagnostic>,
    ) {
        let words = collect_code_identifiers(source, code_mask);
        let bytes = source.as_bytes();
        for &(start, end) in &words {
            if &source[start..end] != "for" {
                continue;
            }
            let mut pos = end;
            let mut brace_pos = None;
            while pos < bytes.len() {
                if code_mask[pos] && bytes[pos] == b'{' {
                    brace_pos = Some(pos);
                    break;
                }
                if bytes[pos] == b'\n' {
                    break;
                }
                pos += 1;
            }
            let Some(lbrace) = brace_pos else {
                continue;
            };
            let header = &source[start..lbrace];
            let has_within = header.split_whitespace().any(|tok| tok == "within");
            if !has_within {
                let span = line_index.span_from_bytes(file, source, start, lbrace);
                let mut assignments = BTreeMap::new();
                assignments.insert("loop_header".to_string(), header.trim().to_string());
                let witness = CounterexampleWitness::totality_divergence(
                    "missing `within <bound>` fuel clause on `for` loop",
                    assignments,
                );
                out.push(
                    P1StructuredDiagnostic::new(
                        ERR_E_TOT_UNBOUNDED_LOOP,
                        DiagnosticDomain::Tot,
                        DiagnosticSeverity::Error,
                        "`for` loop is missing a static `within <bound>` totality fuel clause",
                        span,
                    )
                    .with_help("add `within <max_steps>` before `{`")
                    .with_fix(FixItEdit::has_placeholders(
                        lbrace,
                        lbrace,
                        "within <max_steps> ",
                    ))
                    .with_counterexample(witness),
                );
            }
        }
    }
}

// ============================================================================
// Pure deterministic helper routines (ordered BTree collections & explicit loops)
// ============================================================================

fn emit_missing_unit_diag(
    file: &str,
    source: &str,
    line_index: &LineIndex,
    num_start: usize,
    num_end: usize,
    expected_unit: &str,
    out: &mut Vec<P1StructuredDiagnostic>,
) {
    let literal = &source[num_start..num_end];
    let span = line_index.span_from_bytes(file, source, num_start, num_end);
    let witness = CounterexampleWitness::dimension_mismatch(
        expected_unit,
        "dimensionless",
        format!("numeric literal `{literal}` lacks required unit `{expected_unit}`"),
    );
    out.push(
        P1StructuredDiagnostic::new(
            ERR_E_TYP_MISSING_UNIT,
            DiagnosticDomain::Typ,
            DiagnosticSeverity::Error,
            format!("missing physical/currency unit `{expected_unit}` on literal `{literal}`"),
            span,
        )
        .with_help(format!("attach unit suffix `{literal}{expected_unit}`"))
        .with_fix(FixItEdit::machine_applicable(
            num_end,
            num_end,
            expected_unit,
        ))
        .with_counterexample(witness),
    );
}

fn clamp_to_char_boundary(source: &str, mut offset: usize) -> usize {
    if offset > source.len() {
        offset = source.len();
    }
    while offset > 0 && !source.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'
            | '\u{202B}'
            | '\u{202C}'
            | '\u{202D}'
            | '\u{202E}'
            | '\u{2066}'
            | '\u{2067}'
            | '\u{2068}'
            | '\u{2069}'
    )
}

/// Build a per-byte boolean mask where `true` means executable code (outside
/// string literals and `//` line comments).
fn build_code_byte_mask(source: &str) -> Vec<bool> {
    let bytes = source.as_bytes();
    let mut mask = vec![true; bytes.len()];
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                mask[i] = false;
                i += 1;
            }
            continue;
        }
        if i + 2 < bytes.len() && bytes[i] == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
            mask[i] = false;
            mask[i + 1] = false;
            mask[i + 2] = false;
            i += 3;
            while i < bytes.len() {
                mask[i] = false;
                if i + 2 < bytes.len()
                    && bytes[i] == b'"'
                    && bytes[i + 1] == b'"'
                    && bytes[i + 2] == b'"'
                {
                    mask[i + 1] = false;
                    mask[i + 2] = false;
                    i += 3;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'"' {
            mask[i] = false;
            i += 1;
            while i < bytes.len() {
                mask[i] = false;
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    mask[i + 1] = false;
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
        i += 1;
    }
    mask
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn scan_ident_end(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len() && is_ident_continue(bytes[end]) {
        end += 1;
    }
    end
}

fn skip_inline_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
        pos += 1;
    }
    pos
}

fn skip_all_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

fn collect_code_identifiers(source: &str, code_mask: &[bool]) -> Vec<(usize, usize)> {
    let bytes = source.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if code_mask[i] && is_ident_start(bytes[i]) {
            let end = scan_ident_end(bytes, i);
            spans.push((i, end));
            i = end;
        } else {
            i += 1;
        }
    }
    spans
}

fn collect_declared_units(source: &str, code_mask: &[bool]) -> BTreeSet<String> {
    let words = collect_code_identifiers(source, code_mask);
    let mut units = BTreeSet::new();
    let mut idx = 0usize;
    while idx + 1 < words.len() {
        let (s0, e0) = words[idx];
        if &source[s0..e0] == "unit" {
            let (s1, e1) = words[idx + 1];
            let between = &source[e0..s1];
            if !between.contains('\n') && between.chars().all(|c| c == ' ' || c == '\t') {
                units.insert(source[s1..e1].to_string());
            }
        }
        idx += 1;
    }
    units
}

fn collect_unit_typed_bindings(
    source: &str,
    code_mask: &[bool],
    declared_units: &BTreeSet<String>,
) -> BTreeMap<String, String> {
    let bytes = source.as_bytes();
    let mut bindings = BTreeMap::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if !code_mask[i] || !is_ident_start(bytes[i]) {
            i += 1;
            continue;
        }
        let end = scan_ident_end(bytes, i);
        let name = &source[i..end];
        let colon_pos = skip_inline_ws(bytes, end);
        if colon_pos < bytes.len() && code_mask[colon_pos] && bytes[colon_pos] == b':' {
            let ty_start = skip_inline_ws(bytes, colon_pos + 1);
            if ty_start < bytes.len() && code_mask[ty_start] && is_ident_start(bytes[ty_start]) {
                let ty_end = scan_ident_end(bytes, ty_start);
                let ty_name = &source[ty_start..ty_end];
                if declared_units.contains(ty_name) {
                    bindings.insert(name.to_string(), ty_name.to_string());
                }
            }
        }
        i = end;
    }
    bindings
}

fn match_unit_rhs_operator(bytes: &[u8], code_mask: &[bool], pos: usize) -> Option<usize> {
    if pos >= bytes.len() || !code_mask[pos] {
        return None;
    }
    if pos + 1 < bytes.len() && code_mask[pos + 1] {
        let pair = (bytes[pos], bytes[pos + 1]);
        if matches!(
            pair,
            (b'<', b'-')
                | (b'+', b'=')
                | (b'-', b'=')
                | (b'>', b'=')
                | (b'<', b'=')
                | (b'=', b'=')
                | (b'!', b'=')
        ) {
            return Some(pos + 2);
        }
    }
    if matches!(bytes[pos], b'<' | b'>') {
        return Some(pos + 1);
    }
    None
}

fn scan_bare_numeric_literal(
    bytes: &[u8],
    code_mask: &[bool],
    start: usize,
) -> Option<(usize, usize)> {
    if start >= bytes.len() || !code_mask[start] || !bytes[start].is_ascii_digit() {
        return None;
    }
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'_') {
        end += 1;
    }
    if end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit() {
        end += 1;
        while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'_') {
            end += 1;
        }
    }
    // If immediately followed by an alphabetic unit suffix (e.g. `100USD`, `3s`), it already has a unit.
    if end < bytes.len() && is_ident_start(bytes[end]) {
        return None;
    }
    Some((start, end))
}

fn find_matching_paren(bytes: &[u8], code_mask: &[bool], open_pos: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open_pos;
    while i < bytes.len() {
        if code_mask[i] {
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_all_eight_canonical_diagnostic_prefixes() {
        let sample = "unit USD\ntype E {\n  buyer: USD = 100USD\n}\n";
        let idx = LineIndex::new(sample);
        let span = idx.span_from_bytes("sample.gift", sample, 0, 4);

        let codes = [
            (ERR_E_LEX_BIDI, DiagnosticDomain::Lex),
            (ERR_E_SYN_NO_SEMICOLON, DiagnosticDomain::Syn),
            (ERR_E_TYP_MISSING_UNIT, DiagnosticDomain::Typ),
            (ERR_E_OWN_USE_AFTER_MOVE, DiagnosticDomain::Own),
            (ERR_E_PAT_NON_EXHAUSTIVE, DiagnosticDomain::Pat),
            (ERR_E_TOT_UNBOUNDED_LOOP, DiagnosticDomain::Tot),
            (ERR_E_VER_INVARIANT_VIOLATION, DiagnosticDomain::Ver),
            (ERR_E_ZON_FFI_IN_ZONE_A, DiagnosticDomain::Zon),
        ];

        assert_eq!(codes.len(), DiagnosticDomain::ALL.len());
        let mut diags = Vec::new();
        for (code, expected_domain) in codes {
            assert_eq!(DiagnosticDomain::from_code(code), Some(expected_domain));
            let d = P1StructuredDiagnostic::new(
                code,
                expected_domain,
                DiagnosticSeverity::Error,
                format!("synthetic {code}"),
                span.clone(),
            );
            assert!(d.is_prefix_consistent());
            diags.push(d);
        }

        let json = render_ai_repair_json(&diags);
        let parsed: AiRepairEnvelope =
            serde_json::from_str(&json).expect("valid AI repair JSON envelope");
        assert_eq!(parsed.schema, AI_REPAIR_PROTOCOL_SCHEMA);
        assert_eq!(parsed.total_diagnostics, 8);
        assert_eq!(parsed.domain_counts.len(), 8);
        for domain in DiagnosticDomain::ALL {
            assert_eq!(parsed.domain_counts.get(domain.prefix()), Some(&1));
        }
    }

    #[test]
    fn one_step_repairs_legacy_semicolon_and_let_ignoring_strings_and_comments() {
        let source = concat!(
            "// let comment = 1;\n",
            "fn demo() {\n",
            "  let msg = \"let x = 1;\"\n",
            "  let total = 42;\n",
            "}\n"
        );
        let engine = P1DiagnosticRepairEngine::new();
        let (repaired, diags) = engine.repair_once("legacy.gift", source);

        assert_eq!(diags.len(), 3);
        assert_eq!(
            repaired,
            concat!(
                "// let comment = 1;\n",
                "fn demo() {\n",
                "  bind msg = \"let x = 1;\"\n",
                "  bind total = 42\n",
                "}\n"
            )
        );
        assert!(engine.diagnose_source("legacy.gift", &repaired).is_empty());
    }

    #[test]
    fn one_step_repairs_missing_unit_with_dimension_witness() {
        let source = concat!(
            "unit USD\n",
            "type Escrow {\n",
            "  buyer: USD = 100\n",
            "  seller: USD = 0USD\n",
            "  always buyer >= 0\n",
            "}\n"
        );
        let engine = P1DiagnosticRepairEngine::new();
        let (repaired, diags) = engine.repair_once("escrow.gift", source);

        assert_eq!(diags.len(), 2);
        for diag in &diags {
            assert_eq!(diag.code, ERR_E_TYP_MISSING_UNIT);
            assert_eq!(diag.domain, DiagnosticDomain::Typ);
            assert!(diag.has_machine_applicable_fix());
            let witness = diag
                .counterexample
                .as_ref()
                .expect("dimension mismatch witness");
            assert_eq!(witness.kind, WitnessKind::DimensionMismatch);
            assert_eq!(witness.expected_dimension.as_deref(), Some("USD"));
            assert_eq!(witness.actual_dimension.as_deref(), Some("dimensionless"));
        }

        assert_eq!(
            repaired,
            concat!(
                "unit USD\n",
                "type Escrow {\n",
                "  buyer: USD = 100USD\n",
                "  seller: USD = 0USD\n",
                "  always buyer >= 0USD\n",
                "}\n"
            )
        );
        assert!(engine.diagnose_source("escrow.gift", &repaired).is_empty());
    }

    #[test]
    fn one_step_repairs_check_else_err_missing_question_mark() {
        let source = concat!(
            "fn withdraw(buyer: USD, amt: USD) -> Outcome<USD, Text> {\n",
            "  check buyer >= amt else { Err(\"insufficient\") }\n",
            "  check amt > 0USD else { Err(\"non_positive\")? }\n",
            "  Ok(buyer - amt)\n",
            "}\n"
        );
        let engine = P1DiagnosticRepairEngine::new();
        let (repaired, diags) = engine.repair_once("withdraw.gift", source);

        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code, ERR_E_TYP_CHECK_ELSE_NOT_NEVER);
        assert_eq!(diags[0].domain, DiagnosticDomain::Typ);
        assert!(diags[0].has_machine_applicable_fix());

        assert_eq!(
            repaired,
            concat!(
                "fn withdraw(buyer: USD, amt: USD) -> Outcome<USD, Text> {\n",
                "  check buyer >= amt else { Err(\"insufficient\")? }\n",
                "  check amt > 0USD else { Err(\"non_positive\")? }\n",
                "  Ok(buyer - amt)\n",
                "}\n"
            )
        );
        assert!(
            engine
                .diagnose_source("withdraw.gift", &repaired)
                .is_empty()
        );
    }

    #[test]
    fn one_step_combined_multi_error_converges_to_zero_diagnostics() {
        let broken = concat!(
            "unit USD\n",
            "type Vault {\n",
            "  balance: USD = 500;\n",
            "  fn debit(amt: USD) -> Outcome<USD, Text> {\n",
            "    let next = balance - amt;\n",
            "    check balance >= 0 else { Err(\"overdraft\") };\n",
            "    balance <- next;\n",
            "    Ok(balance)\n",
            "  }\n",
            "}\n"
        );
        let engine = P1DiagnosticRepairEngine::new();
        let diagnostics = engine.diagnose_source("vault.gift", broken);
        assert!(diagnostics.len() >= 6);

        let json_a = render_ai_repair_json(&diagnostics);
        let json_b = render_ai_repair_json(&diagnostics);
        assert_eq!(
            json_a, json_b,
            "JSON output must be byte-for-byte deterministic"
        );

        let envelope: AiRepairEnvelope =
            serde_json::from_str(&json_a).expect("AI repair JSON must deserialize");
        assert!(envelope.deterministic_one_step_ready);
        assert_eq!(envelope.machine_applicable_count, diagnostics.len());

        let fixed = apply_machine_applicable_fixes(broken, &diagnostics);
        assert_eq!(
            fixed,
            concat!(
                "unit USD\n",
                "type Vault {\n",
                "  balance: USD = 500USD\n",
                "  fn debit(amt: USD) -> Outcome<USD, Text> {\n",
                "    bind next = balance - amt\n",
                "    check balance >= 0USD else { Err(\"overdraft\")? }\n",
                "    balance <- next\n",
                "    Ok(balance)\n",
                "  }\n",
                "}\n"
            )
        );

        let after_second_pass = engine.diagnose_source("vault.gift", &fixed);
        assert!(
            after_second_pass.is_empty(),
            "1-step deterministic repair must converge to 0 remaining diagnostics"
        );
    }

    #[test]
    fn apply_fixes_ignores_non_machine_applicable_and_handles_overlaps_safely() {
        let source = "let x = 1;";
        let idx = LineIndex::new(source);
        let d_overlap = P1StructuredDiagnostic::new(
            ERR_E_SYN_LEGACY_LET,
            DiagnosticDomain::Syn,
            DiagnosticSeverity::Error,
            "legacy let",
            idx.span_from_bytes("t.gift", source, 0, 3),
        )
        .with_fix(FixItEdit::machine_applicable(0, 3, "bind"))
        .with_fix(FixItEdit::machine_applicable(1, 4, "CONFLICT"))
        .with_fix(FixItEdit::maybe_incorrect(8, 9, "999"))
        .with_fix(FixItEdit::machine_applicable(9, 10, ""));

        let fixed = apply_machine_applicable_fixes(source, &[d_overlap]);
        assert_eq!(fixed, "bind x = 1");
    }

    #[test]
    fn invariant_and_exhaustiveness_witnesses_render_compact_and_repair() {
        let engine = P1DiagnosticRepairEngine::new();
        let source = "match status {\n  .Open => 1\n}\n";
        let close_brace = source.rfind('}').expect("closing brace");
        let pat_diag = engine.emit_non_exhaustive_match(
            "status.gift",
            source,
            close_brace,
            vec![".Closed".to_string()],
        );
        assert_eq!(pat_diag.domain, DiagnosticDomain::Pat);
        assert!(pat_diag.render_llm_compact().contains("missing .Closed"));

        let fixed_match = apply_machine_applicable_fixes(source, &[pat_diag]);
        assert!(fixed_match.contains(".Closed => decide(\"handle .Closed\")"));

        let mut assignments = BTreeMap::new();
        assignments.insert("buyer".to_string(), "200USD".to_string());
        assignments.insert("seller".to_string(), "0USD".to_string());
        let ver_diag = engine.emit_invariant_violation(
            "escrow.gift",
            source,
            0,
            5,
            "keep buyer + seller == old(buyer) + old(seller)",
            assignments,
            None,
        );
        assert_eq!(ver_diag.domain, DiagnosticDomain::Ver);
        assert!(
            ver_diag
                .render_llm_compact()
                .contains("buyer=200USD,seller=0USD violates keep")
        );
    }

    #[test]
    fn line_index_handles_utf8_and_multiline_spans() {
        let source = "// \u{6CE8}\u{91CA}\nbind amount = 10;\n";
        let idx = LineIndex::new(source);
        let semi = source.rfind(';').expect("semicolon");
        let span = idx.span_from_bytes("utf8.gift", source, semi, semi + 1);
        assert_eq!(span.start_line, 2);
        assert_eq!(span.start_col, 17);
        assert_eq!(span.end_line, 2);
        assert_eq!(span.end_col, 18);
    }
}
