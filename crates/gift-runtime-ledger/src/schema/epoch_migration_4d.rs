// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
//! Stage 13: 4D Bitemporal Rainbow Dual-Epoch Migration & Breaking-Diff Blocker.
//!
//! Aligned with Turn 21 Stage 13, Vol. 4, and Lean 4 `Gift33`:
//! - Strictly `#![forbid(unsafe_code)]`, zero floating-point types, and deterministic
//!   `BTreeMap`/`BTreeSet` collections only.
//! - Models 4D bitemporal records (`Record4D`) across `(system_time, valid_time, epoch_id, entity_id)`
//!   with explicit `EntityMigrateState` (`Clean | PinnedInFlight | UnknownPending`).
//! - Implements `RainbowEpochRouter`:
//!   - Evaluates late historical events (`valid_time < cutover_valid_time`) strictly under
//!     original `Epoch N`.
//!   - Hard-blocks migration for any entity in `PinnedInFlight` or `UnknownPending`
//!     (Belnap `Unknown(⊥)` cannot prematurely migrate).
//!   - Verifies Very-Well-Behaved (VWB) bidirectional `SchemaLens` laws
//!     (`GetPut`, `PutGet`, `PutPut`) on sample records.
//!   - Detects breaking schema changes (`diff_gift_schemas`): removed active fields,
//!     reused tombstone tags, narrowed numeric bounds, tag reassignments, and tightened
//!     requiredness.

const ERR_MIG_SEMANTIC_DRIFT: &str = "E-MIG-SEMANTIC-DRIFT";
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

/// Canonical deterministic field map for 4D records (zero floats, exact `i128` values).
pub type FieldMap = BTreeMap<String, i128>;

/// Entity migration eligibility state under 4D Rainbow Dual-Epoch cutover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EntityMigrateState {
    /// Entity has no pinned in-flight continuations or unresolved Belnap `Unknown(⊥)` facts.
    Clean,
    /// Entity has an active pinned in-flight continuation/saga and must remain on `Epoch N`.
    PinnedInFlight,
    /// Entity is in Belnap `Unknown(⊥)` pending state and cannot prematurely migrate.
    UnknownPending,
}

/// 4D Bitemporal record spanning `(entity_id, epoch_id, system_time, valid_time)`.
///
/// Half-open intervals `[system_from, system_to)` and `[valid_from, valid_to)` are used,
/// where `None` denotes an open upper bound (`+∞`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record4D {
    pub entity_id: String,
    pub epoch_id: u64,
    pub system_from: i64,
    pub system_to: Option<i64>,
    pub valid_from: i64,
    pub valid_to: Option<i64>,
    pub status: EntityMigrateState,
    pub fields: FieldMap,
}

impl Record4D {
    /// Returns `true` if the record is valid at `valid_time` in `[valid_from, valid_to)`.
    pub fn is_valid_at(&self, valid_time: i64) -> bool {
        valid_time >= self.valid_from && self.valid_to.is_none_or(|end| valid_time < end)
    }

    /// Returns `true` if the record is known at `system_time` in `[system_from, system_to)`.
    pub fn is_known_at(&self, system_time: i64) -> bool {
        system_time >= self.system_from && self.system_to.is_none_or(|end| system_time < end)
    }

    /// Returns `true` if the record is active at the 2D bitemporal coordinate `(system_time, valid_time)`.
    pub fn is_active_at(&self, system_time: i64, valid_time: i64) -> bool {
        self.is_known_at(system_time) && self.is_valid_at(valid_time)
    }

    /// Returns `true` if and only if the entity is in `EntityMigrateState::Clean`.
    pub fn is_migration_eligible(&self) -> bool {
        matches!(self.status, EntityMigrateState::Clean)
    }
}

/// Routing decision produced by `RainbowEpochRouter` for an incoming event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EpochRouteDecision {
    /// Late historical event (`valid_time < cutover_valid_time`) strictly evaluated under `Epoch N`.
    OriginalEpochN(u64),
    /// Post-cutover event (`valid_time >= cutover_valid_time`) for a `Clean` entity under `Epoch N+1`.
    TargetEpochNPlus1(u64),
    /// Post-cutover event whose entity is pinned (`PinnedInFlight` or `UnknownPending`) on `Epoch N`.
    PinnedOnEpochN {
        epoch_id: u64,
        reason: EntityMigrateState,
    },
}

impl EpochRouteDecision {
    /// Returns the resolved epoch identifier selected for evaluation.
    pub fn epoch_id(&self) -> u64 {
        match *self {
            Self::OriginalEpochN(epoch)
            | Self::TargetEpochNPlus1(epoch)
            | Self::PinnedOnEpochN {
                epoch_id: epoch, ..
            } => epoch,
        }
    }
}

/// Closed exact integer refinement bound `[min, max]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NumericBound {
    pub min: i128,
    pub max: i128,
}

impl NumericBound {
    /// Constructs a closed integer bound `[min, max]`.
    pub fn new(min: i128, max: i128) -> Self {
        Self { min, max }
    }

    /// Returns `true` if `other` is strictly narrower than `self` (either `min` increased or `max` decreased).
    pub fn is_narrowed_by(&self, other: &Self) -> bool {
        other.min > self.min || other.max < self.max
    }

    /// Returns `true` if `other` is strictly wider than `self` without narrowing either side.
    pub fn is_widened_by(&self, other: &Self) -> bool {
        other.min <= self.min
            && other.max >= self.max
            && (other.min < self.min || other.max > self.max)
    }
}

/// Field declaration within a Gift `SchemaManifest`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldSchema {
    /// Immutable wire/storage tag. Once tombstoned, a tag may never be reused.
    pub tag: u32,
    /// Optional closed integer bound `[min, max]`. `None` represents unbounded `i128`.
    pub numeric_bound: Option<NumericBound>,
    /// Whether the field is required on all records in this epoch.
    pub required: bool,
}

/// Versioned schema manifest for a Gift epoch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaManifest {
    pub schema_name: String,
    pub epoch_id: u64,
    pub active_fields: BTreeMap<String, FieldSchema>,
    pub tombstoned_tags: BTreeSet<u32>,
}

/// Breaking schema evolution violation detected by `diff_gift_schemas`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BreakingChange {
    /// An active field from the old epoch was removed in the new epoch.
    RemovedActiveField { field_name: String, old_tag: u32 },
    /// An active field in the new epoch reuses a permanently tombstoned tag.
    ReusedTombstoneTag { field_name: String, tag: u32 },
    /// A tombstone tag reservation from the old epoch was dropped in the new epoch.
    DroppedTombstoneReservation { tag: u32 },
    /// A field's wire/storage tag was reassigned between epochs.
    ChangedFieldTag {
        field_name: String,
        old_tag: u32,
        new_tag: u32,
    },
    /// A field's numeric refinement bound was narrowed in the new epoch.
    NarrowedNumericBound {
        field_name: String,
        old_bound: Option<NumericBound>,
        new_bound: NumericBound,
    },
    /// An existing optional field became required in the new epoch.
    TightenedRequiredField { field_name: String },
    /// A newly added field was marked required without backward compatibility.
    AddedRequiredField { field_name: String, tag: u32 },
}

/// Non-breaking backward-compatible schema change recorded by `diff_gift_schemas`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NonBreakingChange {
    AddedOptionalField {
        field_name: String,
        tag: u32,
    },
    WidenedNumericBound {
        field_name: String,
        old_bound: NumericBound,
        new_bound: Option<NumericBound>,
    },
    RelaxedRequiredField {
        field_name: String,
    },
    AddedTombstoneTag {
        tag: u32,
    },
}

/// Deterministic report returned by `diff_gift_schemas`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaDiffReport {
    pub schema_name: String,
    pub old_epoch: u64,
    pub new_epoch: u64,
    pub breaking: bool,
    pub breaking_changes: Vec<BreakingChange>,
    pub non_breaking_changes: Vec<NonBreakingChange>,
}

/// Compares `old` and `new` Gift schema manifests and flags all breaking changes.
///
/// Sets `breaking = true` if any of the following are detected:
/// - Removed active field
/// - Reused tombstone tag (or dropped tombstone reservation)
/// - Reassigned field tag
/// - Narrowed numeric bound
/// - Tightened requiredness or newly added required field
pub fn diff_gift_schemas(old: &SchemaManifest, new: &SchemaManifest) -> SchemaDiffReport {
    let mut breaking_changes = Vec::new();
    let mut non_breaking_changes = Vec::new();

    // 1. Tombstone reservations are monotonic: never drop an old tombstone.
    for &old_tomb in &old.tombstoned_tags {
        if !new.tombstoned_tags.contains(&old_tomb) {
            breaking_changes.push(BreakingChange::DroppedTombstoneReservation { tag: old_tomb });
        }
    }
    for &new_tomb in &new.tombstoned_tags {
        if !old.tombstoned_tags.contains(&new_tomb) {
            non_breaking_changes.push(NonBreakingChange::AddedTombstoneTag { tag: new_tomb });
        }
    }

    // 2. Check every active field from `old` against `new`.
    for (field_name, old_field) in &old.active_fields {
        match new.active_fields.get(field_name) {
            None => {
                breaking_changes.push(BreakingChange::RemovedActiveField {
                    field_name: field_name.clone(),
                    old_tag: old_field.tag,
                });
            }
            Some(new_field) => {
                if old_field.tag != new_field.tag {
                    breaking_changes.push(BreakingChange::ChangedFieldTag {
                        field_name: field_name.clone(),
                        old_tag: old_field.tag,
                        new_tag: new_field.tag,
                    });
                }

                // Numeric bound narrowing / widening check.
                match (old_field.numeric_bound, new_field.numeric_bound) {
                    (Some(old_b), Some(new_b)) => {
                        if old_b.is_narrowed_by(&new_b) {
                            breaking_changes.push(BreakingChange::NarrowedNumericBound {
                                field_name: field_name.clone(),
                                old_bound: Some(old_b),
                                new_bound: new_b,
                            });
                        } else if old_b.is_widened_by(&new_b) {
                            non_breaking_changes.push(NonBreakingChange::WidenedNumericBound {
                                field_name: field_name.clone(),
                                old_bound: old_b,
                                new_bound: Some(new_b),
                            });
                        }
                    }
                    (None, Some(new_b)) => {
                        if new_b.min > i128::MIN || new_b.max < i128::MAX {
                            breaking_changes.push(BreakingChange::NarrowedNumericBound {
                                field_name: field_name.clone(),
                                old_bound: None,
                                new_bound: new_b,
                            });
                        }
                    }
                    (Some(old_b), None) => {
                        non_breaking_changes.push(NonBreakingChange::WidenedNumericBound {
                            field_name: field_name.clone(),
                            old_bound: old_b,
                            new_bound: None,
                        });
                    }
                    (None, None) => {}
                }

                // Requiredness transitions.
                if !old_field.required && new_field.required {
                    breaking_changes.push(BreakingChange::TightenedRequiredField {
                        field_name: field_name.clone(),
                    });
                } else if old_field.required && !new_field.required {
                    non_breaking_changes.push(NonBreakingChange::RelaxedRequiredField {
                        field_name: field_name.clone(),
                    });
                }
            }
        }
    }

    // 3. Check all active fields in `new` for tombstone reuse and additions.
    for (field_name, new_field) in &new.active_fields {
        if old.tombstoned_tags.contains(&new_field.tag)
            || new.tombstoned_tags.contains(&new_field.tag)
        {
            breaking_changes.push(BreakingChange::ReusedTombstoneTag {
                field_name: field_name.clone(),
                tag: new_field.tag,
            });
        }

        if !old.active_fields.contains_key(field_name) {
            if new_field.required {
                breaking_changes.push(BreakingChange::AddedRequiredField {
                    field_name: field_name.clone(),
                    tag: new_field.tag,
                });
            } else {
                non_breaking_changes.push(NonBreakingChange::AddedOptionalField {
                    field_name: field_name.clone(),
                    tag: new_field.tag,
                });
            }
        }
    }

    let breaking = !breaking_changes.is_empty();
    SchemaDiffReport {
        schema_name: new.schema_name.clone(),
        old_epoch: old.epoch_id,
        new_epoch: new.epoch_id,
        breaking,
        breaking_changes,
        non_breaking_changes,
    }
}

/// Internal representation of a bidirectional `SchemaLens`.
#[derive(Clone)]
enum LensImpl {
    /// Pure function-pointer bidirectional lens `(get, put)`.
    Custom {
        get_fn: fn(&FieldMap) -> FieldMap,
        put_fn: fn(&FieldMap, &FieldMap) -> FieldMap,
    },
    /// Projects `projected` keys into the view and preserves complement keys on `put`.
    ProjectFields { projected: BTreeSet<String> },
    /// Renames `old_name -> new_name` bijectively across epochs.
    RenameField { old_name: String, new_name: String },
    /// Bijective exact integer offset on a single field (`get` adds `delta`, `put` subtracts `delta`).
    AffineShift { field: String, delta: i128 },
}

/// Bidirectional lens translating record fields between `Epoch N` (source `S`) and `Epoch N+1` (view `V`).
#[derive(Clone)]
pub struct SchemaLens {
    pub name: String,
    pub from_epoch: u64,
    pub to_epoch: u64,
    kind: LensImpl,
}

impl fmt::Debug for SchemaLens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SchemaLens")
            .field("name", &self.name)
            .field("from_epoch", &self.from_epoch)
            .field("to_epoch", &self.to_epoch)
            .finish()
    }
}

impl SchemaLens {
    /// Creates a custom bidirectional lens from pure `get` and `put` functions.
    pub fn from_fns(
        name: impl Into<String>,
        from_epoch: u64,
        to_epoch: u64,
        get_fn: fn(&FieldMap) -> FieldMap,
        put_fn: fn(&FieldMap, &FieldMap) -> FieldMap,
    ) -> Self {
        Self {
            name: name.into(),
            from_epoch,
            to_epoch,
            kind: LensImpl::Custom { get_fn, put_fn },
        }
    }

    /// Creates an identity lens (`get(s) = s`, `put(_, v) = v`).
    pub fn identity(name: impl Into<String>, from_epoch: u64, to_epoch: u64) -> Self {
        fn id_get(s: &FieldMap) -> FieldMap {
            s.clone()
        }
        fn id_put(_s: &FieldMap, v: &FieldMap) -> FieldMap {
            v.clone()
        }
        Self::from_fns(name, from_epoch, to_epoch, id_get, id_put)
    }

    /// Creates a VWB projection lens over `projected` keys, preserving all complement keys in `s`.
    pub fn project_fields(
        name: impl Into<String>,
        from_epoch: u64,
        to_epoch: u64,
        projected: BTreeSet<String>,
    ) -> Self {
        Self {
            name: name.into(),
            from_epoch,
            to_epoch,
            kind: LensImpl::ProjectFields { projected },
        }
    }

    /// Creates a bijective field-rename lens (`old_name <-> new_name`).
    pub fn rename_field(
        name: impl Into<String>,
        from_epoch: u64,
        to_epoch: u64,
        old_name: impl Into<String>,
        new_name: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            from_epoch,
            to_epoch,
            kind: LensImpl::RenameField {
                old_name: old_name.into(),
                new_name: new_name.into(),
            },
        }
    }

    /// Creates a bijective exact integer shift lens (`get`: `x.wrapping_add(delta)`, `put`: `y.wrapping_sub(delta)`).
    pub fn affine_shift(
        name: impl Into<String>,
        from_epoch: u64,
        to_epoch: u64,
        field: impl Into<String>,
        delta: i128,
    ) -> Self {
        Self {
            name: name.into(),
            from_epoch,
            to_epoch,
            kind: LensImpl::AffineShift {
                field: field.into(),
                delta,
            },
        }
    }

    /// Forward projection `get: S -> V` from `Epoch N` to `Epoch N+1`.
    pub fn get(&self, source: &FieldMap) -> FieldMap {
        match &self.kind {
            LensImpl::Custom { get_fn, .. } => get_fn(source),
            LensImpl::ProjectFields { projected } => source
                .iter()
                .filter(|(k, _)| projected.contains(*k))
                .map(|(k, &v)| (k.clone(), v))
                .collect(),
            LensImpl::RenameField { old_name, new_name } => {
                let mut out = BTreeMap::new();
                for (k, &v) in source {
                    if k == old_name {
                        out.insert(new_name.clone(), v);
                    } else {
                        out.insert(k.clone(), v);
                    }
                }
                out
            }
            LensImpl::AffineShift { field, delta } => {
                let mut out = source.clone();
                if let Some(val) = out.get_mut(field) {
                    *val = val.wrapping_add(*delta);
                }
                out
            }
        }
    }

    /// Backward update `put: S -> V -> S` updating an `Epoch N` source with an `Epoch N+1` view.
    pub fn put(&self, source: &FieldMap, view: &FieldMap) -> FieldMap {
        match &self.kind {
            LensImpl::Custom { put_fn, .. } => put_fn(source, view),
            LensImpl::ProjectFields { projected } => {
                let mut out = BTreeMap::new();
                for (k, &v) in source {
                    if !projected.contains(k) {
                        out.insert(k.clone(), v);
                    }
                }
                for (k, &v) in view {
                    if projected.contains(k) {
                        out.insert(k.clone(), v);
                    }
                }
                out
            }
            LensImpl::RenameField { old_name, new_name } => {
                let mut out = BTreeMap::new();
                for (k, &v) in view {
                    if k == new_name {
                        out.insert(old_name.clone(), v);
                    } else {
                        out.insert(k.clone(), v);
                    }
                }
                out
            }
            LensImpl::AffineShift { field, delta } => {
                let mut out = view.clone();
                if let Some(val) = out.get_mut(field) {
                    *val = val.wrapping_sub(*delta);
                }
                out
            }
        }
    }
}

/// Specific Very-Well-Behaved (VWB) lens law violation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LensLawViolation {
    pub law: String,
    pub sample_index: usize,
    pub detail: String,
}

/// Verification summary for `GetPut`, `PutGet`, and `PutPut` lens laws.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LensLawReport {
    pub lens_name: String,
    pub samples_checked: usize,
    pub get_put_passed: bool,
    pub put_get_passed: bool,
    pub put_put_passed: bool,
    pub violations: Vec<LensLawViolation>,
}

impl LensLawReport {
    /// Returns `true` if and only if all three VWB laws (`GetPut`, `PutGet`, `PutPut`) passed.
    pub fn all_passed(&self) -> bool {
        self.get_put_passed
            && self.put_get_passed
            && self.put_put_passed
            && self.violations.is_empty()
    }
}

/// Verifies the three Very-Well-Behaved (VWB) lens laws on sample records:
/// - **GetPut**: `put(s, get(s)) == s`
/// - **PutGet**: `get(put(s, v)) == v`
/// - **PutPut**: `put(put(s, v1), v2) == put(s, v2)`
///
/// If `sample_views` is empty, candidate views are derived by applying `lens.get(&rec.fields)`
/// to each sample record in `sample_records`.
pub fn verify_vwb_lens_laws(
    lens: &SchemaLens,
    sample_records: &[Record4D],
    sample_views: &[FieldMap],
) -> LensLawReport {
    let derived_views: Vec<FieldMap> = if sample_views.is_empty() {
        sample_records.iter().map(|r| lens.get(&r.fields)).collect()
    } else {
        sample_views.to_vec()
    };

    let mut get_put_passed = true;
    let mut put_get_passed = true;
    let mut put_put_passed = true;
    let mut violations = Vec::new();

    for (idx, rec) in sample_records.iter().enumerate() {
        let s = &rec.fields;

        // Law 1: GetPut — put(s, get(s)) == s
        let v_from_s = lens.get(s);
        let s_roundtrip = lens.put(s, &v_from_s);
        if s_roundtrip != *s {
            get_put_passed = false;
            violations.push(LensLawViolation {
                law: "GetPut".to_owned(),
                sample_index: idx,
                detail: format!(
                    "entity '{}' violated GetPut: put(s, get(s)) != s",
                    rec.entity_id
                ),
            });
        }

        // Law 2: PutGet — get(put(s, v)) == v
        for (v_idx, v) in derived_views.iter().enumerate() {
            let s_updated = lens.put(s, v);
            let v_roundtrip = lens.get(&s_updated);
            if v_roundtrip != *v {
                put_get_passed = false;
                violations.push(LensLawViolation {
                    law: "PutGet".to_owned(),
                    sample_index: idx,
                    detail: format!(
                        "entity '{}' with view[{v_idx}] violated PutGet: get(put(s, v)) != v",
                        rec.entity_id
                    ),
                });
            }
        }

        // Law 3: PutPut — put(put(s, v1), v2) == put(s, v2)
        for (v1_idx, v1) in derived_views.iter().enumerate() {
            let after_v1 = lens.put(s, v1);
            for (v2_idx, v2) in derived_views.iter().enumerate() {
                let sequential = lens.put(&after_v1, v2);
                let direct = lens.put(s, v2);
                if sequential != direct {
                    put_put_passed = false;
                    violations.push(LensLawViolation {
                        law: "PutPut".to_owned(),
                        sample_index: idx,
                        detail: format!(
                            "entity '{}' with views[{v1_idx},{v2_idx}] violated PutPut: put(put(s, v1), v2) != put(s, v2)",
                            rec.entity_id
                        ),
                    });
                }
            }
        }
    }

    LensLawReport {
        lens_name: lens.name.clone(),
        samples_checked: sample_records.len(),
        get_put_passed,
        put_get_passed,
        put_put_passed,
        violations,
    }
}

/// Hard-block and validation errors returned by `RainbowEpochRouter`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationError {
    /// Hard block: entity is pinned in-flight and cannot migrate.
    PinnedInFlightBlocked { entity_id: String, epoch_id: u64 },
    /// Hard block: entity is in Belnap `Unknown(⊥)` pending state and cannot prematurely migrate.
    UnknownPendingBlocked { entity_id: String, epoch_id: u64 },
    /// Target epoch must be strictly greater than original epoch.
    InvalidEpochOrder { epoch_n: u64, epoch_n_plus_1: u64 },
    /// Record's `epoch_id` does not match the router's source `Epoch N`.
    EpochMismatch {
        entity_id: String,
        expected_epoch: u64,
        actual_epoch: u64,
    },
    /// Schema diff detected one or more breaking changes.
    BreakingSchemaDiff(SchemaDiffReport),
    /// Bidirectional `SchemaLens` failed VWB lens laws (`GetPut`, `PutGet`, `PutPut`).
    LensLawFailure(LensLawReport),
    /// Post-migration semantic digest or invariant projection drifted unexpectedly (`E-MIG-SEMANTIC-DRIFT`).
    SemanticDrift {
        code: String,
        entity_id: String,
        before_digest: String,
        after_digest: String,
        detail: String,
    },
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PinnedInFlightBlocked {
                entity_id,
                epoch_id,
            } => write!(
                f,
                "hard block: entity '{entity_id}' is PinnedInFlight on epoch {epoch_id}"
            ),
            Self::UnknownPendingBlocked {
                entity_id,
                epoch_id,
            } => write!(
                f,
                "hard block: entity '{entity_id}' is UnknownPending (Belnap Unknown) on epoch {epoch_id}"
            ),
            Self::InvalidEpochOrder {
                epoch_n,
                epoch_n_plus_1,
            } => write!(
                f,
                "invalid epoch order: target epoch {epoch_n_plus_1} must be > source epoch {epoch_n}"
            ),
            Self::EpochMismatch {
                entity_id,
                expected_epoch,
                actual_epoch,
            } => write!(
                f,
                "epoch mismatch for '{entity_id}': expected epoch {expected_epoch}, found {actual_epoch}"
            ),
            Self::BreakingSchemaDiff(report) => write!(
                f,
                "breaking schema diff on '{}' ({} -> {}): {} violation(s)",
                report.schema_name,
                report.old_epoch,
                report.new_epoch,
                report.breaking_changes.len()
            ),
            Self::LensLawFailure(report) => write!(
                f,
                "VWB lens law failure for '{}': {} violation(s)",
                report.lens_name,
                report.violations.len()
            ),
            Self::SemanticDrift {
                code,
                entity_id,
                before_digest,
                after_digest,
                detail,
            } => write!(
                f,
                "[{code}] semantic drift on entity '{entity_id}': before={before_digest}, after={after_digest} ({detail})"
            ),
        }
    }
}

impl std::error::Error for MigrationError {}

/// Deterministic proof receipt emitted when a migration preserves post-migration
/// canonical digest and invariant semantics without drift.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticEquivalenceReceipt {
    pub entity_id: String,
    pub from_epoch: u64,
    pub to_epoch: u64,
    pub before_digest: String,
    pub restored_digest: String,
    pub after_digest: String,
    pub invariant_before: Option<i128>,
    pub invariant_after: Option<i128>,
}

/// Computes a deterministic, domain-separated BLAKE3 canonical digest over a `FieldMap`.
pub fn field_map_semantic_digest(fields: &FieldMap) -> String {
    let mut canonical = Vec::new();
    canonical.extend_from_slice(&(fields.len() as u64).to_le_bytes());
    for (key, val) in fields {
        canonical.extend_from_slice(&(key.len() as u64).to_le_bytes());
        canonical.extend_from_slice(key.as_bytes());
        canonical.extend_from_slice(&val.to_le_bytes());
    }
    crate::gftrec01_replay::blake3_hex("gift.mig.semantic_digest.v1", &canonical)
}

/// Verifies that migrating `before` (`Epoch N`) to `after` (`Epoch N+1`) via `lens`
/// preserves canonical state digest semantics on round-trip (`lens.put(before, after)`)
/// and preserves an optional domain invariant projector `invariant_fn`.
///
/// Emits `MigrationError::SemanticDrift` with diagnostic code `"E-MIG-SEMANTIC-DRIFT"`
/// if either the restored canonical digest or the projected invariant value diverges.
pub fn verify_migration_semantic_equivalence(
    before: &Record4D,
    after: &Record4D,
    lens: &SchemaLens,
    invariant_fn: Option<fn(&FieldMap) -> i128>,
) -> Result<SemanticEquivalenceReceipt, MigrationError> {
    let before_digest = field_map_semantic_digest(&before.fields);
    let after_digest = field_map_semantic_digest(&after.fields);
    let restored_fields = lens.put(&before.fields, &after.fields);
    let restored_digest = field_map_semantic_digest(&restored_fields);

    if restored_digest != before_digest {
        return Err(MigrationError::SemanticDrift {
            code: ERR_MIG_SEMANTIC_DRIFT.to_owned(),
            entity_id: before.entity_id.clone(),
            before_digest,
            after_digest: restored_digest,
            detail: format!(
                "round-trip digest mismatch across epoch {} -> {} via lens '{}'",
                before.epoch_id, after.epoch_id, lens.name
            ),
        });
    }

    let (invariant_before, invariant_after) = if let Some(project_invariant) = invariant_fn {
        let inv_before = project_invariant(&before.fields);
        let inv_after = project_invariant(&after.fields);
        if inv_before != inv_after {
            return Err(MigrationError::SemanticDrift {
                code: ERR_MIG_SEMANTIC_DRIFT.to_owned(),
                entity_id: before.entity_id.clone(),
                before_digest,
                after_digest,
                detail: format!(
                    "post-migration invariant drifted across epoch {} -> {}: before={inv_before}, after={inv_after}",
                    before.epoch_id, after.epoch_id
                ),
            });
        }
        (Some(inv_before), Some(inv_after))
    } else {
        (None, None)
    };

    Ok(SemanticEquivalenceReceipt {
        entity_id: before.entity_id.clone(),
        from_epoch: before.epoch_id,
        to_epoch: after.epoch_id,
        before_digest,
        restored_digest,
        after_digest,
        invariant_before,
        invariant_after,
    })
}

/// Verifies that a replayed post-migration record matches the deterministic canonical
/// digest of migrating `before` through `lens`, emitting `"E-MIG-SEMANTIC-DRIFT"` on
/// any unexpected post-migration state divergence.
pub fn verify_replay_migration_digest(
    before: &Record4D,
    replayed_after: &Record4D,
    lens: &SchemaLens,
) -> Result<String, MigrationError> {
    let expected_fields = lens.get(&before.fields);
    let expected_digest = field_map_semantic_digest(&expected_fields);
    let actual_digest = field_map_semantic_digest(&replayed_after.fields);
    if actual_digest != expected_digest {
        return Err(MigrationError::SemanticDrift {
            code: ERR_MIG_SEMANTIC_DRIFT.to_owned(),
            entity_id: before.entity_id.clone(),
            before_digest: expected_digest,
            after_digest: actual_digest,
            detail: format!(
                "replayed post-migration digest diverged for epoch {} -> {} via lens '{}'",
                before.epoch_id, replayed_after.epoch_id, lens.name
            ),
        });
    }
    Ok(actual_digest)
}

/// Result of migrating a `Clean` 4D record from `Epoch N` to `Epoch N+1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationOutcome {
    /// Original `Epoch N` record closed in system time (`system_to = Some(migration_system_time)`),
    /// preserving historical bitemporal auditability.
    pub closed_epoch_n: Record4D,
    /// Newly opened `Epoch N+1` record active from `migration_system_time`.
    pub active_epoch_n_plus_1: Record4D,
}

/// Summary of a guarded batch migration across multiple 4D records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchMigrationReport {
    pub migrated: BTreeMap<String, MigrationOutcome>,
    pub blocked: BTreeMap<String, MigrationError>,
}

/// 4D Bitemporal Rainbow Dual-Epoch Router (`Epoch N <-> Epoch N+1`).
#[derive(Clone, Debug)]
pub struct RainbowEpochRouter {
    epoch_n: u64,
    epoch_n_plus_1: u64,
    cutover_valid_time: i64,
    ledger: BTreeMap<String, Vec<Record4D>>,
}

impl RainbowEpochRouter {
    /// Constructs a new `RainbowEpochRouter` bridging `epoch_n` to `epoch_n_plus_1`
    /// at the valid-time boundary `cutover_valid_time`.
    pub fn new(
        epoch_n: u64,
        epoch_n_plus_1: u64,
        cutover_valid_time: i64,
    ) -> Result<Self, MigrationError> {
        if epoch_n_plus_1 <= epoch_n {
            return Err(MigrationError::InvalidEpochOrder {
                epoch_n,
                epoch_n_plus_1,
            });
        }
        Ok(Self {
            epoch_n,
            epoch_n_plus_1,
            cutover_valid_time,
            ledger: BTreeMap::new(),
        })
    }

    pub fn epoch_n(&self) -> u64 {
        self.epoch_n
    }

    pub fn epoch_n_plus_1(&self) -> u64 {
        self.epoch_n_plus_1
    }

    pub fn cutover_valid_time(&self) -> i64 {
        self.cutover_valid_time
    }

    /// Routes an event at `event_valid_time` for an entity with migration state `status`.
    ///
    /// - Late historical events (`event_valid_time < cutover_valid_time`) are strictly
    ///   routed under original `Epoch N`.
    /// - Entities in `PinnedInFlight` or `UnknownPending` remain pinned on `Epoch N`.
    /// - Post-cutover events (`event_valid_time >= cutover_valid_time`) on `Clean` entities
    ///   route to target `Epoch N+1`.
    pub fn route_event(
        &self,
        event_valid_time: i64,
        status: EntityMigrateState,
    ) -> EpochRouteDecision {
        if event_valid_time < self.cutover_valid_time {
            return EpochRouteDecision::OriginalEpochN(self.epoch_n);
        }
        match status {
            EntityMigrateState::Clean => EpochRouteDecision::TargetEpochNPlus1(self.epoch_n_plus_1),
            EntityMigrateState::PinnedInFlight | EntityMigrateState::UnknownPending => {
                EpochRouteDecision::PinnedOnEpochN {
                    epoch_id: self.epoch_n,
                    reason: status,
                }
            }
        }
    }

    /// Evaluates a late or current event against a specific `Record4D`, returning the epoch route.
    pub fn route_record(&self, record: &Record4D, event_valid_time: i64) -> EpochRouteDecision {
        self.route_event(event_valid_time, record.status)
    }

    /// Inserts a 4D record into the router's deterministic bitemporal ledger.
    pub fn insert_record(&mut self, record: Record4D) {
        self.ledger
            .entry(record.entity_id.clone())
            .or_default()
            .push(record);
    }

    /// Returns all bitemporal versions stored for `entity_id`.
    pub fn history(&self, entity_id: &str) -> &[Record4D] {
        self.ledger.get(entity_id).map_or(&[], Vec::as_slice)
    }

    /// Queries the active 4D record for `entity_id` at `(system_time, valid_time)`.
    pub fn query_4d(
        &self,
        entity_id: &str,
        system_time: i64,
        valid_time: i64,
    ) -> Option<&Record4D> {
        self.ledger
            .get(entity_id)?
            .iter()
            .rev()
            .find(|rec| rec.is_active_at(system_time, valid_time))
    }

    /// Migrates a single `Record4D` from `Epoch N` to `Epoch N+1` using `lens`.
    ///
    /// **Hard Block**: Refuses to migrate any entity in `PinnedInFlight` or `UnknownPending`,
    /// and rejects migrations whose round-trip canonical digest drifts (`E-MIG-SEMANTIC-DRIFT`).
    pub fn migrate_record(
        &mut self,
        record: &Record4D,
        migration_system_time: i64,
        lens: &SchemaLens,
    ) -> Result<MigrationOutcome, MigrationError> {
        self.migrate_record_checked(record, migration_system_time, lens, None)
            .map(|(outcome, _)| outcome)
    }

    /// Migrates a single `Record4D` from `Epoch N` to `Epoch N+1` using `lens`,
    /// enforcing both canonical round-trip digest preservation and `invariant_fn`
    /// before committing to the bitemporal ledger.
    pub fn migrate_record_with_invariant(
        &mut self,
        record: &Record4D,
        migration_system_time: i64,
        lens: &SchemaLens,
        invariant_fn: fn(&FieldMap) -> i128,
    ) -> Result<(MigrationOutcome, SemanticEquivalenceReceipt), MigrationError> {
        self.migrate_record_checked(record, migration_system_time, lens, Some(invariant_fn))
    }

    fn migrate_record_checked(
        &mut self,
        record: &Record4D,
        migration_system_time: i64,
        lens: &SchemaLens,
        invariant_fn: Option<fn(&FieldMap) -> i128>,
    ) -> Result<(MigrationOutcome, SemanticEquivalenceReceipt), MigrationError> {
        match record.status {
            EntityMigrateState::PinnedInFlight => {
                return Err(MigrationError::PinnedInFlightBlocked {
                    entity_id: record.entity_id.clone(),
                    epoch_id: record.epoch_id,
                });
            }
            EntityMigrateState::UnknownPending => {
                return Err(MigrationError::UnknownPendingBlocked {
                    entity_id: record.entity_id.clone(),
                    epoch_id: record.epoch_id,
                });
            }
            EntityMigrateState::Clean => {}
        }

        if record.epoch_id != self.epoch_n {
            return Err(MigrationError::EpochMismatch {
                entity_id: record.entity_id.clone(),
                expected_epoch: self.epoch_n,
                actual_epoch: record.epoch_id,
            });
        }

        let mut closed_epoch_n = record.clone();
        closed_epoch_n.system_to = Some(migration_system_time);

        // Preserve historical Epoch N slice if record started before cutover_valid_time.
        let mut historical_epoch_n = None;
        if record.valid_from < self.cutover_valid_time {
            let mut slice = record.clone();
            slice.system_from = migration_system_time;
            slice.system_to = None;
            slice.valid_to = Some(match record.valid_to {
                Some(end) => end.min(self.cutover_valid_time),
                None => self.cutover_valid_time,
            });
            historical_epoch_n = Some(slice);
        }

        let active_epoch_n_plus_1 = Record4D {
            entity_id: record.entity_id.clone(),
            epoch_id: self.epoch_n_plus_1,
            system_from: migration_system_time,
            system_to: None,
            valid_from: record.valid_from.max(self.cutover_valid_time),
            valid_to: record.valid_to,
            status: EntityMigrateState::Clean,
            fields: lens.get(&record.fields),
        };

        let receipt = verify_migration_semantic_equivalence(
            record,
            &active_epoch_n_plus_1,
            lens,
            invariant_fn,
        )?;

        let entry = self.ledger.entry(record.entity_id.clone()).or_default();
        entry.push(closed_epoch_n.clone());
        if let Some(hist) = historical_epoch_n {
            entry.push(hist);
        }
        entry.push(active_epoch_n_plus_1.clone());

        Ok((
            MigrationOutcome {
                closed_epoch_n,
                active_epoch_n_plus_1,
            },
            receipt,
        ))
    }

    /// Runs the full pre-migration gate:
    /// 1. Checks `diff_gift_schemas(old_schema, new_schema)` and aborts if `breaking == true`.
    /// 2. Checks `verify_vwb_lens_laws(lens, records, sample_views)` and aborts if any law fails.
    /// 3. Migrates all `Clean` records while hard-blocking `PinnedInFlight` and `UnknownPending`.
    pub fn guarded_migrate_batch(
        &mut self,
        old_schema: &SchemaManifest,
        new_schema: &SchemaManifest,
        lens: &SchemaLens,
        records: &[Record4D],
        sample_views: &[FieldMap],
        migration_system_time: i64,
    ) -> Result<BatchMigrationReport, MigrationError> {
        let diff = diff_gift_schemas(old_schema, new_schema);
        if diff.breaking {
            return Err(MigrationError::BreakingSchemaDiff(diff));
        }

        let law_report = verify_vwb_lens_laws(lens, records, sample_views);
        if !law_report.all_passed() {
            return Err(MigrationError::LensLawFailure(law_report));
        }

        let mut migrated = BTreeMap::new();
        let mut blocked = BTreeMap::new();

        for rec in records {
            match self.migrate_record(rec, migration_system_time, lens) {
                Ok(outcome) => {
                    migrated.insert(rec.entity_id.clone(), outcome);
                }
                Err(err) => {
                    blocked.insert(rec.entity_id.clone(), err);
                }
            }
        }

        Ok(BatchMigrationReport { migrated, blocked })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_clean_record(entity_id: &str, epoch_id: u64) -> Record4D {
        let mut fields = FieldMap::new();
        fields.insert("amount".to_owned(), 500);
        fields.insert("fee".to_owned(), 25);
        Record4D {
            entity_id: entity_id.to_owned(),
            epoch_id,
            system_from: 10,
            system_to: None,
            valid_from: 10,
            valid_to: None,
            status: EntityMigrateState::Clean,
            fields,
        }
    }

    fn total_balance_invariant(fields: &FieldMap) -> i128 {
        fields.values().copied().sum()
    }

    #[test]
    fn test_clean_rename_migration_preserves_semantic_digest_and_invariant() {
        let mut router = RainbowEpochRouter::new(1, 2, 50).expect("valid epoch order");
        let rec = sample_clean_record("acct-clean", 1);
        let lens = SchemaLens::rename_field("rename_amount", 1, 2, "amount", "amount_minor");

        let (outcome, receipt) = router
            .migrate_record_with_invariant(&rec, 100, &lens, total_balance_invariant)
            .expect("clean bijective rename must preserve digest and invariant");

        assert_eq!(receipt.entity_id, "acct-clean");
        assert_eq!(receipt.from_epoch, 1);
        assert_eq!(receipt.to_epoch, 2);
        assert_eq!(receipt.before_digest, receipt.restored_digest);
        assert_eq!(receipt.invariant_before, Some(525));
        assert_eq!(receipt.invariant_after, Some(525));
        assert_eq!(
            outcome.active_epoch_n_plus_1.fields.get("amount_minor"),
            Some(&500)
        );
        assert_eq!(router.history("acct-clean").len(), 3);

        let replayed_digest =
            verify_replay_migration_digest(&rec, &outcome.active_epoch_n_plus_1, &lens)
                .expect("untampered replay must match post-migration digest");
        assert_eq!(replayed_digest, receipt.after_digest);
    }

    #[test]
    fn test_drifting_lens_emits_e_mig_semantic_drift_and_blocks_ledger_write() {
        fn drifting_get(s: &FieldMap) -> FieldMap {
            let mut out = s.clone();
            if let Some(v) = out.get_mut("amount") {
                *v += 1;
            }
            out
        }
        fn identity_put(_s: &FieldMap, v: &FieldMap) -> FieldMap {
            v.clone()
        }

        let mut router = RainbowEpochRouter::new(1, 2, 50).expect("valid epoch order");
        let rec = sample_clean_record("acct-drift", 1);
        let drifting_lens = SchemaLens::from_fns("drifting_lens", 1, 2, drifting_get, identity_put);

        let err = router
            .migrate_record(&rec, 100, &drifting_lens)
            .expect_err("drifting lens must be rejected with E-MIG-SEMANTIC-DRIFT");

        assert!(err.to_string().contains(ERR_MIG_SEMANTIC_DRIFT));
        match err {
            MigrationError::SemanticDrift {
                code,
                entity_id,
                before_digest,
                after_digest,
                ..
            } => {
                assert_eq!(code, ERR_MIG_SEMANTIC_DRIFT);
                assert_eq!(entity_id, "acct-drift");
                assert_ne!(before_digest, after_digest);
            }
            other => panic!("expected SemanticDrift, got {other:?}"),
        }
        assert!(
            router.history("acct-drift").is_empty(),
            "drifting migration must not commit to the bitemporal ledger"
        );
    }

    #[test]
    fn test_invariant_drift_emits_e_mig_semantic_drift() {
        let mut router = RainbowEpochRouter::new(1, 2, 50).expect("valid epoch order");
        let rec = sample_clean_record("acct-inv-drift", 1);
        // Bijective affine shift passes VWB round-trip, but violates total-balance conservation.
        let shift_lens = SchemaLens::affine_shift("shift_amount", 1, 2, "amount", 10);

        let err = router
            .migrate_record_with_invariant(&rec, 100, &shift_lens, total_balance_invariant)
            .expect_err("invariant drift must emit E-MIG-SEMANTIC-DRIFT");

        assert!(err.to_string().contains(ERR_MIG_SEMANTIC_DRIFT));
        match err {
            MigrationError::SemanticDrift {
                code,
                entity_id,
                detail,
                ..
            } => {
                assert_eq!(code, ERR_MIG_SEMANTIC_DRIFT);
                assert_eq!(entity_id, "acct-inv-drift");
                assert!(detail.contains("before=525"));
                assert!(detail.contains("after=535"));
            }
            other => panic!("expected SemanticDrift, got {other:?}"),
        }
        assert!(router.history("acct-inv-drift").is_empty());
    }

    #[test]
    fn test_replay_tampered_post_migration_state_emits_e_mig_semantic_drift() {
        let mut router = RainbowEpochRouter::new(1, 2, 50).expect("valid epoch order");
        let rec = sample_clean_record("acct-replay", 1);
        let lens = SchemaLens::rename_field("rename_amount", 1, 2, "amount", "amount_minor");

        let outcome = router
            .migrate_record(&rec, 100, &lens)
            .expect("clean rename migration should succeed");

        let mut tampered_replay = outcome.active_epoch_n_plus_1.clone();
        tampered_replay
            .fields
            .insert("amount_minor".to_owned(), 999);

        let err = verify_replay_migration_digest(&rec, &tampered_replay, &lens)
            .expect_err("tampered replay state must emit E-MIG-SEMANTIC-DRIFT");

        assert!(err.to_string().contains(ERR_MIG_SEMANTIC_DRIFT));
        match err {
            MigrationError::SemanticDrift {
                code,
                entity_id,
                before_digest,
                after_digest,
                ..
            } => {
                assert_eq!(code, ERR_MIG_SEMANTIC_DRIFT);
                assert_eq!(entity_id, "acct-replay");
                assert_ne!(before_digest, after_digest);
            }
            other => panic!("expected SemanticDrift, got {other:?}"),
        }
    }
}
