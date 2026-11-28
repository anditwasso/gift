// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
//! Static Cross-Epoch Schema & `PersistedCps` Zero-Downtime Migration Checker.
//!
//! Aligned with Gift v1.0 SPEC-M4 and Axiom A2 (`std.durable` cross-epoch CPS migration):
//! - Strictly zero raw pointer / unchecked blocks, zero floating-point arithmetic,
//!   deterministic `BTreeMap`/`BTreeSet` collections only, and indexed lookups without linear scans.
//! - Statically audits transitions between `EpochSchemaSnapshot` (`Epoch N -> Epoch N+1`) with
//!   optional verified `@epoch_migrate` / `@schema_lens` descriptors (`EpochLensSpec`):
//!   1. Destructive active field deletion (blocks forward compatibility unless archived/renamed via verified lens).
//!   2. Wire-protocol tag reuse conflicts (tombstone reuse, dropped tombstones, silent tag hijacking, duplicates).
//!   3. Incompatible wire type narrowing (bit-width shrink, signed/unsigned mismatch, tightened numeric bounds,
//!      shortened string/byte ceilings, narrowed fixed-decimal precision/scale, structural hash drift).
//!   4. Newly added required fields (or optional->required tightening) without defaults or verified synthesis lens.
//!   5. `PersistedCps` cross-epoch drain safety (Axiom A2 Tier I/II/III classification, monotonic state tags,
//!      non-zero `drain_ttl_secs`, prior-epoch `CompensateFrame` registry retention, and `@long_lived` cutover policy).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

/// Canonical deterministic wire type for a Gift schema field (exact integer/decimal/byte types, zero floats).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WireType {
    Bool,
    Int {
        /// Bit width in `1..=128`.
        bits: u16,
        /// `true` for two's-complement signed integer, `false` for unsigned.
        signed: bool,
        /// Optional closed refinement lower bound.
        min: Option<i128>,
        /// Optional closed refinement upper bound.
        max: Option<i128>,
    },
    FixedDecimal {
        /// Total decimal digits (`precision >= scale`).
        precision: u8,
        /// Fractional decimal digits.
        scale: u8,
    },
    Utf8String {
        /// Optional maximum UTF-8 byte length; `None` means unbounded.
        max_bytes: Option<u32>,
    },
    Bytes {
        /// Optional maximum byte length; `None` means unbounded.
        max_len: Option<u32>,
    },
    /// Named record/enum type identified by canonical name and structural hash.
    Named {
        type_name: String,
        structural_hash: u64,
    },
}

impl WireType {
    /// Convenience constructor for an unbounded signed integer wire type of `bits` width.
    pub fn signed_int(bits: u16) -> Self {
        Self::Int {
            bits,
            signed: true,
            min: None,
            max: None,
        }
    }

    /// Convenience constructor for an unbounded unsigned integer wire type of `bits` width.
    pub fn unsigned_int(bits: u16) -> Self {
        Self::Int {
            bits,
            signed: false,
            min: None,
            max: None,
        }
    }

    /// Convenience constructor for a refined signed integer wire type with closed bounds `[min, max]`.
    pub fn refined_int(bits: u16, min: i128, max: i128) -> Self {
        Self::Int {
            bits,
            signed: true,
            min: Some(min),
            max: Some(max),
        }
    }

    /// Returns `true` if `next` can losslessly represent every valid value of `self`
    /// (i.e., `self == next` or `next` is a strictly widening evolution of `self`).
    pub fn is_compatible_evolution_to(&self, next: &Self) -> bool {
        if self == next {
            return true;
        }
        match (self, next) {
            (
                Self::Int {
                    bits: b1,
                    signed: s1,
                    min: min1,
                    max: max1,
                },
                Self::Int {
                    bits: b2,
                    signed: s2,
                    min: min2,
                    max: max2,
                },
            ) => int_range_covers(
                IntRangeSpec {
                    bits: *b1,
                    signed: *s1,
                    min: *min1,
                    max: *max1,
                },
                IntRangeSpec {
                    bits: *b2,
                    signed: *s2,
                    min: *min2,
                    max: *max2,
                },
            ),
            (
                Self::FixedDecimal {
                    precision: p1,
                    scale: s1,
                },
                Self::FixedDecimal {
                    precision: p2,
                    scale: s2,
                },
            ) => {
                if s1 > p1 || s2 > p2 {
                    return false;
                }
                let int_digits_1 = p1 - s1;
                let int_digits_2 = p2 - s2;
                *s2 >= *s1 && int_digits_2 >= int_digits_1
            }
            (Self::Utf8String { max_bytes: m1 }, Self::Utf8String { max_bytes: m2 }) => {
                optional_ceiling_covers(*m1, *m2)
            }
            (Self::Bytes { max_len: m1 }, Self::Bytes { max_len: m2 }) => {
                optional_ceiling_covers(*m1, *m2)
            }
            (
                Self::Named {
                    type_name: n1,
                    structural_hash: h1,
                },
                Self::Named {
                    type_name: n2,
                    structural_hash: h2,
                },
            ) => n1 == n2 && h1 == h2,
            _ => false,
        }
    }
}

fn optional_ceiling_covers(old_cap: Option<u32>, new_cap: Option<u32>) -> bool {
    match (old_cap, new_cap) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(old_max), Some(new_max)) => new_max >= old_max,
    }
}

#[derive(Clone, Copy)]
struct IntRangeSpec {
    bits: u16,
    signed: bool,
    min: Option<i128>,
    max: Option<i128>,
}

/// Exact overflow-free integer domain inclusion check: returns `true` iff every integer
/// representable by `old` is also representable by `new`.
fn int_range_covers(old: IntRangeSpec, new: IntRangeSpec) -> bool {
    if old.bits == 0 || old.bits > 128 || new.bits == 0 || new.bits > 128 {
        return false;
    }

    // Represent upper bound as (i128_value, exceeds_i128_max) to handle unsigned 128-bit exactly.
    let (old_lo, old_hi, old_above_i128_max) =
        effective_int_bounds(old.bits, old.signed, old.min, old.max);
    let (new_lo, new_hi, new_above_i128_max) =
        effective_int_bounds(new.bits, new.signed, new.min, new.max);

    if old_lo > old_hi && !old_above_i128_max {
        return false;
    }
    if new_lo > new_hi && !new_above_i128_max {
        return false;
    }

    let lo_covered = new_lo <= old_lo;
    let hi_covered = if old_above_i128_max {
        new_above_i128_max
    } else if new_above_i128_max {
        true
    } else {
        new_hi >= old_hi
    };

    lo_covered && hi_covered
}

fn effective_int_bounds(
    bits: u16,
    signed: bool,
    refinement_min: Option<i128>,
    refinement_max: Option<i128>,
) -> (i128, i128, bool) {
    let (base_lo, base_hi, base_above_i128_max) = if signed {
        if bits == 128 {
            (i128::MIN, i128::MAX, false)
        } else {
            let half = 1i128 << (bits - 1);
            (-half, half - 1, false)
        }
    } else if bits == 128 {
        (0, i128::MAX, true)
    } else if bits == 127 {
        (0, i128::MAX, false)
    } else {
        let hi = (1i128 << bits) - 1;
        (0, hi, false)
    };

    let lo = match refinement_min {
        Some(m) if m > base_lo => m,
        _ => base_lo,
    };
    let (hi, above) = match refinement_max {
        Some(m) => {
            if base_above_i128_max || m < base_hi {
                (m, false)
            } else {
                (base_hi, false)
            }
        }
        None => (base_hi, base_above_i128_max),
    };

    (lo, hi, above)
}

/// Wire-protocol specification of a single field inside an `EpochSchemaSnapshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldWireSpec {
    /// Canonical field name in the schema.
    pub name: String,
    /// Immutable wire/storage tag (must never collide with active or tombstoned tags).
    pub wire_tag: u32,
    /// Wire type and optional refinement bounds.
    pub wire_type: WireType,
    /// Whether the field is required on decoded records.
    pub required: bool,
    /// Whether the field has a deterministic default value for backward-compatible decoding.
    pub has_default: bool,
    /// Optional human-readable representation of the default value.
    pub default_repr: Option<String>,
    /// Whether the field is soft-deprecated during an Expand/Drain window.
    pub deprecated: bool,
}

impl FieldWireSpec {
    /// Constructs a required field with no default value.
    pub fn required(name: impl Into<String>, wire_tag: u32, wire_type: WireType) -> Self {
        Self {
            name: name.into(),
            wire_tag,
            wire_type,
            required: true,
            has_default: false,
            default_repr: None,
            deprecated: false,
        }
    }

    /// Constructs a required field with an explicit deterministic default value.
    pub fn required_with_default(
        name: impl Into<String>,
        wire_tag: u32,
        wire_type: WireType,
        default_repr: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            wire_tag,
            wire_type,
            required: true,
            has_default: true,
            default_repr: Some(default_repr.into()),
            deprecated: false,
        }
    }

    /// Constructs an optional field.
    pub fn optional(name: impl Into<String>, wire_tag: u32, wire_type: WireType) -> Self {
        Self {
            name: name.into(),
            wire_tag,
            wire_type,
            required: false,
            has_default: false,
            default_repr: None,
            deprecated: false,
        }
    }
}

/// Axiom A2 cutover policy for long-lived `PersistedCps` instances whose lifetime
/// may exceed `drain_ttl_secs` during a Tier III control/invariant/compensation cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CpsCutoverPolicy {
    /// No cutover policy defined; rejected on Tier III cuts that may strand `@long_lived` workflows.
    None,
    /// Pure upcast proven by L1 `verify()` to preserve Zone A `must` invariants.
    VerifiedUpcast,
    /// Run registered Saga compensation frames and restart under the new epoch.
    CompensateAndRestart,
    /// Move expired instances into operator quarantine rather than deadlocking or violating `must`.
    Quarantine,
}

/// Static checkpoint layout of a `PersistedCps` durable state machine for an epoch (Axiom A2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpsCheckpointLayout {
    /// Canonical durable workflow / state-machine identifier.
    pub workflow_name: String,
    /// Deterministic structural hash of the `PersistedCps` state machine.
    pub cps_schema_hash: u64,
    /// Named CPS yield/resume states (`v_state` identifier -> immutable state tag).
    pub state_tags: BTreeMap<String, u32>,
    /// Permanently tombstoned CPS state tags that must never be reused.
    pub tombstoned_state_tags: BTreeSet<u32>,
    /// Structural hash of control-flow graph and `E2` yield boundaries.
    pub control_cut_hash: u64,
    /// Structural hash of registered Saga `CompensateFrame` handlers.
    pub compensation_hash: u64,
    /// Structural hash of Zone A `must` invariants enforced across yield points.
    pub invariant_hash: u64,
    /// Bounded drain window in seconds before old-epoch workers may retire (`drain_ttl`).
    pub drain_ttl_secs: u64,
    /// Maximum bounded sleep/await duration of this workflow in seconds.
    pub max_await_secs: u64,
    /// Explicit `@long_lived` annotation indicating the workflow may outlive `drain_ttl_secs`.
    pub is_long_lived: bool,
    /// Whether prior-epoch `CompensateFrame` handlers remain retained in the L4 `CompensateRegistry`.
    pub retains_prior_compensations: bool,
    /// Explicit `@epoch_cutover` policy for instances still active when `drain_ttl_secs` expires.
    pub cutover_policy: CpsCutoverPolicy,
}

/// Complete static snapshot of an epoch's wire schema and `PersistedCps` checkpoint layouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpochSchemaSnapshot {
    /// Canonical schema / service name.
    pub schema_name: String,
    /// Monotonically increasing epoch identifier.
    pub epoch_id: u64,
    /// Active wire fields keyed by canonical field name.
    pub fields: BTreeMap<String, FieldWireSpec>,
    /// Permanently tombstoned wire tags that must never be reused in this or future epochs.
    pub tombstoned_tags: BTreeSet<u32>,
    /// `PersistedCps` checkpoint layouts keyed by workflow name.
    pub cps_layouts: BTreeMap<String, CpsCheckpointLayout>,
}

impl EpochSchemaSnapshot {
    /// Creates an empty snapshot for `schema_name` at `epoch_id`.
    pub fn new(schema_name: impl Into<String>, epoch_id: u64) -> Self {
        Self {
            schema_name: schema_name.into(),
            epoch_id,
            fields: BTreeMap::new(),
            tombstoned_tags: BTreeSet::new(),
            cps_layouts: BTreeMap::new(),
        }
    }

    /// Inserts a field specification keyed by its canonical `name`.
    pub fn with_field(mut self, spec: FieldWireSpec) -> Self {
        self.fields.insert(spec.name.clone(), spec);
        self
    }

    /// Adds a permanently tombstoned wire tag.
    pub fn with_tombstone(mut self, tag: u32) -> Self {
        self.tombstoned_tags.insert(tag);
        self
    }

    /// Inserts a `PersistedCps` checkpoint layout keyed by its `workflow_name`.
    pub fn with_cps_layout(mut self, layout: CpsCheckpointLayout) -> Self {
        self.cps_layouts
            .insert(layout.workflow_name.clone(), layout);
        self
    }
}

/// Declarative transformation rule inside an `@epoch_migrate` / `@schema_lens` specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LensRuleKind {
    /// Bijective field rename preserving wire compatibility across epochs.
    RenameField {
        old_field: String,
        new_field: String,
    },
    /// Bidirectional type conversion verified for a field whose wire type narrowed or changed.
    ConvertFieldType {
        field: String,
        bidirectional_verified: bool,
    },
    /// Deterministic value synthesizer for a newly added or tightened required field.
    SynthesizeRequiredField { field: String },
    /// Archival/sidecar preservation lens for a removed field whose wire tag is tombstoned.
    ArchiveRemovedField { field: String },
}

/// Static descriptor of a registered `@epoch_migrate(from_epoch -> to_epoch)` lens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpochLensSpec {
    pub lens_name: String,
    pub from_epoch: u64,
    pub to_epoch: u64,
    /// Whether L1 proved the lens pure (zero E2 side-effects) and total.
    pub pure_and_total: bool,
    /// Whether VWB bidirectional laws (`GetPut`, `PutGet`, `PutPut`) were verified.
    pub vwb_verified: bool,
    pub rules: Vec<LensRuleKind>,
}

/// Axiom A2 migration tier for a `PersistedCps` durable workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CpsMigrationTier {
    /// Additive data / unchanged control cut -> automatic upcast.
    Tier1AutoUpcast,
    /// Lens-mediated data transformation with unchanged control cut.
    Tier2LensMigrate,
    /// Control-flow, invariant, or compensation cut -> bounded version-pinned drain.
    Tier3BoundedDrain,
}

/// Overall zero-downtime compatibility verdict produced by `audit_epoch_transition`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CompatibilityVerdict {
    /// Strictly forward- and backward-compatible; safe for zero-downtime rolling deploy.
    ZeroDowntimeCompatible,
    /// Safe for zero-downtime deploy via verified lens migration and/or Axiom A2 bounded drain.
    CompatibleWithDrainOrLens,
    /// Hard-blocked: breaking wire or CPS drain safety violation detected.
    BlockedBreaking,
}

impl fmt::Display for CompatibilityVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroDowntimeCompatible => write!(f, "ZeroDowntimeCompatible"),
            Self::CompatibleWithDrainOrLens => write!(f, "CompatibleWithDrainOrLens"),
            Self::BlockedBreaking => write!(f, "BlockedBreaking"),
        }
    }
}

/// Specific static breaking violation detected by `audit_epoch_transition`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationViolation {
    /// Epoch ordering violated (`new_epoch <= old_epoch`) or schema names differ.
    InvalidEpochTransition { detail: String },
    /// Two active fields in the same epoch share a wire tag.
    DuplicateWireTag {
        epoch_id: u64,
        wire_tag: u32,
        first_field: String,
        second_field: String,
    },
    /// Destructive deletion of an active field without a verified archive/rename lens.
    DestructiveFieldDeletion {
        field_name: String,
        old_wire_tag: u32,
    },
    /// Wire-protocol tag reuse conflict (tombstoned tag reused or deleted field's tag hijacked).
    WireTagReuseConflict {
        field_name: String,
        wire_tag: u32,
        conflict_source: String,
    },
    /// A tombstone tag reservation from `old_epoch` was dropped in `new_epoch`.
    DroppedTombstoneTag { wire_tag: u32 },
    /// An existing field's wire tag was reassigned in-place between epochs.
    WireTagReassigned {
        field_name: String,
        old_wire_tag: u32,
        new_wire_tag: u32,
    },
    /// Incompatible wire type narrowing or type change without a verified bidirectional lens.
    IncompatibleTypeNarrowing {
        field_name: String,
        old_type: WireType,
        new_type: WireType,
    },
    /// Newly added required field lacks a default value and verified synthesis lens.
    RequiredFieldWithoutDefault { field_name: String, wire_tag: u32 },
    /// Existing optional field was tightened to required without a default value or synthesis lens.
    TightenedRequiredWithoutDefault { field_name: String, wire_tag: u32 },
    /// Registered lens failed purity/totality or VWB bidirectional verification.
    UnverifiedLens { lens_name: String, reason: String },
    /// Axiom A2: `PersistedCps` workflow was removed without drain continuity.
    CpsWorkflowRemoved { workflow_name: String },
    /// Axiom A2: `PersistedCps` state tag conflict (duplicate, tombstoned, dropped tombstone, or reassigned).
    CpsStateTagConflict {
        workflow_name: String,
        state_name: String,
        state_tag: u32,
        reason: String,
    },
    /// Axiom A2: Tier III control/invariant/compensation cut has zero `drain_ttl_secs`.
    CpsZeroDrainTtlOnTier3Cut { workflow_name: String },
    /// Axiom A2: Tier III cut failed to retain prior-epoch `CompensateFrame` handlers.
    CpsPriorCompensationDropped { workflow_name: String },
    /// Axiom A2: Long-lived `PersistedCps` workflow lacks an `@epoch_cutover` policy on a Tier III cut.
    CpsLongLivedDrainDeadlock {
        workflow_name: String,
        drain_ttl_secs: u64,
        max_await_secs: u64,
    },
}

impl fmt::Display for MigrationViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEpochTransition { detail } => {
                write!(f, "invalid epoch transition: {detail}")
            }
            Self::DuplicateWireTag {
                epoch_id,
                wire_tag,
                first_field,
                second_field,
            } => write!(
                f,
                "duplicate wire tag {wire_tag} in epoch {epoch_id}: '{first_field}' and '{second_field}'"
            ),
            Self::DestructiveFieldDeletion {
                field_name,
                old_wire_tag,
            } => write!(
                f,
                "destructive deletion of active field '{field_name}' (wire_tag={old_wire_tag})"
            ),
            Self::WireTagReuseConflict {
                field_name,
                wire_tag,
                conflict_source,
            } => write!(
                f,
                "wire tag {wire_tag} reuse conflict on field '{field_name}': {conflict_source}"
            ),
            Self::DroppedTombstoneTag { wire_tag } => {
                write!(
                    f,
                    "dropped monotonic tombstone reservation for wire tag {wire_tag}"
                )
            }
            Self::WireTagReassigned {
                field_name,
                old_wire_tag,
                new_wire_tag,
            } => write!(
                f,
                "field '{field_name}' reassigned wire tag {old_wire_tag} -> {new_wire_tag}"
            ),
            Self::IncompatibleTypeNarrowing { field_name, .. } => {
                write!(
                    f,
                    "incompatible wire type narrowing on field '{field_name}'"
                )
            }
            Self::RequiredFieldWithoutDefault {
                field_name,
                wire_tag,
            } => write!(
                f,
                "new required field '{field_name}' (wire_tag={wire_tag}) has no default value"
            ),
            Self::TightenedRequiredWithoutDefault {
                field_name,
                wire_tag,
            } => write!(
                f,
                "optional field '{field_name}' (wire_tag={wire_tag}) tightened to required without default"
            ),
            Self::UnverifiedLens { lens_name, reason } => {
                write!(f, "unverified lens '{lens_name}': {reason}")
            }
            Self::CpsWorkflowRemoved { workflow_name } => {
                write!(
                    f,
                    "Axiom A2 violation: PersistedCps workflow '{workflow_name}' removed"
                )
            }
            Self::CpsStateTagConflict {
                workflow_name,
                state_name,
                state_tag,
                reason,
            } => write!(
                f,
                "Axiom A2 CPS state tag conflict in '{workflow_name}' state '{state_name}' (tag={state_tag}): {reason}"
            ),
            Self::CpsZeroDrainTtlOnTier3Cut { workflow_name } => write!(
                f,
                "Axiom A2 violation: Tier III cut on '{workflow_name}' requires drain_ttl_secs > 0"
            ),
            Self::CpsPriorCompensationDropped { workflow_name } => write!(
                f,
                "Axiom A2 violation: Tier III cut on '{workflow_name}' dropped prior-epoch CompensateFrame registry"
            ),
            Self::CpsLongLivedDrainDeadlock {
                workflow_name,
                drain_ttl_secs,
                max_await_secs,
            } => write!(
                f,
                "Axiom A2 violation: long-lived workflow '{workflow_name}' (max_await={max_await_secs}s, drain_ttl={drain_ttl_secs}s) lacks @epoch_cutover policy"
            ),
        }
    }
}

/// Non-breaking evolution notice recorded during static audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationNotice {
    AddedOptionalField {
        field_name: String,
        wire_tag: u32,
    },
    AddedRequiredFieldWithDefault {
        field_name: String,
        wire_tag: u32,
    },
    RelaxedRequiredToOptional {
        field_name: String,
    },
    WidenedFieldType {
        field_name: String,
        old_type: WireType,
        new_type: WireType,
    },
    LensMediatedTransition {
        lens_name: String,
        detail: String,
    },
    AddedTombstoneTag {
        wire_tag: u32,
    },
    CpsTierClassified {
        workflow_name: String,
        tier: CpsMigrationTier,
        drain_ttl_secs: u64,
    },
}

/// Complete deterministic static audit report returned by `audit_epoch_transition`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationAuditReport {
    pub schema_name: String,
    pub old_epoch: u64,
    pub new_epoch: u64,
    pub verdict: CompatibilityVerdict,
    pub backward_compatible: bool,
    pub forward_compatible: bool,
    pub cps_drain_safe: bool,
    pub cps_tiers: BTreeMap<String, CpsMigrationTier>,
    pub violations: Vec<MigrationViolation>,
    pub notices: Vec<MigrationNotice>,
}

impl MigrationAuditReport {
    /// Returns `true` if the transition is permitted for zero-downtime deployment.
    pub fn is_safe_to_deploy(&self) -> bool {
        !matches!(self.verdict, CompatibilityVerdict::BlockedBreaking) && self.violations.is_empty()
    }
}

/// Indexed view of verified lens rules applicable to a specific `(old_epoch, new_epoch)` transition.
struct IndexedLensRules {
    rename_old_to_new: BTreeMap<String, (String, String)>,
    rename_new_to_old: BTreeMap<String, (String, String)>,
    converted_fields: BTreeMap<String, String>,
    synthesized_fields: BTreeMap<String, String>,
    archived_fields: BTreeMap<String, String>,
}

impl IndexedLensRules {
    fn build(
        old_epoch_id: u64,
        new_epoch_id: u64,
        lenses: &[EpochLensSpec],
        violations: &mut Vec<MigrationViolation>,
    ) -> Self {
        let mut idx = Self {
            rename_old_to_new: BTreeMap::new(),
            rename_new_to_old: BTreeMap::new(),
            converted_fields: BTreeMap::new(),
            synthesized_fields: BTreeMap::new(),
            archived_fields: BTreeMap::new(),
        };

        for lens in lenses {
            if lens.from_epoch != old_epoch_id || lens.to_epoch != new_epoch_id {
                continue;
            }
            if !lens.pure_and_total {
                violations.push(MigrationViolation::UnverifiedLens {
                    lens_name: lens.lens_name.clone(),
                    reason: "lens is not proven pure and total (Axiom A2 forbids E2 side-effects)"
                        .to_owned(),
                });
                continue;
            }
            if !lens.vwb_verified {
                violations.push(MigrationViolation::UnverifiedLens {
                    lens_name: lens.lens_name.clone(),
                    reason: "lens failed VWB bidirectional laws (GetPut/PutGet/PutPut)".to_owned(),
                });
                continue;
            }

            for rule in &lens.rules {
                match rule {
                    LensRuleKind::RenameField {
                        old_field,
                        new_field,
                    } => {
                        idx.rename_old_to_new.insert(
                            old_field.clone(),
                            (new_field.clone(), lens.lens_name.clone()),
                        );
                        idx.rename_new_to_old.insert(
                            new_field.clone(),
                            (old_field.clone(), lens.lens_name.clone()),
                        );
                    }
                    LensRuleKind::ConvertFieldType {
                        field,
                        bidirectional_verified,
                    } => {
                        if *bidirectional_verified {
                            idx.converted_fields
                                .insert(field.clone(), lens.lens_name.clone());
                        } else {
                            violations.push(MigrationViolation::UnverifiedLens {
                                lens_name: lens.lens_name.clone(),
                                reason: format!(
                                    "type conversion for field '{field}' is not bidirectionally verified"
                                ),
                            });
                        }
                    }
                    LensRuleKind::SynthesizeRequiredField { field } => {
                        idx.synthesized_fields
                            .insert(field.clone(), lens.lens_name.clone());
                    }
                    LensRuleKind::ArchiveRemovedField { field } => {
                        idx.archived_fields
                            .insert(field.clone(), lens.lens_name.clone());
                    }
                }
            }
        }

        idx
    }
}

/// Statically audits a cross-epoch transition (`old_epoch -> new_epoch`) against wire-protocol
/// compatibility laws and Axiom A2 `PersistedCps` zero-downtime drain safety.
pub fn audit_epoch_transition(
    old_epoch: &EpochSchemaSnapshot,
    new_epoch: &EpochSchemaSnapshot,
    lenses: &[EpochLensSpec],
) -> MigrationAuditReport {
    let mut violations = Vec::new();
    let mut notices = Vec::new();
    let mut cps_tiers = BTreeMap::new();
    let mut used_lens_for_schema = false;

    // 1. Validate epoch ordering and schema identity.
    if old_epoch.schema_name != new_epoch.schema_name {
        violations.push(MigrationViolation::InvalidEpochTransition {
            detail: format!(
                "schema name mismatch: '{}' != '{}'",
                old_epoch.schema_name, new_epoch.schema_name
            ),
        });
    }
    if new_epoch.epoch_id <= old_epoch.epoch_id {
        violations.push(MigrationViolation::InvalidEpochTransition {
            detail: format!(
                "target epoch {} must be strictly greater than source epoch {}",
                new_epoch.epoch_id, old_epoch.epoch_id
            ),
        });
    }

    // 2. Index verified lenses for `(old_epoch.epoch_id -> new_epoch.epoch_id)`.
    let lens_idx = IndexedLensRules::build(
        old_epoch.epoch_id,
        new_epoch.epoch_id,
        lenses,
        &mut violations,
    );

    // 3. Index wire tags in both epochs and detect intra-epoch duplicates.
    let old_tag_to_field = index_wire_tags(old_epoch, &mut violations);
    let _new_tag_to_field = index_wire_tags(new_epoch, &mut violations);

    // 4. Enforce monotonic tombstone reservations.
    for &old_tomb in &old_epoch.tombstoned_tags {
        if !new_epoch.tombstoned_tags.contains(&old_tomb) {
            violations.push(MigrationViolation::DroppedTombstoneTag { wire_tag: old_tomb });
        }
    }
    for &new_tomb in &new_epoch.tombstoned_tags {
        if !old_epoch.tombstoned_tags.contains(&new_tomb) {
            notices.push(MigrationNotice::AddedTombstoneTag { wire_tag: new_tomb });
        }
    }

    // 5. Audit all active fields from `old_epoch` against `new_epoch`.
    for (old_name, old_field) in &old_epoch.fields {
        if let Some(new_field) = new_epoch.fields.get(old_name) {
            audit_preserved_field(
                old_field,
                new_field,
                &lens_idx,
                &mut violations,
                &mut notices,
                &mut used_lens_for_schema,
            );
            continue;
        }

        // Check if covered by a verified RenameField lens.
        if let Some((renamed_target, lens_name)) = lens_idx.rename_old_to_new.get(old_name)
            && let Some(new_field) = new_epoch.fields.get(renamed_target)
        {
            used_lens_for_schema = true;
            notices.push(MigrationNotice::LensMediatedTransition {
                lens_name: lens_name.clone(),
                detail: format!("renamed field '{old_name}' -> '{renamed_target}'"),
            });
            audit_preserved_field(
                old_field,
                new_field,
                &lens_idx,
                &mut violations,
                &mut notices,
                &mut used_lens_for_schema,
            );
            continue;
        }

        // Check if covered by a verified ArchiveRemovedField lens AND properly tombstoned.
        if let Some(lens_name) = lens_idx.archived_fields.get(old_name)
            && new_epoch.tombstoned_tags.contains(&old_field.wire_tag)
        {
            used_lens_for_schema = true;
            notices.push(MigrationNotice::LensMediatedTransition {
                lens_name: lens_name.clone(),
                detail: format!(
                    "archived removed field '{old_name}' with tombstoned wire tag {}",
                    old_field.wire_tag
                ),
            });
            continue;
        }

        violations.push(MigrationViolation::DestructiveFieldDeletion {
            field_name: old_name.clone(),
            old_wire_tag: old_field.wire_tag,
        });
    }

    // 6. Audit all active fields in `new_epoch` for tag reuse conflicts and new requiredness rules.
    for (new_name, new_field) in &new_epoch.fields {
        // Hard ban: reusing any tombstoned tag (never excusable by a lens).
        if old_epoch.tombstoned_tags.contains(&new_field.wire_tag)
            || new_epoch.tombstoned_tags.contains(&new_field.wire_tag)
        {
            violations.push(MigrationViolation::WireTagReuseConflict {
                field_name: new_name.clone(),
                wire_tag: new_field.wire_tag,
                conflict_source: "wire tag is permanently tombstoned".to_owned(),
            });
        }

        // Hard ban: hijacking a wire tag previously owned by a different field (unless renamed via verified lens).
        if let Some(prev_owner) = old_tag_to_field.get(&new_field.wire_tag)
            && prev_owner != new_name
        {
            let is_verified_rename = lens_idx
                .rename_new_to_old
                .get(new_name)
                .is_some_and(|(old_src, _)| old_src == prev_owner);
            if !is_verified_rename {
                violations.push(MigrationViolation::WireTagReuseConflict {
                    field_name: new_name.clone(),
                    wire_tag: new_field.wire_tag,
                    conflict_source: format!(
                        "wire tag was previously owned by field '{prev_owner}' in epoch {}",
                        old_epoch.epoch_id
                    ),
                });
            }
        }

        // Skip fields already audited via same-name preservation or verified rename.
        let is_existing = old_epoch.fields.contains_key(new_name)
            || lens_idx
                .rename_new_to_old
                .get(new_name)
                .is_some_and(|(old_src, _)| old_epoch.fields.contains_key(old_src));
        if is_existing {
            continue;
        }

        // Newly added field compatibility check.
        if !new_field.required {
            notices.push(MigrationNotice::AddedOptionalField {
                field_name: new_name.clone(),
                wire_tag: new_field.wire_tag,
            });
        } else if new_field.has_default {
            notices.push(MigrationNotice::AddedRequiredFieldWithDefault {
                field_name: new_name.clone(),
                wire_tag: new_field.wire_tag,
            });
        } else if let Some(lens_name) = lens_idx.synthesized_fields.get(new_name) {
            used_lens_for_schema = true;
            notices.push(MigrationNotice::LensMediatedTransition {
                lens_name: lens_name.clone(),
                detail: format!("synthesized default for new required field '{new_name}'"),
            });
        } else {
            violations.push(MigrationViolation::RequiredFieldWithoutDefault {
                field_name: new_name.clone(),
                wire_tag: new_field.wire_tag,
            });
        }
    }

    // 7. Audit `PersistedCps` cross-epoch drain safety (Axiom A2).
    audit_cps_layouts(
        old_epoch,
        new_epoch,
        used_lens_for_schema,
        &mut cps_tiers,
        &mut violations,
        &mut notices,
    );

    // 8. Compute directional compatibility flags and final verdict.
    let mut backward_compatible = true;
    let mut forward_compatible = true;
    let mut cps_drain_safe = true;

    for violation in &violations {
        match violation {
            MigrationViolation::InvalidEpochTransition { .. }
            | MigrationViolation::DuplicateWireTag { .. }
            | MigrationViolation::WireTagReuseConflict { .. }
            | MigrationViolation::WireTagReassigned { .. }
            | MigrationViolation::IncompatibleTypeNarrowing { .. }
            | MigrationViolation::UnverifiedLens { .. } => {
                backward_compatible = false;
                forward_compatible = false;
            }
            MigrationViolation::DestructiveFieldDeletion { .. }
            | MigrationViolation::DroppedTombstoneTag { .. } => {
                forward_compatible = false;
            }
            MigrationViolation::RequiredFieldWithoutDefault { .. }
            | MigrationViolation::TightenedRequiredWithoutDefault { .. } => {
                backward_compatible = false;
            }
            MigrationViolation::CpsWorkflowRemoved { .. }
            | MigrationViolation::CpsStateTagConflict { .. }
            | MigrationViolation::CpsZeroDrainTtlOnTier3Cut { .. }
            | MigrationViolation::CpsPriorCompensationDropped { .. }
            | MigrationViolation::CpsLongLivedDrainDeadlock { .. } => {
                cps_drain_safe = false;
            }
        }
    }

    let has_tier2_or_tier3 = cps_tiers.values().any(|tier| {
        matches!(
            tier,
            CpsMigrationTier::Tier2LensMigrate | CpsMigrationTier::Tier3BoundedDrain
        )
    });

    let verdict = if !violations.is_empty() {
        CompatibilityVerdict::BlockedBreaking
    } else if used_lens_for_schema || has_tier2_or_tier3 {
        CompatibilityVerdict::CompatibleWithDrainOrLens
    } else {
        CompatibilityVerdict::ZeroDowntimeCompatible
    };

    MigrationAuditReport {
        schema_name: new_epoch.schema_name.clone(),
        old_epoch: old_epoch.epoch_id,
        new_epoch: new_epoch.epoch_id,
        verdict,
        backward_compatible,
        forward_compatible,
        cps_drain_safe,
        cps_tiers,
        violations,
        notices,
    }
}

fn index_wire_tags(
    snapshot: &EpochSchemaSnapshot,
    violations: &mut Vec<MigrationViolation>,
) -> BTreeMap<u32, String> {
    let mut tag_to_field: BTreeMap<u32, String> = BTreeMap::new();
    for (field_name, spec) in &snapshot.fields {
        if let Some(existing) = tag_to_field.insert(spec.wire_tag, field_name.clone()) {
            violations.push(MigrationViolation::DuplicateWireTag {
                epoch_id: snapshot.epoch_id,
                wire_tag: spec.wire_tag,
                first_field: existing,
                second_field: field_name.clone(),
            });
        }
    }
    tag_to_field
}

fn audit_preserved_field(
    old_field: &FieldWireSpec,
    new_field: &FieldWireSpec,
    lens_idx: &IndexedLensRules,
    violations: &mut Vec<MigrationViolation>,
    notices: &mut Vec<MigrationNotice>,
    used_lens_for_schema: &mut bool,
) {
    // Wire tag stability.
    if old_field.wire_tag != new_field.wire_tag {
        violations.push(MigrationViolation::WireTagReassigned {
            field_name: new_field.name.clone(),
            old_wire_tag: old_field.wire_tag,
            new_wire_tag: new_field.wire_tag,
        });
    }

    // Wire type compatibility / narrowing check.
    if old_field.wire_type != new_field.wire_type {
        if old_field
            .wire_type
            .is_compatible_evolution_to(&new_field.wire_type)
        {
            notices.push(MigrationNotice::WidenedFieldType {
                field_name: new_field.name.clone(),
                old_type: old_field.wire_type.clone(),
                new_type: new_field.wire_type.clone(),
            });
        } else if let Some(lens_name) = lens_idx
            .converted_fields
            .get(&new_field.name)
            .or_else(|| lens_idx.converted_fields.get(&old_field.name))
        {
            *used_lens_for_schema = true;
            notices.push(MigrationNotice::LensMediatedTransition {
                lens_name: lens_name.clone(),
                detail: format!(
                    "bidirectional type conversion applied to field '{}'",
                    new_field.name
                ),
            });
        } else {
            violations.push(MigrationViolation::IncompatibleTypeNarrowing {
                field_name: new_field.name.clone(),
                old_type: old_field.wire_type.clone(),
                new_type: new_field.wire_type.clone(),
            });
        }
    }

    // Requiredness transition check.
    if !old_field.required && new_field.required {
        if new_field.has_default {
            notices.push(MigrationNotice::AddedRequiredFieldWithDefault {
                field_name: new_field.name.clone(),
                wire_tag: new_field.wire_tag,
            });
        } else if let Some(lens_name) = lens_idx
            .synthesized_fields
            .get(&new_field.name)
            .or_else(|| lens_idx.synthesized_fields.get(&old_field.name))
        {
            *used_lens_for_schema = true;
            notices.push(MigrationNotice::LensMediatedTransition {
                lens_name: lens_name.clone(),
                detail: format!(
                    "synthesized default for tightened required field '{}'",
                    new_field.name
                ),
            });
        } else {
            violations.push(MigrationViolation::TightenedRequiredWithoutDefault {
                field_name: new_field.name.clone(),
                wire_tag: new_field.wire_tag,
            });
        }
    } else if old_field.required && !new_field.required {
        notices.push(MigrationNotice::RelaxedRequiredToOptional {
            field_name: new_field.name.clone(),
        });
    }
}

fn audit_cps_layouts(
    old_epoch: &EpochSchemaSnapshot,
    new_epoch: &EpochSchemaSnapshot,
    used_lens_for_schema: bool,
    cps_tiers: &mut BTreeMap<String, CpsMigrationTier>,
    violations: &mut Vec<MigrationViolation>,
    notices: &mut Vec<MigrationNotice>,
) {
    for (wf_name, old_cps) in &old_epoch.cps_layouts {
        let Some(new_cps) = new_epoch.cps_layouts.get(wf_name) else {
            violations.push(MigrationViolation::CpsWorkflowRemoved {
                workflow_name: wf_name.clone(),
            });
            continue;
        };

        let _old_state_index = index_cps_state_tags(old_cps, violations);
        let new_state_index = index_cps_state_tags(new_cps, violations);

        // Monotonic CPS state tombstones.
        for &old_tomb in &old_cps.tombstoned_state_tags {
            if !new_cps.tombstoned_state_tags.contains(&old_tomb) {
                violations.push(MigrationViolation::CpsStateTagConflict {
                    workflow_name: wf_name.clone(),
                    state_name: "<tombstone>".to_owned(),
                    state_tag: old_tomb,
                    reason: "tombstoned CPS state tag reservation was dropped".to_owned(),
                });
            }
        }

        // Check active state tags in `new_cps` against tombstones.
        for (state_name, &state_tag) in &new_cps.state_tags {
            if old_cps.tombstoned_state_tags.contains(&state_tag)
                || new_cps.tombstoned_state_tags.contains(&state_tag)
            {
                violations.push(MigrationViolation::CpsStateTagConflict {
                    workflow_name: wf_name.clone(),
                    state_name: state_name.clone(),
                    state_tag,
                    reason: "active CPS state reuses a tombstoned state tag".to_owned(),
                });
            }
        }

        // Check preservation of old CPS yield/resume states.
        let mut state_removed = false;
        for (old_state, &old_tag) in &old_cps.state_tags {
            match new_cps.state_tags.get(old_state) {
                Some(&new_tag) => {
                    if new_tag != old_tag {
                        violations.push(MigrationViolation::CpsStateTagConflict {
                            workflow_name: wf_name.clone(),
                            state_name: old_state.clone(),
                            state_tag: new_tag,
                            reason: format!("CPS state tag reassigned from {old_tag} to {new_tag}"),
                        });
                    }
                }
                None => {
                    state_removed = true;
                    if let Some(hijacker) = new_state_index.get(&old_tag) {
                        violations.push(MigrationViolation::CpsStateTagConflict {
                            workflow_name: wf_name.clone(),
                            state_name: hijacker.clone(),
                            state_tag: old_tag,
                            reason: format!(
                                "reuses state tag previously owned by removed CPS state '{old_state}'"
                            ),
                        });
                    }
                }
            }
        }

        // Classify Axiom A2 migration tier.
        let is_tier3_cut = old_cps.control_cut_hash != new_cps.control_cut_hash
            || old_cps.compensation_hash != new_cps.compensation_hash
            || old_cps.invariant_hash != new_cps.invariant_hash
            || state_removed;

        let tier = if is_tier3_cut {
            if new_cps.drain_ttl_secs == 0 {
                violations.push(MigrationViolation::CpsZeroDrainTtlOnTier3Cut {
                    workflow_name: wf_name.clone(),
                });
            }
            if !new_cps.retains_prior_compensations {
                violations.push(MigrationViolation::CpsPriorCompensationDropped {
                    workflow_name: wf_name.clone(),
                });
            }
            let exceeds_drain_window =
                old_cps.is_long_lived || old_cps.max_await_secs > new_cps.drain_ttl_secs;
            if exceeds_drain_window && new_cps.cutover_policy == CpsCutoverPolicy::None {
                violations.push(MigrationViolation::CpsLongLivedDrainDeadlock {
                    workflow_name: wf_name.clone(),
                    drain_ttl_secs: new_cps.drain_ttl_secs,
                    max_await_secs: old_cps.max_await_secs,
                });
            }
            CpsMigrationTier::Tier3BoundedDrain
        } else if used_lens_for_schema {
            CpsMigrationTier::Tier2LensMigrate
        } else {
            CpsMigrationTier::Tier1AutoUpcast
        };

        cps_tiers.insert(wf_name.clone(), tier);
        notices.push(MigrationNotice::CpsTierClassified {
            workflow_name: wf_name.clone(),
            tier,
            drain_ttl_secs: new_cps.drain_ttl_secs,
        });
    }

    // Validate brand-new CPS workflows introduced in `new_epoch`.
    for (wf_name, new_cps) in &new_epoch.cps_layouts {
        if old_epoch.cps_layouts.contains_key(wf_name) {
            continue;
        }
        let _new_state_index = index_cps_state_tags(new_cps, violations);
        for (state_name, &state_tag) in &new_cps.state_tags {
            if new_cps.tombstoned_state_tags.contains(&state_tag) {
                violations.push(MigrationViolation::CpsStateTagConflict {
                    workflow_name: wf_name.clone(),
                    state_name: state_name.clone(),
                    state_tag,
                    reason: "active CPS state collides with tombstoned state tag".to_owned(),
                });
            }
        }
        cps_tiers.insert(wf_name.clone(), CpsMigrationTier::Tier1AutoUpcast);
        notices.push(MigrationNotice::CpsTierClassified {
            workflow_name: wf_name.clone(),
            tier: CpsMigrationTier::Tier1AutoUpcast,
            drain_ttl_secs: new_cps.drain_ttl_secs,
        });
    }
}

fn index_cps_state_tags(
    layout: &CpsCheckpointLayout,
    violations: &mut Vec<MigrationViolation>,
) -> BTreeMap<u32, String> {
    let mut tag_to_state: BTreeMap<u32, String> = BTreeMap::new();
    for (state_name, &state_tag) in &layout.state_tags {
        if let Some(existing) = tag_to_state.insert(state_tag, state_name.clone()) {
            violations.push(MigrationViolation::CpsStateTagConflict {
                workflow_name: layout.workflow_name.clone(),
                state_name: state_name.clone(),
                state_tag,
                reason: format!("duplicate CPS state tag also assigned to '{existing}'"),
            });
        }
    }
    tag_to_state
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cps_layout(
        workflow_name: &str,
        control_cut_hash: u64,
        compensation_hash: u64,
        invariant_hash: u64,
    ) -> CpsCheckpointLayout {
        let mut state_tags = BTreeMap::new();
        state_tags.insert("ReserveInventory".to_owned(), 1);
        state_tags.insert("CapturePayment".to_owned(), 2);
        state_tags.insert("FinalizeOrder".to_owned(), 3);

        CpsCheckpointLayout {
            workflow_name: workflow_name.to_owned(),
            cps_schema_hash: 0xA2_0001,
            state_tags,
            tombstoned_state_tags: BTreeSet::from([99]),
            control_cut_hash,
            compensation_hash,
            invariant_hash,
            drain_ttl_secs: 86_400,
            max_await_secs: 3_600,
            is_long_lived: false,
            retains_prior_compensations: true,
            cutover_policy: CpsCutoverPolicy::None,
        }
    }

    fn base_epoch_v1() -> EpochSchemaSnapshot {
        EpochSchemaSnapshot::new("checkout_order", 1)
            .with_field(FieldWireSpec::required(
                "order_id",
                1,
                WireType::unsigned_int(64),
            ))
            .with_field(FieldWireSpec::required(
                "amount_minor",
                2,
                WireType::refined_int(64, 0, 10_000_000),
            ))
            .with_field(FieldWireSpec::optional(
                "memo",
                3,
                WireType::Utf8String {
                    max_bytes: Some(128),
                },
            ))
            .with_tombstone(10)
            .with_cps_layout(sample_cps_layout("checkout_saga", 0x1111, 0x2222, 0x3333))
    }

    #[test]
    fn test_forward_and_backward_compatible_additive_evolution() {
        let v1 = base_epoch_v1();
        let mut cps_v2 = sample_cps_layout("checkout_saga", 0x1111, 0x2222, 0x3333);
        cps_v2.state_tags.insert("EmitReceipt".to_owned(), 4);

        let v2 = EpochSchemaSnapshot::new("checkout_order", 2)
            .with_field(FieldWireSpec::required(
                "order_id",
                1,
                WireType::unsigned_int(64),
            ))
            .with_field(FieldWireSpec::required(
                "amount_minor",
                2,
                WireType::refined_int(128, -1_000, 100_000_000),
            ))
            .with_field(FieldWireSpec::optional(
                "memo",
                3,
                WireType::Utf8String {
                    max_bytes: Some(256),
                },
            ))
            .with_field(FieldWireSpec::optional(
                "coupon_code",
                4,
                WireType::Utf8String {
                    max_bytes: Some(32),
                },
            ))
            .with_field(FieldWireSpec::required_with_default(
                "currency",
                5,
                WireType::Utf8String { max_bytes: Some(3) },
                "SGD",
            ))
            .with_tombstone(10)
            .with_tombstone(11)
            .with_cps_layout(cps_v2);

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::ZeroDowntimeCompatible);
        assert!(report.is_safe_to_deploy());
        assert!(report.backward_compatible);
        assert!(report.forward_compatible);
        assert!(report.cps_drain_safe);
        assert!(report.violations.is_empty());
        assert_eq!(
            report.cps_tiers.get("checkout_saga"),
            Some(&CpsMigrationTier::Tier1AutoUpcast)
        );
    }

    #[test]
    fn test_blocks_destructive_field_deletion() {
        let v1 = base_epoch_v1();
        let mut v2 = v1.clone();
        v2.epoch_id = 2;
        v2.fields.remove("memo");

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(!report.is_safe_to_deploy());
        assert!(!report.forward_compatible);
        assert!(
            report
                .violations
                .contains(&MigrationViolation::DestructiveFieldDeletion {
                    field_name: "memo".to_owned(),
                    old_wire_tag: 3,
                })
        );
    }

    #[test]
    fn test_blocks_wire_tag_tombstone_reuse_and_hijack() {
        let v1 = base_epoch_v1();
        let mut v2 = EpochSchemaSnapshot::new("checkout_order", 2)
            .with_field(FieldWireSpec::required(
                "order_id",
                1,
                WireType::unsigned_int(64),
            ))
            .with_field(FieldWireSpec::required(
                "amount_minor",
                2,
                WireType::refined_int(64, 0, 10_000_000),
            ))
            // Hijacks wire tag 3 previously owned by deleted field `memo`.
            .with_field(FieldWireSpec::optional(
                "region_code",
                3,
                WireType::Utf8String { max_bytes: Some(8) },
            ))
            // Reuses permanently tombstoned tag 10.
            .with_field(FieldWireSpec::optional("reused_tag", 10, WireType::Bool))
            .with_cps_layout(sample_cps_layout("checkout_saga", 0x1111, 0x2222, 0x3333));
        // Also drops tombstone reservation 10!
        v2.tombstoned_tags.clear();

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(!report.backward_compatible);
        assert!(!report.forward_compatible);
        assert!(
            report
                .violations
                .contains(&MigrationViolation::DroppedTombstoneTag { wire_tag: 10 })
        );
        let mut saw_tombstone_reuse = false;
        let mut saw_hijack = false;
        for v in &report.violations {
            if let MigrationViolation::WireTagReuseConflict {
                field_name,
                wire_tag,
                ..
            } = v
            {
                if field_name == "reused_tag" && *wire_tag == 10 {
                    saw_tombstone_reuse = true;
                }
                if field_name == "region_code" && *wire_tag == 3 {
                    saw_hijack = true;
                }
            }
        }
        assert!(saw_tombstone_reuse);
        assert!(saw_hijack);
    }

    #[test]
    fn test_blocks_incompatible_type_narrowing() {
        let v1 = base_epoch_v1()
            .with_field(FieldWireSpec::required(
                "fx_rate",
                6,
                WireType::FixedDecimal {
                    precision: 12,
                    scale: 4,
                },
            ))
            .with_field(FieldWireSpec::optional(
                "payload",
                7,
                WireType::Bytes { max_len: None },
            ));

        let v2 = EpochSchemaSnapshot::new("checkout_order", 2)
            // Narrowed u64 -> i64 (u64::MAX does not fit in i64).
            .with_field(FieldWireSpec::required(
                "order_id",
                1,
                WireType::signed_int(64),
            ))
            // Narrowed upper bound 10_000_000 -> 5_000_000.
            .with_field(FieldWireSpec::required(
                "amount_minor",
                2,
                WireType::refined_int(64, 0, 5_000_000),
            ))
            // Narrowed max_bytes 128 -> 64.
            .with_field(FieldWireSpec::optional(
                "memo",
                3,
                WireType::Utf8String {
                    max_bytes: Some(64),
                },
            ))
            // Narrowed decimal scale 4 -> 2.
            .with_field(FieldWireSpec::required(
                "fx_rate",
                6,
                WireType::FixedDecimal {
                    precision: 12,
                    scale: 2,
                },
            ))
            // Narrowed unbounded bytes -> bounded 512.
            .with_field(FieldWireSpec::optional(
                "payload",
                7,
                WireType::Bytes { max_len: Some(512) },
            ))
            .with_tombstone(10)
            .with_cps_layout(sample_cps_layout("checkout_saga", 0x1111, 0x2222, 0x3333));

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(!report.backward_compatible);
        assert!(!report.forward_compatible);

        let mut narrowed_fields = BTreeSet::new();
        for v in &report.violations {
            if let MigrationViolation::IncompatibleTypeNarrowing { field_name, .. } = v {
                narrowed_fields.insert(field_name.clone());
            }
        }
        assert_eq!(
            narrowed_fields,
            BTreeSet::from([
                "order_id".to_owned(),
                "amount_minor".to_owned(),
                "memo".to_owned(),
                "fx_rate".to_owned(),
                "payload".to_owned(),
            ])
        );
    }

    #[test]
    fn test_blocks_required_field_without_default_and_tightened_optional() {
        let v1 = base_epoch_v1();
        let mut v2 = v1.clone();
        v2.epoch_id = 2;
        // Tighten existing optional field `memo` to required without default.
        if let Some(memo) = v2.fields.get_mut("memo") {
            memo.required = true;
            memo.has_default = false;
        }
        // Add new required field without default.
        v2.fields.insert(
            "tenant_id".to_owned(),
            FieldWireSpec::required("tenant_id", 8, WireType::unsigned_int(64)),
        );

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(!report.backward_compatible);
        assert!(report.forward_compatible);
        assert!(
            report
                .violations
                .contains(&MigrationViolation::TightenedRequiredWithoutDefault {
                    field_name: "memo".to_owned(),
                    wire_tag: 3,
                })
        );
        assert!(
            report
                .violations
                .contains(&MigrationViolation::RequiredFieldWithoutDefault {
                    field_name: "tenant_id".to_owned(),
                    wire_tag: 8,
                })
        );
    }

    #[test]
    fn test_verified_lens_mediates_rename_conversion_synthesis_and_archive() {
        let v1 = base_epoch_v1();
        let v2 = EpochSchemaSnapshot::new("checkout_order", 2)
            .with_field(FieldWireSpec::required(
                "order_id",
                1,
                WireType::unsigned_int(64),
            ))
            // Renamed `amount_minor` -> `total_minor` on same tag 2 with narrowed bound mediated by lens.
            .with_field(FieldWireSpec::required(
                "total_minor",
                2,
                WireType::refined_int(64, 0, 5_000_000),
            ))
            // New required field synthesized by lens.
            .with_field(FieldWireSpec::required(
                "ledger_partition",
                4,
                WireType::unsigned_int(32),
            ))
            // Old `memo` (tag 3) archived and properly tombstoned.
            .with_tombstone(3)
            .with_tombstone(10)
            .with_cps_layout(sample_cps_layout("checkout_saga", 0x1111, 0x2222, 0x3333));

        let lens = EpochLensSpec {
            lens_name: "checkout_v1_to_v2".to_owned(),
            from_epoch: 1,
            to_epoch: 2,
            pure_and_total: true,
            vwb_verified: true,
            rules: vec![
                LensRuleKind::RenameField {
                    old_field: "amount_minor".to_owned(),
                    new_field: "total_minor".to_owned(),
                },
                LensRuleKind::ConvertFieldType {
                    field: "total_minor".to_owned(),
                    bidirectional_verified: true,
                },
                LensRuleKind::SynthesizeRequiredField {
                    field: "ledger_partition".to_owned(),
                },
                LensRuleKind::ArchiveRemovedField {
                    field: "memo".to_owned(),
                },
            ],
        };

        let report = audit_epoch_transition(&v1, &v2, &[lens]);
        assert_eq!(
            report.verdict,
            CompatibilityVerdict::CompatibleWithDrainOrLens
        );
        assert!(report.is_safe_to_deploy());
        assert!(report.backward_compatible);
        assert!(report.forward_compatible);
        assert!(report.cps_drain_safe);
        assert!(report.violations.is_empty());
        assert_eq!(
            report.cps_tiers.get("checkout_saga"),
            Some(&CpsMigrationTier::Tier2LensMigrate)
        );
    }

    #[test]
    fn test_unverified_lens_is_rejected() {
        let v1 = base_epoch_v1();
        let mut v2 = v1.clone();
        v2.epoch_id = 2;
        v2.fields.insert(
            "tenant_id".to_owned(),
            FieldWireSpec::required("tenant_id", 8, WireType::unsigned_int(64)),
        );

        let bad_lens = EpochLensSpec {
            lens_name: "impure_lens".to_owned(),
            from_epoch: 1,
            to_epoch: 2,
            pure_and_total: false,
            vwb_verified: true,
            rules: vec![LensRuleKind::SynthesizeRequiredField {
                field: "tenant_id".to_owned(),
            }],
        };

        let report = audit_epoch_transition(&v1, &v2, &[bad_lens]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(
            report
                .violations
                .contains(&MigrationViolation::RequiredFieldWithoutDefault {
                    field_name: "tenant_id".to_owned(),
                    wire_tag: 8,
                })
        );
        let mut saw_unverified = false;
        for v in &report.violations {
            if matches!(v, MigrationViolation::UnverifiedLens { lens_name, .. } if lens_name == "impure_lens")
            {
                saw_unverified = true;
            }
        }
        assert!(saw_unverified);
    }

    #[test]
    fn test_axiom_a2_cps_tier3_blocks_deadlock_zero_ttl_and_dropped_compensation() {
        let mut v1 = base_epoch_v1();
        if let Some(cps) = v1.cps_layouts.get_mut("checkout_saga") {
            cps.is_long_lived = true;
            cps.max_await_secs = 604_800; // 7 days
        }

        let mut v2 = v1.clone();
        v2.epoch_id = 2;
        if let Some(cps) = v2.cps_layouts.get_mut("checkout_saga") {
            // Tier III cut: control_cut_hash changed.
            cps.control_cut_hash = 0x9999;
            cps.drain_ttl_secs = 0;
            cps.retains_prior_compensations = false;
            cps.cutover_policy = CpsCutoverPolicy::None;
        }

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(!report.cps_drain_safe);
        assert!(
            report
                .violations
                .contains(&MigrationViolation::CpsZeroDrainTtlOnTier3Cut {
                    workflow_name: "checkout_saga".to_owned(),
                })
        );
        assert!(
            report
                .violations
                .contains(&MigrationViolation::CpsPriorCompensationDropped {
                    workflow_name: "checkout_saga".to_owned(),
                })
        );
        assert!(
            report
                .violations
                .contains(&MigrationViolation::CpsLongLivedDrainDeadlock {
                    workflow_name: "checkout_saga".to_owned(),
                    drain_ttl_secs: 0,
                    max_await_secs: 604_800,
                })
        );
    }

    #[test]
    fn test_axiom_a2_cps_tier3_safe_bounded_drain_with_cutover() {
        let mut v1 = base_epoch_v1();
        if let Some(cps) = v1.cps_layouts.get_mut("checkout_saga") {
            cps.is_long_lived = true;
            cps.max_await_secs = 604_800;
        }

        let mut v2 = v1.clone();
        v2.epoch_id = 2;
        if let Some(cps) = v2.cps_layouts.get_mut("checkout_saga") {
            cps.control_cut_hash = 0x9999;
            cps.invariant_hash = 0x4444;
            cps.drain_ttl_secs = 86_400;
            cps.retains_prior_compensations = true;
            cps.cutover_policy = CpsCutoverPolicy::VerifiedUpcast;
        }

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(
            report.verdict,
            CompatibilityVerdict::CompatibleWithDrainOrLens
        );
        assert!(report.is_safe_to_deploy());
        assert!(report.cps_drain_safe);
        assert!(report.violations.is_empty());
        assert_eq!(
            report.cps_tiers.get("checkout_saga"),
            Some(&CpsMigrationTier::Tier3BoundedDrain)
        );
    }

    #[test]
    fn test_cps_state_tag_reuse_and_workflow_removal_blocked() {
        let mut v1 = base_epoch_v1();
        v1.cps_layouts.insert(
            "refund_saga".to_owned(),
            sample_cps_layout("refund_saga", 0x5555, 0x6666, 0x7777),
        );

        let mut v2 = base_epoch_v1();
        v2.epoch_id = 2;
        // `refund_saga` removed completely; `checkout_saga` reuses tombstoned state tag 99.
        if let Some(cps) = v2.cps_layouts.get_mut("checkout_saga") {
            cps.state_tags.insert("ReusedTombstoneState".to_owned(), 99);
        }

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(!report.cps_drain_safe);
        assert!(
            report
                .violations
                .contains(&MigrationViolation::CpsWorkflowRemoved {
                    workflow_name: "refund_saga".to_owned(),
                })
        );
        let mut saw_state_conflict = false;
        for v in &report.violations {
            if matches!(
                v,
                MigrationViolation::CpsStateTagConflict {
                    workflow_name,
                    state_name,
                    state_tag: 99,
                    ..
                } if workflow_name == "checkout_saga" && state_name == "ReusedTombstoneState"
            ) {
                saw_state_conflict = true;
            }
        }
        assert!(saw_state_conflict);
    }

    #[test]
    fn test_invalid_epoch_order_and_duplicate_wire_tags_blocked() {
        let v1 = base_epoch_v1();
        let mut v2 = v1.clone();
        v2.epoch_id = 1; // Non-monotonic epoch ID.
        v2.fields.insert(
            "dup_tag_field".to_owned(),
            FieldWireSpec::optional("dup_tag_field", 1, WireType::Bool),
        );

        let report = audit_epoch_transition(&v1, &v2, &[]);
        assert_eq!(report.verdict, CompatibilityVerdict::BlockedBreaking);
        assert!(!report.backward_compatible);
        assert!(!report.forward_compatible);

        let mut saw_invalid_epoch = false;
        let mut saw_dup_tag = false;
        for v in &report.violations {
            if matches!(v, MigrationViolation::InvalidEpochTransition { .. }) {
                saw_invalid_epoch = true;
            }
            if matches!(v, MigrationViolation::DuplicateWireTag { wire_tag: 1, .. }) {
                saw_dup_tag = true;
            }
        }
        assert!(saw_invalid_epoch);
        assert!(saw_dup_tag);
    }
}
