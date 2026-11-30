//! Frozen wire protocol codecs and ABI seam layouts for Gift Core v1.0.
//!
//! Bit-exact with `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` and
//! `spec/machine/wire_protocols_v1.json`.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]` (inherited from `lib.rs`).

use core::fmt;
use core::mem::{align_of, offset_of, size_of};

use crate::span::{DebugSpan, GFTSPAN1_MAGIC};

// ===========================================================================
// Common WireError & Little-Endian Cursor Helpers
// ===========================================================================

/// Unified fail-closed error returned by all wire protocol encoders and decoders.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum WireError {
    /// Input ended before the expected number of bytes was available.
    Truncated { expected: usize, actual: usize },
    /// Unexpected trailing bytes remained after decoding a complete object.
    TrailingBytes { extra: usize },
    /// Protocol magic header did not match the frozen specification.
    BadMagic,
    /// Protocol version or ABI epoch did not match the frozen specification.
    UnsupportedVersion { expected: u16, actual: u16 },
    /// A reserved-zero field or padding region contained non-zero bytes.
    NonZeroReserved { field: &'static str },
    /// Reserved flag bits were set.
    InvalidFlags { mask: u32, actual: u32 },
    /// Enum discriminant or tag fell outside the allowed normative range.
    InvalidEnum { field: &'static str, value: u32 },
    /// Declared length or count did not match actual bytes/elements.
    LengthMismatch {
        field: &'static str,
        expected: usize,
        actual: usize,
    },
    /// A DoS resource bound (depth, allocation, element count, payload size) was exceeded.
    DosLimitExceeded {
        limit: &'static str,
        max: usize,
        actual: usize,
    },
    /// Malformed `PrefixVarint-4` encoding.
    InvalidVarint(PrefixVarintError),
    /// Malformed or non-canonical `GFCBOR1` encoding.
    InvalidCbor(&'static str),
    /// Invalid UTF-8 in a `GFCBOR1` text string.
    InvalidUtf8,
    /// Inverted `GFTSPAN1` debug span (`start > end`).
    InvalidSpan { start: u32, end: u32 },
    /// Protocol semantic/structural invariant violation.
    InvariantViolation(&'static str),
}

impl From<PrefixVarintError> for WireError {
    fn from(err: PrefixVarintError) -> Self {
        Self::InvalidVarint(err)
    }
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { expected, actual } => {
                write!(f, "truncated wire input: expected {expected} bytes, got {actual}")
            }
            Self::TrailingBytes { extra } => {
                write!(f, "unexpected {extra} trailing byte(s)")
            }
            Self::BadMagic => f.write_str("invalid protocol magic header"),
            Self::UnsupportedVersion { expected, actual } => {
                write!(f, "unsupported protocol version {actual} (expected {expected})")
            }
            Self::NonZeroReserved { field } => {
                write!(f, "non-zero reserved field `{field}`")
            }
            Self::InvalidFlags { mask, actual } => {
                write!(f, "reserved flag bits set: 0x{actual:x} (reserved mask 0x{mask:x})")
            }
            Self::InvalidEnum { field, value } => {
                write!(f, "invalid enum value {value} for `{field}`")
            }
            Self::LengthMismatch {
                field,
                expected,
                actual,
            } => {
                write!(f, "length mismatch for `{field}`: expected {expected}, got {actual}")
            }
            Self::DosLimitExceeded { limit, max, actual } => {
                write!(f, "DoS limit `{limit}` exceeded: {actual} > {max}")
            }
            Self::InvalidVarint(e) => write!(f, "invalid PrefixVarint-4: {e:?}"),
            Self::InvalidCbor(msg) => write!(f, "invalid GFCBOR1: {msg}"),
            Self::InvalidUtf8 => f.write_str("invalid UTF-8 sequence"),
            Self::InvalidSpan { start, end } => {
                write!(f, "inverted GFTSPAN1 span: start {start} > end {end}")
            }
            Self::InvariantViolation(msg) => write!(f, "wire invariant violation: {msg}"),
        }
    }
}

impl std::error::Error for WireError {}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.pos.checked_add(len).ok_or(WireError::Truncated {
            expected: usize::MAX,
            actual: self.remaining(),
        })?;
        if end > self.buf.len() {
            return Err(WireError::Truncated {
                expected: len,
                actual: self.remaining(),
            });
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let s = self.read_slice(N)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(s);
        Ok(arr)
    }

    fn read_u8(&mut self) -> Result<u8, WireError> {
        Ok(self.read_array::<1>()?[0])
    }

    fn read_u16_le(&mut self) -> Result<u16, WireError> {
        Ok(u16::from_le_bytes(self.read_array::<2>()?))
    }

    fn read_u32_le(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    fn read_u64_le(&mut self) -> Result<u64, WireError> {
        Ok(u64::from_le_bytes(self.read_array::<8>()?))
    }

    fn read_u128_le(&mut self) -> Result<u128, WireError> {
        Ok(u128::from_le_bytes(self.read_array::<16>()?))
    }

    fn read_pv4(&mut self) -> Result<u32, WireError> {
        let (val, consumed) = decode_prefix_varint4(&self.buf[self.pos..])?;
        self.pos += consumed;
        Ok(val)
    }

    fn expect_eof(&self) -> Result<(), WireError> {
        let rem = self.remaining();
        if rem != 0 {
            Err(WireError::TrailingBytes { extra: rem })
        } else {
            Ok(())
        }
    }
}

fn push_pv4(out: &mut Vec<u8>, val: u32) -> Result<(), WireError> {
    let (buf, len) = encode_prefix_varint4(val)?;
    out.extend_from_slice(&buf[..len]);
    Ok(())
}

fn check_exact_len(input: &[u8], expected: usize) -> Result<(), WireError> {
    if input.len() < expected {
        return Err(WireError::Truncated {
            expected,
            actual: input.len(),
        });
    }
    if input.len() > expected {
        return Err(WireError::TrailingBytes {
            extra: input.len() - expected,
        });
    }
    Ok(())
}

// ===========================================================================
// 1. GFABI1 Outcome4 (24B, align 8)
// ===========================================================================

/// Exact size of [`Outcome4`] in bytes (`24`).
pub const OUTCOME4_BYTES: usize = 24;

/// Four-state outcome lattice tag (`OK(0) <= FAIL(1) <= CANCEL(2) <= HALT(3)`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum OutcomeTag {
    Ok = 0,
    Fail = 1,
    Cancel = 2,
    Halt = 3,
}

impl OutcomeTag {
    /// Converts a raw tag byte, failing closed to [`OutcomeTag::Halt`] for `>= 4`.
    #[must_use]
    pub const fn from_u8_fail_closed(tag: u8) -> Self {
        match tag {
            0 => Self::Ok,
            1 => Self::Fail,
            2 => Self::Cancel,
            _ => Self::Halt,
        }
    }
}

/// Frozen 24-byte `GFABI1` four-state outcome envelope (`ZERO-PAD-INVARIANT`).
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Outcome4 {
    /// Lattice tag (`0=OK`, `1=FAIL`, `2=CANCEL`, `3=HALT`; `>=4` fails closed to `HALT`).
    pub tag: u8,
    /// Mandatory zero padding bytes (`[0; 7]`; non-zero fails closed to `HALT`).
    pub pad0: [u8; 7],
    /// Fault/error code or metadata word.
    pub code_or_meta: u64,
    /// Value payload or out-pointer word.
    pub payload_or_ptr: u64,
}

impl Outcome4 {
    pub const TAG_OK: u8 = 0;
    pub const TAG_FAIL: u8 = 1;
    pub const TAG_CANCEL: u8 = 2;
    pub const TAG_HALT: u8 = 3;

    /// Deterministic `HALT` metadata code emitted when an inbound `Outcome4`
    /// violates `tag < 4` or `pad0 == [0; 7]`.
    pub const HALT_CODE_MALFORMED_ABI: u64 = 0xFFFF_0001;

    /// Constructs an `OK(0)` outcome with zeroed padding.
    #[must_use]
    pub const fn ok(payload_or_ptr: u64) -> Self {
        Self {
            tag: Self::TAG_OK,
            pad0: [0u8; 7],
            code_or_meta: 0,
            payload_or_ptr,
        }
    }

    /// Constructs a `FAIL(1)` outcome with zeroed padding.
    #[must_use]
    pub const fn fail(code_or_meta: u64, payload_or_ptr: u64) -> Self {
        Self {
            tag: Self::TAG_FAIL,
            pad0: [0u8; 7],
            code_or_meta,
            payload_or_ptr,
        }
    }

    /// Constructs a `CANCEL(2)` outcome with zeroed padding.
    #[must_use]
    pub const fn cancel(code_or_meta: u64) -> Self {
        Self {
            tag: Self::TAG_CANCEL,
            pad0: [0u8; 7],
            code_or_meta,
            payload_or_ptr: 0,
        }
    }

    /// Constructs a `HALT(3)` outcome with zeroed padding.
    #[must_use]
    pub const fn halt(code_or_meta: u64) -> Self {
        Self {
            tag: Self::TAG_HALT,
            pad0: [0u8; 7],
            code_or_meta,
            payload_or_ptr: 0,
        }
    }

    /// Normalizes a raw `Outcome4` fail-closed: any `tag >= 4` or non-zero `pad0`
    /// is closed into `HALT(3)` with zeroed `pad0`.
    #[must_use]
    pub const fn from_raw_fail_closed(raw: Self) -> Self {
        let pad_zero = raw.pad0[0] == 0
            && raw.pad0[1] == 0
            && raw.pad0[2] == 0
            && raw.pad0[3] == 0
            && raw.pad0[4] == 0
            && raw.pad0[5] == 0
            && raw.pad0[6] == 0;
        if raw.tag < 4 && pad_zero {
            raw
        } else {
            Self::halt(Self::HALT_CODE_MALFORMED_ABI)
        }
    }

    /// Returns the fail-closed [`OutcomeTag`] for this envelope.
    #[must_use]
    pub const fn outcome_tag(self) -> OutcomeTag {
        OutcomeTag::from_u8_fail_closed(Self::from_raw_fail_closed(self).tag)
    }

    /// Serializes to 24 little-endian bytes.
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 24] {
        let code = self.code_or_meta.to_le_bytes();
        let payload = self.payload_or_ptr.to_le_bytes();
        [
            self.tag,
            self.pad0[0],
            self.pad0[1],
            self.pad0[2],
            self.pad0[3],
            self.pad0[4],
            self.pad0[5],
            self.pad0[6],
            code[0],
            code[1],
            code[2],
            code[3],
            code[4],
            code[5],
            code[6],
            code[7],
            payload[0],
            payload[1],
            payload[2],
            payload[3],
            payload[4],
            payload[5],
            payload[6],
            payload[7],
        ]
    }

    /// Deserializes 24 little-endian bytes and applies [`Self::from_raw_fail_closed`].
    #[must_use]
    pub const fn from_le_bytes_fail_closed(bytes: [u8; 24]) -> Self {
        let raw = Self {
            tag: bytes[0],
            pad0: [
                bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ],
            code_or_meta: u64::from_le_bytes([
                bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14],
                bytes[15],
            ]),
            payload_or_ptr: u64::from_le_bytes([
                bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22],
                bytes[23],
            ]),
        };
        Self::from_raw_fail_closed(raw)
    }

    /// Strictly decodes 24 little-endian bytes, rejecting invalid `tag >= 4` or non-zero `pad0`.
    pub fn decode_strict(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, OUTCOME4_BYTES)?;
        let mut c = Cursor::new(input);
        Self::decode_from_cursor(&mut c)
    }

    fn decode_from_cursor(c: &mut Cursor<'_>) -> Result<Self, WireError> {
        let tag = c.read_u8()?;
        if tag >= 4 {
            return Err(WireError::InvalidEnum {
                field: "Outcome4.tag",
                value: u32::from(tag),
            });
        }
        let pad0 = c.read_array::<7>()?;
        if pad0 != [0u8; 7] {
            return Err(WireError::NonZeroReserved {
                field: "Outcome4.pad0",
            });
        }
        let code_or_meta = c.read_u64_le()?;
        let payload_or_ptr = c.read_u64_le()?;
        Ok(Self {
            tag,
            pad0,
            code_or_meta,
            payload_or_ptr,
        })
    }
}

// ===========================================================================
// 2. PrefixVarint-4 (Little-Endian LSB-Tag)
// ===========================================================================

/// Maximum integer representable by `PrefixVarint-4` (`2^28 - 1 = 268_435_455`).
pub const PREFIX_VARINT4_MAX: u32 = 0x0FFF_FFFF;

/// Errors returned by `PrefixVarint-4` encoding or decoding.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum PrefixVarintError {
    /// Value exceeds `PREFIX_VARINT4_MAX` (`0x0FFF_FFFF`).
    ValueOutOfRange,
    /// Input buffer ended before the declared varint length.
    UnexpectedEof,
    /// Low 4 bits of first byte were all zero (`(b0 & 0x0F) == 0`).
    InvalidLowNibbleZero,
    /// Non-canonical / overlong encoding (value fits in fewer bytes).
    Overlong,
}

/// Encodes a `u32` (`<= 0x0FFF_FFFF`) into 1..=4 bytes using `PrefixVarint-4`
/// (little-endian LSB-tag: `len = (b0.trailing_zeros() + 1) <= 4`).
///
/// Returns `(buf, len)` where `buf[..len]` holds the canonical encoded bytes.
pub const fn encode_prefix_varint4(val: u32) -> Result<([u8; 4], usize), PrefixVarintError> {
    if val <= 0x7F {
        let raw = (val << 1) | 0b0001;
        Ok(([raw as u8, 0, 0, 0], 1))
    } else if val <= 0x3FFF {
        let raw = ((val << 2) | 0b0010) as u16;
        let b = raw.to_le_bytes();
        Ok(([b[0], b[1], 0, 0], 2))
    } else if val <= 0x1F_FFFF {
        let raw = (val << 3) | 0b0100;
        let b = raw.to_le_bytes();
        Ok(([b[0], b[1], b[2], 0], 3))
    } else if val <= PREFIX_VARINT4_MAX {
        let raw = (val << 4) | 0b1000;
        Ok((raw.to_le_bytes(), 4))
    } else {
        Err(PrefixVarintError::ValueOutOfRange)
    }
}

/// Decodes a canonical `PrefixVarint-4` from the start of `input`.
///
/// Rejects empty/truncated buffers, zero low-4-bit tags (`b0 & 0x0F == 0`),
/// and non-canonical overlong encodings. Returns `(value, bytes_consumed)`.
pub const fn decode_prefix_varint4(input: &[u8]) -> Result<(u32, usize), PrefixVarintError> {
    if input.is_empty() {
        return Err(PrefixVarintError::UnexpectedEof);
    }
    let b0 = input[0];
    if (b0 & 0x0F) == 0 {
        return Err(PrefixVarintError::InvalidLowNibbleZero);
    }
    let len = (b0.trailing_zeros() as usize) + 1;
    if input.len() < len {
        return Err(PrefixVarintError::UnexpectedEof);
    }
    let raw = match len {
        1 => b0 as u32,
        2 => u16::from_le_bytes([b0, input[1]]) as u32,
        3 => u32::from_le_bytes([b0, input[1], input[2], 0]),
        4 => u32::from_le_bytes([b0, input[1], input[2], input[3]]),
        _ => return Err(PrefixVarintError::InvalidLowNibbleZero),
    };
    let val = raw >> len;
    let is_overlong = match len {
        1 => false,
        2 => val <= 0x7F,
        3 => val <= 0x3FFF,
        4 => val <= 0x1F_FFFF,
        _ => true,
    };
    if is_overlong {
        return Err(PrefixVarintError::Overlong);
    }
    Ok((val, len))
}

// ===========================================================================
// 3. GFC3-v1 Raw (48B Header + 3-Section DAG / Clauses / 8-Opcode Stream)
// ===========================================================================

/// `GFC3-v1 Raw` 8-byte ASCII magic (`"GFC3RAW\0"`).
pub const GFC3_RAW_MAGIC: [u8; 8] = *b"GFC3RAW\0";
/// Frozen `GFC3-v1 Raw` format version (`0x0001`).
pub const GFC3_RAW_VERSION: u16 = 1;
/// Exact `GFC3-v1 Raw` header size in bytes (`48`).
pub const GFC3_RAW_HEADER_BYTES: usize = 48;
/// Maximum `GFC3-v1 Raw` payload length (`64 MiB`).
pub const GFC3_RAW_MAX_PAYLOAD_LEN: u32 = 67_108_864;
/// Header flag Bit 0: `REQ_ANTI_TAUT` (`0x0001`).
pub const GFC3_FLAG_REQ_ANTI_TAUT: u16 = 0x0001;
/// Header flag reserved-zero mask (`0xFFFE`).
pub const GFC3_FLAG_RESERVED_ZERO_MASK: u16 = 0xFFFE;
/// Step quota multiplier (`16 * (48 + payload_len)`).
pub const GFC3_QUOTA_MULTIPLIER: u64 = 16;
/// SHA-256 domain-separation prefix for `GFC3-v1` target commitment.
pub const GFC3_DST_CERT: &[u8; 8] = b"GFC3-v1\0";
/// SHA-256 domain-separation prefix for `GFC3-VC` section 1+2 commitment.
pub const GFC3_DST_VC: &[u8; 8] = b"GFC3-VC\0";

/// Maximum Term DAG nodes in `GFC3-v1 Raw` Section 1 (`262_144`).
pub const GFC3_MAX_TERMS: usize = 262_144;
/// Maximum input clauses in `GFC3-v1 Raw` Section 2 (`131_072`).
pub const GFC3_MAX_CLAUSES: usize = 131_072;
/// Maximum proof steps in `GFC3-v1 Raw` Section 3 (`524_288`).
pub const GFC3_MAX_STEPS: usize = 524_288;
/// Clause flag Bit 0: `IS_PREMISE`.
pub const GFC3_CLAUSE_FLAG_IS_PREMISE: u8 = 0x01;
/// Clause flag reserved-zero mask (`0xFE`).
pub const GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK: u8 = 0xFE;

// S3 EXT_CALL seam constants
/// 3-bit opcode for `EXT_CALL` (`0b110`).
pub const GFC3_OP_EXT_CALL: u8 = 0b110;
/// Maximum valid `ext_slot_id` (`0..=15`; `16..=31` illegal).
pub const EXT_CALL_MAX_SLOT_ID: u8 = 15;
/// `ext_mask_bits` Bit 0: `ext-interval-pade`.
pub const EXT_MASK_INTERVAL_PADE: u16 = 1 << 0;
/// `ext_mask_bits` Bit 1: `ext-polycone-sos`.
pub const EXT_MASK_POLYCONE_SOS: u16 = 1 << 1;
/// `ext_mask_bits` Bit 2: `ext-lyapunov-cbf`.
pub const EXT_MASK_LYAPUNOV_CBF: u16 = 1 << 2;
/// `ext_mask_bits` Bit 3: `ext-aara-log`.
pub const EXT_MASK_AARA_LOG: u16 = 1 << 3;
/// `ext_mask_bits` reserved-zero mask (`0xFFF0`).
pub const EXT_MASK_RESERVED_ZERO_MASK: u16 = 0xFFF0;

/// Validates an `S3` `invoked_ext_mask` against `ext_mask_bits::reserved_zero_mask`.
pub const fn validate_ext_mask(mask: u16) -> Result<(), WireError> {
    if (mask & EXT_MASK_RESERVED_ZERO_MASK) != 0 {
        Err(WireError::InvalidFlags {
            mask: EXT_MASK_RESERVED_ZERO_MASK as u32,
            actual: mask as u32,
        })
    } else {
        Ok(())
    }
}

/// Validation error for [`Gfc3RawHeader`].
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3HeaderError {
    BadMagic,
    UnsupportedVersion,
    NonZeroReservedFlags,
    EmptyPayload,
    PayloadTooLarge,
}

/// Frozen 48-byte little-endian header of a `GFC3-v1 Raw` proof certificate.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3RawHeader {
    pub magic: [u8; 8],
    pub version: u16,
    pub flags: u16,
    pub payload_len: u32,
    pub target_sha256: [u8; 32],
}

impl Gfc3RawHeader {
    /// Creates a new `GFC3-v1 Raw` header.
    #[must_use]
    pub const fn new(flags: u16, payload_len: u32, target_sha256: [u8; 32]) -> Self {
        Self {
            magic: GFC3_RAW_MAGIC,
            version: GFC3_RAW_VERSION,
            flags,
            payload_len,
            target_sha256,
        }
    }

    /// Validates magic, version, reserved flags, and payload length bounds.
    pub const fn validate(&self) -> Result<(), Gfc3HeaderError> {
        let mut i = 0;
        while i < 8 {
            if self.magic[i] != GFC3_RAW_MAGIC[i] {
                return Err(Gfc3HeaderError::BadMagic);
            }
            i += 1;
        }
        if self.version != GFC3_RAW_VERSION {
            return Err(Gfc3HeaderError::UnsupportedVersion);
        }
        if (self.flags & GFC3_FLAG_RESERVED_ZERO_MASK) != 0 {
            return Err(Gfc3HeaderError::NonZeroReservedFlags);
        }
        if self.payload_len == 0 {
            return Err(Gfc3HeaderError::EmptyPayload);
        }
        if self.payload_len > GFC3_RAW_MAX_PAYLOAD_LEN {
            return Err(Gfc3HeaderError::PayloadTooLarge);
        }
        Ok(())
    }

    /// Returns `true` if `REQ_ANTI_TAUT` (Bit 0) is set.
    #[must_use]
    pub const fn requires_anti_taut(&self) -> bool {
        (self.flags & GFC3_FLAG_REQ_ANTI_TAUT) != 0
    }

    /// Computes the deterministic step quota `16u64 * (48u64 + payload_len as u64)`.
    #[must_use]
    pub const fn step_quota(&self) -> u64 {
        GFC3_QUOTA_MULTIPLIER * (GFC3_RAW_HEADER_BYTES as u64 + self.payload_len as u64)
    }

    /// Serializes to 48 little-endian bytes.
    #[must_use]
    pub const fn to_le_bytes(&self) -> [u8; GFC3_RAW_HEADER_BYTES] {
        let mut out = [0u8; GFC3_RAW_HEADER_BYTES];
        let v = self.version.to_le_bytes();
        let fl = self.flags.to_le_bytes();
        let pl = self.payload_len.to_le_bytes();
        let mut i = 0;
        while i < 8 {
            out[i] = self.magic[i];
            i += 1;
        }
        out[8] = v[0];
        out[9] = v[1];
        out[10] = fl[0];
        out[11] = fl[1];
        out[12] = pl[0];
        out[13] = pl[1];
        out[14] = pl[2];
        out[15] = pl[3];
        let mut j = 0;
        while j < 32 {
            out[16 + j] = self.target_sha256[j];
            j += 1;
        }
        out
    }

    /// Deserializes from 48 little-endian bytes.
    #[must_use]
    pub const fn from_le_bytes(bytes: &[u8; GFC3_RAW_HEADER_BYTES]) -> Self {
        let magic = [
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ];
        let version = u16::from_le_bytes([bytes[8], bytes[9]]);
        let flags = u16::from_le_bytes([bytes[10], bytes[11]]);
        let payload_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let mut target_sha256 = [0u8; 32];
        let mut j = 0;
        while j < 32 {
            target_sha256[j] = bytes[16 + j];
            j += 1;
        }
        Self {
            magic,
            version,
            flags,
            payload_len,
            target_sha256,
        }
    }

    /// Decodes and validates a 48-byte `GFC3-v1 Raw` header via [`WireError`].
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFC3_RAW_HEADER_BYTES)?;
        let mut arr = [0u8; GFC3_RAW_HEADER_BYTES];
        arr.copy_from_slice(input);
        let hdr = Self::from_le_bytes(&arr);
        match hdr.validate() {
            Ok(()) => Ok(hdr),
            Err(Gfc3HeaderError::BadMagic) => Err(WireError::BadMagic),
            Err(Gfc3HeaderError::UnsupportedVersion) => Err(WireError::UnsupportedVersion {
                expected: GFC3_RAW_VERSION,
                actual: hdr.version,
            }),
            Err(Gfc3HeaderError::NonZeroReservedFlags) => Err(WireError::InvalidFlags {
                mask: u32::from(GFC3_FLAG_RESERVED_ZERO_MASK),
                actual: u32::from(hdr.flags),
            }),
            Err(Gfc3HeaderError::EmptyPayload) => {
                Err(WireError::InvariantViolation("GFC3 payload_len must be > 0"))
            }
            Err(Gfc3HeaderError::PayloadTooLarge) => Err(WireError::DosLimitExceeded {
                limit: "GFC3.payload_len",
                max: GFC3_RAW_MAX_PAYLOAD_LEN as usize,
                actual: hdr.payload_len as usize,
            }),
        }
    }
}

/// All 12 `GFC3-v1 Raw` Section 1 Term DAG node variants (`0x00..=0x0B`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3Term {
    BoolConst(bool),
    I256Const([u8; 32]),
    I64Const(i64),
    /// `sort`: `0=Bool`, `1=Int`, `2=Adt`.
    Var { sort: u8, sym_id: u32 },
    Not(u32),
    Eq(u32, u32),
    Le(u32, u32),
    Add(u32, u32),
    MulConst { coeff_le: [u8; 32], a: u32 },
    App { fn_id: u32, args: Vec<u32> },
    AdtCtor {
        type_id: u32,
        ctor_tag: u32,
        fields: Vec<u32>,
    },
    AdtProj {
        ctor_tag: u32,
        field_idx: u32,
        arg: u32,
    },
}

/// `GFC3-v1 Raw` Section 2 input clause (`[clause_flags:u8][lit_count:PV4][lit:PV4; lit_count]`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3Clause {
    pub flags: u8,
    /// Each literal is `(term_id << 1) | polarity` (`0=pos`, `1=neg`).
    pub lits: Vec<u32>,
}

/// Value payload for an `ANTI_TAUT` witness variable assignment.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3AntiTautVal {
    Bool(bool),
    I256([u8; 32]),
    I64(i64),
    AdtCtorTag(u32),
}

/// Single variable assignment in an `ANTI_TAUT` step.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3AntiTautAssign {
    pub var_term_id: u32,
    pub value: Gfc3AntiTautVal,
}

/// `S3` Extension Checker Call frame (`GFC3-v1 Raw` opcode `0b110`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct ExtCallFrame {
    /// Extension slot index (`0..=15`; `16..=31` illegal).
    pub ext_slot_id: u8,
    pub args: Vec<u8>,
    pub out_lits: Vec<u32>,
}

impl ExtCallFrame {
    /// Encodes a standalone `S3` `EXT_CALL` instruction frame (`tag = (0b110 << 5) | ext_slot_id`).
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut out = Vec::new();
        self.encode_into(&mut out)?;
        Ok(out)
    }

    /// Appends this `EXT_CALL` instruction frame to `out`.
    pub fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), WireError> {
        if self.ext_slot_id > EXT_CALL_MAX_SLOT_ID {
            return Err(WireError::InvalidEnum {
                field: "ExtCallFrame.ext_slot_id",
                value: u32::from(self.ext_slot_id),
            });
        }
        out.push((GFC3_OP_EXT_CALL << 5) | self.ext_slot_id);
        push_pv4(out, self.args.len() as u32)?;
        out.extend_from_slice(&self.args);
        push_pv4(out, self.out_lits.len() as u32)?;
        for &lit in &self.out_lits {
            push_pv4(out, lit)?;
        }
        Ok(())
    }

    /// Decodes a standalone `S3` `EXT_CALL` instruction frame, rejecting trailing bytes.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = Cursor::new(input);
        let tag = c.read_u8()?;
        let op = tag >> 5;
        let sub5 = tag & 0x1F;
        if op != GFC3_OP_EXT_CALL {
            return Err(WireError::InvalidEnum {
                field: "ExtCallFrame.opcode",
                value: u32::from(op),
            });
        }
        let frame = Self::decode_body(&mut c, sub5)?;
        c.expect_eof()?;
        Ok(frame)
    }

    fn decode_body(c: &mut Cursor<'_>, sub5: u8) -> Result<Self, WireError> {
        if sub5 > EXT_CALL_MAX_SLOT_ID {
            return Err(WireError::InvalidEnum {
                field: "ExtCallFrame.ext_slot_id",
                value: u32::from(sub5),
            });
        }
        let arg_len = c.read_pv4()? as usize;
        let args = c.read_slice(arg_len)?.to_vec();
        let out_lit_count = c.read_pv4()? as usize;
        let mut out_lits = Vec::with_capacity(out_lit_count.min(1024));
        for _ in 0..out_lit_count {
            out_lits.push(c.read_pv4()?);
        }
        Ok(Self {
            ext_slot_id: sub5,
            args,
            out_lits,
        })
    }
}

/// All 8 frozen `GFC3-v1 Raw` Section 3 proof step opcodes (`0b000..=0b111`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3Step {
    RupAdd {
        lits: Vec<u32>,
        hints: Vec<u32>,
    },
    EqChain {
        is_cong: bool,
        target_eq_term: u32,
        hops: Vec<u32>,
    },
    AdtRule {
        is_inject: bool,
        lhs_term: u32,
        rhs_term: u32,
        field_idx: Option<u32>,
    },
    FarkasI256 {
        derive_le: bool,
        pairs: Vec<(u32, [u8; 32])>,
        out_le_term: Option<u32>,
    },
    AntiTaut {
        assigns: Vec<Gfc3AntiTautAssign>,
    },
    Del {
        clause_ids: Vec<u32>,
    },
    ExtCall(ExtCallFrame),
    ResCons {
        res_mask_3b: u8,
        in_terms: Vec<u32>,
        out_terms: Vec<u32>,
        budget_term: u32,
        proof_clause_id: u32,
    },
}

/// Decoded 3-section payload of a `GFC3-v1 Raw` proof certificate.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3Payload {
    pub terms: Vec<Gfc3Term>,
    pub clauses: Vec<Gfc3Clause>,
    pub steps: Vec<Gfc3Step>,
}

/// Complete `GFC3-v1 Raw` certificate (`48B header + 3-section payload`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3RawCert {
    pub header: Gfc3RawHeader,
    pub payload: Gfc3Payload,
}

impl Gfc3Payload {
    /// Encodes all 3 sections (`Term DAG`, `Input Clauses`, `8-Opcode Proof Stream`).
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        if self.terms.len() > GFC3_MAX_TERMS {
            return Err(WireError::DosLimitExceeded {
                limit: "GFC3.term_count",
                max: GFC3_MAX_TERMS,
                actual: self.terms.len(),
            });
        }
        if self.clauses.len() > GFC3_MAX_CLAUSES {
            return Err(WireError::DosLimitExceeded {
                limit: "GFC3.input_clause_count",
                max: GFC3_MAX_CLAUSES,
                actual: self.clauses.len(),
            });
        }
        if self.steps.len() > GFC3_MAX_STEPS {
            return Err(WireError::DosLimitExceeded {
                limit: "GFC3.step_count",
                max: GFC3_MAX_STEPS,
                actual: self.steps.len(),
            });
        }

        let mut out = Vec::new();
        // Section 1: Term DAG
        push_pv4(&mut out, self.terms.len() as u32)?;
        for (node_id, term) in self.terms.iter().enumerate() {
            let check_child = |child: u32| -> Result<(), WireError> {
                if (child as usize) >= node_id {
                    Err(WireError::InvariantViolation(
                        "GFC3 term DAG child_id must be < node_id",
                    ))
                } else {
                    Ok(())
                }
            };
            match term {
                Gfc3Term::BoolConst(v) => {
                    out.push(0x00);
                    out.push(u8::from(*v));
                }
                Gfc3Term::I256Const(bytes) => {
                    out.push(0x01);
                    out.extend_from_slice(bytes);
                }
                Gfc3Term::I64Const(v) => {
                    out.push(0x02);
                    out.extend_from_slice(&v.to_le_bytes());
                }
                Gfc3Term::Var { sort, sym_id } => {
                    if *sort > 2 {
                        return Err(WireError::InvalidEnum {
                            field: "Gfc3Term.Var.sort",
                            value: u32::from(*sort),
                        });
                    }
                    out.push(0x03);
                    out.push(*sort);
                    push_pv4(&mut out, *sym_id)?;
                }
                Gfc3Term::Not(a) => {
                    check_child(*a)?;
                    out.push(0x04);
                    push_pv4(&mut out, *a)?;
                }
                Gfc3Term::Eq(a, b) => {
                    check_child(*a)?;
                    check_child(*b)?;
                    out.push(0x05);
                    push_pv4(&mut out, *a)?;
                    push_pv4(&mut out, *b)?;
                }
                Gfc3Term::Le(a, b) => {
                    check_child(*a)?;
                    check_child(*b)?;
                    out.push(0x06);
                    push_pv4(&mut out, *a)?;
                    push_pv4(&mut out, *b)?;
                }
                Gfc3Term::Add(a, b) => {
                    check_child(*a)?;
                    check_child(*b)?;
                    out.push(0x07);
                    push_pv4(&mut out, *a)?;
                    push_pv4(&mut out, *b)?;
                }
                Gfc3Term::MulConst { coeff_le, a } => {
                    check_child(*a)?;
                    out.push(0x08);
                    out.extend_from_slice(coeff_le);
                    push_pv4(&mut out, *a)?;
                }
                Gfc3Term::App { fn_id, args } => {
                    for &arg in args {
                        check_child(arg)?;
                    }
                    out.push(0x09);
                    push_pv4(&mut out, *fn_id)?;
                    push_pv4(&mut out, args.len() as u32)?;
                    for &arg in args {
                        push_pv4(&mut out, arg)?;
                    }
                }
                Gfc3Term::AdtCtor {
                    type_id,
                    ctor_tag,
                    fields,
                } => {
                    for &field in fields {
                        check_child(field)?;
                    }
                    out.push(0x0A);
                    push_pv4(&mut out, *type_id)?;
                    push_pv4(&mut out, *ctor_tag)?;
                    push_pv4(&mut out, fields.len() as u32)?;
                    for &field in fields {
                        push_pv4(&mut out, field)?;
                    }
                }
                Gfc3Term::AdtProj {
                    ctor_tag,
                    field_idx,
                    arg,
                } => {
                    check_child(*arg)?;
                    out.push(0x0B);
                    push_pv4(&mut out, *ctor_tag)?;
                    push_pv4(&mut out, *field_idx)?;
                    push_pv4(&mut out, *arg)?;
                }
            }
        }

        // Section 2: Input Clauses
        push_pv4(&mut out, self.clauses.len() as u32)?;
        for clause in &self.clauses {
            if (clause.flags & GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK) != 0 {
                return Err(WireError::InvalidFlags {
                    mask: u32::from(GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK),
                    actual: u32::from(clause.flags),
                });
            }
            out.push(clause.flags);
            push_pv4(&mut out, clause.lits.len() as u32)?;
            for &lit in &clause.lits {
                let term_id = (lit >> 1) as usize;
                if term_id >= self.terms.len() {
                    return Err(WireError::InvariantViolation(
                        "GFC3 clause literal references out-of-range term_id",
                    ));
                }
                push_pv4(&mut out, lit)?;
            }
        }

        // Section 3: 8-Opcode Proof Steps
        for step in &self.steps {
            match step {
                Gfc3Step::RupAdd { lits, hints } => {
                    out.push(0b000 << 5);
                    push_pv4(&mut out, lits.len() as u32)?;
                    for &lit in lits {
                        push_pv4(&mut out, lit)?;
                    }
                    push_pv4(&mut out, hints.len() as u32)?;
                    for &h in hints {
                        push_pv4(&mut out, h)?;
                    }
                }
                Gfc3Step::EqChain {
                    is_cong,
                    target_eq_term,
                    hops,
                } => {
                    out.push((0b001 << 5) | u8::from(*is_cong));
                    push_pv4(&mut out, *target_eq_term)?;
                    push_pv4(&mut out, hops.len() as u32)?;
                    for &h in hops {
                        push_pv4(&mut out, h)?;
                    }
                }
                Gfc3Step::AdtRule {
                    is_inject,
                    lhs_term,
                    rhs_term,
                    field_idx,
                } => {
                    out.push((0b010 << 5) | u8::from(*is_inject));
                    push_pv4(&mut out, *lhs_term)?;
                    push_pv4(&mut out, *rhs_term)?;
                    if *is_inject {
                        let fi = field_idx.ok_or(WireError::InvariantViolation(
                            "ADT_RULE INJECT requires field_idx",
                        ))?;
                        push_pv4(&mut out, fi)?;
                    } else if field_idx.is_some() {
                        return Err(WireError::InvariantViolation(
                            "ADT_RULE DISJOINT forbids field_idx",
                        ));
                    }
                }
                Gfc3Step::FarkasI256 {
                    derive_le,
                    pairs,
                    out_le_term,
                } => {
                    out.push((0b011 << 5) | u8::from(*derive_le));
                    push_pv4(&mut out, pairs.len() as u32)?;
                    for (cid, coeff) in pairs {
                        push_pv4(&mut out, *cid)?;
                        out.extend_from_slice(coeff);
                    }
                    if *derive_le {
                        let ot = out_le_term.ok_or(WireError::InvariantViolation(
                            "FARKAS_I256 DERIVE_LE requires out_le_term",
                        ))?;
                        push_pv4(&mut out, ot)?;
                    } else if out_le_term.is_some() {
                        return Err(WireError::InvariantViolation(
                            "FARKAS_I256 DERIVE_EMPTY forbids out_le_term",
                        ));
                    }
                }
                Gfc3Step::AntiTaut { assigns } => {
                    out.push(0b100 << 5);
                    push_pv4(&mut out, assigns.len() as u32)?;
                    for a in assigns {
                        push_pv4(&mut out, a.var_term_id)?;
                        match &a.value {
                            Gfc3AntiTautVal::Bool(b) => {
                                out.push(0);
                                out.push(u8::from(*b));
                            }
                            Gfc3AntiTautVal::I256(bytes) => {
                                out.push(1);
                                out.extend_from_slice(bytes);
                            }
                            Gfc3AntiTautVal::I64(v) => {
                                out.push(2);
                                out.extend_from_slice(&v.to_le_bytes());
                            }
                            Gfc3AntiTautVal::AdtCtorTag(tag) => {
                                out.push(3);
                                push_pv4(&mut out, *tag)?;
                            }
                        }
                    }
                }
                Gfc3Step::Del { clause_ids } => {
                    out.push(0b101 << 5);
                    push_pv4(&mut out, clause_ids.len() as u32)?;
                    for &cid in clause_ids {
                        push_pv4(&mut out, cid)?;
                    }
                }
                Gfc3Step::ExtCall(frame) => {
                    frame.encode_into(&mut out)?;
                }
                Gfc3Step::ResCons {
                    res_mask_3b,
                    in_terms,
                    out_terms,
                    budget_term,
                    proof_clause_id,
                } => {
                    if *res_mask_3b == 0 || (*res_mask_3b & !0x07) != 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0xF8,
                            actual: u32::from(*res_mask_3b),
                        });
                    }
                    out.push((0b111 << 5) | *res_mask_3b);
                    push_pv4(&mut out, in_terms.len() as u32)?;
                    for &t in in_terms {
                        push_pv4(&mut out, t)?;
                    }
                    push_pv4(&mut out, out_terms.len() as u32)?;
                    for &t in out_terms {
                        push_pv4(&mut out, t)?;
                    }
                    push_pv4(&mut out, *budget_term)?;
                    push_pv4(&mut out, *proof_clause_id)?;
                }
            }
        }
        Ok(out)
    }

    /// Decodes a 3-section `GFC3-v1 Raw` payload, enforcing DAG acyclicity and all limits.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        if input.len() > GFC3_RAW_MAX_PAYLOAD_LEN as usize {
            return Err(WireError::DosLimitExceeded {
                limit: "GFC3.payload_len",
                max: GFC3_RAW_MAX_PAYLOAD_LEN as usize,
                actual: input.len(),
            });
        }
        let mut c = Cursor::new(input);

        // Section 1: Term DAG
        let term_count = c.read_pv4()? as usize;
        if term_count > GFC3_MAX_TERMS {
            return Err(WireError::DosLimitExceeded {
                limit: "GFC3.term_count",
                max: GFC3_MAX_TERMS,
                actual: term_count,
            });
        }
        let mut terms = Vec::with_capacity(term_count.min(4096));
        for node_id in 0..term_count {
            let check_child = |child: u32| -> Result<u32, WireError> {
                if (child as usize) >= node_id {
                    Err(WireError::InvariantViolation(
                        "GFC3 term DAG child_id must be < node_id",
                    ))
                } else {
                    Ok(child)
                }
            };
            let tag = c.read_u8()?;
            let term = match tag {
                0x00 => {
                    let v = c.read_u8()?;
                    if v > 1 {
                        return Err(WireError::InvalidEnum {
                            field: "Gfc3Term.BoolConst",
                            value: u32::from(v),
                        });
                    }
                    Gfc3Term::BoolConst(v == 1)
                }
                0x01 => Gfc3Term::I256Const(c.read_array::<32>()?),
                0x02 => Gfc3Term::I64Const(i64::from_le_bytes(c.read_array::<8>()?)),
                0x03 => {
                    let sort = c.read_u8()?;
                    if sort > 2 {
                        return Err(WireError::InvalidEnum {
                            field: "Gfc3Term.Var.sort",
                            value: u32::from(sort),
                        });
                    }
                    let sym_id = c.read_pv4()?;
                    Gfc3Term::Var { sort, sym_id }
                }
                0x04 => Gfc3Term::Not(check_child(c.read_pv4()?)?),
                0x05 => {
                    let a = check_child(c.read_pv4()?)?;
                    let b = check_child(c.read_pv4()?)?;
                    Gfc3Term::Eq(a, b)
                }
                0x06 => {
                    let a = check_child(c.read_pv4()?)?;
                    let b = check_child(c.read_pv4()?)?;
                    Gfc3Term::Le(a, b)
                }
                0x07 => {
                    let a = check_child(c.read_pv4()?)?;
                    let b = check_child(c.read_pv4()?)?;
                    Gfc3Term::Add(a, b)
                }
                0x08 => {
                    let coeff_le = c.read_array::<32>()?;
                    let a = check_child(c.read_pv4()?)?;
                    Gfc3Term::MulConst { coeff_le, a }
                }
                0x09 => {
                    let fn_id = c.read_pv4()?;
                    let arity = c.read_pv4()? as usize;
                    let mut args = Vec::with_capacity(arity.min(256));
                    for _ in 0..arity {
                        args.push(check_child(c.read_pv4()?)?);
                    }
                    Gfc3Term::App { fn_id, args }
                }
                0x0A => {
                    let type_id = c.read_pv4()?;
                    let ctor_tag = c.read_pv4()?;
                    let arity = c.read_pv4()? as usize;
                    let mut fields = Vec::with_capacity(arity.min(256));
                    for _ in 0..arity {
                        fields.push(check_child(c.read_pv4()?)?);
                    }
                    Gfc3Term::AdtCtor {
                        type_id,
                        ctor_tag,
                        fields,
                    }
                }
                0x0B => {
                    let ctor_tag = c.read_pv4()?;
                    let field_idx = c.read_pv4()?;
                    let arg = check_child(c.read_pv4()?)?;
                    Gfc3Term::AdtProj {
                        ctor_tag,
                        field_idx,
                        arg,
                    }
                }
                other => {
                    return Err(WireError::InvalidEnum {
                        field: "Gfc3Term.tag",
                        value: u32::from(other),
                    });
                }
            };
            terms.push(term);
        }

        // Section 2: Input Clauses
        let clause_count = c.read_pv4()? as usize;
        if clause_count > GFC3_MAX_CLAUSES {
            return Err(WireError::DosLimitExceeded {
                limit: "GFC3.input_clause_count",
                max: GFC3_MAX_CLAUSES,
                actual: clause_count,
            });
        }
        let mut clauses = Vec::with_capacity(clause_count.min(4096));
        for _ in 0..clause_count {
            let flags = c.read_u8()?;
            if (flags & GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK) != 0 {
                return Err(WireError::InvalidFlags {
                    mask: u32::from(GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK),
                    actual: u32::from(flags),
                });
            }
            let lit_count = c.read_pv4()? as usize;
            let mut lits = Vec::with_capacity(lit_count.min(256));
            for _ in 0..lit_count {
                let lit = c.read_pv4()?;
                let term_id = (lit >> 1) as usize;
                if term_id >= term_count {
                    return Err(WireError::InvariantViolation(
                        "GFC3 clause literal references out-of-range term_id",
                    ));
                }
                lits.push(lit);
            }
            clauses.push(Gfc3Clause { flags, lits });
        }

        // Section 3: 8-Opcode Proof Steps (consume until exact EOF)
        let mut steps = Vec::new();
        while c.remaining() > 0 {
            if steps.len() >= GFC3_MAX_STEPS {
                return Err(WireError::DosLimitExceeded {
                    limit: "GFC3.step_count",
                    max: GFC3_MAX_STEPS,
                    actual: steps.len() + 1,
                });
            }
            let tag = c.read_u8()?;
            let op = tag >> 5;
            let sub5 = tag & 0x1F;
            let step = match op {
                0b000 => {
                    if sub5 != 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x1F,
                            actual: u32::from(sub5),
                        });
                    }
                    let lit_count = c.read_pv4()? as usize;
                    let mut lits = Vec::with_capacity(lit_count.min(256));
                    for _ in 0..lit_count {
                        lits.push(c.read_pv4()?);
                    }
                    let hint_count = c.read_pv4()? as usize;
                    let mut hints = Vec::with_capacity(hint_count.min(256));
                    for _ in 0..hint_count {
                        hints.push(c.read_pv4()?);
                    }
                    Gfc3Step::RupAdd { lits, hints }
                }
                0b001 => {
                    if (sub5 & 0x1E) != 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x1E,
                            actual: u32::from(sub5),
                        });
                    }
                    let is_cong = (sub5 & 1) != 0;
                    let target_eq_term = c.read_pv4()?;
                    let hop_count = c.read_pv4()? as usize;
                    let mut hops = Vec::with_capacity(hop_count.min(256));
                    for _ in 0..hop_count {
                        hops.push(c.read_pv4()?);
                    }
                    Gfc3Step::EqChain {
                        is_cong,
                        target_eq_term,
                        hops,
                    }
                }
                0b010 => {
                    if (sub5 & 0x1E) != 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x1E,
                            actual: u32::from(sub5),
                        });
                    }
                    let is_inject = (sub5 & 1) != 0;
                    let lhs_term = c.read_pv4()?;
                    let rhs_term = c.read_pv4()?;
                    let field_idx = if is_inject {
                        Some(c.read_pv4()?)
                    } else {
                        None
                    };
                    Gfc3Step::AdtRule {
                        is_inject,
                        lhs_term,
                        rhs_term,
                        field_idx,
                    }
                }
                0b011 => {
                    if (sub5 & 0x1E) != 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x1E,
                            actual: u32::from(sub5),
                        });
                    }
                    let derive_le = (sub5 & 1) != 0;
                    let pair_count = c.read_pv4()? as usize;
                    let mut pairs = Vec::with_capacity(pair_count.min(256));
                    for _ in 0..pair_count {
                        let cid = c.read_pv4()?;
                        let coeff = c.read_array::<32>()?;
                        pairs.push((cid, coeff));
                    }
                    let out_le_term = if derive_le {
                        Some(c.read_pv4()?)
                    } else {
                        None
                    };
                    Gfc3Step::FarkasI256 {
                        derive_le,
                        pairs,
                        out_le_term,
                    }
                }
                0b100 => {
                    if sub5 != 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x1F,
                            actual: u32::from(sub5),
                        });
                    }
                    let assign_count = c.read_pv4()? as usize;
                    let mut assigns = Vec::with_capacity(assign_count.min(256));
                    for _ in 0..assign_count {
                        let var_term_id = c.read_pv4()?;
                        let val_kind = c.read_u8()?;
                        let value = match val_kind {
                            0 => {
                                let b = c.read_u8()?;
                                if b > 1 {
                                    return Err(WireError::InvalidEnum {
                                        field: "AntiTaut.Bool",
                                        value: u32::from(b),
                                    });
                                }
                                Gfc3AntiTautVal::Bool(b == 1)
                            }
                            1 => Gfc3AntiTautVal::I256(c.read_array::<32>()?),
                            2 => Gfc3AntiTautVal::I64(i64::from_le_bytes(c.read_array::<8>()?)),
                            3 => Gfc3AntiTautVal::AdtCtorTag(c.read_pv4()?),
                            other => {
                                return Err(WireError::InvalidEnum {
                                    field: "AntiTaut.val_kind",
                                    value: u32::from(other),
                                });
                            }
                        };
                        assigns.push(Gfc3AntiTautAssign { var_term_id, value });
                    }
                    Gfc3Step::AntiTaut { assigns }
                }
                0b101 => {
                    if sub5 != 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x1F,
                            actual: u32::from(sub5),
                        });
                    }
                    let del_count = c.read_pv4()? as usize;
                    let mut clause_ids = Vec::with_capacity(del_count.min(256));
                    for _ in 0..del_count {
                        clause_ids.push(c.read_pv4()?);
                    }
                    Gfc3Step::Del { clause_ids }
                }
                0b110 => Gfc3Step::ExtCall(ExtCallFrame::decode_body(&mut c, sub5)?),
                0b111 => {
                    if (sub5 & 0x18) != 0 || (sub5 & 0x07) == 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x18,
                            actual: u32::from(sub5),
                        });
                    }
                    let res_mask_3b = sub5 & 0x07;
                    let in_count = c.read_pv4()? as usize;
                    let mut in_terms = Vec::with_capacity(in_count.min(256));
                    for _ in 0..in_count {
                        in_terms.push(c.read_pv4()?);
                    }
                    let out_count = c.read_pv4()? as usize;
                    let mut out_terms = Vec::with_capacity(out_count.min(256));
                    for _ in 0..out_count {
                        out_terms.push(c.read_pv4()?);
                    }
                    let budget_term = c.read_pv4()?;
                    let proof_clause_id = c.read_pv4()?;
                    Gfc3Step::ResCons {
                        res_mask_3b,
                        in_terms,
                        out_terms,
                        budget_term,
                        proof_clause_id,
                    }
                }
                _ => unreachable!(),
            };
            steps.push(step);
        }

        Ok(Self {
            terms,
            clauses,
            steps,
        })
    }
}

impl Gfc3RawCert {
    /// Encodes a complete `GFC3-v1 Raw` certificate (`48B header + payload`).
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let payload_bytes = self.payload.encode()?;
        if payload_bytes.is_empty() {
            return Err(WireError::InvariantViolation("GFC3 payload must be non-empty"));
        }
        if payload_bytes.len() > GFC3_RAW_MAX_PAYLOAD_LEN as usize {
            return Err(WireError::DosLimitExceeded {
                limit: "GFC3.payload_len",
                max: GFC3_RAW_MAX_PAYLOAD_LEN as usize,
                actual: payload_bytes.len(),
            });
        }
        let mut hdr = self.header;
        hdr.payload_len = payload_bytes.len() as u32;
        Gfc3RawHeader::decode(&hdr.to_le_bytes())?;
        let mut out = Vec::with_capacity(GFC3_RAW_HEADER_BYTES + payload_bytes.len());
        out.extend_from_slice(&hdr.to_le_bytes());
        out.extend_from_slice(&payload_bytes);
        Ok(out)
    }

    /// Decodes a complete `GFC3-v1 Raw` certificate, enforcing exact payload length.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        if input.len() < GFC3_RAW_HEADER_BYTES {
            return Err(WireError::Truncated {
                expected: GFC3_RAW_HEADER_BYTES,
                actual: input.len(),
            });
        }
        let header = Gfc3RawHeader::decode(&input[..GFC3_RAW_HEADER_BYTES])?;
        let expected_total = GFC3_RAW_HEADER_BYTES + header.payload_len as usize;
        check_exact_len(input, expected_total)?;
        let payload = Gfc3Payload::decode(&input[GFC3_RAW_HEADER_BYTES..])?;
        Ok(Self { header, payload })
    }
}

// ===========================================================================
// 4. GFUPQ1 (64B Header + 10 x 16B Section Directory)
// ===========================================================================

/// `GFUPQ1` 8-byte ASCII magic (`"GFUPQ1\0\0"`).
pub const GFUPQ1_MAGIC: [u8; 8] = *b"GFUPQ1\0\0";
/// Frozen `GFUPQ1` version (`1`).
pub const GFUPQ1_VERSION: u16 = 1;
/// Frozen `GFUPQ1` section count (`10`).
pub const GFUPQ1_SECTION_COUNT: u32 = 10;
/// Exact `GFUPQ1` header size (`64` bytes).
pub const GFUPQ1_HEADER_BYTES: usize = 64;
/// Exact `GFUPQ1` section directory entry size (`16` bytes).
pub const GFUPQ1_SECTION_ENTRY_BYTES: usize = 16;

/// Frozen 64-byte `GFUPQ1` file header.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gfupq1Header {
    pub magic: [u8; 8],
    pub version: u16,
    pub flags: u16,
    pub section_count: u32,
    pub spine_epoch: u64,
    pub fn_def_id: u64,
    pub content_sha256: [u8; 32],
}

impl Gfupq1Header {
    #[must_use]
    pub const fn new(spine_epoch: u64, fn_def_id: u64, content_sha256: [u8; 32]) -> Self {
        Self {
            magic: GFUPQ1_MAGIC,
            version: GFUPQ1_VERSION,
            flags: 0,
            section_count: GFUPQ1_SECTION_COUNT,
            spine_epoch,
            fn_def_id,
            content_sha256,
        }
    }

    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFUPQ1_HEADER_BYTES] {
        let mut out = [0u8; GFUPQ1_HEADER_BYTES];
        out[0..8].copy_from_slice(&self.magic);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.section_count.to_le_bytes());
        out[16..24].copy_from_slice(&self.spine_epoch.to_le_bytes());
        out[24..32].copy_from_slice(&self.fn_def_id.to_le_bytes());
        out[32..64].copy_from_slice(&self.content_sha256);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFUPQ1_HEADER_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<8>()?;
        if magic != GFUPQ1_MAGIC {
            return Err(WireError::BadMagic);
        }
        let version = c.read_u16_le()?;
        if version != GFUPQ1_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: GFUPQ1_VERSION,
                actual: version,
            });
        }
        let flags = c.read_u16_le()?;
        if flags != 0 {
            return Err(WireError::InvalidFlags {
                mask: 0xFFFF,
                actual: u32::from(flags),
            });
        }
        let section_count = c.read_u32_le()?;
        if section_count != GFUPQ1_SECTION_COUNT {
            return Err(WireError::LengthMismatch {
                field: "GFUPQ1.section_count",
                expected: GFUPQ1_SECTION_COUNT as usize,
                actual: section_count as usize,
            });
        }
        let spine_epoch = c.read_u64_le()?;
        let fn_def_id = c.read_u64_le()?;
        let content_sha256 = c.read_array::<32>()?;
        Ok(Self {
            magic,
            version,
            flags,
            section_count,
            spine_epoch,
            fn_def_id,
            content_sha256,
        })
    }
}

/// Frozen 16-byte `GFUPQ1` section directory entry.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct Gfupq1SectionEntry {
    pub section_kind: u16,
    pub elem_align: u16,
    pub elem_count: u32,
    pub byte_offset: u32,
    pub byte_len: u32,
}

impl Gfupq1SectionEntry {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFUPQ1_SECTION_ENTRY_BYTES] {
        let mut out = [0u8; GFUPQ1_SECTION_ENTRY_BYTES];
        out[0..2].copy_from_slice(&self.section_kind.to_le_bytes());
        out[2..4].copy_from_slice(&self.elem_align.to_le_bytes());
        out[4..8].copy_from_slice(&self.elem_count.to_le_bytes());
        out[8..12].copy_from_slice(&self.byte_offset.to_le_bytes());
        out[12..16].copy_from_slice(&self.byte_len.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFUPQ1_SECTION_ENTRY_BYTES)?;
        let mut c = Cursor::new(input);
        let section_kind = c.read_u16_le()?;
        if section_kind >= GFUPQ1_SECTION_COUNT as u16 {
            return Err(WireError::InvalidEnum {
                field: "GFUPQ1_section_entry.section_kind",
                value: u32::from(section_kind),
            });
        }
        let elem_align = c.read_u16_le()?;
        if elem_align == 0 || !elem_align.is_power_of_two() {
            return Err(WireError::InvariantViolation(
                "GFUPQ1_section_entry.elem_align must be power of two",
            ));
        }
        let elem_count = c.read_u32_le()?;
        let byte_offset = c.read_u32_le()?;
        let byte_len = c.read_u32_le()?;
        Ok(Self {
            section_kind,
            elem_align,
            elem_count,
            byte_offset,
            byte_len,
        })
    }
}

/// Complete `GFUPQ1` file container (`64B header + 10 x 16B section entries + payload`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfupq1File {
    pub header: Gfupq1Header,
    pub sections: [Gfupq1SectionEntry; 10],
    pub payload: Vec<u8>,
}

impl Gfupq1File {
    pub const PAYLOAD_BASE_OFFSET: usize =
        GFUPQ1_HEADER_BYTES + (GFUPQ1_SECTION_COUNT as usize) * GFUPQ1_SECTION_ENTRY_BYTES;

    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        Gfupq1Header::decode(&self.header.to_le_bytes())?;
        if self.sections[0].elem_align != 16 {
            return Err(WireError::InvariantViolation(
                "GFUPQ1 section 0 (UpqNode) requires elem_align == 16",
            ));
        }
        let mut out = Vec::with_capacity(Self::PAYLOAD_BASE_OFFSET + self.payload.len());
        out.extend_from_slice(&self.header.to_le_bytes());
        for sec in &self.sections {
            Gfupq1SectionEntry::decode(&sec.to_le_bytes())?;
            out.extend_from_slice(&sec.to_le_bytes());
        }
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        if input.len() < Self::PAYLOAD_BASE_OFFSET {
            return Err(WireError::Truncated {
                expected: Self::PAYLOAD_BASE_OFFSET,
                actual: input.len(),
            });
        }
        let header = Gfupq1Header::decode(&input[..GFUPQ1_HEADER_BYTES])?;
        let mut sections = [Gfupq1SectionEntry::default(); 10];
        for (i, slot) in sections.iter_mut().enumerate() {
            let off = GFUPQ1_HEADER_BYTES + i * GFUPQ1_SECTION_ENTRY_BYTES;
            *slot = Gfupq1SectionEntry::decode(&input[off..off + GFUPQ1_SECTION_ENTRY_BYTES])?;
            if slot.section_kind != i as u16 {
                return Err(WireError::InvariantViolation(
                    "GFUPQ1 section directory must be ordered 0..=9",
                ));
            }
            let end = (slot.byte_offset as usize)
                .checked_add(slot.byte_len as usize)
                .ok_or(WireError::InvariantViolation("GFUPQ1 section offset overflow"))?;
            if slot.byte_len > 0 && ((slot.byte_offset as usize) < Self::PAYLOAD_BASE_OFFSET || end > input.len())
            {
                return Err(WireError::LengthMismatch {
                    field: "GFUPQ1.section_bounds",
                    expected: end,
                    actual: input.len(),
                });
            }
        }
        if sections[0].elem_align != 16 {
            return Err(WireError::InvariantViolation(
                "GFUPQ1 section 0 (UpqNode) requires elem_align == 16",
            ));
        }
        let payload = input[Self::PAYLOAD_BASE_OFFSET..].to_vec();
        Ok(Self {
            header,
            sections,
            payload,
        })
    }
}

// ===========================================================================
// 5. GFI2-GUA (256B Header + 144B Slot Entry + 64B Import Entry) & GFI2-PRIV (48B)
// ===========================================================================

/// `GFI2-GUA` 8-byte ASCII magic (`"GFI2GUA\0"`).
pub const GFI2_GUA_MAGIC: [u8; 8] = *b"GFI2GUA\0";
/// Frozen `GFI2-GUA` format version (`2`).
pub const GFI2_GUA_VERSION: u16 = 2;
/// Frozen `GFI2-GUA` ABI epoch (`1`).
pub const GFI2_GUA_ABI_EPOCH: u16 = 1;
/// Exact `GFI2-GUA` header size (`256` bytes).
pub const GFI2_GUA_HEADER_BYTES: usize = 256;
/// Exact `GFI2_slot_entry` size (`144` bytes).
pub const GFI2_SLOT_ENTRY_BYTES: usize = 144;
/// Exact `GFI2_import_entry` size (`64` bytes).
pub const GFI2_IMPORT_ENTRY_BYTES: usize = 64;

pub const GFI2_FLAG_HAS_PRIV_TRAILER: u32 = 1 << 0;
pub const GFI2_FLAG_HAS_GFABI1_EXPORTS: u32 = 1 << 1;
pub const GFI2_FLAG_HAS_EPOCH_LENS: u32 = 1 << 2;
pub const GFI2_FLAG_RESERVED_ZERO_MASK: u32 = 0xFFFF_FFF8;

/// `GFI2-PRIV` 8-byte ASCII magic (`"GFI2PRV\0"`).
pub const GFI2_PRIV_MAGIC: [u8; 8] = *b"GFI2PRV\0";
/// Exact `GFI2_PRIV_header` size (`48` bytes).
pub const GFI2_PRIV_HEADER_BYTES: usize = 48;

/// Frozen `GFI2_slot_kind` discriminant (`1..=6`).
#[repr(u16)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gfi2SlotKind {
    Type = 1,
    Fn = 2,
    Port = 3,
    Trait = 4,
    Const = 5,
    Lens = 6,
}

impl Gfi2SlotKind {
    pub const fn from_u16(v: u16) -> Result<Self, WireError> {
        match v {
            1 => Ok(Self::Type),
            2 => Ok(Self::Fn),
            3 => Ok(Self::Port),
            4 => Ok(Self::Trait),
            5 => Ok(Self::Const),
            6 => Ok(Self::Lens),
            _ => Err(WireError::InvalidEnum {
                field: "GFI2_slot_entry.slot_kind",
                value: v as u32,
            }),
        }
    }
}

/// Frozen `GFI2_visibility` discriminant (`0..=3`).
#[repr(u16)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gfi2Visibility {
    Private = 0,
    Package = 1,
    Workspace = 2,
    Public = 3,
}

impl Gfi2Visibility {
    pub const fn from_u16(v: u16) -> Result<Self, WireError> {
        match v {
            0 => Ok(Self::Private),
            1 => Ok(Self::Package),
            2 => Ok(Self::Workspace),
            3 => Ok(Self::Public),
            _ => Err(WireError::InvalidEnum {
                field: "GFI2_slot_entry.visibility",
                value: v as u32,
            }),
        }
    }
}

/// Frozen 256-byte `GFI2-GUA` module interface export header.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gfi2GuaHeader {
    pub magic: [u8; 8],
    pub format_version: u16,
    pub abi_epoch: u16,
    pub flags: u32,
    pub code_epoch: u64,
    pub export_slot_count: u32,
    pub import_dep_count: u32,
    pub module_id_sha256: [u8; 32],
    pub nominal_slot_root_sha256: [u8; 32],
    pub abi_layout_root_sha256: [u8; 32],
    pub proof_contract_root_sha256: [u8; 32],
    pub dep_closure_sha256: [u8; 32],
    pub reserved_zero: [u8; 32],
    pub export_digest_sha256: [u8; 32],
}

impl Gfi2GuaHeader {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFI2_GUA_HEADER_BYTES] {
        let mut out = [0u8; GFI2_GUA_HEADER_BYTES];
        out[0..8].copy_from_slice(&self.magic);
        out[8..10].copy_from_slice(&self.format_version.to_le_bytes());
        out[10..12].copy_from_slice(&self.abi_epoch.to_le_bytes());
        out[12..16].copy_from_slice(&self.flags.to_le_bytes());
        out[16..24].copy_from_slice(&self.code_epoch.to_le_bytes());
        out[24..28].copy_from_slice(&self.export_slot_count.to_le_bytes());
        out[28..32].copy_from_slice(&self.import_dep_count.to_le_bytes());
        out[32..64].copy_from_slice(&self.module_id_sha256);
        out[64..96].copy_from_slice(&self.nominal_slot_root_sha256);
        out[96..128].copy_from_slice(&self.abi_layout_root_sha256);
        out[128..160].copy_from_slice(&self.proof_contract_root_sha256);
        out[160..192].copy_from_slice(&self.dep_closure_sha256);
        out[192..224].copy_from_slice(&self.reserved_zero);
        out[224..256].copy_from_slice(&self.export_digest_sha256);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFI2_GUA_HEADER_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<8>()?;
        if magic != GFI2_GUA_MAGIC {
            return Err(WireError::BadMagic);
        }
        let format_version = c.read_u16_le()?;
        if format_version != GFI2_GUA_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: GFI2_GUA_VERSION,
                actual: format_version,
            });
        }
        let abi_epoch = c.read_u16_le()?;
        if abi_epoch != GFI2_GUA_ABI_EPOCH {
            return Err(WireError::UnsupportedVersion {
                expected: GFI2_GUA_ABI_EPOCH,
                actual: abi_epoch,
            });
        }
        let flags = c.read_u32_le()?;
        if (flags & GFI2_FLAG_RESERVED_ZERO_MASK) != 0 {
            return Err(WireError::InvalidFlags {
                mask: GFI2_FLAG_RESERVED_ZERO_MASK,
                actual: flags,
            });
        }
        let code_epoch = c.read_u64_le()?;
        let export_slot_count = c.read_u32_le()?;
        let import_dep_count = c.read_u32_le()?;
        let module_id_sha256 = c.read_array::<32>()?;
        let nominal_slot_root_sha256 = c.read_array::<32>()?;
        let abi_layout_root_sha256 = c.read_array::<32>()?;
        let proof_contract_root_sha256 = c.read_array::<32>()?;
        let dep_closure_sha256 = c.read_array::<32>()?;
        let reserved_zero = c.read_array::<32>()?;
        if reserved_zero != [0u8; 32] {
            return Err(WireError::NonZeroReserved {
                field: "GFI2_GUA.reserved_zero",
            });
        }
        let export_digest_sha256 = c.read_array::<32>()?;
        Ok(Self {
            magic,
            format_version,
            abi_epoch,
            flags,
            code_epoch,
            export_slot_count,
            import_dep_count,
            module_id_sha256,
            nominal_slot_root_sha256,
            abi_layout_root_sha256,
            proof_contract_root_sha256,
            dep_closure_sha256,
            reserved_zero,
            export_digest_sha256,
        })
    }
}

/// Frozen 144-byte `GFI2_slot_entry`.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gfi2SlotEntry {
    pub slot_kind: u16,
    pub visibility: u16,
    pub flags: u32,
    pub wire_tag_or_zero: u64,
    pub slot_key_sha256: [u8; 32],
    pub nominal_sig_sha256: [u8; 32],
    pub abi_layout_sha256: [u8; 32],
    pub proof_contract_sha256: [u8; 32],
}

impl Gfi2SlotEntry {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFI2_SLOT_ENTRY_BYTES] {
        let mut out = [0u8; GFI2_SLOT_ENTRY_BYTES];
        out[0..2].copy_from_slice(&self.slot_kind.to_le_bytes());
        out[2..4].copy_from_slice(&self.visibility.to_le_bytes());
        out[4..8].copy_from_slice(&self.flags.to_le_bytes());
        out[8..16].copy_from_slice(&self.wire_tag_or_zero.to_le_bytes());
        out[16..48].copy_from_slice(&self.slot_key_sha256);
        out[48..80].copy_from_slice(&self.nominal_sig_sha256);
        out[80..112].copy_from_slice(&self.abi_layout_sha256);
        out[112..144].copy_from_slice(&self.proof_contract_sha256);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFI2_SLOT_ENTRY_BYTES)?;
        let mut c = Cursor::new(input);
        let slot_kind = c.read_u16_le()?;
        let _ = Gfi2SlotKind::from_u16(slot_kind)?;
        let visibility = c.read_u16_le()?;
        let _ = Gfi2Visibility::from_u16(visibility)?;
        let flags = c.read_u32_le()?;
        let wire_tag_or_zero = c.read_u64_le()?;
        let slot_key_sha256 = c.read_array::<32>()?;
        let nominal_sig_sha256 = c.read_array::<32>()?;
        let abi_layout_sha256 = c.read_array::<32>()?;
        let proof_contract_sha256 = c.read_array::<32>()?;
        Ok(Self {
            slot_kind,
            visibility,
            flags,
            wire_tag_or_zero,
            slot_key_sha256,
            nominal_sig_sha256,
            abi_layout_sha256,
            proof_contract_sha256,
        })
    }
}

/// Frozen 64-byte `GFI2_import_entry`.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gfi2ImportEntry {
    pub dep_module_id_sha256: [u8; 32],
    pub dep_export_digest_sha256: [u8; 32],
}

impl Gfi2ImportEntry {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFI2_IMPORT_ENTRY_BYTES] {
        let mut out = [0u8; GFI2_IMPORT_ENTRY_BYTES];
        out[0..32].copy_from_slice(&self.dep_module_id_sha256);
        out[32..64].copy_from_slice(&self.dep_export_digest_sha256);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFI2_IMPORT_ENTRY_BYTES)?;
        let mut c = Cursor::new(input);
        let dep_module_id_sha256 = c.read_array::<32>()?;
        let dep_export_digest_sha256 = c.read_array::<32>()?;
        Ok(Self {
            dep_module_id_sha256,
            dep_export_digest_sha256,
        })
    }
}

/// Frozen 48-byte `GFI2_PRIV_header`.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gfi2PrivHeader {
    pub magic: [u8; 8],
    pub priv_slot_count: u32,
    pub reserved_zero: u32,
    pub priv_root_sha256: [u8; 32],
}

impl Gfi2PrivHeader {
    #[must_use]
    pub const fn new(priv_slot_count: u32, priv_root_sha256: [u8; 32]) -> Self {
        Self {
            magic: GFI2_PRIV_MAGIC,
            priv_slot_count,
            reserved_zero: 0,
            priv_root_sha256,
        }
    }

    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFI2_PRIV_HEADER_BYTES] {
        let mut out = [0u8; GFI2_PRIV_HEADER_BYTES];
        out[0..8].copy_from_slice(&self.magic);
        out[8..12].copy_from_slice(&self.priv_slot_count.to_le_bytes());
        out[12..16].copy_from_slice(&self.reserved_zero.to_le_bytes());
        out[16..48].copy_from_slice(&self.priv_root_sha256);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFI2_PRIV_HEADER_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<8>()?;
        if magic != GFI2_PRIV_MAGIC {
            return Err(WireError::BadMagic);
        }
        let priv_slot_count = c.read_u32_le()?;
        let reserved_zero = c.read_u32_le()?;
        if reserved_zero != 0 {
            return Err(WireError::NonZeroReserved {
                field: "GFI2_PRIV_header.reserved_zero",
            });
        }
        let priv_root_sha256 = c.read_array::<32>()?;
        Ok(Self {
            magic,
            priv_slot_count,
            reserved_zero,
            priv_root_sha256,
        })
    }
}

/// Complete `GFI2-GUA` file container (256B header + slot entries + import entries).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfi2GuaFile {
    pub header: Gfi2GuaHeader,
    pub slots: Vec<Gfi2SlotEntry>,
    pub imports: Vec<Gfi2ImportEntry>,
}

impl Gfi2GuaFile {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut hdr = self.header;
        hdr.export_slot_count = self.slots.len() as u32;
        hdr.import_dep_count = self.imports.len() as u32;
        Gfi2GuaHeader::decode(&hdr.to_le_bytes())?;
        let total = GFI2_GUA_HEADER_BYTES
            + self.slots.len() * GFI2_SLOT_ENTRY_BYTES
            + self.imports.len() * GFI2_IMPORT_ENTRY_BYTES;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&hdr.to_le_bytes());
        for s in &self.slots {
            Gfi2SlotEntry::decode(&s.to_le_bytes())?;
            out.extend_from_slice(&s.to_le_bytes());
        }
        for imp in &self.imports {
            out.extend_from_slice(&imp.to_le_bytes());
        }
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        if input.len() < GFI2_GUA_HEADER_BYTES {
            return Err(WireError::Truncated {
                expected: GFI2_GUA_HEADER_BYTES,
                actual: input.len(),
            });
        }
        let header = Gfi2GuaHeader::decode(&input[..GFI2_GUA_HEADER_BYTES])?;
        let slots_bytes = (header.export_slot_count as usize)
            .checked_mul(GFI2_SLOT_ENTRY_BYTES)
            .ok_or(WireError::InvariantViolation("GFI2 slot table size overflow"))?;
        let imports_bytes = (header.import_dep_count as usize)
            .checked_mul(GFI2_IMPORT_ENTRY_BYTES)
            .ok_or(WireError::InvariantViolation("GFI2 import table size overflow"))?;
        let expected = GFI2_GUA_HEADER_BYTES
            .checked_add(slots_bytes)
            .and_then(|v| v.checked_add(imports_bytes))
            .ok_or(WireError::InvariantViolation("GFI2 total size overflow"))?;
        check_exact_len(input, expected)?;

        let mut offset = GFI2_GUA_HEADER_BYTES;
        let mut slots = Vec::with_capacity(header.export_slot_count as usize);
        for _ in 0..header.export_slot_count {
            slots.push(Gfi2SlotEntry::decode(&input[offset..offset + GFI2_SLOT_ENTRY_BYTES])?);
            offset += GFI2_SLOT_ENTRY_BYTES;
        }
        let mut imports = Vec::with_capacity(header.import_dep_count as usize);
        for _ in 0..header.import_dep_count {
            imports.push(Gfi2ImportEntry::decode(
                &input[offset..offset + GFI2_IMPORT_ENTRY_BYTES],
            )?);
            offset += GFI2_IMPORT_ENTRY_BYTES;
        }
        Ok(Self {
            header,
            slots,
            imports,
        })
    }
}

// ===========================================================================
// 6. VWT_v1 (64B) & PWT_v1 (48B)
// ===========================================================================

pub const VWT_V1_ABI_VERSION: u16 = 1;
pub const VWT_V1_BYTES: usize = 64;
pub const VWT_CAP_IS_SEND: u16 = 1 << 0;
pub const VWT_CAP_IS_PURE_FROZEN: u16 = 1 << 1;
pub const VWT_CAP_IS_TRIVIAL_COPY: u16 = 1 << 2;
pub const VWT_CAP_IS_ZST_IMMORTAL: u16 = 1 << 3;
/// `HAS_LINEAR`: MUST be `0` across `GFABI1`.
pub const VWT_CAP_HAS_LINEAR: u16 = 1 << 4;
pub const VWT_CAP_HAS_ARENA: u16 = 1 << 5;
pub const VWT_CAP_HAS_INTERIOR_MUT: u16 = 1 << 6;
pub const VWT_CAP_HAS_FINALIZER: u16 = 1 << 7;
pub const VWT_CAP_RESERVED_ZERO_MASK: u16 = 0xFF00;

/// Frozen 64-byte `VWT_v1` value witness table.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct VwtV1 {
    pub abi_version: u16,
    pub cap_flags: u16,
    pub align: u32,
    pub size: u64,
    pub stride: u64,
    pub type_id: u64,
    pub clone_fn: u64,
    pub drop_fn: u64,
    pub move_fn: u64,
    pub zero_pad_fn: u64,
}

impl VwtV1 {
    /// Rejects `VWT_CAP_HAS_LINEAR` when crossing `GFABI1` (`E-ABI-LINEAR-ZST-FORBIDDEN`).
    pub const fn validate_cross_abi(&self) -> Result<(), WireError> {
        if (self.cap_flags & VWT_CAP_HAS_LINEAR) != 0 {
            Err(WireError::InvariantViolation(
                "VWT_v1 HAS_LINEAR bit MUST be 0 across GFABI1",
            ))
        } else {
            Ok(())
        }
    }

    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; VWT_V1_BYTES] {
        let mut out = [0u8; VWT_V1_BYTES];
        out[0..2].copy_from_slice(&self.abi_version.to_le_bytes());
        out[2..4].copy_from_slice(&self.cap_flags.to_le_bytes());
        out[4..8].copy_from_slice(&self.align.to_le_bytes());
        out[8..16].copy_from_slice(&self.size.to_le_bytes());
        out[16..24].copy_from_slice(&self.stride.to_le_bytes());
        out[24..32].copy_from_slice(&self.type_id.to_le_bytes());
        out[32..40].copy_from_slice(&self.clone_fn.to_le_bytes());
        out[40..48].copy_from_slice(&self.drop_fn.to_le_bytes());
        out[48..56].copy_from_slice(&self.move_fn.to_le_bytes());
        out[56..64].copy_from_slice(&self.zero_pad_fn.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, VWT_V1_BYTES)?;
        let mut c = Cursor::new(input);
        let abi_version = c.read_u16_le()?;
        if abi_version != VWT_V1_ABI_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: VWT_V1_ABI_VERSION,
                actual: abi_version,
            });
        }
        let cap_flags = c.read_u16_le()?;
        if (cap_flags & VWT_CAP_RESERVED_ZERO_MASK) != 0 {
            return Err(WireError::InvalidFlags {
                mask: u32::from(VWT_CAP_RESERVED_ZERO_MASK),
                actual: u32::from(cap_flags),
            });
        }
        let align = c.read_u32_le()?;
        if align == 0 || !align.is_power_of_two() {
            return Err(WireError::InvariantViolation("VWT_v1.align must be power of two"));
        }
        let size = c.read_u64_le()?;
        let stride = c.read_u64_le()?;
        let type_id = c.read_u64_le()?;
        let clone_fn = c.read_u64_le()?;
        let drop_fn = c.read_u64_le()?;
        let move_fn = c.read_u64_le()?;
        let zero_pad_fn = c.read_u64_le()?;
        Ok(Self {
            abi_version,
            cap_flags,
            align,
            size,
            stride,
            type_id,
            clone_fn,
            drop_fn,
            move_fn,
            zero_pad_fn,
        })
    }
}

pub const PWT_V1_ABI_VERSION: u16 = 1;
pub const PWT_V1_BYTES: usize = 48;

/// Frozen 48-byte `PWT_v1` protocol/trait witness table.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct PwtV1 {
    pub abi_version: u16,
    pub flags: u16,
    pub method_count: u32,
    pub super_pwt_count: u32,
    pub reserved_zero: u32,
    pub trait_id: u64,
    pub vwt_ptr: u64,
    pub methods_ptr: u64,
    pub super_pwts_ptr: u64,
}

impl PwtV1 {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; PWT_V1_BYTES] {
        let mut out = [0u8; PWT_V1_BYTES];
        out[0..2].copy_from_slice(&self.abi_version.to_le_bytes());
        out[2..4].copy_from_slice(&self.flags.to_le_bytes());
        out[4..8].copy_from_slice(&self.method_count.to_le_bytes());
        out[8..12].copy_from_slice(&self.super_pwt_count.to_le_bytes());
        out[12..16].copy_from_slice(&self.reserved_zero.to_le_bytes());
        out[16..24].copy_from_slice(&self.trait_id.to_le_bytes());
        out[24..32].copy_from_slice(&self.vwt_ptr.to_le_bytes());
        out[32..40].copy_from_slice(&self.methods_ptr.to_le_bytes());
        out[40..48].copy_from_slice(&self.super_pwts_ptr.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, PWT_V1_BYTES)?;
        let mut c = Cursor::new(input);
        let abi_version = c.read_u16_le()?;
        if abi_version != PWT_V1_ABI_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: PWT_V1_ABI_VERSION,
                actual: abi_version,
            });
        }
        let flags = c.read_u16_le()?;
        if flags != 0 {
            return Err(WireError::InvalidFlags {
                mask: 0xFFFF,
                actual: u32::from(flags),
            });
        }
        let method_count = c.read_u32_le()?;
        let super_pwt_count = c.read_u32_le()?;
        let reserved_zero = c.read_u32_le()?;
        if reserved_zero != 0 {
            return Err(WireError::NonZeroReserved {
                field: "PWT_v1.reserved_zero",
            });
        }
        let trait_id = c.read_u64_le()?;
        let vwt_ptr = c.read_u64_le()?;
        let methods_ptr = c.read_u64_le()?;
        let super_pwts_ptr = c.read_u64_le()?;
        Ok(Self {
            abi_version,
            flags,
            method_count,
            super_pwt_count,
            reserved_zero,
            trait_id,
            vwt_ptr,
            methods_ptr,
            super_pwts_ptr,
        })
    }
}

// ===========================================================================
// 7. GFCBOR1 (RFC 8949 CDE Canonical CBOR + ZST 0xF6 + DoS Limits)
// ===========================================================================

/// Mandatory 1-byte ZST encoding (`0xF6` = CBOR `null`) to prevent zero-byte amplification.
pub const GFCBOR1_ZST_BYTE: u8 = 0xF6;
/// Hard DoS bound on nesting depth (`64`).
pub const GFCBOR1_MAX_DEPTH: usize = 64;
/// Hard DoS bound on single-message decoded allocation (`16 MiB`).
pub const GFCBOR1_MAX_ALLOC_BYTES: usize = 16 * 1024 * 1024;

/// Canonical `GFCBOR1` value tree (RFC 8949 §4.2.1 CDE subset).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum CborValue {
    /// Major type 0: unsigned integer `0..=u64::MAX`.
    Unsigned(u64),
    /// Major type 1: negative integer representing `-1 - n`.
    Negative(u64),
    /// Major type 2: byte string.
    Bytes(Vec<u8>),
    /// Major type 3: UTF-8 text string.
    Text(String),
    /// Major type 4: definite-length array.
    Array(Vec<CborValue>),
    /// Major type 5: definite-length map with canonically sorted unique keys.
    Map(Vec<(CborValue, CborValue)>),
    /// Major type 7: boolean (`0xF4` = false, `0xF5` = true).
    Bool(bool),
    /// Major type 7 (`0xF6`): CBOR `null`, mandatory 1-byte representation for all ZSTs.
    Zst,
}

impl CborValue {
    /// Convenience constructor for negative `i64` values (`v < 0`).
    #[must_use]
    pub const fn from_negative_i64(v: i64) -> Option<Self> {
        if v < 0 {
            Some(Self::Negative((-1i64).wrapping_sub(v) as u64))
        } else {
            None
        }
    }
}

fn cbor_encode_head(out: &mut Vec<u8>, major: u8, val: u64) {
    let m = major << 5;
    if val < 24 {
        out.push(m | (val as u8));
    } else if val <= u64::from(u8::MAX) {
        out.push(m | 24);
        out.push(val as u8);
    } else if val <= u64::from(u16::MAX) {
        out.push(m | 25);
        out.extend_from_slice(&(val as u16).to_be_bytes());
    } else if val <= u64::from(u32::MAX) {
        out.push(m | 26);
        out.extend_from_slice(&(val as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&val.to_be_bytes());
    }
}

fn cbor_encode_value(val: &CborValue, out: &mut Vec<u8>, depth: usize) -> Result<(), WireError> {
    if depth > GFCBOR1_MAX_DEPTH {
        return Err(WireError::DosLimitExceeded {
            limit: "GFCBOR1.depth",
            max: GFCBOR1_MAX_DEPTH,
            actual: depth,
        });
    }
    match val {
        CborValue::Unsigned(n) => cbor_encode_head(out, 0, *n),
        CborValue::Negative(n) => cbor_encode_head(out, 1, *n),
        CborValue::Bytes(b) => {
            cbor_encode_head(out, 2, b.len() as u64);
            out.extend_from_slice(b);
        }
        CborValue::Text(s) => {
            cbor_encode_head(out, 3, s.len() as u64);
            out.extend_from_slice(s.as_bytes());
        }
        CborValue::Array(items) => {
            cbor_encode_head(out, 4, items.len() as u64);
            for item in items {
                cbor_encode_value(item, out, depth + 1)?;
            }
        }
        CborValue::Map(entries) => {
            // RFC 8949 §4.2.1: sort map keys by their canonical encoded byte representation.
            let mut encoded_pairs: Vec<(Vec<u8>, Vec<u8>)> = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                let mut kb = Vec::new();
                cbor_encode_value(k, &mut kb, depth + 1)?;
                let mut vb = Vec::new();
                cbor_encode_value(v, &mut vb, depth + 1)?;
                encoded_pairs.push((kb, vb));
            }
            encoded_pairs.sort_by(|a, b| a.0.cmp(&b.0));
            for w in encoded_pairs.windows(2) {
                if w[0].0 == w[1].0 {
                    return Err(WireError::InvalidCbor("duplicate map key"));
                }
            }
            cbor_encode_head(out, 5, encoded_pairs.len() as u64);
            for (kb, vb) in encoded_pairs {
                out.extend_from_slice(&kb);
                out.extend_from_slice(&vb);
            }
        }
        CborValue::Bool(false) => out.push(0xF4),
        CborValue::Bool(true) => out.push(0xF5),
        CborValue::Zst => out.push(GFCBOR1_ZST_BYTE),
    }
    Ok(())
}

/// Encodes a [`CborValue`] into canonical `GFCBOR1` (RFC 8949 CDE) bytes.
pub fn encode_gfcbor1(val: &CborValue) -> Result<Vec<u8>, WireError> {
    let mut out = Vec::new();
    cbor_encode_value(val, &mut out, 0)?;
    if out.len() > GFCBOR1_MAX_ALLOC_BYTES {
        return Err(WireError::DosLimitExceeded {
            limit: "GFCBOR1.alloc_bytes",
            max: GFCBOR1_MAX_ALLOC_BYTES,
            actual: out.len(),
        });
    }
    Ok(out)
}

struct CborDecoder<'a> {
    buf: &'a [u8],
    pos: usize,
    max_depth: usize,
    max_alloc: usize,
    alloc_used: usize,
}

impl<'a> CborDecoder<'a> {
    fn charge_alloc(&mut self, bytes: usize) -> Result<(), WireError> {
        self.alloc_used = self.alloc_used.saturating_add(bytes);
        if self.alloc_used > self.max_alloc {
            Err(WireError::DosLimitExceeded {
                limit: "GFCBOR1.alloc_bytes",
                max: self.max_alloc,
                actual: self.alloc_used,
            })
        } else {
            Ok(())
        }
    }

    fn read_u8(&mut self) -> Result<u8, WireError> {
        if self.pos >= self.buf.len() {
            return Err(WireError::Truncated {
                expected: 1,
                actual: 0,
            });
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.pos.checked_add(len).ok_or(WireError::Truncated {
            expected: usize::MAX,
            actual: self.buf.len() - self.pos,
        })?;
        if end > self.buf.len() {
            return Err(WireError::Truncated {
                expected: len,
                actual: self.buf.len() - self.pos,
            });
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn read_uint_arg(&mut self, ai: u8) -> Result<u64, WireError> {
        match ai {
            0..=23 => Ok(u64::from(ai)),
            24 => {
                let v = u64::from(self.read_u8()?);
                if v < 24 {
                    return Err(WireError::InvalidCbor("non-canonical 1-byte uint"));
                }
                Ok(v)
            }
            25 => {
                let b = self.read_slice(2)?;
                let v = u64::from(u16::from_be_bytes([b[0], b[1]]));
                if v <= u64::from(u8::MAX) {
                    return Err(WireError::InvalidCbor("non-canonical 2-byte uint"));
                }
                Ok(v)
            }
            26 => {
                let b = self.read_slice(4)?;
                let v = u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
                if v <= u64::from(u16::MAX) {
                    return Err(WireError::InvalidCbor("non-canonical 4-byte uint"));
                }
                Ok(v)
            }
            27 => {
                let b = self.read_slice(8)?;
                let v = u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
                if v <= u64::from(u32::MAX) {
                    return Err(WireError::InvalidCbor("non-canonical 8-byte uint"));
                }
                Ok(v)
            }
            31 => Err(WireError::InvalidCbor("indefinite-length encoding forbidden")),
            _ => Err(WireError::InvalidCbor("reserved additional info")),
        }
    }

    fn decode_value(&mut self, depth: usize) -> Result<CborValue, WireError> {
        if depth > self.max_depth {
            return Err(WireError::DosLimitExceeded {
                limit: "GFCBOR1.depth",
                max: self.max_depth,
                actual: depth,
            });
        }
        self.charge_alloc(size_of::<CborValue>())?;
        let ib = self.read_u8()?;
        let major = ib >> 5;
        let ai = ib & 0x1F;
        match major {
            0 => Ok(CborValue::Unsigned(self.read_uint_arg(ai)?)),
            1 => Ok(CborValue::Negative(self.read_uint_arg(ai)?)),
            2 => {
                let len = usize::try_from(self.read_uint_arg(ai)?).map_err(|_| {
                    WireError::DosLimitExceeded {
                        limit: "GFCBOR1.alloc_bytes",
                        max: self.max_alloc,
                        actual: usize::MAX,
                    }
                })?;
                self.charge_alloc(len)?;
                Ok(CborValue::Bytes(self.read_slice(len)?.to_vec()))
            }
            3 => {
                let len = usize::try_from(self.read_uint_arg(ai)?).map_err(|_| {
                    WireError::DosLimitExceeded {
                        limit: "GFCBOR1.alloc_bytes",
                        max: self.max_alloc,
                        actual: usize::MAX,
                    }
                })?;
                self.charge_alloc(len)?;
                let raw = self.read_slice(len)?;
                let s = core::str::from_utf8(raw).map_err(|_| WireError::InvalidUtf8)?;
                Ok(CborValue::Text(s.to_owned()))
            }
            4 => {
                let count = usize::try_from(self.read_uint_arg(ai)?).map_err(|_| {
                    WireError::DosLimitExceeded {
                        limit: "GFCBOR1.alloc_bytes",
                        max: self.max_alloc,
                        actual: usize::MAX,
                    }
                })?;
                let mut items = Vec::with_capacity(count.min(256));
                for _ in 0..count {
                    items.push(self.decode_value(depth + 1)?);
                }
                Ok(CborValue::Array(items))
            }
            5 => {
                let count = usize::try_from(self.read_uint_arg(ai)?).map_err(|_| {
                    WireError::DosLimitExceeded {
                        limit: "GFCBOR1.alloc_bytes",
                        max: self.max_alloc,
                        actual: usize::MAX,
                    }
                })?;
                let mut entries = Vec::with_capacity(count.min(256));
                let mut prev_key_bytes: Option<&'a [u8]> = None;
                for _ in 0..count {
                    let k_start = self.pos;
                    let key = self.decode_value(depth + 1)?;
                    let k_bytes = &self.buf[k_start..self.pos];
                    if let Some(prev) = prev_key_bytes {
                        match prev.cmp(k_bytes) {
                            core::cmp::Ordering::Less => {}
                            core::cmp::Ordering::Equal => {
                                return Err(WireError::InvalidCbor("duplicate map key"));
                            }
                            core::cmp::Ordering::Greater => {
                                return Err(WireError::InvalidCbor(
                                    "map keys not in canonical sorted byte order",
                                ));
                            }
                        }
                    }
                    prev_key_bytes = Some(k_bytes);
                    let val = self.decode_value(depth + 1)?;
                    entries.push((key, val));
                }
                Ok(CborValue::Map(entries))
            }
            6 => Err(WireError::InvalidCbor("CBOR semantic tags not permitted in GFCBOR1")),
            7 => match ai {
                20 => Ok(CborValue::Bool(false)),
                21 => Ok(CborValue::Bool(true)),
                22 => Ok(CborValue::Zst),
                31 => Err(WireError::InvalidCbor("unexpected break stop code 0xFF")),
                _ => Err(WireError::InvalidCbor("unsupported simple value or float")),
            },
            _ => unreachable!(),
        }
    }
}

/// Decodes a canonical `GFCBOR1` message using the normative DoS limits
/// (`MAX_DEPTH = 64`, `MAX_ALLOC_BYTES = 16 MiB`).
pub fn decode_gfcbor1(input: &[u8]) -> Result<CborValue, WireError> {
    decode_gfcbor1_with_limits(input, GFCBOR1_MAX_DEPTH, GFCBOR1_MAX_ALLOC_BYTES)
}

/// Decodes a canonical `GFCBOR1` message with caller-specified DoS limits.
pub fn decode_gfcbor1_with_limits(
    input: &[u8],
    max_depth: usize,
    max_alloc: usize,
) -> Result<CborValue, WireError> {
    let mut dec = CborDecoder {
        buf: input,
        pos: 0,
        max_depth,
        max_alloc,
        alloc_used: 0,
    };
    let val = dec.decode_value(0)?;
    if dec.pos != input.len() {
        return Err(WireError::TrailingBytes {
            extra: input.len() - dec.pos,
        });
    }
    Ok(val)
}

// ===========================================================================
// 8. GFTREC01 (32B File Header + 48B Frame Header + 32B Tail BLAKE3 Chain)
// ===========================================================================

pub const GFTREC01_MAGIC: [u8; 8] = *b"GFTREC01";
pub const GFTREC01_VERSION: u16 = 1;
pub const GFTREC01_FILE_HEADER_BYTES: usize = 32;
pub const GFTREC01_FRAME_HEADER_BYTES: usize = 48;
pub const GFTREC01_TAIL_HASH_BYTES: usize = 32;

/// Frozen `GFTREC01_frame_kind` core values (`0x0001..=0x000C`) and extension diagnostic range (`0x8000..=0xFFFF`).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gftrec01FrameKind {
    SessionStart,
    PortReq,
    PortResp,
    TimerTick,
    TaskSpawn,
    TaskCancel,
    SnapshotCommit,
    EpochLensMigrate,
    FaultOrHalt,
    SessionEnd,
    ReproMeta,
    ChoiceTape,
    ExtensionDiag(u16),
}

impl Gftrec01FrameKind {
    #[must_use]
    pub const fn to_u16(self) -> u16 {
        match self {
            Self::SessionStart => 0x0001,
            Self::PortReq => 0x0002,
            Self::PortResp => 0x0003,
            Self::TimerTick => 0x0004,
            Self::TaskSpawn => 0x0005,
            Self::TaskCancel => 0x0006,
            Self::SnapshotCommit => 0x0007,
            Self::EpochLensMigrate => 0x0008,
            Self::FaultOrHalt => 0x0009,
            Self::SessionEnd => 0x000A,
            Self::ReproMeta => 0x000B,
            Self::ChoiceTape => 0x000C,
            Self::ExtensionDiag(v) => v,
        }
    }

    pub const fn from_u16(v: u16) -> Result<Self, WireError> {
        match v {
            0x0001 => Ok(Self::SessionStart),
            0x0002 => Ok(Self::PortReq),
            0x0003 => Ok(Self::PortResp),
            0x0004 => Ok(Self::TimerTick),
            0x0005 => Ok(Self::TaskSpawn),
            0x0006 => Ok(Self::TaskCancel),
            0x0007 => Ok(Self::SnapshotCommit),
            0x0008 => Ok(Self::EpochLensMigrate),
            0x0009 => Ok(Self::FaultOrHalt),
            0x000A => Ok(Self::SessionEnd),
            0x000B => Ok(Self::ReproMeta),
            0x000C => Ok(Self::ChoiceTape),
            0x8000..=0xFFFF => Ok(Self::ExtensionDiag(v)),
            _ => Err(WireError::InvalidEnum {
                field: "GFTREC01_frame_header.frame_kind",
                value: v as u32,
            }),
        }
    }
}

/// Frozen 32-byte `GFTREC01` flight-recorder file header.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01FileHeader {
    pub magic: [u8; 8],
    pub version: u16,
    pub flags: u16,
    pub reserved_zero: u32,
    pub trace_id: [u8; 16],
}

impl Gftrec01FileHeader {
    #[must_use]
    pub const fn new(trace_id: u128) -> Self {
        Self {
            magic: GFTREC01_MAGIC,
            version: GFTREC01_VERSION,
            flags: 0,
            reserved_zero: 0,
            trace_id: trace_id.to_le_bytes(),
        }
    }

    #[must_use]
    pub const fn trace_id_u128(&self) -> u128 {
        u128::from_le_bytes(self.trace_id)
    }

    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFTREC01_FILE_HEADER_BYTES] {
        let mut out = [0u8; GFTREC01_FILE_HEADER_BYTES];
        out[0..8].copy_from_slice(&self.magic);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.reserved_zero.to_le_bytes());
        out[16..32].copy_from_slice(&self.trace_id);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFTREC01_FILE_HEADER_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<8>()?;
        if magic != GFTREC01_MAGIC {
            return Err(WireError::BadMagic);
        }
        let version = c.read_u16_le()?;
        if version != GFTREC01_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: GFTREC01_VERSION,
                actual: version,
            });
        }
        let flags = c.read_u16_le()?;
        if flags != 0 {
            return Err(WireError::InvalidFlags {
                mask: 0xFFFF,
                actual: u32::from(flags),
            });
        }
        let reserved_zero = c.read_u32_le()?;
        if reserved_zero != 0 {
            return Err(WireError::NonZeroReserved {
                field: "GFTREC01_file_header.reserved_zero",
            });
        }
        let trace_id = c.read_u128_le()?.to_le_bytes();
        Ok(Self {
            magic,
            version,
            flags,
            reserved_zero,
            trace_id,
        })
    }
}

/// Frozen 48-byte `GFTREC01` frame header.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01FrameHeader {
    pub seq_no: u64,
    pub frame_kind: u16,
    pub flags: u16,
    pub payload_len: u32,
    pub causal_frame_m64: [u8; 32],
}

impl Gftrec01FrameHeader {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFTREC01_FRAME_HEADER_BYTES] {
        let mut out = [0u8; GFTREC01_FRAME_HEADER_BYTES];
        out[0..8].copy_from_slice(&self.seq_no.to_le_bytes());
        out[8..10].copy_from_slice(&self.frame_kind.to_le_bytes());
        out[10..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.payload_len.to_le_bytes());
        out[16..48].copy_from_slice(&self.causal_frame_m64);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFTREC01_FRAME_HEADER_BYTES)?;
        let mut c = Cursor::new(input);
        let seq_no = c.read_u64_le()?;
        let frame_kind = c.read_u16_le()?;
        let _ = Gftrec01FrameKind::from_u16(frame_kind)?;
        let flags = c.read_u16_le()?;
        if flags != 0 {
            return Err(WireError::InvalidFlags {
                mask: 0xFFFF,
                actual: u32::from(flags),
            });
        }
        let payload_len = c.read_u32_le()?;
        let causal_frame_m64 = c.read_array::<32>()?;
        Ok(Self {
            seq_no,
            frame_kind,
            flags,
            payload_len,
            causal_frame_m64,
        })
    }
}

/// Single `GFTREC01` frame (`48B header + GFCBOR1 payload`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01Frame {
    pub header: Gftrec01FrameHeader,
    pub payload: Vec<u8>,
}

/// Complete `GFTREC01` flight-recorder stream (`32B file hdr + frames + 32B tail chain digest`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01Stream {
    pub file_header: Gftrec01FileHeader,
    pub frames: Vec<Gftrec01Frame>,
    pub tail_chain_blake3: [u8; 32],
}

impl Gftrec01Stream {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        Gftrec01FileHeader::decode(&self.file_header.to_le_bytes())?;
        let mut out = Vec::new();
        out.extend_from_slice(&self.file_header.to_le_bytes());
        for (idx, frame) in self.frames.iter().enumerate() {
            if frame.header.seq_no != idx as u64 {
                return Err(WireError::InvariantViolation(
                    "GFTREC01 frame seq_no must be strictly monotonic from 0",
                ));
            }
            let mut fh = frame.header;
            fh.payload_len = frame.payload.len() as u32;
            Gftrec01FrameHeader::decode(&fh.to_le_bytes())?;
            out.extend_from_slice(&fh.to_le_bytes());
            out.extend_from_slice(&frame.payload);
        }
        out.extend_from_slice(&self.tail_chain_blake3);
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let min_len = GFTREC01_FILE_HEADER_BYTES + GFTREC01_TAIL_HASH_BYTES;
        if input.len() < min_len {
            return Err(WireError::Truncated {
                expected: min_len,
                actual: input.len(),
            });
        }
        let file_header = Gftrec01FileHeader::decode(&input[..GFTREC01_FILE_HEADER_BYTES])?;
        let body_end = input.len() - GFTREC01_TAIL_HASH_BYTES;
        let mut pos = GFTREC01_FILE_HEADER_BYTES;
        let mut frames = Vec::new();
        let mut expected_seq = 0u64;
        while pos < body_end {
            if pos + GFTREC01_FRAME_HEADER_BYTES > body_end {
                return Err(WireError::Truncated {
                    expected: GFTREC01_FRAME_HEADER_BYTES,
                    actual: body_end - pos,
                });
            }
            let fh = Gftrec01FrameHeader::decode(&input[pos..pos + GFTREC01_FRAME_HEADER_BYTES])?;
            if fh.seq_no != expected_seq {
                return Err(WireError::InvariantViolation(
                    "GFTREC01 frame seq_no must be strictly monotonic from 0",
                ));
            }
            pos += GFTREC01_FRAME_HEADER_BYTES;
            let plen = fh.payload_len as usize;
            if pos + plen > body_end {
                return Err(WireError::Truncated {
                    expected: plen,
                    actual: body_end - pos,
                });
            }
            let payload = input[pos..pos + plen].to_vec();
            pos += plen;
            frames.push(Gftrec01Frame {
                header: fh,
                payload,
            });
            expected_seq += 1;
        }
        let mut tail_chain_blake3 = [0u8; 32];
        tail_chain_blake3.copy_from_slice(&input[body_end..]);
        Ok(Self {
            file_header,
            frames,
            tail_chain_blake3,
        })
    }
}

// ===========================================================================
// 9. GSP2 (64B Header + GFCBOR1 Payload + 32B Keyed BLAKE3 MAC)
// ===========================================================================

pub const GSP2_MAGIC: [u8; 4] = *b"GSP2";
pub const GSP2_VERSION: u16 = 2;
pub const GSP2_HEADER_BYTES: usize = 64;
pub const GSP2_MAC_BYTES: usize = 32;

/// Frozen 64-byte `GSP2` durable snapshot header.
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gsp2Header {
    pub magic: [u8; 4],
    pub version: u16,
    pub flags: u16,
    pub epoch_id: u64,
    pub fence_token: u64,
    pub state_machine_blake3: [u8; 32],
    pub state_tag: u32,
    pub payload_len: u32,
}

impl Gsp2Header {
    #[must_use]
    pub const fn new(
        epoch_id: u64,
        fence_token: u64,
        state_machine_blake3: [u8; 32],
        state_tag: u32,
        payload_len: u32,
    ) -> Self {
        Self {
            magic: GSP2_MAGIC,
            version: GSP2_VERSION,
            flags: 0,
            epoch_id,
            fence_token,
            state_machine_blake3,
            state_tag,
            payload_len,
        }
    }

    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GSP2_HEADER_BYTES] {
        let mut out = [0u8; GSP2_HEADER_BYTES];
        out[0..4].copy_from_slice(&self.magic);
        out[4..6].copy_from_slice(&self.version.to_le_bytes());
        out[6..8].copy_from_slice(&self.flags.to_le_bytes());
        out[8..16].copy_from_slice(&self.epoch_id.to_le_bytes());
        out[16..24].copy_from_slice(&self.fence_token.to_le_bytes());
        out[24..56].copy_from_slice(&self.state_machine_blake3);
        out[56..60].copy_from_slice(&self.state_tag.to_le_bytes());
        out[60..64].copy_from_slice(&self.payload_len.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GSP2_HEADER_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<4>()?;
        if magic != GSP2_MAGIC {
            return Err(WireError::BadMagic);
        }
        let version = c.read_u16_le()?;
        if version != GSP2_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: GSP2_VERSION,
                actual: version,
            });
        }
        let flags = c.read_u16_le()?;
        if flags != 0 {
            return Err(WireError::InvalidFlags {
                mask: 0xFFFF,
                actual: u32::from(flags),
            });
        }
        let epoch_id = c.read_u64_le()?;
        let fence_token = c.read_u64_le()?;
        let state_machine_blake3 = c.read_array::<32>()?;
        let state_tag = c.read_u32_le()?;
        let payload_len = c.read_u32_le()?;
        Ok(Self {
            magic,
            version,
            flags,
            epoch_id,
            fence_token,
            state_machine_blake3,
            state_tag,
            payload_len,
        })
    }
}

/// Complete `GSP2` snapshot (`64B header + payload + 32B tail MAC`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gsp2Snapshot {
    pub header: Gsp2Header,
    pub payload: Vec<u8>,
    pub mac_blake3: [u8; 32],
}

impl Gsp2Snapshot {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut hdr = self.header;
        hdr.payload_len = self.payload.len() as u32;
        Gsp2Header::decode(&hdr.to_le_bytes())?;
        let mut out = Vec::with_capacity(GSP2_HEADER_BYTES + self.payload.len() + GSP2_MAC_BYTES);
        out.extend_from_slice(&hdr.to_le_bytes());
        out.extend_from_slice(&self.payload);
        out.extend_from_slice(&self.mac_blake3);
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let min_len = GSP2_HEADER_BYTES + GSP2_MAC_BYTES;
        if input.len() < min_len {
            return Err(WireError::Truncated {
                expected: min_len,
                actual: input.len(),
            });
        }
        let header = Gsp2Header::decode(&input[..GSP2_HEADER_BYTES])?;
        let expected = GSP2_HEADER_BYTES + header.payload_len as usize + GSP2_MAC_BYTES;
        check_exact_len(input, expected)?;
        let payload_end = GSP2_HEADER_BYTES + header.payload_len as usize;
        let payload = input[GSP2_HEADER_BYTES..payload_end].to_vec();
        let mut mac_blake3 = [0u8; 32];
        mac_blake3.copy_from_slice(&input[payload_end..]);
        Ok(Self {
            header,
            payload,
            mac_blake3,
        })
    }
}

// ===========================================================================
// 10. GFTSPAN1 (16B Header + N x 8B DebugSpan)
// ===========================================================================

pub const GFTSPAN1_VERSION: u16 = 1;
pub const GFTSPAN1_HEADER_BYTES: usize = 16;

/// `GFTSPAN1` source-map table header (`magic[8] | version:u16 | flags:u16 | span_count:u32`).
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gftspan1Header {
    pub magic: [u8; 8],
    pub version: u16,
    pub flags: u16,
    pub span_count: u32,
}

impl Gftspan1Header {
    #[must_use]
    pub const fn new(span_count: u32) -> Self {
        Self {
            magic: GFTSPAN1_MAGIC,
            version: GFTSPAN1_VERSION,
            flags: 0,
            span_count,
        }
    }

    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFTSPAN1_HEADER_BYTES] {
        let mut out = [0u8; GFTSPAN1_HEADER_BYTES];
        out[0..8].copy_from_slice(&self.magic);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.span_count.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFTSPAN1_HEADER_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<8>()?;
        if magic != GFTSPAN1_MAGIC {
            return Err(WireError::BadMagic);
        }
        let version = c.read_u16_le()?;
        if version != GFTSPAN1_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: GFTSPAN1_VERSION,
                actual: version,
            });
        }
        let flags = c.read_u16_le()?;
        if flags != 0 {
            return Err(WireError::InvalidFlags {
                mask: 0xFFFF,
                actual: u32::from(flags),
            });
        }
        let span_count = c.read_u32_le()?;
        Ok(Self {
            magic,
            version,
            flags,
            span_count,
        })
    }
}

/// Complete `GFTSPAN1` debug-span table (`16B header + span_count * 8B DebugSpan`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftspan1Table {
    pub spans: Vec<DebugSpan>,
}

impl Gftspan1Table {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let hdr = Gftspan1Header::new(self.spans.len() as u32);
        let mut out = Vec::with_capacity(GFTSPAN1_HEADER_BYTES + self.spans.len() * 8);
        out.extend_from_slice(&hdr.to_le_bytes());
        for span in &self.spans {
            if span.start > span.end {
                return Err(WireError::InvalidSpan {
                    start: span.start,
                    end: span.end,
                });
            }
            out.extend_from_slice(&span.to_le_bytes());
        }
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        if input.len() < GFTSPAN1_HEADER_BYTES {
            return Err(WireError::Truncated {
                expected: GFTSPAN1_HEADER_BYTES,
                actual: input.len(),
            });
        }
        let hdr = Gftspan1Header::decode(&input[..GFTSPAN1_HEADER_BYTES])?;
        let expected = GFTSPAN1_HEADER_BYTES
            .checked_add((hdr.span_count as usize).saturating_mul(8))
            .ok_or(WireError::InvariantViolation("GFTSPAN1 size overflow"))?;
        check_exact_len(input, expected)?;
        let mut spans = Vec::with_capacity(hdr.span_count as usize);
        for i in 0..(hdr.span_count as usize) {
            let off = GFTSPAN1_HEADER_BYTES + i * 8;
            let mut raw = [0u8; 8];
            raw.copy_from_slice(&input[off..off + 8]);
            let start = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
            let end = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
            let span = DebugSpan::from_le_bytes(raw)
                .ok_or(WireError::InvalidSpan { start, end })?;
            spans.push(span);
        }
        Ok(Self { spans })
    }
}

// ===========================================================================
// 11. S1 Seam: GFPORT1 (96B, align 8)
// ===========================================================================

pub const GFPORT1_MAGIC: [u8; 4] = *b"GFP1";
pub const GFPORT1_VERSION: u16 = 1;
pub const GFPORT1_BYTES: usize = 96;
pub const GFPORT1_OP_FLAG_IDEMPOTENT_RETRY: u16 = 1 << 0;
pub const GFPORT1_OP_FLAG_READ_ONLY: u16 = 1 << 1;
pub const GFPORT1_OP_FLAG_DETERMINISTIC_REPLAY: u16 = 1 << 2;
pub const GFPORT1_OP_FLAG_RESERVED_ZERO_MASK: u16 = 0xFFF8;

/// Frozen 96-byte `S1` `GFPORT1` port invocation descriptor.
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gfport1 {
    pub magic: [u8; 4],
    pub version: u16,
    pub op_flags: u16,
    pub port_id: u32,
    pub op_id: u32,
    pub req_ptr: u64,
    pub req_len: u32,
    pub resp_cap: u32,
    pub resp_ptr: u64,
    pub resp_len: u32,
    pub budget_count: u32,
    pub budget_ptr: u64,
    pub causal_seq: u64,
    pub outcome: Outcome4,
    pub reserved_zero: u64,
}

impl Gfport1 {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; GFPORT1_BYTES] {
        let mut out = [0u8; GFPORT1_BYTES];
        out[0..4].copy_from_slice(&self.magic);
        out[4..6].copy_from_slice(&self.version.to_le_bytes());
        out[6..8].copy_from_slice(&self.op_flags.to_le_bytes());
        out[8..12].copy_from_slice(&self.port_id.to_le_bytes());
        out[12..16].copy_from_slice(&self.op_id.to_le_bytes());
        out[16..24].copy_from_slice(&self.req_ptr.to_le_bytes());
        out[24..28].copy_from_slice(&self.req_len.to_le_bytes());
        out[28..32].copy_from_slice(&self.resp_cap.to_le_bytes());
        out[32..40].copy_from_slice(&self.resp_ptr.to_le_bytes());
        out[40..44].copy_from_slice(&self.resp_len.to_le_bytes());
        out[44..48].copy_from_slice(&self.budget_count.to_le_bytes());
        out[48..56].copy_from_slice(&self.budget_ptr.to_le_bytes());
        out[56..64].copy_from_slice(&self.causal_seq.to_le_bytes());
        out[64..88].copy_from_slice(&self.outcome.to_le_bytes());
        out[88..96].copy_from_slice(&self.reserved_zero.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, GFPORT1_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<4>()?;
        if magic != GFPORT1_MAGIC {
            return Err(WireError::BadMagic);
        }
        let version = c.read_u16_le()?;
        if version != GFPORT1_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: GFPORT1_VERSION,
                actual: version,
            });
        }
        let op_flags = c.read_u16_le()?;
        if (op_flags & GFPORT1_OP_FLAG_RESERVED_ZERO_MASK) != 0 {
            return Err(WireError::InvalidFlags {
                mask: u32::from(GFPORT1_OP_FLAG_RESERVED_ZERO_MASK),
                actual: u32::from(op_flags),
            });
        }
        let port_id = c.read_u32_le()?;
        let op_id = c.read_u32_le()?;
        let req_ptr = c.read_u64_le()?;
        let req_len = c.read_u32_le()?;
        let resp_cap = c.read_u32_le()?;
        let resp_ptr = c.read_u64_le()?;
        let resp_len = c.read_u32_le()?;
        let budget_count = c.read_u32_le()?;
        let budget_ptr = c.read_u64_le()?;
        let causal_seq = c.read_u64_le()?;
        let outcome = Outcome4::decode_from_cursor(&mut c)?;
        let reserved_zero = c.read_u64_le()?;
        if reserved_zero != 0 {
            return Err(WireError::NonZeroReserved {
                field: "GFPORT1.reserved_zero",
            });
        }
        Ok(Self {
            magic,
            version,
            op_flags,
            port_id,
            op_id,
            req_ptr,
            req_len,
            resp_cap,
            resp_ptr,
            resp_len,
            budget_count,
            budget_ptr,
            causal_seq,
            outcome,
            reserved_zero,
        })
    }
}

// ===========================================================================
// 12. S2 Seam: BudgetEntryV1 (24B, align 8)
// ===========================================================================

pub const BUDGET_ENTRY_V1_BYTES: usize = 24;
pub const BUDGET_FLAG_HARD_LIMIT: u16 = 1 << 0;
pub const BUDGET_FLAG_MONOTONIC_STRICT: u16 = 1 << 1;
pub const BUDGET_FLAG_EXT_CUSTOM: u16 = 1 << 2;
pub const BUDGET_FLAG_SOFT_TELEMETRY_ONLY: u16 = 1 << 3;
pub const BUDGET_FLAG_RESERVED_ZERO_MASK: u16 = 0xFFF0;

/// Frozen `BudgetEntryV1_resource_kind` (`0x0001..=0x0008` core, `0x8000..=0xFFFF` custom).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum BudgetResourceKind {
    CpuFuel,
    HeapBytes,
    IoOps,
    IoBytes,
    LogicalTimeNs,
    ProofSteps,
    SpawnTasks,
    GftrecBytes,
    ExtensionCustom(u16),
}

impl BudgetResourceKind {
    #[must_use]
    pub const fn to_u16(self) -> u16 {
        match self {
            Self::CpuFuel => 0x0001,
            Self::HeapBytes => 0x0002,
            Self::IoOps => 0x0003,
            Self::IoBytes => 0x0004,
            Self::LogicalTimeNs => 0x0005,
            Self::ProofSteps => 0x0006,
            Self::SpawnTasks => 0x0007,
            Self::GftrecBytes => 0x0008,
            Self::ExtensionCustom(v) => v,
        }
    }

    pub const fn from_u16(v: u16) -> Result<Self, WireError> {
        match v {
            0x0001 => Ok(Self::CpuFuel),
            0x0002 => Ok(Self::HeapBytes),
            0x0003 => Ok(Self::IoOps),
            0x0004 => Ok(Self::IoBytes),
            0x0005 => Ok(Self::LogicalTimeNs),
            0x0006 => Ok(Self::ProofSteps),
            0x0007 => Ok(Self::SpawnTasks),
            0x0008 => Ok(Self::GftrecBytes),
            0x8000..=0xFFFF => Ok(Self::ExtensionCustom(v)),
            _ => Err(WireError::InvalidEnum {
                field: "BudgetEntryV1.resource_kind",
                value: v as u32,
            }),
        }
    }
}

/// Frozen 24-byte `S2` `BudgetEntryV1` resource accounting entry.
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct BudgetEntryV1 {
    pub resource_kind: u16,
    pub flags: u16,
    pub pad0: u32,
    pub limit: u64,
    pub consumed: u64,
}

impl BudgetEntryV1 {
    #[must_use]
    pub const fn new(kind: BudgetResourceKind, flags: u16, limit: u64, consumed: u64) -> Self {
        Self {
            resource_kind: kind.to_u16(),
            flags,
            pad0: 0,
            limit,
            consumed,
        }
    }

    /// Validates post-call tamper-resistance per spec §5 (`S2`):
    /// `resource_kind`/`flags`/`limit` unchanged, `pad0 == 0`, and `before <= after <= limit`.
    pub const fn validate_post_call(&self, after: &Self) -> Result<(), WireError> {
        if after.pad0 != 0 {
            return Err(WireError::NonZeroReserved {
                field: "BudgetEntryV1.pad0",
            });
        }
        if after.resource_kind != self.resource_kind
            || after.flags != self.flags
            || after.limit != self.limit
        {
            return Err(WireError::InvariantViolation(
                "BudgetEntryV1 immutable fields modified across S2 seam",
            ));
        }
        if after.consumed < self.consumed || after.consumed > after.limit {
            return Err(WireError::InvariantViolation(
                "BudgetEntryV1 consumed must satisfy consumed_before <= consumed_after <= limit",
            ));
        }
        Ok(())
    }

    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; BUDGET_ENTRY_V1_BYTES] {
        let mut out = [0u8; BUDGET_ENTRY_V1_BYTES];
        out[0..2].copy_from_slice(&self.resource_kind.to_le_bytes());
        out[2..4].copy_from_slice(&self.flags.to_le_bytes());
        out[4..8].copy_from_slice(&self.pad0.to_le_bytes());
        out[8..16].copy_from_slice(&self.limit.to_le_bytes());
        out[16..24].copy_from_slice(&self.consumed.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, BUDGET_ENTRY_V1_BYTES)?;
        let mut c = Cursor::new(input);
        let resource_kind = c.read_u16_le()?;
        let _ = BudgetResourceKind::from_u16(resource_kind)?;
        let flags = c.read_u16_le()?;
        if (flags & BUDGET_FLAG_RESERVED_ZERO_MASK) != 0 {
            return Err(WireError::InvalidFlags {
                mask: u32::from(BUDGET_FLAG_RESERVED_ZERO_MASK),
                actual: u32::from(flags),
            });
        }
        let pad0 = c.read_u32_le()?;
        if pad0 != 0 {
            return Err(WireError::NonZeroReserved {
                field: "BudgetEntryV1.pad0",
            });
        }
        let limit = c.read_u64_le()?;
        let consumed = c.read_u64_le()?;
        Ok(Self {
            resource_kind,
            flags,
            pad0,
            limit,
            consumed,
        })
    }
}

// ===========================================================================
// 13. S4 Seam: UpqSliceRef (16B) & UpqViewV1 (208B, align 8)
// ===========================================================================

pub const UPQ_SLICE_REF_BYTES: usize = 16;
pub const UPQ_VIEW_V1_MAGIC: [u8; 4] = *b"UPQV";
pub const UPQ_VIEW_V1_VERSION: u16 = 1;
pub const UPQ_VIEW_V1_BYTES: usize = 208;

/// Frozen 16-byte read-only slice reference inside [`UpqViewV1`].
#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Default)]
pub struct UpqSliceRef {
    pub ptr: u64,
    pub len: u32,
    pub elem_stride: u32,
}

impl UpqSliceRef {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; UPQ_SLICE_REF_BYTES] {
        let mut out = [0u8; UPQ_SLICE_REF_BYTES];
        out[0..8].copy_from_slice(&self.ptr.to_le_bytes());
        out[8..12].copy_from_slice(&self.len.to_le_bytes());
        out[12..16].copy_from_slice(&self.elem_stride.to_le_bytes());
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, UPQ_SLICE_REF_BYTES)?;
        let mut c = Cursor::new(input);
        Self::decode_from_cursor(&mut c)
    }

    fn decode_from_cursor(c: &mut Cursor<'_>) -> Result<Self, WireError> {
        Ok(Self {
            ptr: c.read_u64_le()?,
            len: c.read_u32_le()?,
            elem_stride: c.read_u32_le()?,
        })
    }
}

/// Frozen 208-byte `S4` `UpqViewV1` zero-copy cross-DSO read-only UPQ spine view.
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct UpqViewV1 {
    pub magic: [u8; 4],
    pub version: u16,
    pub flags: u16,
    pub struct_size: u32,
    pub reserved_zero: u32,
    pub spine_epoch: u64,
    pub fn_def_id: u64,
    pub nodes: UpqSliceRef,
    pub ext_operands: UpqSliceRef,
    pub block_spans: UpqSliceRef,
    pub types: UpqSliceRef,
    pub quant_weights: UpqSliceRef,
    pub res_cons: UpqSliceRef,
    pub debug_spans: UpqSliceRef,
    pub proof_obls: UpqSliceRef,
    pub unwind_edges: UpqSliceRef,
    pub cov_hooks: UpqSliceRef,
    pub reserved_ext: [u8; 16],
}

impl UpqViewV1 {
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; UPQ_VIEW_V1_BYTES] {
        let mut out = [0u8; UPQ_VIEW_V1_BYTES];
        out[0..4].copy_from_slice(&self.magic);
        out[4..6].copy_from_slice(&self.version.to_le_bytes());
        out[6..8].copy_from_slice(&self.flags.to_le_bytes());
        out[8..12].copy_from_slice(&self.struct_size.to_le_bytes());
        out[12..16].copy_from_slice(&self.reserved_zero.to_le_bytes());
        out[16..24].copy_from_slice(&self.spine_epoch.to_le_bytes());
        out[24..32].copy_from_slice(&self.fn_def_id.to_le_bytes());
        out[32..48].copy_from_slice(&self.nodes.to_le_bytes());
        out[48..64].copy_from_slice(&self.ext_operands.to_le_bytes());
        out[64..80].copy_from_slice(&self.block_spans.to_le_bytes());
        out[80..96].copy_from_slice(&self.types.to_le_bytes());
        out[96..112].copy_from_slice(&self.quant_weights.to_le_bytes());
        out[112..128].copy_from_slice(&self.res_cons.to_le_bytes());
        out[128..144].copy_from_slice(&self.debug_spans.to_le_bytes());
        out[144..160].copy_from_slice(&self.proof_obls.to_le_bytes());
        out[160..176].copy_from_slice(&self.unwind_edges.to_le_bytes());
        out[176..192].copy_from_slice(&self.cov_hooks.to_le_bytes());
        out[192..208].copy_from_slice(&self.reserved_ext);
        out
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_exact_len(input, UPQ_VIEW_V1_BYTES)?;
        let mut c = Cursor::new(input);
        let magic = c.read_array::<4>()?;
        if magic != UPQ_VIEW_V1_MAGIC {
            return Err(WireError::BadMagic);
        }
        let version = c.read_u16_le()?;
        if version != UPQ_VIEW_V1_VERSION {
            return Err(WireError::UnsupportedVersion {
                expected: UPQ_VIEW_V1_VERSION,
                actual: version,
            });
        }
        let flags = c.read_u16_le()?;
        if flags != 0 {
            return Err(WireError::InvalidFlags {
                mask: 0xFFFF,
                actual: u32::from(flags),
            });
        }
        let struct_size = c.read_u32_le()?;
        if struct_size != UPQ_VIEW_V1_BYTES as u32 {
            return Err(WireError::LengthMismatch {
                field: "UpqViewV1.struct_size",
                expected: UPQ_VIEW_V1_BYTES,
                actual: struct_size as usize,
            });
        }
        let reserved_zero = c.read_u32_le()?;
        if reserved_zero != 0 {
            return Err(WireError::NonZeroReserved {
                field: "UpqViewV1.reserved_zero",
            });
        }
        let spine_epoch = c.read_u64_le()?;
        let fn_def_id = c.read_u64_le()?;
        let nodes = UpqSliceRef::decode_from_cursor(&mut c)?;
        let ext_operands = UpqSliceRef::decode_from_cursor(&mut c)?;
        let block_spans = UpqSliceRef::decode_from_cursor(&mut c)?;
        let types = UpqSliceRef::decode_from_cursor(&mut c)?;
        let quant_weights = UpqSliceRef::decode_from_cursor(&mut c)?;
        let res_cons = UpqSliceRef::decode_from_cursor(&mut c)?;
        let debug_spans = UpqSliceRef::decode_from_cursor(&mut c)?;
        let proof_obls = UpqSliceRef::decode_from_cursor(&mut c)?;
        let unwind_edges = UpqSliceRef::decode_from_cursor(&mut c)?;
        let cov_hooks = UpqSliceRef::decode_from_cursor(&mut c)?;
        let reserved_ext = c.read_array::<16>()?;
        if reserved_ext != [0u8; 16] {
            return Err(WireError::NonZeroReserved {
                field: "UpqViewV1.reserved_ext",
            });
        }
        Ok(Self {
            magic,
            version,
            flags,
            struct_size,
            reserved_zero,
            spine_epoch,
            fn_def_id,
            nodes,
            ext_operands,
            block_spans,
            types,
            quant_weights,
            res_cons,
            debug_spans,
            proof_obls,
            unwind_edges,
            cov_hooks,
            reserved_ext,
        })
    }
}

// ===========================================================================
// Compile-Time Layout Proofs Against wire_protocols_v1.json (All 17 Structs)
// ===========================================================================

const _: () = {
    // 1. Outcome4 (24B, align 8)
    assert!(size_of::<Outcome4>() == 24);
    assert!(align_of::<Outcome4>() == 8);
    assert!(offset_of!(Outcome4, tag) == 0);
    assert!(offset_of!(Outcome4, pad0) == 1);
    assert!(offset_of!(Outcome4, code_or_meta) == 8);
    assert!(offset_of!(Outcome4, payload_or_ptr) == 16);

    // 2. GFC3_v1_Raw_header (48B)
    assert!(size_of::<Gfc3RawHeader>() == GFC3_RAW_HEADER_BYTES);
    assert!(offset_of!(Gfc3RawHeader, magic) == 0);
    assert!(offset_of!(Gfc3RawHeader, version) == 8);
    assert!(offset_of!(Gfc3RawHeader, flags) == 10);
    assert!(offset_of!(Gfc3RawHeader, payload_len) == 12);
    assert!(offset_of!(Gfc3RawHeader, target_sha256) == 16);

    // 3. GFUPQ1_header (64B)
    assert!(size_of::<Gfupq1Header>() == GFUPQ1_HEADER_BYTES);
    assert!(offset_of!(Gfupq1Header, magic) == 0);
    assert!(offset_of!(Gfupq1Header, version) == 8);
    assert!(offset_of!(Gfupq1Header, flags) == 10);
    assert!(offset_of!(Gfupq1Header, section_count) == 12);
    assert!(offset_of!(Gfupq1Header, spine_epoch) == 16);
    assert!(offset_of!(Gfupq1Header, fn_def_id) == 24);
    assert!(offset_of!(Gfupq1Header, content_sha256) == 32);

    // 4. GFUPQ1_section_entry (16B)
    assert!(size_of::<Gfupq1SectionEntry>() == GFUPQ1_SECTION_ENTRY_BYTES);
    assert!(offset_of!(Gfupq1SectionEntry, section_kind) == 0);
    assert!(offset_of!(Gfupq1SectionEntry, elem_align) == 2);
    assert!(offset_of!(Gfupq1SectionEntry, elem_count) == 4);
    assert!(offset_of!(Gfupq1SectionEntry, byte_offset) == 8);
    assert!(offset_of!(Gfupq1SectionEntry, byte_len) == 12);

    // 5. GFI2_GUA (256B)
    assert!(size_of::<Gfi2GuaHeader>() == GFI2_GUA_HEADER_BYTES);
    assert!(offset_of!(Gfi2GuaHeader, magic) == 0);
    assert!(offset_of!(Gfi2GuaHeader, format_version) == 8);
    assert!(offset_of!(Gfi2GuaHeader, abi_epoch) == 10);
    assert!(offset_of!(Gfi2GuaHeader, flags) == 12);
    assert!(offset_of!(Gfi2GuaHeader, code_epoch) == 16);
    assert!(offset_of!(Gfi2GuaHeader, export_slot_count) == 24);
    assert!(offset_of!(Gfi2GuaHeader, import_dep_count) == 28);
    assert!(offset_of!(Gfi2GuaHeader, module_id_sha256) == 32);
    assert!(offset_of!(Gfi2GuaHeader, nominal_slot_root_sha256) == 64);
    assert!(offset_of!(Gfi2GuaHeader, abi_layout_root_sha256) == 96);
    assert!(offset_of!(Gfi2GuaHeader, proof_contract_root_sha256) == 128);
    assert!(offset_of!(Gfi2GuaHeader, dep_closure_sha256) == 160);
    assert!(offset_of!(Gfi2GuaHeader, reserved_zero) == 192);
    assert!(offset_of!(Gfi2GuaHeader, export_digest_sha256) == 224);

    // 6. GFI2_slot_entry (144B)
    assert!(size_of::<Gfi2SlotEntry>() == GFI2_SLOT_ENTRY_BYTES);
    assert!(offset_of!(Gfi2SlotEntry, slot_kind) == 0);
    assert!(offset_of!(Gfi2SlotEntry, visibility) == 2);
    assert!(offset_of!(Gfi2SlotEntry, flags) == 4);
    assert!(offset_of!(Gfi2SlotEntry, wire_tag_or_zero) == 8);
    assert!(offset_of!(Gfi2SlotEntry, slot_key_sha256) == 16);
    assert!(offset_of!(Gfi2SlotEntry, nominal_sig_sha256) == 48);
    assert!(offset_of!(Gfi2SlotEntry, abi_layout_sha256) == 80);
    assert!(offset_of!(Gfi2SlotEntry, proof_contract_sha256) == 112);

    // 7. GFI2_import_entry (64B)
    assert!(size_of::<Gfi2ImportEntry>() == GFI2_IMPORT_ENTRY_BYTES);
    assert!(offset_of!(Gfi2ImportEntry, dep_module_id_sha256) == 0);
    assert!(offset_of!(Gfi2ImportEntry, dep_export_digest_sha256) == 32);

    // 8. GFI2_PRIV_header (48B)
    assert!(size_of::<Gfi2PrivHeader>() == GFI2_PRIV_HEADER_BYTES);
    assert!(offset_of!(Gfi2PrivHeader, magic) == 0);
    assert!(offset_of!(Gfi2PrivHeader, priv_slot_count) == 8);
    assert!(offset_of!(Gfi2PrivHeader, reserved_zero) == 12);
    assert!(offset_of!(Gfi2PrivHeader, priv_root_sha256) == 16);

    // 9. VWT_v1 (64B)
    assert!(size_of::<VwtV1>() == VWT_V1_BYTES);
    assert!(offset_of!(VwtV1, abi_version) == 0);
    assert!(offset_of!(VwtV1, cap_flags) == 2);
    assert!(offset_of!(VwtV1, align) == 4);
    assert!(offset_of!(VwtV1, size) == 8);
    assert!(offset_of!(VwtV1, stride) == 16);
    assert!(offset_of!(VwtV1, type_id) == 24);
    assert!(offset_of!(VwtV1, clone_fn) == 32);
    assert!(offset_of!(VwtV1, drop_fn) == 40);
    assert!(offset_of!(VwtV1, move_fn) == 48);
    assert!(offset_of!(VwtV1, zero_pad_fn) == 56);

    // 10. PWT_v1 (48B)
    assert!(size_of::<PwtV1>() == PWT_V1_BYTES);
    assert!(offset_of!(PwtV1, abi_version) == 0);
    assert!(offset_of!(PwtV1, flags) == 2);
    assert!(offset_of!(PwtV1, method_count) == 4);
    assert!(offset_of!(PwtV1, super_pwt_count) == 8);
    assert!(offset_of!(PwtV1, reserved_zero) == 12);
    assert!(offset_of!(PwtV1, trait_id) == 16);
    assert!(offset_of!(PwtV1, vwt_ptr) == 24);
    assert!(offset_of!(PwtV1, methods_ptr) == 32);
    assert!(offset_of!(PwtV1, super_pwts_ptr) == 40);

    // 11. GFTREC01_file_header (32B)
    assert!(size_of::<Gftrec01FileHeader>() == GFTREC01_FILE_HEADER_BYTES);
    assert!(offset_of!(Gftrec01FileHeader, magic) == 0);
    assert!(offset_of!(Gftrec01FileHeader, version) == 8);
    assert!(offset_of!(Gftrec01FileHeader, flags) == 10);
    assert!(offset_of!(Gftrec01FileHeader, reserved_zero) == 12);
    assert!(offset_of!(Gftrec01FileHeader, trace_id) == 16);

    // 12. GFTREC01_frame_header (48B)
    assert!(size_of::<Gftrec01FrameHeader>() == GFTREC01_FRAME_HEADER_BYTES);
    assert!(offset_of!(Gftrec01FrameHeader, seq_no) == 0);
    assert!(offset_of!(Gftrec01FrameHeader, frame_kind) == 8);
    assert!(offset_of!(Gftrec01FrameHeader, flags) == 10);
    assert!(offset_of!(Gftrec01FrameHeader, payload_len) == 12);
    assert!(offset_of!(Gftrec01FrameHeader, causal_frame_m64) == 16);

    // 13. GSP2_header (64B)
    assert!(size_of::<Gsp2Header>() == GSP2_HEADER_BYTES);
    assert!(offset_of!(Gsp2Header, magic) == 0);
    assert!(offset_of!(Gsp2Header, version) == 4);
    assert!(offset_of!(Gsp2Header, flags) == 6);
    assert!(offset_of!(Gsp2Header, epoch_id) == 8);
    assert!(offset_of!(Gsp2Header, fence_token) == 16);
    assert!(offset_of!(Gsp2Header, state_machine_blake3) == 24);
    assert!(offset_of!(Gsp2Header, state_tag) == 56);
    assert!(offset_of!(Gsp2Header, payload_len) == 60);

    // 14. GFPORT1 (96B, align 8)
    assert!(size_of::<Gfport1>() == GFPORT1_BYTES);
    assert!(align_of::<Gfport1>() == 8);
    assert!(offset_of!(Gfport1, magic) == 0);
    assert!(offset_of!(Gfport1, version) == 4);
    assert!(offset_of!(Gfport1, op_flags) == 6);
    assert!(offset_of!(Gfport1, port_id) == 8);
    assert!(offset_of!(Gfport1, op_id) == 12);
    assert!(offset_of!(Gfport1, req_ptr) == 16);
    assert!(offset_of!(Gfport1, req_len) == 24);
    assert!(offset_of!(Gfport1, resp_cap) == 28);
    assert!(offset_of!(Gfport1, resp_ptr) == 32);
    assert!(offset_of!(Gfport1, resp_len) == 40);
    assert!(offset_of!(Gfport1, budget_count) == 44);
    assert!(offset_of!(Gfport1, budget_ptr) == 48);
    assert!(offset_of!(Gfport1, causal_seq) == 56);
    assert!(offset_of!(Gfport1, outcome) == 64);
    assert!(offset_of!(Gfport1, reserved_zero) == 88);

    // 15. BudgetEntryV1 (24B, align 8)
    assert!(size_of::<BudgetEntryV1>() == BUDGET_ENTRY_V1_BYTES);
    assert!(align_of::<BudgetEntryV1>() == 8);
    assert!(offset_of!(BudgetEntryV1, resource_kind) == 0);
    assert!(offset_of!(BudgetEntryV1, flags) == 2);
    assert!(offset_of!(BudgetEntryV1, pad0) == 4);
    assert!(offset_of!(BudgetEntryV1, limit) == 8);
    assert!(offset_of!(BudgetEntryV1, consumed) == 16);

    // 16. UpqSliceRef (16B)
    assert!(size_of::<UpqSliceRef>() == UPQ_SLICE_REF_BYTES);
    assert!(offset_of!(UpqSliceRef, ptr) == 0);
    assert!(offset_of!(UpqSliceRef, len) == 8);
    assert!(offset_of!(UpqSliceRef, elem_stride) == 12);

    // 17. UpqViewV1 (208B, align 8)
    assert!(size_of::<UpqViewV1>() == UPQ_VIEW_V1_BYTES);
    assert!(align_of::<UpqViewV1>() == 8);
    assert!(offset_of!(UpqViewV1, magic) == 0);
    assert!(offset_of!(UpqViewV1, version) == 4);
    assert!(offset_of!(UpqViewV1, flags) == 6);
    assert!(offset_of!(UpqViewV1, struct_size) == 8);
    assert!(offset_of!(UpqViewV1, reserved_zero) == 12);
    assert!(offset_of!(UpqViewV1, spine_epoch) == 16);
    assert!(offset_of!(UpqViewV1, fn_def_id) == 24);
    assert!(offset_of!(UpqViewV1, nodes) == 32);
    assert!(offset_of!(UpqViewV1, ext_operands) == 48);
    assert!(offset_of!(UpqViewV1, block_spans) == 64);
    assert!(offset_of!(UpqViewV1, types) == 80);
    assert!(offset_of!(UpqViewV1, quant_weights) == 96);
    assert!(offset_of!(UpqViewV1, res_cons) == 112);
    assert!(offset_of!(UpqViewV1, debug_spans) == 128);
    assert!(offset_of!(UpqViewV1, proof_obls) == 144);
    assert!(offset_of!(UpqViewV1, unwind_edges) == 160);
    assert!(offset_of!(UpqViewV1, cov_hooks) == 176);
    assert!(offset_of!(UpqViewV1, reserved_ext) == 192);

    // GFTSPAN1_header (16B)
    assert!(size_of::<Gftspan1Header>() == GFTSPAN1_HEADER_BYTES);
};

// ===========================================================================
// Comprehensive Unit Tests (All 17 Wire Protocols + Malformed Rejections)
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome4_fail_closed_and_strict_decode() {
        let ok = Outcome4::ok(0xDEAD_BEEF);
        assert_eq!(Outcome4::from_raw_fail_closed(ok), ok);
        assert_eq!(Outcome4::from_le_bytes_fail_closed(ok.to_le_bytes()), ok);
        assert_eq!(Outcome4::decode_strict(&ok.to_le_bytes()), Ok(ok));

        for bad_tag in 4u8..=10 {
            let malformed = Outcome4 {
                tag: bad_tag,
                pad0: [0u8; 7],
                code_or_meta: 123,
                payload_or_ptr: 456,
            };
            let closed = Outcome4::from_raw_fail_closed(malformed);
            assert_eq!(closed.tag, Outcome4::TAG_HALT);
            assert_eq!(closed.code_or_meta, Outcome4::HALT_CODE_MALFORMED_ABI);
            assert!(matches!(
                Outcome4::decode_strict(&malformed.to_le_bytes()),
                Err(WireError::InvalidEnum { .. })
            ));
        }

        let mut bad_pad = ok.to_le_bytes();
        bad_pad[3] = 0x01;
        assert_eq!(
            Outcome4::from_le_bytes_fail_closed(bad_pad).tag,
            Outcome4::TAG_HALT
        );
        assert!(matches!(
            Outcome4::decode_strict(&bad_pad),
            Err(WireError::NonZeroReserved { .. })
        ));
        assert!(matches!(
            Outcome4::decode_strict(&bad_pad[..23]),
            Err(WireError::Truncated { .. })
        ));
    }

    #[test]
    fn prefix_varint4_boundaries_and_rejections() {
        let cases = [
            (0u32, 1usize),
            (1, 1),
            (0x7F, 1),
            (0x80, 2),
            (0x3FFF, 2),
            (0x4000, 3),
            (0x1F_FFFF, 3),
            (0x20_0000, 4),
            (PREFIX_VARINT4_MAX, 4),
        ];
        for (val, expected_len) in cases {
            let (buf, len) = encode_prefix_varint4(val).expect("in-range value");
            assert_eq!(len, expected_len);
            assert_eq!(decode_prefix_varint4(&buf[..len]), Ok((val, expected_len)));
        }
        assert_eq!(
            encode_prefix_varint4(PREFIX_VARINT4_MAX + 1),
            Err(PrefixVarintError::ValueOutOfRange)
        );
        assert_eq!(decode_prefix_varint4(&[]), Err(PrefixVarintError::UnexpectedEof));
        assert_eq!(
            decode_prefix_varint4(&[0x00]),
            Err(PrefixVarintError::InvalidLowNibbleZero)
        );
        assert_eq!(
            decode_prefix_varint4(&[0x02, 0x00]),
            Err(PrefixVarintError::Overlong)
        );
        assert_eq!(
            decode_prefix_varint4(&[0x04, 0x00, 0x00]),
            Err(PrefixVarintError::Overlong)
        );
        assert_eq!(
            decode_prefix_varint4(&[0x08, 0x00, 0x00, 0x00]),
            Err(PrefixVarintError::Overlong)
        );
    }

    #[test]
    fn gfc3_raw_full_3section_roundtrip_and_rejections() {
        let payload = Gfc3Payload {
            terms: vec![
                Gfc3Term::BoolConst(true),                         // 0
                Gfc3Term::I256Const([0x11; 32]),                   // 1
                Gfc3Term::I64Const(-42),                           // 2
                Gfc3Term::Var { sort: 1, sym_id: 7 },              // 3
                Gfc3Term::Not(0),                                  // 4
                Gfc3Term::Eq(1, 2),                                // 5
                Gfc3Term::Le(2, 3),                                // 6
                Gfc3Term::Add(2, 3),                               // 7
                Gfc3Term::MulConst { coeff_le: [0x02; 32], a: 3 }, // 8
                Gfc3Term::App { fn_id: 9, args: vec![1, 2] },      // 9
                Gfc3Term::AdtCtor { type_id: 1, ctor_tag: 2, fields: vec![0, 3] }, // 10
                Gfc3Term::AdtProj { ctor_tag: 2, field_idx: 1, arg: 10 },          // 11
            ],
            clauses: vec![
                Gfc3Clause { flags: GFC3_CLAUSE_FLAG_IS_PREMISE, lits: vec![0, 9] },
                Gfc3Clause { flags: 0, lits: vec![10, 11] },
            ],
            steps: vec![
                Gfc3Step::RupAdd { lits: vec![0], hints: vec![1, 2] },
                Gfc3Step::EqChain { is_cong: true, target_eq_term: 5, hops: vec![1] },
                Gfc3Step::AdtRule { is_inject: false, lhs_term: 10, rhs_term: 10, field_idx: None },
                Gfc3Step::AdtRule { is_inject: true, lhs_term: 10, rhs_term: 10, field_idx: Some(1) },
                Gfc3Step::FarkasI256 {
                    derive_le: true,
                    pairs: vec![(1, [0x01; 32])],
                    out_le_term: Some(6),
                },
                Gfc3Step::AntiTaut {
                    assigns: vec![
                        Gfc3AntiTautAssign { var_term_id: 3, value: Gfc3AntiTautVal::I64(5) },
                        Gfc3AntiTautAssign { var_term_id: 0, value: Gfc3AntiTautVal::Bool(true) },
                    ],
                },
                Gfc3Step::Del { clause_ids: vec![1] },
                Gfc3Step::ExtCall(ExtCallFrame {
                    ext_slot_id: 3,
                    args: vec![0xCA, 0xFE],
                    out_lits: vec![2],
                }),
                Gfc3Step::ResCons {
                    res_mask_3b: 0b111,
                    in_terms: vec![2],
                    out_terms: vec![3],
                    budget_term: 1,
                    proof_clause_id: 2,
                },
            ],
        };
        let mut cert = Gfc3RawCert {
            header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, [0xAB; 32]),
            payload,
        };
        let encoded = cert.encode().expect("encode gfc3 cert");
        cert.header.payload_len = (encoded.len() - GFC3_RAW_HEADER_BYTES) as u32;
        assert_eq!(Gfc3RawCert::decode(&encoded), Ok(cert.clone()));

        // Malformed header magic & trailing byte
        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'X';
        assert_eq!(Gfc3RawCert::decode(&bad_magic), Err(WireError::BadMagic));
        let mut trailing = encoded.clone();
        trailing.push(0);
        assert!(matches!(
            Gfc3RawCert::decode(&trailing),
            Err(WireError::TrailingBytes { extra: 1 })
        ));

        // DAG cycle / forward reference rejected
        let bad_dag = Gfc3Payload {
            terms: vec![Gfc3Term::Not(0)],
            clauses: vec![],
            steps: vec![],
        };
        assert!(matches!(
            bad_dag.encode(),
            Err(WireError::InvariantViolation(_))
        ));
    }

    #[test]
    fn gfupq1_roundtrip_and_rejections() {
        let mut sections = [Gfupq1SectionEntry::default(); 10];
        for (i, sec) in sections.iter_mut().enumerate() {
            sec.section_kind = i as u16;
            sec.elem_align = if i == 0 { 16 } else { 8 };
            sec.elem_count = 1;
            sec.byte_offset = Gfupq1File::PAYLOAD_BASE_OFFSET as u32;
            sec.byte_len = 16;
        }
        let file = Gfupq1File {
            header: Gfupq1Header::new(7, 42, [0x33; 32]),
            sections,
            payload: vec![0xAA; 16],
        };
        let bytes = file.encode().expect("encode gfupq1");
        assert_eq!(Gfupq1File::decode(&bytes), Ok(file));

        let mut bad_magic = bytes.clone();
        bad_magic[0] = b'Z';
        assert_eq!(Gfupq1File::decode(&bad_magic), Err(WireError::BadMagic));

        let mut bad_ver = bytes.clone();
        bad_ver[8..10].copy_from_slice(&2u16.to_le_bytes());
        assert!(matches!(
            Gfupq1File::decode(&bad_ver),
            Err(WireError::UnsupportedVersion { expected: 1, actual: 2 })
        ));

        let mut bad_align = bytes.clone();
        bad_align[GFUPQ1_HEADER_BYTES + 2..GFUPQ1_HEADER_BYTES + 4]
            .copy_from_slice(&8u16.to_le_bytes());
        assert!(matches!(
            Gfupq1File::decode(&bad_align),
            Err(WireError::InvariantViolation(_))
        ));
    }

    #[test]
    fn gfi2_gua_and_priv_roundtrip_and_rejections() {
        let slot = Gfi2SlotEntry {
            slot_kind: Gfi2SlotKind::Fn as u16,
            visibility: Gfi2Visibility::Public as u16,
            flags: 0,
            wire_tag_or_zero: 99,
            slot_key_sha256: [1; 32],
            nominal_sig_sha256: [2; 32],
            abi_layout_sha256: [3; 32],
            proof_contract_sha256: [4; 32],
        };
        let imp = Gfi2ImportEntry {
            dep_module_id_sha256: [5; 32],
            dep_export_digest_sha256: [6; 32],
        };
        let file = Gfi2GuaFile {
            header: Gfi2GuaHeader {
                magic: GFI2_GUA_MAGIC,
                format_version: GFI2_GUA_VERSION,
                abi_epoch: GFI2_GUA_ABI_EPOCH,
                flags: GFI2_FLAG_HAS_GFABI1_EXPORTS | GFI2_FLAG_HAS_EPOCH_LENS,
                code_epoch: 12,
                export_slot_count: 1,
                import_dep_count: 1,
                module_id_sha256: [7; 32],
                nominal_slot_root_sha256: [8; 32],
                abi_layout_root_sha256: [9; 32],
                proof_contract_root_sha256: [10; 32],
                dep_closure_sha256: [11; 32],
                reserved_zero: [0; 32],
                export_digest_sha256: [12; 32],
            },
            slots: vec![slot],
            imports: vec![imp],
        };
        let bytes = file.encode().expect("encode gfi2");
        assert_eq!(Gfi2GuaFile::decode(&bytes), Ok(file));

        let mut bad_res = bytes.clone();
        bad_res[200] = 1;
        assert!(matches!(
            Gfi2GuaFile::decode(&bad_res),
            Err(WireError::NonZeroReserved { .. })
        ));

        let mut bad_slot_kind = slot.to_le_bytes();
        bad_slot_kind[0..2].copy_from_slice(&99u16.to_le_bytes());
        assert!(matches!(
            Gfi2SlotEntry::decode(&bad_slot_kind),
            Err(WireError::InvalidEnum { .. })
        ));

        let priv_hdr = Gfi2PrivHeader::new(3, [0xEE; 32]);
        let mut priv_bytes = priv_hdr.to_le_bytes();
        assert_eq!(Gfi2PrivHeader::decode(&priv_bytes), Ok(priv_hdr));
        priv_bytes[12] = 1;
        assert!(matches!(
            Gfi2PrivHeader::decode(&priv_bytes),
            Err(WireError::NonZeroReserved { .. })
        ));
    }

    #[test]
    fn vwt_v1_and_pwt_v1_roundtrip_and_rejections() {
        let vwt = VwtV1 {
            abi_version: VWT_V1_ABI_VERSION,
            cap_flags: VWT_CAP_IS_SEND | VWT_CAP_IS_ZST_IMMORTAL,
            align: 1,
            size: 1,
            stride: 1,
            type_id: 0x1234,
            clone_fn: 0x100,
            drop_fn: 0x200,
            move_fn: 0x300,
            zero_pad_fn: 0x400,
        };
        assert!(vwt.validate_cross_abi().is_ok());
        let mut vb = vwt.to_le_bytes();
        assert_eq!(VwtV1::decode(&vb), Ok(vwt));

        let mut linear_vwt = vwt;
        linear_vwt.cap_flags |= VWT_CAP_HAS_LINEAR;
        assert!(linear_vwt.validate_cross_abi().is_err());

        vb[2..4].copy_from_slice(&0x0100u16.to_le_bytes());
        assert!(matches!(
            VwtV1::decode(&vb),
            Err(WireError::InvalidFlags { .. })
        ));

        let pwt = PwtV1 {
            abi_version: PWT_V1_ABI_VERSION,
            flags: 0,
            method_count: 4,
            super_pwt_count: 1,
            reserved_zero: 0,
            trait_id: 0x5678,
            vwt_ptr: 0x1000,
            methods_ptr: 0x2000,
            super_pwts_ptr: 0x3000,
        };
        let mut pb = pwt.to_le_bytes();
        assert_eq!(PwtV1::decode(&pb), Ok(pwt));
        pb[12] = 1;
        assert!(matches!(
            PwtV1::decode(&pb),
            Err(WireError::NonZeroReserved { .. })
        ));
    }

    #[test]
    fn gfcbor1_canonical_zst_sorted_keys_and_dos_guards() {
        // ZST must encode to single byte 0xF6
        let zst_bytes = encode_gfcbor1(&CborValue::Zst).expect("encode zst");
        assert_eq!(zst_bytes, vec![GFCBOR1_ZST_BYTE]);
        assert_eq!(decode_gfcbor1(&zst_bytes), Ok(CborValue::Zst));

        // Map keys sorted canonically regardless of insertion order
        let map = CborValue::Map(vec![
            (CborValue::Unsigned(100), CborValue::Text("hundred".into())),
            (CborValue::Unsigned(1), CborValue::Bool(true)),
            (
                CborValue::Unsigned(2),
                CborValue::Array(vec![
                    CborValue::Zst,
                    CborValue::from_negative_i64(-10).unwrap(),
                    CborValue::Bytes(vec![1, 2, 3]),
                ]),
            ),
        ]);
        let encoded = encode_gfcbor1(&map).expect("encode map");
        let decoded = decode_gfcbor1(&encoded).expect("decode map");
        let expected_sorted = CborValue::Map(vec![
            (CborValue::Unsigned(1), CborValue::Bool(true)),
            (
                CborValue::Unsigned(2),
                CborValue::Array(vec![
                    CborValue::Zst,
                    CborValue::from_negative_i64(-10).unwrap(),
                    CborValue::Bytes(vec![1, 2, 3]),
                ]),
            ),
            (CborValue::Unsigned(100), CborValue::Text("hundred".into())),
        ]);
        assert_eq!(decoded, expected_sorted);

        // Reject unsorted map keys: {2: true, 1: true} = 0xA2 0x02 0xF5 0x01 0xF5
        assert!(matches!(
            decode_gfcbor1(&[0xA2, 0x02, 0xF5, 0x01, 0xF5]),
            Err(WireError::InvalidCbor(_))
        ));
        // Reject duplicate map keys: {1: true, 1: false}
        assert!(matches!(
            decode_gfcbor1(&[0xA2, 0x01, 0xF5, 0x01, 0xF4]),
            Err(WireError::InvalidCbor(_))
        ));
        // Reject overlong integer (0 encoded as 0x18 0x00)
        assert!(matches!(
            decode_gfcbor1(&[0x18, 0x00]),
            Err(WireError::InvalidCbor(_))
        ));
        // Reject indefinite-length array (0x9F 0xFF)
        assert!(matches!(
            decode_gfcbor1(&[0x9F, 0xFF]),
            Err(WireError::InvalidCbor(_))
        ));
        // Reject trailing bytes
        assert!(matches!(
            decode_gfcbor1(&[0xF6, 0x00]),
            Err(WireError::TrailingBytes { extra: 1 })
        ));
        // DoS depth guard (> 64 nested arrays)
        let mut deep = vec![0x81; GFCBOR1_MAX_DEPTH + 1];
        deep.push(0xF6);
        assert!(matches!(
            decode_gfcbor1(&deep),
            Err(WireError::DosLimitExceeded { limit: "GFCBOR1.depth", .. })
        ));
        // DoS allocation guard
        let big_bytes = encode_gfcbor1(&CborValue::Bytes(vec![0u8; 512])).unwrap();
        assert!(matches!(
            decode_gfcbor1_with_limits(&big_bytes, GFCBOR1_MAX_DEPTH, 256),
            Err(WireError::DosLimitExceeded { limit: "GFCBOR1.alloc_bytes", .. })
        ));
    }

    #[test]
    fn gftrec01_roundtrip_and_rejections() {
        let stream = Gftrec01Stream {
            file_header: Gftrec01FileHeader::new(0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210),
            frames: vec![
                Gftrec01Frame {
                    header: Gftrec01FrameHeader {
                        seq_no: 0,
                        frame_kind: Gftrec01FrameKind::SessionStart.to_u16(),
                        flags: 0,
                        payload_len: 1,
                        causal_frame_m64: [0x11; 32],
                    },
                    payload: vec![GFCBOR1_ZST_BYTE],
                },
                Gftrec01Frame {
                    header: Gftrec01FrameHeader {
                        seq_no: 1,
                        frame_kind: Gftrec01FrameKind::ExtensionDiag(0x8001).to_u16(),
                        flags: 0,
                        payload_len: 2,
                        causal_frame_m64: [0x22; 32],
                    },
                    payload: vec![0x01, 0x02],
                },
            ],
            tail_chain_blake3: [0x99; 32],
        };
        let bytes = stream.encode().expect("encode gftrec01");
        assert_eq!(Gftrec01Stream::decode(&bytes), Ok(stream));

        // Bad magic
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert_eq!(Gftrec01Stream::decode(&bad), Err(WireError::BadMagic));

        // Non-monotonic seq_no
        let mut bad_seq = bytes.clone();
        bad_seq[GFTREC01_FILE_HEADER_BYTES..GFTREC01_FILE_HEADER_BYTES + 8]
            .copy_from_slice(&5u64.to_le_bytes());
        assert!(matches!(
            Gftrec01Stream::decode(&bad_seq),
            Err(WireError::InvariantViolation(_))
        ));

        // Reserved core frame_kind 0x000D rejected
        let mut bad_kind = bytes.clone();
        bad_kind[GFTREC01_FILE_HEADER_BYTES + 8..GFTREC01_FILE_HEADER_BYTES + 10]
            .copy_from_slice(&0x000Du16.to_le_bytes());
        assert!(matches!(
            Gftrec01Stream::decode(&bad_kind),
            Err(WireError::InvalidEnum { .. })
        ));
    }

    #[test]
    fn gsp2_roundtrip_and_rejections() {
        let snap = Gsp2Snapshot {
            header: Gsp2Header::new(10, 42, [0x44; 32], 3, 1),
            payload: vec![GFCBOR1_ZST_BYTE],
            mac_blake3: [0x77; 32],
        };
        let bytes = snap.encode().expect("encode gsp2");
        assert_eq!(Gsp2Snapshot::decode(&bytes), Ok(snap));

        let mut bad_ver = bytes.clone();
        bad_ver[4..6].copy_from_slice(&1u16.to_le_bytes());
        assert!(matches!(
            Gsp2Snapshot::decode(&bad_ver),
            Err(WireError::UnsupportedVersion { expected: 2, actual: 1 })
        ));

        let mut trunc = bytes.clone();
        trunc.pop();
        assert!(matches!(
            Gsp2Snapshot::decode(&trunc),
            Err(WireError::Truncated { .. })
        ));
    }

    #[test]
    fn gftspan1_roundtrip_and_rejections() {
        let table = Gftspan1Table {
            spans: vec![
                DebugSpan::new(0, 10).unwrap(),
                DebugSpan::new(10, 42).unwrap(),
            ],
        };
        let bytes = table.encode().expect("encode gftspan1");
        assert_eq!(Gftspan1Table::decode(&bytes), Ok(table));

        // Inverted span rejected
        let mut bad_span = bytes.clone();
        bad_span[16..20].copy_from_slice(&50u32.to_le_bytes());
        bad_span[20..24].copy_from_slice(&10u32.to_le_bytes());
        assert_eq!(
            Gftspan1Table::decode(&bad_span),
            Err(WireError::InvalidSpan { start: 50, end: 10 })
        );
    }

    #[test]
    fn seams_s1_s2_s3_s4_roundtrip_and_rejections() {
        // S1: GFPORT1
        let port = Gfport1 {
            magic: GFPORT1_MAGIC,
            version: GFPORT1_VERSION,
            op_flags: GFPORT1_OP_FLAG_IDEMPOTENT_RETRY | GFPORT1_OP_FLAG_DETERMINISTIC_REPLAY,
            port_id: 7,
            op_id: 3,
            req_ptr: 0x1000,
            req_len: 16,
            resp_cap: 64,
            resp_ptr: 0x2000,
            resp_len: 8,
            budget_count: 2,
            budget_ptr: 0x3000,
            causal_seq: 99,
            outcome: Outcome4::ok(42),
            reserved_zero: 0,
        };
        let mut pbytes = port.to_le_bytes();
        assert_eq!(Gfport1::decode(&pbytes), Ok(port));
        pbytes[6..8].copy_from_slice(&0x0008u16.to_le_bytes());
        assert!(matches!(
            Gfport1::decode(&pbytes),
            Err(WireError::InvalidFlags { .. })
        ));

        // S2: BudgetEntryV1
        let b_before = BudgetEntryV1::new(
            BudgetResourceKind::CpuFuel,
            BUDGET_FLAG_HARD_LIMIT | BUDGET_FLAG_MONOTONIC_STRICT,
            1000,
            100,
        );
        let b_after = BudgetEntryV1::new(
            BudgetResourceKind::CpuFuel,
            BUDGET_FLAG_HARD_LIMIT | BUDGET_FLAG_MONOTONIC_STRICT,
            1000,
            250,
        );
        assert!(b_before.validate_post_call(&b_after).is_ok());
        assert_eq!(BudgetEntryV1::decode(&b_before.to_le_bytes()), Ok(b_before));

        // Non-monotonic decrease rejected
        assert!(b_after.validate_post_call(&b_before).is_err());
        // Over-limit rejected
        let b_over = BudgetEntryV1::new(
            BudgetResourceKind::CpuFuel,
            BUDGET_FLAG_HARD_LIMIT | BUDGET_FLAG_MONOTONIC_STRICT,
            1000,
            1001,
        );
        assert!(b_before.validate_post_call(&b_over).is_err());

        // S3: ExtCallFrame + ext_mask
        let ext = ExtCallFrame {
            ext_slot_id: 15,
            args: vec![1, 2, 3],
            out_lits: vec![4, 5],
        };
        let ext_bytes = ext.encode().expect("encode s3");
        assert_eq!(ExtCallFrame::decode(&ext_bytes), Ok(ext));
        let bad_ext = ExtCallFrame {
            ext_slot_id: 16,
            args: vec![],
            out_lits: vec![],
        };
        assert!(matches!(
            bad_ext.encode(),
            Err(WireError::InvalidEnum { .. })
        ));
        assert!(validate_ext_mask(EXT_MASK_INTERVAL_PADE | EXT_MASK_AARA_LOG).is_ok());
        assert!(validate_ext_mask(0x0010).is_err());

        // S4: UpqViewV1 + UpqSliceRef
        let sref = UpqSliceRef {
            ptr: 0xDEAD_0000,
            len: 64,
            elem_stride: 16,
        };
        assert_eq!(UpqSliceRef::decode(&sref.to_le_bytes()), Ok(sref));
        let view = UpqViewV1 {
            magic: UPQ_VIEW_V1_MAGIC,
            version: UPQ_VIEW_V1_VERSION,
            flags: 0,
            struct_size: UPQ_VIEW_V1_BYTES as u32,
            reserved_zero: 0,
            spine_epoch: 5,
            fn_def_id: 12,
            nodes: sref,
            ext_operands: UpqSliceRef::default(),
            block_spans: UpqSliceRef::default(),
            types: UpqSliceRef::default(),
            quant_weights: UpqSliceRef::default(),
            res_cons: UpqSliceRef::default(),
            debug_spans: UpqSliceRef::default(),
            proof_obls: UpqSliceRef::default(),
            unwind_edges: UpqSliceRef::default(),
            cov_hooks: UpqSliceRef::default(),
            reserved_ext: [0; 16],
        };
        let mut vbytes = view.to_le_bytes();
        assert_eq!(UpqViewV1::decode(&vbytes), Ok(view));
        vbytes[200] = 0xFF;
        assert!(matches!(
            UpqViewV1::decode(&vbytes),
            Err(WireError::NonZeroReserved { .. })
        ));
    }
}
