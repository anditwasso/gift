//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

use super::cursor::{Cursor, WireError, bounded_cap};
use super::domains::{ct_eq_bytes, domain_sha256};
use super::limits::{
    DOMAIN_TAG_GFTSPAN2, GFTSPAN2_MAGIC, GFTSPAN2_VERSION, MAX_GFTSPAN2_BYTES, MAX_SYM_LEN,
    PREALLOC_CAP,
};

pub const GFTSPAN2_HEADER_LEN: usize = 52;
pub const GFTSPAN2_FLAG_HAS_DEFSYM: u16 = 1 << 0;
const DIGEST_LEN: usize = 32;
const FILE_PREFIX_LEN: usize = 9;
const SPAN_ENTRY_LEN: usize = 36;
const U32_LEN: usize = 4;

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
    /// Encodes the canonical `GFTSPAN2` table and its Domain 18 SHA-256 digest.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        if self.flags & !GFTSPAN2_FLAG_HAS_DEFSYM != 0 {
            return Err(WireError::NonZeroReserved);
        }
        let flags = if self.def_syms.is_empty() {
            0
        } else {
            GFTSPAN2_FLAG_HAS_DEFSYM
        };
        let mut out = Vec::with_capacity(self.encoded_len()?);
        // 52B Header: 8 + 2 + 2 + 4 + 4 + 32 = 52
        out.extend_from_slice(GFTSPAN2_MAGIC);
        out.extend_from_slice(&GFTSPAN2_VERSION.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(self.files.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.build_hash);

        for f in &self.files {
            out.extend_from_slice(&f.file_id.to_le_bytes());
            out.push(f.kind);
            out.extend_from_slice(&(f.path.len() as u32).to_le_bytes());
            out.extend_from_slice(f.path.as_bytes());
        }

        for e in &self.entries {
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

        if flags != 0 {
            out.extend_from_slice(&(self.def_syms.len() as u32).to_le_bytes());
            for sym in &self.def_syms {
                out.extend_from_slice(&(sym.len() as u32).to_le_bytes());
                out.extend_from_slice(sym.as_bytes());
            }
        }

        let digest = domain_sha256(DOMAIN_TAG_GFTSPAN2, &[(1, &out)])?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    fn encoded_len(&self) -> Result<usize, WireError> {
        let has_defs = !self.def_syms.is_empty();
        let fixed_len = GFTSPAN2_HEADER_LEN + DIGEST_LEN + if has_defs { U32_LEN } else { 0 };
        let mut len = fixed_len
            .saturating_add(self.files.len().saturating_mul(FILE_PREFIX_LEN))
            .saturating_add(self.entries.len().saturating_mul(SPAN_ENTRY_LEN))
            .saturating_add(self.def_syms.len().saturating_mul(U32_LEN));
        check_size(len)?;
        for text in self
            .files
            .iter()
            .map(|file| &file.path)
            .chain(&self.def_syms)
        {
            if text.len() > MAX_SYM_LEN {
                return Err(WireError::LimitExceeded("symbol len"));
            }
            if text.as_bytes().contains(&0) {
                return Err(WireError::InvalidUtf8OrNul);
            }
            len = len.saturating_add(text.len());
            check_size(len)?;
        }
        validate_records(&self.files, &self.entries)?;
        Ok(len)
    }

    /// Decodes a `GFTSPAN2` table after validating the digest, layout and bounds.
    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check_size(bytes.len())?;
        if bytes.len() < GFTSPAN2_HEADER_LEN + DIGEST_LEN {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - DIGEST_LEN;
        let payload = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;

        let mut cur = Cursor::new(payload);
        if cur.read_bytes(GFTSPAN2_MAGIC.len())? != GFTSPAN2_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GFTSPAN2_VERSION {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        if flags & !GFTSPAN2_FLAG_HAS_DEFSYM != 0 {
            return Err(WireError::NonZeroReserved);
        }
        let file_count = cur.read_u32_le()? as usize;
        let entry_count = cur.read_u32_le()? as usize;
        let build_hash = cur.read_array_32()?;
        let has_defs = flags & GFTSPAN2_FLAG_HAS_DEFSYM != 0;
        let min_table_len = file_count
            .saturating_mul(FILE_PREFIX_LEN)
            .saturating_add(entry_count.saturating_mul(SPAN_ENTRY_LEN))
            .saturating_add(if has_defs { U32_LEN } else { 0 });
        if min_table_len > cur.remaining() {
            return Err(WireError::UnexpectedEof);
        }
        let expected_digest = domain_sha256(DOMAIN_TAG_GFTSPAN2, &[(1, payload)])?;
        if !ct_eq_bytes(digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut files = Vec::with_capacity(bounded_cap(
            file_count,
            PREALLOC_CAP,
            cur.remaining(),
            FILE_PREFIX_LEN,
        ));
        for _ in 0..file_count {
            let file_id = cur.read_u32_le()?;
            let kind = cur.read_u8()?;
            let plen = cur.read_u32_le()? as usize;
            let path = cur.read_utf8_no_nul(plen)?;
            files.push(SpanFileEntry {
                file_id,
                kind,
                path,
            });
        }

        let mut entries = Vec::with_capacity(bounded_cap(
            entry_count,
            PREALLOC_CAP,
            cur.remaining(),
            SPAN_ENTRY_LEN,
        ));
        for _ in 0..entry_count {
            let ir_node_id = cur.read_u64_le()?;
            let file_id = cur.read_u32_le()?;
            let byte_start = cur.read_u32_le()?;
            let byte_end = cur.read_u32_le()?;
            let sugar_origin = cur.read_u32_le()?;
            let pass_origin = cur.read_u32_le()?;
            let zone = cur.read_u8()?;
            let kind = cur.read_u8()?;
            let reserved = cur.read_u16_le()?;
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
        if has_defs {
            let sym_cnt = cur.read_u32_le()? as usize;
            if sym_cnt == 0 {
                return Err(WireError::MissingMandatorySection(
                    "GFTSPAN2 definition symbols",
                ));
            }
            if sym_cnt.saturating_mul(U32_LEN) > cur.remaining() {
                return Err(WireError::UnexpectedEof);
            }
            def_syms =
                Vec::with_capacity(bounded_cap(sym_cnt, PREALLOC_CAP, cur.remaining(), U32_LEN));
            for _ in 0..sym_cnt {
                let slen = cur.read_u32_le()? as usize;
                def_syms.push(cur.read_utf8_no_nul(slen)?);
            }
        }
        cur.finish_exact()?;
        validate_records(&files, &entries)?;

        Ok(Self {
            flags,
            build_hash,
            files,
            entries,
            def_syms,
        })
    }
}

fn check_size(len: usize) -> Result<(), WireError> {
    if len > MAX_GFTSPAN2_BYTES {
        return Err(WireError::LimitExceeded("MAX_GFTSPAN2_BYTES"));
    }
    Ok(())
}

fn validate_records(files: &[SpanFileEntry], entries: &[SpanWireEntry]) -> Result<(), WireError> {
    if !files.is_sorted_by(|a, b| a.file_id < b.file_id) {
        return Err(WireError::NonCanonicalOrder("GFTSPAN2 file_id"));
    }
    if !entries.is_sorted_by(|a, b| a.ir_node_id < b.ir_node_id) {
        return Err(WireError::NonCanonicalOrder("GFTSPAN2 ir_node_id"));
    }
    for entry in entries {
        if entry.reserved != 0 {
            return Err(WireError::NonZeroReserved);
        }
        if entry.byte_start > entry.byte_end {
            return Err(WireError::NonCanonicalOrder("GFTSPAN2 byte range"));
        }
        if files
            .binary_search_by_key(&entry.file_id, |file| file.file_id)
            .is_err()
        {
            return Err(WireError::IndexOutOfBounds("GFTSPAN2 file_id"));
        }
    }
    Ok(())
}
