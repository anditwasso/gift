// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Canonical deterministic `GFCBOR1` wire codec and permanent-tombstone
//! schema evolution validator for Pure Unified Gift.
//!
//! Aligned 1:1 with Vol. 6 `GFCBOR1` and Lean 4 `Gift11_CoherenceOrphanRuleAndWire.lean`:
//! - Pure `std` only, `#![forbid(unsafe_code)]`, zero floats, zero `HashMap`/`HashSet`.
//! - Deterministic big-endian length-prefixed framing with strictly ascending `u32` map tags.
//! - Hard DoS bounds (`CodecLimits::max_depth`, `CodecLimits::max_bytes`).
//! - Permanent tombstone non-reuse (`tombstones` monotonic, `active_tags ∩ tombstones == ∅`).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Canonical 8-byte wire format magic prefix for `GFCBOR1`.
pub const GFCBOR1_MAGIC: &[u8; 8] = b"GFCBOR1\0";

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodecLimits {
    pub max_depth: usize,
    pub max_bytes: usize,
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
    /// Nesting depth exceeded `CodecLimits::max_depth`.
    MaxDepthExceeded { depth: usize, max_depth: usize },
    /// Encoded or input byte length exceeded `CodecLimits::max_bytes`.
    MaxBytesExceeded { actual: usize, max_bytes: usize },
    /// Input ended before a complete value could be decoded.
    UnexpectedEof,
    /// Unconsumed trailing bytes remained after the top-level value.
    TrailingBytes { remaining: usize },
    /// Missing or mismatched `GFCBOR1\0` magic header.
    InvalidMagic,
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
                write!(f, "max nesting depth exceeded: depth {depth} > max_depth {max_depth}")
            }
            Self::MaxBytesExceeded { actual, max_bytes } => {
                write!(f, "max byte length exceeded: {actual} > {max_bytes}")
            }
            Self::UnexpectedEof => write!(f, "unexpected end of GFCBOR1 input"),
            Self::TrailingBytes { remaining } => {
                write!(f, "trailing garbage after GFCBOR1 value: {remaining} byte(s)")
            }
            Self::InvalidMagic => write!(f, "invalid GFCBOR1 magic header"),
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
                write!(f, "permanent tombstone reuse violation: tag {tag} cannot become active")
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
/// Enforces `limits.max_depth` and `limits.max_bytes` before and during writing.
pub fn encode_gfcbor1(v: &WireVal, limits: &CodecLimits) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    push_bytes(&mut out, GFCBOR1_MAGIC, limits.max_bytes)?;
    encode_val(v, 0, limits, &mut out)?;
    Ok(out)
}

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

fn encode_u32_len(len: usize, out: &mut Vec<u8>, max_bytes: usize) -> Result<(), CodecError> {
    let len_u32 = u32::try_from(len).map_err(|_| CodecError::LengthOverflow)?;
    push_bytes(out, &len_u32.to_be_bytes(), max_bytes)
}

fn encode_val(
    v: &WireVal,
    depth: usize,
    limits: &CodecLimits,
    out: &mut Vec<u8>,
) -> Result<(), CodecError> {
    if depth > limits.max_depth {
        return Err(CodecError::MaxDepthExceeded {
            depth,
            max_depth: limits.max_depth,
        });
    }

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
                encode_val(item, next_depth, limits, out)?;
            }
        }
        WireVal::Map(entries) => {
            push_byte(out, TAG_MAP, limits.max_bytes)?;
            encode_u32_len(entries.len(), out, limits.max_bytes)?;
            let next_depth = depth.checked_add(1).ok_or(CodecError::LengthOverflow)?;
            // `BTreeMap` iteration is strictly ascending by `u32` wire-tag key.
            for (&tag, val) in entries {
                push_bytes(out, &tag.to_be_bytes(), limits.max_bytes)?;
                encode_val(val, next_depth, limits, out)?;
            }
        }
    }

    Ok(())
}

/// Decodes a canonical `GFCBOR1` byte slice into a [`WireVal`].
///
/// Strictly rejects:
/// - input length exceeding `limits.max_bytes`,
/// - nesting depth exceeding `limits.max_depth`,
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

    let val = decode_val(&mut cursor, 0, limits)?;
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
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Result<u8, CodecError> {
        let slice = self.read_exact(1)?;
        Ok(slice[0])
    }

    fn read_u32_be(&mut self) -> Result<u32, CodecError> {
        let slice = self.read_exact(4)?;
        let arr: [u8; 4] = slice.try_into().map_err(|_| CodecError::UnexpectedEof)?;
        Ok(u32::from_be_bytes(arr))
    }

    fn read_i128_be(&mut self) -> Result<i128, CodecError> {
        let slice = self.read_exact(16)?;
        let arr: [u8; 16] = slice.try_into().map_err(|_| CodecError::UnexpectedEof)?;
        Ok(i128::from_be_bytes(arr))
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], CodecError> {
        let end = self.pos.checked_add(len).ok_or(CodecError::LengthOverflow)?;
        if end > self.bytes.len() {
            return Err(CodecError::UnexpectedEof);
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }
}

fn decode_val(
    cursor: &mut Cursor<'_>,
    depth: usize,
    limits: &CodecLimits,
) -> Result<WireVal, CodecError> {
    if depth > limits.max_depth {
        return Err(CodecError::MaxDepthExceeded {
            depth,
            max_depth: limits.max_depth,
        });
    }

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
            let next_depth = depth.checked_add(1).ok_or(CodecError::LengthOverflow)?;
            let mut items = Vec::with_capacity(count);
            for _ in 0..count {
                items.push(decode_val(cursor, next_depth, limits)?);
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
                let val = decode_val(cursor, next_depth, limits)?;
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
