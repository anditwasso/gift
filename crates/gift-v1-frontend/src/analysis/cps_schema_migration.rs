// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Zero-downtime schema evolution, typestate remapping, and persisted-CPS epoch migration.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Single tagged field definition within a [`SchemaVersion`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaField {
    pub tag: u32,
    pub name: String,
    pub ty: String,
    pub tombstoned: bool,
}

/// Immutable schema snapshot for a specific epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaVersion {
    pub epoch: u64,
    pub fields: BTreeMap<u32, SchemaField>,
}

/// Persisted continuation-passing-style (CPS) frame carrying tagged payload values
/// and a conserved total invariant across epoch boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedCpsFrame {
    pub frame_id: String,
    pub epoch: u64,
    pub typestate: String,
    pub payload: BTreeMap<u32, i128>,
    pub conserved_total: i128,
}

/// Deterministic epoch-to-epoch migration rule for persisted CPS frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationRule {
    pub from_epoch: u64,
    pub to_epoch: u64,
    pub state_remap: BTreeMap<String, String>,
    pub field_defaults: BTreeMap<u32, i128>,
    pub dropped_tags: BTreeSet<u32>,
}

/// Errors returned during schema evolution validation or CPS frame migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationError {
    EpochMismatch,
    TagReuseViolation,
    UnmappedTypestate,
    ConservationViolated { before: i128, after: i128 },
    TombstoneResurrection,
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EpochMismatch => write!(f, "epoch mismatch or non-monotonic epoch transition"),
            Self::TagReuseViolation => {
                write!(
                    f,
                    "incompatible tag type change or reuse of a tombstoned tag"
                )
            }
            Self::UnmappedTypestate => {
                write!(f, "typestate has no target mapping in migration rule")
            }
            Self::ConservationViolated { before, after } => write!(
                f,
                "conserved total violated during migration: before={before}, after={after}"
            ),
            Self::TombstoneResurrection => {
                write!(f, "tombstoned schema tag cannot be resurrected")
            }
        }
    }
}

impl std::error::Error for MigrationError {}

/// Validates that evolving from `old` to `new` preserves wire and semantic safety:
///
///   `new.epoch` must be strictly greater than `old.epoch`.
///
///   Every map key must match its [`SchemaField::tag`].
///
///   Tombstoned tags in `old` cannot be resurrected or reused with a different name/type.
///
///   Existing tags in `old` cannot change their type (`ty`) incompatibly in `new`.
pub fn validate_schema_evolution(
    old: &SchemaVersion,
    new: &SchemaVersion,
) -> Result<(), MigrationError> {
    if new.epoch <= old.epoch {
        return Err(MigrationError::EpochMismatch);
    }

    for (&map_tag, field) in &old.fields {
        if map_tag != field.tag {
            return Err(MigrationError::TagReuseViolation);
        }
    }
    for (&map_tag, field) in &new.fields {
        if map_tag != field.tag {
            return Err(MigrationError::TagReuseViolation);
        }
    }

    for (tag, old_field) in &old.fields {
        if let Some(new_field) = new.fields.get(tag) {
            if old_field.tombstoned {
                if !new_field.tombstoned {
                    if new_field.name == old_field.name && new_field.ty == old_field.ty {
                        return Err(MigrationError::TombstoneResurrection);
                    }
                    return Err(MigrationError::TagReuseViolation);
                }
                if new_field.name != old_field.name || new_field.ty != old_field.ty {
                    return Err(MigrationError::TagReuseViolation);
                }
            } else if new_field.ty != old_field.ty {
                return Err(MigrationError::TagReuseViolation);
            }
        }
    }

    Ok(())
}

fn sum_conserved_tags(payload: &BTreeMap<u32, i128>, conserved_tags: &[u32]) -> Option<i128> {
    let mut visited = BTreeSet::new();
    let mut sum: i128 = 0;
    for &tag in conserved_tags {
        if visited.insert(tag)
            && let Some(&value) = payload.get(&tag)
        {
            sum = sum.checked_add(value)?;
        }
    }
    Some(sum)
}

/// Migrates a persisted CPS frame from `rule.from_epoch` to `rule.to_epoch`:
///
///   Verifies epoch alignment and monotonic epoch progression.
///
///   Remaps `frame.typestate` via `rule.state_remap`.
///
///   Verifies the sum of `conserved_tags` equals `frame.conserved_total` before migration.
///
///   Strips `rule.dropped_tags` and populates missing tags from `rule.field_defaults`.
///
///   Verifies the sum of `conserved_tags` still equals `frame.conserved_total` after migration.
pub fn migrate_cps_frame(
    frame: &PersistedCpsFrame,
    rule: &MigrationRule,
    conserved_tags: &[u32],
) -> Result<PersistedCpsFrame, MigrationError> {
    if frame.epoch != rule.from_epoch || rule.to_epoch <= rule.from_epoch {
        return Err(MigrationError::EpochMismatch);
    }

    let next_typestate = rule
        .state_remap
        .get(&frame.typestate)
        .ok_or(MigrationError::UnmappedTypestate)?
        .clone();

    let before_sum = sum_conserved_tags(&frame.payload, conserved_tags).ok_or(
        MigrationError::ConservationViolated {
            before: frame.conserved_total,
            after: i128::MAX,
        },
    )?;
    if before_sum != frame.conserved_total {
        return Err(MigrationError::ConservationViolated {
            before: frame.conserved_total,
            after: before_sum,
        });
    }

    let mut next_payload = frame.payload.clone();
    for tag in &rule.dropped_tags {
        next_payload.remove(tag);
    }
    for (&tag, &default_value) in &rule.field_defaults {
        if !rule.dropped_tags.contains(&tag) {
            next_payload.entry(tag).or_insert(default_value);
        }
    }

    let after_sum = sum_conserved_tags(&next_payload, conserved_tags).ok_or(
        MigrationError::ConservationViolated {
            before: before_sum,
            after: i128::MAX,
        },
    )?;
    if after_sum != frame.conserved_total {
        return Err(MigrationError::ConservationViolated {
            before: before_sum,
            after: after_sum,
        });
    }

    Ok(PersistedCpsFrame {
        frame_id: frame.frame_id.clone(),
        epoch: rule.to_epoch,
        typestate: next_typestate,
        payload: next_payload,
        conserved_total: frame.conserved_total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(tag: u32, name: &str, ty: &str, tombstoned: bool) -> (u32, SchemaField) {
        (
            tag,
            SchemaField {
                tag,
                name: name.to_string(),
                ty: ty.to_string(),
                tombstoned,
            },
        )
    }

    #[test]
    fn clean_v1_to_v2_schema_and_cps_migration() {
        let v1 = SchemaVersion {
            epoch: 1,
            fields: BTreeMap::from([
                field(1, "source_balance", "i128", false),
                field(2, "dest_balance", "i128", false),
                field(3, "legacy_memo_code", "i128", false),
            ]),
        };

        let v2 = SchemaVersion {
            epoch: 2,
            fields: BTreeMap::from([
                field(1, "source_balance", "i128", false),
                field(2, "dest_balance", "i128", false),
                field(3, "legacy_memo_code", "i128", true),
                field(4, "escrow_balance", "i128", false),
                field(5, "audit_flag", "i128", false),
            ]),
        };

        assert_eq!(validate_schema_evolution(&v1, &v2), Ok(()));

        let frame_v1 = PersistedCpsFrame {
            frame_id: "cps-frame-001".to_string(),
            epoch: 1,
            typestate: "PendingSettlement".to_string(),
            payload: BTreeMap::from([(1, 750), (2, 250), (3, 99)]),
            conserved_total: 1000,
        };

        let rule = MigrationRule {
            from_epoch: 1,
            to_epoch: 2,
            state_remap: BTreeMap::from([(
                "PendingSettlement".to_string(),
                "EscrowReady".to_string(),
            )]),
            field_defaults: BTreeMap::from([(4, 0), (5, 1)]),
            dropped_tags: BTreeSet::from([3]),
        };

        let migrated = migrate_cps_frame(&frame_v1, &rule, &[1, 2, 4]).expect("clean migration");
        assert_eq!(migrated.frame_id, "cps-frame-001");
        assert_eq!(migrated.epoch, 2);
        assert_eq!(migrated.typestate, "EscrowReady");
        assert_eq!(migrated.conserved_total, 1000);
        assert_eq!(
            migrated.payload,
            BTreeMap::from([(1, 750), (2, 250), (4, 0), (5, 1)])
        );
    }

    #[test]
    fn rejects_tombstone_tag_reuse_and_resurrection() {
        let v1 = SchemaVersion {
            epoch: 1,
            fields: BTreeMap::from([
                field(1, "source_balance", "i128", false),
                field(2, "retired_fee", "i128", true),
            ]),
        };

        let reused = SchemaVersion {
            epoch: 2,
            fields: BTreeMap::from([
                field(1, "source_balance", "i128", false),
                field(2, "new_bonus", "i128", false),
            ]),
        };
        assert_eq!(
            validate_schema_evolution(&v1, &reused),
            Err(MigrationError::TagReuseViolation)
        );

        let resurrected = SchemaVersion {
            epoch: 2,
            fields: BTreeMap::from([
                field(1, "source_balance", "i128", false),
                field(2, "retired_fee", "i128", false),
            ]),
        };
        assert_eq!(
            validate_schema_evolution(&v1, &resurrected),
            Err(MigrationError::TombstoneResurrection)
        );

        let type_changed = SchemaVersion {
            epoch: 2,
            fields: BTreeMap::from([
                field(1, "source_balance", "u64", false),
                field(2, "retired_fee", "i128", true),
            ]),
        };
        assert_eq!(
            validate_schema_evolution(&v1, &type_changed),
            Err(MigrationError::TagReuseViolation)
        );

        let non_monotonic = SchemaVersion {
            epoch: 1,
            fields: v1.fields.clone(),
        };
        assert_eq!(
            validate_schema_evolution(&v1, &non_monotonic),
            Err(MigrationError::EpochMismatch)
        );
    }

    #[test]
    fn rejects_unmapped_typestate() {
        let frame = PersistedCpsFrame {
            frame_id: "cps-frame-002".to_string(),
            epoch: 1,
            typestate: "OrphanedState".to_string(),
            payload: BTreeMap::from([(1, 500), (2, 500)]),
            conserved_total: 1000,
        };

        let rule = MigrationRule {
            from_epoch: 1,
            to_epoch: 2,
            state_remap: BTreeMap::from([("Active".to_string(), "ActiveV2".to_string())]),
            field_defaults: BTreeMap::new(),
            dropped_tags: BTreeSet::new(),
        };

        assert_eq!(
            migrate_cps_frame(&frame, &rule, &[1, 2]),
            Err(MigrationError::UnmappedTypestate)
        );
    }

    #[test]
    fn rejects_conservation_violation_before_and_after_migration() {
        let valid_frame = PersistedCpsFrame {
            frame_id: "cps-frame-003".to_string(),
            epoch: 1,
            typestate: "Open".to_string(),
            payload: BTreeMap::from([(1, 600), (2, 400)]),
            conserved_total: 1000,
        };

        // Dropping a conserved tag with non-zero balance breaks conservation after migration.
        let drop_conserved_rule = MigrationRule {
            from_epoch: 1,
            to_epoch: 2,
            state_remap: BTreeMap::from([("Open".to_string(), "OpenV2".to_string())]),
            field_defaults: BTreeMap::new(),
            dropped_tags: BTreeSet::from([2]),
        };
        assert_eq!(
            migrate_cps_frame(&valid_frame, &drop_conserved_rule, &[1, 2]),
            Err(MigrationError::ConservationViolated {
                before: 1000,
                after: 600,
            })
        );

        // Adding a non-zero default on a conserved tag breaks conservation after migration.
        let inflate_conserved_rule = MigrationRule {
            from_epoch: 1,
            to_epoch: 2,
            state_remap: BTreeMap::from([("Open".to_string(), "OpenV2".to_string())]),
            field_defaults: BTreeMap::from([(3, 50)]),
            dropped_tags: BTreeSet::new(),
        };
        assert_eq!(
            migrate_cps_frame(&valid_frame, &inflate_conserved_rule, &[1, 2, 3]),
            Err(MigrationError::ConservationViolated {
                before: 1000,
                after: 1050,
            })
        );

        // Pre-existing conservation mismatch is also rejected.
        let corrupt_frame = PersistedCpsFrame {
            frame_id: "cps-frame-004".to_string(),
            epoch: 1,
            typestate: "Open".to_string(),
            payload: BTreeMap::from([(1, 600), (2, 350)]),
            conserved_total: 1000,
        };
        let clean_rule = MigrationRule {
            from_epoch: 1,
            to_epoch: 2,
            state_remap: BTreeMap::from([("Open".to_string(), "OpenV2".to_string())]),
            field_defaults: BTreeMap::new(),
            dropped_tags: BTreeSet::new(),
        };
        assert_eq!(
            migrate_cps_frame(&corrupt_frame, &clean_rule, &[1, 2]),
            Err(MigrationError::ConservationViolated {
                before: 1000,
                after: 950,
            })
        );
    }
}
