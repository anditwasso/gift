#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use gift_author_kernel::epoch_migration_4d::{
    BreakingChange, EntityMigrateState, EpochRouteDecision, FieldMap, FieldSchema, MigrationError,
    NumericBound, RainbowEpochRouter, Record4D, SchemaLens, SchemaManifest, diff_gift_schemas,
    verify_vwb_lens_laws,
};

fn sample_record(
    entity_id: &str,
    epoch_id: u64,
    valid_from: i64,
    status: EntityMigrateState,
    amount_cents: i128,
    tier: i128,
) -> Record4D {
    let mut fields = BTreeMap::new();
    fields.insert("amount_cents".to_owned(), amount_cents);
    fields.insert("tier".to_owned(), tier);
    Record4D {
        entity_id: entity_id.to_owned(),
        epoch_id,
        system_from: 1_000,
        system_to: None,
        valid_from,
        valid_to: None,
        status,
        fields,
    }
}

fn base_manifest(epoch_id: u64) -> SchemaManifest {
    let mut active_fields = BTreeMap::new();
    active_fields.insert(
        "amount_cents".to_owned(),
        FieldSchema {
            tag: 1,
            numeric_bound: Some(NumericBound::new(0, 1_000_000)),
            required: true,
        },
    );
    active_fields.insert(
        "tier".to_owned(),
        FieldSchema {
            tag: 2,
            numeric_bound: Some(NumericBound::new(1, 5)),
            required: true,
        },
    );
    let mut tombstoned_tags = BTreeSet::new();
    tombstoned_tags.insert(7);
    SchemaManifest {
        schema_name: "OrderLedger".to_owned(),
        epoch_id,
        active_fields,
        tombstoned_tags,
    }
}

#[test]
fn gate34_late_historical_event_routes_strictly_to_epoch_n() {
    let mut router = RainbowEpochRouter::new(10, 11, 5_000).expect("valid dual-epoch router");
    let rec = sample_record("order-42", 10, 1_000, EntityMigrateState::Clean, 25_000, 2);

    // Late historical event (valid_time = 4_999 < cutover_valid_time = 5_000) MUST route to Epoch N (10).
    let late_route = router.route_record(&rec, 4_999);
    assert_eq!(late_route, EpochRouteDecision::OriginalEpochN(10));
    assert_eq!(late_route.epoch_id(), 10);

    // Post-cutover event on Clean entity routes to Epoch N+1 (11).
    let post_route = router.route_record(&rec, 5_000);
    assert_eq!(post_route, EpochRouteDecision::TargetEpochNPlus1(11));
    assert_eq!(post_route.epoch_id(), 11);

    // Even after migrating the Clean entity at system_time = 6_000, bitemporal 4D query
    // returns Epoch N for historical valid_time = 3_000 and Epoch N+1 for valid_time = 5_500.
    let lens = SchemaLens::affine_shift("amount_shift", 10, 11, "amount_cents", 100);
    let outcome = router
        .migrate_record(&rec, 6_000, &lens)
        .expect("clean record migrates");
    assert_eq!(outcome.closed_epoch_n.epoch_id, 10);
    assert_eq!(outcome.closed_epoch_n.system_to, Some(6_000));
    assert_eq!(outcome.active_epoch_n_plus_1.epoch_id, 11);
    assert_eq!(
        outcome.active_epoch_n_plus_1.fields.get("amount_cents"),
        Some(&25_100)
    );

    let hist = router
        .query_4d("order-42", 6_500, 3_000)
        .expect("historical slice remains queryable");
    assert_eq!(hist.epoch_id, 10);
    assert_eq!(hist.fields.get("amount_cents"), Some(&25_000));

    let current = router
        .query_4d("order-42", 6_500, 5_500)
        .expect("post-cutover slice active in epoch N+1");
    assert_eq!(current.epoch_id, 11);
    assert_eq!(current.fields.get("amount_cents"), Some(&25_100));
}

#[test]
fn gate34_unknown_pending_and_pinned_entities_hard_blocked_from_migration() {
    let mut router = RainbowEpochRouter::new(10, 11, 5_000).expect("valid dual-epoch router");
    let lens = SchemaLens::identity("id_lens", 10, 11);

    // Belnap Unknown(⊥) entity MUST be hard-blocked from migration and pinned on Epoch N.
    let unknown_rec = sample_record(
        "order-unknown-bot",
        10,
        5_100,
        EntityMigrateState::UnknownPending,
        12_000,
        1,
    );
    assert_eq!(
        router.route_record(&unknown_rec, 5_500),
        EpochRouteDecision::PinnedOnEpochN {
            epoch_id: 10,
            reason: EntityMigrateState::UnknownPending,
        }
    );
    let err_unknown = router
        .migrate_record(&unknown_rec, 6_000, &lens)
        .expect_err("UnknownPending must be hard-blocked");
    assert_eq!(
        err_unknown,
        MigrationError::UnknownPendingBlocked {
            entity_id: "order-unknown-bot".to_owned(),
            epoch_id: 10,
        }
    );

    // PinnedInFlight entity MUST also be hard-blocked from migration and pinned on Epoch N.
    let pinned_rec = sample_record(
        "order-pinned-cps",
        10,
        5_200,
        EntityMigrateState::PinnedInFlight,
        88_000,
        3,
    );
    assert_eq!(
        router.route_record(&pinned_rec, 5_600),
        EpochRouteDecision::PinnedOnEpochN {
            epoch_id: 10,
            reason: EntityMigrateState::PinnedInFlight,
        }
    );
    let err_pinned = router
        .migrate_record(&pinned_rec, 6_000, &lens)
        .expect_err("PinnedInFlight must be hard-blocked");
    assert_eq!(
        err_pinned,
        MigrationError::PinnedInFlightBlocked {
            entity_id: "order-pinned-cps".to_owned(),
            epoch_id: 10,
        }
    );
}

#[test]
fn gate35_vwb_lens_laws_getput_putget_putput_pass_and_detect_violations() {
    let samples = vec![
        sample_record("e1", 10, 1_000, EntityMigrateState::Clean, 1_000, 1),
        sample_record("e2", 10, 2_000, EntityMigrateState::Clean, 5_000, 4),
    ];

    // 1. Valid VWB projection lens passes GetPut, PutGet, and PutPut.
    let mut projected = BTreeSet::new();
    projected.insert("amount_cents".to_owned());
    let proj_lens = SchemaLens::project_fields("project_amount", 10, 11, projected);

    let mut v1 = FieldMap::new();
    v1.insert("amount_cents".to_owned(), 7_777);
    let mut v2 = FieldMap::new();
    v2.insert("amount_cents".to_owned(), 9_999);

    let proj_report = verify_vwb_lens_laws(&proj_lens, &samples, &[v1, v2]);
    assert!(proj_report.get_put_passed);
    assert!(proj_report.put_get_passed);
    assert!(proj_report.put_put_passed);
    assert!(proj_report.all_passed());

    // 2. Valid VWB field-rename lens passes all three laws on derived views.
    let rename_lens =
        SchemaLens::rename_field("rename_amount", 10, 11, "amount_cents", "total_cents");
    let rename_report = verify_vwb_lens_laws(&rename_lens, &samples, &[]);
    assert!(rename_report.all_passed());

    // 3. Broken lens violating GetPut / PutGet / PutPut is caught.
    fn broken_get(s: &FieldMap) -> FieldMap {
        s.clone()
    }
    fn broken_put(s: &FieldMap, v: &FieldMap) -> FieldMap {
        let mut out = s.clone();
        if let (Some(&old_amt), Some(&new_amt)) = (s.get("amount_cents"), v.get("amount_cents")) {
            // Accumulating instead of overwriting violates GetPut, PutGet, and PutPut.
            out.insert("amount_cents".to_owned(), old_amt + new_amt);
        }
        out
    }
    let bad_lens = SchemaLens::from_fns("broken_accum", 10, 11, broken_get, broken_put);
    let bad_report = verify_vwb_lens_laws(&bad_lens, &samples, &[]);
    assert!(!bad_report.all_passed());
    assert!(!bad_report.get_put_passed);
    assert!(!bad_report.put_get_passed);
    assert!(!bad_report.put_put_passed);
    assert!(!bad_report.violations.is_empty());
}

#[test]
fn gate35_diff_gift_schemas_flags_tombstone_reuse_removed_field_and_narrowed_bound() {
    let old = base_manifest(10);

    // 1. Reused tombstone tag (tag 7 was tombstoned in `old`) MUST be flagged as breaking.
    let mut reused_tomb = base_manifest(11);
    reused_tomb.active_fields.insert(
        "legacy_discount".to_owned(),
        FieldSchema {
            tag: 7,
            numeric_bound: Some(NumericBound::new(0, 100)),
            required: false,
        },
    );
    let tomb_report = diff_gift_schemas(&old, &reused_tomb);
    assert!(tomb_report.breaking);
    assert!(tomb_report.breaking_changes.contains(
        &BreakingChange::ReusedTombstoneTag {
            field_name: "legacy_discount".to_owned(),
            tag: 7,
        }
    ));

    // 2. Removed active field MUST be flagged as breaking.
    let mut removed_field = base_manifest(11);
    removed_field.active_fields.remove("tier");
    let removed_report = diff_gift_schemas(&old, &removed_field);
    assert!(removed_report.breaking);
    assert!(removed_report.breaking_changes.contains(
        &BreakingChange::RemovedActiveField {
            field_name: "tier".to_owned(),
            old_tag: 2,
        }
    ));

    // 3. Narrowed numeric bound MUST be flagged as breaking.
    let mut narrowed = base_manifest(11);
    narrowed.active_fields.get_mut("amount_cents").unwrap().numeric_bound =
        Some(NumericBound::new(0, 500_000));
    let narrowed_report = diff_gift_schemas(&old, &narrowed);
    assert!(narrowed_report.breaking);
    assert!(narrowed_report.breaking_changes.contains(
        &BreakingChange::NarrowedNumericBound {
            field_name: "amount_cents".to_owned(),
            old_bound: Some(NumericBound::new(0, 1_000_000)),
            new_bound: NumericBound::new(0, 500_000),
        }
    ));

    // 4. Backward-compatible evolution (widened bound + optional field with fresh tag) is non-breaking.
    let mut compatible = base_manifest(11);
    compatible.active_fields.get_mut("amount_cents").unwrap().numeric_bound =
        Some(NumericBound::new(0, 10_000_000));
    compatible.active_fields.insert(
        "coupon_bps".to_owned(),
        FieldSchema {
            tag: 9,
            numeric_bound: Some(NumericBound::new(0, 10_000)),
            required: false,
        },
    );
    let compat_report = diff_gift_schemas(&old, &compatible);
    assert!(!compat_report.breaking);
    assert!(compat_report.breaking_changes.is_empty());
    assert_eq!(compat_report.non_breaking_changes.len(), 2);
}

#[test]
fn gate35_guarded_batch_migration_blocks_breaking_schema_and_isolates_unknown_entities() {
    let old = base_manifest(10);
    let mut breaking_new = base_manifest(11);
    breaking_new.active_fields.insert(
        "zombie_field".to_owned(),
        FieldSchema {
            tag: 7, // Reuses tombstone tag 7
            numeric_bound: None,
            required: false,
        },
    );

    let records = vec![
        sample_record("clean-1", 10, 5_000, EntityMigrateState::Clean, 4_200, 2),
        sample_record(
            "unknown-1",
            10,
            5_000,
            EntityMigrateState::UnknownPending,
            9_900,
            1,
        ),
    ];

    let lens = SchemaLens::identity("id", 10, 11);
    let mut router = RainbowEpochRouter::new(10, 11, 5_000).expect("valid router");

    // Breaking schema diff blocks the entire batch migration before touching records.
    let err = router
        .guarded_migrate_batch(&old, &breaking_new, &lens, &records, &[], 7_000)
        .expect_err("breaking schema must abort batch migration");
    assert!(matches!(err, MigrationError::BreakingSchemaDiff(_)));

    // With a compatible schema, clean entity migrates while UnknownPending is hard-blocked.
    let compat_new = base_manifest(11);
    let batch = router
        .guarded_migrate_batch(&old, &compat_new, &lens, &records, &[], 7_000)
        .expect("compatible schema + VWB lens passes gate");
    assert!(batch.migrated.contains_key("clean-1"));
    assert!(!batch.migrated.contains_key("unknown-1"));
    assert_eq!(
        batch.blocked.get("unknown-1"),
        Some(&MigrationError::UnknownPendingBlocked {
            entity_id: "unknown-1".to_owned(),
            epoch_id: 10,
        })
    );
}
