// SPDX-License-Identifier: MPL-2.0
use gift_mk_epoch_lens::*;
use gift_tcb_core::EvidenceLevel;

struct SchemaV1;
struct SchemaV2;
const CONS: [u8; 32] = [0xA5; 32];

#[test]
fn valid_migration_produces_proven_receipt() {
    let tr = [
        TagTransition::Map { from: 1, to: 1 },
        TagTransition::Tombstone { tag: 2 },
        TagTransition::Map { from: 3, to: 4 },
    ];
    let lens = EpochLens::<SchemaV1, SchemaV2>::new(
        1,
        2,
        &[1, 2, 3],
        &[0],
        &[1, 4, 5],
        &[0, 2],
        &tr,
        CONS,
        CONS,
    );
    let verdict = lens.verify().expect("valid epoch migration");
    assert_eq!(verdict.receipt.mk_id(), MK_ID);
    assert_eq!(verdict.evidence(), EvidenceLevel::Proven);
    assert_eq!(verdict.mapped_count, 2);
    assert_eq!(verdict.tombstoned_count, 1);
}

#[test]
fn rejects_reused_tombstone_tag() {
    let tr = [TagTransition::Map { from: 1, to: 1 }];
    let lens =
        EpochLens::<SchemaV1, SchemaV2>::new(1, 2, &[1], &[9], &[1, 9], &[9], &tr, CONS, CONS);
    assert_eq!(lens.verify(), Err(EpochLensError::TombstoneReused(9)));
}

#[test]
fn rejects_non_monotonic_epoch() {
    let tr = [TagTransition::Map { from: 1, to: 1 }];
    let eq = EpochLens::<SchemaV1, SchemaV2>::new(3, 3, &[1], &[], &[1], &[], &tr, CONS, CONS);
    assert_eq!(
        eq.verify(),
        Err(EpochLensError::NonMonotonicEpoch { v1: 3, v2: 3 })
    );
    let rev = EpochLens::<SchemaV1, SchemaV2>::new(4, 2, &[1], &[], &[1], &[], &tr, CONS, CONS);
    assert_eq!(
        rev.verify(),
        Err(EpochLensError::NonMonotonicEpoch { v1: 4, v2: 2 })
    );
}

#[test]
fn rejects_unmapped_tag_and_conservation_mismatch() {
    let tr = [TagTransition::Map { from: 1, to: 1 }];
    let unmapped =
        EpochLens::<SchemaV1, SchemaV2>::new(1, 2, &[1, 2], &[], &[1], &[], &tr, CONS, CONS);
    assert_eq!(unmapped.verify(), Err(EpochLensError::UnmappedV1Tag(2)));
    let bad_hash =
        EpochLens::<SchemaV1, SchemaV2>::new(1, 2, &[1], &[], &[1], &[], &tr, CONS, [0x5A; 32]);
    assert_eq!(
        bad_hash.verify(),
        Err(EpochLensError::ConservationHashMismatch)
    );
}
