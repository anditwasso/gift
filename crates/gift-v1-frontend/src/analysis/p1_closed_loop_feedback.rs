// SPDX-License-Identifier: MPL-2.0
//! @spec(CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
//!
//! Gift v1.0 Four-Stage Closed-Loop Engineering Feedback Engine.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Zero panics in library paths (total error handling, no unchecked indexing)
//! - Zero floating-point types or operations (integer basis points `0..=10_000`)
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero hash-randomized maps/sets)
//! - Zero lint suppression attributes
//!
//! Four closed-loop stages:
//! 1. **Evidence Lattice**: Totally ordered `EvidenceLevel` (`Draft < Guarded < Dst < Proven`).
//! 2. **Feedback Ingestion**: Deterministic conversion of production `FeedbackEvent`s
//!    (`IncidentReplay`, `ShadowDivergence`, `ContractDrift`, `SloBreach`, `RollbackTrigger`)
//!    into minimal `.gift` regression tests, candidate `always`/`never` constraint patches,
//!    `decide("INCIDENT-...")` human approval holes, escalated minimum evidence levels,
//!    and domain-separated SHA-256 fingerprints.
//! 3. **Spec Traceability Matrix**: Line-accurate `.gift` scanner linking `// @req(...)`
//!    annotations to `unit`/`type`/`port`/`fn` declarations, `always`/`keep`/`never`
//!    constraints, open `decide(...)` holes, and effective evidence levels.
//! 4. **Zone A/B/C Evidence Gate**: Policy evaluator enforcing minimum evidence tiers,
//!    requirement coverage thresholds, open-hole blocking, and rollback recommendations.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Domain separator for feedback event SHA-256 fingerprints.
pub const FEEDBACK_FINGERPRINT_DOMAIN: &[u8] = b"GIFT-CLOSED-LOOP-FEEDBACK-V1\0";

/// Domain separator for spec trace matrix SHA-256 fingerprints.
pub const TRACE_MATRIX_FINGERPRINT_DOMAIN: &[u8] = b"GIFT-SPEC-TRACE-MATRIX-V1\0";

/// Diagnostic code when a feedback event fails input validation.
pub const ERR_FEEDBACK_INVALID_EVENT: &str = "E-LOOP-INVALID-EVENT";

/// Diagnostic code for incident replay regressions.
pub const ERR_LOOP_INCIDENT_REPLAY: &str = "E-LOOP-INCIDENT-REPLAY";

/// Diagnostic code for shadow divergence regressions.
pub const ERR_LOOP_SHADOW_DIVERGENCE: &str = "E-LOOP-SHADOW-DIVERGENCE";

/// Diagnostic code for contract drift regressions.
pub const ERR_LOOP_CONTRACT_DRIFT: &str = "E-LOOP-CONTRACT-DRIFT";

/// Diagnostic code for SLO breach regressions.
pub const ERR_LOOP_SLO_BREACH: &str = "E-LOOP-SLO-BREACH";

/// Diagnostic code for rollback trigger regressions.
pub const ERR_LOOP_ROLLBACK_TRIGGER: &str = "E-LOOP-ROLLBACK-TRIGGER";

/// Gate violation code for any unresolved `decide(...)` hole.
pub const ERR_GATE_OPEN_DECIDE_HOLE: &str = "E-GATE-OPEN-DECIDE-HOLE";

/// Gate violation code for an unresolved `decide("INCIDENT-...")` hole.
pub const ERR_GATE_INCIDENT_HOLE_OPEN: &str = "E-GATE-INCIDENT-HOLE-OPEN";

/// Gate violation code when achieved evidence is below policy minimum.
pub const ERR_GATE_EVIDENCE_INSUFFICIENT: &str = "E-GATE-EVIDENCE-INSUFFICIENT";

/// Gate violation code when requirement-to-constraint coverage is below threshold.
pub const ERR_GATE_COVERAGE_LOW: &str = "E-GATE-COVERAGE-LOW";

/// Gate violation code when a mandatory requirement ID is absent from the trace matrix.
pub const ERR_GATE_MISSING_REQ: &str = "E-GATE-MISSING-REQ";

// ============================================================================
// Stage 1: Totally Ordered Evidence Lattice
// ============================================================================

/// Four-tier verification evidence lattice with strict total order:
/// `Draft < Guarded < Dst < Proven`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceLevel {
    /// Exploratory or incomplete artifact (or contains open `decide` holes).
    Draft = 0,
    /// Guarded by static type/effect checks and runtime/invariant assertions.
    Guarded = 1,
    /// Verified under deterministic simulation testing (DST) across seeded traces.
    Dst = 2,
    /// Formally proven with zero open holes and machine-checked proof certificates.
    Proven = 3,
}

impl EvidenceLevel {
    /// Returns the canonical lowercase identifier for this evidence level.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Guarded => "guarded",
            Self::Dst => "dst",
            Self::Proven => "proven",
        }
    }

    /// Returns the human-readable title-case label for this evidence level.
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Guarded => "Guarded",
            Self::Dst => "Dst",
            Self::Proven => "Proven",
        }
    }

    /// Returns the numeric ordinal rank (`0..=3`).
    pub fn rank(self) -> u8 {
        match self {
            Self::Draft => 0,
            Self::Guarded => 1,
            Self::Dst => 2,
            Self::Proven => 3,
        }
    }

    /// Parses an evidence level from canonical or shorthand text (case-insensitive).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "draft" | "l0" => Ok(Self::Draft),
            "guarded" | "l1" => Ok(Self::Guarded),
            "dst" | "l2" => Ok(Self::Dst),
            "proven" | "l3" => Ok(Self::Proven),
            _ => Err(format!(
                "invalid evidence level `{}`: expected one of draft, guarded, dst, proven",
                raw.trim()
            )),
        }
    }

    /// Escalates the evidence level by one tier, saturating at `Proven`.
    pub fn escalate(self) -> Self {
        match self {
            Self::Draft => Self::Guarded,
            Self::Guarded => Self::Dst,
            Self::Dst | Self::Proven => Self::Proven,
        }
    }

    /// Returns `true` if `self` satisfies or exceeds `required`.
    pub fn meets(self, required: Self) -> bool {
        self >= required
    }
}

impl fmt::Display for EvidenceLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EvidenceLevel {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

// ============================================================================
// Stage 2: Production Feedback Ingestion Engine
// ============================================================================

/// Five canonical production feedback event categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackEventKind {
    /// Production incident captured for deterministic replay.
    IncidentReplay,
    /// Behavioral divergence between primary and shadow execution.
    ShadowDivergence,
    /// Schema, port, or API contract drift detected at runtime.
    ContractDrift,
    /// Service-level objective (latency, error budget, throughput) breach.
    SloBreach,
    /// Automated or operator-initiated rollback trigger.
    RollbackTrigger,
}

impl FeedbackEventKind {
    /// Returns the canonical snake_case identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::IncidentReplay => "incident_replay",
            Self::ShadowDivergence => "shadow_divergence",
            Self::ContractDrift => "contract_drift",
            Self::SloBreach => "slo_breach",
            Self::RollbackTrigger => "rollback_trigger",
        }
    }

    /// Returns the associated Gift diagnostic code.
    pub fn diagnostic_code(self) -> &'static str {
        match self {
            Self::IncidentReplay => ERR_LOOP_INCIDENT_REPLAY,
            Self::ShadowDivergence => ERR_LOOP_SHADOW_DIVERGENCE,
            Self::ContractDrift => ERR_LOOP_CONTRACT_DRIFT,
            Self::SloBreach => ERR_LOOP_SLO_BREACH,
            Self::RollbackTrigger => ERR_LOOP_ROLLBACK_TRIGGER,
        }
    }

    /// Returns the baseline minimum `EvidenceLevel` required after this feedback kind.
    pub fn baseline_required_evidence(self) -> EvidenceLevel {
        match self {
            Self::SloBreach => EvidenceLevel::Guarded,
            Self::IncidentReplay | Self::ShadowDivergence | Self::ContractDrift => {
                EvidenceLevel::Dst
            }
            Self::RollbackTrigger => EvidenceLevel::Proven,
        }
    }

    /// Parses a `FeedbackEventKind` from canonical text.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "incident_replay" | "incidentreplay" => Ok(Self::IncidentReplay),
            "shadow_divergence" | "shadowdivergence" => Ok(Self::ShadowDivergence),
            "contract_drift" | "contractdrift" => Ok(Self::ContractDrift),
            "slo_breach" | "slobreach" => Ok(Self::SloBreach),
            "rollback_trigger" | "rollbacktrigger" => Ok(Self::RollbackTrigger),
            _ => Err(format!("unknown feedback event kind `{}`", raw.trim())),
        }
    }
}

impl fmt::Display for FeedbackEventKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured production feedback event deserializable from JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackEvent {
    /// Unique event or incident identifier (e.g. `"2026-0042"`).
    pub event_id: String,
    /// Classification of the production feedback signal.
    pub kind: FeedbackEventKind,
    /// Target Gift `unit` name affected by the event.
    pub target_unit: String,
    /// Target function or transition symbol within `target_unit`.
    pub target_symbol: String,
    /// Triggering state field, port field, or metric identifier.
    pub trigger_field: String,
    /// Observed anomalous value captured in production.
    pub observed_value: String,
    /// Expected invariant predicate (optional; synthesized if empty).
    #[serde(default)]
    pub expected_predicate: String,
    /// Current evidence level of the affected module prior to ingestion.
    #[serde(default)]
    pub current_evidence: Option<EvidenceLevel>,
    /// Optional linked requirement ID (e.g. `"REQ-PAY-001"`).
    #[serde(default)]
    pub requirement_id: Option<String>,
    /// Optional deterministic replay seed.
    #[serde(default)]
    pub trace_seed: Option<u64>,
    /// Optional human-readable incident summary.
    #[serde(default)]
    pub summary: String,
}

impl FeedbackEvent {
    /// Deserializes a `FeedbackEvent` from a JSON string without panicking.
    pub fn from_json(raw_json: &str) -> Result<Self, String> {
        serde_json::from_str(raw_json)
            .map_err(|err| format!("{ERR_FEEDBACK_INVALID_EVENT}: invalid JSON payload: {err}"))
    }
}

/// Deterministic output produced by ingesting a `FeedbackEvent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackIngestReport {
    /// Echoed event identifier.
    pub event_id: String,
    /// Echoed feedback event kind.
    pub kind: FeedbackEventKind,
    /// Diagnostic code assigned to the regression.
    pub diagnostic_code: String,
    /// Minimal reproducible `.gift` regression test source.
    pub regression_test_gift: String,
    /// Candidate `always`/`never` constraint patch text.
    pub constraint_patch_gift: String,
    /// Generated `decide("INCIDENT-...")` human approval hole.
    pub approval_hole: String,
    /// Escalated minimum `EvidenceLevel` required to close the loop.
    pub required_evidence_level: EvidenceLevel,
    /// 64-character lowercase hex SHA-256 fingerprint over canonical inputs and outputs.
    pub sha256_fingerprint: String,
}

struct NormalizedEventFields {
    safe_id_upper: String,
    safe_unit: String,
    safe_symbol: String,
    safe_field: String,
    safe_observed: String,
    req_tag: String,
    predicate: String,
    diagnostic_code: String,
}

/// Converts a production `FeedbackEvent` into deterministic closed-loop artifacts:
/// (a) minimal `.gift` regression test, (b) candidate `always`/`never` constraint patch,
/// (c) `decide("INCIDENT-...")` human approval hole, (d) escalated `EvidenceLevel`,
/// and a domain-separated SHA-256 fingerprint.
pub fn ingest_feedback_event(event: &FeedbackEvent) -> Result<FeedbackIngestReport, String> {
    let event_id = event.event_id.trim();
    let target_unit = event.target_unit.trim();
    let target_symbol = event.target_symbol.trim();
    let trigger_field = event.trigger_field.trim();
    let observed_value = event.observed_value.trim();

    if event_id.is_empty() {
        return Err(format!(
            "{ERR_FEEDBACK_INVALID_EVENT}: `event_id` must not be empty"
        ));
    }
    if target_unit.is_empty() {
        return Err(format!(
            "{ERR_FEEDBACK_INVALID_EVENT}: `target_unit` must not be empty"
        ));
    }
    if target_symbol.is_empty() {
        return Err(format!(
            "{ERR_FEEDBACK_INVALID_EVENT}: `target_symbol` must not be empty"
        ));
    }
    if trigger_field.is_empty() {
        return Err(format!(
            "{ERR_FEEDBACK_INVALID_EVENT}: `trigger_field` must not be empty"
        ));
    }
    if observed_value.is_empty() {
        return Err(format!(
            "{ERR_FEEDBACK_INVALID_EVENT}: `observed_value` must not be empty"
        ));
    }

    let safe_id_upper = sanitize_incident_tag(event_id);
    let safe_unit = sanitize_gift_ident(target_unit, "Unit");
    let safe_symbol = sanitize_gift_ident(target_symbol, "op");
    let safe_field = sanitize_gift_ident(trigger_field, "field");
    let safe_observed = sanitize_literal(observed_value);

    let req_tag = match event.requirement_id.as_deref().map(str::trim) {
        Some(req) if !req.is_empty() => sanitize_single_line(req),
        _ => format!("INCIDENT-{safe_id_upper}"),
    };

    let predicate = if event.expected_predicate.trim().is_empty() {
        format!("{safe_field} != {safe_observed}")
    } else {
        sanitize_single_line(event.expected_predicate.trim())
    };

    let norm = NormalizedEventFields {
        safe_id_upper,
        safe_unit,
        safe_symbol,
        safe_field,
        safe_observed,
        req_tag,
        predicate,
        diagnostic_code: event.kind.diagnostic_code().to_string(),
    };

    let baseline = event.kind.baseline_required_evidence();
    let escalated_from_current = event
        .current_evidence
        .map(EvidenceLevel::escalate)
        .unwrap_or(baseline);
    let required_evidence_level = if baseline >= escalated_from_current {
        baseline
    } else {
        escalated_from_current
    };

    let approval_hole = format!(
        "decide(\"INCIDENT-{}: approve {} patch for {}.{}.{}\")",
        norm.safe_id_upper,
        event.kind.as_str(),
        norm.safe_unit,
        norm.safe_symbol,
        norm.safe_field
    );

    let constraint_patch_gift = build_constraint_patch(event.kind, &norm);
    let regression_test_gift =
        build_regression_test(event, &norm, &approval_hole, required_evidence_level);

    let sha256_fingerprint = compute_feedback_fingerprint(
        event,
        &norm.diagnostic_code,
        &regression_test_gift,
        &constraint_patch_gift,
        &approval_hole,
        required_evidence_level,
    );

    Ok(FeedbackIngestReport {
        event_id: event_id.to_string(),
        kind: event.kind,
        diagnostic_code: norm.diagnostic_code,
        regression_test_gift,
        constraint_patch_gift,
        approval_hole,
        required_evidence_level,
        sha256_fingerprint,
    })
}

fn build_constraint_patch(kind: FeedbackEventKind, norm: &NormalizedEventFields) -> String {
    match kind {
        FeedbackEventKind::IncidentReplay => format!(
            "always {}\nnever {} == {}",
            norm.predicate, norm.safe_field, norm.safe_observed
        ),
        FeedbackEventKind::ShadowDivergence => format!(
            "always shadow_parity({}, {}, {})\nnever shadow_delta({}) == {}",
            norm.safe_unit, norm.safe_symbol, norm.safe_field, norm.safe_field, norm.safe_observed
        ),
        FeedbackEventKind::ContractDrift => format!(
            "always contract_compat({}, {})\nnever contract_drift({}) == {}",
            norm.safe_unit, norm.safe_field, norm.safe_field, norm.safe_observed
        ),
        FeedbackEventKind::SloBreach => format!(
            "always {}\nnever slo_breach({}, {}) == {}",
            norm.predicate, norm.safe_symbol, norm.safe_field, norm.safe_observed
        ),
        FeedbackEventKind::RollbackTrigger => format!(
            "never {} == {}\nalways {}",
            norm.safe_field, norm.safe_observed, norm.predicate
        ),
    }
}

fn build_regression_test(
    event: &FeedbackEvent,
    norm: &NormalizedEventFields,
    approval_hole: &str,
    required_evidence: EvidenceLevel,
) -> String {
    let seed_line = match event.trace_seed {
        Some(seed) => format!("// replay_seed: {seed}\n"),
        None => String::new(),
    };
    let summary_line = if event.summary.trim().is_empty() {
        String::new()
    } else {
        format!("// summary: {}\n", sanitize_single_line(event.summary.trim()))
    };
    let repro_unit = format!("Repro_{}", norm.safe_id_upper);
    let repro_fn = format!("repro_{}", norm.safe_symbol);

    match event.kind {
        FeedbackEventKind::IncidentReplay
        | FeedbackEventKind::ContractDrift
        | FeedbackEventKind::RollbackTrigger => {
            format!(
                "// @req({req})\n// @evidence({ev})\n{seed}{summary}unit {repro_unit} {{\n    always {pred}\n    never {field} == {obs}\n    fn {repro_fn}() {{\n        let {field} = {obs} //~ ERROR {diag}\n        {hole}\n    }}\n}}\n",
                req = norm.req_tag,
                ev = required_evidence.as_str(),
                seed = seed_line,
                summary = summary_line,
                repro_unit = repro_unit,
                pred = norm.predicate,
                field = norm.safe_field,
                obs = norm.safe_observed,
                repro_fn = repro_fn,
                diag = norm.diagnostic_code,
                hole = approval_hole,
            )
        }
        FeedbackEventKind::ShadowDivergence | FeedbackEventKind::SloBreach => {
            format!(
                "// @req({req})\n// @evidence({ev})\n{seed}{summary}unit {repro_unit} {{\n    always {pred}\n    fn {repro_fn}() {{\n        //~ ERROR {diag}: observed {field} = {obs}\n        let {field} = {obs}\n        {hole}\n    }}\n}}\n",
                req = norm.req_tag,
                ev = required_evidence.as_str(),
                seed = seed_line,
                summary = summary_line,
                repro_unit = repro_unit,
                pred = norm.predicate,
                field = norm.safe_field,
                obs = norm.safe_observed,
                repro_fn = repro_fn,
                diag = norm.diagnostic_code,
                hole = approval_hole,
            )
        }
    }
}

fn compute_feedback_fingerprint(
    event: &FeedbackEvent,
    diagnostic_code: &str,
    regression_test_gift: &str,
    constraint_patch_gift: &str,
    approval_hole: &str,
    required_evidence_level: EvidenceLevel,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(FEEDBACK_FINGERPRINT_DOMAIN);
    hash_len_prefixed(&mut hasher, event.event_id.trim().as_bytes());
    hash_len_prefixed(&mut hasher, event.kind.as_str().as_bytes());
    hash_len_prefixed(&mut hasher, event.target_unit.trim().as_bytes());
    hash_len_prefixed(&mut hasher, event.target_symbol.trim().as_bytes());
    hash_len_prefixed(&mut hasher, event.trigger_field.trim().as_bytes());
    hash_len_prefixed(&mut hasher, event.observed_value.trim().as_bytes());
    hash_len_prefixed(&mut hasher, event.expected_predicate.trim().as_bytes());
    hash_len_prefixed(
        &mut hasher,
        event
            .current_evidence
            .map(EvidenceLevel::as_str)
            .unwrap_or("")
            .as_bytes(),
    );
    hash_len_prefixed(
        &mut hasher,
        event.requirement_id.as_deref().unwrap_or("").trim().as_bytes(),
    );
    let seed_bytes = event.trace_seed.unwrap_or(0).to_le_bytes();
    hash_len_prefixed(&mut hasher, &seed_bytes);
    hash_len_prefixed(&mut hasher, diagnostic_code.as_bytes());
    hash_len_prefixed(&mut hasher, regression_test_gift.as_bytes());
    hash_len_prefixed(&mut hasher, constraint_patch_gift.as_bytes());
    hash_len_prefixed(&mut hasher, approval_hole.as_bytes());
    hash_len_prefixed(&mut hasher, required_evidence_level.as_str().as_bytes());

    let digest = hasher.finalize();
    encode_lower_hex(&digest)
}

// ============================================================================
// Stage 3: Spec Traceability Matrix Scanner
// ============================================================================

/// Declaration kinds scanned in `.gift` source files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclKind {
    Unit,
    Type,
    Port,
    Fn,
}

impl DeclKind {
    /// Returns the canonical keyword text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unit => "unit",
            Self::Type => "type",
            Self::Port => "port",
            Self::Fn => "fn",
        }
    }
}

/// Constraint keyword kinds scanned in `.gift` source files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintKind {
    Always,
    Keep,
    Never,
}

impl ConstraintKind {
    /// Returns the canonical keyword text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Keep => "keep",
            Self::Never => "never",
        }
    }
}

/// A scanned `.gift` declaration entry (`unit`, `type`, `port`, or `fn`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclTraceEntry {
    pub kind: DeclKind,
    pub name: String,
    pub line: usize,
    pub requirements: BTreeSet<String>,
}

/// A scanned `.gift` constraint entry (`always`, `keep`, or `never`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstraintTraceEntry {
    pub kind: ConstraintKind,
    pub expression: String,
    pub line: usize,
    pub owner_decl: Option<String>,
    pub requirements: BTreeSet<String>,
}

/// A scanned unresolved `decide(...)` hole entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecideHoleEntry {
    pub label: String,
    pub line: usize,
    pub owner_decl: Option<String>,
    pub requirements: BTreeSet<String>,
    pub is_incident_hole: bool,
}

/// Per-requirement traceability row mapping Requirement -> Declarations -> Constraints -> Holes -> Evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecTraceRow {
    pub requirement_id: String,
    pub decl_names: BTreeSet<String>,
    pub constraint_lines: Vec<usize>,
    pub open_holes: Vec<String>,
    pub evidence_level: EvidenceLevel,
    pub covered: bool,
}

/// Deterministic integer-only coverage statistics (`0..=10_000` basis points).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceCoverageStats {
    pub total_requirements: usize,
    pub covered_requirements: usize,
    pub requirements_with_open_holes: usize,
    pub total_decls: usize,
    pub total_constraints: usize,
    pub total_open_holes: usize,
    /// Requirement coverage in integer basis points (`10_000` = 100.00%).
    pub constraint_coverage_bps: u32,
}

/// Complete specification traceability matrix extracted from a `.gift` source file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecTraceMatrix {
    pub source_name: String,
    pub declarations: Vec<DeclTraceEntry>,
    pub constraints: Vec<ConstraintTraceEntry>,
    pub holes: Vec<DecideHoleEntry>,
    pub rows: Vec<SpecTraceRow>,
    pub coverage: TraceCoverageStats,
    pub achieved_evidence: EvidenceLevel,
    pub matrix_sha256: String,
}

struct ReqAccumulator {
    decl_names: BTreeSet<String>,
    constraint_lines: Vec<usize>,
    open_holes: Vec<String>,
    explicit_evidence: Option<EvidenceLevel>,
}

impl ReqAccumulator {
    fn new() -> Self {
        Self {
            decl_names: BTreeSet::new(),
            constraint_lines: Vec::new(),
            open_holes: Vec::new(),
            explicit_evidence: None,
        }
    }
}

/// Scans `.gift` source code for `unit`, `type`, `port`, `fn`, `always`, `keep`,
/// `never`, `decide(...)`, `// @req(...)`, and `// @evidence(...)` annotations,
/// producing a deterministic requirement->constraint->hole->evidence matrix.
pub fn build_spec_trace_matrix(source_name: &str, source: &str) -> SpecTraceMatrix {
    let mut declarations: Vec<DeclTraceEntry> = Vec::new();
    let mut constraints: Vec<ConstraintTraceEntry> = Vec::new();
    let mut holes: Vec<DecideHoleEntry> = Vec::new();
    let mut req_map: BTreeMap<String, ReqAccumulator> = BTreeMap::new();

    let mut pending_reqs: BTreeSet<String> = BTreeSet::new();
    let mut pending_evidence: Option<EvidenceLevel> = None;
    let mut file_evidence_annotations: Vec<EvidenceLevel> = Vec::new();

    let mut current_owner: Option<String> = None;
    let mut current_owner_reqs: BTreeSet<String> = BTreeSet::new();
    let mut current_owner_evidence: Option<EvidenceLevel> = None;
    let mut brace_depth: usize = 0;

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx.saturating_add(1);
        let (code_part, comment_part) = split_code_and_comment(raw_line);

        let line_reqs = extract_req_annotations(comment_part);
        for req in &line_reqs {
            req_map.entry(req.clone()).or_insert_with(ReqAccumulator::new);
            pending_reqs.insert(req.clone());
        }

        if let Some(ev) = extract_evidence_annotation(comment_part) {
            file_evidence_annotations.push(ev);
            pending_evidence = Some(ev);
            for req in &pending_reqs {
                let entry = req_map.entry(req.clone()).or_insert_with(ReqAccumulator::new);
                entry.explicit_evidence = Some(ev);
            }
        }

        let trimmed = code_part.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Track block scope transitions cleanly.
        let opens = count_braces_outside_strings(trimmed, '{');
        let closes = count_braces_outside_strings(trimmed, '}');

        // 1. Scan declarations (`unit`, `type`, `port`, `fn`).
        if let Some((decl_kind, decl_name)) = parse_declaration_head(trimmed) {
            let mut active_reqs = BTreeSet::new();
            if brace_depth > 0 {
                active_reqs.extend(current_owner_reqs.iter().cloned());
            }
            active_reqs.extend(pending_reqs.iter().cloned());

            let effective_ev = pending_evidence.or(if brace_depth > 0 {
                current_owner_evidence
            } else {
                None
            });

            for req in &active_reqs {
                let entry = req_map.entry(req.clone()).or_insert_with(ReqAccumulator::new);
                entry.decl_names.insert(decl_name.clone());
                if let Some(ev) = effective_ev {
                    entry.explicit_evidence = Some(match entry.explicit_evidence {
                        Some(prev) => prev.min(ev),
                        None => ev,
                    });
                }
            }

            declarations.push(DeclTraceEntry {
                kind: decl_kind,
                name: decl_name.clone(),
                line: line_no,
                requirements: active_reqs.clone(),
            });

            if brace_depth == 0 {
                current_owner = Some(decl_name);
                current_owner_reqs = active_reqs;
                current_owner_evidence = pending_evidence;
            }
            pending_reqs.clear();
            pending_evidence = None;
        }

        // 2. Scan constraints (`always`, `keep`, `never`).
        if let Some((c_kind, expr)) = parse_constraint_line(trimmed) {
            let mut active_reqs = current_owner_reqs.clone();
            active_reqs.extend(pending_reqs.iter().cloned());

            for req in &active_reqs {
                let entry = req_map.entry(req.clone()).or_insert_with(ReqAccumulator::new);
                entry.constraint_lines.push(line_no);
                if let Some(ev) = pending_evidence.or(current_owner_evidence) {
                    entry.explicit_evidence = Some(match entry.explicit_evidence {
                        Some(prev) => prev.min(ev),
                        None => ev,
                    });
                }
            }

            constraints.push(ConstraintTraceEntry {
                kind: c_kind,
                expression: expr,
                line: line_no,
                owner_decl: current_owner.clone(),
                requirements: active_reqs,
            });
            pending_reqs.clear();
            pending_evidence = None;
        }

        // 3. Scan `decide(...)` holes anywhere in the code portion of the line.
        let line_holes = extract_decide_holes(trimmed);
        if !line_holes.is_empty() {
            let mut active_reqs = current_owner_reqs.clone();
            active_reqs.extend(pending_reqs.iter().cloned());

            for label in line_holes {
                let is_incident_hole = label.starts_with("INCIDENT-");
                for req in &active_reqs {
                    let entry = req_map.entry(req.clone()).or_insert_with(ReqAccumulator::new);
                    entry.open_holes.push(label.clone());
                }
                holes.push(DecideHoleEntry {
                    label,
                    line: line_no,
                    owner_decl: current_owner.clone(),
                    requirements: active_reqs.clone(),
                    is_incident_hole,
                });
            }
            pending_reqs.clear();
            pending_evidence = None;
        }

        brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);
        if brace_depth == 0 && closes > 0 {
            current_owner = None;
            current_owner_reqs.clear();
            current_owner_evidence = None;
        }
    }

    let mut rows: Vec<SpecTraceRow> = Vec::with_capacity(req_map.len());
    let mut covered_requirements: usize = 0;
    let mut requirements_with_open_holes: usize = 0;

    for (req_id, acc) in req_map {
        let has_open_hole = !acc.open_holes.is_empty();
        if has_open_hole {
            requirements_with_open_holes = requirements_with_open_holes.saturating_add(1);
        }

        let covered = !acc.constraint_lines.is_empty() && !has_open_hole;
        if covered {
            covered_requirements = covered_requirements.saturating_add(1);
        }

        let row_evidence = if has_open_hole {
            EvidenceLevel::Draft
        } else if let Some(explicit) = acc.explicit_evidence {
            explicit
        } else if !acc.constraint_lines.is_empty() {
            EvidenceLevel::Guarded
        } else {
            EvidenceLevel::Draft
        };

        rows.push(SpecTraceRow {
            requirement_id: req_id,
            decl_names: acc.decl_names,
            constraint_lines: acc.constraint_lines,
            open_holes: acc.open_holes,
            evidence_level: row_evidence,
            covered,
        });
    }

    let total_requirements = rows.len();
    let constraint_coverage_bps = compute_bps(covered_requirements, total_requirements);

    let achieved_evidence = if !holes.is_empty() {
        EvidenceLevel::Draft
    } else if !file_evidence_annotations.is_empty() {
        file_evidence_annotations
            .iter()
            .copied()
            .min()
            .unwrap_or(EvidenceLevel::Draft)
    } else if !constraints.is_empty()
        && (total_requirements == 0 || covered_requirements == total_requirements)
    {
        EvidenceLevel::Guarded
    } else {
        EvidenceLevel::Draft
    };

    let coverage = TraceCoverageStats {
        total_requirements,
        covered_requirements,
        requirements_with_open_holes,
        total_decls: declarations.len(),
        total_constraints: constraints.len(),
        total_open_holes: holes.len(),
        constraint_coverage_bps,
    };

    let matrix_sha256 = compute_matrix_fingerprint(
        source_name,
        &declarations,
        &constraints,
        &holes,
        &rows,
        achieved_evidence,
    );

    SpecTraceMatrix {
        source_name: source_name.to_string(),
        declarations,
        constraints,
        holes,
        rows,
        coverage,
        achieved_evidence,
        matrix_sha256,
    }
}

fn compute_bps(numerator: usize, denominator: usize) -> u32 {
    if denominator == 0 {
        return 0;
    }
    let num_u64 = u64::try_from(numerator).unwrap_or(u64::MAX);
    let den_u64 = u64::try_from(denominator).unwrap_or(u64::MAX);
    if den_u64 == 0 {
        return 0;
    }
    let scaled = num_u64.saturating_mul(10_000) / den_u64;
    let clamped = scaled.min(10_000);
    u32::try_from(clamped).unwrap_or(10_000)
}

fn compute_matrix_fingerprint(
    source_name: &str,
    declarations: &[DeclTraceEntry],
    constraints: &[ConstraintTraceEntry],
    holes: &[DecideHoleEntry],
    rows: &[SpecTraceRow],
    achieved_evidence: EvidenceLevel,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(TRACE_MATRIX_FINGERPRINT_DOMAIN);
    hash_len_prefixed(&mut hasher, source_name.as_bytes());
    hash_len_prefixed(&mut hasher, achieved_evidence.as_str().as_bytes());
    for d in declarations {
        hash_len_prefixed(&mut hasher, d.kind.as_str().as_bytes());
        hash_len_prefixed(&mut hasher, d.name.as_bytes());
        hash_len_prefixed(&mut hasher, &(d.line as u64).to_le_bytes());
    }
    for c in constraints {
        hash_len_prefixed(&mut hasher, c.kind.as_str().as_bytes());
        hash_len_prefixed(&mut hasher, c.expression.as_bytes());
        hash_len_prefixed(&mut hasher, &(c.line as u64).to_le_bytes());
    }
    for h in holes {
        hash_len_prefixed(&mut hasher, h.label.as_bytes());
        hash_len_prefixed(&mut hasher, &(h.line as u64).to_le_bytes());
    }
    for r in rows {
        hash_len_prefixed(&mut hasher, r.requirement_id.as_bytes());
        hash_len_prefixed(&mut hasher, r.evidence_level.as_str().as_bytes());
        hash_len_prefixed(&mut hasher, &[u8::from(r.covered)]);
    }
    let digest = hasher.finalize();
    encode_lower_hex(&digest)
}

// ============================================================================
// Stage 4: Zone A/B/C Release Evidence Gate
// ============================================================================

/// Gift execution zone governing release evidence strictness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionZone {
    /// Zone A: Pure verified core (financial/safety invariants; strictest gate).
    ZoneA,
    /// Zone B: Stateful/distributed services (DST + full invariant gate).
    ZoneB,
    /// Zone C: Edge/FFI host adapters (guarded boundary contracts).
    ZoneC,
}

impl ExecutionZone {
    /// Returns the canonical zone label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ZoneA => "zone_a",
            Self::ZoneB => "zone_b",
            Self::ZoneC => "zone_c",
        }
    }
}

impl fmt::Display for ExecutionZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Release gate policy parameterized by execution zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceGatePolicy {
    pub zone: ExecutionZone,
    pub min_evidence: EvidenceLevel,
    /// Minimum requirement-to-constraint coverage in basis points (`0..=10_000`).
    pub min_coverage_bps: u32,
    /// If `true`, any unresolved `decide(...)` hole blocks release.
    pub forbid_open_holes: bool,
    /// Mandatory requirement IDs that must be present and covered in the trace matrix.
    pub required_requirement_ids: BTreeSet<String>,
}

impl EvidenceGatePolicy {
    /// Constructs the canonical default release gate policy for a given execution zone.
    pub fn for_zone(zone: ExecutionZone) -> Self {
        match zone {
            ExecutionZone::ZoneA => Self {
                zone,
                min_evidence: EvidenceLevel::Proven,
                min_coverage_bps: 10_000,
                forbid_open_holes: true,
                required_requirement_ids: BTreeSet::new(),
            },
            ExecutionZone::ZoneB => Self {
                zone,
                min_evidence: EvidenceLevel::Dst,
                min_coverage_bps: 8_000,
                forbid_open_holes: true,
                required_requirement_ids: BTreeSet::new(),
            },
            ExecutionZone::ZoneC => Self {
                zone,
                min_evidence: EvidenceLevel::Guarded,
                min_coverage_bps: 5_000,
                forbid_open_holes: true,
                required_requirement_ids: BTreeSet::new(),
            },
        }
    }
}

/// Final release gate verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateDecision {
    /// Release satisfies all evidence, coverage, and zero-hole constraints.
    Allow,
    /// Release is blocked pending additional verification or hole closure.
    Block,
    /// Severe safety/incident breach detected; immediate rollback is recommended.
    RollbackRecommended,
}

/// Individual policy violation recorded by the evidence gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateViolation {
    pub code: String,
    pub message: String,
}

/// Actionable rollback recommendation produced when the gate fails severely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackAdvice {
    pub should_rollback: bool,
    pub reason: String,
    pub target_action: String,
}

/// Structured output of `evaluate_evidence_gate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceGateReport {
    pub source_name: String,
    pub zone: ExecutionZone,
    pub decision: GateDecision,
    pub passed: bool,
    pub achieved_evidence: EvidenceLevel,
    pub required_evidence: EvidenceLevel,
    pub open_hole_count: usize,
    pub incident_hole_count: usize,
    pub coverage_bps: u32,
    pub violations: Vec<GateViolation>,
    pub rollback_advice: RollbackAdvice,
}

/// Evaluates whether `matrix` satisfies the release gate `policy` for Zone A/B/C,
/// blocking unresolved `decide(...)` holes and issuing rollback recommendations
/// on incident holes or severe Zone A/evidence regressions.
pub fn evaluate_evidence_gate(
    matrix: &SpecTraceMatrix,
    policy: &EvidenceGatePolicy,
) -> EvidenceGateReport {
    let mut violations: Vec<GateViolation> = Vec::new();
    let open_hole_count = matrix.holes.len();
    let incident_hole_count = matrix.holes.iter().filter(|h| h.is_incident_hole).count();

    if policy.forbid_open_holes && open_hole_count > 0 {
        violations.push(GateViolation {
            code: ERR_GATE_OPEN_DECIDE_HOLE.to_string(),
            message: format!(
                "{} unresolved `decide(...)` hole(s) block release in {}",
                open_hole_count, policy.zone
            ),
        });
    }

    if incident_hole_count > 0 {
        violations.push(GateViolation {
            code: ERR_GATE_INCIDENT_HOLE_OPEN.to_string(),
            message: format!(
                "{} unresolved `decide(\"INCIDENT-...\")` approval hole(s) remain open",
                incident_hole_count
            ),
        });
    }

    if !matrix.achieved_evidence.meets(policy.min_evidence) {
        violations.push(GateViolation {
            code: ERR_GATE_EVIDENCE_INSUFFICIENT.to_string(),
            message: format!(
                "achieved evidence `{}` is below {} minimum `{}`",
                matrix.achieved_evidence, policy.zone, policy.min_evidence
            ),
        });
    }

    if policy.min_coverage_bps > 0
        && matrix.coverage.constraint_coverage_bps < policy.min_coverage_bps
    {
        violations.push(GateViolation {
            code: ERR_GATE_COVERAGE_LOW.to_string(),
            message: format!(
                "requirement constraint coverage {} bps is below {} threshold {} bps",
                matrix.coverage.constraint_coverage_bps, policy.zone, policy.min_coverage_bps
            ),
        });
    }

    let row_index: BTreeMap<&str, &SpecTraceRow> = matrix
        .rows
        .iter()
        .map(|r| (r.requirement_id.as_str(), r))
        .collect();

    for req_id in &policy.required_requirement_ids {
        match row_index.get(req_id.as_str()) {
            None => violations.push(GateViolation {
                code: ERR_GATE_MISSING_REQ.to_string(),
                message: format!("mandatory requirement `{req_id}` is missing from trace matrix"),
            }),
            Some(row) if !row.covered => violations.push(GateViolation {
                code: ERR_GATE_COVERAGE_LOW.to_string(),
                message: format!(
                    "mandatory requirement `{req_id}` is not covered by a closed constraint"
                ),
            }),
            Some(_) => {}
        }
    }

    let evidence_gap = policy
        .min_evidence
        .rank()
        .saturating_sub(matrix.achieved_evidence.rank());

    let (decision, passed, rollback_advice) = if violations.is_empty() {
        (
            GateDecision::Allow,
            true,
            RollbackAdvice {
                should_rollback: false,
                reason: "all zone evidence and zero-hole checks passed".to_string(),
                target_action: "proceed_with_release".to_string(),
            },
        )
    } else if incident_hole_count > 0
        || (policy.zone == ExecutionZone::ZoneA && evidence_gap >= 1)
        || evidence_gap >= 2
    {
        let reason = if incident_hole_count > 0 {
            format!(
                "open incident approval hole(s) ({incident_hole_count}) detected in {}",
                policy.zone
            )
        } else {
            format!(
                "severe evidence gap ({} < {}) in {}",
                matrix.achieved_evidence, policy.min_evidence, policy.zone
            )
        };
        (
            GateDecision::RollbackRecommended,
            false,
            RollbackAdvice {
                should_rollback: true,
                reason,
                target_action: format!(
                    "rollback_to_last_{}_verified_release",
                    policy.min_evidence.as_str()
                ),
            },
        )
    } else {
        (
            GateDecision::Block,
            false,
            RollbackAdvice {
                should_rollback: false,
                reason: format!(
                    "{} gate violation(s) in {}; resolve holes and upgrade evidence to `{}`",
                    violations.len(),
                    policy.zone,
                    policy.min_evidence
                ),
                target_action: format!(
                    "hold_release_until_{}_evidence_achieved",
                    policy.min_evidence.as_str()
                ),
            },
        )
    };

    EvidenceGateReport {
        source_name: matrix.source_name.clone(),
        zone: policy.zone,
        decision,
        passed,
        achieved_evidence: matrix.achieved_evidence,
        required_evidence: policy.min_evidence,
        open_hole_count,
        incident_hole_count,
        coverage_bps: matrix.coverage.constraint_coverage_bps,
        violations,
        rollback_advice,
    }
}

// ============================================================================
// Deterministic Zero-Panic Scanning & Formatting Helpers
// ============================================================================

fn hash_len_prefixed(hasher: &mut Sha256, bytes: &[u8]) {
    let len_u64 = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    hasher.update(len_u64.to_le_bytes());
    hasher.update(bytes);
}

fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX_DIGITS: [u8; 16] = *b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &b in bytes {
        let hi = usize::from(b >> 4);
        let lo = usize::from(b & 0x0f);
        if let Some(&c) = HEX_DIGITS.get(hi) {
            out.push(char::from(c));
        }
        if let Some(&c) = HEX_DIGITS.get(lo) {
            out.push(char::from(c));
        }
    }
    out
}

fn sanitize_single_line(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '\n' || ch == '\r' {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out.trim().to_string()
}

fn sanitize_incident_tag(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
        } else if ch == '-' || ch == '_' {
            out.push('_');
        }
    }
    if out.is_empty() {
        "UNKNOWN".to_string()
    } else {
        out
    }
}

fn sanitize_gift_ident(raw: &str, fallback_prefix: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        return fallback_prefix.to_string();
    }
    let starts_with_digit = trimmed
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false);
    if starts_with_digit {
        format!("{fallback_prefix}_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

fn sanitize_literal(raw: &str) -> String {
    let cleaned = sanitize_single_line(raw);
    let is_int = cleaned
        .strip_prefix('-')
        .unwrap_or(&cleaned)
        .chars()
        .all(|c| c.is_ascii_digit())
        && !cleaned.is_empty()
        && cleaned != "-";
    if is_int || cleaned == "true" || cleaned == "false" {
        cleaned
    } else {
        let escaped = cleaned.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }
}

fn split_code_and_comment(line: &str) -> (&str, &str) {
    let mut in_string = false;
    let mut escape = false;
    let mut prev_slash: Option<usize> = None;

    for (byte_idx, ch) in line.char_indices() {
        if in_string {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            prev_slash = None;
            continue;
        }

        if ch == '"' {
            in_string = true;
            prev_slash = None;
        } else if ch == '/' {
            if let Some(start_idx) = prev_slash {
                let code = line.get(..start_idx).unwrap_or("");
                let comment = line.get(start_idx..).unwrap_or("");
                return (code, comment);
            }
            prev_slash = Some(byte_idx);
        } else {
            prev_slash = None;
        }
    }

    (line, "")
}

fn count_braces_outside_strings(code: &str, target: char) -> usize {
    let mut in_string = false;
    let mut escape = false;
    let mut count: usize = 0;

    for ch in code.chars() {
        if in_string {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
        } else if ch == target {
            count = count.saturating_add(1);
        }
    }
    count
}

fn extract_req_annotations(comment: &str) -> Vec<String> {
    let mut reqs = Vec::new();
    let mut rest = comment;
    while let Some(pos) = rest.find("@req(") {
        let after_start = pos.saturating_add(5);
        let tail = rest.get(after_start..).unwrap_or("");
        if let Some(close_pos) = tail.find(')') {
            let inner = tail.get(..close_pos).unwrap_or("").trim();
            if !inner.is_empty() {
                for piece in inner.split(',') {
                    let trimmed = piece.trim();
                    if !trimmed.is_empty() {
                        reqs.push(trimmed.to_string());
                    }
                }
            }
            let next_start = close_pos.saturating_add(1);
            rest = tail.get(next_start..).unwrap_or("");
        } else {
            break;
        }
    }
    reqs
}

fn extract_evidence_annotation(comment: &str) -> Option<EvidenceLevel> {
    let pos = comment.find("@evidence(")?;
    let after_start = pos.saturating_add(10);
    let tail = comment.get(after_start..)?;
    let close_pos = tail.find(')')?;
    let inner = tail.get(..close_pos)?.trim();
    EvidenceLevel::parse(inner).ok()
}

fn parse_declaration_head(trimmed_code: &str) -> Option<(DeclKind, String)> {
    let stripped = trimmed_code
        .strip_prefix("pub ")
        .map(str::trim_start)
        .unwrap_or(trimmed_code);

    let (kind, rest) = if let Some(r) = strip_keyword(stripped, "unit") {
        (DeclKind::Unit, r)
    } else if let Some(r) = strip_keyword(stripped, "type") {
        (DeclKind::Type, r)
    } else if let Some(r) = strip_keyword(stripped, "port") {
        (DeclKind::Port, r)
    } else if let Some(r) = strip_keyword(stripped, "fn") {
        (DeclKind::Fn, r)
    } else {
        return None;
    };

    let name = take_leading_ident(rest.trim_start())?;
    Some((kind, name))
}

fn parse_constraint_line(trimmed_code: &str) -> Option<(ConstraintKind, String)> {
    let (kind, rest) = if let Some(r) = strip_keyword(trimmed_code, "always") {
        (ConstraintKind::Always, r)
    } else if let Some(r) = strip_keyword(trimmed_code, "keep") {
        (ConstraintKind::Keep, r)
    } else if let Some(r) = strip_keyword(trimmed_code, "never") {
        (ConstraintKind::Never, r)
    } else {
        return None;
    };

    let expr = rest.trim().trim_end_matches(';').trim();
    if expr.is_empty() {
        return None;
    }
    Some((kind, expr.to_string()))
}

fn strip_keyword<'a>(input: &'a str, kw: &str) -> Option<&'a str> {
    let rest = input.strip_prefix(kw)?;
    let next_ch = rest.chars().next()?;
    if next_ch.is_whitespace() {
        Some(rest)
    } else {
        None
    }
}

fn take_leading_ident(input: &str) -> Option<String> {
    let mut end_idx: usize = 0;
    for (idx, ch) in input.char_indices() {
        if idx == 0 {
            if !(ch.is_ascii_alphabetic() || ch == '_') {
                return None;
            }
        } else if !(ch.is_ascii_alphanumeric() || ch == '_') {
            break;
        }
        end_idx = idx.saturating_add(ch.len_utf8());
    }
    if end_idx == 0 {
        None
    } else {
        input.get(..end_idx).map(str::to_string)
    }
}

fn extract_decide_holes(code: &str) -> Vec<String> {
    let mut holes = Vec::new();
    let mut search_from: usize = 0;

    while let Some(slice) = code.get(search_from..) {
        let Some(rel_pos) = slice.find("decide(") else {
            break;
        };
        let abs_pos = search_from.saturating_add(rel_pos);

        // Enforce word boundary before `decide(`.
        let boundary_ok = if abs_pos == 0 {
            true
        } else {
            code.get(..abs_pos)
                .and_then(|prefix| prefix.chars().next_back())
                .map(|c| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(true)
        };

        let args_start = abs_pos.saturating_add(7);
        if boundary_ok {
            let tail = code.get(args_start..).unwrap_or("");
            let (label, consumed) = parse_decide_arg(tail);
            holes.push(label);
            search_from = args_start.saturating_add(consumed);
        } else {
            search_from = args_start;
        }
    }

    holes
}

fn parse_decide_arg(tail: &str) -> (String, usize) {
    let trimmed_offset = tail.len().saturating_sub(tail.trim_start().len());
    let rest = tail.get(trimmed_offset..).unwrap_or("");

    if let Some(after_open_quote) = rest.strip_prefix('"') {
        let mut label = String::new();
        let mut escape = false;
        for (idx, ch) in after_open_quote.char_indices() {
            if escape {
                label.push(ch);
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                let consumed = trimmed_offset
                    .saturating_add(1)
                    .saturating_add(idx)
                    .saturating_add(1);
                return (label, consumed);
            } else {
                label.push(ch);
            }
        }
        return (label, tail.len());
    }

    if let Some(close_paren) = rest.find(')') {
        let raw = rest.get(..close_paren).unwrap_or("").trim();
        let label = if raw.is_empty() {
            "<unlabeled>".to_string()
        } else {
            raw.to_string()
        };
        let consumed = trimmed_offset
            .saturating_add(close_paren)
            .saturating_add(1);
        (label, consumed)
    } else {
        ("<unlabeled>".to_string(), tail.len())
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_level_total_order_parse_display_and_escalate() {
        assert!(EvidenceLevel::Draft < EvidenceLevel::Guarded);
        assert!(EvidenceLevel::Guarded < EvidenceLevel::Dst);
        assert!(EvidenceLevel::Dst < EvidenceLevel::Proven);

        assert_eq!(EvidenceLevel::parse("draft"), Ok(EvidenceLevel::Draft));
        assert_eq!(EvidenceLevel::parse("GUARDED"), Ok(EvidenceLevel::Guarded));
        assert_eq!(EvidenceLevel::parse("  Dst "), Ok(EvidenceLevel::Dst));
        assert_eq!(EvidenceLevel::parse("L3"), Ok(EvidenceLevel::Proven));
        assert!(EvidenceLevel::parse("unknown").is_err());

        assert_eq!(EvidenceLevel::Draft.to_string(), "draft");
        assert_eq!(EvidenceLevel::Proven.label(), "Proven");
        assert_eq!(EvidenceLevel::Draft.escalate(), EvidenceLevel::Guarded);
        assert_eq!(EvidenceLevel::Guarded.escalate(), EvidenceLevel::Dst);
        assert_eq!(EvidenceLevel::Dst.escalate(), EvidenceLevel::Proven);
        assert_eq!(EvidenceLevel::Proven.escalate(), EvidenceLevel::Proven);
        assert!(EvidenceLevel::Dst.meets(EvidenceLevel::Guarded));
        assert!(!EvidenceLevel::Guarded.meets(EvidenceLevel::Dst));
    }

    #[test]
    fn ingest_incident_replay_from_json_is_deterministic_and_complete() {
        let json = r#"{
            "event_id": "2026-0042",
            "kind": "incident_replay",
            "target_unit": "LedgerVault",
            "target_symbol": "settle_transfer",
            "trigger_field": "balance",
            "observed_value": "-50",
            "expected_predicate": "balance >= 0",
            "current_evidence": "guarded",
            "requirement_id": "REQ-LEDGER-001",
            "trace_seed": 99123,
            "summary": "negative balance after concurrent debit"
        }"#;

        let event = match FeedbackEvent::from_json(json) {
            Ok(ev) => ev,
            Err(err) => {
                assert!(err.is_empty(), "unexpected json error: {err}");
                return;
            }
        };

        let report_a = match ingest_feedback_event(&event) {
            Ok(r) => r,
            Err(err) => {
                assert!(err.is_empty(), "unexpected ingest error: {err}");
                return;
            }
        };
        let report_b = match ingest_feedback_event(&event) {
            Ok(r) => r,
            Err(err) => {
                assert!(err.is_empty(), "unexpected ingest error: {err}");
                return;
            }
        };

        assert_eq!(report_a, report_b);
        assert_eq!(report_a.diagnostic_code, ERR_LOOP_INCIDENT_REPLAY);
        assert_eq!(report_a.required_evidence_level, EvidenceLevel::Dst);
        assert!(report_a.regression_test_gift.contains("// @req(REQ-LEDGER-001)"));
        assert!(report_a.regression_test_gift.contains("//~ ERROR E-LOOP-INCIDENT-REPLAY"));
        assert!(report_a.regression_test_gift.contains("// replay_seed: 99123"));
        assert!(report_a.constraint_patch_gift.contains("always balance >= 0"));
        assert!(report_a.constraint_patch_gift.contains("never balance == -50"));
        assert!(report_a.approval_hole.starts_with("decide(\"INCIDENT-2026_0042:"));
        assert_eq!(report_a.sha256_fingerprint.len(), 64);
        assert!(report_a
            .sha256_fingerprint
            .chars()
            .all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn ingest_shadow_divergence_generates_parity_patch_and_escalates() {
        let event = FeedbackEvent {
            event_id: "SHD-19".to_string(),
            kind: FeedbackEventKind::ShadowDivergence,
            target_unit: "PricingEngine".to_string(),
            target_symbol: "quote".to_string(),
            trigger_field: "fee_bps".to_string(),
            observed_value: "17".to_string(),
            expected_predicate: "fee_bps <= 10".to_string(),
            current_evidence: Some(EvidenceLevel::Dst),
            requirement_id: Some("REQ-PRICE-007".to_string()),
            trace_seed: Some(77),
            summary: "shadow returned 17 while primary returned 10".to_string(),
        };

        let report = match ingest_feedback_event(&event) {
            Ok(r) => r,
            Err(err) => {
                assert!(err.is_empty(), "unexpected ingest error: {err}");
                return;
            }
        };

        assert_eq!(report.diagnostic_code, ERR_LOOP_SHADOW_DIVERGENCE);
        assert_eq!(report.required_evidence_level, EvidenceLevel::Proven);
        assert!(report.constraint_patch_gift.contains("always shadow_parity("));
        assert!(report.constraint_patch_gift.contains("never shadow_delta(fee_bps) == 17"));
        assert!(report.regression_test_gift.contains("//~ ERROR E-LOOP-SHADOW-DIVERGENCE"));
        assert!(report.approval_hole.starts_with("decide(\"INCIDENT-SHD_19:"));
    }

    #[test]
    fn ingest_contract_drift_generates_compat_constraint() {
        let event = FeedbackEvent {
            event_id: "DRIFT-04".to_string(),
            kind: FeedbackEventKind::ContractDrift,
            target_unit: "OrderPort".to_string(),
            target_symbol: "decode_payload".to_string(),
            trigger_field: "schema_v".to_string(),
            observed_value: "v3_unannounced".to_string(),
            expected_predicate: String::new(),
            current_evidence: Some(EvidenceLevel::Draft),
            requirement_id: None,
            trace_seed: None,
            summary: "partner emitted unexpected field".to_string(),
        };

        let report = match ingest_feedback_event(&event) {
            Ok(r) => r,
            Err(err) => {
                assert!(err.is_empty(), "unexpected ingest error: {err}");
                return;
            }
        };

        assert_eq!(report.diagnostic_code, ERR_LOOP_CONTRACT_DRIFT);
        assert_eq!(report.required_evidence_level, EvidenceLevel::Dst);
        assert!(report
            .constraint_patch_gift
            .contains("always contract_compat(OrderPort, schema_v)"));
        assert!(report
            .constraint_patch_gift
            .contains("never contract_drift(schema_v) == \"v3_unannounced\""));
        assert!(report.regression_test_gift.contains("// @req(INCIDENT-DRIFT_04)"));
    }

    #[test]
    fn ingest_slo_breach_generates_bounded_invariant_patch() {
        let event = FeedbackEvent {
            event_id: "SLO-88".to_string(),
            kind: FeedbackEventKind::SloBreach,
            target_unit: "CheckoutApi".to_string(),
            target_symbol: "commit".to_string(),
            trigger_field: "p99_ms".to_string(),
            observed_value: "1450".to_string(),
            expected_predicate: "p99_ms <= 250".to_string(),
            current_evidence: None,
            requirement_id: Some("REQ-SLO-01".to_string()),
            trace_seed: None,
            summary: String::new(),
        };

        let report = match ingest_feedback_event(&event) {
            Ok(r) => r,
            Err(err) => {
                assert!(err.is_empty(), "unexpected ingest error: {err}");
                return;
            }
        };

        assert_eq!(report.diagnostic_code, ERR_LOOP_SLO_BREACH);
        assert_eq!(report.required_evidence_level, EvidenceLevel::Guarded);
        assert!(report.constraint_patch_gift.contains("always p99_ms <= 250"));
        assert!(report
            .constraint_patch_gift
            .contains("never slo_breach(commit, p99_ms) == 1450"));
        assert!(report.approval_hole.starts_with("decide(\"INCIDENT-SLO_88:"));
    }

    #[test]
    fn ingest_rollback_trigger_demands_proven_evidence() {
        let event = FeedbackEvent {
            event_id: "RB-901".to_string(),
            kind: FeedbackEventKind::RollbackTrigger,
            target_unit: "CustodyCore".to_string(),
            target_symbol: "release_funds".to_string(),
            trigger_field: "quorum_sigs".to_string(),
            observed_value: "1".to_string(),
            expected_predicate: "quorum_sigs >= 3".to_string(),
            current_evidence: Some(EvidenceLevel::Draft),
            requirement_id: Some("REQ-SEC-QUORUM".to_string()),
            trace_seed: Some(404),
            summary: "auto-rollback triggered on quorum violation".to_string(),
        };

        let report = match ingest_feedback_event(&event) {
            Ok(r) => r,
            Err(err) => {
                assert!(err.is_empty(), "unexpected ingest error: {err}");
                return;
            }
        };

        assert_eq!(report.diagnostic_code, ERR_LOOP_ROLLBACK_TRIGGER);
        assert_eq!(report.required_evidence_level, EvidenceLevel::Proven);
        assert!(report.constraint_patch_gift.contains("never quorum_sigs == 1"));
        assert!(report.constraint_patch_gift.contains("always quorum_sigs >= 3"));
        assert!(report.regression_test_gift.contains("// @evidence(proven)"));
    }

    #[test]
    fn ingest_rejects_empty_required_fields_and_bad_json() {
        assert!(FeedbackEvent::from_json("{not_valid_json").is_err());

        let bad_event = FeedbackEvent {
            event_id: "   ".to_string(),
            kind: FeedbackEventKind::IncidentReplay,
            target_unit: "Ledger".to_string(),
            target_symbol: "apply".to_string(),
            trigger_field: "amount".to_string(),
            observed_value: "0".to_string(),
            expected_predicate: String::new(),
            current_evidence: None,
            requirement_id: None,
            trace_seed: None,
            summary: String::new(),
        };
        let err = ingest_feedback_event(&bad_event);
        assert!(err.is_err());
        if let Err(msg) = err {
            assert!(msg.contains(ERR_FEEDBACK_INVALID_EVENT));
        }
    }

    #[test]
    fn spec_trace_matrix_extracts_all_constructs_and_coverage() {
        let source = r#"
// @req(REQ-001)
// @evidence(proven)
unit Ledger {
    type Account = Int
    port AuditLog
    always balance >= 0
    keep total_supply == init_supply
    fn transfer(amt: Int) {
        never amt < 0
    }
}

// @req(REQ-002)
unit PendingFeature {
    fn draft_op() {
        decide("INCIDENT-55: approve fallback")
    }
}
"#;
        let matrix = build_spec_trace_matrix("ledger.gift", source);
        assert_eq!(matrix.source_name, "ledger.gift");
        assert_eq!(matrix.coverage.total_decls, 6);
        assert_eq!(matrix.coverage.total_constraints, 3);
        assert_eq!(matrix.coverage.total_open_holes, 1);
        assert_eq!(matrix.coverage.total_requirements, 2);
        assert_eq!(matrix.coverage.covered_requirements, 1);
        assert_eq!(matrix.coverage.requirements_with_open_holes, 1);
        assert_eq!(matrix.coverage.constraint_coverage_bps, 5_000);
        assert_eq!(matrix.achieved_evidence, EvidenceLevel::Draft);
        assert_eq!(matrix.matrix_sha256.len(), 64);

        let req1 = matrix.rows.iter().find(|r| r.requirement_id == "REQ-001");
        assert!(req1.is_some());
        if let Some(r) = req1 {
            assert!(r.covered);
            assert_eq!(r.evidence_level, EvidenceLevel::Proven);
            assert_eq!(r.constraint_lines.len(), 3);
            assert!(r.open_holes.is_empty());
        }

        let req2 = matrix.rows.iter().find(|r| r.requirement_id == "REQ-002");
        assert!(req2.is_some());
        if let Some(r) = req2 {
            assert!(!r.covered);
            assert_eq!(r.evidence_level, EvidenceLevel::Draft);
            assert_eq!(r.open_holes.len(), 1);
        }
    }

    #[test]
    fn evidence_gate_blocks_open_incident_hole_and_recommends_rollback() {
        let source = r#"
// @req(REQ-CORE-01)
// @evidence(proven)
unit CoreLedger {
    always balance >= 0
    fn settle() {
        decide("INCIDENT-2026_0042: approve patch")
    }
}
"#;
        let matrix = build_spec_trace_matrix("core_ledger.gift", source);
        let policy = EvidenceGatePolicy::for_zone(ExecutionZone::ZoneA);
        let report = evaluate_evidence_gate(&matrix, &policy);

        assert!(!report.passed);
        assert_eq!(report.decision, GateDecision::RollbackRecommended);
        assert_eq!(report.open_hole_count, 1);
        assert_eq!(report.incident_hole_count, 1);
        assert!(report.rollback_advice.should_rollback);
        assert!(report
            .violations
            .iter()
            .any(|v| v.code == ERR_GATE_OPEN_DECIDE_HOLE));
        assert!(report
            .violations
            .iter()
            .any(|v| v.code == ERR_GATE_INCIDENT_HOLE_OPEN));
    }

    #[test]
    fn evidence_gate_enforces_zone_a_b_c_policies_and_mandatory_reqs() {
        let proven_source = r#"
// @req(REQ-A-1)
// @evidence(proven)
unit VaultCore {
    always balance >= 0
    keep total == init_total
}
"#;
        let dst_source = r#"
// @req(REQ-B-1)
// @evidence(dst)
unit OrderRouter {
    always retries <= 3
}
"#;
        let guarded_source = r#"
// @req(REQ-C-1)
unit EdgeAdapter {
    never payload_len > 65536
}
"#;

        let m_a = build_spec_trace_matrix("vault.gift", proven_source);
        let mut policy_a = EvidenceGatePolicy::for_zone(ExecutionZone::ZoneA);
        policy_a.required_requirement_ids.insert("REQ-A-1".to_string());
        let rep_a_ok = evaluate_evidence_gate(&m_a, &policy_a);
        assert!(rep_a_ok.passed);
        assert_eq!(rep_a_ok.decision, GateDecision::Allow);
        assert!(!rep_a_ok.rollback_advice.should_rollback);

        // Missing mandatory requirement must fail Zone A gate.
        policy_a.required_requirement_ids.insert("REQ-A-MISSING".to_string());
        let rep_a_missing = evaluate_evidence_gate(&m_a, &policy_a);
        assert!(!rep_a_missing.passed);
        assert!(rep_a_missing
            .violations
            .iter()
            .any(|v| v.code == ERR_GATE_MISSING_REQ));

        // DST module passes Zone B, but fails Zone A with rollback recommendation.
        let m_b = build_spec_trace_matrix("router.gift", dst_source);
        let rep_b_ok = evaluate_evidence_gate(&m_b, &EvidenceGatePolicy::for_zone(ExecutionZone::ZoneB));
        assert!(rep_b_ok.passed);
        assert_eq!(rep_b_ok.decision, GateDecision::Allow);

        let rep_b_in_a = evaluate_evidence_gate(&m_b, &EvidenceGatePolicy::for_zone(ExecutionZone::ZoneA));
        assert!(!rep_b_in_a.passed);
        assert_eq!(rep_b_in_a.decision, GateDecision::RollbackRecommended);

        // Guarded module passes Zone C, but is blocked (not rollback) in Zone B (1-tier gap).
        let m_c = build_spec_trace_matrix("edge.gift", guarded_source);
        let rep_c_ok = evaluate_evidence_gate(&m_c, &EvidenceGatePolicy::for_zone(ExecutionZone::ZoneC));
        assert!(rep_c_ok.passed);
        assert_eq!(rep_c_ok.decision, GateDecision::Allow);

        let rep_c_in_b = evaluate_evidence_gate(&m_c, &EvidenceGatePolicy::for_zone(ExecutionZone::ZoneB));
        assert!(!rep_c_in_b.passed);
        assert_eq!(rep_c_in_b.decision, GateDecision::Block);
        assert!(!rep_c_in_b.rollback_advice.should_rollback);
    }
}
