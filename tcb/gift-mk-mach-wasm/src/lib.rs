#![no_std]
#![forbid(unsafe_code)]

//! Gate 3: Wasm-Det binary module validator micro-kernel.
//!
//! Enforces exact `\0asm` v1 header, valid LEB128 section framing without OOB/overflow,
//! and deterministic profile rules (no threads/shared-memory/atomic `0xFE`, bounded
//! linear memory `<= max_pages`).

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

/// Policy governing deterministic Wasm-Det module validation.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct WasmDetPolicy {
    pub max_pages: u32,
}

impl WasmDetPolicy {
    #[must_use]
    pub const fn new(max_pages: u32) -> Self { Self { max_pages } }

    #[must_use]
    pub const fn standard() -> Self { Self { max_pages: DEFAULT_MAX_PAGES } }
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
pub fn verify_wasm_det(module: &[u8], policy: WasmDetPolicy) -> Result<WasmVerdict, WasmVerifyError> {
    if module.len() < 8 {
        return Err(WasmVerifyError::TruncatedHeader);
    }
    if module[0..4] != WASM_MAGIC {
        return Err(WasmVerifyError::InvalidMagic);
    }
    if module[4..8] != WASM_VERSION_1 {
        return Err(WasmVerifyError::UnsupportedVersion);
    }

    let (mut pos, mut last_rank) = (8usize, 0u8);
    let (mut sections_checked, mut code_bodies_checked, mut max_declared_pages) = (0usize, 0usize, 0u32);

    while pos < module.len() {
        let sec_off = pos;
        let section_id = module[pos];
        pos += 1;

        let rank = match section_id {
            0..=9 => section_id,
            12 => 10, // DataCount precedes Code in Wasm 2.0
            10 => 11,
            11 => 12,
            _ => return Err(WasmVerifyError::UnknownSectionId { section_id, offset: sec_off }),
        };
        if rank != 0 {
            if rank <= last_rank {
                return Err(WasmVerifyError::OutOfOrderSection { section_id, offset: sec_off });
            }
            last_rank = rank;
        }

        let sec_len = usize::try_from(read_u32_leb128(module, &mut pos)?)
            .map_err(|_| WasmVerifyError::SectionOverflow { section_id, offset: sec_off })?;
        let sec_end = pos
            .checked_add(sec_len)
            .ok_or(WasmVerifyError::SectionOverflow { section_id, offset: sec_off })?;
        if sec_end > module.len() {
            return Err(WasmVerifyError::TruncatedSection { section_id, offset: sec_off });
        }

        let payload = &module[pos..sec_end];
        match section_id {
            2 => validate_import_section(payload, pos, policy, &mut max_declared_pages)?,
            5 => validate_memory_section(payload, pos, policy, &mut max_declared_pages)?,
            10 => code_bodies_checked += validate_code_section(payload, pos)?,
            _ => {}
        }
        pos = sec_end;
        sections_checked += 1;
    }

    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, module);
    Ok(WasmVerdict { receipt, sections_checked, code_bodies_checked, max_declared_pages })
}

/// Wave 0 fail-closed compatibility stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel { EvidenceLevel::Trust }

fn read_u32_leb128(data: &[u8], pos: &mut usize) -> Result<u32, WasmVerifyError> {
    let start = *pos;
    let (mut val, mut shift) = (0u32, 0u32);
    for idx in 0..5 {
        let b = *data.get(*pos).ok_or(WasmVerifyError::TruncatedLeb128 { offset: start })?;
        *pos += 1;
        if idx == 4 && (b & 0xF0) != 0 {
            return Err(WasmVerifyError::Leb128Overflow { offset: start });
        }
        val |= u32::from(b & 0x7F) << shift;
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
    }
    Err(WasmVerifyError::Leb128Overflow { offset: start })
}

fn skip_sleb128(data: &[u8], pos: &mut usize, max_bytes: usize) -> Result<(), WasmVerifyError> {
    let start = *pos;
    for _ in 0..max_bytes {
        let b = *data.get(*pos).ok_or(WasmVerifyError::TruncatedLeb128 { offset: start })?;
        *pos += 1;
        if (b & 0x80) == 0 {
            return Ok(());
        }
    }
    Err(WasmVerifyError::Leb128Overflow { offset: start })
}

fn skip_bytes(data: &[u8], pos: &mut usize, count: usize, base: usize) -> Result<(), WasmVerifyError> {
    let end = pos.checked_add(count).ok_or(WasmVerifyError::MalformedBody { offset: base + *pos })?;
    if end > data.len() {
        return Err(WasmVerifyError::MalformedBody { offset: base + *pos });
    }
    *pos = end;
    Ok(())
}

fn validate_memory_limits(
    payload: &[u8],
    pos: &mut usize,
    base: usize,
    policy: WasmDetPolicy,
    max_declared: &mut u32,
) -> Result<(), WasmVerifyError> {
    let off = base + *pos;
    let flags = *payload.get(*pos).ok_or(WasmVerifyError::MalformedBody { offset: off })?;
    *pos += 1;
    if (flags & 0x02) != 0 {
        return Err(WasmVerifyError::SharedMemoryForbidden { offset: off });
    }
    if (flags & !0x01) != 0 {
        return Err(WasmVerifyError::InvalidMemoryLimits { flags, offset: off });
    }
    let min_pages = read_u32_leb128(payload, pos)?;
    if (flags & 0x01) == 0 {
        return Err(WasmVerifyError::UnboundedMemory { offset: off });
    }
    let max_pages = read_u32_leb128(payload, pos)?;
    if min_pages > max_pages {
        return Err(WasmVerifyError::InvalidMemoryLimits { flags, offset: off });
    }
    if max_pages > policy.max_pages {
        return Err(WasmVerifyError::MemoryExceedsMaxPages { pages: max_pages, max_pages: policy.max_pages });
    }
    if max_pages > *max_declared {
        *max_declared = max_pages;
    }
    Ok(())
}

fn validate_memory_section(
    payload: &[u8],
    base: usize,
    policy: WasmDetPolicy,
    max_declared: &mut u32,
) -> Result<(), WasmVerifyError> {
    let mut p = 0usize;
    for _ in 0..read_u32_leb128(payload, &mut p)? {
        validate_memory_limits(payload, &mut p, base, policy, max_declared)?;
    }
    if p != payload.len() {
        return Err(WasmVerifyError::MalformedBody { offset: base + p });
    }
    Ok(())
}

fn validate_import_section(
    payload: &[u8],
    base: usize,
    policy: WasmDetPolicy,
    max_declared: &mut u32,
) -> Result<(), WasmVerifyError> {
    let mut p = 0usize;
    for _ in 0..read_u32_leb128(payload, &mut p)? {
        let mod_len = read_u32_leb128(payload, &mut p)? as usize;
        skip_bytes(payload, &mut p, mod_len, base)?;
        let name_len = read_u32_leb128(payload, &mut p)? as usize;
        skip_bytes(payload, &mut p, name_len, base)?;
        let kind = *payload.get(p).ok_or(WasmVerifyError::MalformedBody { offset: base + p })?;
        p += 1;
        match kind {
            0x00 => { let _ = read_u32_leb128(payload, &mut p)?; }
            0x01 => {
                skip_bytes(payload, &mut p, 1, base)?;
                let flags = *payload.get(p).ok_or(WasmVerifyError::MalformedBody { offset: base + p })?;
                p += 1;
                let _ = read_u32_leb128(payload, &mut p)?;
                if (flags & 0x01) != 0 {
                    let _ = read_u32_leb128(payload, &mut p)?;
                }
            }
            0x02 => validate_memory_limits(payload, &mut p, base, policy, max_declared)?,
            0x03 => skip_bytes(payload, &mut p, 2, base)?,
            _ => return Err(WasmVerifyError::MalformedBody { offset: base + p - 1 }),
        }
    }
    if p != payload.len() {
        return Err(WasmVerifyError::MalformedBody { offset: base + p });
    }
    Ok(())
}

fn validate_code_section(payload: &[u8], base: usize) -> Result<usize, WasmVerifyError> {
    let mut p = 0usize;
    let body_count = read_u32_leb128(payload, &mut p)?;
    for _ in 0..body_count {
        let body_size = read_u32_leb128(payload, &mut p)? as usize;
        let body_end = p.checked_add(body_size).ok_or(WasmVerifyError::MalformedBody { offset: base + p })?;
        if body_end > payload.len() {
            return Err(WasmVerifyError::MalformedBody { offset: base + p });
        }
        validate_func_body(&payload[p..body_end], base + p)?;
        p = body_end;
    }
    if p != payload.len() {
        return Err(WasmVerifyError::MalformedBody { offset: base + p });
    }
    Ok(body_count as usize)
}

fn validate_func_body(body: &[u8], base: usize) -> Result<(), WasmVerifyError> {
    let mut p = 0usize;
    for _ in 0..read_u32_leb128(body, &mut p)? {
        let _ = read_u32_leb128(body, &mut p)?;
        skip_bytes(body, &mut p, 1, base)?;
    }
    while p < body.len() {
        let op_off = base + p;
        let op = body[p];
        p += 1;
        match op {
            0xFE => return Err(WasmVerifyError::AtomicOpcodeForbidden { offset: op_off }),
            0x00 | 0x01 | 0x05 | 0x0B | 0x0F | 0x1A | 0x1B | 0x45..=0xC4 | 0xD1 => {}
            0x02..=0x04 => {
                let bt = *body.get(p).ok_or(WasmVerifyError::MalformedBody { offset: op_off })?;
                if matches!(bt, 0x40 | 0x6F | 0x70 | 0x7B..=0x7F) { p += 1; } else { skip_sleb128(body, &mut p, 5)?; }
            }
            0x0C | 0x0D | 0x10 | 0x20..=0x26 | 0xD2 => { let _ = read_u32_leb128(body, &mut p)?; }
            0x0E => {
                for _ in 0..=read_u32_leb128(body, &mut p)? { let _ = read_u32_leb128(body, &mut p)?; }
            }
            0x11 | 0x28..=0x3E => {
                let _ = read_u32_leb128(body, &mut p)?;
                let _ = read_u32_leb128(body, &mut p)?;
            }
            0x1C => {
                let n = read_u32_leb128(body, &mut p)? as usize;
                skip_bytes(body, &mut p, n, base)?;
            }
            0x3F | 0x40 | 0xD0 => skip_bytes(body, &mut p, 1, base)?,
            0x41 => skip_sleb128(body, &mut p, 5)?,
            0x42 => skip_sleb128(body, &mut p, 10)?,
            0x43 => skip_bytes(body, &mut p, 4, base)?,
            0x44 => skip_bytes(body, &mut p, 8, base)?,
            0xFC => match read_u32_leb128(body, &mut p)? {
                0..=7 => {}
                8 => { let _ = read_u32_leb128(body, &mut p)?; skip_bytes(body, &mut p, 1, base)?; }
                9 | 13 | 15..=17 => { let _ = read_u32_leb128(body, &mut p)?; }
                10 => skip_bytes(body, &mut p, 2, base)?,
                11 => skip_bytes(body, &mut p, 1, base)?,
                12 | 14 => { let _ = read_u32_leb128(body, &mut p)?; let _ = read_u32_leb128(body, &mut p)?; }
                _ => return Err(WasmVerifyError::MalformedBody { offset: op_off }),
            },
            _ => return Err(WasmVerifyError::MalformedBody { offset: op_off }),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_minimal_wasm_module_attests_proven() {
        let module = [
            0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // \0asm v1
            0x01, 0x04, 0x01, 0x60, 0x00, 0x00, // Type: () -> ()
            0x03, 0x02, 0x01, 0x00, // Function: [type 0]
            0x05, 0x04, 0x01, 0x01, 0x01, 0x04, // Memory: bounded 1..=4 pages
            0x0A, 0x05, 0x01, 0x03, 0x00, 0x01, 0x0B, // Code: 0 locals, nop, end
        ];
        let verdict = verify_wasm_det(&module, WasmDetPolicy::standard()).expect("valid wasm");
        assert_eq!(verdict.receipt.mk_id(), MK_ID);
        assert_eq!(verdict.receipt.evidence(), EvidenceLevel::Proven);
        assert!(verdict.receipt.verify_payload(&module));
        assert_eq!((verdict.sections_checked, verdict.code_bodies_checked, verdict.max_declared_pages), (4, 1, 4));
    }

    #[test]
    fn rejects_bad_magic_and_version() {
        assert_eq!(verify_wasm_det(&[0x00, 0x61, 0x73, 0x58, 1, 0, 0, 0], WasmDetPolicy::standard()), Err(WasmVerifyError::InvalidMagic));
        assert_eq!(verify_wasm_det(&[0x00, 0x61, 0x73, 0x6D, 2, 0, 0, 0], WasmDetPolicy::standard()), Err(WasmVerifyError::UnsupportedVersion));
    }

    #[test]
    fn rejects_truncated_section_and_memory_violations() {
        let truncated = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x01, 0x0A, 0x01, 0x60];
        assert_eq!(verify_wasm_det(&truncated, WasmDetPolicy::standard()), Err(WasmVerifyError::TruncatedSection { section_id: 1, offset: 8 }));

        let shared = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x04, 0x01, 0x03, 0x01, 0x04];
        assert_eq!(verify_wasm_det(&shared, WasmDetPolicy::standard()), Err(WasmVerifyError::SharedMemoryForbidden { offset: 11 }));

        let unbounded = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x03, 0x01, 0x00, 0x01];
        assert_eq!(verify_wasm_det(&unbounded, WasmDetPolicy::standard()), Err(WasmVerifyError::UnboundedMemory { offset: 11 }));

        let too_big = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x05, 0x04, 0x01, 0x01, 0x01, 0x0A];
        assert_eq!(verify_wasm_det(&too_big, WasmDetPolicy::new(8)), Err(WasmVerifyError::MemoryExceedsMaxPages { pages: 10, max_pages: 8 }));
    }

    #[test]
    fn rejects_atomic_opcode_prefix_0xfe() {
        let atomic = [0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 0x0A, 0x07, 0x01, 0x05, 0x00, 0xFE, 0x03, 0x00, 0x0B];
        assert_eq!(verify_wasm_det(&atomic, WasmDetPolicy::standard()), Err(WasmVerifyError::AtomicOpcodeForbidden { offset: 13 }));
        assert_eq!(MK_ID.get(), 6);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
    }
}
