// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-mk-memir` (Gate 2 linear consumption, aliasing, independent stack recomputation, and Perceus reuse).

use gift_mk_memir::*;
use gift_tcb_core::EvidenceLevel;
use gift_tcb_core::mux_types::MuxFrameKind;

fn valid_cert() -> MemIrCertificate<'static> {
    MemIrCertificate {
        box1_resources: &[1, 2],
        cfg_paths: &[
            CfgPath {
                path_id: 0,
                box1_uses: &[1, 2],
            },
            CfgPath {
                path_id: 1,
                box1_uses: &[2, 1],
            },
        ],
        active_borrows: &[
            ActiveBorrow {
                borrow_id: 10,
                region_id: 1,
                kind: BorrowKind::Shared,
                start_pc: 0,
                end_pc: 4,
            },
            ActiveBorrow {
                borrow_id: 11,
                region_id: 1,
                kind: BorrowKind::Shared,
                start_pc: 2,
                end_pc: 6,
            },
            ActiveBorrow {
                borrow_id: 12,
                region_id: 1,
                kind: BorrowKind::Mutable,
                start_pc: 7,
                end_pc: 10,
            },
        ],
        stack_frame_bytes: MAX_STACK_FRAME_BYTES,
        reuse_tokens: &[ReuseTokenCheck {
            token_id: 1,
            source_size_bytes: 64,
            target_size_bytes: 64,
            source_align_bytes: 8,
            target_align_bytes: 8,
        }],
        cow_fallback_count: 0,
    }
}

#[test]
fn valid_memir_certificate_produces_proven_verdict() {
    let cert = valid_cert();
    let verdict = verify_memir(&cert).with_seq(3);
    assert!(verdict.is_accepted());
    assert_eq!(verdict.mk_id, MK_ID);
    assert_eq!(verdict.mk_id.get(), 2);
    assert_eq!(verdict.evidence, EvidenceLevel::Proven);
    assert_eq!(verdict.reject_reason, None);
    assert!(verdict.receipt.verify_payload(&verdict.witness_digest));
    assert_eq!(verdict.mux_header.channel, MUX_CHANNEL);
    assert_eq!(verdict.mux_header.kind, MuxFrameKind::Receipt);
    assert_eq!(verdict.mux_header.seq, 3);
    assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
}

#[test]
fn rejects_double_use_and_leak() {
    let mut double_use = valid_cert();
    double_use.cfg_paths = &[CfgPath {
        path_id: 1,
        box1_uses: &[1, 1, 2],
    }];
    assert_eq!(
        verify_memir(&double_use).reject_reason,
        Some(MemIrRejectReason::LinearResourceDoubleUse {
            resource_id: 1,
            path_id: 1,
            count: 2
        })
    );

    let mut leak = valid_cert();
    leak.cfg_paths = &[CfgPath {
        path_id: 2,
        box1_uses: &[1],
    }];
    assert_eq!(
        verify_memir(&leak).reject_reason,
        Some(MemIrRejectReason::LinearResourceLeak {
            resource_id: 2,
            path_id: 2
        })
    );
}

#[test]
fn rejects_stack_over_16kib_aliasing_and_reuse_mismatch() {
    let mut big_stack = valid_cert();
    big_stack.stack_frame_bytes = MAX_STACK_FRAME_BYTES + 1;
    assert_eq!(
        verify_memir(&big_stack).reject_reason,
        Some(MemIrRejectReason::StackFrameExceedsBound {
            bytes: 16_385,
            limit: 16_384
        })
    );

    let mut alias = valid_cert();
    alias.active_borrows = &[
        ActiveBorrow {
            borrow_id: 20,
            region_id: 5,
            kind: BorrowKind::Shared,
            start_pc: 0,
            end_pc: 5,
        },
        ActiveBorrow {
            borrow_id: 21,
            region_id: 5,
            kind: BorrowKind::Mutable,
            start_pc: 5,
            end_pc: 9,
        },
    ];
    assert_eq!(
        verify_memir(&alias).reject_reason,
        Some(MemIrRejectReason::MutableAliasing {
            region_id: 5,
            first_borrow: 20,
            second_borrow: 21
        })
    );

    let mut bad_reuse = valid_cert();
    bad_reuse.reuse_tokens = &[ReuseTokenCheck {
        token_id: 9,
        source_size_bytes: 64,
        target_size_bytes: 32,
        source_align_bytes: 8,
        target_align_bytes: 8,
    }];
    assert_eq!(
        verify_memir(&bad_reuse).reject_reason,
        Some(MemIrRejectReason::ReuseTokenMismatch { token_id: 9 })
    );
}

#[test]
fn rejects_tampered_underreported_stack_frame_bytes_p0_02() {
    // valid_cert() declares 2 Box1 resources (16B) + 3 borrows (24B) + 1 reuse (64B) + 8B path = 112B.
    // Tampering stack_frame_bytes down to 32B must be caught fail-closed.
    let mut tampered = valid_cert();
    tampered.stack_frame_bytes = 32;
    let verdict = verify_memir(&tampered);
    assert!(!verdict.is_accepted());
    assert_eq!(verdict.evidence, EvidenceLevel::Trust);
    assert_eq!(
        verdict.reject_reason,
        Some(MemIrRejectReason::TamperedStackFrameBound {
            claimed_bytes: 32,
            recomputed_min_bytes: recompute_min_stack_bytes(&tampered),
        })
    );

    // Call-graph frame recomputation: entry (fn 1) -> leaf (fn 2).
    // entry: 16B prologue + [64, 32] locals + 2*8 spills + 3*8 borrows = 152B.
    // leaf:  16B prologue + [128] locals + 1*8 spills + 0 borrows = 152B.
    // Total call-depth stack = 304B.
    let frames = [
        MemIrFrameSpec {
            fn_id: 1,
            local_slot_bytes: &[64, 32],
            spill_slots: 2,
            callee_ids: &[2],
            claimed_frame_bytes: 152,
        },
        MemIrFrameSpec {
            fn_id: 2,
            local_slot_bytes: &[128],
            spill_slots: 1,
            callee_ids: &[],
            claimed_frame_bytes: 152,
        },
    ];

    let mut honest_cert = valid_cert();
    honest_cert.stack_frame_bytes = 304;
    let ok_verdict = verify_memir_with_frames(&honest_cert, &frames, 1);
    assert!(ok_verdict.is_accepted());
    assert_eq!(ok_verdict.evidence, EvidenceLevel::Proven);

    // Tamper certificate's self-reported stack_frame_bytes below call-graph recomputed 304B.
    let mut tampered_call_depth = valid_cert();
    tampered_call_depth.stack_frame_bytes = 200;
    let bad_verdict = verify_memir_with_frames(&tampered_call_depth, &frames, 1);
    assert!(!bad_verdict.is_accepted());
    assert_eq!(
        bad_verdict.reject_reason,
        Some(MemIrRejectReason::TamperedStackFrameBound {
            claimed_bytes: 200,
            recomputed_min_bytes: 304,
        })
    );

    // Tamper leaf's claimed_frame_bytes below its own local+spill recomputation (152B).
    let tampered_leaf_frames = [
        frames[0],
        MemIrFrameSpec {
            fn_id: 2,
            local_slot_bytes: &[128],
            spill_slots: 1,
            callee_ids: &[],
            claimed_frame_bytes: 64,
        },
    ];
    let bad_leaf = verify_memir_with_frames(&honest_cert, &tampered_leaf_frames, 1);
    assert!(!bad_leaf.is_accepted());
    assert_eq!(
        bad_leaf.reject_reason,
        Some(MemIrRejectReason::TamperedStackFrameBound {
            claimed_bytes: 64,
            recomputed_min_bytes: 152,
        })
    );
}
