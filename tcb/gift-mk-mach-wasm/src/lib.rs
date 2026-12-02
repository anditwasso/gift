// SPDX-License-Identifier: MPL-2.0
//! Gate 3: Wasm-Det binary module validator micro-kernel.
//!
//! Enforces exact `\0asm` v1 header, valid LEB128 section framing without OOB/overflow,
//! and deterministic profile rules (no threads/shared-memory/atomic `0xFE`, bounded
//! linear memory `<= max_pages`).

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 6 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(6) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Canonical WebAssembly binary magic header (`\0asm`).
pub const WASM_MAGIC: [u8; 4] = *b"\0asm";

/// Canonical WebAssembly binary version 1 (little-endian `1u32`).
pub const WASM_VERSION_1: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

/// Default deterministic linear memory ceiling (256 pages = 16 MiB).
pub const DEFAULT_MAX_PAGES: u32 = 256;

/// Architectural WebAssembly 32-bit linear memory ceiling (65,536 pages = 4 GiB).
const WASM32_ARCH_MAX_PAGES: u32 = 65_536;

/// WebAssembly linear memory page size in bytes (64 KiB).
const WASM_PAGE_BYTES: u64 = 65_536;

/// Policy governing deterministic Wasm-Det module validation.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct WasmDetPolicy {
    pub max_pages: u32,
}

impl WasmDetPolicy {
    /// Creates a Wasm-Det validation policy enforcing `max_pages` linear memory.
    #[must_use]
    pub const fn new(max_pages: u32) -> Self {
        Self { max_pages }
    }

    /// Returns the default Wasm-Det policy (`DEFAULT_MAX_PAGES = 256`).
    #[must_use]
    pub const fn standard() -> Self {
        Self::new(DEFAULT_MAX_PAGES)
    }
}

/// Fail-closed rejection reason produced by [`verify_wasm_det`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WasmVerifyError {
    TruncatedHeader,
    InvalidMagic,
    UnsupportedVersion,
    UnknownSectionId { section_id: u8, offset: usize },
    OutOfOrderSection { section_id: u8, offset: usize },
    TruncatedLeb128 { offset: usize },
    Leb128Overflow { offset: usize },
    SectionOverflow { section_id: u8, offset: usize },
    TruncatedSection { section_id: u8, offset: usize },
    SharedMemoryForbidden { offset: usize },
    UnboundedMemory { offset: usize },
    MemoryExceedsMaxPages { pages: u32, max_pages: u32 },
    InvalidMemoryLimits { flags: u8, offset: usize },
    AtomicOpcodeForbidden { offset: usize },
    MalformedBody { offset: usize },
}

/// Attested Gate 3 verification verdict bound to the exact Wasm binary module.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct WasmVerdict {
    pub receipt: CoreReceipt,
    pub sections_checked: usize,
    pub code_bodies_checked: usize,
    pub max_declared_pages: u32,
}

/// Validate a Wasm-Det binary module under `policy` and seal a `CoreReceipt`.
///
/// # Errors
/// Returns [`WasmVerifyError`] if the binary header, LEB128 encoding, section
/// ordering, memory limits, or function bodies violate deterministic Wasm-Det rules.
pub fn verify_wasm_det(
    module: &[u8],
    policy: WasmDetPolicy,
) -> Result<WasmVerdict, WasmVerifyError> {
    use WasmVerifyError::*;

    let Some(header) = module.get(0..8) else {
        return Err(TruncatedHeader);
    };
    if header.get(0..4) != Some(WASM_MAGIC.as_slice()) {
        return Err(InvalidMagic);
    }
    if header.get(4..8) != Some(WASM_VERSION_1.as_slice()) {
        return Err(UnsupportedVersion);
    }

    let (mut pos, mut last_rank) = (8usize, 0u8);
    let (mut sections_checked, mut code_bodies_checked, mut max_declared_pages) =
        (0usize, 0usize, 0u32);

    while let Some(&section_id) = module.get(pos) {
        let sec_off = pos;
        pos = pos.checked_add(1).ok_or(SectionOverflow {
            section_id,
            offset: sec_off,
        })?;

        let rank = match section_id {
            0..=9 => section_id,
            12 => 10, // DataCount precedes Code in Wasm 2.0
            10 => 11,
            11 => 12,
            _ => {
                return Err(UnknownSectionId {
                    section_id,
                    offset: sec_off,
                });
            }
        };
        if rank != 0 {
            if rank <= last_rank {
                return Err(OutOfOrderSection {
                    section_id,
                    offset: sec_off,
                });
            }
            last_rank = rank;
        }

        let sec_len = usize::try_from(read_leb(module, &mut pos, 0, 5, true)?).map_err(|_| {
            SectionOverflow {
                section_id,
                offset: sec_off,
            }
        })?;
        let sec_end = pos.checked_add(sec_len).ok_or(SectionOverflow {
            section_id,
            offset: sec_off,
        })?;
        let sec_slice = module.get(pos..sec_end).ok_or(TruncatedSection {
            section_id,
            offset: sec_off,
        })?;

        let mut c = Cursor::new(sec_slice, pos);
        match section_id {
            2 => validate_import_section(&mut c, policy, &mut max_declared_pages)?,
            5 => {
                for _ in 0..c.u32_leb()? {
                    validate_memory_limits(&mut c, policy, &mut max_declared_pages)?;
                }
                c.eof()?;
            }
            10 => {
                let bodies = validate_code_section(&mut c)?;
                code_bodies_checked =
                    code_bodies_checked
                        .checked_add(bodies)
                        .ok_or(SectionOverflow {
                            section_id,
                            offset: sec_off,
                        })?;
            }
            _ => {}
        }
        pos = sec_end;
        sections_checked = sections_checked.checked_add(1).ok_or(SectionOverflow {
            section_id,
            offset: sec_off,
        })?;
    }

    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, module);
    Ok(WasmVerdict {
        receipt,
        sections_checked,
        code_bodies_checked,
        max_declared_pages,
    })
}

/// Baseline fail-closed compatibility stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

fn read_leb(
    data: &[u8],
    pos: &mut usize,
    base: usize,
    max_bytes: usize,
    checked_u32: bool,
) -> Result<u32, WasmVerifyError> {
    let start = base.saturating_add(*pos);
    let (mut val, mut shift) = (0u32, 0u32);
    for idx in 0..max_bytes {
        let b = *data
            .get(*pos)
            .ok_or(WasmVerifyError::TruncatedLeb128 { offset: start })?;
        *pos = pos
            .checked_add(1)
            .ok_or(WasmVerifyError::Leb128Overflow { offset: start })?;
        if checked_u32 && idx == 4 && (b & 0xF0) != 0 {
            return Err(WasmVerifyError::Leb128Overflow { offset: start });
        }
        if checked_u32 {
            let chunk = u32::from(b & 0x7F)
                .checked_shl(shift)
                .ok_or(WasmVerifyError::Leb128Overflow { offset: start })?;
            val |= chunk;
        }
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        if checked_u32 {
            shift = shift
                .checked_add(7)
                .ok_or(WasmVerifyError::Leb128Overflow { offset: start })?;
        }
    }
    Err(WasmVerifyError::Leb128Overflow { offset: start })
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
    base: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8], base: usize) -> Self {
        Self { data, pos: 0, base }
    }

    fn off(&self) -> usize {
        self.base.saturating_add(self.pos)
    }

    fn u8(&mut self) -> Result<u8, WasmVerifyError> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or(WasmVerifyError::MalformedBody { offset: self.off() })?;
        self.pos = self
            .pos
            .checked_add(1)
            .ok_or(WasmVerifyError::MalformedBody { offset: self.off() })?;
        Ok(b)
    }

    fn u32_leb(&mut self) -> Result<u32, WasmVerifyError> {
        read_leb(self.data, &mut self.pos, self.base, 5, true)
    }

    fn usize_leb(&mut self) -> Result<usize, WasmVerifyError> {
        let off = self.off();
        usize::try_from(self.u32_leb()?).map_err(|_| WasmVerifyError::MalformedBody { offset: off })
    }

    fn sleb(&mut self, max_bytes: usize) -> Result<(), WasmVerifyError> {
        read_leb(self.data, &mut self.pos, self.base, max_bytes, false).map(|_| ())
    }

    fn skip_lebs(&mut self, count: usize) -> Result<(), WasmVerifyError> {
        for _ in 0..count {
            self.u32_leb()?;
        }
        Ok(())
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], WasmVerifyError> {
        let err = || WasmVerifyError::MalformedBody { offset: self.off() };
        let end = self.pos.checked_add(count).ok_or_else(err)?;
        let slice = self.data.get(self.pos..end).ok_or_else(err)?;
        self.pos = end;
        Ok(slice)
    }

    fn skip(&mut self, count: usize) -> Result<(), WasmVerifyError> {
        self.take(count).map(|_| ())
    }

    fn eof(&self) -> Result<(), WasmVerifyError> {
        (self.pos == self.data.len())
            .then_some(())
            .ok_or(WasmVerifyError::MalformedBody { offset: self.off() })
    }
}

fn validate_memory_limits(
    c: &mut Cursor<'_>,
    policy: WasmDetPolicy,
    max_declared: &mut u32,
) -> Result<(), WasmVerifyError> {
    use WasmVerifyError::*;

    let off = c.off();
    let flags = c.u8()?;
    if (flags & 0x02) != 0 {
        return Err(SharedMemoryForbidden { offset: off });
    }
    if (flags & !0x01) != 0 {
        return Err(InvalidMemoryLimits { flags, offset: off });
    }
    let min_pages = c.u32_leb()?;
    if (flags & 0x01) == 0 {
        return Err(UnboundedMemory { offset: off });
    }
    let max_pages = c.u32_leb()?;
    if min_pages > max_pages
        || max_pages > WASM32_ARCH_MAX_PAGES
        || u64::from(max_pages).checked_mul(WASM_PAGE_BYTES).is_none()
    {
        return Err(InvalidMemoryLimits { flags, offset: off });
    }
    if max_pages > policy.max_pages {
        return Err(MemoryExceedsMaxPages {
            pages: max_pages,
            max_pages: policy.max_pages,
        });
    }
    if max_pages > *max_declared {
        *max_declared = max_pages;
    }
    Ok(())
}

fn validate_import_section(
    c: &mut Cursor<'_>,
    policy: WasmDetPolicy,
    max_declared: &mut u32,
) -> Result<(), WasmVerifyError> {
    for _ in 0..c.u32_leb()? {
        let mod_len = c.usize_leb()?;
        c.skip(mod_len)?;
        let name_len = c.usize_leb()?;
        c.skip(name_len)?;
        match c.u8()? {
            0x00 => c.skip_lebs(1)?,
            0x01 => {
                c.skip(1)?;
                let flags = c.u8()?;
                if (flags & !0x01) != 0 {
                    return Err(WasmVerifyError::MalformedBody {
                        offset: c.off().saturating_sub(1),
                    });
                }
                let min_elems = c.u32_leb()?;
                if (flags & 0x01) != 0 {
                    let max_elems = c.u32_leb()?;
                    if min_elems > max_elems {
                        return Err(WasmVerifyError::MalformedBody { offset: c.off() });
                    }
                }
            }
            0x02 => validate_memory_limits(c, policy, max_declared)?,
            0x03 => c.skip(2)?,
            _ => {
                return Err(WasmVerifyError::MalformedBody {
                    offset: c.off().saturating_sub(1),
                });
            }
        }
    }
    c.eof()
}

fn validate_code_section(c: &mut Cursor<'_>) -> Result<usize, WasmVerifyError> {
    let body_count = c.usize_leb()?;
    for _ in 0..body_count {
        let body_size = c.usize_leb()?;
        let body_base = c.off();
        let body = c.take(body_size)?;
        validate_func_body(&mut Cursor::new(body, body_base))?;
    }
    c.eof()?;
    Ok(body_count)
}

fn validate_func_body(c: &mut Cursor<'_>) -> Result<(), WasmVerifyError> {
    use WasmVerifyError::*;

    let mut total_locals = 0u32;
    for _ in 0..c.u32_leb()? {
        let local_off = c.off();
        let group_count = c.u32_leb()?;
        total_locals = total_locals
            .checked_add(group_count)
            .ok_or(MalformedBody { offset: local_off })?;
        c.skip(1)?;
    }
    let mut last_op = None;
    while c.pos < c.data.len() {
        let op_off = c.off();
        let op = c.u8()?;
        last_op = Some(op);
        match op {
            0xFE => return Err(AtomicOpcodeForbidden { offset: op_off }),
            0x00 | 0x01 | 0x05 | 0x0B | 0x0F | 0x1A | 0x1B | 0x45..=0xC4 | 0xD1 => {}
            0x02..=0x04 => {
                let bt = *c.data.get(c.pos).ok_or(MalformedBody { offset: op_off })?;
                if matches!(bt, 0x40 | 0x6F | 0x70 | 0x7B..=0x7F) {
                    c.pos = c
                        .pos
                        .checked_add(1)
                        .ok_or(MalformedBody { offset: op_off })?;
                } else {
                    c.sleb(5)?;
                }
            }
            0x0C | 0x0D | 0x10 | 0x20..=0x26 | 0xD2 => c.skip_lebs(1)?,
            0x0E => {
                let count = c
                    .usize_leb()?
                    .checked_add(1)
                    .ok_or(MalformedBody { offset: op_off })?;
                c.skip_lebs(count)?;
            }
            0x11 | 0x28..=0x3E => c.skip_lebs(2)?,
            0x1C => {
                let n = c.usize_leb()?;
                c.skip(n)?;
            }
            0x3F | 0x40 | 0xD0 => c.skip(1)?,
            0x41 => c.sleb(5)?,
            0x42 => c.sleb(10)?,
            0x43 => c.skip(4)?,
            0x44 => c.skip(8)?,
            0xFC => match c.u32_leb()? {
                0..=7 => {}
                8 => {
                    c.skip_lebs(1)?;
                    c.skip(1)?;
                }
                9 | 13 | 15..=17 => c.skip_lebs(1)?,
                10 => c.skip(2)?,
                11 => c.skip(1)?,
                12 | 14 => c.skip_lebs(2)?,
                _ => return Err(MalformedBody { offset: op_off }),
            },
            _ => return Err(MalformedBody { offset: op_off }),
        }
    }
    if last_op != Some(0x0B) {
        return Err(MalformedBody { offset: c.off() });
    }
    Ok(())
}
