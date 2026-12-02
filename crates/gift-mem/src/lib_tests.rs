// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-mem`.

use super::*;

#[test]
fn init_state_lattice_laws() {
    let all = [
        InitState::BOTTOM,
        InitState::INIT,
        InitState::UNINIT,
        InitState::MAYBE,
    ];
    for &a in &all {
        assert_eq!(a.join(a), a);
        assert_eq!(a.join(InitState::BOTTOM), a);
        assert_eq!(InitState::BOTTOM.join(a), a);
        assert_eq!(a.join(InitState::MAYBE), InitState::MAYBE);
        assert_eq!(InitState::MAYBE.join(a), InitState::MAYBE);
        for &b in &all {
            assert_eq!(a.join(b), b.join(a));
            for &c in &all {
                assert_eq!(a.join(b).join(c), a.join(b.join(c)));
            }
        }
    }
    assert_eq!(InitState::INIT.join(InitState::UNINIT), InitState::MAYBE);
    assert_eq!(InitState::from_flags(true, false), InitState::INIT);
    assert_eq!(InitState::from_flags(false, true), InitState::UNINIT);
    assert!(InitState::MAYBE.needs_drop_flag());
    assert!(!InitState::INIT.needs_drop_flag());
}

#[test]
fn perceus_header_tri_state_and_saturation() {
    let mut hdr = PerceusHeader::new_unique();
    assert_eq!(hdr.state(), RcState::Local(1));
    assert!(hdr.is_unique_mutable());

    hdr.inc_rc();
    assert_eq!(hdr.state(), RcState::Local(2));
    assert!(!hdr.is_unique_mutable());

    hdr.promote_to_atomic();
    assert_eq!(hdr.state(), RcState::Atomic(2));
    assert!(!hdr.dec_rc());
    assert_eq!(hdr.state(), RcState::Atomic(1));
    assert!(hdr.dec_rc());
    assert_eq!(hdr.state(), RcState::Atomic(0));

    let mut near_sat = PerceusHeader::new_atomic(RC_ATOMIC_SAT_LIMIT - 1);
    assert_eq!(near_sat.state(), RcState::Atomic(RC_ATOMIC_SAT_LIMIT - 1));
    near_sat.inc_rc();
    assert_eq!(near_sat.state(), RcState::Immortal);
    assert!(!near_sat.dec_rc());
    assert_eq!(near_sat.state(), RcState::Immortal);
}

#[test]
fn scoped_freeze_blocks_mutation_and_checks_bounds() {
    let mut hdr = PerceusHeader::new_unique();
    assert!(hdr.is_unique_mutable());
    assert_eq!(hdr.acquire_scoped_freeze(), Ok(1));
    assert!(hdr.is_frozen() && !hdr.is_unique_mutable());
    assert_eq!(hdr.release_scoped_freeze(), Ok(0));
    assert!(!hdr.is_frozen() && hdr.is_unique_mutable());
    assert_eq!(
        hdr.release_scoped_freeze(),
        Err(MemError::FreezeCountUnderflow)
    );
    hdr.scoped_freeze_cnt = u16::MAX;
    assert_eq!(
        hdr.acquire_scoped_freeze(),
        Err(MemError::FreezeCountOverflow)
    );
}

#[test]
fn drop_plan_emits_lifo_actions() {
    let slots = [
        DropSlot {
            local_id: 1,
            init_state: InitState::INIT,
            scoped_freeze_cnt: 0,
        },
        DropSlot {
            local_id: 2,
            init_state: InitState::UNINIT,
            scoped_freeze_cnt: 0,
        },
        DropSlot {
            local_id: 3,
            init_state: InitState::MAYBE,
            scoped_freeze_cnt: 0,
        },
        DropSlot {
            local_id: 4,
            init_state: InitState::INIT,
            scoped_freeze_cnt: 1,
        },
    ];
    assert_eq!(
        drop_plan(&slots),
        vec![
            DropStep {
                local_id: 4,
                action: DropAction::RejectFrozen
            },
            DropStep {
                local_id: 3,
                action: DropAction::ConditionalDropFlag
            },
            DropStep {
                local_id: 2,
                action: DropAction::NoOp
            },
            DropStep {
                local_id: 1,
                action: DropAction::StaticDrop
            },
        ]
    );
}
