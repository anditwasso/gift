// SPDX-License-Identifier: MPL-2.0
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

use MemIrRejectReason as R;

const fn err_cap(count: usize) -> R {
    R::FrameTableCapacityExceeded {
        count,
        limit: MAX_CALL_GRAPH_FRAMES,
    }
}

const fn err_stack(bytes: u32) -> R {
    R::StackFrameExceedsBound {
        bytes,
        limit: MAX_STACK_FRAME_BYTES,
    }
}

const fn err_tampered(claimed_bytes: u32, recomputed_min_bytes: u32) -> R {
    R::TamperedStackFrameBound {
        claimed_bytes,
        recomputed_min_bytes,
    }
}

fn scaled_len(len: usize, stride: u32) -> Option<u32> {
    u32::try_from(len).ok()?.checked_mul(stride)
}

fn tail<T>(s: &[T], i: usize) -> &[T] {
    i.checked_add(1).and_then(|n| s.get(n..)).unwrap_or(&[])
}

fn hash_u32s(h: &mut Sha256, vals: &[u32]) {
    vals.iter().for_each(|v| h.update(&v.to_le_bytes()));
}

fn hash_len_u32s(h: &mut Sha256, vals: &[u32]) {
    h.update(&(vals.len() as u64).to_le_bytes());
    hash_u32s(h, vals);
}

fn digest_cert(cert: &MemIrCertificate<'_>, extra: impl FnOnce(&mut Sha256)) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(WITNESS_DOMAIN_TAG);
    hash_len_u32s(&mut h, cert.box1_resources);
    h.update(&(cert.cfg_paths.len() as u64).to_le_bytes());
    for p in cert.cfg_paths {
        hash_u32s(&mut h, &[p.path_id]);
        hash_len_u32s(&mut h, p.box1_uses);
    }
    h.update(&(cert.active_borrows.len() as u64).to_le_bytes());
    for b in cert.active_borrows {
        hash_u32s(&mut h, &[b.borrow_id, b.region_id]);
        h.update(&[b.kind as u8]);
        hash_u32s(&mut h, &[b.start_pc, b.end_pc]);
    }
    hash_u32s(&mut h, &[cert.stack_frame_bytes]);
    h.update(&(cert.reuse_tokens.len() as u64).to_le_bytes());
    for t in cert.reuse_tokens {
        hash_u32s(
            &mut h,
            &[t.token_id, t.source_size_bytes, t.target_size_bytes],
        );
        hash_u32s(&mut h, &[t.source_align_bytes, t.target_align_bytes]);
    }
    hash_u32s(&mut h, &[cert.cow_fallback_count]);
    extra(&mut h);
    h.finalize()
}

/// Independently recomputes the minimum stack frame bytes required by the slots,
/// active borrows, and reuse buffers declared in `cert`.
#[must_use]
pub fn recompute_min_stack_bytes(cert: &MemIrCertificate<'_>) -> u32 {
    let Some(base) = scaled_len(cert.box1_resources.len(), BOX1_SLOT_BYTES)
        .and_then(|b| b.checked_add(scaled_len(cert.active_borrows.len(), BORROW_SLOT_BYTES)?))
        .and_then(|b| {
            b.checked_add(if cert.cfg_paths.is_empty() {
                0
            } else {
                BOX1_SLOT_BYTES
            })
        })
    else {
        return u32::MAX;
    };
    cert.reuse_tokens
        .iter()
        .try_fold(base, |a, t| {
            a.checked_add(t.source_size_bytes.max(t.target_size_bytes))
        })
        .unwrap_or(u32::MAX)
}

/// Independently recomputes a single function's minimum stack frame bytes from
/// its local variable slot sizes, register spill slots, and active borrow count.
#[must_use]
pub fn recompute_frame_stack_bytes(
    local_slot_bytes: &[u32],
    spill_slots: u32,
    borrow_count: usize,
) -> Option<u32> {
    let base = FRAME_PROLOGUE_BYTES
        .checked_add(spill_slots.checked_mul(SPILL_SLOT_BYTES)?)?
        .checked_add(scaled_len(borrow_count, BORROW_SLOT_BYTES)?)?;
    local_slot_bytes
        .iter()
        .try_fold(base, |a, &s| a.checked_add(s))
}

/// Computes the deterministic SHA-256 witness digest over a `MemIrCertificate`.
#[must_use]
pub fn compute_witness_digest(cert: &MemIrCertificate<'_>) -> [u8; 32] {
    digest_cert(cert, |_| {})
}

fn check_linear_resources(cert: &MemIrCertificate<'_>) -> Result<(), R> {
    for (i, &res) in cert.box1_resources.iter().enumerate() {
        if tail(cert.box1_resources, i).contains(&res) {
            return Err(R::DuplicateLinearResource { resource_id: res });
        }
    }
    if !cert.box1_resources.is_empty() && cert.cfg_paths.is_empty() {
        return Err(R::EmptyCfgPaths);
    }
    for path in cert.cfg_paths {
        if let Some(&used) = path
            .box1_uses
            .iter()
            .find(|u| !cert.box1_resources.contains(u))
        {
            return Err(R::UndeclaredLinearResource {
                resource_id: used,
                path_id: path.path_id,
            });
        }
        for &res in cert.box1_resources {
            let n = path.box1_uses.iter().filter(|&&u| u == res).count();
            if n == 0 {
                return Err(R::LinearResourceLeak {
                    resource_id: res,
                    path_id: path.path_id,
                });
            }
            if n > 1 {
                return Err(R::LinearResourceDoubleUse {
                    resource_id: res,
                    path_id: path.path_id,
                    count: u32::try_from(n).unwrap_or(u32::MAX),
                });
            }
        }
    }
    Ok(())
}

fn check_borrows(borrows: &[ActiveBorrow]) -> Result<(), R> {
    if let Some(b) = borrows.iter().find(|b| b.start_pc > b.end_pc) {
        return Err(R::InvalidBorrowSpan {
            borrow_id: b.borrow_id,
        });
    }
    for (i, a) in borrows.iter().enumerate() {
        if let Some(b) = tail(borrows, i).iter().find(|b| {
            a.region_id == b.region_id
                && a.start_pc <= b.end_pc
                && b.start_pc <= a.end_pc
                && (a.kind == BorrowKind::Mutable || b.kind == BorrowKind::Mutable)
        }) {
            return Err(R::MutableAliasing {
                region_id: a.region_id,
                first_borrow: a.borrow_id,
                second_borrow: b.borrow_id,
            });
        }
    }
    Ok(())
}

fn check_certificate(cert: &MemIrCertificate<'_>) -> Result<(), R> {
    check_linear_resources(cert)?;
    check_borrows(cert.active_borrows)?;
    let min_bytes = recompute_min_stack_bytes(cert);
    if cert.stack_frame_bytes < min_bytes {
        return Err(err_tampered(cert.stack_frame_bytes, min_bytes));
    }
    if cert.stack_frame_bytes > MAX_STACK_FRAME_BYTES {
        return Err(err_stack(cert.stack_frame_bytes));
    }
    if let Some(t) = cert.reuse_tokens.iter().find(|t| {
        t.source_size_bytes == 0
            || t.source_size_bytes != t.target_size_bytes
            || !t.source_align_bytes.is_power_of_two()
            || t.source_align_bytes != t.target_align_bytes
    }) {
        return Err(R::ReuseTokenMismatch {
            token_id: t.token_id,
        });
    }
    if cert.cow_fallback_count != 0 {
        return Err(R::ForbiddenCowFallback {
            count: cert.cow_fallback_count,
        });
    }
    Ok(())
}

fn resolve_fn(frames: &[MemIrFrameSpec<'_>], caller_id: u32, callee_id: u32) -> Result<usize, R> {
    frames
        .iter()
        .position(|f| f.fn_id == callee_id)
        .ok_or(R::UnknownCallee {
            caller_id,
            callee_id,
        })
}

fn dag_max_stack(
    frames: &[MemIrFrameSpec<'_>],
    bytes: &[u32],
    idx: usize,
    state: &mut [(u8, u32)],
) -> Result<u32, R> {
    let cap_err = err_cap(idx);
    let frame = frames.get(idx).ok_or(cap_err)?;
    match state.get(idx).copied().ok_or(cap_err)? {
        (1, _) => return Err(R::RecursiveCallCycle { fn_id: frame.fn_id }),
        (2, cached) => return Ok(cached),
        _ => {}
    }
    *state.get_mut(idx).ok_or(cap_err)? = (1, 0);

    let mut max_callee = 0u32;
    for &callee_id in frame.callee_ids {
        let ci = resolve_fn(frames, frame.fn_id, callee_id)?;
        max_callee = max_callee.max(dag_max_stack(frames, bytes, ci, state)?);
    }

    let self_b = bytes.get(idx).copied().ok_or(cap_err)?;
    let total = self_b.checked_add(max_callee).ok_or(err_stack(u32::MAX))?;
    *state.get_mut(idx).ok_or(cap_err)? = (2, total);
    Ok(total)
}

fn check_frames_stack_bound(
    cert: &MemIrCertificate<'_>,
    frames: &[MemIrFrameSpec<'_>],
    entry_fn_id: u32,
) -> Result<(), R> {
    if frames.len() > MAX_CALL_GRAPH_FRAMES {
        return Err(err_cap(frames.len()));
    }
    let mut frame_bytes = [0u32; MAX_CALL_GRAPH_FRAMES];
    for (i, f) in frames.iter().enumerate() {
        if tail(frames, i).iter().any(|other| other.fn_id == f.fn_id) {
            return Err(R::DuplicateFrameSpec { fn_id: f.fn_id });
        }
        let borrows = if f.fn_id == entry_fn_id {
            cert.active_borrows.len()
        } else {
            0
        };
        let min = recompute_frame_stack_bytes(f.local_slot_bytes, f.spill_slots, borrows)
            .ok_or(err_stack(u32::MAX))?;
        if f.claimed_frame_bytes < min {
            return Err(err_tampered(f.claimed_frame_bytes, min));
        }
        *frame_bytes.get_mut(i).ok_or(err_cap(i))? = f.claimed_frame_bytes.max(min);
    }

    let entry_idx = resolve_fn(frames, entry_fn_id, entry_fn_id)?;
    let mut state = [(0u8, 0u32); MAX_CALL_GRAPH_FRAMES];
    let worst = dag_max_stack(frames, &frame_bytes, entry_idx, &mut state)?;
    if worst > MAX_STACK_FRAME_BYTES {
        return Err(err_stack(worst));
    }
    if cert.stack_frame_bytes < worst {
        return Err(err_tampered(cert.stack_frame_bytes, worst));
    }
    Ok(())
}

fn seal_verdict(witness_digest: [u8; 32], res: Result<(), R>) -> MicrokernelVerdict {
    let (evidence, accepted, reject_reason) = match res {
        Ok(()) => (EvidenceLevel::Proven, true, None),
        Err(reason) => (EvidenceLevel::Trust, false, Some(reason)),
    };
    MicrokernelVerdict {
        mk_id: MK_ID,
        evidence,
        accepted,
        reject_reason,
        witness_digest,
        receipt: CoreReceipt::seal(MK_ID, evidence, &witness_digest),
        mux_header: MuxHeader {
            channel: MUX_CHANNEL,
            kind: MuxFrameKind::Receipt,
            seq: 0,
            payload_len: 32,
        },
    }
}

/// Verifies an L1-MemIR certificate and returns an attested `MicrokernelVerdict`.
#[must_use]
pub fn verify_memir(cert: &MemIrCertificate<'_>) -> MicrokernelVerdict {
    seal_verdict(compute_witness_digest(cert), check_certificate(cert))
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
    let digest = digest_cert(cert, |h| {
        h.update(FRAMES_WITNESS_DOMAIN_TAG);
        hash_u32s(h, &[entry_fn_id]);
        h.update(&(frames.len() as u64).to_le_bytes());
        for f in frames {
            hash_u32s(h, &[f.fn_id]);
            hash_len_u32s(h, f.local_slot_bytes);
            hash_u32s(h, &[f.spill_slots]);
            hash_len_u32s(h, f.callee_ids);
            hash_u32s(h, &[f.claimed_frame_bytes]);
        }
    });
    let res =
        check_certificate(cert).and_then(|()| check_frames_stack_bound(cert, frames, entry_fn_id));
    seal_verdict(digest, res)
}

/// Fail-closed legacy byte-slice entry point; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}
