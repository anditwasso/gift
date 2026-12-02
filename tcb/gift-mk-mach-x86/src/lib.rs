// SPDX-License-Identifier: MPL-2.0
//! Gate 3: x86-64 machine-code safety verifier micro-kernel.
//!
//! Enforces:
//! - CET `endbr64` (`F3 0F 1E FA`) entry prologue when required.
//! - Zero raw `syscall` (`0F 05`), `sysenter` (`0F 34`), `int 0x80` (`CD 80`),
//!   `rdtsc` (`0F 31`), and `rdtscp` (`0F 01 F9`) byte sequences.
//! - Constant-time (`.text.gift_ct`) ban on variable-latency `div`/`idiv`
//!   (`F7 /6`, `F7 /7`, `F6 /6`, `F6 /7`).

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 5 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(5) {
    Some(id) => id,
    None => loop {},
};

/// Intel CET 64-bit indirect branch tracking prologue (`endbr64`).
pub const ENDBR64_BYTES: [u8; 4] = [0xF3, 0x0F, 0x1E, 0xFA];

/// Verification policy for x86-64 machine-code segments.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct X86VerifyPolicy {
    /// Require the code segment to begin with `endbr64` (`F3 0F 1E FA`).
    pub require_cet_endbr64: bool,
    /// Enable `.text.gift_ct` constant-time ban on `div`/`idiv` (`F7 /6`, `F7 /7`).
    pub ct_mode: bool,
}

impl X86VerifyPolicy {
    /// Standard Gate 3 policy: CET `endbr64` required, non-CT segment.
    #[must_use]
    pub const fn standard() -> Self {
        Self {
            require_cet_endbr64: true,
            ct_mode: false,
        }
    }

    /// Constant-time (`.text.gift_ct`) policy: CET `endbr64` required and `div`/`idiv` banned.
    #[must_use]
    pub const fn constant_time() -> Self {
        Self {
            require_cet_endbr64: true,
            ct_mode: true,
        }
    }
}

/// Fail-closed rejection reason produced by [`verify_x86_64`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum X86VerifyError {
    EmptyCode,
    MissingCetEndbr64,
    ForbiddenSyscall {
        offset: usize,
    },
    ForbiddenSysenter {
        offset: usize,
    },
    ForbiddenInt80 {
        offset: usize,
    },
    ForbiddenRdtsc {
        offset: usize,
    },
    ForbiddenRdtscp {
        offset: usize,
    },
    ForbiddenCtDiv {
        offset: usize,
        opcode: u8,
        reg_ext: u8,
    },
    ForbiddenCtTrap {
        offset: usize,
    },
    ExcessivePrefixes {
        offset: usize,
    },
    UnsupportedCtOpcode {
        offset: usize,
        opcode: u8,
    },
    TruncatedInstruction {
        offset: usize,
    },
}

/// Attested Gate 3 verification verdict bound to the exact machine-code slice.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct X86Verdict {
    pub receipt: CoreReceipt,
    pub instructions_checked: usize,
    pub cet_verified: bool,
    pub ct_mode: bool,
}

/// Verifies an x86-64 machine-code buffer under `policy` and seals a `CoreReceipt`.
///
/// # Errors
/// Returns [`X86VerifyError`] if the buffer is empty, lacks CET `endbr64`, or contains forbidden/unaligned opcodes.
pub fn verify_x86_64(code: &[u8], policy: X86VerifyPolicy) -> Result<X86Verdict, X86VerifyError> {
    if code.is_empty() {
        return Err(X86VerifyError::EmptyCode);
    }

    if policy.require_cet_endbr64 && !starts_with_bytes(code, &ENDBR64_BYTES) {
        return Err(X86VerifyError::MissingCetEndbr64);
    }

    scan_forbidden_raw_sequences(code)?;

    let instructions_checked = walk_instructions(code, policy.ct_mode)?;
    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, code);

    Ok(X86Verdict {
        receipt,
        instructions_checked,
        cet_verified: policy.require_cet_endbr64,
        ct_mode: policy.ct_mode,
    })
}

/// Baseline fail-closed compatibility stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

fn starts_with_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.get(..needle.len()) == Some(needle)
}

fn scan_forbidden_raw_sequences(code: &[u8]) -> Result<(), X86VerifyError> {
    let mut i = 0usize;
    while i < code.len() {
        let Some(rest) = code.get(i..) else {
            break;
        };
        if starts_with_bytes(rest, &[0x0F, 0x05]) {
            return Err(X86VerifyError::ForbiddenSyscall { offset: i });
        }
        if starts_with_bytes(rest, &[0x0F, 0x34]) {
            return Err(X86VerifyError::ForbiddenSysenter { offset: i });
        }
        if starts_with_bytes(rest, &[0xCD, 0x80]) {
            return Err(X86VerifyError::ForbiddenInt80 { offset: i });
        }
        if starts_with_bytes(rest, &[0x0F, 0x31]) {
            return Err(X86VerifyError::ForbiddenRdtsc { offset: i });
        }
        if starts_with_bytes(rest, &[0x0F, 0x01, 0xF9]) {
            return Err(X86VerifyError::ForbiddenRdtscp { offset: i });
        }
        i = match i.checked_add(1) {
            Some(next) => next,
            None => break,
        };
    }
    Ok(())
}

const fn is_legacy_prefix(b: u8) -> bool {
    matches!(
        b,
        0x26 | 0x2E | 0x36 | 0x3E | 0x64 | 0x65 | 0x66 | 0x67 | 0xF0 | 0xF2 | 0xF3
    )
}

fn checked_add_span(a: usize, b: usize, offset: usize) -> Result<usize, X86VerifyError> {
    a.checked_add(b)
        .ok_or(X86VerifyError::TruncatedInstruction { offset })
}

fn modrm_extra_len(code: &[u8], modrm_pos: usize) -> Result<usize, X86VerifyError> {
    let modrm = *code
        .get(modrm_pos)
        .ok_or(X86VerifyError::TruncatedInstruction { offset: modrm_pos })?;
    let mod_bits = modrm >> 6;
    let rm = modrm & 0x07;
    let mut extra = 1usize; // ModRM byte itself

    match mod_bits {
        0 => {
            if rm == 4 {
                let sib_pos = checked_add_span(modrm_pos, 1, modrm_pos)?;
                let sib = *code
                    .get(sib_pos)
                    .ok_or(X86VerifyError::TruncatedInstruction { offset: modrm_pos })?;
                extra = checked_add_span(extra, 1, modrm_pos)?;
                if (sib & 0x07) == 5 {
                    extra = checked_add_span(extra, 4, modrm_pos)?;
                }
            } else if rm == 5 {
                extra = checked_add_span(extra, 4, modrm_pos)?;
            }
        }
        1 => {
            if rm == 4 {
                extra = checked_add_span(extra, 1, modrm_pos)?;
            }
            extra = checked_add_span(extra, 1, modrm_pos)?;
        }
        2 => {
            if rm == 4 {
                extra = checked_add_span(extra, 1, modrm_pos)?;
            }
            extra = checked_add_span(extra, 4, modrm_pos)?;
        }
        _ => {}
    }

    let end = checked_add_span(modrm_pos, extra, modrm_pos)?;
    if end > code.len() {
        return Err(X86VerifyError::TruncatedInstruction { offset: modrm_pos });
    }
    Ok(extra)
}

fn walk_instructions(code: &[u8], ct_mode: bool) -> Result<usize, X86VerifyError> {
    let mut pc = 0usize;
    let mut count = 0usize;

    while pc < code.len() {
        let start = pc;
        if code
            .get(pc..)
            .is_some_and(|rest| starts_with_bytes(rest, &ENDBR64_BYTES))
        {
            pc = checked_advance(code.len(), pc, 4, start)?;
            count = checked_add_span(count, 1, start)?;
            continue;
        }

        let mut has_66 = false;
        let mut legacy_count = 0usize;
        while let Some(&b) = code.get(pc) {
            if !is_legacy_prefix(b) || legacy_count >= 4 {
                break;
            }
            if b == 0x66 {
                has_66 = true;
            }
            pc = checked_advance(code.len(), pc, 1, start)?;
            legacy_count = legacy_count
                .checked_add(1)
                .ok_or(X86VerifyError::ExcessivePrefixes { offset: start })?;
        }
        if code.get(pc).is_some_and(|&b| is_legacy_prefix(b)) {
            return Err(X86VerifyError::ExcessivePrefixes { offset: start });
        }

        let mut rex_w = false;
        if let Some(&b) = code.get(pc)
            && (0x40..=0x4F).contains(&b)
        {
            rex_w = (b & 0x08) != 0;
            pc = checked_advance(code.len(), pc, 1, start)?;
        }

        let op = *code
            .get(pc)
            .ok_or(X86VerifyError::TruncatedInstruction { offset: start })?;
        pc = checked_advance(code.len(), pc, 1, start)?;

        let imm_z = if has_66 && !rex_w { 2usize } else { 4usize };

        match op {
            0xF6 | 0xF7 => {
                let modrm = *code
                    .get(pc)
                    .ok_or(X86VerifyError::TruncatedInstruction { offset: start })?;
                let reg_ext = (modrm >> 3) & 0x07;
                if ct_mode && (reg_ext == 6 || reg_ext == 7) {
                    return Err(X86VerifyError::ForbiddenCtDiv {
                        offset: start,
                        opcode: op,
                        reg_ext,
                    });
                }
                let mlen = modrm_extra_len(code, pc)?;
                let imm = if reg_ext <= 1 {
                    if op == 0xF6 { 1 } else { imm_z }
                } else {
                    0
                };
                let delta = checked_add_span(mlen, imm, start)?;
                pc = checked_advance(code.len(), pc, delta, start)?;
            }
            0x0F => {
                let op2 = *code
                    .get(pc)
                    .ok_or(X86VerifyError::TruncatedInstruction { offset: start })?;
                pc = checked_advance(code.len(), pc, 1, start)?;
                match op2 {
                    0x80..=0x8F => {
                        pc = checked_advance(code.len(), pc, 4, start)?;
                    }
                    0x0B if ct_mode => {
                        return Err(X86VerifyError::ForbiddenCtTrap { offset: start });
                    }
                    0x1F | 0x40..=0x4F | 0x90..=0x9F | 0xAF | 0xB6 | 0xB7 | 0xBE | 0xBF => {
                        let mlen = modrm_extra_len(code, pc)?;
                        pc = checked_advance(code.len(), pc, mlen, start)?;
                    }
                    _ if ct_mode => {
                        return Err(X86VerifyError::UnsupportedCtOpcode {
                            offset: start,
                            opcode: op2,
                        });
                    }
                    _ => {}
                }
            }
            0x50..=0x5F | 0x90 | 0xC3 | 0xC9 | 0xF8 | 0xF9 | 0xFC | 0xFD => {}
            0x6A
            | 0x70..=0x7F
            | 0xB0..=0xB7
            | 0xEB
            | 0x04
            | 0x0C
            | 0x14
            | 0x1C
            | 0x24
            | 0x2C
            | 0x34
            | 0x3C
            | 0xA8 => {
                pc = checked_advance(code.len(), pc, 1, start)?;
            }
            0xC2 => {
                pc = checked_advance(code.len(), pc, 2, start)?;
            }
            0x68 | 0xE8 | 0xE9 => {
                pc = checked_advance(code.len(), pc, 4, start)?;
            }
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D | 0xA9 => {
                pc = checked_advance(code.len(), pc, imm_z, start)?;
            }
            0xB8..=0xBF => {
                let imm = if rex_w { 8 } else { imm_z };
                pc = checked_advance(code.len(), pc, imm, start)?;
            }
            0x00..=0x03
            | 0x08..=0x0B
            | 0x10..=0x13
            | 0x18..=0x1B
            | 0x20..=0x23
            | 0x28..=0x2B
            | 0x30..=0x33
            | 0x38..=0x3B
            | 0x63
            | 0x84..=0x8B
            | 0x8D
            | 0xD0..=0xD3
            | 0xFE
            | 0xFF => {
                let mlen = modrm_extra_len(code, pc)?;
                pc = checked_advance(code.len(), pc, mlen, start)?;
            }
            0x6B | 0x80 | 0x83 | 0xC0 | 0xC1 | 0xC6 => {
                let mlen = modrm_extra_len(code, pc)?;
                let delta = checked_add_span(mlen, 1, start)?;
                pc = checked_advance(code.len(), pc, delta, start)?;
            }
            0x69 | 0x81 | 0xC7 => {
                let mlen = modrm_extra_len(code, pc)?;
                let delta = checked_add_span(mlen, imm_z, start)?;
                pc = checked_advance(code.len(), pc, delta, start)?;
            }
            0xCC if ct_mode => return Err(X86VerifyError::ForbiddenCtTrap { offset: start }),
            _ if ct_mode => {
                return Err(X86VerifyError::UnsupportedCtOpcode {
                    offset: start,
                    opcode: op,
                });
            }
            _ => {}
        }

        count = checked_add_span(count, 1, start)?;
    }

    Ok(count)
}

fn checked_advance(
    len: usize,
    pc: usize,
    delta: usize,
    start: usize,
) -> Result<usize, X86VerifyError> {
    let next = pc
        .checked_add(delta)
        .ok_or(X86VerifyError::TruncatedInstruction { offset: start })?;
    if next > len {
        return Err(X86VerifyError::TruncatedInstruction { offset: start });
    }
    Ok(next)
}
