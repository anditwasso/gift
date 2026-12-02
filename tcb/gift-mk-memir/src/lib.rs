//! Gate 2: L1-MemIR linear consumption, aliasing, stack-bound, and Perceus reuse verifier.
//!
//! Checks:
//! 1. Every declared linear `Box1` resource has exact use-count == 1 on all CFG paths.
//! 2. Zero mutable aliasing between overlapping active borrows on the same region.
//! 3. Independent static stack-frame recomputation over slots, locals, and call depth,
//!    rejecting tampered self-reported `stack_frame_bytes` and enforcing `<= 16_384` bytes (16 KiB).
//! 4. Perceus reuse token exact type-size and alignment match (plus zero `CowFallback`).

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

use gift_tcb_core::mux_types::{MuxChannelId, MuxFrameKind, MuxHeader};
use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 2 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(2) {
    Some(id) => id,
    None => loop {},
};

/// Dedicated Layer 0 multiplexer channel for Gate 2 (`gift-mk-memir`).
#[allow(clippy::empty_loop)]
pub const MUX_CHANNEL: MuxChannelId = match MuxChannelId::new(2) {
    Some(ch) => ch,
    None => loop {},
};

/// Hard static stack frame upper bound in bytes (16 KiB).
pub const MAX_STACK_FRAME_BYTES: u32 = 16_384;

/// Minimum bytes per declared linear `Box1` resource slot on the stack.
pub const BOX1_SLOT_BYTES: u32 = 8;

/// Minimum bytes per active borrow descriptor slot on the stack.
pub const BORROW_SLOT_BYTES: u32 = 8;

/// Minimum bytes per register spill slot on the stack.
pub const SPILL_SLOT_BYTES: u32 = 8;

/// Minimum frame prologue overhead (saved return address + frame pointer) in bytes.
pub const FRAME_PROLOGUE_BYTES: u32 = 16;

/// Maximum number of functions supported in no-alloc call-graph stack recomputation.
pub const MAX_CALL_GRAPH_FRAMES: usize = 64;

const WITNESS_DOMAIN_TAG: &[u8] = b"GIFT-MK-MEMIR-V1\0";
const FRAMES_WITNESS_DOMAIN_TAG: &[u8] = b"GIFT-MK-MEMIR-FRAMES-V1\0";

/// Control-flow graph path listing every linear `Box1` resource ID consumed along it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CfgPath<'a> {
    pub path_id: u32,
    pub box1_uses: &'a [u32],
}

/// Borrow mutability discipline audited for aliasing freedom.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BorrowKind {
    Shared = 0,
    Mutable = 1,
}

/// Active borrow live range `[start_pc, end_pc]` over a memory region.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActiveBorrow {
    pub borrow_id: u32,
    pub region_id: u32,
    pub kind: BorrowKind,
    pub start_pc: u32,
    pub end_pc: u32,
}

/// Perceus in-place reuse token layout obligation.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReuseTokenCheck {
    pub token_id: u32,
    pub source_size_bytes: u32,
    pub target_size_bytes: u32,
    pub source_align_bytes: u32,
    pub target_align_bytes: u32,
}

/// Per-function MemIR frame specification for independent call-graph stack recomputation.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MemIrFrameSpec<'a> {
    pub fn_id: u32,
    pub local_slot_bytes: &'a [u32],
    pub spill_slots: u32,
    pub callee_ids: &'a [u32],
    pub claimed_frame_bytes: u32,
}

/// Canonical L1-MemIR certificate submitted to Gate 2.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MemIrCertificate<'a> {
    pub box1_resources: &'a [u32],
    pub cfg_paths: &'a [CfgPath<'a>],
    pub active_borrows: &'a [ActiveBorrow],
    pub stack_frame_bytes: u32,
    pub reuse_tokens: &'a [ReuseTokenCheck],
    pub cow_fallback_count: u32,
}

/// Fail-closed rejection reason emitted by `verify_memir` and `verify_memir_with_frames`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum MemIrRejectReason {
    DuplicateLinearResource {
        resource_id: u32,
    },
    EmptyCfgPaths,
    UndeclaredLinearResource {
        resource_id: u32,
        path_id: u32,
    },
    LinearResourceLeak {
        resource_id: u32,
        path_id: u32,
    },
    LinearResourceDoubleUse {
        resource_id: u32,
        path_id: u32,
        count: u32,
    },
    InvalidBorrowSpan {
        borrow_id: u32,
    },
    MutableAliasing {
        region_id: u32,
        first_borrow: u32,
        second_borrow: u32,
    },
    StackFrameExceedsBound {
        bytes: u32,
        limit: u32,
    },
    TamperedStackFrameBound {
        claimed_bytes: u32,
        recomputed_min_bytes: u32,
    },
    RecursiveCallCycle {
        fn_id: u32,
    },
    UnknownCallee {
        caller_id: u32,
        callee_id: u32,
    },
    DuplicateFrameSpec {
        fn_id: u32,
    },
    FrameTableCapacityExceeded {
        count: usize,
        limit: usize,
    },
    ReuseTokenMismatch {
        token_id: u32,
    },
    ForbiddenCowFallback {
        count: u32,
    },
}

/// Attested Gate 2 verification verdict with SHA-256 witness digest and Layer 0 mux header.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MicrokernelVerdict {
    pub mk_id: MkId,
    pub evidence: EvidenceLevel,
    pub accepted: bool,
    pub reject_reason: Option<MemIrRejectReason>,
    pub witness_digest: [u8; 32],
    pub receipt: CoreReceipt,
    pub mux_header: MuxHeader,
}

impl MicrokernelVerdict {
    /// Returns `true` iff the L1-MemIR certificate passed all Gate 2 checks.
    #[must_use]
    pub const fn is_accepted(&self) -> bool {
        self.accepted
    }

    /// Attaches a Layer 0 multiplexer sequence number `seq` to this verdict.
    #[must_use]
    pub const fn with_seq(mut self, seq: u64) -> Self {
        self.mux_header.seq = seq;
        self
    }
}

fn recompute_min_stack_bytes_checked(cert: &MemIrCertificate<'_>) -> Option<u32> {
    let box1_bytes = u32::try_from(cert.box1_resources.len())
        .ok()?
        .checked_mul(BOX1_SLOT_BYTES)?;
    let borrow_bytes = u32::try_from(cert.active_borrows.len())
        .ok()?
        .checked_mul(BORROW_SLOT_BYTES)?;
    let mut reuse_bytes = 0u32;
    for tok in cert.reuse_tokens {
        let slot = tok.source_size_bytes.max(tok.target_size_bytes);
        reuse_bytes = reuse_bytes.checked_add(slot)?;
    }
    let path_overhead = if cert.cfg_paths.is_empty() {
        0u32
    } else {
        BOX1_SLOT_BYTES
    };
    box1_bytes
        .checked_add(borrow_bytes)?
        .checked_add(reuse_bytes)?
        .checked_add(path_overhead)
}

/// Independently recomputes the minimum stack frame bytes required by the slots,
/// active borrows, and reuse buffers declared in `cert`.
#[must_use]
pub fn recompute_min_stack_bytes(cert: &MemIrCertificate<'_>) -> u32 {
    recompute_min_stack_bytes_checked(cert).unwrap_or(u32::MAX)
}

/// Independently recomputes a single function's minimum stack frame bytes from
/// its local variable slot sizes, register spill slots, and active borrow count.
#[must_use]
pub fn recompute_frame_stack_bytes(
    local_slot_bytes: &[u32],
    spill_slots: u32,
    borrow_count: usize,
) -> Option<u32> {
    let mut total = FRAME_PROLOGUE_BYTES;
    for &slot in local_slot_bytes {
        total = total.checked_add(slot)?;
    }
    let spill_bytes = spill_slots.checked_mul(SPILL_SLOT_BYTES)?;
    total = total.checked_add(spill_bytes)?;
    let borrow_u32 = u32::try_from(borrow_count).ok()?;
    let borrow_bytes = borrow_u32.checked_mul(BORROW_SLOT_BYTES)?;
    total.checked_add(borrow_bytes)
}

/// Computes the deterministic SHA-256 witness digest over a `MemIrCertificate`.
#[must_use]
pub fn compute_witness_digest(cert: &MemIrCertificate<'_>) -> [u8; 32] {
    let mut h = Sha256::new();
    update_cert_digest(&mut h, cert);
    h.finalize()
}

fn update_cert_digest(h: &mut Sha256, cert: &MemIrCertificate<'_>) {
    h.update(WITNESS_DOMAIN_TAG);
    h.update(&(cert.box1_resources.len() as u64).to_le_bytes());
    for &res in cert.box1_resources {
        h.update(&res.to_le_bytes());
    }
    h.update(&(cert.cfg_paths.len() as u64).to_le_bytes());
    for path in cert.cfg_paths {
        h.update(&path.path_id.to_le_bytes());
        h.update(&(path.box1_uses.len() as u64).to_le_bytes());
        for &used in path.box1_uses {
            h.update(&used.to_le_bytes());
        }
    }
    h.update(&(cert.active_borrows.len() as u64).to_le_bytes());
    for b in cert.active_borrows {
        h.update(&b.borrow_id.to_le_bytes());
        h.update(&b.region_id.to_le_bytes());
        h.update(&[b.kind as u8]);
        h.update(&b.start_pc.to_le_bytes());
        h.update(&b.end_pc.to_le_bytes());
    }
    h.update(&cert.stack_frame_bytes.to_le_bytes());
    h.update(&(cert.reuse_tokens.len() as u64).to_le_bytes());
    for tok in cert.reuse_tokens {
        h.update(&tok.token_id.to_le_bytes());
        h.update(&tok.source_size_bytes.to_le_bytes());
        h.update(&tok.target_size_bytes.to_le_bytes());
        h.update(&tok.source_align_bytes.to_le_bytes());
        h.update(&tok.target_align_bytes.to_le_bytes());
    }
    h.update(&cert.cow_fallback_count.to_le_bytes());
}

fn compute_frames_witness_digest(
    cert: &MemIrCertificate<'_>,
    frames: &[MemIrFrameSpec<'_>],
    entry_fn_id: u32,
) -> [u8; 32] {
    let mut h = Sha256::new();
    update_cert_digest(&mut h, cert);
    h.update(FRAMES_WITNESS_DOMAIN_TAG);
    h.update(&entry_fn_id.to_le_bytes());
    h.update(&(frames.len() as u64).to_le_bytes());
    for f in frames {
        h.update(&f.fn_id.to_le_bytes());
        h.update(&(f.local_slot_bytes.len() as u64).to_le_bytes());
        for &s in f.local_slot_bytes {
            h.update(&s.to_le_bytes());
        }
        h.update(&f.spill_slots.to_le_bytes());
        h.update(&(f.callee_ids.len() as u64).to_le_bytes());
        for &c in f.callee_ids {
            h.update(&c.to_le_bytes());
        }
        h.update(&f.claimed_frame_bytes.to_le_bytes());
    }
    h.finalize()
}

fn check_linear_resources(cert: &MemIrCertificate<'_>) -> Result<(), MemIrRejectReason> {
    for (i, &res) in cert.box1_resources.iter().enumerate() {
        if let Some(rest) = i
            .checked_add(1)
            .and_then(|next| cert.box1_resources.get(next..))
            && rest.contains(&res)
        {
            return Err(MemIrRejectReason::DuplicateLinearResource { resource_id: res });
        }
    }
    if !cert.box1_resources.is_empty() && cert.cfg_paths.is_empty() {
        return Err(MemIrRejectReason::EmptyCfgPaths);
    }
    for path in cert.cfg_paths {
        for &used in path.box1_uses {
            if !cert.box1_resources.contains(&used) {
                return Err(MemIrRejectReason::UndeclaredLinearResource {
                    resource_id: used,
                    path_id: path.path_id,
                });
            }
        }
        for &res in cert.box1_resources {
            let mut count = 0u32;
            for &used in path.box1_uses {
                if used == res {
                    count =
                        count
                            .checked_add(1)
                            .ok_or(MemIrRejectReason::LinearResourceDoubleUse {
                                resource_id: res,
                                path_id: path.path_id,
                                count: u32::MAX,
                            })?;
                }
            }
            if count == 0 {
                return Err(MemIrRejectReason::LinearResourceLeak {
                    resource_id: res,
                    path_id: path.path_id,
                });
            }
            if count > 1 {
                return Err(MemIrRejectReason::LinearResourceDoubleUse {
                    resource_id: res,
                    path_id: path.path_id,
                    count,
                });
            }
        }
    }
    Ok(())
}

fn check_borrows(borrows: &[ActiveBorrow]) -> Result<(), MemIrRejectReason> {
    for b in borrows {
        if b.start_pc > b.end_pc {
            return Err(MemIrRejectReason::InvalidBorrowSpan {
                borrow_id: b.borrow_id,
            });
        }
    }
    for (i, a) in borrows.iter().enumerate() {
        if let Some(rest) = i.checked_add(1).and_then(|next| borrows.get(next..)) {
            for b in rest {
                let overlaps =
                    a.region_id == b.region_id && a.start_pc <= b.end_pc && b.start_pc <= a.end_pc;
                let has_mut = a.kind == BorrowKind::Mutable || b.kind == BorrowKind::Mutable;
                if overlaps && has_mut {
                    return Err(MemIrRejectReason::MutableAliasing {
                        region_id: a.region_id,
                        first_borrow: a.borrow_id,
                        second_borrow: b.borrow_id,
                    });
                }
            }
        }
    }
    Ok(())
}

fn check_certificate(cert: &MemIrCertificate<'_>) -> Result<(), MemIrRejectReason> {
    check_linear_resources(cert)?;
    check_borrows(cert.active_borrows)?;
    let recomputed_min_bytes = recompute_min_stack_bytes(cert);
    if cert.stack_frame_bytes < recomputed_min_bytes {
        return Err(MemIrRejectReason::TamperedStackFrameBound {
            claimed_bytes: cert.stack_frame_bytes,
            recomputed_min_bytes,
        });
    }
    if cert.stack_frame_bytes > MAX_STACK_FRAME_BYTES {
        return Err(MemIrRejectReason::StackFrameExceedsBound {
            bytes: cert.stack_frame_bytes,
            limit: MAX_STACK_FRAME_BYTES,
        });
    }
    for tok in cert.reuse_tokens {
        let valid_align = tok.source_align_bytes.is_power_of_two()
            && tok.target_align_bytes.is_power_of_two()
            && tok.source_align_bytes == tok.target_align_bytes;
        if tok.source_size_bytes == 0
            || tok.source_size_bytes != tok.target_size_bytes
            || !valid_align
        {
            return Err(MemIrRejectReason::ReuseTokenMismatch {
                token_id: tok.token_id,
            });
        }
    }
    if cert.cow_fallback_count != 0 {
        return Err(MemIrRejectReason::ForbiddenCowFallback {
            count: cert.cow_fallback_count,
        });
    }
    Ok(())
}

fn find_frame_idx(frames: &[MemIrFrameSpec<'_>], fn_id: u32) -> Option<usize> {
    for (idx, f) in frames.iter().enumerate() {
        if f.fn_id == fn_id {
            return Some(idx);
        }
    }
    None
}

fn compute_dag_max_stack(
    frames: &[MemIrFrameSpec<'_>],
    frame_bytes: &[u32; MAX_CALL_GRAPH_FRAMES],
    idx: usize,
    visit_state: &mut [u8; MAX_CALL_GRAPH_FRAMES],
    memo: &mut [u32; MAX_CALL_GRAPH_FRAMES],
) -> Result<u32, MemIrRejectReason> {
    let cap_err = MemIrRejectReason::FrameTableCapacityExceeded {
        count: idx,
        limit: MAX_CALL_GRAPH_FRAMES,
    };
    let frame = frames.get(idx).ok_or(cap_err)?;
    let state = visit_state.get(idx).copied().ok_or(cap_err)?;
    if state == 1 {
        return Err(MemIrRejectReason::RecursiveCallCycle { fn_id: frame.fn_id });
    }
    if state == 2 {
        return memo.get(idx).copied().ok_or(cap_err);
    }
    *visit_state.get_mut(idx).ok_or(cap_err)? = 1;

    let mut max_callee = 0u32;
    for &callee_id in frame.callee_ids {
        let Some(callee_idx) = find_frame_idx(frames, callee_id) else {
            return Err(MemIrRejectReason::UnknownCallee {
                caller_id: frame.fn_id,
                callee_id,
            });
        };
        let sub = compute_dag_max_stack(frames, frame_bytes, callee_idx, visit_state, memo)?;
        if sub > max_callee {
            max_callee = sub;
        }
    }

    let self_bytes = frame_bytes.get(idx).copied().ok_or(cap_err)?;
    let total =
        self_bytes
            .checked_add(max_callee)
            .ok_or(MemIrRejectReason::StackFrameExceedsBound {
                bytes: u32::MAX,
                limit: MAX_STACK_FRAME_BYTES,
            })?;
    *visit_state.get_mut(idx).ok_or(cap_err)? = 2;
    *memo.get_mut(idx).ok_or(cap_err)? = total;
    Ok(total)
}

fn check_frames_stack_bound(
    cert: &MemIrCertificate<'_>,
    frames: &[MemIrFrameSpec<'_>],
    entry_fn_id: u32,
) -> Result<(), MemIrRejectReason> {
    if frames.len() > MAX_CALL_GRAPH_FRAMES {
        return Err(MemIrRejectReason::FrameTableCapacityExceeded {
            count: frames.len(),
            limit: MAX_CALL_GRAPH_FRAMES,
        });
    }
    let mut frame_bytes = [0u32; MAX_CALL_GRAPH_FRAMES];
    for (i, f) in frames.iter().enumerate() {
        if let Some(rest) = i.checked_add(1).and_then(|next| frames.get(next..)) {
            for other in rest {
                if other.fn_id == f.fn_id {
                    return Err(MemIrRejectReason::DuplicateFrameSpec { fn_id: f.fn_id });
                }
            }
        }
        let borrow_count = if f.fn_id == entry_fn_id {
            cert.active_borrows.len()
        } else {
            0
        };
        let recomputed =
            recompute_frame_stack_bytes(f.local_slot_bytes, f.spill_slots, borrow_count).ok_or(
                MemIrRejectReason::StackFrameExceedsBound {
                    bytes: u32::MAX,
                    limit: MAX_STACK_FRAME_BYTES,
                },
            )?;
        if f.claimed_frame_bytes < recomputed {
            return Err(MemIrRejectReason::TamperedStackFrameBound {
                claimed_bytes: f.claimed_frame_bytes,
                recomputed_min_bytes: recomputed,
            });
        }
        let slot = frame_bytes
            .get_mut(i)
            .ok_or(MemIrRejectReason::FrameTableCapacityExceeded {
                count: i,
                limit: MAX_CALL_GRAPH_FRAMES,
            })?;
        *slot = f.claimed_frame_bytes.max(recomputed);
    }

    let Some(entry_idx) = find_frame_idx(frames, entry_fn_id) else {
        return Err(MemIrRejectReason::UnknownCallee {
            caller_id: entry_fn_id,
            callee_id: entry_fn_id,
        });
    };

    let mut visit_state = [0u8; MAX_CALL_GRAPH_FRAMES];
    let mut memo = [0u32; MAX_CALL_GRAPH_FRAMES];
    let worst_case_stack =
        compute_dag_max_stack(frames, &frame_bytes, entry_idx, &mut visit_state, &mut memo)?;

    if worst_case_stack > MAX_STACK_FRAME_BYTES {
        return Err(MemIrRejectReason::StackFrameExceedsBound {
            bytes: worst_case_stack,
            limit: MAX_STACK_FRAME_BYTES,
        });
    }
    if cert.stack_frame_bytes < worst_case_stack {
        return Err(MemIrRejectReason::TamperedStackFrameBound {
            claimed_bytes: cert.stack_frame_bytes,
            recomputed_min_bytes: worst_case_stack,
        });
    }
    Ok(())
}

/// Verifies an L1-MemIR certificate and returns an attested `MicrokernelVerdict`.
#[must_use]
pub fn verify_memir(cert: &MemIrCertificate<'_>) -> MicrokernelVerdict {
    let witness_digest = compute_witness_digest(cert);
    let (evidence, accepted, reject_reason) = match check_certificate(cert) {
        Ok(()) => (EvidenceLevel::Proven, true, None),
        Err(reason) => (EvidenceLevel::Trust, false, Some(reason)),
    };
    let receipt = CoreReceipt::seal(MK_ID, evidence, &witness_digest);
    let mux_header = MuxHeader {
        channel: MUX_CHANNEL,
        kind: MuxFrameKind::Receipt,
        seq: 0,
        payload_len: 32,
    };
    MicrokernelVerdict {
        mk_id: MK_ID,
        evidence,
        accepted,
        reject_reason,
        witness_digest,
        receipt,
        mux_header,
    }
}

/// Verifies an L1-MemIR certificate together with per-function frame specs,
/// independently recomputing call-graph worst-case stack bounds from local slots,
/// spill slots, and call depth.
#[must_use]
pub fn verify_memir_with_frames(
    cert: &MemIrCertificate<'_>,
    frames: &[MemIrFrameSpec<'_>],
    entry_fn_id: u32,
) -> MicrokernelVerdict {
    let witness_digest = compute_frames_witness_digest(cert, frames, entry_fn_id);
    let res =
        check_certificate(cert).and_then(|()| check_frames_stack_bound(cert, frames, entry_fn_id));
    let (evidence, accepted, reject_reason) = match res {
        Ok(()) => (EvidenceLevel::Proven, true, None),
        Err(reason) => (EvidenceLevel::Trust, false, Some(reason)),
    };
    let receipt = CoreReceipt::seal(MK_ID, evidence, &witness_digest);
    let mux_header = MuxHeader {
        channel: MUX_CHANNEL,
        kind: MuxFrameKind::Receipt,
        seq: 0,
        payload_len: 32,
    };
    MicrokernelVerdict {
        mk_id: MK_ID,
        evidence,
        accepted,
        reject_reason,
        witness_digest,
        receipt,
        mux_header,
    }
}

/// Fail-closed legacy byte-slice entry point; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}
