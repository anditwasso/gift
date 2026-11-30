// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 2 Red-Team integration test suite for `gift-mem` (`RT-25` through `RT-28`).
//!
//! Directly exercises `gift_mem` public APIs (`bounded`, `perceus`, `place_trie`, `nll`,
//! `PerceusHeader`, `InitState`, `drop_plan`) against `spec/machine/redteam_64_manifest.json`
//! and `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`:
//! - `RT-25`: `StackBoundExceeded` (`E-MEM-STACK-BOUND`, `O-FAIL-CLOSED`)
//! - `RT-26`: `ZoneACowCloneDenied` (`E-MEM-PROMOTE-FORBIDDEN`, `O-FAIL-CLOSED`)
//! - `RT-27`: `NestedNonLifoFrozenView` (`NONE`, `O-PASS`)
//! - `RT-28`: `ZstLinearAcrossGfabi1` (`E-ABI-LINEAR-ZST-FORBIDDEN`, `O-FAIL-CLOSED`)

use gift_ir::diag::DiagCode;
use gift_mem::bounded::{BoundedMap, BoundedSet, BoundedVec, CapacityError};
use gift_mem::nll::{BasicBlock, BorrowCfg, BorrowChecker, BorrowError, BorrowKind, Stmt};
use gift_mem::perceus::{
    CowClonePolicy, DropOutcome, MutationStrategy, PerceusError, PerceusObject,
    RcState as PerceusRcState, Uniqueness,
};
use gift_mem::place_trie::{DropKind, InitState as TrieInitState, Place, PlaceError, PlaceTrie};
use gift_mem::{
    drop_plan, DropAction, DropSlot, DropStep, InitState, MemError, PerceusHeader,
    RcState as HeaderRcState, RC_ATOMIC_SAT_LIMIT,
};

/// RT-25 (`StackBoundExceeded`, `O-FAIL-CLOSED`, `E-MEM-STACK-BOUND`):
/// Zero-heap-allocation `BoundedVec`, `BoundedMap`, and `BoundedSet` enforce exact static
/// capacity bounds and fail closed with `CapacityError` without panicking or overflowing stack.
#[test]
fn rt_25_stack_bound_exceeded() {
    assert_eq!(DiagCode::EMemStackBound.as_str(), "E-MEM-STACK-BOUND");

    // 1. BoundedVec<u64, 4> rejects 5th push with CapacityError { capacity: 4, len: 4 }.
    let mut vec: BoundedVec<u64, 4> = BoundedVec::new();
    for i in 0..4u64 {
        vec.push(i * 10).expect("within static bound");
    }
    assert!(vec.is_full());
    assert_eq!(vec.remaining(), 0);
    assert_eq!(vec.push(99), Err(CapacityError::new(4, 4)));
    assert_eq!(vec.insert(0, 99), Err(CapacityError::new(4, 4)));
    assert_eq!(vec.len(), 4);

    // 2. BoundedMap<u32, u64, 4> rejects 5th distinct key while allowing in-place update.
    let mut map: BoundedMap<u32, u64, 4> = BoundedMap::new();
    for k in 0..4u32 {
        assert_eq!(map.insert(k, u64::from(k) + 1), Ok(None));
    }
    assert_eq!(map.insert(4, 5), Err(CapacityError::new(4, 4)));
    // Updating an existing key does not exceed static capacity.
    assert_eq!(map.insert(2, 200), Ok(Some(3)));

    // 3. BoundedSet<u32, 4> rejects 5th distinct element while allowing duplicate insert.
    let mut set: BoundedSet<u32, 4> = BoundedSet::new();
    for k in 10..14u32 {
        assert_eq!(set.insert(k), Ok(true));
    }
    assert_eq!(set.insert(10), Ok(false));
    assert_eq!(set.insert(14), Err(CapacityError::new(4, 4)));
}

/// RT-26 (`ZoneACowCloneDenied`, `O-FAIL-CLOSED`, `E-MEM-PROMOTE-FORBIDDEN`):
/// Under `never: CowClone` (Zone A default), mutating a shared `PerceusObject` or a deep
/// projection path with any shared prefix MUST fail closed with `PerceusError::ForbiddenCowClone`
/// (`E-MEM-PROMOTE-FORBIDDEN`).
#[test]
fn rt_26_zone_a_cow_clone_denied() {
    assert_eq!(
        DiagCode::EMemPromoteForbidden.as_str(),
        "E-MEM-PROMOTE-FORBIDDEN"
    );

    // Runtime PerceusObject check under `forbid_cow_clone = true`.
    let mut obj = PerceusObject::new_unique(101, 64, 8);
    assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));

    // Duplicating transitions to `Shared(2)`; mutating under Zone A MUST fail closed.
    assert_eq!(obj.dup(), Ok(PerceusRcState::Shared(2)));
    let err = obj
        .prepare_mutation(true)
        .expect_err("shared mutation under never: CowClone must fail closed");
    assert_eq!(err, PerceusError::ForbiddenCowClone);
    assert_eq!(err.diag_code(), Some(DiagCode::EMemPromoteForbidden));

    // Static deep-uniqueness zero-promotion law: any Shared prefix blocks in-place promotion.
    let path_err = CowClonePolicy::FORBID
        .check_path_mutation(&[Uniqueness::Unique, Uniqueness::Shared, Uniqueness::Unique])
        .expect_err("deep path with Shared prefix must fail under FORBID");
    assert_eq!(path_err, PerceusError::ForbiddenCowClone);
    assert_eq!(path_err.diag_code(), Some(DiagCode::EMemPromoteForbidden));

    // Contrast: Zone B/C (`CowClonePolicy::ALLOW`) permits explicit CoW clone fallback.
    assert_eq!(
        CowClonePolicy::ALLOW.check_path_mutation(&[Uniqueness::Unique, Uniqueness::Shared]),
        Ok(MutationStrategy::CowClone)
    );
    assert_eq!(obj.prepare_mutation(false), Ok(MutationStrategy::CowClone));
    assert_eq!(obj.state(), PerceusRcState::Unique);
}

/// RT-27 (`NestedNonLifoFrozenView`, `O-PASS`, `NONE`):
/// Nested `FrozenView` scopes released in non-LIFO order maintain write/drop protection
/// until `active_views` / `scoped_freeze_cnt` reaches `0`, then cleanly restore uniqueness
/// and Perceus `ReuseToken` eligibility.
#[test]
fn rt_27_nested_non_lifo_frozen_view() {
    // 1. PerceusObject nested non-LIFO FrozenViewToken lifecycle.
    let mut obj = PerceusObject::new_unique(202, 128, 16);
    assert!(obj.state().is_unique_mutable());

    let v1 = obj.enter_frozen_view().expect("enter v1");
    let v2 = obj.enter_frozen_view().expect("enter v2");
    let v3 = obj.enter_frozen_view().expect("enter v3");
    assert_eq!(
        obj.state(),
        PerceusRcState::Frozen {
            active_views: 3,
            base_rc: 1
        }
    );

    // Non-LIFO exit: release middle `v2` first, then outer `v1`.
    assert_eq!(
        obj.exit_frozen_view(v2),
        Ok(PerceusRcState::Frozen {
            active_views: 2,
            base_rc: 1
        })
    );
    assert_eq!(
        obj.prepare_mutation(false),
        Err(PerceusError::MutateWhileFrozen { active_views: 2 })
    );
    assert_eq!(
        obj.exit_frozen_view(v1),
        Ok(PerceusRcState::Frozen {
            active_views: 1,
            base_rc: 1
        })
    );
    assert_eq!(
        obj.drop_reuse(),
        Err(PerceusError::DropWhileFrozen { active_views: 1 })
    );

    // Releasing the last remaining view `v3` restores `Unique` and allows in-place reuse.
    assert_eq!(obj.exit_frozen_view(v3), Ok(PerceusRcState::Unique));
    assert!(obj.state().is_unique_mutable());
    assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));

    let reuse = obj
        .drop_reuse()
        .expect("drop_reuse after unfreeze succeeds")
        .expect("unique object yields ReuseToken");
    assert_eq!(reuse.alloc_id, 202);
    let reused_obj = reuse
        .try_reuse(64, 8)
        .expect("smaller compatible layout reuses slot");
    assert_eq!(reused_obj.state(), PerceusRcState::Unique);

    // 2. PerceusHeader `scoped_freeze_cnt` and `drop_plan` agreement.
    let mut hdr = PerceusHeader::new_unique();
    assert_eq!(hdr.acquire_scoped_freeze(), Ok(1));
    assert_eq!(hdr.acquire_scoped_freeze(), Ok(2));
    assert!(!hdr.is_unique_mutable());
    assert_eq!(
        drop_plan(&[DropSlot {
            local_id: 7,
            init_state: InitState::INIT,
            scoped_freeze_cnt: hdr.scoped_freeze_cnt,
        }]),
        vec![DropStep {
            local_id: 7,
            action: DropAction::RejectFrozen,
        }]
    );
    assert_eq!(hdr.release_scoped_freeze(), Ok(1));
    assert!(hdr.is_frozen());
    assert_eq!(hdr.release_scoped_freeze(), Ok(0));
    assert!(hdr.is_unique_mutable());
    assert_eq!(
        hdr.release_scoped_freeze(),
        Err(MemError::FreezeCountUnderflow)
    );
}

/// RT-28 (`ZstLinearAcrossGfabi1`, `O-FAIL-CLOSED`, `E-ABI-LINEAR-ZST-FORBIDDEN`):
/// Verifies late-erasure linear token tracking (`PlaceTrie` exact single-consumption,
/// `BorrowChecker` move-while-borrowed rejection, and `PerceusHeader` RC saturation safety)
/// so `ZstLinear` tokens cannot be duplicated or forged across `GFABI1`.
#[test]
fn rt_28_zst_linear_across_gfabi1_mem_invariants() {
    assert_eq!(
        DiagCode::EAbiLinearZstForbidden.as_str(),
        "E-ABI-LINEAR-ZST-FORBIDDEN"
    );

    // 1. PlaceTrie enforces exact single consumption (q = 1) of a linear token before erasure:
    //    moving it once marks it `Moved`; any second move/read (forgery) fails closed.
    let mut trie = PlaceTrie::new();
    trie.declare_local(0);
    let token_place = Place::local(0);
    trie.mark_init(&token_place).expect("init linear token");
    assert_eq!(trie.state_of(&token_place), Some(TrieInitState::Init));

    trie.mark_moved(&token_place).expect("consume linear token");
    assert_eq!(trie.state_of(&token_place), Some(TrieInitState::Moved));
    assert_eq!(
        trie.check_readable(&token_place),
        Err(PlaceError::UseAfterMove(token_place.clone()))
    );
    assert_eq!(
        trie.mark_moved(&token_place),
        Err(PlaceError::UseAfterMove(token_place))
    );

    // Conditional branch where only one branch consumes the token yields a conditional drop.
    let mut branch_a = PlaceTrie::new();
    branch_a.declare_local(1);
    branch_a.mark_init(&Place::local(1)).expect("init branch a");
    let mut branch_b = branch_a.clone();
    branch_b
        .mark_moved(&Place::local(1))
        .expect("consume in branch b");
    let joined = PlaceTrie::join_branches(&branch_a, &branch_b);
    let drops = joined.compute_lifo_drops();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].kind, DropKind::Conditional);

    // 2. Brandner 64-loan NLL rejects moving a linear place while an active borrow exists.
    let mut cfg = BorrowCfg::new(0);
    cfg.declare_local(0);
    cfg.declare_local(1);
    cfg.add_block(BasicBlock::new(
        0,
        vec![
            Stmt::Assign {
                place: Place::local(0),
            },
            Stmt::Borrow {
                holder: 1,
                place: Place::local(0),
                kind: BorrowKind::Shared,
            },
            Stmt::Move {
                place: Place::local(0),
            },
            Stmt::UseHolder { holder: 1 },
        ],
        vec![],
    ));
    let nll_errs = BorrowChecker::check(&cfg)
        .expect_err("moving a borrowed linear place must fail NLL check");
    assert!(
        nll_errs
            .iter()
            .any(|e| matches!(e, BorrowError::MutWhileBorrowed { .. }))
    );

    // 3. PerceusHeader RC saturation at `RC_ATOMIC_SAT_LIMIT` transitions permanently to Immortal.
    let mut sat = PerceusHeader::new_atomic(RC_ATOMIC_SAT_LIMIT - 1);
    sat.inc_rc();
    assert_eq!(sat.state(), HeaderRcState::Immortal);
    assert!(!sat.dec_rc());

    // PerceusObject also saturates cleanly at `u32::MAX` without wrapping.
    let mut obj = PerceusObject {
        alloc_id: 303,
        size_bytes: 16,
        align_bytes: 8,
        state: PerceusRcState::Shared(u32::MAX),
    };
    assert_eq!(obj.dec_rc(), Ok(DropOutcome::SaturatedNoOp));
}
