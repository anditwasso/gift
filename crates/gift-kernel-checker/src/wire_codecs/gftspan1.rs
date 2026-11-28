//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

use super::cursor::{Cursor, WireError, bounded_cap};
use super::domains::{DOMAIN_TAG_18, ct_eq_bytes, domain_blake3};
use super::limits::{MAX_GFTSPAN1_BYTES, MAX_SYM_LEN, PREALLOC_CAP};

// ============================================================================
// 6. GFTSPAN1 (`target/gift_spans.bin` source map table: 52B header + 36B fixed entries).
// ============================================================================

pub const GFTSPAN1_MAGIC: &[u8; 8] = b"GFTSPAN1";
pub const GFTSPAN1_VERSION: u16 = 1;
pub const GFTSPAN1_HEADER_LEN: usize = 52;
pub const GFTSPAN1_FLAG_HAS_DEFSYM: u16 = 1 << 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanFileEntry {
    pub file_id: u32,
    pub kind: u8, // 0=GiftSource, 1=ProfileSugar, 2=GeneratedRust, 3=NativeRustL4
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanWireEntry {
    pub ir_node_id: u64,
    pub file_id: u32,
    pub byte_start: u32,
    pub byte_end: u32,
    pub sugar_origin: u32,
    pub pass_origin: u32,
    pub zone: u8,
    pub kind: u8,
    pub reserved: u16,
    pub def_sym_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GftSpanTable {
    pub flags: u16,
    pub build_hash: [u8; 32],
    pub files: Vec<SpanFileEntry>,
    pub entries: Vec<SpanWireEntry>,
    pub def_syms: Vec<String>,
}

impl GftSpanTable {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut flags = self.flags & !GFTSPAN1_FLAG_HAS_DEFSYM;
        if !self.def_syms.is_empty() {
            flags |= GFTSPAN1_FLAG_HAS_DEFSYM;
        }
        let mut out = Vec::new();
        // 52B Header: 8 + 2 + 2 + 4 + 4 + 32 = 52
        out.extend_from_slice(GFTSPAN1_MAGIC);
        out.extend_from_slice(&GFTSPAN1_VERSION.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(self.files.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.build_hash);

        let mut prev_fid: Option<u32> = None;
        for f in &self.files {
            match prev_fid {
                Some(p) if f.file_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 file_id"));
                }
                _ => {}
            }
            prev_fid = Some(f.file_id);
            if f.path.len() > MAX_SYM_LEN || f.path.as_bytes().contains(&0) {
                return Err(WireError::InvalidUtf8OrNul);
            }
            out.extend_from_slice(&f.file_id.to_le_bytes());
            out.push(f.kind);
            out.extend_from_slice(&(f.path.len() as u32).to_le_bytes());
            out.extend_from_slice(f.path.as_bytes());
        }

        // Strictly ascending 36B fixed `SpanWireEntry`
        let mut prev_node: Option<u64> = None;
        for e in &self.entries {
            match prev_node {
                Some(p) if e.ir_node_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 ir_node_id"));
                }
                _ => {}
            }
            prev_node = Some(e.ir_node_id);
            if e.reserved != 0 {
                return Err(WireError::NonZeroReserved);
            }
            out.extend_from_slice(&e.ir_node_id.to_le_bytes()); // 8
            out.extend_from_slice(&e.file_id.to_le_bytes()); // 4
            out.extend_from_slice(&e.byte_start.to_le_bytes()); // 4
            out.extend_from_slice(&e.byte_end.to_le_bytes()); // 4
            out.extend_from_slice(&e.sugar_origin.to_le_bytes()); // 4
            out.extend_from_slice(&e.pass_origin.to_le_bytes()); // 4
            out.push(e.zone); // 1
            out.push(e.kind); // 1
            out.extend_from_slice(&0u16.to_le_bytes()); // 2
            out.extend_from_slice(&e.def_sym_id.to_le_bytes()); // 4 => 36B total
        }

        if (flags & GFTSPAN1_FLAG_HAS_DEFSYM) != 0 {
            out.extend_from_slice(&(self.def_syms.len() as u32).to_le_bytes());
            for sym in &self.def_syms {
                if sym.len() > MAX_SYM_LEN || sym.as_bytes().contains(&0) {
                    return Err(WireError::InvalidUtf8OrNul);
                }
                out.extend_from_slice(&(sym.len() as u32).to_le_bytes());
                out.extend_from_slice(sym.as_bytes());
            }
        }

        if out.len() + 32 > MAX_GFTSPAN1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFTSPAN1_BYTES"));
        }
        let digest = domain_blake3(DOMAIN_TAG_18, &[(1, &out)])?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        if bytes.len() > MAX_GFTSPAN1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFTSPAN1_BYTES"));
        }
        if bytes.len() < GFTSPAN1_HEADER_LEN + 32 {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - 32;
        let payload = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;
        let expected_digest = domain_blake3(DOMAIN_TAG_18, &[(1, payload)])?;
        if !ct_eq_bytes(digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut cur = Cursor::new(payload);
        if cur.read_bytes(8)? != GFTSPAN1_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GFTSPAN1_VERSION {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        if (flags & !GFTSPAN1_FLAG_HAS_DEFSYM) != 0 {
            return Err(WireError::NonZeroReserved);
        }
        let file_count = cur.read_u32_le()? as usize;
        let entry_count = cur.read_u32_le()? as usize;
        let build_hash = cur.read_array_32()?;

        let mut files =
            Vec::with_capacity(bounded_cap(file_count, PREALLOC_CAP, cur.remaining(), 9));
        let mut prev_fid: Option<u32> = None;
        for _ in 0..file_count {
            let file_id = cur.read_u32_le()?;
            match prev_fid {
                Some(p) if file_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 file_id"));
                }
                _ => {}
            }
            prev_fid = Some(file_id);
            let kind = cur.read_u8()?;
            let plen = cur.read_u32_le()? as usize;
            let path = cur.read_utf8_no_nul(plen)?;
            files.push(SpanFileEntry {
                file_id,
                kind,
                path,
            });
        }

        let mut entries =
            Vec::with_capacity(bounded_cap(entry_count, PREALLOC_CAP, cur.remaining(), 36));
        let mut prev_node: Option<u64> = None;
        for _ in 0..entry_count {
            let ir_node_id = cur.read_u64_le()?;
            match prev_node {
                Some(p) if ir_node_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 ir_node_id"));
                }
                _ => {}
            }
            prev_node = Some(ir_node_id);
            let file_id = cur.read_u32_le()?;
            let byte_start = cur.read_u32_le()?;
            let byte_end = cur.read_u32_le()?;
            let sugar_origin = cur.read_u32_le()?;
            let pass_origin = cur.read_u32_le()?;
            let zone = cur.read_u8()?;
            let kind = cur.read_u8()?;
            let reserved = cur.read_u16_le()?;
            if reserved != 0 {
                return Err(WireError::NonZeroReserved);
            }
            let def_sym_id = cur.read_u32_le()?;
            entries.push(SpanWireEntry {
                ir_node_id,
                file_id,
                byte_start,
                byte_end,
                sugar_origin,
                pass_origin,
                zone,
                kind,
                reserved,
                def_sym_id,
            });
        }

        let mut def_syms = Vec::new();
        if (flags & GFTSPAN1_FLAG_HAS_DEFSYM) != 0 {
            let sym_cnt = cur.read_u32_le()? as usize;
            def_syms = Vec::with_capacity(bounded_cap(sym_cnt, PREALLOC_CAP, cur.remaining(), 4));
            for _ in 0..sym_cnt {
                let slen = cur.read_u32_le()? as usize;
                def_syms.push(cur.read_utf8_no_nul(slen)?);
            }
        }
        cur.finish_exact()?;

        Ok(Self {
            flags,
            build_hash,
            files,
            entries,
            def_syms,
        })
    }
}
