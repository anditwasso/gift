// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 Canonical Cross-Crate Binary Wire Contracts.
//!
//! Deterministic, little-endian binary codecs protected by domain-separated SHA-256 digests for:
//!
//!   **GFTSPAN2** (`target/gift_spans.bin`): canonical source span table with Domain 18 SHA-256 integrity digest
//!   (plus explicit legacy `GFTSPAN1` inbound compatibility with observable deprecation diagnostics).
//!
//!   **GFI1** (`.gift_iface`): 4-hash module interface tuple for incremental early-cutoff decisions.
//!
//!   **GFC1**: FlexCert proof envelope framing and header/digest verification.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

pub use gift_kernel_checker::wire_codecs::{
    DOMAIN_TAG_GFTSPAN2, GFTSPAN2_FLAG_HAS_DEFSYM, GFTSPAN2_HEADER_LEN, GFTSPAN2_MAGIC,
    GFTSPAN2_VERSION, GftSpanTable, SpanFileEntry, SpanWireEntry,
};
use gift_kernel_checker::wire_codecs::{
    WireError as KernelWireError, domain_sha256 as kernel_domain_sha256,
};
use sha2::{Digest, Sha256};

/// Canonical Domain 18 SHA-256 domain separation tag for `GFTSPAN2` (`GIFT:GFTSPAN2:FILE:V1\0`).
pub const GFTSPAN2_DIGEST_DOMAIN: &[u8] = DOMAIN_TAG_GFTSPAN2;

/// Diagnostic code emitted when inbound decoding falls back to deprecated legacy `GFTSPAN1`.
pub const WARN_WIRE_GFTSPAN1_LEGACY: &str = "W-WIRE-GFTSPAN1-LEGACY";

/// Legacy magic header for deprecated `GFTSPAN1` inbound compatibility (`GFTSPAN1`).
pub const GFTSPAN1_LEGACY_MAGIC: &[u8; 8] = b"GFTSPAN1";

/// Magic header for legacy `GFTSPAN1` (`GFTSPAN1`; retained for inbound compatibility).
pub const GFTSPAN1_MAGIC: &[u8; 8] = GFTSPAN1_LEGACY_MAGIC;

/// Supported format version for legacy `GFTSPAN1`.
pub const GFTSPAN1_VERSION: u16 = 1;

/// Fixed serialized byte size of a single legacy `GFTSPAN1` [`SpanRecord`] (5 x `u32`).
pub const GFTSPAN1_RECORD_SIZE: usize = 20;

/// Magic header for `.gift_iface` (`GFI1`).
pub const GFI1_MAGIC: &[u8; 4] = b"GFI1";

/// Supported format version for `GFI1`.
pub const GFI1_VERSION: u16 = 1;

/// Magic header for FlexCert envelopes (`GFC1`).
pub const GFC1_MAGIC: &[u8; 4] = b"GFC1";

/// Supported format version for `GFC1`.
pub const GFC1_VERSION: u16 = 1;

/// Byte length of the domain-separated SHA-256 integrity digest appended to wire payloads.
pub const WIRE_DIGEST_SIZE: usize = 32;

/// Domain separation prefix for `GFTSPAN1` integrity digests.
pub const GFTSPAN1_DIGEST_DOMAIN: &[u8] = b"gift.wire.gftspan1.v1\0";

/// Domain separation prefix for `GFI1` integrity digests.
pub const GFI1_DIGEST_DOMAIN: &[u8] = b"gift.wire.gfi1.v1\0";

/// Domain separation prefix for `GFC1` integrity digests.
pub const GFC1_DIGEST_DOMAIN: &[u8] = b"gift.wire.gfc1.v1\0";

/// Errors returned while encoding, decoding, or verifying Gift v1.0 binary wire payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// Leading magic bytes did not match the expected contract identifier.
    BadMagic,
    /// Wire format version is not supported by this decoder.
    UnsupportedVersion,
    /// Input buffer ended before the declared header, payload, or digest completed.
    TruncatedPayload,
    /// Computed SHA-256 domain-separated digest did not match the trailing digest or frame bounds.
    ChecksumMismatch,
    /// Encoded entry count or payload length exceeded the wire format's `u32::MAX` limit.
    LengthOverflow,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => write!(f, "invalid wire magic header"),
            Self::UnsupportedVersion => write!(f, "unsupported wire format version"),
            Self::TruncatedPayload => write!(f, "truncated wire payload"),
            Self::ChecksumMismatch => write!(f, "wire digest mismatch"),
            Self::LengthOverflow => write!(f, "wire payload length exceeds u32::MAX"),
        }
    }
}

impl Error for WireError {}

/// Computes a deterministic domain-separated SHA-256 digest over `domain || data`.
pub fn sha256_domain_digest(domain: &[u8], data: &[u8]) -> [u8; WIRE_DIGEST_SIZE] {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = [0u8; WIRE_DIGEST_SIZE];
    out.copy_from_slice(&digest);
    out
}

/// Computes a domain-separated 64-bit truncated SHA-256 fingerprint (little-endian prefix).
pub fn sha256_domain_u64(domain: &[u8], data: &[u8]) -> u64 {
    let digest = sha256_domain_digest(domain, data);
    u64::from_le_bytes([
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
    ])
}

/// Computes a 64-bit truncated SHA-256 fingerprint (little-endian prefix).
pub fn sha256_u64(bytes: &[u8]) -> u64 {
    sha256_domain_u64(b"", bytes)
}

fn ct_eq_32(a: &[u8; WIRE_DIGEST_SIZE], b: &[u8; WIRE_DIGEST_SIZE]) -> bool {
    let mut diff = 0u8;
    for i in 0..WIRE_DIGEST_SIZE {
        diff |= a[i] ^ b[i];
    }
    diff == 0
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

fn read_digest_32(bytes: &[u8], offset: &mut usize) -> Result<[u8; WIRE_DIGEST_SIZE], WireError> {
    let slice = read_bytes(bytes, offset, WIRE_DIGEST_SIZE)?;
    slice.try_into().map_err(|_| WireError::TruncatedPayload)
}

// ============================================================================
// GFTSPAN2 (target/gift_spans.bin) + Explicit Legacy GFTSPAN1 Inbound Compat
// ============================================================================

/// Wire format actually decoded from an inbound span payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanWireFormat {
    /// Canonical production `GFTSPAN2` wire contract (Domain 18 SHA-256).
    GftSpan2,
    /// Deprecated legacy `GFTSPAN1` wire contract (inbound compatibility only).
    LegacyGftSpan1,
}

/// Observable deprecation/legacy diagnostic emitted when an inbound span
/// payload is decoded via the deprecated `GFTSPAN1` compatibility path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanWireDiagnostic {
    pub code: &'static str,
    pub severity: &'static str,
    pub message: String,
}

/// Decoded span payload carrying the detected wire format, normalized [`SpanTable`],
/// optional full canonical [`GftSpanTable`], and any deprecation diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSpanPayload {
    pub format: SpanWireFormat,
    pub table: SpanTable,
    pub gftspan2: Option<GftSpanTable>,
    pub diagnostics: Vec<SpanWireDiagnostic>,
}

fn map_kernel_wire_error(err: KernelWireError) -> WireError {
    match err {
        KernelWireError::InvalidMagic => WireError::BadMagic,
        KernelWireError::UnsupportedVersion(_) => WireError::UnsupportedVersion,
        KernelWireError::UnexpectedEof => WireError::TruncatedPayload,
        KernelWireError::LimitExceeded(_) | KernelWireError::MaxDepthExceeded(_) => {
            WireError::LengthOverflow
        }
        KernelWireError::DigestMismatch
        | KernelWireError::TrailingBytes(_)
        | KernelWireError::NonZeroReserved
        | KernelWireError::LengthMismatch { .. }
        | KernelWireError::NonCanonicalOrder(_)
        | KernelWireError::NonCanonicalVarint
        | KernelWireError::NonContiguousSection
        | KernelWireError::DuplicateKey
        | KernelWireError::InvalidUtf8OrNul
        | KernelWireError::InvalidOpcode(_)
        | KernelWireError::DevHoleForbiddenInStrictMode
        | KernelWireError::InvalidDagTopology { .. }
        | KernelWireError::MissingMandatorySection(_)
        | KernelWireError::IndexOutOfBounds(_)
        | KernelWireError::UnsupportedCborFeature(_) => WireError::ChecksumMismatch,
    }
}

/// Computes the canonical Domain 18 framed SHA-256 digest used by `GFTSPAN2`
/// (byte-exact with `gift-kernel-checker` and `lean_rust_golden_vectors.json`).
pub fn gftspan2_domain18_sha256(payload: &[u8]) -> Result<[u8; WIRE_DIGEST_SIZE], WireError> {
    kernel_domain_sha256(DOMAIN_TAG_GFTSPAN2, &[(1, payload)]).map_err(map_kernel_wire_error)
}

/// Encodes a canonical [`GftSpanTable`] into standard `GFTSPAN2` wire bytes
/// (byte-exact with `gift_kernel_checker::wire_codecs::GftSpanTable::encode`).
pub fn encode_gftspan2_table(table: &GftSpanTable) -> Result<Vec<u8>, WireError> {
    table.encode().map_err(map_kernel_wire_error)
}

/// Strictly decodes and verifies a canonical `GFTSPAN2` binary payload into a [`GftSpanTable`].
pub fn decode_gftspan2(bytes: &[u8]) -> Result<GftSpanTable, WireError> {
    GftSpanTable::decode(bytes).map_err(map_kernel_wire_error)
}

fn span_table_from_gftspan2(gft2: &GftSpanTable) -> SpanTable {
    let entries = gft2
        .entries
        .iter()
        .map(|entry| SpanRecord {
            file_id: entry.file_id,
            start_byte: entry.byte_start,
            end_byte: entry.byte_end,
            line: entry.sugar_origin,
            col: entry.pass_origin,
        })
        .collect();
    SpanTable {
        version: GFTSPAN2_VERSION,
        entries,
    }
}

/// A single source-span entry stored in a `SpanTable`.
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
    /// Creates a new `SpanTable` using the current canonical [`GFTSPAN2_VERSION`].
    pub fn new(entries: Vec<SpanRecord>) -> Self {
        Self {
            version: GFTSPAN2_VERSION,
            entries,
        }
    }

    /// Projects this [`SpanTable`] into a canonical [`GftSpanTable`] ready for `GFTSPAN2` encoding.
    pub fn to_gftspan2_table(&self) -> Result<GftSpanTable, WireError> {
        let mut unique_file_ids = BTreeSet::new();
        for record in &self.entries {
            unique_file_ids.insert(record.file_id);
        }
        let files: Vec<SpanFileEntry> = unique_file_ids
            .into_iter()
            .map(|file_id| SpanFileEntry {
                file_id,
                kind: 0,
                path: format!("file_{file_id}.gift"),
            })
            .collect();

        let mut entries = Vec::with_capacity(self.entries.len());
        for (idx, record) in self.entries.iter().enumerate() {
            if record.start_byte > record.end_byte {
                return Err(WireError::ChecksumMismatch);
            }
            let ir_node_id =
                u64::try_from(idx.saturating_add(1)).map_err(|_| WireError::LengthOverflow)?;
            entries.push(SpanWireEntry {
                ir_node_id,
                file_id: record.file_id,
                byte_start: record.start_byte,
                byte_end: record.end_byte,
                sugar_origin: record.line,
                pass_origin: record.col,
                zone: 0,
                kind: 0,
                reserved: 0,
                def_sym_id: 0,
            });
        }

        Ok(GftSpanTable {
            flags: 0,
            build_hash: [0u8; WIRE_DIGEST_SIZE],
            files,
            entries,
            def_syms: Vec::new(),
        })
    }

    /// Encodes this span table into the canonical `GFTSPAN2` binary wire format
    /// (52B header + file table + 36B span entries + optional `def_syms` + Domain 18 SHA-256).
    pub fn encode_gftspan2(&self) -> Result<Vec<u8>, WireError> {
        if self.version != GFTSPAN2_VERSION && self.version != GFTSPAN1_VERSION {
            return Err(WireError::UnsupportedVersion);
        }
        let gft2 = self.to_gftspan2_table()?;
        encode_gftspan2_table(&gft2)
    }

    /// Production encoder entrypoint: emits canonical `GFTSPAN2` wire bytes
    /// (retained under the legacy method name for cross-crate call compatibility).
    pub fn encode_gftspan1(&self) -> Result<Vec<u8>, WireError> {
        self.encode_gftspan2()
    }

    /// Explicitly encodes the deprecated legacy `GFTSPAN1` binary wire format
    /// (for inbound legacy compatibility testing only; production emitters must use `GFTSPAN2`).
    pub fn encode_gftspan1_legacy(&self) -> Result<Vec<u8>, WireError> {
        let count = u32::try_from(self.entries.len()).map_err(|_| WireError::LengthOverflow)?;
        let records_bytes = self
            .entries
            .len()
            .checked_mul(GFTSPAN1_RECORD_SIZE)
            .ok_or(WireError::LengthOverflow)?;
        let capacity = GFTSPAN1_LEGACY_MAGIC
            .len()
            .checked_add(2 + 4 + WIRE_DIGEST_SIZE)
            .and_then(|base| base.checked_add(records_bytes))
            .ok_or(WireError::LengthOverflow)?;
        let mut out = Vec::with_capacity(capacity);

        out.extend_from_slice(GFTSPAN1_LEGACY_MAGIC);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());

        for record in &self.entries {
            out.extend_from_slice(&record.file_id.to_le_bytes());
            out.extend_from_slice(&record.start_byte.to_le_bytes());
            out.extend_from_slice(&record.end_byte.to_le_bytes());
            out.extend_from_slice(&record.line.to_le_bytes());
            out.extend_from_slice(&record.col.to_le_bytes());
        }

        let digest = sha256_domain_digest(GFTSPAN1_DIGEST_DOMAIN, &out);
        out.extend_from_slice(&digest);
        Ok(out)
    }

    /// Decodes an inbound span payload (`GFTSPAN2` primary path or explicit legacy `GFTSPAN1`
    /// compatibility path) along with observable deprecation diagnostics.
    pub fn decode_gftspan(bytes: &[u8]) -> Result<DecodedSpanPayload, WireError> {
        decode_gftspan(bytes)
    }

    /// Strictly decodes a canonical `GFTSPAN2` binary payload into a [`GftSpanTable`].
    pub fn decode_gftspan2(bytes: &[u8]) -> Result<GftSpanTable, WireError> {
        decode_gftspan2(bytes)
    }

    /// Decodes and verifies a `GFTSPAN2` (primary) or legacy `GFTSPAN1` (compatibility)
    /// binary payload into a [`SpanTable`].
    pub fn decode_gftspan1(bytes: &[u8]) -> Result<SpanTable, WireError> {
        decode_gftspan1(bytes)
    }
}

/// Decodes and verifies an inbound span payload, prioritizing canonical `GFTSPAN2`
/// and supporting explicit legacy `GFTSPAN1` compatibility with an observable
/// [`WARN_WIRE_GFTSPAN1_LEGACY`] deprecation diagnostic.
pub fn decode_gftspan(bytes: &[u8]) -> Result<DecodedSpanPayload, WireError> {
    let Some(magic) = bytes.get(..GFTSPAN2_MAGIC.len()) else {
        return Err(WireError::TruncatedPayload);
    };
    if magic == GFTSPAN2_MAGIC {
        let gft2 = decode_gftspan2(bytes)?;
        let table = span_table_from_gftspan2(&gft2);
        return Ok(DecodedSpanPayload {
            format: SpanWireFormat::GftSpan2,
            table,
            gftspan2: Some(gft2),
            diagnostics: Vec::new(),
        });
    }
    if magic == GFTSPAN1_LEGACY_MAGIC {
        let table = decode_gftspan1_legacy(bytes)?;
        return Ok(DecodedSpanPayload {
            format: SpanWireFormat::LegacyGftSpan1,
            table,
            gftspan2: None,
            diagnostics: vec![SpanWireDiagnostic {
                code: WARN_WIRE_GFTSPAN1_LEGACY,
                severity: "warning",
                message: String::from(
                    "decoded deprecated legacy GFTSPAN1 span payload; producers must emit canonical GFTSPAN2",
                ),
            }],
        });
    }
    Err(WireError::BadMagic)
}

/// Decodes and verifies a `GFTSPAN2` (primary) or legacy `GFTSPAN1` (compatibility)
/// binary payload into a [`SpanTable`].
pub fn decode_gftspan1(bytes: &[u8]) -> Result<SpanTable, WireError> {
    decode_gftspan(bytes).map(|decoded| decoded.table)
}

/// Decodes and verifies a deprecated legacy `GFTSPAN1` binary payload into a [`SpanTable`].
pub fn decode_gftspan1_legacy(bytes: &[u8]) -> Result<SpanTable, WireError> {
    let mut offset = 0usize;

    let magic = read_bytes(bytes, &mut offset, GFTSPAN1_LEGACY_MAGIC.len())?;
    if magic != GFTSPAN1_LEGACY_MAGIC {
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
    let digest_offset = offset
        .checked_add(records_len)
        .ok_or(WireError::TruncatedPayload)?;
    let expected_total = digest_offset
        .checked_add(WIRE_DIGEST_SIZE)
        .ok_or(WireError::TruncatedPayload)?;

    if bytes.len() < expected_total {
        return Err(WireError::TruncatedPayload);
    }
    if bytes.len() != expected_total {
        return Err(WireError::ChecksumMismatch);
    }

    let expected_digest = sha256_domain_digest(GFTSPAN1_DIGEST_DOMAIN, &bytes[..digest_offset]);
    let mut digest_cursor = digest_offset;
    let stored_digest = read_digest_32(bytes, &mut digest_cursor)?;
    if !ct_eq_32(&expected_digest, &stored_digest) {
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
    /// `magic (4B) || version (u16 LE) || name_len (u32 LE) || name_utf8 || ast_hash || sig_hash || effect_hash || proof_hash || sha256 (32B)`.
    pub fn encode_gfi1(&self) -> Result<Vec<u8>, WireError> {
        let name_bytes = self.module_name.as_bytes();
        let name_len = u32::try_from(name_bytes.len()).map_err(|_| WireError::LengthOverflow)?;
        let capacity = GFI1_MAGIC
            .len()
            .checked_add(2 + 4 + (4 * 8) + WIRE_DIGEST_SIZE)
            .and_then(|base| base.checked_add(name_bytes.len()))
            .ok_or(WireError::LengthOverflow)?;
        let mut out = Vec::with_capacity(capacity);

        out.extend_from_slice(GFI1_MAGIC);
        out.extend_from_slice(&GFI1_VERSION.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&self.ast_hash.to_le_bytes());
        out.extend_from_slice(&self.sig_hash.to_le_bytes());
        out.extend_from_slice(&self.effect_hash.to_le_bytes());
        out.extend_from_slice(&self.proof_hash.to_le_bytes());

        let digest = sha256_domain_digest(GFI1_DIGEST_DOMAIN, &out);
        out.extend_from_slice(&digest);
        Ok(out)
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
    let digest_offset = offset
        .checked_add(hashes_and_name_len)
        .ok_or(WireError::TruncatedPayload)?;
    let expected_total = digest_offset
        .checked_add(WIRE_DIGEST_SIZE)
        .ok_or(WireError::TruncatedPayload)?;

    if bytes.len() < expected_total {
        return Err(WireError::TruncatedPayload);
    }
    if bytes.len() != expected_total {
        return Err(WireError::ChecksumMismatch);
    }

    let expected_digest = sha256_domain_digest(GFI1_DIGEST_DOMAIN, &bytes[..digest_offset]);
    let mut digest_cursor = digest_offset;
    let stored_digest = read_digest_32(bytes, &mut digest_cursor)?;
    if !ct_eq_32(&expected_digest, &stored_digest) {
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
    pub digest: [u8; WIRE_DIGEST_SIZE],
}

/// Encodes a FlexCert payload into a `GFC1` binary envelope:
/// `magic (4B) || version (u16 LE) || payload_len (u32 LE) || payload || sha256 (32B)`.
pub fn encode_gfc1_envelope(version: u16, payload: &[u8]) -> Result<Vec<u8>, WireError> {
    let payload_len = u32::try_from(payload.len()).map_err(|_| WireError::LengthOverflow)?;
    let capacity = GFC1_MAGIC
        .len()
        .checked_add(2 + 4 + WIRE_DIGEST_SIZE)
        .and_then(|base| base.checked_add(payload.len()))
        .ok_or(WireError::LengthOverflow)?;
    let mut out = Vec::with_capacity(capacity);

    out.extend_from_slice(GFC1_MAGIC);
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(payload);

    let digest = sha256_domain_digest(GFC1_DIGEST_DOMAIN, &out);
    out.extend_from_slice(&digest);
    Ok(out)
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
        .checked_add(WIRE_DIGEST_SIZE)
        .ok_or(WireError::TruncatedPayload)?;

    if bytes.len() < expected_total {
        return Err(WireError::TruncatedPayload);
    }
    if bytes.len() != expected_total {
        return Err(WireError::ChecksumMismatch);
    }

    let expected_digest = sha256_domain_digest(GFC1_DIGEST_DOMAIN, &bytes[..digest_offset]);
    let mut digest_cursor = digest_offset;
    let stored_digest = read_digest_32(bytes, &mut digest_cursor)?;
    if !ct_eq_32(&expected_digest, &stored_digest) {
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
    fn sha256_domain_separation_isolates_wire_formats() {
        let msg = b"identical-wire-frame-bytes";
        let d_span = sha256_domain_digest(GFTSPAN1_DIGEST_DOMAIN, msg);
        let d_iface = sha256_domain_digest(GFI1_DIGEST_DOMAIN, msg);
        let d_cert = sha256_domain_digest(GFC1_DIGEST_DOMAIN, msg);

        assert_ne!(d_span, d_iface);
        assert_ne!(d_span, d_cert);
        assert_ne!(d_iface, d_cert);
        assert_ne!(
            sha256_domain_u64(GFTSPAN1_DIGEST_DOMAIN, msg),
            sha256_domain_u64(GFI1_DIGEST_DOMAIN, msg)
        );
    }

    #[test]
    fn gftspan2_roundtrip_multiple_records_matches_kernel_checker() {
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

        let encoded = table.encode_gftspan2().expect("GFTSPAN2 should encode");
        assert_eq!(&encoded[..8], GFTSPAN2_MAGIC);
        assert_eq!(
            table.encode_gftspan1().expect("production encode_gftspan1 emits GFTSPAN2"),
            encoded
        );

        // Byte-exact parity with gift-kernel-checker's independent GFTSPAN2 decoder.
        let kernel_decoded =
            GftSpanTable::decode(&encoded).expect("kernel-checker must decode GFTSPAN2");
        assert_eq!(kernel_decoded.files.len(), 2);
        assert_eq!(kernel_decoded.entries.len(), 2);

        let decoded_payload = decode_gftspan(&encoded).expect("GFTSPAN2 should decode");
        assert_eq!(decoded_payload.format, SpanWireFormat::GftSpan2);
        assert!(decoded_payload.diagnostics.is_empty());
        assert_eq!(decoded_payload.gftspan2, Some(kernel_decoded));
        assert_eq!(decoded_payload.table, table);
        assert_eq!(SpanTable::decode_gftspan1(&encoded), Ok(table));
    }

    #[test]
    fn gftspan2_domain18_matches_lean_rust_golden_vector() {
        let digest = gftspan2_domain18_sha256(b"gift-gftspan2-golden-v1")
            .expect("Domain 18 digest should succeed");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "29b98e1040808aeccdd7d78603105b85098f02ce4acd72edc534d5b35a19380d"
        );
    }

    #[test]
    fn gftspan1_legacy_inbound_decodes_with_observable_deprecation_diagnostic() {
        let legacy_table = SpanTable {
            version: GFTSPAN1_VERSION,
            entries: vec![SpanRecord {
                file_id: 2,
                start_byte: 10,
                end_byte: 45,
                line: 3,
                col: 4,
            }],
        };
        let legacy_bytes = legacy_table
            .encode_gftspan1_legacy()
            .expect("legacy GFTSPAN1 should encode");
        assert_eq!(&legacy_bytes[..8], GFTSPAN1_LEGACY_MAGIC);

        let decoded = decode_gftspan(&legacy_bytes).expect("legacy GFTSPAN1 should decode");
        assert_eq!(decoded.format, SpanWireFormat::LegacyGftSpan1);
        assert!(decoded.gftspan2.is_none());
        assert_eq!(decoded.table, legacy_table);
        assert_eq!(decoded.diagnostics.len(), 1);
        assert_eq!(decoded.diagnostics[0].code, WARN_WIRE_GFTSPAN1_LEGACY);
        assert_eq!(decoded.diagnostics[0].severity, "warning");
    }

    #[test]
    fn gftspan2_roundtrip_empty_table() {
        let table = SpanTable::new(Vec::new());
        let encoded = table
            .encode_gftspan2()
            .expect("empty GFTSPAN2 should encode");
        assert_eq!(&encoded[..8], GFTSPAN2_MAGIC);
        let decoded = decode_gftspan1(&encoded).expect("empty GFTSPAN2 table should decode");
        assert_eq!(decoded, table);
    }

    #[test]
    fn gftspan2_rejects_bad_magic() {
        let table = SpanTable::new(vec![SpanRecord {
            file_id: 1,
            start_byte: 10,
            end_byte: 20,
            line: 2,
            col: 3,
        }]);
        let mut encoded = table.encode_gftspan2().expect("GFTSPAN2 should encode");
        encoded[0] = b'X';
        assert_eq!(decode_gftspan1(&encoded), Err(WireError::BadMagic));
    }

    #[test]
    fn gftspan2_rejects_unsupported_version() {
        let table = SpanTable {
            version: 99,
            entries: Vec::new(),
        };
        assert_eq!(
            table.encode_gftspan2(),
            Err(WireError::UnsupportedVersion)
        );
        let legacy_bad_ver = table
            .encode_gftspan1_legacy()
            .expect("legacy bad-version frame should encode");
        assert_eq!(
            decode_gftspan1(&legacy_bad_ver),
            Err(WireError::UnsupportedVersion)
        );
    }

    #[test]
    fn gftspan2_rejects_truncated_and_corrupted_payloads() {
        let table = SpanTable::new(vec![SpanRecord {
            file_id: 3,
            start_byte: 50,
            end_byte: 75,
            line: 4,
            col: 9,
        }]);
        let encoded = table.encode_gftspan2().expect("GFTSPAN2 should encode");

        assert_eq!(decode_gftspan1(&[]), Err(WireError::TruncatedPayload));
        assert_eq!(
            decode_gftspan1(&encoded[..encoded.len() - 1]),
            Err(WireError::ChecksumMismatch)
        );

        let mut flipped_body = encoded.clone();
        flipped_body[14] ^= 0x01;
        assert_eq!(
            decode_gftspan1(&flipped_body),
            Err(WireError::ChecksumMismatch)
        );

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

        let encoded = iface.encode_gfi1().expect("GFI1 should encode");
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
        assert_eq!(
            decode_gfi1(&bad_version),
            Err(WireError::UnsupportedVersion)
        );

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
        let encoded = encode_gfc1_envelope(GFC1_VERSION, payload).expect("GFC1 should encode");
        assert_eq!(&encoded[..4], GFC1_MAGIC);

        let decoded = decode_gfc1_envelope(&encoded).expect("valid GFC1 envelope should decode");
        assert_eq!(decoded.version, GFC1_VERSION);
        assert_eq!(decoded.payload, payload);
        assert_eq!(
            decoded.digest,
            sha256_domain_digest(
                GFC1_DIGEST_DOMAIN,
                &encoded[..encoded.len() - WIRE_DIGEST_SIZE]
            )
        );

        // Empty payload round-trip.
        let empty_encoded =
            encode_gfc1_envelope(GFC1_VERSION, &[]).expect("empty GFC1 should encode");
        let empty_decoded =
            decode_gfc1_envelope(&empty_encoded).expect("empty GFC1 payload should decode");
        assert!(empty_decoded.payload.is_empty());

        // Bad magic rejection.
        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'Z';
        assert_eq!(decode_gfc1_envelope(&bad_magic), Err(WireError::BadMagic));

        // Unsupported version rejection.
        let bad_version =
            encode_gfc1_envelope(7, payload).expect("bad-version GFC1 frame should encode");
        assert_eq!(
            decode_gfc1_envelope(&bad_version),
            Err(WireError::UnsupportedVersion)
        );

        // Truncation rejection.
        assert_eq!(
            decode_gfc1_envelope(b"GF"),
            Err(WireError::TruncatedPayload)
        );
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
