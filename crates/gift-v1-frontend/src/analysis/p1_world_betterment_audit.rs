// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(AUDIT-PRIVACY-ENERGY-EXPLAIN)

//! Gift v1.0 Wave Horizon Track 8 — World-Betterment Static Audit
//!
//! Compiles human-world engineering values into deterministic, zero-runtime-overhead
//! static compiler checks (`+0` language keywords, pure integer arithmetic,
//! deterministic `BTreeMap`/`BTreeSet` collections):
//!
//! 1. **Privacy & GDPR Crypto-Shredding Audit** (`audit_pii_privacy_compliance`):
//!    - Rejects any `Pii` or `Secret` field written to `Log`, `Metric`, or
//!      `ErrorMessage` sinks (`E-PRIVACY-SINK-LEAK`).
//!    - Requires every persisted `Pii` field to declare `retention_ttl_days > 0`
//!      (`E-PRIVACY-PII-NO-TTL`) and a non-empty `crypto_shred_key_id`
//!      (`E-PRIVACY-NO-SHRED-KEY`) for GDPR Article 17 cryptographic erasure.
//! 2. **Quantitative Energy / Carbon Efficiency Estimator** (`estimate_energy_efficiency`):
//!    - Pure integer microjoule (`uJ`) and gram-CO2e comparison against a baseline
//!      GC/interpreted runtime, surfacing concrete energy and carbon savings from
//!      Gift's zero-alloc, proof-erased Rust-0 output.
//! 3. **High-Stakes Automated Decision Explainability Gate**
//!    (`verify_decision_explainability`):
//!    - For `Finance`, `Healthcare`, and `PublicInfra` domains, requires every
//!      automated decision function to emit a deterministically replayable
//!      `GFTREC01` causal explanation trace (`E-EXPLAIN-MISSING-CAUSAL-TRACE`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ============================================================================
// Diagnostic Error Codes & Protocol Constants
// ============================================================================

/// Error code emitted when a `Pii` or `Secret` field flows into an untrusted
/// observability sink (`Log`, `Metric`, or `ErrorMessage`).
pub const ERR_PRIVACY_SINK_LEAK: &str = "E-PRIVACY-SINK-LEAK";

/// Error code emitted when a persisted `Pii` field lacks an explicit positive
/// retention TTL (`retention_ttl_days > 0`).
pub const ERR_PRIVACY_PII_NO_TTL: &str = "E-PRIVACY-PII-NO-TTL";

/// Error code emitted when a persisted `Pii` field lacks a non-empty
/// `crypto_shred_key_id` binding for GDPR cryptographic erasure.
pub const ERR_PRIVACY_NO_SHRED_KEY: &str = "E-PRIVACY-NO-SHRED-KEY";

/// Error code emitted when a high-stakes automated decision (`Finance`,
/// `Healthcare`, `PublicInfra`) fails to emit a replayable `GFTREC01` trace.
pub const ERR_EXPLAIN_MISSING_CAUSAL_TRACE: &str = "E-EXPLAIN-MISSING-CAUSAL-TRACE";

/// Canonical replayable causal decision trace header magic.
pub const GFTREC01_TRACE_MAGIC: &str = "GFTREC01";

// ============================================================================
// Energy & Carbon Integer Model Constants (Zero Floating Point)
// ============================================================================

/// Estimated dynamic CPU energy per clock cycle in picojoules (`2 nJ/cycle`).
pub const PICOJOULES_PER_CYCLE: u128 = 2_000;

/// Estimated energy per manual heap allocation/free + cache miss in picojoules
/// (`150 nJ/alloc`).
pub const PICOJOULES_PER_HEAP_ALLOC: u128 = 150_000;

/// Baseline GC/interpreted runtime CPU cycle multiplier relative to proof-erased
/// Rust-0 (`12x` for bytecode dispatch, dynamic checks, and write barriers).
pub const BASELINE_GC_CYCLE_MULTIPLIER: u128 = 12;

/// Minimum extra GC-managed allocations per operation in a baseline managed
/// runtime (boxed values, closures, iterator objects).
pub const BASELINE_GC_EXTRA_ALLOCS_PER_OP: u128 = 4;

/// Estimated energy per GC-managed allocation including mark/sweep and barrier
/// overhead in picojoules (`350 nJ/alloc`).
pub const BASELINE_GC_SWEEP_OVERHEAD_PJ_PER_ALLOC: u128 = 350_000;

/// Picojoules per microjoule (`10^6`).
pub const PICOJOULES_PER_MICROJOULE: u128 = 1_000_000;

/// Microjoules per kilowatt-hour (`3_600_000_000_000 uJ = 1 kWh`).
pub const MICROJOULES_PER_KWH: u128 = 3_600_000_000_000;

/// Effective datacenter carbon intensity in grams CO2e per kWh
/// (`400 gCO2e/kWh` grid average multiplied by `125 / 100` PUE = `500 gCO2e/kWh`).
pub const EFFECTIVE_GRID_GCO2E_PER_KWH: u128 = 500;

/// Number of days in a standard calendar year for annual carbon projections.
pub const DAYS_PER_YEAR: u128 = 365;

/// Basis-point denominator (`10_000 bps = 100%`).
pub const BASIS_POINTS_SCALE: u128 = 10_000;

// ============================================================================
// Pillar 1: Privacy & GDPR Crypto-Shredding Audit
// ============================================================================

/// Data sensitivity classification attached to a schema or state field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DataClassification {
    /// Non-sensitive public data.
    Public,
    /// Internal operational data without personal identifiers or credentials.
    Internal,
    /// Personally Identifiable Information regulated under GDPR / privacy laws.
    Pii,
    /// Cryptographic secrets, API keys, passwords, or signing material.
    Secret,
}

impl DataClassification {
    /// Returns `true` if the field must never flow into untrusted observability sinks.
    pub fn is_restricted_for_observability(self) -> bool {
        matches!(self, Self::Pii | Self::Secret)
    }
}

impl fmt::Display for DataClassification {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Public => f.write_str("Public"),
            Self::Internal => f.write_str("Internal"),
            Self::Pii => f.write_str("Pii"),
            Self::Secret => f.write_str("Secret"),
        }
    }
}

/// Destination sink kind for a static dataflow write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SinkKind {
    /// Structured or unstructured application logs.
    Log,
    /// Telemetry / Prometheus / OpenTelemetry metric labels or values.
    Metric,
    /// User-facing or internal diagnostic error messages.
    ErrorMessage,
    /// Encrypted at-rest storage governed by retention and crypto-shredding.
    EncryptedStorage,
    /// Pre-redacted or cryptographically tokenized audit sink.
    RedactedAudit,
}

impl SinkKind {
    /// Returns `true` for sinks forbidden to carry `Pii` or `Secret` values.
    pub fn is_forbidden_for_sensitive_data(self) -> bool {
        matches!(self, Self::Log | Self::Metric | Self::ErrorMessage)
    }
}

impl fmt::Display for SinkKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Log => f.write_str("Log"),
            Self::Metric => f.write_str("Metric"),
            Self::ErrorMessage => f.write_str("ErrorMessage"),
            Self::EncryptedStorage => f.write_str("EncryptedStorage"),
            Self::RedactedAudit => f.write_str("RedactedAudit"),
        }
    }
}

/// Static policy declaration for a single data field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataFieldPolicy {
    /// Canonical qualified field name (e.g. `UserRecord.email`).
    pub field_name: String,
    /// Sensitivity classification of the field.
    pub classification: DataClassification,
    /// Whether this field is persisted to durable storage.
    pub persisted: bool,
    /// Explicit retention TTL in days (required `Some(d)` with `d > 0` for persisted `Pii`).
    pub retention_ttl_days: Option<u32>,
    /// Key identifier used for GDPR crypto-shredding (required non-empty for persisted `Pii`).
    pub crypto_shred_key_id: Option<String>,
    /// Source location in `.gift` code (e.g. `schema/user.gift:14:5`).
    pub source_span: String,
}

/// Static dataflow edge recording a field written into an output sink.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SinkWrite {
    /// Name of the field written to the sink (matches `DataFieldPolicy::field_name`).
    pub field_name: String,
    /// Destination sink kind.
    pub sink: SinkKind,
    /// Source call site of the write (e.g. `service/auth.gift:82:13`).
    pub call_site: String,
}

/// Deterministic privacy compliance diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PrivacyViolation {
    /// Stable compiler diagnostic code (`E-PRIVACY-*`).
    pub code: String,
    /// Offending field name.
    pub field_name: String,
    /// Source span or call site.
    pub location: String,
    /// Concise human-readable explanation.
    pub message: String,
    /// Concrete static remediation guidance.
    pub remediation: String,
}

/// Complete deterministic report from `audit_pii_privacy_compliance`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyAuditReport {
    /// `true` iff zero privacy or GDPR crypto-shredding violations were detected.
    pub passed: bool,
    /// Total distinct declared fields inspected.
    pub inspected_fields: usize,
    /// Total sink write edges inspected.
    pub inspected_sinks: usize,
    /// Total persisted `Pii` fields audited.
    pub persisted_pii_fields: usize,
    /// Persisted `Pii` fields satisfying both `retention_ttl_days > 0` and
    /// non-empty `crypto_shred_key_id`.
    pub crypto_shred_ready_fields: usize,
    /// Canonically sorted list of privacy violations.
    pub violations: Vec<PrivacyViolation>,
    /// Deterministic count of violations grouped by diagnostic code.
    pub violation_counts_by_code: BTreeMap<String, usize>,
    /// Mapping from `crypto_shred_key_id` to bound persisted `Pii` field names.
    pub shred_key_bindings: BTreeMap<String, BTreeSet<String>>,
    /// Sink writes referencing field names absent from `fields`.
    pub unregistered_sink_fields: BTreeSet<String>,
}

/// Audits declared data fields and static sink writes for privacy non-interference
/// and GDPR Article 17 crypto-shredding compliance.
///
/// - Rejects any `Pii` or `Secret` field written to `Log`, `Metric`, or
///   `ErrorMessage` sinks with `E-PRIVACY-SINK-LEAK`.
/// - Requires every persisted `Pii` field to specify `retention_ttl_days > 0`
///   (`E-PRIVACY-PII-NO-TTL`) and a non-empty `crypto_shred_key_id`
///   (`E-PRIVACY-NO-SHRED-KEY`).
pub fn audit_pii_privacy_compliance(
    fields: &[DataFieldPolicy],
    sinks: &[SinkWrite],
) -> PrivacyAuditReport {
    let mut field_index: BTreeMap<&str, &DataFieldPolicy> = BTreeMap::new();
    for field in fields {
        field_index.insert(field.field_name.as_str(), field);
    }

    let mut violations: Vec<PrivacyViolation> = Vec::new();
    let mut persisted_pii_fields: usize = 0;
    let mut crypto_shred_ready_fields: usize = 0;
    let mut shred_key_bindings: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (&field_name, &policy) in &field_index {
        if policy.persisted && policy.classification == DataClassification::Pii {
            persisted_pii_fields = persisted_pii_fields.saturating_add(1);

            let has_valid_ttl = matches!(policy.retention_ttl_days, Some(days) if days > 0);
            if !has_valid_ttl {
                violations.push(PrivacyViolation {
                    code: ERR_PRIVACY_PII_NO_TTL.to_string(),
                    field_name: field_name.to_string(),
                    location: policy.source_span.clone(),
                    message: format!(
                        "persisted Pii field `{field_name}` must declare retention_ttl_days > 0"
                    ),
                    remediation: "add an explicit positive retention_ttl_days policy to this persisted Pii field"
                        .to_string(),
                });
            }

            let trimmed_key = policy
                .crypto_shred_key_id
                .as_deref()
                .map(str::trim)
                .filter(|k| !k.is_empty());

            let has_valid_key = match trimmed_key {
                Some(key_id) => {
                    shred_key_bindings
                        .entry(key_id.to_string())
                        .or_default()
                        .insert(field_name.to_string());
                    true
                }
                None => {
                    violations.push(PrivacyViolation {
                        code: ERR_PRIVACY_NO_SHRED_KEY.to_string(),
                        field_name: field_name.to_string(),
                        location: policy.source_span.clone(),
                        message: format!(
                            "persisted Pii field `{field_name}` is missing a non-empty crypto_shred_key_id"
                        ),
                        remediation: "bind this persisted Pii field to a per-subject or per-tenant crypto_shred_key_id"
                            .to_string(),
                    });
                    false
                }
            };

            if has_valid_ttl && has_valid_key {
                crypto_shred_ready_fields = crypto_shred_ready_fields.saturating_add(1);
            }
        }
    }

    let mut unregistered_sink_fields: BTreeSet<String> = BTreeSet::new();
    for sink_write in sinks {
        match field_index.get(sink_write.field_name.as_str()) {
            Some(&policy) => {
                if policy.classification.is_restricted_for_observability()
                    && sink_write.sink.is_forbidden_for_sensitive_data()
                {
                    violations.push(PrivacyViolation {
                        code: ERR_PRIVACY_SINK_LEAK.to_string(),
                        field_name: sink_write.field_name.clone(),
                        location: sink_write.call_site.clone(),
                        message: format!(
                            "{} field `{}` cannot flow into {} sink",
                            policy.classification, sink_write.field_name, sink_write.sink
                        ),
                        remediation: "redact, tokenize, or route this field only to EncryptedStorage or RedactedAudit"
                            .to_string(),
                    });
                }
            }
            None => {
                unregistered_sink_fields.insert(sink_write.field_name.clone());
            }
        }
    }

    violations.sort();

    let mut violation_counts_by_code: BTreeMap<String, usize> = BTreeMap::new();
    for v in &violations {
        let count = violation_counts_by_code.entry(v.code.clone()).or_insert(0);
        *count = count.saturating_add(1);
    }

    PrivacyAuditReport {
        passed: violations.is_empty(),
        inspected_fields: field_index.len(),
        inspected_sinks: sinks.len(),
        persisted_pii_fields,
        crypto_shred_ready_fields,
        violations,
        violation_counts_by_code,
        shred_key_bindings,
        unregistered_sink_fields,
    }
}

// ============================================================================
// Pillar 2: Quantitative Energy / Carbon Efficiency Estimator
// ============================================================================

/// Qualitative energy efficiency classification derived from cycle and heap
/// allocation budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EnergyEfficiencyTier {
    /// Zero heap allocations per op and compact cycle footprint (`<= 10_000` cycles).
    ZeroAllocOptimal,
    /// Zero heap allocations per op with heavier compute workload.
    LowOverhead,
    /// Bounded heap allocations per op (`1..=4`).
    AllocationHeavy,
    /// Excessive heap allocations per op (`> 4`), negating zero-alloc benefits.
    BudgetExceeded,
}

impl fmt::Display for EnergyEfficiencyTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroAllocOptimal => f.write_str("ZeroAllocOptimal"),
            Self::LowOverhead => f.write_str("LowOverhead"),
            Self::AllocationHeavy => f.write_str("AllocationHeavy"),
            Self::BudgetExceeded => f.write_str("BudgetExceeded"),
        }
    }
}

/// Pure-integer energy (`uJ`) and carbon (`gCO2e`) comparison report contrasting
/// Gift's zero-alloc proof-erased Rust-0 against a baseline GC/interpreted runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnergyBudgetReport {
    /// Input CPU cycles per operation for Gift Rust-0.
    pub cycles_per_op: u64,
    /// Input heap allocations per operation for Gift Rust-0.
    pub heap_allocs_per_op: u64,
    /// Input daily operation volume.
    pub ops_per_day: u64,
    /// Estimated energy per operation for Gift Rust-0 in microjoules (`uJ`).
    pub gift_uj_per_op: u64,
    /// Estimated energy per operation for baseline GC/interpreted runtime in microjoules (`uJ`).
    pub baseline_gc_uj_per_op: u64,
    /// Daily energy consumption for Gift Rust-0 in microjoules (`uJ`).
    pub gift_daily_uj: u128,
    /// Daily energy consumption for baseline GC/interpreted runtime in microjoules (`uJ`).
    pub baseline_gc_daily_uj: u128,
    /// Daily energy saved by Gift Rust-0 in microjoules (`uJ`).
    pub saved_daily_uj: u128,
    /// Daily carbon footprint for Gift Rust-0 in grams CO2e.
    pub gift_daily_gco2e: u128,
    /// Daily carbon footprint for baseline GC/interpreted runtime in grams CO2e.
    pub baseline_gc_daily_gco2e: u128,
    /// Daily carbon savings in grams CO2e.
    pub saved_daily_gco2e: u128,
    /// Projected annual (`365`-day) carbon savings in grams CO2e.
    pub saved_annual_gco2e: u128,
    /// Relative energy savings expressed in integer basis points (`0..=10_000`).
    pub savings_bps: u16,
    /// `true` iff `heap_allocs_per_op == 0`.
    pub zero_alloc_verified: bool,
    /// Static efficiency tier classification.
    pub tier: EnergyEfficiencyTier,
}

/// Computes a deterministic, pure-integer microjoule (`uJ`) and gram-CO2e
/// efficiency budget comparing Gift's proof-erased Rust-0 output against a
/// baseline GC/interpreted runtime.
pub fn estimate_energy_efficiency(
    cycles_per_op: u64,
    heap_allocs_per_op: u64,
    ops_per_day: u64,
) -> EnergyBudgetReport {
    let cycles = u128::from(cycles_per_op);
    let allocs = u128::from(heap_allocs_per_op);
    let ops = u128::from(ops_per_day);

    // Gift Rust-0 energy per op in picojoules.
    let gift_cycle_pj = cycles.saturating_mul(PICOJOULES_PER_CYCLE);
    let gift_alloc_pj = allocs.saturating_mul(PICOJOULES_PER_HEAP_ALLOC);
    let gift_pj_per_op = gift_cycle_pj.saturating_add(gift_alloc_pj);

    // Baseline GC/interpreted runtime energy per op in picojoules.
    let baseline_cycles = cycles.saturating_mul(BASELINE_GC_CYCLE_MULTIPLIER);
    let baseline_cycle_pj = baseline_cycles.saturating_mul(PICOJOULES_PER_CYCLE);
    let baseline_allocs = allocs
        .saturating_mul(2)
        .saturating_add(BASELINE_GC_EXTRA_ALLOCS_PER_OP);
    let baseline_alloc_pj = baseline_allocs.saturating_mul(BASELINE_GC_SWEEP_OVERHEAD_PJ_PER_ALLOC);
    let baseline_pj_per_op = baseline_cycle_pj.saturating_add(baseline_alloc_pj);

    // Convert per-op energy to microjoules (saturating to u64).
    let gift_uj_per_op = u64::try_from(gift_pj_per_op / PICOJOULES_PER_MICROJOULE).unwrap_or(u64::MAX);
    let baseline_gc_uj_per_op =
        u64::try_from(baseline_pj_per_op / PICOJOULES_PER_MICROJOULE).unwrap_or(u64::MAX);

    // Compute daily totals in microjoules using overflow-safe scaling.
    let gift_daily_uj = scale_pj_ops_to_uj(gift_pj_per_op, ops);
    let baseline_gc_daily_uj = scale_pj_ops_to_uj(baseline_pj_per_op, ops);
    let saved_daily_uj = baseline_gc_daily_uj.saturating_sub(gift_daily_uj);

    // Convert daily and annual energy into grams CO2e.
    let gift_daily_gco2e = uj_to_gco2e(gift_daily_uj);
    let baseline_gc_daily_gco2e = uj_to_gco2e(baseline_gc_daily_uj);
    let saved_daily_gco2e = baseline_gc_daily_gco2e.saturating_sub(gift_daily_gco2e);
    let saved_annual_uj = saved_daily_uj.saturating_mul(DAYS_PER_YEAR);
    let saved_annual_gco2e = uj_to_gco2e(saved_annual_uj);

    // Integer basis points of energy saved (0..=10_000).
    let savings_bps = if baseline_gc_daily_uj > 0 {
        let ratio = saved_daily_uj
            .saturating_mul(BASIS_POINTS_SCALE)
            / baseline_gc_daily_uj;
        let clamped = ratio.min(BASIS_POINTS_SCALE);
        u16::try_from(clamped).unwrap_or(10_000)
    } else {
        0
    };

    let zero_alloc_verified = heap_allocs_per_op == 0;
    let tier = if heap_allocs_per_op == 0 && cycles_per_op <= 10_000 {
        EnergyEfficiencyTier::ZeroAllocOptimal
    } else if heap_allocs_per_op == 0 {
        EnergyEfficiencyTier::LowOverhead
    } else if heap_allocs_per_op <= 4 {
        EnergyEfficiencyTier::AllocationHeavy
    } else {
        EnergyEfficiencyTier::BudgetExceeded
    };

    EnergyBudgetReport {
        cycles_per_op,
        heap_allocs_per_op,
        ops_per_day,
        gift_uj_per_op,
        baseline_gc_uj_per_op,
        gift_daily_uj,
        baseline_gc_daily_uj,
        saved_daily_uj,
        gift_daily_gco2e,
        baseline_gc_daily_gco2e,
        saved_daily_gco2e,
        saved_annual_gco2e,
        savings_bps,
        zero_alloc_verified,
        tier,
    }
}

/// Multiplies `pj_per_op * ops` and divides by `PICOJOULES_PER_MICROJOULE`
/// without unnecessary premature overflow.
fn scale_pj_ops_to_uj(pj_per_op: u128, ops: u128) -> u128 {
    match pj_per_op.checked_mul(ops) {
        Some(total_pj) => total_pj / PICOJOULES_PER_MICROJOULE,
        None => {
            // Split quotient and remainder so extreme inputs saturate cleanly.
            let whole_uj = pj_per_op / PICOJOULES_PER_MICROJOULE;
            let rem_pj = pj_per_op % PICOJOULES_PER_MICROJOULE;
            let major = whole_uj.saturating_mul(ops);
            let minor = (rem_pj.saturating_mul(ops)) / PICOJOULES_PER_MICROJOULE;
            major.saturating_add(minor)
        }
    }
}

/// Converts microjoules (`uJ`) into grams CO2e using pure integer arithmetic.
fn uj_to_gco2e(energy_uj: u128) -> u128 {
    match energy_uj.checked_mul(EFFECTIVE_GRID_GCO2E_PER_KWH) {
        Some(scaled) => scaled / MICROJOULES_PER_KWH,
        None => (energy_uj / MICROJOULES_PER_KWH).saturating_mul(EFFECTIVE_GRID_GCO2E_PER_KWH),
    }
}

// ============================================================================
// Pillar 3: High-Stakes Automated Decision Explainability Gate
// ============================================================================

/// Application domain classification for an automated decision function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DecisionDomain {
    /// Credit underwriting, trading, fraud blocking, or payment adjudication.
    Finance,
    /// Clinical triage, diagnosis assistance, or treatment routing.
    Healthcare,
    /// Power grid, water, transit, or civic infrastructure control.
    PublicInfra,
    /// Standard non-high-stakes business automation.
    General,
    /// Consumer media, gaming, or recommendation workloads.
    Entertainment,
}

impl DecisionDomain {
    /// Returns `true` for high-stakes domains requiring replayable `GFTREC01`
    /// causal explanation traces.
    pub fn is_high_stakes(self) -> bool {
        matches!(self, Self::Finance | Self::Healthcare | Self::PublicInfra)
    }
}

impl fmt::Display for DecisionDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Finance => f.write_str("Finance"),
            Self::Healthcare => f.write_str("Healthcare"),
            Self::PublicInfra => f.write_str("PublicInfra"),
            Self::General => f.write_str("General"),
            Self::Entertainment => f.write_str("Entertainment"),
        }
    }
}

/// Static specification of an automated decision function checked by the compiler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomatedDecisionSpec {
    /// Qualified function symbol (e.g. `underwriting::approve_loan`).
    pub function_name: String,
    /// Regulated domain of the decision.
    pub domain: DecisionDomain,
    /// Whether the function emits a causal explanation trace on every decision path.
    pub emits_causal_trace: bool,
    /// Declared trace envelope format magic (must be `Some("GFTREC01")` for high-stakes).
    pub trace_format_magic: Option<String>,
    /// Whether deterministic replay verification succeeded for the emitted trace.
    pub deterministic_replay_verified: bool,
    /// Source span of the decision function.
    pub source_span: String,
}

/// Deterministic diagnostic emitted when a high-stakes automated decision lacks
/// a valid replayable `GFTREC01` causal explanation trace.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExplainabilityViolation {
    /// Stable compiler diagnostic code (`E-EXPLAIN-MISSING-CAUSAL-TRACE`).
    pub code: String,
    /// Qualified function symbol.
    pub function_name: String,
    /// High-stakes domain of the offending decision.
    pub domain: DecisionDomain,
    /// Source span of the decision function.
    pub location: String,
    /// Specific missing prerequisite.
    pub reason: String,
    /// Concrete static remediation guidance.
    pub remediation: String,
}

/// Complete deterministic report from `verify_decision_explainability`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainabilityReport {
    /// `true` iff all high-stakes automated decisions emit replayable `GFTREC01` traces.
    pub passed: bool,
    /// Total automated decision functions audited.
    pub total_decisions: usize,
    /// Count of decisions in `Finance`, `Healthcare`, or `PublicInfra`.
    pub high_stakes_decisions: usize,
    /// Count of high-stakes decisions passing all `GFTREC01` explainability gates.
    pub compliant_high_stakes_decisions: usize,
    /// Canonically sorted set of compliant high-stakes function symbols.
    pub compliant_functions: BTreeSet<String>,
    /// Deterministic count of inspected decisions per domain.
    pub domain_counts: BTreeMap<DecisionDomain, usize>,
    /// Canonically sorted list of explainability violations.
    pub violations: Vec<ExplainabilityViolation>,
}

/// Verifies that every automated decision function in `Finance`, `Healthcare`,
/// and `PublicInfra` domains emits a deterministically replayable `GFTREC01`
/// causal explanation trace, rejecting non-compliant functions with
/// `E-EXPLAIN-MISSING-CAUSAL-TRACE`.
pub fn verify_decision_explainability(
    decisions: &[AutomatedDecisionSpec],
) -> ExplainabilityReport {
    let mut high_stakes_decisions: usize = 0;
    let mut compliant_high_stakes_decisions: usize = 0;
    let mut compliant_functions: BTreeSet<String> = BTreeSet::new();
    let mut domain_counts: BTreeMap<DecisionDomain, usize> = BTreeMap::new();
    let mut violations: Vec<ExplainabilityViolation> = Vec::new();

    for spec in decisions {
        let count = domain_counts.entry(spec.domain).or_insert(0);
        *count = count.saturating_add(1);

        if !spec.domain.is_high_stakes() {
            continue;
        }

        high_stakes_decisions = high_stakes_decisions.saturating_add(1);

        let magic_ok = spec.trace_format_magic.as_deref() == Some(GFTREC01_TRACE_MAGIC);
        if spec.emits_causal_trace && magic_ok && spec.deterministic_replay_verified {
            compliant_high_stakes_decisions = compliant_high_stakes_decisions.saturating_add(1);
            compliant_functions.insert(spec.function_name.clone());
        } else {
            let reason = if !spec.emits_causal_trace {
                format!(
                    "high-stakes {} decision `{}` does not emit a causal explanation trace",
                    spec.domain, spec.function_name
                )
            } else if !magic_ok {
                let found = spec
                    .trace_format_magic
                    .as_deref()
                    .unwrap_or("<none>");
                format!(
                    "high-stakes {} decision `{}` uses trace format `{found}` instead of `{GFTREC01_TRACE_MAGIC}`",
                    spec.domain, spec.function_name
                )
            } else {
                format!(
                    "high-stakes {} decision `{}` emits `{GFTREC01_TRACE_MAGIC}` but failed deterministic replay verification",
                    spec.domain, spec.function_name
                )
            };

            violations.push(ExplainabilityViolation {
                code: ERR_EXPLAIN_MISSING_CAUSAL_TRACE.to_string(),
                function_name: spec.function_name.clone(),
                domain: spec.domain,
                location: spec.source_span.clone(),
                reason,
                remediation: format!(
                    "emit a deterministically replayable `{GFTREC01_TRACE_MAGIC}` causal trace on every return path"
                ),
            });
        }
    }

    violations.sort();

    ExplainabilityReport {
        passed: violations.is_empty(),
        total_decisions: decisions.len(),
        high_stakes_decisions,
        compliant_high_stakes_decisions,
        compliant_functions,
        domain_counts,
        violations,
    }
}

// ============================================================================
// Unified World-Betterment Static Audit Gate
// ============================================================================

/// Combined report aggregating all three Track 8 world-betterment static gates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldBettermentAuditReport {
    /// `true` iff privacy, explainability, and zero-alloc energy gates all pass.
    pub overall_passed: bool,
    /// Pillar 1: Privacy & GDPR crypto-shredding report.
    pub privacy: PrivacyAuditReport,
    /// Pillar 2: Integer energy and carbon efficiency budget report.
    pub energy: EnergyBudgetReport,
    /// Pillar 3: High-stakes automated decision explainability report.
    pub explainability: ExplainabilityReport,
}

/// Runs all three Track 8 world-betterment static audits in a single deterministic
/// pass and aggregates their compliance verdicts.
pub fn run_world_betterment_audit(
    fields: &[DataFieldPolicy],
    sinks: &[SinkWrite],
    cycles_per_op: u64,
    heap_allocs_per_op: u64,
    ops_per_day: u64,
    decisions: &[AutomatedDecisionSpec],
) -> WorldBettermentAuditReport {
    let privacy = audit_pii_privacy_compliance(fields, sinks);
    let energy = estimate_energy_efficiency(cycles_per_op, heap_allocs_per_op, ops_per_day);
    let explainability = verify_decision_explainability(decisions);

    let overall_passed = privacy.passed
        && explainability.passed
        && energy.tier != EnergyEfficiencyTier::BudgetExceeded;

    WorldBettermentAuditReport {
        overall_passed,
        privacy,
        energy,
        explainability,
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_compliant_fields() -> Vec<DataFieldPolicy> {
        vec![
            DataFieldPolicy {
                field_name: "User.email".to_string(),
                classification: DataClassification::Pii,
                persisted: true,
                retention_ttl_days: Some(365),
                crypto_shred_key_id: Some("kms://tenant-eu/user-shred-v1".to_string()),
                source_span: "schema/user.gift:10:5".to_string(),
            },
            DataFieldPolicy {
                field_name: "Session.api_secret".to_string(),
                classification: DataClassification::Secret,
                persisted: false,
                retention_ttl_days: None,
                crypto_shred_key_id: None,
                source_span: "schema/auth.gift:22:5".to_string(),
            },
            DataFieldPolicy {
                field_name: "Order.region".to_string(),
                classification: DataClassification::Public,
                persisted: true,
                retention_ttl_days: None,
                crypto_shred_key_id: None,
                source_span: "schema/order.gift:7:5".to_string(),
            },
        ]
    }

    #[test]
    fn privacy_audit_passes_compliant_pii_and_safe_sinks() {
        let fields = sample_compliant_fields();
        let sinks = vec![
            SinkWrite {
                field_name: "User.email".to_string(),
                sink: SinkKind::EncryptedStorage,
                call_site: "repo/user_store.gift:41:9".to_string(),
            },
            SinkWrite {
                field_name: "Session.api_secret".to_string(),
                sink: SinkKind::RedactedAudit,
                call_site: "auth/audit.gift:19:9".to_string(),
            },
            SinkWrite {
                field_name: "Order.region".to_string(),
                sink: SinkKind::Log,
                call_site: "orders/handler.gift:55:9".to_string(),
            },
            SinkWrite {
                field_name: "Order.region".to_string(),
                sink: SinkKind::Metric,
                call_site: "orders/handler.gift:56:9".to_string(),
            },
        ];

        let report = audit_pii_privacy_compliance(&fields, &sinks);
        assert!(report.passed);
        assert_eq!(report.inspected_fields, 3);
        assert_eq!(report.inspected_sinks, 4);
        assert_eq!(report.persisted_pii_fields, 1);
        assert_eq!(report.crypto_shred_ready_fields, 1);
        assert!(report.violations.is_empty());
        assert!(report.unregistered_sink_fields.is_empty());
        assert_eq!(
            report
                .shred_key_bindings
                .get("kms://tenant-eu/user-shred-v1")
                .map(BTreeSet::len),
            Some(1)
        );
    }

    #[test]
    fn privacy_audit_rejects_pii_and_secret_sink_leaks() {
        let fields = sample_compliant_fields();
        let sinks = vec![
            SinkWrite {
                field_name: "User.email".to_string(),
                sink: SinkKind::Log,
                call_site: "auth/login.gift:31:5".to_string(),
            },
            SinkWrite {
                field_name: "User.email".to_string(),
                sink: SinkKind::Metric,
                call_site: "auth/login.gift:32:5".to_string(),
            },
            SinkWrite {
                field_name: "Session.api_secret".to_string(),
                sink: SinkKind::ErrorMessage,
                call_site: "auth/login.gift:38:5".to_string(),
            },
        ];

        let report = audit_pii_privacy_compliance(&fields, &sinks);
        assert!(!report.passed);
        assert_eq!(report.violations.len(), 3);
        assert_eq!(
            report.violation_counts_by_code.get(ERR_PRIVACY_SINK_LEAK),
            Some(&3)
        );
    }

    #[test]
    fn privacy_audit_rejects_persisted_pii_missing_ttl_and_shred_key() {
        let fields = vec![
            DataFieldPolicy {
                field_name: "Patient.national_id".to_string(),
                classification: DataClassification::Pii,
                persisted: true,
                retention_ttl_days: Some(0),
                crypto_shred_key_id: None,
                source_span: "health/patient.gift:14:5".to_string(),
            },
            DataFieldPolicy {
                field_name: "Patient.home_address".to_string(),
                classification: DataClassification::Pii,
                persisted: true,
                retention_ttl_days: None,
                crypto_shred_key_id: Some("   ".to_string()),
                source_span: "health/patient.gift:15:5".to_string(),
            },
            DataFieldPolicy {
                field_name: "Transient.ip_addr".to_string(),
                classification: DataClassification::Pii,
                persisted: false,
                retention_ttl_days: None,
                crypto_shred_key_id: None,
                source_span: "net/req.gift:9:5".to_string(),
            },
        ];

        let report = audit_pii_privacy_compliance(&fields, &[]);
        assert!(!report.passed);
        assert_eq!(report.persisted_pii_fields, 2);
        assert_eq!(report.crypto_shred_ready_fields, 0);
        assert_eq!(
            report.violation_counts_by_code.get(ERR_PRIVACY_PII_NO_TTL),
            Some(&2)
        );
        assert_eq!(
            report
                .violation_counts_by_code
                .get(ERR_PRIVACY_NO_SHRED_KEY),
            Some(&2)
        );
    }

    #[test]
    fn privacy_audit_is_deterministic_and_tracks_unregistered_sinks() {
        let fields = sample_compliant_fields();
        let sinks_a = vec![
            SinkWrite {
                field_name: "Session.api_secret".to_string(),
                sink: SinkKind::Log,
                call_site: "z.gift:9:1".to_string(),
            },
            SinkWrite {
                field_name: "User.email".to_string(),
                sink: SinkKind::ErrorMessage,
                call_site: "a.gift:2:1".to_string(),
            },
            SinkWrite {
                field_name: "Ghost.field".to_string(),
                sink: SinkKind::Log,
                call_site: "ghost.gift:1:1".to_string(),
            },
        ];
        let mut sinks_b = sinks_a.clone();
        sinks_b.reverse();

        let report_a = audit_pii_privacy_compliance(&fields, &sinks_a);
        let report_b = audit_pii_privacy_compliance(&fields, &sinks_b);
        assert_eq!(report_a.violations, report_b.violations);
        assert!(report_a.unregistered_sink_fields.contains("Ghost.field"));
    }

    #[test]
    fn energy_estimator_zero_alloc_rust0_saves_against_gc_baseline() {
        let report = estimate_energy_efficiency(1_000, 0, 10_000_000_000);
        assert!(report.zero_alloc_verified);
        assert_eq!(report.tier, EnergyEfficiencyTier::ZeroAllocOptimal);
        assert_eq!(report.gift_uj_per_op, 2);
        assert_eq!(report.baseline_gc_uj_per_op, 25);
        assert!(report.baseline_gc_daily_uj > report.gift_daily_uj);
        assert_eq!(
            report.saved_daily_uj,
            report.baseline_gc_daily_uj - report.gift_daily_uj
        );
        assert!(report.savings_bps > 9_000);
        assert!(report.saved_daily_gco2e > 0);
        assert!(report.saved_annual_gco2e > report.saved_daily_gco2e);
    }

    #[test]
    fn energy_estimator_handles_zero_tiers_and_extreme_bounds() {
        let zero_report = estimate_energy_efficiency(0, 0, 0);
        assert_eq!(zero_report.gift_daily_uj, 0);
        assert_eq!(zero_report.saved_daily_uj, 0);
        assert_eq!(zero_report.savings_bps, 0);
        assert_eq!(zero_report.tier, EnergyEfficiencyTier::ZeroAllocOptimal);

        let heavy_compute = estimate_energy_efficiency(50_000, 0, 1_000);
        assert_eq!(heavy_compute.tier, EnergyEfficiencyTier::LowOverhead);

        let alloc_heavy = estimate_energy_efficiency(2_000, 3, 1_000);
        assert!(!alloc_heavy.zero_alloc_verified);
        assert_eq!(alloc_heavy.tier, EnergyEfficiencyTier::AllocationHeavy);

        let exceeded = estimate_energy_efficiency(2_000, 8, 1_000);
        assert_eq!(exceeded.tier, EnergyEfficiencyTier::BudgetExceeded);

        let extreme = estimate_energy_efficiency(u64::MAX, u64::MAX, u64::MAX);
        assert!(extreme.savings_bps <= 10_000);
    }

    #[test]
    fn explainability_gate_passes_high_stakes_with_replayable_gftrec01() {
        let decisions = vec![
            AutomatedDecisionSpec {
                function_name: "credit::score_applicant".to_string(),
                domain: DecisionDomain::Finance,
                emits_causal_trace: true,
                trace_format_magic: Some(GFTREC01_TRACE_MAGIC.to_string()),
                deterministic_replay_verified: true,
                source_span: "finance/credit.gift:42:1".to_string(),
            },
            AutomatedDecisionSpec {
                function_name: "triage::assign_icu_priority".to_string(),
                domain: DecisionDomain::Healthcare,
                emits_causal_trace: true,
                trace_format_magic: Some(GFTREC01_TRACE_MAGIC.to_string()),
                deterministic_replay_verified: true,
                source_span: "health/triage.gift:88:1".to_string(),
            },
            AutomatedDecisionSpec {
                function_name: "grid::shed_substation_load".to_string(),
                domain: DecisionDomain::PublicInfra,
                emits_causal_trace: true,
                trace_format_magic: Some(GFTREC01_TRACE_MAGIC.to_string()),
                deterministic_replay_verified: true,
                source_span: "infra/grid.gift:19:1".to_string(),
            },
        ];

        let report = verify_decision_explainability(&decisions);
        assert!(report.passed);
        assert_eq!(report.total_decisions, 3);
        assert_eq!(report.high_stakes_decisions, 3);
        assert_eq!(report.compliant_high_stakes_decisions, 3);
        assert_eq!(report.compliant_functions.len(), 3);
        assert!(report.violations.is_empty());
    }

    #[test]
    fn explainability_gate_rejects_missing_wrong_magic_or_non_replayable() {
        let decisions = vec![
            AutomatedDecisionSpec {
                function_name: "credit::auto_decline".to_string(),
                domain: DecisionDomain::Finance,
                emits_causal_trace: false,
                trace_format_magic: None,
                deterministic_replay_verified: false,
                source_span: "finance/credit.gift:101:1".to_string(),
            },
            AutomatedDecisionSpec {
                function_name: "triage::discharge_patient".to_string(),
                domain: DecisionDomain::Healthcare,
                emits_causal_trace: true,
                trace_format_magic: Some("LEGACY00".to_string()),
                deterministic_replay_verified: true,
                source_span: "health/triage.gift:120:1".to_string(),
            },
            AutomatedDecisionSpec {
                function_name: "transit::reroute_train".to_string(),
                domain: DecisionDomain::PublicInfra,
                emits_causal_trace: true,
                trace_format_magic: Some(GFTREC01_TRACE_MAGIC.to_string()),
                deterministic_replay_verified: false,
                source_span: "infra/rail.gift:64:1".to_string(),
            },
        ];

        let report = verify_decision_explainability(&decisions);
        assert!(!report.passed);
        assert_eq!(report.high_stakes_decisions, 3);
        assert_eq!(report.compliant_high_stakes_decisions, 0);
        assert_eq!(report.violations.len(), 3);
        for v in &report.violations {
            assert_eq!(v.code, ERR_EXPLAIN_MISSING_CAUSAL_TRACE);
        }
    }

    #[test]
    fn explainability_gate_allows_non_high_stakes_domains_without_trace() {
        let decisions = vec![
            AutomatedDecisionSpec {
                function_name: "catalog::sort_items".to_string(),
                domain: DecisionDomain::General,
                emits_causal_trace: false,
                trace_format_magic: None,
                deterministic_replay_verified: false,
                source_span: "shop/catalog.gift:12:1".to_string(),
            },
            AutomatedDecisionSpec {
                function_name: "playlist::next_track".to_string(),
                domain: DecisionDomain::Entertainment,
                emits_causal_trace: false,
                trace_format_magic: None,
                deterministic_replay_verified: false,
                source_span: "media/queue.gift:27:1".to_string(),
            },
        ];

        let report = verify_decision_explainability(&decisions);
        assert!(report.passed);
        assert_eq!(report.total_decisions, 2);
        assert_eq!(report.high_stakes_decisions, 0);
        assert_eq!(report.domain_counts.get(&DecisionDomain::General), Some(&1));
        assert_eq!(
            report.domain_counts.get(&DecisionDomain::Entertainment),
            Some(&1)
        );
    }

    #[test]
    fn unified_world_betterment_audit_aggregates_all_three_pillars() {
        let fields = sample_compliant_fields();
        let sinks = vec![SinkWrite {
            field_name: "User.email".to_string(),
            sink: SinkKind::EncryptedStorage,
            call_site: "repo/user_store.gift:41:9".to_string(),
        }];
        let decisions = vec![AutomatedDecisionSpec {
            function_name: "credit::approve_limit".to_string(),
            domain: DecisionDomain::Finance,
            emits_causal_trace: true,
            trace_format_magic: Some(GFTREC01_TRACE_MAGIC.to_string()),
            deterministic_replay_verified: true,
            source_span: "finance/limit.gift:18:1".to_string(),
        }];

        let passing = run_world_betterment_audit(
            &fields,
            &sinks,
            1_500,
            0,
            5_000_000_000,
            &decisions,
        );
        assert!(passing.overall_passed);
        assert!(passing.privacy.passed);
        assert!(passing.explainability.passed);
        assert_eq!(passing.energy.tier, EnergyEfficiencyTier::ZeroAllocOptimal);

        let failing_budget = run_world_betterment_audit(
            &fields,
            &sinks,
            1_500,
            10,
            5_000_000_000,
            &decisions,
        );
        assert!(!failing_budget.overall_passed);
        assert_eq!(
            failing_budget.energy.tier,
            EnergyEfficiencyTier::BudgetExceeded
        );
    }
}
