//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

use super::cursor::{Cursor, WireError};
use super::domains::{DOMAIN_TAG_13, ct_eq_bytes, domain_blake3};
use super::gfcbor1::{CborLimits, CborValue, decode_gfcbor1, encode_gfcbor1};
use super::limits::MAX_GSP2_PAYLOAD_BYTES;

// ============================================================================
// 8. GSP2 (`PersistedCps<S>` persisted state-machine snapshot: 64B LE header + GFCBOR1 + BLAKE3).
// ============================================================================

pub const GSP2_MAGIC: &[u8; 4] = b"GSP2";
pub const GSP2_VERSION: u16 = 2;
pub const GSP2_HEADER_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gsp2Snapshot {
    pub flags: u16,
    pub epoch_id: u64,
    pub schema_hash: [u8; 32],
    pub state_variant: u32,
    pub payload: CborValue,
}

impl Gsp2Snapshot {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let cbor_bytes = encode_gfcbor1(&self.payload, CborLimits::ZONE_C)?;
        if cbor_bytes.len() > MAX_GSP2_PAYLOAD_BYTES {
            return Err(WireError::LimitExceeded("MAX_GSP2_PAYLOAD_BYTES"));
        }
        let mut out = Vec::with_capacity(GSP2_HEADER_LEN + cbor_bytes.len() + 32);
        // 64B Header: 4 + 2 + 2 + 8 + 32 + 4 + 4 + 8 = 64
        out.extend_from_slice(GSP2_MAGIC);
        out.extend_from_slice(&GSP2_VERSION.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.epoch_id.to_le_bytes());
        out.extend_from_slice(&self.schema_hash);
        out.extend_from_slice(&self.state_variant.to_le_bytes());
        out.extend_from_slice(&(cbor_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes()); // reserved = 0
        out.extend_from_slice(&cbor_bytes);

        let digest = domain_blake3(DOMAIN_TAG_13, &[(1, &out)])?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        if bytes.len() < GSP2_HEADER_LEN + 32 {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - 32;
        let frame_body = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;
        let expected_digest = domain_blake3(DOMAIN_TAG_13, &[(1, frame_body)])?;
        if !ct_eq_bytes(digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut cur = Cursor::new(frame_body);
        if cur.read_bytes(4)? != GSP2_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GSP2_VERSION {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        let epoch_id = cur.read_u64_le()?;
        let schema_hash = cur.read_array_32()?;
        let state_variant = cur.read_u32_le()?;
        let payload_len = cur.read_u32_le()? as usize;
        let reserved = cur.read_u64_le()?;
        if reserved != 0 {
            return Err(WireError::NonZeroReserved);
        }
        if payload_len > MAX_GSP2_PAYLOAD_BYTES {
            return Err(WireError::LimitExceeded("MAX_GSP2_PAYLOAD_BYTES"));
        }
        let cbor_slice = cur.read_bytes(payload_len)?;
        cur.finish_exact()?;

        let payload = decode_gfcbor1(cbor_slice, CborLimits::ZONE_C)?;
        Ok(Self {
            flags,
            epoch_id,
            schema_hash,
            state_variant,
            payload,
        })
    }
}
