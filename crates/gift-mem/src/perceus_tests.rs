// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-mem::perceus`.

use super::*;

const fn frozen(active_views: u32, base_rc: u32) -> RcState {
    RcState::Frozen {
        active_views,
        base_rc,
    }
}

#[test]
fn nested_frozen_view_soundness_requires_zero_active_views() {
    let mut obj = PerceusObject::new_unique(42, 64, 8);
    assert!(obj.state().is_unique_mutable());
    let outer = obj.enter_frozen_view().expect("outer view succeeds");
    assert_eq!(obj.state(), frozen(1, 1));
    assert!(!obj.state().is_unique_mutable());
    assert_eq!(
        obj.prepare_mutation(false),
        Err(PerceusError::MutateWhileFrozen { active_views: 1 })
    );

    let inner = obj.enter_frozen_view().expect("inner view succeeds");
    assert_eq!(obj.state(), frozen(2, 1));
    assert_eq!(
        obj.exit_frozen_view(inner).expect("inner exit succeeds"),
        frozen(1, 1)
    );
    assert!(obj.state().is_frozen());
    assert!(!obj.state().is_unique_mutable());
    assert_eq!(
        obj.prepare_mutation(false),
        Err(PerceusError::MutateWhileFrozen { active_views: 1 })
    );
    assert_eq!(
        obj.drop_reuse(),
        Err(PerceusError::DropWhileFrozen { active_views: 1 })
    );

    assert_eq!(
        obj.exit_frozen_view(outer).expect("outer exit succeeds"),
        RcState::Unique
    );
    assert!(obj.state().is_unique_mutable());
    assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));
}

#[test]
fn nested_frozen_view_saturates_without_wrapping() {
    let mut obj = PerceusObject {
        alloc_id: 7,
        size_bytes: 32,
        align_bytes: 8,
        state: frozen(u32::MAX, 1),
    };
    let tok = obj.enter_frozen_view().expect("saturating enter succeeds");
    assert_eq!(obj.state().active_views(), u32::MAX);
    assert_eq!(
        obj.exit_frozen_view(tok)
            .expect("exit on saturated succeeds"),
        frozen(u32::MAX, 1)
    );
    assert!(obj.state().is_frozen());
}

#[test]
fn unique_in_place_reuse_and_shared_drop_reuse() {
    let mut unique_obj = PerceusObject::new_unique(100, 128, 16);
    let token = unique_obj
        .drop_reuse()
        .expect("drop_reuse on Unique succeeds")
        .expect("Unique yields Some(ReuseToken)");
    assert_eq!(
        token,
        ReuseToken {
            alloc_id: 100,
            size_bytes: 128,
            align_bytes: 16
        }
    );
    assert!(unique_obj.state().is_reclaimed());
    assert_eq!(unique_obj.drop_reuse(), Err(PerceusError::DoubleDrop));

    assert!(token.try_reuse(256, 16).is_none());
    let reused = token.try_reuse(64, 8).expect("compatible layout reuses");
    assert_eq!((reused.alloc_id, reused.state()), (100, RcState::Unique));

    let mut shared_obj = PerceusObject::new_unique(200, 64, 8);
    shared_obj.dup().expect("dup to rc=2");
    shared_obj.dup().expect("dup to rc=3");
    assert_eq!(shared_obj.state(), RcState::Shared(3));
    assert_eq!(
        (shared_obj.drop_reuse(), shared_obj.state()),
        (Ok(None), RcState::Shared(2))
    );
    assert_eq!(
        (shared_obj.drop_reuse(), shared_obj.state()),
        (Ok(None), RcState::Unique)
    );
    let final_tok = shared_obj
        .drop_reuse()
        .expect("final drop_reuse succeeds")
        .expect("last owner gets ReuseToken");
    assert_eq!(final_tok.alloc_id, 200);
}

#[test]
fn forbid_cow_clone_rejects_shared_and_allows_unique() {
    let mut obj = PerceusObject::new_unique(9, 48, 8);
    assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));
    obj.dup().expect("dup to Shared(2)");
    assert_eq!(obj.state(), RcState::Shared(2));
    let err = obj
        .prepare_mutation(true)
        .expect_err("forbid_cow_clone must reject shared mutation");
    assert_eq!(
        (err, err.diag_code()),
        (
            PerceusError::ForbiddenCowClone,
            Some(DiagCode::EMemPromoteForbidden)
        )
    );
    assert_eq!(obj.state(), RcState::Shared(2));

    assert_eq!(obj.prepare_mutation(false), Ok(MutationStrategy::CowClone));
    assert_eq!(obj.state(), RcState::Unique);
    assert_eq!(
        CowClonePolicy::FORBID.check_path_mutation(&[Uniqueness::Unique, Uniqueness::Unique]),
        Ok(MutationStrategy::InPlace)
    );
    assert_eq!(
        CowClonePolicy::FORBID.check_path_mutation(&[Uniqueness::Shared, Uniqueness::Unique]),
        Err(PerceusError::ForbiddenCowClone)
    );
    assert_eq!(
        CowClonePolicy::ALLOW.check_path_mutation(&[Uniqueness::Shared, Uniqueness::Unique]),
        Ok(MutationStrategy::CowClone)
    );
}

#[test]
fn frozen_shared_restores_shared_after_views_exit() {
    let mut obj = PerceusObject::new_unique(55, 32, 8);
    let tok = obj.enter_frozen_view().expect("freeze unique");
    obj.dup().expect("dup while frozen");
    assert_eq!(obj.state(), frozen(1, 2));
    assert_eq!(
        obj.prepare_mutation(true),
        Err(PerceusError::ForbiddenCowClone)
    );
    assert_eq!(obj.exit_frozen_view(tok), Ok(RcState::Shared(2)));
}
