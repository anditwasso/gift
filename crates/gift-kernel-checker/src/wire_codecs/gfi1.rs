//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

use std::collections::BTreeMap;

use super::cursor::{Cursor, WireError};
use super::domains::{DOMAIN_TAG_10, ct_eq_bytes, domain_sha256};
use super::limits::{MAX_GFI1_BYTES, MAX_SECTIONS};

// ============================================================================
// 5. GFI1 v2 (`.gift_iface` module interface contract: 208B LE header + 5-section directory).
// ============================================================================

pub const GFI1_MAGIC: &[u8; 4] = b"GFI1";
pub const GFI1_VERSION_V2: u16 = 2;
pub const GFI1_HEADER_LEN: usize = 208; // 16B header + 6 * 32B domain-separated hashes

pub const GFI1_SEC_PKG_META: u16 = 0x0001;
pub const GFI1_SEC_EXPORTS: u16 = 0x0002;
pub const GFI1_SEC_SPEC_SUMMARIES: u16 = 0x0003;
pub const GFI1_SEC_M0_SURFACE: u16 = 0x0004;
pub const GFI1_SEC_SCHEMA_WIRE_MANIFEST: u16 = 0x0005;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfi1Interface {
    pub flags: u16,
    pub type_effect_hash: [u8; 32],
    pub zone_seam_hash: [u8; 32],
    pub memir_contract_hash: [u8; 32],
    pub spec_summary_hash: [u8; 32],
    pub core_m0_surface_hash: [u8; 32],
    pub schema_wire_hash: [u8; 32],
    pub sections: BTreeMap<u16, Vec<u8>>,
}

impl Gfi1Interface {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        if self.sections.is_empty() || self.sections.len() > MAX_SECTIONS {
            return Err(WireError::LimitExceeded("GFI1 sections"));
        }
        let dir_bytes = self.sections.len() * 16;
        let body_bytes: usize = self.sections.values().map(|v| v.len()).sum();
        let total_len = GFI1_HEADER_LEN + dir_bytes + body_bytes + 32;
        if total_len > MAX_GFI1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFI1_BYTES"));
        }

        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(GFI1_MAGIC);
        out.extend_from_slice(&GFI1_VERSION_V2.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        out.extend_from_slice(&(self.sections.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.type_effect_hash);
        out.extend_from_slice(&self.zone_seam_hash);
        out.extend_from_slice(&self.memir_contract_hash);
        out.extend_from_slice(&self.spec_summary_hash);
        out.extend_from_slice(&self.core_m0_surface_hash);
        out.extend_from_slice(&self.schema_wire_hash);

        let mut off = (GFI1_HEADER_LEN + dir_bytes) as u32;
        for (&tag, data) in &self.sections {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&off.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
            off = off.saturating_add(data.len() as u32);
        }
        for data in self.sections.values() {
            out.extend_from_slice(data);
        }

        let digest = domain_sha256(DOMAIN_TAG_10, &[(1, &out)])?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        if bytes.len() > MAX_GFI1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFI1_BYTES"));
        }
        if bytes.len() < GFI1_HEADER_LEN + 32 {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - 32;
        let payload = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;
        let expected_digest = domain_sha256(DOMAIN_TAG_10, &[(1, payload)])?;
        if !ct_eq_bytes(digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut cur = Cursor::new(payload);
        if cur.read_bytes(4)? != GFI1_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GFI1_VERSION_V2 {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        let total_len = cur.read_u32_le()? as usize;
        if total_len != bytes.len() {
            return Err(WireError::LengthMismatch {
                expected: total_len,
                actual: bytes.len(),
            });
        }
        let sec_count = cur.read_u32_le()? as usize;
        if sec_count == 0 || sec_count > MAX_SECTIONS {
            return Err(WireError::LimitExceeded("GFI1 sec_count"));
        }
        let type_effect_hash = cur.read_array_32()?;
        let zone_seam_hash = cur.read_array_32()?;
        let memir_contract_hash = cur.read_array_32()?;
        let spec_summary_hash = cur.read_array_32()?;
        let core_m0_surface_hash = cur.read_array_32()?;
        let schema_wire_hash = cur.read_array_32()?;

        let mut expected_off = GFI1_HEADER_LEN + sec_count * 16;
        let mut prev_tag: u16 = 0;
        let mut sections = BTreeMap::new();
        for _ in 0..sec_count {
            let tag = cur.read_u16_le()?;
            if cur.read_u16_le()? != 0 {
                return Err(WireError::NonZeroReserved);
            }
            if tag <= prev_tag {
                return Err(WireError::NonCanonicalOrder("GFI1 section order"));
            }
            prev_tag = tag;
            let off = cur.read_u32_le()? as usize;
            let len = cur.read_u32_le()? as usize;
            let _elems = cur.read_u32_le()?;
            if off != expected_off {
                return Err(WireError::NonContiguousSection);
            }
            expected_off = off.checked_add(len).ok_or(WireError::UnexpectedEof)?;
            let slice = payload
                .get(off..expected_off)
                .ok_or(WireError::UnexpectedEof)?;
            sections.insert(tag, slice.to_vec());
        }
        if expected_off != body_end {
            return Err(WireError::NonContiguousSection);
        }

        Ok(Self {
            flags,
            type_effect_hash,
            zone_seam_hash,
            memir_contract_hash,
            spec_summary_hash,
            core_m0_surface_hash,
            schema_wire_hash,
            sections,
        })
    }
}
