#![no_std]
#![forbid(unsafe_code)]

//! Gate 2: L1-MemIR linear consumption, aliasing, stack-bound, and Perceus reuse verifier.
//!
//! Checks:
//! 1. Every declared linear `Box1` resource has exact use-count == 1 on all CFG paths.
//! 2. Zero mutable aliasing between overlapping active borrows on the same region.
//! 3. Static stack frame bound `<= 16_384` bytes (16 KiB).
//! 4. Perceus reuse token exact type-size and alignment match (plus zero `CowFallback`).

use gift_tcb_core::mux_types::{MuxChannelId, MuxFrameKind, MuxHeader};
use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 2 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(2) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Dedicated Layer 0 multiplexer channel for Gate 2 (`gift-mk-memir`).
pub const MUX_CHANNEL: MuxChannelId = match MuxChannelId::new(2) {
    Some(ch) => ch,
    None => panic!("invalid MuxChannelId"),
};

/// Hard static stack frame upper bound in bytes (16 KiB).
pub const MAX_STACK_FRAME_BYTES: u32 = 16_384;

const WITNESS_DOMAIN_TAG: &[u8] = b"GIFT-MK-MEMIR-V1\0";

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

/// Fail-closed rejection reason emitted by `verify_memir`.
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
    #[must_use]
    pub const fn is_accepted(&self) -> bool {
        self.accepted
    }

    #[must_use]
    pub const fn with_seq(mut self, seq: u64) -> Self {
        self.mux_header.seq = seq;
        self
    }
}

/// Computes the deterministic SHA-256 witness digest over a `MemIrCertificate`.
#[must_use]
pub fn compute_witness_digest(cert: &MemIrCertificate<'_>) -> [u8; 32] {
    let mut h = Sha256::new();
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
    h.finalize()
}

fn check_linear_resources(cert: &MemIrCertificate<'_>) -> Result<(), MemIrRejectReason> {
    for (i, &res) in cert.box1_resources.iter().enumerate() {
        if cert.box1_resources[i + 1..].contains(&res) {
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
                    count = count.saturating_add(1);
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
        for b in &borrows[i + 1..] {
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
    Ok(())
}

fn check_certificate(cert: &MemIrCertificate<'_>) -> Result<(), MemIrRejectReason> {
    check_linear_resources(cert)?;
    check_borrows(cert.active_borrows)?;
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

/// Fail-closed legacy byte-slice entry point; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
