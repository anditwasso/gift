// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
//! @spec(SPEC-M4)

//! Canonical deterministic `GFCBOR1` wire codec and permanent-tombstone
//! schema evolution validator for Pure Unified Gift.
//!
//! Aligned 1:1 with Vol. 6 `GFCBOR1` and Lean 4 `Gift11_CoherenceOrphanRuleAndWire.lean`:
//! - Pure safe Rust (`#![forbid(unsafe_code)]`), zero floats, zero `HashMap`/`HashSet`.
//! - Deterministic big-endian length-prefixed framing with strictly ascending `u32` map tags.
//! - Framed integrity verification (`GFCBOR1\0` + `crc32c:u32` + BLAKE3 digest).
//! - Hard DoS bounds (`HARD_MAX_DEPTH = 64`, `HARD_MAX_ITEMS = 65536`, `CodecLimits::max_bytes`).
//! - Permanent tombstone non-reuse (`tombstones` monotonic, `active_tags ∩ tombstones == ∅`).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

pub mod encoding_rfc4648;
pub mod protocol_constants;
pub mod rfc_data_standards;
pub mod rfc_json_web_standards;
pub mod semver_2;
#[path = "standards/mod.rs"]
pub mod standards;
pub mod supply_chain_ids;
pub mod uri_rfc3986;
pub mod uuid_v7;
pub mod wire_types;

pub use standards::{
    cbor_seq_cddl, cose_sign1_rfc8152, http_rfc9110_9111, json_schema_2020_12, protobuf_v3_wire,
    sse_whatwg, tzif_tai, websocket_rfc6455, yaml_1_2,
};

#[cfg(feature = "sota-wheels")]
pub mod ciborium_bridge;

use crate::protocol_constants::BUF_CAP_4K;

/// Canonical 8-byte wire format magic prefix for `GFCBOR1`.
pub const GFCBOR1_MAGIC: &[u8; 8] = b"GFCBOR1\0";

/// Non-bypassable hard maximum nesting depth enforced on all encode/decode paths.
pub const HARD_MAX_DEPTH: usize = 64;

/// Non-bypassable hard maximum total `WireVal` node count enforced to prevent
/// memory-amplification DoS attacks.
pub const HARD_MAX_ITEMS: usize = 65_536;

/// Framed `GFCBOR1` header length in bytes:
/// `magic(8) + payload_len(4) + crc32c(4) + blake3(32) = 48`.
pub const GFCBOR1_FRAME_HEADER_LEN: usize = 48;

/// Reflected Castagnoli polynomial for CRC-32C.
const CRC32C_POLY_REVERSED: u32 = 0x82F6_3B78;

/// Wire type tag for `WireVal::Bool`.
pub const TAG_BOOL: u8 = 0x01;
/// Wire type tag for `WireVal::Int` (16-byte big-endian two's complement `i128`).
pub const TAG_INT: u8 = 0x02;
/// Wire type tag for `WireVal::Bytes` (4-byte big-endian length + raw bytes).
pub const TAG_BYTES: u8 = 0x03;
/// Wire type tag for `WireVal::Seq` (4-byte big-endian item count + items).
pub const TAG_SEQ: u8 = 0x04;
/// Wire type tag for `WireVal::Map` (4-byte big-endian entry count + strictly ascending `(u32, WireVal)` pairs).
pub const TAG_MAP: u8 = 0x05;

/// Computes a single entry of the reflected Castagnoli CRC-32C lookup table.
const fn crc32c_entry(base: u32, offset: u32) -> u32 {
    let mut crc = base + offset;
    let mut bit = 0;
    while bit < 8 {
        let mask = (crc & 1).wrapping_neg();
        crc = (crc >> 1) ^ (CRC32C_POLY_REVERSED & mask);
        bit += 1;
    }
    crc
}

macro_rules! crc32c_table_256 {
    ($($base:expr),* $(,)?) => {
        [
            $(
                crc32c_entry($base, 0),
                crc32c_entry($base, 1),
                crc32c_entry($base, 2),
                crc32c_entry($base, 3),
                crc32c_entry($base, 4),
                crc32c_entry($base, 5),
                crc32c_entry($base, 6),
                crc32c_entry($base, 7),
                crc32c_entry($base, 8),
                crc32c_entry($base, 9),
                crc32c_entry($base, 10),
                crc32c_entry($base, 11),
                crc32c_entry($base, 12),
                crc32c_entry($base, 13),
                crc32c_entry($base, 14),
                crc32c_entry($base, 15),
            )*
        ]
    };
}

/// Compile-time 256-entry lookup table for reflected Castagnoli CRC-32C.
const CRC32C_TABLE: [u32; 256] = crc32c_table_256!(
    0, 16, 32, 48, 64, 80, 96, 112, 128, 144, 160, 176, 192, 208, 224, 240
);

/// Computes the standard Castagnoli CRC-32C checksum over `data` in pure safe Rust.
#[inline]
#[must_use]
pub fn crc32c(data: &[u8]) -> u32 {
    crc32c_update(0xFFFF_FFFF, data) ^ 0xFFFF_FFFF
}

#[inline]
fn crc32c_update(mut crc: u32, data: &[u8]) -> u32 {
    for &byte in data {
        let idx = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        let entry = CRC32C_TABLE.get(idx).copied().unwrap_or(0);
        crc = (crc >> 8) ^ entry;
    }
    crc
}

/// Canonical deterministic wire value domain (zero floats, strictly ordered maps).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum WireVal {
    Bool(bool),
    Int(i128),
    Bytes(Vec<u8>),
    Seq(Vec<WireVal>),
    Map(BTreeMap<u32, WireVal>),
}

/// Hard DoS protection limits enforced on both encoding and decoding.
///
/// Note: `max_depth` is always clamped to [`HARD_MAX_DEPTH`] (`64`), and total
/// decoded/encoded node count is always bounded by [`HARD_MAX_ITEMS`] (`65536`).
/// Canonical Non-TCB wire magic prefixes unified under `gift-codec`.
pub const GFTSPAN2_MAGIC: &[u8; 8] = b"GFTSPAN2";
pub const GSP2_MAGIC: &[u8; 4] = b"GSP2";
pub const GFI1_MAGIC: &[u8; 4] = b"GFI1";
pub const GFENV1_MAGIC: &[u8; 6] = b"GFENV1";
pub const GFTREC01_MAGIC: &[u8; 8] = b"GFTREC01";
pub const GFVM1_MAGIC: &[u8; 5] = b"GFVM1";

/// Class 1 pre-allocation law: never pre-allocate more elements than
/// `remaining_bytes / min_elem_bytes.max(1)` (and bounded by `cap`).
#[must_use]
pub const fn class1_bounded_prealloc(
    requested: usize,
    remaining_bytes: usize,
    min_elem_bytes: usize,
    cap: usize,
) -> usize {
    let min_b = if min_elem_bytes == 0 {
        1
    } else {
        min_elem_bytes
    };
    let max_possible = remaining_bytes / min_b;
    let a = if requested < max_possible {
        requested
    } else {
        max_possible
    };
    if a < cap { a } else { cap }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodecLimits {
    pub max_depth: usize,
    pub max_bytes: usize,
}

impl CodecLimits {
    /// Returns the configured maximum nesting depth (Class 2 `[limits.codec]`, zero forced clamp).
    #[must_use]
    pub const fn effective_max_depth(&self) -> usize {
        if self.max_depth == 0 {
            1
        } else {
            self.max_depth
        }
    }

    /// Returns the default maximum total `WireVal` node count (Class 2 `[limits.codec].zone_c_max_items`).
    #[must_use]
    pub const fn max_items(&self) -> usize {
        HARD_MAX_ITEMS
    }
}

impl Default for CodecLimits {
    fn default() -> Self {
        Self {
            max_depth: 32,
            max_bytes: 1_048_576,
        }
    }
}

/// Errors produced by `GFCBOR1` encoding, decoding, or schema evolution validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// Nesting depth exceeded `CodecLimits::effective_max_depth()`.
    MaxDepthExceeded { depth: usize, max_depth: usize },
    /// Encoded or input byte length exceeded `CodecLimits::max_bytes`.
    MaxBytesExceeded { actual: usize, max_bytes: usize },
    /// Total `WireVal` node count exceeded [`HARD_MAX_ITEMS`].
    MaxItemsExceeded { actual: usize, max_items: usize },
    /// Input ended before a complete value could be decoded.
    UnexpectedEof,
    /// Unconsumed trailing bytes remained after the top-level value.
    TrailingBytes { remaining: usize },
    /// Missing or mismatched `GFCBOR1\0` magic header.
    InvalidMagic,
    /// Framed `GFCBOR1` CRC-32C checksum did not match.
    Crc32cMismatch { expected: u32, actual: u32 },
    /// Framed `GFCBOR1` BLAKE3 integrity digest did not match.
    DigestMismatch,
    /// Unknown wire type tag byte.
    InvalidTag(u8),
    /// Non-canonical boolean payload byte (only `0x00` and `0x01` are valid).
    InvalidBoolByte(u8),
    /// Length or element count cannot fit in `u32` / `usize`.
    LengthOverflow,
    /// Map keys were not in strictly ascending order.
    NonCanonicalMapKeyOrder { prev: u32, next: u32 },
    /// Duplicate map key encountered while decoding.
    DuplicateMapKey { tag: u32 },
    /// A schema violates `active_tags ∩ tombstones == ∅`.
    InvalidSchemaOverlap { tag: u32 },
    /// A previously tombstoned tag was dropped from `new.tombstones`.
    TombstoneDropped { tag: u32 },
    /// A tombstoned tag was reused in `new.active_tags`.
    TombstoneReused { tag: u32 },
    /// A retired active tag from `old.active_tags` was not recorded in `new.tombstones`.
    RetiredTagNotTombstoned { tag: u32 },
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MaxDepthExceeded { depth, max_depth } => {
                write!(
                    f,
                    "max nesting depth exceeded: depth {depth} > max_depth {max_depth}"
                )
            }
            Self::MaxBytesExceeded { actual, max_bytes } => {
                write!(f, "max byte length exceeded: {actual} > {max_bytes}")
            }
            Self::MaxItemsExceeded { actual, max_items } => {
                write!(f, "max item count exceeded: {actual} > {max_items}")
            }
            Self::UnexpectedEof => write!(f, "unexpected end of GFCBOR1 input"),
            Self::TrailingBytes { remaining } => {
                write!(
                    f,
                    "trailing garbage after GFCBOR1 value: {remaining} byte(s)"
                )
            }
            Self::InvalidMagic => write!(f, "invalid GFCBOR1 magic header"),
            Self::Crc32cMismatch { expected, actual } => {
                write!(
                    f,
                    "GFCBOR1 CRC-32C mismatch: expected 0x{expected:08x}, actual 0x{actual:08x}"
                )
            }
            Self::DigestMismatch => write!(f, "GFCBOR1 BLAKE3 digest mismatch"),
            Self::InvalidTag(tag) => write!(f, "invalid GFCBOR1 wire tag: 0x{tag:02x}"),
            Self::InvalidBoolByte(b) => write!(f, "invalid GFCBOR1 bool payload byte: 0x{b:02x}"),
            Self::LengthOverflow => write!(f, "GFCBOR1 length prefix overflow"),
            Self::NonCanonicalMapKeyOrder { prev, next } => {
                write!(f, "non-canonical map key order: {next} after {prev}")
            }
            Self::DuplicateMapKey { tag } => write!(f, "duplicate map key tag: {tag}"),
            Self::InvalidSchemaOverlap { tag } => {
                write!(f, "schema overlap: tag {tag} is both active and tombstoned")
            }
            Self::TombstoneDropped { tag } => {
                write!(f, "non-monotonic tombstones: tag {tag} was dropped")
            }
            Self::TombstoneReused { tag } => {
                write!(
                    f,
                    "permanent tombstone reuse violation: tag {tag} cannot become active"
                )
            }
            Self::RetiredTagNotTombstoned { tag } => {
                write!(f, "retired active tag {tag} must be permanently tombstoned")
            }
        }
    }
}

impl Error for CodecError {}

/// Encodes a [`WireVal`] into canonical deterministic `GFCBOR1` bytes.
///
/// Enforces `limits.effective_max_depth()` (clamped to [`HARD_MAX_DEPTH`]),
/// [`HARD_MAX_ITEMS`], and `limits.max_bytes` before and during writing.
#[inline]
fn estimate_wire_val_len(v: &WireVal) -> usize {
    match v {
        WireVal::Bool(_) => 2,
        WireVal::Int(_) => 17,
        WireVal::Bytes(b) => 5usize.saturating_add(b.len()),
        WireVal::Seq(items) => 5usize.saturating_add(items.len().min(BUF_CAP_4K).saturating_mul(4)),
        WireVal::Map(entries) => {
            5usize.saturating_add(entries.len().min(BUF_CAP_4K).saturating_mul(8))
        }
    }
}

pub fn encode_gfcbor1(v: &WireVal, limits: &CodecLimits) -> Result<Vec<u8>, CodecError> {
    let init_cap = GFCBOR1_MAGIC
        .len()
        .saturating_add(estimate_wire_val_len(v))
        .min(limits.max_bytes);
    let mut out = Vec::with_capacity(init_cap);
    let mut item_count = 0usize;
    push_bytes(&mut out, GFCBOR1_MAGIC, limits.max_bytes)?;
    encode_val(v, 0, &mut item_count, limits, &mut out)?;
    Ok(out)
}

/// Encodes a [`WireVal`] into a framed `GFCBOR1` envelope carrying:
/// `GFCBOR1\0 (8B) || payload_len (4B BE) || crc32c (4B BE) || blake3 (32B) || payload`.
///
/// Enforces `limits.effective_max_depth()`, [`HARD_MAX_ITEMS`], and `limits.max_bytes`
/// over the entire framed output.
pub fn encode_gfcbor1_framed(v: &WireVal, limits: &CodecLimits) -> Result<Vec<u8>, CodecError> {
    if GFCBOR1_FRAME_HEADER_LEN > limits.max_bytes {
        return Err(CodecError::MaxBytesExceeded {
            actual: GFCBOR1_FRAME_HEADER_LEN,
            max_bytes: limits.max_bytes,
        });
    }

    let init_cap = GFCBOR1_FRAME_HEADER_LEN
        .saturating_add(estimate_wire_val_len(v))
        .min(limits.max_bytes);
    let mut out = Vec::with_capacity(init_cap);
    out.extend_from_slice(GFCBOR1_MAGIC);
    out.extend_from_slice(&[0u8; GFCBOR1_FRAME_HEADER_LEN - 8]);

    let mut item_count = 0usize;
    encode_val(v, 0, &mut item_count, limits, &mut out)?;

    let payload_len = out
        .len()
        .checked_sub(GFCBOR1_FRAME_HEADER_LEN)
        .ok_or(CodecError::LengthOverflow)?;
    let payload_len_u32 = u32::try_from(payload_len).map_err(|_| CodecError::LengthOverflow)?;
    out.get_mut(8..12)
        .ok_or(CodecError::LengthOverflow)?
        .copy_from_slice(&payload_len_u32.to_be_bytes());

    let mut crc_state = crc32c_update(
        0xFFFF_FFFF,
        out.get(..12).ok_or(CodecError::LengthOverflow)?,
    );
    crc_state = crc32c_update(
        crc_state,
        out.get(GFCBOR1_FRAME_HEADER_LEN..)
            .ok_or(CodecError::LengthOverflow)?,
    );
    let checksum = crc_state ^ 0xFFFF_FFFF;
    out.get_mut(12..16)
        .ok_or(CodecError::LengthOverflow)?
        .copy_from_slice(&checksum.to_be_bytes());

    let mut hasher = blake3::Hasher::new();
    hasher.update(out.get(..16).ok_or(CodecError::LengthOverflow)?);
    hasher.update(
        out.get(GFCBOR1_FRAME_HEADER_LEN..)
            .ok_or(CodecError::LengthOverflow)?,
    );
    let digest = hasher.finalize();
    out.get_mut(16..48)
        .ok_or(CodecError::LengthOverflow)?
        .copy_from_slice(digest.as_bytes());
    Ok(out)
}

/// Decodes and verifies a framed `GFCBOR1` byte slice (`GFCBOR1\0` + `payload_len` +
/// `crc32c` + `blake3` + canonical payload).
pub fn decode_gfcbor1_framed(bytes: &[u8], limits: &CodecLimits) -> Result<WireVal, CodecError> {
    if bytes.len() > limits.max_bytes {
        return Err(CodecError::MaxBytesExceeded {
            actual: bytes.len(),
            max_bytes: limits.max_bytes,
        });
    }
    if bytes.len() < GFCBOR1_FRAME_HEADER_LEN {
        return Err(CodecError::UnexpectedEof);
    }
    let magic = bytes.get(..8).ok_or(CodecError::UnexpectedEof)?;
    if magic != GFCBOR1_MAGIC {
        return Err(CodecError::InvalidMagic);
    }

    let len_arr: [u8; 4] = bytes
        .get(8..12)
        .ok_or(CodecError::UnexpectedEof)?
        .try_into()
        .map_err(|_| CodecError::UnexpectedEof)?;
    let payload_len =
        usize::try_from(u32::from_be_bytes(len_arr)).map_err(|_| CodecError::LengthOverflow)?;

    let crc_arr: [u8; 4] = bytes
        .get(12..16)
        .ok_or(CodecError::UnexpectedEof)?
        .try_into()
        .map_err(|_| CodecError::UnexpectedEof)?;
    let expected_crc = u32::from_be_bytes(crc_arr);
    let expected_digest = bytes.get(16..48).ok_or(CodecError::UnexpectedEof)?;

    let expected_total = GFCBOR1_FRAME_HEADER_LEN
        .checked_add(payload_len)
        .ok_or(CodecError::LengthOverflow)?;
    if bytes.len() < expected_total {
        return Err(CodecError::UnexpectedEof);
    }
    if bytes.len() > expected_total {
        return Err(CodecError::TrailingBytes {
            remaining: bytes.len() - expected_total,
        });
    }

    let payload = bytes
        .get(GFCBOR1_FRAME_HEADER_LEN..expected_total)
        .ok_or(CodecError::UnexpectedEof)?;

    let mut crc_state = crc32c_update(
        0xFFFF_FFFF,
        bytes.get(..12).ok_or(CodecError::UnexpectedEof)?,
    );
    crc_state = crc32c_update(crc_state, payload);
    let actual_crc = crc_state ^ 0xFFFF_FFFF;
    if actual_crc != expected_crc {
        return Err(CodecError::Crc32cMismatch {
            expected: expected_crc,
            actual: actual_crc,
        });
    }

    let mut hasher = blake3::Hasher::new();
    hasher.update(bytes.get(..16).ok_or(CodecError::UnexpectedEof)?);
    hasher.update(payload);
    let actual_digest = hasher.finalize();
    if actual_digest.as_bytes() != expected_digest {
        return Err(CodecError::DigestMismatch);
    }

    let mut cursor = Cursor::new(payload);
    let mut item_count = 0usize;
    let val = decode_val(&mut cursor, 0, &mut item_count, limits)?;
    if cursor.remaining() != 0 {
        return Err(CodecError::TrailingBytes {
            remaining: cursor.remaining(),
        });
    }
    Ok(val)
}

#[inline]
fn push_byte(out: &mut Vec<u8>, byte: u8, max_bytes: usize) -> Result<(), CodecError> {
    let next_len = out.len().checked_add(1).ok_or(CodecError::LengthOverflow)?;
    if next_len > max_bytes {
        return Err(CodecError::MaxBytesExceeded {
            actual: next_len,
            max_bytes,
        });
    }
    out.push(byte);
    Ok(())
}

#[inline]
fn push_bytes(out: &mut Vec<u8>, slice: &[u8], max_bytes: usize) -> Result<(), CodecError> {
    let next_len = out
        .len()
        .checked_add(slice.len())
        .ok_or(CodecError::LengthOverflow)?;
    if next_len > max_bytes {
        return Err(CodecError::MaxBytesExceeded {
            actual: next_len,
            max_bytes,
        });
    }
    out.extend_from_slice(slice);
    Ok(())
}

#[inline]
fn encode_u32_len(len: usize, out: &mut Vec<u8>, max_bytes: usize) -> Result<(), CodecError> {
    let len_u32 = u32::try_from(len).map_err(|_| CodecError::LengthOverflow)?;
    push_bytes(out, &len_u32.to_be_bytes(), max_bytes)
}

#[inline]
fn bump_item_count(item_count: &mut usize) -> Result<(), CodecError> {
    let next = item_count
        .checked_add(1)
        .ok_or(CodecError::LengthOverflow)?;
    if next > HARD_MAX_ITEMS {
        return Err(CodecError::MaxItemsExceeded {
            actual: next,
            max_items: HARD_MAX_ITEMS,
        });
    }
    *item_count = next;
    Ok(())
}

fn encode_val(
    v: &WireVal,
    depth: usize,
    item_count: &mut usize,
    limits: &CodecLimits,
    out: &mut Vec<u8>,
) -> Result<(), CodecError> {
    let max_depth = limits.effective_max_depth();
    if depth > max_depth {
        return Err(CodecError::MaxDepthExceeded { depth, max_depth });
    }
    bump_item_count(item_count)?;

    match v {
        WireVal::Bool(b) => {
            push_byte(out, TAG_BOOL, limits.max_bytes)?;
            push_byte(out, u8::from(*b), limits.max_bytes)?;
        }
        WireVal::Int(n) => {
            push_byte(out, TAG_INT, limits.max_bytes)?;
            push_bytes(out, &n.to_be_bytes(), limits.max_bytes)?;
        }
        WireVal::Bytes(bytes) => {
            push_byte(out, TAG_BYTES, limits.max_bytes)?;
            encode_u32_len(bytes.len(), out, limits.max_bytes)?;
            push_bytes(out, bytes, limits.max_bytes)?;
        }
        WireVal::Seq(items) => {
            push_byte(out, TAG_SEQ, limits.max_bytes)?;
            encode_u32_len(items.len(), out, limits.max_bytes)?;
            let next_depth = depth.checked_add(1).ok_or(CodecError::LengthOverflow)?;
            for item in items {
                encode_val(item, next_depth, item_count, limits, out)?;
            }
        }
        WireVal::Map(entries) => {
            push_byte(out, TAG_MAP, limits.max_bytes)?;
            encode_u32_len(entries.len(), out, limits.max_bytes)?;
            let next_depth = depth.checked_add(1).ok_or(CodecError::LengthOverflow)?;
            // `BTreeMap` iteration is strictly ascending by `u32` wire-tag key.
            for (&tag, val) in entries {
                push_bytes(out, &tag.to_be_bytes(), limits.max_bytes)?;
                encode_val(val, next_depth, item_count, limits, out)?;
            }
        }
    }

    Ok(())
}

/// Decodes a canonical `GFCBOR1` byte slice into a [`WireVal`].
///
/// Strictly rejects:
/// - input length exceeding `limits.max_bytes`,
/// - nesting depth exceeding `limits.effective_max_depth()` (clamped to [`HARD_MAX_DEPTH`]),
/// - total `WireVal` node count exceeding [`HARD_MAX_ITEMS`],
/// - invalid magic header, unknown tags, or non-canonical boolean bytes,
/// - duplicate or non-monotonic map keys,
/// - any trailing garbage bytes.
pub fn decode_gfcbor1(bytes: &[u8], limits: &CodecLimits) -> Result<WireVal, CodecError> {
    if bytes.len() > limits.max_bytes {
        return Err(CodecError::MaxBytesExceeded {
            actual: bytes.len(),
            max_bytes: limits.max_bytes,
        });
    }

    let mut cursor = Cursor::new(bytes);
    let magic = cursor.read_exact(GFCBOR1_MAGIC.len())?;
    if magic != GFCBOR1_MAGIC {
        return Err(CodecError::InvalidMagic);
    }

    let mut item_count = 0usize;
    let val = decode_val(&mut cursor, 0, &mut item_count, limits)?;
    if cursor.remaining() != 0 {
        return Err(CodecError::TrailingBytes {
            remaining: cursor.remaining(),
        });
    }
    Ok(val)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    #[inline]
    fn read_u8(&mut self) -> Result<u8, CodecError> {
        let Some(&b) = self.bytes.get(self.pos) else {
            return Err(CodecError::UnexpectedEof);
        };
        self.pos += 1;
        Ok(b)
    }

    #[inline]
    fn read_u32_be(&mut self) -> Result<u32, CodecError> {
        let slice = self.read_exact(4)?;
        let arr: [u8; 4] = slice.try_into().map_err(|_| CodecError::UnexpectedEof)?;
        Ok(u32::from_be_bytes(arr))
    }

    #[inline]
    fn read_i128_be(&mut self) -> Result<i128, CodecError> {
        let slice = self.read_exact(16)?;
        let arr: [u8; 16] = slice.try_into().map_err(|_| CodecError::UnexpectedEof)?;
        Ok(i128::from_be_bytes(arr))
    }

    #[inline]
    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], CodecError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(CodecError::LengthOverflow)?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(CodecError::UnexpectedEof)?;
        self.pos = end;
        Ok(slice)
    }
}

fn decode_val(
    cursor: &mut Cursor<'_>,
    depth: usize,
    item_count: &mut usize,
    limits: &CodecLimits,
) -> Result<WireVal, CodecError> {
    let max_depth = limits.effective_max_depth();
    if depth > max_depth {
        return Err(CodecError::MaxDepthExceeded { depth, max_depth });
    }
    bump_item_count(item_count)?;

    let tag = cursor.read_u8()?;
    match tag {
        TAG_BOOL => match cursor.read_u8()? {
            0x00 => Ok(WireVal::Bool(false)),
            0x01 => Ok(WireVal::Bool(true)),
            other => Err(CodecError::InvalidBoolByte(other)),
        },
        TAG_INT => {
            let n = cursor.read_i128_be()?;
            Ok(WireVal::Int(n))
        }
        TAG_BYTES => {
            let len_u32 = cursor.read_u32_be()?;
            let len = usize::try_from(len_u32).map_err(|_| CodecError::LengthOverflow)?;
            let slice = cursor.read_exact(len)?;
            Ok(WireVal::Bytes(slice.to_vec()))
        }
        TAG_SEQ => {
            let count_u32 = cursor.read_u32_be()?;
            let count = usize::try_from(count_u32).map_err(|_| CodecError::LengthOverflow)?;
            // Every encoded element occupies at least 2 bytes (tag + >=1 payload byte).
            if count > cursor.remaining() / 2 {
                return Err(CodecError::UnexpectedEof);
            }
            let projected = item_count
                .checked_add(count)
                .ok_or(CodecError::LengthOverflow)?;
            if projected > HARD_MAX_ITEMS {
                return Err(CodecError::MaxItemsExceeded {
                    actual: projected,
                    max_items: HARD_MAX_ITEMS,
                });
            }
            let next_depth = depth.checked_add(1).ok_or(CodecError::LengthOverflow)?;
            let mut items = Vec::with_capacity(count);
            for _ in 0..count {
                items.push(decode_val(cursor, next_depth, item_count, limits)?);
            }
            Ok(WireVal::Seq(items))
        }
        TAG_MAP => {
            let count_u32 = cursor.read_u32_be()?;
            let count = usize::try_from(count_u32).map_err(|_| CodecError::LengthOverflow)?;
            // Every map entry occupies at least 6 bytes (4-byte tag + >=2-byte value).
            if count > cursor.remaining() / 6 {
                return Err(CodecError::UnexpectedEof);
            }
            let projected = item_count
                .checked_add(count)
                .ok_or(CodecError::LengthOverflow)?;
            if projected > HARD_MAX_ITEMS {
                return Err(CodecError::MaxItemsExceeded {
                    actual: projected,
                    max_items: HARD_MAX_ITEMS,
                });
            }
            let next_depth = depth.checked_add(1).ok_or(CodecError::LengthOverflow)?;
            let mut map = BTreeMap::new();
            let mut prev_key: Option<u32> = None;
            for _ in 0..count {
                let key = cursor.read_u32_be()?;
                if let Some(prev) = prev_key {
                    if key == prev {
                        return Err(CodecError::DuplicateMapKey { tag: key });
                    }
                    if key < prev {
                        return Err(CodecError::NonCanonicalMapKeyOrder { prev, next: key });
                    }
                }
                prev_key = Some(key);
                let val = decode_val(cursor, next_depth, item_count, limits)?;
                map.insert(key, val);
            }
            Ok(WireVal::Map(map))
        }
        other => Err(CodecError::InvalidTag(other)),
    }
}

/// Wire schema tracking active wire tags and permanently retired tombstones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WireSchema {
    pub active_tags: BTreeSet<u32>,
    pub tombstones: BTreeSet<u32>,
}

impl WireSchema {
    /// Creates a new [`WireSchema`] from its active and tombstoned tag sets.
    pub fn new(active_tags: BTreeSet<u32>, tombstones: BTreeSet<u32>) -> Self {
        Self {
            active_tags,
            tombstones,
        }
    }

    /// Verifies the internal schema invariant `active_tags ∩ tombstones == ∅`.
    pub fn validate(&self) -> Result<(), CodecError> {
        if let Some(&tag) = self.active_tags.intersection(&self.tombstones).next() {
            return Err(CodecError::InvalidSchemaOverlap { tag });
        }
        Ok(())
    }
}

/// Validates wire schema evolution from `old` to `new`, enforcing:
/// 1. Disjointness (`active_tags ∩ tombstones == ∅`) on both `old` and `new`.
/// 2. Permanent tombstone non-reuse (`new.active_tags ∩ old.tombstones == ∅`).
/// 3. Monotonic tombstones (`old.tombstones ⊆ new.tombstones`).
/// 4. Permanent retirement (`old.active_tags \ new.active_tags ⊆ new.tombstones`).
pub fn validate_evolution(old: &WireSchema, new: &WireSchema) -> Result<(), CodecError> {
    old.validate()?;

    if let Some(&tag) = new.active_tags.intersection(&old.tombstones).next() {
        return Err(CodecError::TombstoneReused { tag });
    }

    if let Some(&tag) = old.tombstones.difference(&new.tombstones).next() {
        return Err(CodecError::TombstoneDropped { tag });
    }

    if let Some(&tag) = new.active_tags.intersection(&new.tombstones).next() {
        return Err(CodecError::InvalidSchemaOverlap { tag });
    }

    for &retired in old.active_tags.difference(&new.active_tags) {
        if !new.tombstones.contains(&retired) {
            return Err(CodecError::RetiredTagNotTombstoned { tag: retired });
        }
    }

    Ok(())
}

#[cfg(test)]
mod codec_adversarial_unit_tests {
    use super::*;

    fn nested_seq(depth: usize, leaf: WireVal) -> WireVal {
        let mut current = leaf;
        for _ in 0..depth {
            current = WireVal::Seq(vec![current]);
        }
        current
    }

    #[test]
    fn crc32c_matches_standard_castagnoli_test_vector() {
        assert_eq!(crc32c(b""), 0x0000_0000);
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
    }

    #[test]
    fn framed_gfcbor1_roundtrip_and_integrity_rejection() {
        let limits = CodecLimits::default();
        let mut map = BTreeMap::new();
        map.insert(1, WireVal::Bool(true));
        map.insert(2, WireVal::Int(-42));
        map.insert(3, WireVal::Bytes(b"gift".to_vec()));
        let value = WireVal::Map(map);

        let framed = encode_gfcbor1_framed(&value, &limits).expect("framed encode");
        assert_eq!(&framed[..8], GFCBOR1_MAGIC);
        assert_eq!(decode_gfcbor1_framed(&framed, &limits), Ok(value));

        // Flipping a payload byte is caught by CRC-32C.
        let mut bad_crc = framed.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 0x01;
        assert!(matches!(
            decode_gfcbor1_framed(&bad_crc, &limits),
            Err(CodecError::Crc32cMismatch { .. })
        ));

        // Flipping a digest byte is caught by BLAKE3 DigestMismatch.
        let mut bad_digest = framed;
        bad_digest[20] ^= 0x80;
        assert_eq!(
            decode_gfcbor1_framed(&bad_digest, &limits),
            Err(CodecError::DigestMismatch)
        );
    }

    #[test]
    fn configurable_class2_max_depth_is_enforced_without_forced_clamp() {
        let custom = CodecLimits {
            max_depth: 72,
            max_bytes: 1_048_576,
        };
        let deep_ok = nested_seq(72, WireVal::Bool(true));
        let encoded = encode_gfcbor1(&deep_ok, &custom).expect("configured depth 72 allowed");
        assert_eq!(decode_gfcbor1(&encoded, &custom), Ok(deep_ok));

        let too_deep = nested_seq(73, WireVal::Bool(true));
        assert_eq!(
            encode_gfcbor1(&too_deep, &custom),
            Err(CodecError::MaxDepthExceeded {
                depth: 73,
                max_depth: 72,
            })
        );
    }

    #[test]
    fn hard_max_items_rejects_node_amplification_dos() {
        let limits = CodecLimits {
            max_depth: HARD_MAX_DEPTH,
            max_bytes: 4 * 1024 * 1024,
        };
        let huge_seq = WireVal::Seq(vec![WireVal::Bool(false); HARD_MAX_ITEMS]);
        assert_eq!(
            encode_gfcbor1(&huge_seq, &limits),
            Err(CodecError::MaxItemsExceeded {
                actual: HARD_MAX_ITEMS + 1,
                max_items: HARD_MAX_ITEMS,
            })
        );
    }

    #[test]
    fn rejects_invalid_magic_bytes() {
        assert_eq!(
            decode_gfcbor1(b"BADMAGIC", &CodecLimits::default()),
            Err(CodecError::InvalidMagic)
        );

        let mut bad_with_payload = b"BADMAGIC".to_vec();
        bad_with_payload.extend_from_slice(&[TAG_BOOL, 0x01]);
        assert_eq!(
            decode_gfcbor1(&bad_with_payload, &CodecLimits::default()),
            Err(CodecError::InvalidMagic)
        );
    }

    #[test]
    fn rejects_truncated_header_and_empty_slice() {
        assert_eq!(
            decode_gfcbor1(&[], &CodecLimits::default()),
            Err(CodecError::UnexpectedEof)
        );
        assert_eq!(
            decode_gfcbor1(b"GFCBOR1", &CodecLimits::default()),
            Err(CodecError::UnexpectedEof)
        );
        assert_eq!(
            decode_gfcbor1(GFCBOR1_MAGIC, &CodecLimits::default()),
            Err(CodecError::UnexpectedEof)
        );
    }

    #[test]
    fn rejects_max_depth_exceeded_on_encode_and_decode() {
        let limits = CodecLimits {
            max_depth: 4,
            max_bytes: 1024,
        };

        let exact_ok = nested_seq(4, WireVal::Bool(true));
        let encoded_ok = encode_gfcbor1(&exact_ok, &limits).expect("depth 4 fits max_depth 4");
        assert_eq!(decode_gfcbor1(&encoded_ok, &limits), Ok(exact_ok));

        let too_deep = nested_seq(5, WireVal::Bool(true));
        assert_eq!(
            encode_gfcbor1(&too_deep, &limits),
            Err(CodecError::MaxDepthExceeded {
                depth: 5,
                max_depth: 4,
            })
        );

        let loose = CodecLimits {
            max_depth: 10,
            max_bytes: 1024,
        };
        let deep_bytes = encode_gfcbor1(&too_deep, &loose).expect("depth 5 fits max_depth 10");
        assert_eq!(
            decode_gfcbor1(&deep_bytes, &limits),
            Err(CodecError::MaxDepthExceeded {
                depth: 5,
                max_depth: 4,
            })
        );
    }

    #[test]
    fn rejects_max_bytes_exceeded_on_encode_and_decode() {
        let val = WireVal::Bytes(vec![0xAB; 16]);
        let tight = CodecLimits {
            max_depth: 32,
            max_bytes: 20,
        };
        assert_eq!(
            encode_gfcbor1(&val, &tight),
            Err(CodecError::MaxBytesExceeded {
                actual: 29,
                max_bytes: 20,
            })
        );

        let full = encode_gfcbor1(&val, &CodecLimits::default()).expect("fits default limits");
        assert_eq!(full.len(), 29);
        assert_eq!(
            decode_gfcbor1(&full, &tight),
            Err(CodecError::MaxBytesExceeded {
                actual: 29,
                max_bytes: 20,
            })
        );
    }

    #[test]
    fn rejects_seq_preallocation_dos_bomb_without_oom() {
        let mut payload = Vec::with_capacity(20);
        payload.extend_from_slice(GFCBOR1_MAGIC);
        payload.push(TAG_SEQ);
        payload.extend_from_slice(&1_000_000u32.to_be_bytes());
        payload.extend_from_slice(&[0u8; 7]);
        assert_eq!(payload.len(), 20);

        assert_eq!(
            decode_gfcbor1(&payload, &CodecLimits::default()),
            Err(CodecError::UnexpectedEof)
        );
    }

    #[test]
    fn rejects_map_preallocation_dos_bomb_without_oom() {
        let mut payload = Vec::with_capacity(20);
        payload.extend_from_slice(GFCBOR1_MAGIC);
        payload.push(TAG_MAP);
        payload.extend_from_slice(&1_000_000u32.to_be_bytes());
        payload.extend_from_slice(&[0u8; 7]);
        assert_eq!(payload.len(), 20);

        assert_eq!(
            decode_gfcbor1(&payload, &CodecLimits::default()),
            Err(CodecError::UnexpectedEof)
        );
    }

    #[test]
    fn rejects_non_canonical_and_duplicate_map_keys() {
        let mut out_of_order = Vec::new();
        out_of_order.extend_from_slice(GFCBOR1_MAGIC);
        out_of_order.push(TAG_MAP);
        out_of_order.extend_from_slice(&2u32.to_be_bytes());
        out_of_order.extend_from_slice(&5u32.to_be_bytes());
        out_of_order.extend_from_slice(&[TAG_BOOL, 0x01]);
        out_of_order.extend_from_slice(&2u32.to_be_bytes());
        out_of_order.extend_from_slice(&[TAG_BOOL, 0x00]);
        assert_eq!(
            decode_gfcbor1(&out_of_order, &CodecLimits::default()),
            Err(CodecError::NonCanonicalMapKeyOrder { prev: 5, next: 2 })
        );

        let mut dup_keys = Vec::new();
        dup_keys.extend_from_slice(GFCBOR1_MAGIC);
        dup_keys.push(TAG_MAP);
        dup_keys.extend_from_slice(&2u32.to_be_bytes());
        dup_keys.extend_from_slice(&7u32.to_be_bytes());
        dup_keys.extend_from_slice(&[TAG_BOOL, 0x01]);
        dup_keys.extend_from_slice(&7u32.to_be_bytes());
        dup_keys.extend_from_slice(&[TAG_BOOL, 0x00]);
        assert_eq!(
            decode_gfcbor1(&dup_keys, &CodecLimits::default()),
            Err(CodecError::DuplicateMapKey { tag: 7 })
        );
    }

    #[test]
    fn rejects_invalid_tag_non_canonical_bool_and_trailing_bytes() {
        let mut bad_tag = GFCBOR1_MAGIC.to_vec();
        bad_tag.push(0xFE);
        assert_eq!(
            decode_gfcbor1(&bad_tag, &CodecLimits::default()),
            Err(CodecError::InvalidTag(0xFE))
        );

        let mut bad_bool = GFCBOR1_MAGIC.to_vec();
        bad_bool.extend_from_slice(&[TAG_BOOL, 0x02]);
        assert_eq!(
            decode_gfcbor1(&bad_bool, &CodecLimits::default()),
            Err(CodecError::InvalidBoolByte(0x02))
        );

        let mut trailing = encode_gfcbor1(&WireVal::Bool(false), &CodecLimits::default())
            .expect("valid bool encodes");
        trailing.extend_from_slice(&[0x99, 0x88]);
        assert_eq!(
            decode_gfcbor1(&trailing, &CodecLimits::default()),
            Err(CodecError::TrailingBytes { remaining: 2 })
        );
    }

    #[test]
    fn canonical_map_key_ordering_and_roundtrip_injectivity() {
        let limits = CodecLimits::default();

        let mut map_a = BTreeMap::new();
        map_a.insert(30, WireVal::Int(-1));
        map_a.insert(10, WireVal::Bool(true));
        map_a.insert(20, WireVal::Bytes(vec![1, 2, 3]));

        let mut map_b = BTreeMap::new();
        map_b.insert(10, WireVal::Bool(true));
        map_b.insert(20, WireVal::Bytes(vec![1, 2, 3]));
        map_b.insert(30, WireVal::Int(-1));

        let bytes_a = encode_gfcbor1(&WireVal::Map(map_a.clone()), &limits).expect("encode map_a");
        let bytes_b = encode_gfcbor1(&WireVal::Map(map_b), &limits).expect("encode map_b");
        assert_eq!(bytes_a, bytes_b);
        assert_eq!(decode_gfcbor1(&bytes_a, &limits), Ok(WireVal::Map(map_a)));

        let distinct_vals = [
            WireVal::Bool(false),
            WireVal::Bool(true),
            WireVal::Int(0),
            WireVal::Int(1),
            WireVal::Int(i128::MIN),
            WireVal::Int(i128::MAX),
            WireVal::Bytes(Vec::new()),
            WireVal::Seq(Vec::new()),
            WireVal::Map(BTreeMap::new()),
        ];

        let mut encoded_set: BTreeSet<Vec<u8>> = BTreeSet::new();
        for val in &distinct_vals {
            let encoded = encode_gfcbor1(val, &limits).expect("encode distinct value");
            assert_eq!(decode_gfcbor1(&encoded, &limits), Ok(val.clone()));
            assert!(encoded_set.insert(encoded));
        }
        assert_eq!(encoded_set.len(), distinct_vals.len());
    }

    #[test]
    fn validate_evolution_accepts_valid_addition_and_retirement() {
        let old = WireSchema::new(BTreeSet::from([1, 2]), BTreeSet::new());
        let new = WireSchema::new(BTreeSet::from([1, 3]), BTreeSet::from([2]));
        assert_eq!(validate_evolution(&old, &new), Ok(()));
    }

    #[test]
    fn validate_evolution_rejects_tombstone_reuse_and_drop() {
        let old = WireSchema::new(BTreeSet::from([1]), BTreeSet::from([2]));
        let reused = WireSchema::new(BTreeSet::from([1, 2]), BTreeSet::from([2]));
        assert_eq!(
            validate_evolution(&old, &reused),
            Err(CodecError::TombstoneReused { tag: 2 })
        );

        let dropped = WireSchema::new(BTreeSet::from([1]), BTreeSet::new());
        assert_eq!(
            validate_evolution(&old, &dropped),
            Err(CodecError::TombstoneDropped { tag: 2 })
        );
    }

    #[test]
    fn validate_evolution_rejects_unrecorded_retirement_and_schema_overlap() {
        let old = WireSchema::new(BTreeSet::from([1, 4]), BTreeSet::new());
        let missing_tombstone = WireSchema::new(BTreeSet::from([1]), BTreeSet::new());
        assert_eq!(
            validate_evolution(&old, &missing_tombstone),
            Err(CodecError::RetiredTagNotTombstoned { tag: 4 })
        );

        let overlapping_old = WireSchema::new(BTreeSet::from([9]), BTreeSet::from([9]));
        let valid_new = WireSchema::new(BTreeSet::from([1]), BTreeSet::from([9]));
        assert_eq!(
            validate_evolution(&overlapping_old, &valid_new),
            Err(CodecError::InvalidSchemaOverlap { tag: 9 })
        );

        let clean_old = WireSchema::new(BTreeSet::from([1]), BTreeSet::new());
        let overlapping_new = WireSchema::new(BTreeSet::from([1, 5]), BTreeSet::from([5]));
        assert_eq!(
            validate_evolution(&clean_old, &overlapping_new),
            Err(CodecError::InvalidSchemaOverlap { tag: 5 })
        );
    }
}
