// SPDX-License-Identifier: MPL-2.0
//! Tier 2 Profile: Intel MPK (`WRPKRU` / `XRSTOR` / syscall) binary gadget scanner micro-kernel.

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 11 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(11) {
    Some(id) => id,
    None => loop {},
};

/// Canonical x86-64 `WRPKRU` (`0F 01 EF`), `RDPKRU` (`0F 01 EE`), `XRSTOR` (`0F AE /5`),
/// `XRSTORS` (`0F C7 /3`), and forbidden kernel-transition opcodes (`SYSCALL`, `SYSENTER`, `INT 0x80`).
pub const WRPKRU_BYTES: [u8; 3] = [0x0F, 0x01, 0xEF];
pub const RDPKRU_BYTES: [u8; 3] = [0x0F, 0x01, 0xEE];
pub const XRSTOR_PREFIX: [u8; 2] = [0x0F, 0xAE];
pub const XRSTORS_PREFIX: [u8; 2] = [0x0F, 0xC7];
pub const SYSCALL_BYTES: [u8; 2] = [0x0F, 0x05];
pub const SYSENTER_BYTES: [u8; 2] = [0x0F, 0x34];
pub const INT80_BYTES: [u8; 2] = [0xCD, 0x80];
/// Required byte alignment for whitelisted MPK trampoline entry points.
pub const TRAMPOLINE_ALIGN: usize = 16;

const ATTEST_DOMAIN: &[u8] = b"GIFT-MK-MPK-X86-V2\0";

/// Half-open byte range `[start, end)` within an executable section.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: usize,
    pub end: usize,
}

impl ByteRange {
    /// Creates a half-open byte range `[start, end)`.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Returns `true` iff `self` is non-empty and `self.end <= limit`.
    #[must_use]
    pub const fn is_valid_within(self, limit: usize) -> bool {
        match self.end.checked_sub(self.start) {
            Some(len) => len > 0 && self.end <= limit,
            None => false,
        }
    }

    /// Returns `true` iff `[offset, offset + len)` lies completely within `self`.
    #[must_use]
    pub const fn contains_span(self, offset: usize, len: usize) -> bool {
        match offset.checked_add(len) {
            Some(span_end) => offset >= self.start && span_end <= self.end,
            None => false,
        }
    }

    /// Returns `true` iff `self` and `other` share at least one byte offset.
    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}

/// Configuration describing whitelisted MPK regions for a scanned `.text` section.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MpkScanConfig<'a> {
    pub trampolines: &'a [ByteRange],
    pub trusted_ctx_switch: Option<ByteRange>,
}

/// Forbidden kernel-transition instruction capable of bypassing PKRU isolation.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ForbiddenSyscallKind {
    Syscall,
    Sysenter,
    Int80,
}

/// Fail-closed violation reported by [`verify_mpk_binary`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MpkViolation {
    EmptySection,
    InvalidTrampolineRange {
        index: usize,
        range: ByteRange,
    },
    UnalignedTrampoline {
        index: usize,
        start: usize,
    },
    OverlappingTrampolines {
        first: usize,
        second: usize,
    },
    MissingPkruCheck {
        index: usize,
        offset: usize,
    },
    InvalidCtxSwitchRange {
        range: ByteRange,
    },
    RogueWrpkru {
        offset: usize,
    },
    RogueXrstor {
        offset: usize,
    },
    RogueSyscall {
        offset: usize,
        kind: ForbiddenSyscallKind,
    },
}

/// Attested verdict produced when an x86-64 executable section passes all MPK checks.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MpkVerdict {
    pub receipt: CoreReceipt,
    pub evidence: EvidenceLevel,
    pub whitelisted_wrpkru: usize,
    pub whitelisted_xrstor: usize,
}

/// Returns `true` if `bytes` begins with a valid PKRU-check sequence:
/// optional `RDPKRU` (`0F 01 EE`), `CMP EAX, imm32` (`3D imm32`), and `JNE` (`75` or `0F 85`).
#[must_use]
pub fn has_valid_pkru_check(bytes: &[u8]) -> bool {
    let rest = bytes.strip_prefix(&RDPKRU_BYTES).unwrap_or(bytes);
    let [0x3D, _, _, _, _, after_cmp @ ..] = rest else {
        return false;
    };
    matches!(after_cmp, [0x75, disp, ..] if *disp != 0)
        || matches!(
            after_cmp,
            [0x0F, 0x85, d0, d1, d2, d3, ..] if [*d0, *d1, *d2, *d3] != [0, 0, 0, 0]
        )
}

/// `XRSTOR` is `0F AE /5` with a memory operand (`mod != 0b11`, distinguishing from `LFENCE` `0F AE E8`).
#[must_use]
const fn is_xrstor_modrm(modrm: u8) -> bool {
    (modrm & 0xC0) != 0xC0 && ((modrm >> 3) & 0x07) == 5
}

/// `XRSTORS` is `0F C7 /3` with a memory operand (`mod != 0b11`).
#[must_use]
const fn is_xrstors_modrm(modrm: u8) -> bool {
    (modrm & 0xC0) != 0xC0 && ((modrm >> 3) & 0x07) == 3
}

/// Scans an x86-64 `.text` section for unauthorized `WRPKRU`, `XRSTOR`, and syscall gadgets.
///
/// # Errors
/// Returns [`MpkViolation`] if `text` is empty, trampoline or context-switch ranges
/// are invalid/unaligned/overlapping/missing PKRU checks, or rogue `WRPKRU`,
/// `XRSTOR`/`XRSTORS`, or kernel-transition syscall opcodes appear.
pub fn verify_mpk_binary(
    text: &[u8],
    config: &MpkScanConfig<'_>,
) -> Result<MpkVerdict, MpkViolation> {
    if text.is_empty() {
        return Err(MpkViolation::EmptySection);
    }

    for (i, &range) in config.trampolines.iter().enumerate() {
        if !range.is_valid_within(text.len()) {
            return Err(MpkViolation::InvalidTrampolineRange { index: i, range });
        }
        if !range.start.is_multiple_of(TRAMPOLINE_ALIGN) {
            return Err(MpkViolation::UnalignedTrampoline {
                index: i,
                start: range.start,
            });
        }
        if !text.get(range.end..).is_some_and(has_valid_pkru_check) {
            return Err(MpkViolation::MissingPkruCheck {
                index: i,
                offset: range.end,
            });
        }
        let Some(next_idx) = i.checked_add(1) else {
            continue;
        };
        for (j, &other) in config.trampolines.iter().enumerate().skip(next_idx) {
            if range.overlaps(other) {
                return Err(MpkViolation::OverlappingTrampolines {
                    first: i,
                    second: j,
                });
            }
        }
    }

    if let Some(ctx) = config.trusted_ctx_switch {
        let overlaps_tramp = config.trampolines.iter().any(|&t| ctx.overlaps(t));
        if !ctx.is_valid_within(text.len()) || overlaps_tramp {
            return Err(MpkViolation::InvalidCtxSwitchRange { range: ctx });
        }
    }

    for (pos, pair) in text.windows(2).enumerate() {
        let kind = match pair {
            [b0, b1] if [*b0, *b1] == SYSCALL_BYTES => Some(ForbiddenSyscallKind::Syscall),
            [b0, b1] if [*b0, *b1] == SYSENTER_BYTES => Some(ForbiddenSyscallKind::Sysenter),
            [b0, b1] if [*b0, *b1] == INT80_BYTES => Some(ForbiddenSyscallKind::Int80),
            _ => None,
        };
        if let Some(kind) = kind {
            return Err(MpkViolation::RogueSyscall { offset: pos, kind });
        }
    }

    let mut whitelisted_wrpkru = 0usize;
    let mut whitelisted_xrstor = 0usize;

    for (pos, tri) in text.windows(3).enumerate() {
        let &[b0, b1, b2] = tri else {
            continue;
        };
        if [b0, b1, b2] == WRPKRU_BYTES {
            if !config.trampolines.iter().any(|r| r.contains_span(pos, 3)) {
                return Err(MpkViolation::RogueWrpkru { offset: pos });
            }
            if let Some(next) = whitelisted_wrpkru.checked_add(1) {
                whitelisted_wrpkru = next;
            }
        }
        let is_xrstor = ([b0, b1] == XRSTOR_PREFIX && is_xrstor_modrm(b2))
            || ([b0, b1] == XRSTORS_PREFIX && is_xrstors_modrm(b2));
        if is_xrstor {
            let allowed = config
                .trusted_ctx_switch
                .is_some_and(|c| c.contains_span(pos, 3));
            if !allowed {
                return Err(MpkViolation::RogueXrstor { offset: pos });
            }
            if let Some(next) = whitelisted_xrstor.checked_add(1) {
                whitelisted_xrstor = next;
            }
        }
    }

    let binding = compute_binding(text, config, whitelisted_wrpkru, whitelisted_xrstor);
    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, &binding);
    Ok(MpkVerdict {
        receipt,
        evidence: EvidenceLevel::Proven,
        whitelisted_wrpkru,
        whitelisted_xrstor,
    })
}

fn compute_binding(
    text: &[u8],
    config: &MpkScanConfig<'_>,
    whitelisted_wrpkru: usize,
    whitelisted_xrstor: usize,
) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(ATTEST_DOMAIN);
    h.update(&Sha256::digest(text));
    h.update(&(config.trampolines.len() as u64).to_le_bytes());
    for r in config.trampolines {
        h.update(&(r.start as u64).to_le_bytes());
        h.update(&(r.end as u64).to_le_bytes());
    }
    match config.trusted_ctx_switch {
        Some(ctx) => {
            h.update(&[1]);
            h.update(&(ctx.start as u64).to_le_bytes());
            h.update(&(ctx.end as u64).to_le_bytes());
        }
        None => h.update(&[0]),
    }
    h.update(&(whitelisted_wrpkru as u64).to_le_bytes());
    h.update(&(whitelisted_xrstor as u64).to_le_bytes());
    h.finalize()
}
