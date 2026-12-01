#![no_std]
#![forbid(unsafe_code)]

//! Tier 2 Profile: Intel MPK (`WRPKRU` / `XRSTOR`) binary gadget scanner micro-kernel.

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 11 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(11) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Canonical x86-64 `WRPKRU` (`0F 01 EF`), `RDPKRU` (`0F 01 EE`), and `XRSTOR` (`0F AE /5`) bytes.
pub const WRPKRU_BYTES: [u8; 3] = [0x0F, 0x01, 0xEF];
pub const RDPKRU_BYTES: [u8; 3] = [0x0F, 0x01, 0xEE];
pub const XRSTOR_PREFIX: [u8; 2] = [0x0F, 0xAE];
pub const XRSTORS_PREFIX: [u8; 2] = [0x0F, 0xC7];
/// Required byte alignment for whitelisted MPK trampoline entry points.
pub const TRAMPOLINE_ALIGN: usize = 16;

const ATTEST_DOMAIN: &[u8] = b"GIFT-MK-MPK-X86-V1\0";

/// Half-open byte range `[start, end)` within an executable section.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: usize,
    pub end: usize,
}

impl ByteRange {
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub const fn is_valid_within(self, limit: usize) -> bool {
        self.start < self.end && self.end <= limit
    }

    #[must_use]
    pub const fn contains_span(self, offset: usize, len: usize) -> bool {
        match offset.checked_add(len) {
            Some(span_end) => offset >= self.start && span_end <= self.end,
            None => false,
        }
    }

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

/// Fail-closed violation reported by [`verify_mpk_binary`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MpkViolation {
    EmptySection,
    InvalidTrampolineRange { index: usize, range: ByteRange },
    UnalignedTrampoline { index: usize, start: usize },
    OverlappingTrampolines { first: usize, second: usize },
    MissingPkruCheck { index: usize, offset: usize },
    InvalidCtxSwitchRange { range: ByteRange },
    RogueWrpkru { offset: usize },
    RogueXrstor { offset: usize },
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
    let rest = if bytes.len() >= 3 && bytes[..3] == RDPKRU_BYTES {
        &bytes[3..]
    } else {
        bytes
    };
    if rest.len() < 7 || rest[0] != 0x3D {
        return false;
    }
    let after_cmp = &rest[5..];
    (after_cmp.len() >= 2 && after_cmp[0] == 0x75 && after_cmp[1] != 0)
        || (after_cmp.len() >= 6
            && after_cmp[0] == 0x0F
            && after_cmp[1] == 0x85
            && after_cmp[2..6] != [0, 0, 0, 0])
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

/// Scans an x86-64 `.text` section for unauthorized `WRPKRU` and `XRSTOR` gadgets.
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
        if !has_valid_pkru_check(&text[range.end..]) {
            return Err(MpkViolation::MissingPkruCheck {
                index: i,
                offset: range.end,
            });
        }
        for (j, &other) in config.trampolines.iter().enumerate().skip(i + 1) {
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

    let mut whitelisted_wrpkru = 0usize;
    let mut whitelisted_xrstor = 0usize;

    if text.len() >= 3 {
        for pos in 0..=(text.len() - 3) {
            let tri = [text[pos], text[pos + 1], text[pos + 2]];
            if tri == WRPKRU_BYTES {
                if !config.trampolines.iter().any(|r| r.contains_span(pos, 3)) {
                    return Err(MpkViolation::RogueWrpkru { offset: pos });
                }
                whitelisted_wrpkru += 1;
            }
            let is_xrstor = ([tri[0], tri[1]] == XRSTOR_PREFIX && is_xrstor_modrm(tri[2]))
                || ([tri[0], tri[1]] == XRSTORS_PREFIX && is_xrstors_modrm(tri[2]));
            if is_xrstor {
                let allowed = config
                    .trusted_ctx_switch
                    .is_some_and(|c| c.contains_span(pos, 3));
                if !allowed {
                    return Err(MpkViolation::RogueXrstor { offset: pos });
                }
                whitelisted_xrstor += 1;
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

/// Wave 0 fail-closed verification stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_clean_image() -> [u8; 64] {
        let mut img = [0x90u8; 64];
        // Trampoline [16, 20): WRPKRU (0F 01 EF) + NOP
        img[16..19].copy_from_slice(&WRPKRU_BYTES);
        // Immediate PKRU check at 20..27: CMP EAX, 0x55555550 + JNE +4
        img[20..27].copy_from_slice(&[0x3D, 0x50, 0x55, 0x55, 0x55, 0x75, 0x04]);
        // LFENCE (0F AE E8) must not trigger false-positive XRSTOR
        img[32..35].copy_from_slice(&[0x0F, 0xAE, 0xE8]);
        // Trusted XRSTOR [RDI] (0F AE 2F) at 48..51
        img[48..51].copy_from_slice(&[0x0F, 0xAE, 0x2F]);
        img
    }

    #[test]
    fn mk_id_and_stub_fail_closed() {
        assert_eq!(MK_ID.get(), 11);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
    }

    #[test]
    fn clean_binary_with_whitelisted_trampoline_passes() {
        let img = build_clean_image();
        let cfg = MpkScanConfig {
            trampolines: &[ByteRange::new(16, 20)],
            trusted_ctx_switch: Some(ByteRange::new(48, 56)),
        };
        let v = verify_mpk_binary(&img, &cfg).expect("clean binary should pass");
        assert_eq!(v.evidence, EvidenceLevel::Proven);
        assert_eq!(v.receipt.mk_id(), MK_ID);
        assert_eq!(v.whitelisted_wrpkru, 1);
        assert_eq!(v.whitelisted_xrstor, 1);
    }

    #[test]
    fn rogue_wrpkru_and_xrstor_gadgets_rejected() {
        let mut img = build_clean_image();
        img[5..8].copy_from_slice(&WRPKRU_BYTES);
        let cfg = MpkScanConfig {
            trampolines: &[ByteRange::new(16, 20)],
            trusted_ctx_switch: Some(ByteRange::new(48, 56)),
        };
        assert_eq!(
            verify_mpk_binary(&img, &cfg),
            Err(MpkViolation::RogueWrpkru { offset: 5 })
        );

        let clean = build_clean_image();
        let no_ctx = MpkScanConfig {
            trampolines: &[ByteRange::new(16, 20)],
            trusted_ctx_switch: None,
        };
        assert_eq!(
            verify_mpk_binary(&clean, &no_ctx),
            Err(MpkViolation::RogueXrstor { offset: 48 })
        );
    }

    #[test]
    fn unaligned_overlapping_and_unchecked_trampolines_rejected() {
        let img = build_clean_image();
        let unaligned = MpkScanConfig {
            trampolines: &[ByteRange::new(17, 20)],
            trusted_ctx_switch: Some(ByteRange::new(48, 56)),
        };
        assert_eq!(
            verify_mpk_binary(&img, &unaligned),
            Err(MpkViolation::UnalignedTrampoline {
                index: 0,
                start: 17
            })
        );

        let overlapping = MpkScanConfig {
            trampolines: &[ByteRange::new(16, 20), ByteRange::new(16, 20)],
            trusted_ctx_switch: Some(ByteRange::new(48, 56)),
        };
        assert_eq!(
            verify_mpk_binary(&img, &overlapping),
            Err(MpkViolation::OverlappingTrampolines {
                first: 0,
                second: 1
            })
        );

        let mut no_check = build_clean_image();
        no_check[20] = 0x90;
        let cfg = MpkScanConfig {
            trampolines: &[ByteRange::new(16, 20)],
            trusted_ctx_switch: Some(ByteRange::new(48, 56)),
        };
        assert_eq!(
            verify_mpk_binary(&no_check, &cfg),
            Err(MpkViolation::MissingPkruCheck {
                index: 0,
                offset: 20
            })
        );

        let mut jne_zero = build_clean_image();
        jne_zero[26] = 0x00; // JNE +0 bypass
        assert_eq!(
            verify_mpk_binary(&jne_zero, &cfg),
            Err(MpkViolation::MissingPkruCheck {
                index: 0,
                offset: 20
            })
        );

        let mut xrstors = build_clean_image();
        xrstors[36..39].copy_from_slice(&[0x0F, 0xC7, 0x1F]); // XRSTORS [RDI]
        assert_eq!(
            verify_mpk_binary(&xrstors, &cfg),
            Err(MpkViolation::RogueXrstor { offset: 36 })
        );
    }
}
