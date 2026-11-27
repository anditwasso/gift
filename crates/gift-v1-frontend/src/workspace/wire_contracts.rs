// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 Canonical Cross-Crate Binary Wire Contracts.
//!
//! Pure `std`, deterministic, little-endian binary codecs for:
//! - **GFTSPAN1** (`target/gift_spans.bin`): source span table with FNV-1a64 integrity checksum.
//! - **GFI1** (`.gift_iface`): 4-hash module interface tuple for incremental early-cutoff decisions.
//! - **GFC1**: FlexCert proof envelope framing and header/digest verification.

use std::error::Error;
use std::fmt;

/// Magic header for `target/gift_spans.bin` (`GFTSPAN1`).
pub const GFTSPAN1_MAGIC: &[u8; 8] = b"GFTSPAN1";

/// Supported format version for `GFTSPAN1`.
pub const GFTSPAN1_VERSION: u16 = 1;

/// Fixed serialized byte size of a single [`SpanRecord`] (5 x `u32`).
pub const GFTSPAN1_RECORD_SIZE: usize = 20;

/// Magic header for `.gift_iface` (`GFI1`).
pub const GFI1_MAGIC: &[u8; 4] = b"GFI1";

/// Supported format version for `GFI1`.
pub const GFI1_VERSION: u16 = 1;

/// Magic header for FlexCert envelopes (`GFC1`).
pub const GFC1_MAGIC: &[u8; 4] = b"GFC1";

/// Supported format version for `GFC1`.
pub const GFC1_VERSION: u16 = 1;

/// 64-bit FNV-1a offset basis.
pub const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// 64-bit FNV-1a prime.
pub const FNV1A_64_PRIME: u64 = 0x0100_0000_01b3;

/// Errors returned while decoding or verifying Gift v1.0 binary wire payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// Leading magic bytes did not match the expected contract identifier.
    BadMagic,
    /// Wire format version is not supported by this decoder.
    UnsupportedVersion,
    /// Input buffer ended before the declared header, payload, or checksum completed.
    TruncatedPayload,
    /// Computed FNV-1a64 checksum/digest did not match the trailing checksum or frame bounds.
    ChecksumMismatch,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => write!(f, "invalid wire magic header"),
            Self::UnsupportedVersion => write!(f, "unsupported wire format version"),
            Self::TruncatedPayload => write!(f, "truncated wire payload"),
            Self::ChecksumMismatch => write!(f, "wire checksum mismatch"),
        }
    }
}

impl Error for WireError {}

/// Computes a deterministic 64-bit FNV-1a checksum over `data`.
pub fn fnv1a_64(data: &[u8]) -> u64 {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    for &byte in data {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

fn read_bytes<'a>(bytes: &'a [u8], offset: &mut usize, len: usize) -> Result<&'a [u8], WireError> {
    let end = offset.checked_add(len).ok_or(WireError::TruncatedPayload)?;
    let slice = bytes.get(*offset..end).ok_or(WireError::TruncatedPayload)?;
    *offset = end;
    Ok(slice)
}

fn read_u16_le(bytes: &[u8], offset: &mut usize) -> Result<u16, WireError> {
    let slice = read_bytes(bytes, offset, 2)?;
    let arr: [u8; 2] = slice.try_into().map_err(|_| WireError::TruncatedPayload)?;
    Ok(u16::from_le_bytes(arr))
}

fn read_u32_le(bytes: &[u8], offset: &mut usize) -> Result<u32, WireError> {
    let slice = read_bytes(bytes, offset, 4)?;
    let arr: [u8; 4] = slice.try_into().map_err(|_| WireError::TruncatedPayload)?;
    Ok(u32::from_le_bytes(arr))
}

fn read_u64_le(bytes: &[u8], offset: &mut usize) -> Result<u64, WireError> {
    let slice = read_bytes(bytes, offset, 8)?;
    let arr: [u8; 8] = slice.try_into().map_err(|_| WireError::TruncatedPayload)?;
    Ok(u64::from_le_bytes(arr))
}

// ============================================================================
// GFTSPAN1 (target/gift_spans.bin)
// ============================================================================

/// A single source-span entry stored in a `GFTSPAN1` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpanRecord {
    pub file_id: u32,
    pub start_byte: u32,
    pub end_byte: u32,
    pub line: u32,
    pub col: u32,
}

/// Canonical binary span table (`target/gift_spans.bin`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanTable {
    pub version: u16,
    pub entries: Vec<SpanRecord>,
}

impl SpanTable {
    /// Creates a new `SpanTable` using the current canonical [`GFTSPAN1_VERSION`].
    pub fn new(entries: Vec<SpanRecord>) -> Self {
        Self {
            version: GFTSPAN1_VERSION,
            entries,
        }
    }

    /// Encodes this span table into the `GFTSPAN1` little-endian binary wire format:
    /// `magic (8B) || version (u16 LE) || count (u32 LE) || records (20B * count) || fnv1a64 (u64 LE)`.
    pub fn encode_gftspan1(&self) -> Vec<u8> {
        let count = u32::try_from(self.entries.len()).expect("span entry count exceeds u32::MAX");
        let capacity = GFTSPAN1_MAGIC.len() + 2 + 4 + self.entries.len() * GFTSPAN1_RECORD_SIZE + 8;
        let mut out = Vec::with_capacity(capacity);

        out.extend_from_slice(GFTSPAN1_MAGIC);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());

        for record in &self.entries {
            out.extend_from_slice(&record.file_id.to_le_bytes());
            out.extend_from_slice(&record.start_byte.to_le_bytes());
            out.extend_from_slice(&record.end_byte.to_le_bytes());
            out.extend_from_slice(&record.line.to_le_bytes());
            out.extend_from_slice(&record.col.to_le_bytes());
        }

        let checksum = fnv1a_64(&out);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    /// Decodes and verifies a `GFTSPAN1` binary payload into a [`SpanTable`].
    pub fn decode_gftspan1(bytes: &[u8]) -> Result<SpanTable, WireError> {
        decode_gftspan1(bytes)
    }
}

/// Decodes and verifies a `GFTSPAN1` binary payload into a [`SpanTable`].
pub fn decode_gftspan1(bytes: &[u8]) -> Result<SpanTable, WireError> {
    let mut offset = 0usize;

    let magic = read_bytes(bytes, &mut offset, GFTSPAN1_MAGIC.len())?;
    if magic != GFTSPAN1_MAGIC {
        return Err(WireError::BadMagic);
    }

    let version = read_u16_le(bytes, &mut offset)?;
    if version != GFTSPAN1_VERSION {
        return Err(WireError::UnsupportedVersion);
    }

    let count = read_u32_le(bytes, &mut offset)? as usize;
    let records_len = count
        .checked_mul(GFTSPAN1_RECORD_SIZE)
        .ok_or(WireError::TruncatedPayload)?;
    let checksum_offset = offset
        .checked_add(records_len)
        .ok_or(WireError::TruncatedPayload)?;
    let expected_total = checksum_offset
        .checked_add(8)
        .ok_or(WireError::TruncatedPayload)?;

    if bytes.len() < expected_total {
        return Err(WireError::TruncatedPayload);
    }
    if bytes.len() != expected_total {
        return Err(WireError::ChecksumMismatch);
    }

    let expected_checksum = fnv1a_64(&bytes[..checksum_offset]);
    let mut checksum_cursor = checksum_offset;
    let stored_checksum = read_u64_le(bytes, &mut checksum_cursor)?;
    if expected_checksum != stored_checksum {
        return Err(WireError::ChecksumMismatch);
    }

    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let file_id = read_u32_le(bytes, &mut offset)?;
        let start_byte = read_u32_le(bytes, &mut offset)?;
        let end_byte = read_u32_le(bytes, &mut offset)?;
        let line = read_u32_le(bytes, &mut offset)?;
        let col = read_u32_le(bytes, &mut offset)?;
        entries.push(SpanRecord {
            file_id,
            start_byte,
            end_byte,
            line,
            col,
        });
    }

    Ok(SpanTable { version, entries })
}

// ============================================================================
// GFI1 (.gift_iface 4-hash interface tuple for early cutoff)
// ============================================================================

/// Canonical 4-hash interface tuple (`.gift_iface`) used for incremental early cutoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftInterfaceTuple {
    pub module_name: String,
    pub ast_hash: u64,
    pub sig_hash: u64,
    pub effect_hash: u64,
    pub proof_hash: u64,
}

impl GiftInterfaceTuple {
    /// Encodes this interface tuple into the `GFI1` little-endian binary wire format:
    /// `magic (4B) || version (u16 LE) || name_len (u32 LE) || name_utf8 || ast_hash || sig_hash || effect_hash || proof_hash || fnv1a64 (u64 LE)`.
    pub fn encode_gfi1(&self) -> Vec<u8> {
        let name_bytes = self.module_name.as_bytes();
        let name_len = u32::try_from(name_bytes.len()).expect("module name length exceeds u32::MAX");
        let capacity = GFI1_MAGIC.len() + 2 + 4 + name_bytes.len() + (4 * 8) + 8;
        let mut out = Vec::with_capacity(capacity);

        out.extend_from_slice(GFI1_MAGIC);
        out.extend_from_slice(&GFI1_VERSION.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&self.ast_hash.to_le_bytes());
        out.extend_from_slice(&self.sig_hash.to_le_bytes());
        out.extend_from_slice(&self.effect_hash.to_le_bytes());
        out.extend_from_slice(&self.proof_hash.to_le_bytes());

        let checksum = fnv1a_64(&out);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    /// Decodes and verifies a `GFI1` binary payload into a [`GiftInterfaceTuple`].
    pub fn decode_gfi1(bytes: &[u8]) -> Result<GiftInterfaceTuple, WireError> {
        decode_gfi1(bytes)
    }
}

/// Decodes and verifies a `GFI1` binary payload into a [`GiftInterfaceTuple`].
pub fn decode_gfi1(bytes: &[u8]) -> Result<GiftInterfaceTuple, WireError> {
    let mut offset = 0usize;

    let magic = read_bytes(bytes, &mut offset, GFI1_MAGIC.len())?;
    if magic != GFI1_MAGIC {
        return Err(WireError::BadMagic);
    }

    let version = read_u16_le(bytes, &mut offset)?;
    if version != GFI1_VERSION {
        return Err(WireError::UnsupportedVersion);
    }

    let name_len = read_u32_le(bytes, &mut offset)? as usize;
    let hashes_and_name_len = name_len
        .checked_add(4 * 8)
        .ok_or(WireError::TruncatedPayload)?;
    let checksum_offset = offset
        .checked_add(hashes_and_name_len)
        .ok_or(WireError::TruncatedPayload)?;
    let expected_total = checksum_offset
        .checked_add(8)
        .ok_or(WireError::TruncatedPayload)?;

    if bytes.len() < expected_total {
        return Err(WireError::TruncatedPayload);
    }
    if bytes.len() != expected_total {
        return Err(WireError::ChecksumMismatch);
    }

    let expected_checksum = fnv1a_64(&bytes[..checksum_offset]);
    let mut checksum_cursor = checksum_offset;
    let stored_checksum = read_u64_le(bytes, &mut checksum_cursor)?;
    if expected_checksum != stored_checksum {
        return Err(WireError::ChecksumMismatch);
    }

    let name_slice = read_bytes(bytes, &mut offset, name_len)?;
    let module_name =
        String::from_utf8(name_slice.to_vec()).map_err(|_| WireError::ChecksumMismatch)?;

    let ast_hash = read_u64_le(bytes, &mut offset)?;
    let sig_hash = read_u64_le(bytes, &mut offset)?;
    let effect_hash = read_u64_le(bytes, &mut offset)?;
    let proof_hash = read_u64_le(bytes, &mut offset)?;

    Ok(GiftInterfaceTuple {
        module_name,
        ast_hash,
        sig_hash,
        effect_hash,
        proof_hash,
    })
}

/// Returns `true` iff downstream dependents can early-cutoff recompilation:
/// `sig_hash`, `effect_hash`, and `proof_hash` all match even if `ast_hash` changed.
pub fn can_early_cutoff(old: &GiftInterfaceTuple, new: &GiftInterfaceTuple) -> bool {
    old.sig_hash == new.sig_hash
        && old.effect_hash == new.effect_hash
        && old.proof_hash == new.proof_hash
}

// ============================================================================
// GFC1 FlexCert Envelope Framing
// ============================================================================

/// Decoded `GFC1` FlexCert binary envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Envelope {
    pub version: u16,
    pub payload: Vec<u8>,
    pub digest: u64,
}

/// Encodes a FlexCert payload into a `GFC1` binary envelope:
/// `magic (4B) || version (u16 LE) || payload_len (u32 LE) || payload || digest (fnv1a64 u64 LE)`.
pub fn encode_gfc1_envelope(version: u16, payload: &[u8]) -> Vec<u8> {
    let payload_len = u32::try_from(payload.len()).expect("GFC1 payload length exceeds u32::MAX");
    let capacity = GFC1_MAGIC.len() + 2 + 4 + payload.len() + 8;
    let mut out = Vec::with_capacity(capacity);

    out.extend_from_slice(GFC1_MAGIC);
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(payload);

    let digest = fnv1a_64(&out);
    out.extend_from_slice(&digest.to_le_bytes());
    out
}

/// Decodes and verifies a `GFC1` FlexCert binary envelope header, payload, and digest.
pub fn decode_gfc1_envelope(bytes: &[u8]) -> Result<Gfc1Envelope, WireError> {
    let mut offset = 0usize;

    let magic = read_bytes(bytes, &mut offset, GFC1_MAGIC.len())?;
    if magic != GFC1_MAGIC {
        return Err(WireError::BadMagic);
    }

    let version = read_u16_le(bytes, &mut offset)?;
    if version != GFC1_VERSION {
        return Err(WireError::UnsupportedVersion);
    }

    let payload_len = read_u32_le(bytes, &mut offset)? as usize;
    let digest_offset = offset
        .checked_add(payload_len)
        .ok_or(WireError::TruncatedPayload)?;
    let expected_total = digest_offset
        .checked_add(8)
        .ok_or(WireError::TruncatedPayload)?;

    if bytes.len() < expected_total {
        return Err(WireError::TruncatedPayload);
    }
    if bytes.len() != expected_total {
        return Err(WireError::ChecksumMismatch);
    }

    let expected_digest = fnv1a_64(&bytes[..digest_offset]);
    let mut digest_cursor = digest_offset;
    let stored_digest = read_u64_le(bytes, &mut digest_cursor)?;
    if expected_digest != stored_digest {
        return Err(WireError::ChecksumMismatch);
    }

    let payload = read_bytes(bytes, &mut offset, payload_len)?.to_vec();

    Ok(Gfc1Envelope {
        version,
        payload,
        digest: stored_digest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gftspan1_roundtrip_multiple_records() {
        let table = SpanTable::new(vec![
            SpanRecord {
                file_id: 0,
                start_byte: 0,
                end_byte: 42,
                line: 1,
                col: 1,
            },
            SpanRecord {
                file_id: 7,
                start_byte: 120,
                end_byte: 185,
                line: 12,
                col: 5,
            },
        ]);

        let encoded = table.encode_gftspan1();
        assert_eq!(&encoded[..8], GFTSPAN1_MAGIC);

        let decoded = decode_gftspan1(&encoded).expect("valid GFTSPAN1 payload should decode");
        assert_eq!(decoded, table);
        assert_eq!(SpanTable::decode_gftspan1(&encoded), Ok(table));
    }

    #[test]
    fn gftspan1_roundtrip_empty_table() {
        let table = SpanTable::new(Vec::new());
        let encoded = table.encode_gftspan1();
        let decoded = decode_gftspan1(&encoded).expect("empty GFTSPAN1 table should decode");
        assert_eq!(decoded, table);
    }

    #[test]
    fn gftspan1_rejects_bad_magic() {
        let table = SpanTable::new(vec![SpanRecord {
            file_id: 1,
            start_byte: 10,
            end_byte: 20,
            line: 2,
            col: 3,
        }]);
        let mut encoded = table.encode_gftspan1();
        encoded[0] = b'X';
        assert_eq!(decode_gftspan1(&encoded), Err(WireError::BadMagic));
    }

    #[test]
    fn gftspan1_rejects_unsupported_version() {
        let table = SpanTable {
            version: 99,
            entries: Vec::new(),
        };
        let encoded = table.encode_gftspan1();
        assert_eq!(decode_gftspan1(&encoded), Err(WireError::UnsupportedVersion));
    }

    #[test]
    fn gftspan1_rejects_truncated_and_corrupted_payloads() {
        let table = SpanTable::new(vec![SpanRecord {
            file_id: 3,
            start_byte: 50,
            end_byte: 75,
            line: 4,
            col: 9,
        }]);
        let encoded = table.encode_gftspan1();

        assert_eq!(decode_gftspan1(&[]), Err(WireError::TruncatedPayload));
        assert_eq!(
            decode_gftspan1(&encoded[..encoded.len() - 1]),
            Err(WireError::TruncatedPayload)
        );

        let mut flipped_body = encoded.clone();
        flipped_body[14] ^= 0x01;
        assert_eq!(decode_gftspan1(&flipped_body), Err(WireError::ChecksumMismatch));

        let mut flipped_checksum = encoded.clone();
        let last_idx = flipped_checksum.len() - 1;
        flipped_checksum[last_idx] ^= 0x80;
        assert_eq!(
            decode_gftspan1(&flipped_checksum),
            Err(WireError::ChecksumMismatch)
        );

        let mut with_trailing = encoded;
        with_trailing.push(0x00);
        assert_eq!(
            decode_gftspan1(&with_trailing),
            Err(WireError::ChecksumMismatch)
        );
    }

    #[test]
    fn gfi1_roundtrip_and_error_cases() {
        let iface = GiftInterfaceTuple {
            module_name: String::from("core::ledger::transfer"),
            ast_hash: 0x1111_2222_3333_4444,
            sig_hash: 0x5555_6666_7777_8888,
            effect_hash: 0x9999_aaaa_bbbb_cccc,
            proof_hash: 0xdddd_eeee_ffff_0001,
        };

        let encoded = iface.encode_gfi1();
        assert_eq!(&encoded[..4], GFI1_MAGIC);

        let decoded = decode_gfi1(&encoded).expect("valid GFI1 payload should decode");
        assert_eq!(decoded, iface);
        assert_eq!(GiftInterfaceTuple::decode_gfi1(&encoded), Ok(iface));

        let mut bad_magic = encoded.clone();
        bad_magic[3] = b'2';
        assert_eq!(decode_gfi1(&bad_magic), Err(WireError::BadMagic));

        let mut bad_version = encoded.clone();
        bad_version[4] = 2;
        bad_version[5] = 0;
        assert_eq!(decode_gfi1(&bad_version), Err(WireError::UnsupportedVersion));

        assert_eq!(
            decode_gfi1(&encoded[..encoded.len() - 4]),
            Err(WireError::TruncatedPayload)
        );

        let mut corrupted = encoded;
        corrupted[12] ^= 0xff;
        assert_eq!(decode_gfi1(&corrupted), Err(WireError::ChecksumMismatch));
    }

    #[test]
    fn gfi1_early_cutoff_logic() {
        let base = GiftInterfaceTuple {
            module_name: String::from("wallet::escrow"),
            ast_hash: 0xaaaa,
            sig_hash: 0xbbbb,
            effect_hash: 0xcccc,
            proof_hash: 0xdddd,
        };

        // Only AST changed (e.g. private body refactor or comment/formatting edit): early cutoff allowed.
        let ast_only_changed = GiftInterfaceTuple {
            ast_hash: 0x9999,
            ..base.clone()
        };
        assert!(can_early_cutoff(&base, &base));
        assert!(can_early_cutoff(&base, &ast_only_changed));

        // Signature changed: must recompile dependents.
        let sig_changed = GiftInterfaceTuple {
            sig_hash: 0x1234,
            ..base.clone()
        };
        assert!(!can_early_cutoff(&base, &sig_changed));

        // Effect signature changed: must recompile dependents.
        let effect_changed = GiftInterfaceTuple {
            effect_hash: 0x5678,
            ..base.clone()
        };
        assert!(!can_early_cutoff(&base, &effect_changed));

        // Proof obligation/summary changed: must recompile dependents.
        let proof_changed = GiftInterfaceTuple {
            proof_hash: 0x9abc,
            ..base.clone()
        };
        assert!(!can_early_cutoff(&base, &proof_changed));
    }

    #[test]
    fn gfc1_envelope_roundtrip_and_verification() {
        let payload = b"\x01\x02\x03flexcert-proof-body\x09";
        let encoded = encode_gfc1_envelope(GFC1_VERSION, payload);
        assert_eq!(&encoded[..4], GFC1_MAGIC);

        let decoded = decode_gfc1_envelope(&encoded).expect("valid GFC1 envelope should decode");
        assert_eq!(decoded.version, GFC1_VERSION);
        assert_eq!(decoded.payload, payload);
        assert_eq!(decoded.digest, fnv1a_64(&encoded[..encoded.len() - 8]));

        // Empty payload round-trip.
        let empty_encoded = encode_gfc1_envelope(GFC1_VERSION, &[]);
        let empty_decoded =
            decode_gfc1_envelope(&empty_encoded).expect("empty GFC1 payload should decode");
        assert!(empty_decoded.payload.is_empty());

        // Bad magic rejection.
        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'Z';
        assert_eq!(decode_gfc1_envelope(&bad_magic), Err(WireError::BadMagic));

        // Unsupported version rejection.
        let bad_version = encode_gfc1_envelope(7, payload);
        assert_eq!(
            decode_gfc1_envelope(&bad_version),
            Err(WireError::UnsupportedVersion)
        );

        // Truncation rejection.
        assert_eq!(decode_gfc1_envelope(b"GF"), Err(WireError::TruncatedPayload));
        assert_eq!(
            decode_gfc1_envelope(&encoded[..encoded.len() - 1]),
            Err(WireError::TruncatedPayload)
        );

        // Payload corruption / digest mismatch rejection.
        let mut corrupted = encoded.clone();
        corrupted[10] ^= 0x40;
        assert_eq!(
            decode_gfc1_envelope(&corrupted),
            Err(WireError::ChecksumMismatch)
        );

        // Trailing bytes rejection.
        let mut trailing = encoded;
        trailing.push(0xaa);
        assert_eq!(
            decode_gfc1_envelope(&trailing),
            Err(WireError::ChecksumMismatch)
        );
    }
}
