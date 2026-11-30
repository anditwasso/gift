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
// Common WireError & Zero-Copy WireCursor / WireWriter Helpers
// ===========================================================================

/// Unified fail-closed error returned by all wire protocol encoders and decoders.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum WireError {
    Truncated { expected: usize, actual: usize },
    TrailingBytes { extra: usize },
    BadMagic,
    UnsupportedVersion { expected: u16, actual: u16 },
    NonZeroReserved { field: &'static str },
    InvalidFlags { mask: u32, actual: u32 },
    InvalidEnum { field: &'static str, value: u32 },
    LengthMismatch { field: &'static str, expected: usize, actual: usize },
    DosLimitExceeded { limit: &'static str, max: usize, actual: usize },
    InvalidVarint(PrefixVarintError),
    InvalidCbor(&'static str),
    InvalidUtf8,
    InvalidSpan { start: u32, end: u32 },
    InvariantViolation(&'static str),
}

impl From<PrefixVarintError> for WireError {
    fn from(err: PrefixVarintError) -> Self { Self::InvalidVarint(err) }
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { expected, actual } => write!(f, "truncated wire input: expected {expected} bytes, got {actual}"),
            Self::TrailingBytes { extra } => write!(f, "unexpected {extra} trailing byte(s)"),
            Self::BadMagic => f.write_str("invalid protocol magic header"),
            Self::UnsupportedVersion { expected, actual } => write!(f, "unsupported protocol version {actual} (expected {expected})"),
            Self::NonZeroReserved { field } => write!(f, "non-zero reserved field `{field}`"),
            Self::InvalidFlags { mask, actual } => write!(f, "reserved flag bits set: 0x{actual:x} (reserved mask 0x{mask:x})"),
            Self::InvalidEnum { field, value } => write!(f, "invalid enum value {value} for `{field}`"),
            Self::LengthMismatch { field, expected, actual } => write!(f, "length mismatch for `{field}`: expected {expected}, got {actual}"),
            Self::DosLimitExceeded { limit, max, actual } => write!(f, "DoS limit `{limit}` exceeded: {actual} > {max}"),
            Self::InvalidVarint(e) => write!(f, "invalid PrefixVarint-4: {e:?}"),
            Self::InvalidCbor(msg) => write!(f, "invalid GFCBOR1: {msg}"),
            Self::InvalidUtf8 => f.write_str("invalid UTF-8 sequence"),
            Self::InvalidSpan { start, end } => write!(f, "inverted GFTSPAN1 span: start {start} > end {end}"),
            Self::InvariantViolation(msg) => write!(f, "wire invariant violation: {msg}"),
        }
    }
}

impl std::error::Error for WireError {}

fn check_exact_len(input: &[u8], expected: usize) -> Result<(), WireError> {
    if input.len() < expected { return Err(WireError::Truncated { expected, actual: input.len() }); }
    if input.len() > expected { return Err(WireError::TrailingBytes { extra: input.len() - expected }); }
    Ok(())
}

fn check_min_len(input: &[u8], min_len: usize) -> Result<(), WireError> {
    if input.len() < min_len { Err(WireError::Truncated { expected: min_len, actual: input.len() }) } else { Ok(()) }
}

const fn check_flags(actual: u32, mask: u32) -> Result<(), WireError> {
    if (actual & mask) != 0 { Err(WireError::InvalidFlags { mask, actual }) } else { Ok(()) }
}

const fn check_dos(limit: &'static str, actual: usize, max: usize) -> Result<(), WireError> {
    if actual > max { Err(WireError::DosLimitExceeded { limit, max, actual }) } else { Ok(()) }
}

const fn check_pow2_align(align: u32, msg: &'static str) -> Result<(), WireError> {
    if align == 0 || !align.is_power_of_two() { Err(WireError::InvariantViolation(msg)) } else { Ok(()) }
}

struct WireCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> WireCursor<'a> {
    const fn new(buf: &'a [u8]) -> Self { Self { buf, pos: 0 } }
    fn exact(buf: &'a [u8], expected: usize) -> Result<Self, WireError> {
        check_exact_len(buf, expected)?;
        Ok(Self::new(buf))
    }
    const fn remaining(&self) -> usize { self.buf.len().saturating_sub(self.pos) }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.pos.checked_add(len).ok_or(WireError::Truncated {
            expected: usize::MAX,
            actual: self.remaining(),
        })?;
        if end > self.buf.len() {
            return Err(WireError::Truncated { expected: len, actual: self.remaining() });
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let mut arr = [0u8; N];
        arr.copy_from_slice(self.read_slice(N)?);
        Ok(arr)
    }

    fn read_u8(&mut self) -> Result<u8, WireError> { Ok(self.read_array::<1>()?[0]) }
    fn read_u16_le(&mut self) -> Result<u16, WireError> { Ok(u16::from_le_bytes(self.read_array()?)) }
    fn read_u32_le(&mut self) -> Result<u32, WireError> { Ok(u32::from_le_bytes(self.read_array()?)) }
    fn read_u64_le(&mut self) -> Result<u64, WireError> { Ok(u64::from_le_bytes(self.read_array()?)) }
    fn read_i64_le(&mut self) -> Result<i64, WireError> { Ok(i64::from_le_bytes(self.read_array()?)) }
    fn read_u16_be(&mut self) -> Result<u16, WireError> { Ok(u16::from_be_bytes(self.read_array()?)) }
    fn read_u32_be(&mut self) -> Result<u32, WireError> { Ok(u32::from_be_bytes(self.read_array()?)) }
    fn read_u64_be(&mut self) -> Result<u64, WireError> { Ok(u64::from_be_bytes(self.read_array()?)) }

    fn read_bool_byte(&mut self, field: &'static str) -> Result<bool, WireError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(WireError::InvalidEnum { field, value: u32::from(v) }),
        }
    }

    fn expect_magic<const N: usize>(&mut self, expected: [u8; N]) -> Result<[u8; N], WireError> {
        let magic = self.read_array::<N>()?;
        if magic != expected { Err(WireError::BadMagic) } else { Ok(magic) }
    }

    fn expect_version(&mut self, expected: u16) -> Result<u16, WireError> {
        let actual = self.read_u16_le()?;
        if actual != expected { Err(WireError::UnsupportedVersion { expected, actual }) } else { Ok(actual) }
    }

    fn read_flags_u16(&mut self, mask: u16) -> Result<u16, WireError> {
        let flags = self.read_u16_le()?;
        check_flags(u32::from(flags), u32::from(mask))?;
        Ok(flags)
    }

    fn read_flags_u32(&mut self, mask: u32) -> Result<u32, WireError> {
        let flags = self.read_u32_le()?;
        check_flags(flags, mask)?;
        Ok(flags)
    }

    fn expect_zero_u32(&mut self, field: &'static str) -> Result<u32, WireError> {
        if self.read_u32_le()? != 0 { Err(WireError::NonZeroReserved { field }) } else { Ok(0) }
    }

    fn expect_zero_u64(&mut self, field: &'static str) -> Result<u64, WireError> {
        if self.read_u64_le()? != 0 { Err(WireError::NonZeroReserved { field }) } else { Ok(0) }
    }

    fn expect_zero_array<const N: usize>(&mut self, field: &'static str) -> Result<[u8; N], WireError> {
        let arr = self.read_array::<N>()?;
        if arr != [0u8; N] { Err(WireError::NonZeroReserved { field }) } else { Ok(arr) }
    }

    fn expect_u32_eq(&mut self, expected: u32, field: &'static str) -> Result<u32, WireError> {
        let actual = self.read_u32_le()?;
        if actual != expected {
            Err(WireError::LengthMismatch { field, expected: expected as usize, actual: actual as usize })
        } else {
            Ok(actual)
        }
    }

    fn read_pv4(&mut self) -> Result<u32, WireError> {
        let (val, consumed) = decode_prefix_varint4(&self.buf[self.pos..])?;
        self.pos += consumed;
        Ok(val)
    }

    fn read_pv4_vec(&mut self, cap_hint: usize) -> Result<Vec<u32>, WireError> {
        self.read_pv4_vec_checked(cap_hint, Ok)
    }

    fn read_pv4_vec_checked(
        &mut self,
        cap_hint: usize,
        mut check: impl FnMut(u32) -> Result<u32, WireError>,
    ) -> Result<Vec<u32>, WireError> {
        let count = self.read_pv4()? as usize;
        let mut out = Vec::with_capacity(count.min(cap_hint));
        for _ in 0..count { out.push(check(self.read_pv4()?)?); }
        Ok(out)
    }

    fn expect_eof(&self) -> Result<(), WireError> {
        let extra = self.remaining();
        if extra != 0 { Err(WireError::TrailingBytes { extra }) } else { Ok(()) }
    }
}

struct WireWriter<'a>(&'a mut Vec<u8>);

impl<'a> WireWriter<'a> {
    fn push_u8(&mut self, b: u8) { self.0.push(b); }
    fn push_bytes(&mut self, s: &[u8]) { self.0.extend_from_slice(s); }
    fn push_i64_le(&mut self, v: i64) { self.push_bytes(&v.to_le_bytes()); }
    fn push_pv4(&mut self, val: u32) -> Result<(), WireError> {
        let (buf, len) = encode_prefix_varint4(val)?;
        self.push_bytes(&buf[..len]);
        Ok(())
    }
    fn push_pv4_slice(&mut self, vals: &[u32]) -> Result<(), WireError> {
        self.push_pv4(vals.len() as u32)?;
        for &v in vals { self.push_pv4(v)?; }
        Ok(())
    }
}

trait WireEncode {
    fn write_le(&self, buf: &mut [u8], pos: &mut usize);
}

fn write_at(buf: &mut [u8], pos: &mut usize, src: &[u8]) {
    let end = *pos + src.len();
    buf[*pos..end].copy_from_slice(src);
    *pos = end;
}

impl WireEncode for u16 { fn write_le(&self, b: &mut [u8], p: &mut usize) { write_at(b, p, &self.to_le_bytes()); } }
impl WireEncode for u32 { fn write_le(&self, b: &mut [u8], p: &mut usize) { write_at(b, p, &self.to_le_bytes()); } }
impl WireEncode for u64 { fn write_le(&self, b: &mut [u8], p: &mut usize) { write_at(b, p, &self.to_le_bytes()); } }
impl<const N: usize> WireEncode for [u8; N] { fn write_le(&self, b: &mut [u8], p: &mut usize) { write_at(b, p, self); } }
impl WireEncode for Outcome4 { fn write_le(&self, b: &mut [u8], p: &mut usize) { write_at(b, p, &self.to_le_bytes()); } }
impl WireEncode for UpqSliceRef { fn write_le(&self, b: &mut [u8], p: &mut usize) { write_at(b, p, &self.to_le_bytes()); } }

macro_rules! impl_to_le_bytes {
    ($ty:ty, $size:expr; $($field:ident),+ $(,)?) => {
        impl $ty {
            #[must_use]
            pub fn to_le_bytes(&self) -> [u8; $size] {
                let mut out = [0u8; $size];
                let mut pos = 0;
                $(WireEncode::write_le(&self.$field, &mut out, &mut pos);)+
                debug_assert_eq!(pos, $size);
                out
            }
        }
    };
}

macro_rules! impl_u16_enum {
    ($ty:ty, $field:literal; $($var:ident = $val:expr),+ $(,)?) => {
        impl $ty {
            pub const fn from_u16(v: u16) -> Result<Self, WireError> {
                match v {
                    $($val => Ok(Self::$var),)+
                    _ => Err(WireError::InvalidEnum { field: $field, value: v as u32 }),
                }
            }
        }
    };
}

macro_rules! impl_ext_u16_enum {
    ($ty:ty, $field:literal, $ext:ident; $($var:ident = $val:expr),+ $(,)?) => {
        impl $ty {
            #[must_use]
            pub const fn to_u16(self) -> u16 {
                match self { $(Self::$var => $val,)+ Self::$ext(v) => v }
            }
            pub const fn from_u16(v: u16) -> Result<Self, WireError> {
                match v {
                    $($val => Ok(Self::$var),)+
                    0x8000..=0xFFFF => Ok(Self::$ext(v)),
                    _ => Err(WireError::InvalidEnum { field: $field, value: v as u32 }),
                }
            }
        }
    };
}

// ===========================================================================
// 1. GFABI1 Outcome4 (24B, align 8)
// ===========================================================================

/// Exact size of [`Outcome4`] in bytes (`24`).
pub const OUTCOME4_BYTES: usize = 24;

/// Four-state outcome lattice tag (`OK(0) <= FAIL(1) <= CANCEL(2) <= HALT(3)`).
#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum OutcomeTag { Ok = 0, Fail = 1, Cancel = 2, Halt = 3 }

impl OutcomeTag {
    /// Converts a raw tag byte, failing closed to [`OutcomeTag::Halt`] for `>= 4`.
    #[must_use]
    pub const fn from_u8_fail_closed(tag: u8) -> Self {
        match tag { 0 => Self::Ok, 1 => Self::Fail, 2 => Self::Cancel, _ => Self::Halt }
    }
}

/// Frozen 24-byte `GFABI1` four-state outcome envelope (`ZERO-PAD-INVARIANT`).
#[repr(C, align(8))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Outcome4 {
    pub tag: u8,
    pub pad0: [u8; 7],
    pub code_or_meta: u64,
    pub payload_or_ptr: u64,
}

impl Outcome4 {
    pub const TAG_OK: u8 = 0;
    pub const TAG_FAIL: u8 = 1;
    pub const TAG_CANCEL: u8 = 2;
    pub const TAG_HALT: u8 = 3;
    pub const HALT_CODE_MALFORMED_ABI: u64 = 0xFFFF_0001;

    #[must_use]
    pub const fn ok(payload_or_ptr: u64) -> Self {
        Self { tag: Self::TAG_OK, pad0: [0; 7], code_or_meta: 0, payload_or_ptr }
    }
    #[must_use]
    pub const fn fail(code_or_meta: u64, payload_or_ptr: u64) -> Self {
        Self { tag: Self::TAG_FAIL, pad0: [0; 7], code_or_meta, payload_or_ptr }
    }
    #[must_use]
    pub const fn cancel(code_or_meta: u64) -> Self {
        Self { tag: Self::TAG_CANCEL, pad0: [0; 7], code_or_meta, payload_or_ptr: 0 }
    }
    #[must_use]
    pub const fn halt(code_or_meta: u64) -> Self {
        Self { tag: Self::TAG_HALT, pad0: [0; 7], code_or_meta, payload_or_ptr: 0 }
    }

    #[must_use]
    pub const fn from_raw_fail_closed(raw: Self) -> Self {
        let mut i = 0;
        let mut pad_zero = true;
        while i < 7 {
            if raw.pad0[i] != 0 { pad_zero = false; }
            i += 1;
        }
        if raw.tag < 4 && pad_zero { raw } else { Self::halt(Self::HALT_CODE_MALFORMED_ABI) }
    }

    #[must_use]
    pub const fn outcome_tag(self) -> OutcomeTag {
        OutcomeTag::from_u8_fail_closed(Self::from_raw_fail_closed(self).tag)
    }

    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 24] {
        let (c, p, pad) = (self.code_or_meta.to_le_bytes(), self.payload_or_ptr.to_le_bytes(), self.pad0);
        [
            self.tag, pad[0], pad[1], pad[2], pad[3], pad[4], pad[5], pad[6],
            c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7],
            p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7],
        ]
    }

    #[must_use]
    pub const fn from_le_bytes_fail_closed(b: [u8; 24]) -> Self {
        Self::from_raw_fail_closed(Self {
            tag: b[0],
            pad0: [b[1], b[2], b[3], b[4], b[5], b[6], b[7]],
            code_or_meta: u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]),
            payload_or_ptr: u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]),
        })
    }

    pub fn decode_strict(input: &[u8]) -> Result<Self, WireError> {
        Self::decode_from_cursor(&mut WireCursor::exact(input, OUTCOME4_BYTES)?)
    }

    fn decode_from_cursor(c: &mut WireCursor<'_>) -> Result<Self, WireError> {
        let tag = c.read_u8()?;
        if tag >= 4 { return Err(WireError::InvalidEnum { field: "Outcome4.tag", value: u32::from(tag) }); }
        Ok(Self {
            tag,
            pad0: c.expect_zero_array::<7>("Outcome4.pad0")?,
            code_or_meta: c.read_u64_le()?,
            payload_or_ptr: c.read_u64_le()?,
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
pub enum PrefixVarintError { ValueOutOfRange, UnexpectedEof, InvalidLowNibbleZero, Overlong }

/// Encodes a `u32` (`<= 0x0FFF_FFFF`) into 1..=4 bytes using `PrefixVarint-4`.
pub const fn encode_prefix_varint4(val: u32) -> Result<([u8; 4], usize), PrefixVarintError> {
    if val <= 0x7F {
        Ok(([((val << 1) | 0b0001) as u8, 0, 0, 0], 1))
    } else if val <= 0x3FFF {
        let b = (((val << 2) | 0b0010) as u16).to_le_bytes();
        Ok(([b[0], b[1], 0, 0], 2))
    } else if val <= 0x1F_FFFF {
        let b = ((val << 3) | 0b0100).to_le_bytes();
        Ok(([b[0], b[1], b[2], 0], 3))
    } else if val <= PREFIX_VARINT4_MAX {
        Ok((((val << 4) | 0b1000).to_le_bytes(), 4))
    } else {
        Err(PrefixVarintError::ValueOutOfRange)
    }
}

/// Decodes a canonical `PrefixVarint-4` from the start of `input`, returning `(value, bytes_consumed)`.
pub const fn decode_prefix_varint4(input: &[u8]) -> Result<(u32, usize), PrefixVarintError> {
    if input.is_empty() { return Err(PrefixVarintError::UnexpectedEof); }
    let b0 = input[0];
    if (b0 & 0x0F) == 0 { return Err(PrefixVarintError::InvalidLowNibbleZero); }
    let len = (b0.trailing_zeros() as usize) + 1;
    if input.len() < len { return Err(PrefixVarintError::UnexpectedEof); }
    let raw = match len {
        1 => b0 as u32,
        2 => u16::from_le_bytes([b0, input[1]]) as u32,
        3 => u32::from_le_bytes([b0, input[1], input[2], 0]),
        4 => u32::from_le_bytes([b0, input[1], input[2], input[3]]),
        _ => return Err(PrefixVarintError::InvalidLowNibbleZero),
    };
    let val = raw >> len;
    let min_val = match len { 1 => 0, 2 => 0x80, 3 => 0x4000, 4 => 0x20_0000, _ => u32::MAX };
    if val < min_val { return Err(PrefixVarintError::Overlong); }
    Ok((val, len))
}

// ===========================================================================
// 3. GFC3-v1 Raw (48B Header + 3-Section DAG / Clauses / 8-Opcode Stream)
// ===========================================================================

pub const GFC3_RAW_MAGIC: [u8; 8] = *b"GFC3RAW\0";
pub const GFC3_RAW_VERSION: u16 = 1;
pub const GFC3_RAW_HEADER_BYTES: usize = 48;
pub const GFC3_RAW_MAX_PAYLOAD_LEN: u32 = 67_108_864;
pub const GFC3_FLAG_REQ_ANTI_TAUT: u16 = 0x0001;
pub const GFC3_FLAG_RESERVED_ZERO_MASK: u16 = 0xFFFE;
pub const GFC3_QUOTA_MULTIPLIER: u64 = 16;
pub const GFC3_DST_CERT: &[u8; 8] = b"GFC3-v1\0";
pub const GFC3_DST_VC: &[u8; 8] = b"GFC3-VC\0";
pub const GFC3_MAX_TERMS: usize = 262_144;
pub const GFC3_MAX_CLAUSES: usize = 131_072;
pub const GFC3_MAX_STEPS: usize = 524_288;
pub const GFC3_CLAUSE_FLAG_IS_PREMISE: u8 = 0x01;
pub const GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK: u8 = 0xFE;

// S3 EXT_CALL seam constants
pub const GFC3_OP_EXT_CALL: u8 = 0b110;
pub const EXT_CALL_MAX_SLOT_ID: u8 = 15;
pub const EXT_MASK_INTERVAL_PADE: u16 = 1 << 0;
pub const EXT_MASK_POLYCONE_SOS: u16 = 1 << 1;
pub const EXT_MASK_LYAPUNOV_CBF: u16 = 1 << 2;
pub const EXT_MASK_AARA_LOG: u16 = 1 << 3;
pub const EXT_MASK_RESERVED_ZERO_MASK: u16 = 0xFFF0;

/// Validates an `S3` `invoked_ext_mask` against `ext_mask_bits::reserved_zero_mask`.
pub const fn validate_ext_mask(mask: u16) -> Result<(), WireError> {
    check_flags(mask as u32, EXT_MASK_RESERVED_ZERO_MASK as u32)
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3HeaderError { BadMagic, UnsupportedVersion, NonZeroReservedFlags, EmptyPayload, PayloadTooLarge }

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
    #[must_use]
    pub const fn new(flags: u16, payload_len: u32, target_sha256: [u8; 32]) -> Self {
        Self { magic: GFC3_RAW_MAGIC, version: GFC3_RAW_VERSION, flags, payload_len, target_sha256 }
    }

    pub const fn validate(&self) -> Result<(), Gfc3HeaderError> {
        let mut i = 0;
        while i < 8 {
            if self.magic[i] != GFC3_RAW_MAGIC[i] { return Err(Gfc3HeaderError::BadMagic); }
            i += 1;
        }
        if self.version != GFC3_RAW_VERSION { return Err(Gfc3HeaderError::UnsupportedVersion); }
        if (self.flags & GFC3_FLAG_RESERVED_ZERO_MASK) != 0 { return Err(Gfc3HeaderError::NonZeroReservedFlags); }
        if self.payload_len == 0 { return Err(Gfc3HeaderError::EmptyPayload); }
        if self.payload_len > GFC3_RAW_MAX_PAYLOAD_LEN { return Err(Gfc3HeaderError::PayloadTooLarge); }
        Ok(())
    }

    #[must_use]
    pub const fn requires_anti_taut(&self) -> bool { (self.flags & GFC3_FLAG_REQ_ANTI_TAUT) != 0 }

    #[must_use]
    pub const fn step_quota(&self) -> u64 {
        GFC3_QUOTA_MULTIPLIER * (GFC3_RAW_HEADER_BYTES as u64 + self.payload_len as u64)
    }

    #[must_use]
    pub const fn to_le_bytes(&self) -> [u8; GFC3_RAW_HEADER_BYTES] {
        let mut out = [0u8; GFC3_RAW_HEADER_BYTES];
        let (v, fl, pl) = (self.version.to_le_bytes(), self.flags.to_le_bytes(), self.payload_len.to_le_bytes());
        let mut i = 0;
        while i < 8 { out[i] = self.magic[i]; i += 1; }
        (out[8], out[9], out[10], out[11]) = (v[0], v[1], fl[0], fl[1]);
        (out[12], out[13], out[14], out[15]) = (pl[0], pl[1], pl[2], pl[3]);
        let mut j = 0;
        while j < 32 { out[16 + j] = self.target_sha256[j]; j += 1; }
        out
    }

    #[must_use]
    pub const fn from_le_bytes(b: &[u8; GFC3_RAW_HEADER_BYTES]) -> Self {
        let mut target_sha256 = [0u8; 32];
        let mut j = 0;
        while j < 32 { target_sha256[j] = b[16 + j]; j += 1; }
        Self {
            magic: [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]],
            version: u16::from_le_bytes([b[8], b[9]]),
            flags: u16::from_le_bytes([b[10], b[11]]),
            payload_len: u32::from_le_bytes([b[12], b[13], b[14], b[15]]),
            target_sha256,
        }
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let arr = WireCursor::exact(input, GFC3_RAW_HEADER_BYTES)?.read_array::<GFC3_RAW_HEADER_BYTES>()?;
        let hdr = Self::from_le_bytes(&arr);
        match hdr.validate() {
            Ok(()) => Ok(hdr),
            Err(Gfc3HeaderError::BadMagic) => Err(WireError::BadMagic),
            Err(Gfc3HeaderError::UnsupportedVersion) => Err(WireError::UnsupportedVersion {
                expected: GFC3_RAW_VERSION, actual: hdr.version,
            }),
            Err(Gfc3HeaderError::NonZeroReservedFlags) => Err(WireError::InvalidFlags {
                mask: u32::from(GFC3_FLAG_RESERVED_ZERO_MASK), actual: u32::from(hdr.flags),
            }),
            Err(Gfc3HeaderError::EmptyPayload) => Err(WireError::InvariantViolation("GFC3 payload_len must be > 0")),
            Err(Gfc3HeaderError::PayloadTooLarge) => Err(WireError::DosLimitExceeded {
                limit: "GFC3.payload_len", max: GFC3_RAW_MAX_PAYLOAD_LEN as usize, actual: hdr.payload_len as usize,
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
    Var { sort: u8, sym_id: u32 },
    Not(u32),
    Eq(u32, u32),
    Le(u32, u32),
    Add(u32, u32),
    MulConst { coeff_le: [u8; 32], a: u32 },
    App { fn_id: u32, args: Vec<u32> },
    AdtCtor { type_id: u32, ctor_tag: u32, fields: Vec<u32> },
    AdtProj { ctor_tag: u32, field_idx: u32, arg: u32 },
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3Clause { pub flags: u8, pub lits: Vec<u32> }

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3AntiTautVal { Bool(bool), I256([u8; 32]), I64(i64), AdtCtorTag(u32) }

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3AntiTautAssign { pub var_term_id: u32, pub value: Gfc3AntiTautVal }

/// `S3` Extension Checker Call frame (`GFC3-v1 Raw` opcode `0b110`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct ExtCallFrame { pub ext_slot_id: u8, pub args: Vec<u8>, pub out_lits: Vec<u32> }

impl ExtCallFrame {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut out = Vec::new();
        self.encode_into(&mut out)?;
        Ok(out)
    }

    pub fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), WireError> {
        if self.ext_slot_id > EXT_CALL_MAX_SLOT_ID {
            return Err(WireError::InvalidEnum { field: "ExtCallFrame.ext_slot_id", value: u32::from(self.ext_slot_id) });
        }
        let mut w = WireWriter(out);
        w.push_u8((GFC3_OP_EXT_CALL << 5) | self.ext_slot_id);
        w.push_pv4(self.args.len() as u32)?;
        w.push_bytes(&self.args);
        w.push_pv4_slice(&self.out_lits)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::new(input);
        let tag = c.read_u8()?;
        let (op, sub5) = (tag >> 5, tag & 0x1F);
        if op != GFC3_OP_EXT_CALL {
            return Err(WireError::InvalidEnum { field: "ExtCallFrame.opcode", value: u32::from(op) });
        }
        let frame = Self::decode_body(&mut c, sub5)?;
        c.expect_eof()?;
        Ok(frame)
    }

    fn decode_body(c: &mut WireCursor<'_>, sub5: u8) -> Result<Self, WireError> {
        if sub5 > EXT_CALL_MAX_SLOT_ID {
            return Err(WireError::InvalidEnum { field: "ExtCallFrame.ext_slot_id", value: u32::from(sub5) });
        }
        let arg_len = c.read_pv4()? as usize;
        Ok(Self { ext_slot_id: sub5, args: c.read_slice(arg_len)?.to_vec(), out_lits: c.read_pv4_vec(1024)? })
    }
}

/// All 8 frozen `GFC3-v1 Raw` Section 3 proof step opcodes (`0b000..=0b111`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3Step {
    RupAdd { lits: Vec<u32>, hints: Vec<u32> },
    EqChain { is_cong: bool, target_eq_term: u32, hops: Vec<u32> },
    AdtRule { is_inject: bool, lhs_term: u32, rhs_term: u32, field_idx: Option<u32> },
    FarkasI256 { derive_le: bool, pairs: Vec<(u32, [u8; 32])>, out_le_term: Option<u32> },
    AntiTaut { assigns: Vec<Gfc3AntiTautAssign> },
    Del { clause_ids: Vec<u32> },
    ExtCall(ExtCallFrame),
    ResCons { res_mask_3b: u8, in_terms: Vec<u32>, out_terms: Vec<u32>, budget_term: u32, proof_clause_id: u32 },
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3Payload { pub terms: Vec<Gfc3Term>, pub clauses: Vec<Gfc3Clause>, pub steps: Vec<Gfc3Step> }

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3RawCert { pub header: Gfc3RawHeader, pub payload: Gfc3Payload }

const fn check_dag_child(child: u32, node_id: usize) -> Result<u32, WireError> {
    if (child as usize) >= node_id {
        Err(WireError::InvariantViolation("GFC3 term DAG child_id must be < node_id"))
    } else {
        Ok(child)
    }
}

fn push_opt_pv4(
    w: &mut WireWriter<'_>,
    flag: bool,
    opt: Option<u32>,
    req_msg: &'static str,
    forbid_msg: &'static str,
) -> Result<(), WireError> {
    match (flag, opt) {
        (true, Some(v)) => w.push_pv4(v),
        (true, None) => Err(WireError::InvariantViolation(req_msg)),
        (false, Some(_)) => Err(WireError::InvariantViolation(forbid_msg)),
        (false, None) => Ok(()),
    }
}

impl Gfc3Payload {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        check_dos("GFC3.term_count", self.terms.len(), GFC3_MAX_TERMS)?;
        check_dos("GFC3.input_clause_count", self.clauses.len(), GFC3_MAX_CLAUSES)?;
        check_dos("GFC3.step_count", self.steps.len(), GFC3_MAX_STEPS)?;

        let mut out = Vec::new();
        let mut w = WireWriter(&mut out);

        // Section 1: Term DAG
        w.push_pv4(self.terms.len() as u32)?;
        for (id, term) in self.terms.iter().enumerate() {
            match term {
                Gfc3Term::BoolConst(v) => { w.push_u8(0x00); w.push_u8(u8::from(*v)); }
                Gfc3Term::I256Const(b) => { w.push_u8(0x01); w.push_bytes(b); }
                Gfc3Term::I64Const(v) => { w.push_u8(0x02); w.push_i64_le(*v); }
                Gfc3Term::Var { sort, sym_id } => {
                    if *sort > 2 {
                        return Err(WireError::InvalidEnum { field: "Gfc3Term.Var.sort", value: u32::from(*sort) });
                    }
                    w.push_u8(0x03); w.push_u8(*sort); w.push_pv4(*sym_id)?;
                }
                Gfc3Term::Not(a) => { check_dag_child(*a, id)?; w.push_u8(0x04); w.push_pv4(*a)?; }
                Gfc3Term::Eq(a, b) | Gfc3Term::Le(a, b) | Gfc3Term::Add(a, b) => {
                    check_dag_child(*a, id)?; check_dag_child(*b, id)?;
                    let tag = match term { Gfc3Term::Eq(..) => 0x05, Gfc3Term::Le(..) => 0x06, _ => 0x07 };
                    w.push_u8(tag); w.push_pv4(*a)?; w.push_pv4(*b)?;
                }
                Gfc3Term::MulConst { coeff_le, a } => {
                    check_dag_child(*a, id)?; w.push_u8(0x08); w.push_bytes(coeff_le); w.push_pv4(*a)?;
                }
                Gfc3Term::App { fn_id, args } => {
                    for &a in args { check_dag_child(a, id)?; }
                    w.push_u8(0x09); w.push_pv4(*fn_id)?; w.push_pv4_slice(args)?;
                }
                Gfc3Term::AdtCtor { type_id, ctor_tag, fields } => {
                    for &f in fields { check_dag_child(f, id)?; }
                    w.push_u8(0x0A); w.push_pv4(*type_id)?; w.push_pv4(*ctor_tag)?; w.push_pv4_slice(fields)?;
                }
                Gfc3Term::AdtProj { ctor_tag, field_idx, arg } => {
                    check_dag_child(*arg, id)?;
                    w.push_u8(0x0B); w.push_pv4(*ctor_tag)?; w.push_pv4(*field_idx)?; w.push_pv4(*arg)?;
                }
            }
        }

        // Section 2: Input Clauses
        w.push_pv4(self.clauses.len() as u32)?;
        for clause in &self.clauses {
            check_flags(u32::from(clause.flags), u32::from(GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK))?;
            w.push_u8(clause.flags);
            for &lit in &clause.lits {
                if (lit >> 1) as usize >= self.terms.len() {
                    return Err(WireError::InvariantViolation("GFC3 clause literal references out-of-range term_id"));
                }
            }
            w.push_pv4_slice(&clause.lits)?;
        }

        // Section 3: 8-Opcode Proof Steps
        for step in &self.steps {
            match step {
                Gfc3Step::RupAdd { lits, hints } => {
                    w.push_u8(0b000 << 5); w.push_pv4_slice(lits)?; w.push_pv4_slice(hints)?;
                }
                Gfc3Step::EqChain { is_cong, target_eq_term, hops } => {
                    w.push_u8((0b001 << 5) | u8::from(*is_cong)); w.push_pv4(*target_eq_term)?; w.push_pv4_slice(hops)?;
                }
                Gfc3Step::AdtRule { is_inject, lhs_term, rhs_term, field_idx } => {
                    w.push_u8((0b010 << 5) | u8::from(*is_inject));
                    w.push_pv4(*lhs_term)?; w.push_pv4(*rhs_term)?;
                    push_opt_pv4(&mut w, *is_inject, *field_idx,
                        "ADT_RULE INJECT requires field_idx", "ADT_RULE DISJOINT forbids field_idx")?;
                }
                Gfc3Step::FarkasI256 { derive_le, pairs, out_le_term } => {
                    w.push_u8((0b011 << 5) | u8::from(*derive_le));
                    w.push_pv4(pairs.len() as u32)?;
                    for (cid, coeff) in pairs { w.push_pv4(*cid)?; w.push_bytes(coeff); }
                    push_opt_pv4(&mut w, *derive_le, *out_le_term,
                        "FARKAS_I256 DERIVE_LE requires out_le_term", "FARKAS_I256 DERIVE_EMPTY forbids out_le_term")?;
                }
                Gfc3Step::AntiTaut { assigns } => {
                    w.push_u8(0b100 << 5);
                    w.push_pv4(assigns.len() as u32)?;
                    for a in assigns {
                        w.push_pv4(a.var_term_id)?;
                        match &a.value {
                            Gfc3AntiTautVal::Bool(b) => { w.push_u8(0); w.push_u8(u8::from(*b)); }
                            Gfc3AntiTautVal::I256(b) => { w.push_u8(1); w.push_bytes(b); }
                            Gfc3AntiTautVal::I64(v) => { w.push_u8(2); w.push_i64_le(*v); }
                            Gfc3AntiTautVal::AdtCtorTag(t) => { w.push_u8(3); w.push_pv4(*t)?; }
                        }
                    }
                }
                Gfc3Step::Del { clause_ids } => { w.push_u8(0b101 << 5); w.push_pv4_slice(clause_ids)?; }
                Gfc3Step::ExtCall(frame) => frame.encode_into(w.0)?,
                Gfc3Step::ResCons { res_mask_3b, in_terms, out_terms, budget_term, proof_clause_id } => {
                    if *res_mask_3b == 0 || (*res_mask_3b & !0x07) != 0 {
                        return Err(WireError::InvalidFlags { mask: 0xF8, actual: u32::from(*res_mask_3b) });
                    }
                    w.push_u8((0b111 << 5) | *res_mask_3b);
                    w.push_pv4_slice(in_terms)?; w.push_pv4_slice(out_terms)?;
                    w.push_pv4(*budget_term)?; w.push_pv4(*proof_clause_id)?;
                }
            }
        }
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_dos("GFC3.payload_len", input.len(), GFC3_RAW_MAX_PAYLOAD_LEN as usize)?;
        let mut c = WireCursor::new(input);

        // Section 1: Term DAG
        let term_count = c.read_pv4()? as usize;
        check_dos("GFC3.term_count", term_count, GFC3_MAX_TERMS)?;
        let mut terms = Vec::with_capacity(term_count.min(4096));
        for id in 0..term_count {
            let child = |c: &mut WireCursor<'_>| check_dag_child(c.read_pv4()?, id);
            let term = match c.read_u8()? {
                0x00 => Gfc3Term::BoolConst(c.read_bool_byte("Gfc3Term.BoolConst")?),
                0x01 => Gfc3Term::I256Const(c.read_array::<32>()?),
                0x02 => Gfc3Term::I64Const(c.read_i64_le()?),
                0x03 => {
                    let sort = c.read_u8()?;
                    if sort > 2 {
                        return Err(WireError::InvalidEnum { field: "Gfc3Term.Var.sort", value: u32::from(sort) });
                    }
                    Gfc3Term::Var { sort, sym_id: c.read_pv4()? }
                }
                0x04 => Gfc3Term::Not(child(&mut c)?),
                0x05 => Gfc3Term::Eq(child(&mut c)?, child(&mut c)?),
                0x06 => Gfc3Term::Le(child(&mut c)?, child(&mut c)?),
                0x07 => Gfc3Term::Add(child(&mut c)?, child(&mut c)?),
                0x08 => Gfc3Term::MulConst { coeff_le: c.read_array::<32>()?, a: child(&mut c)? },
                0x09 => Gfc3Term::App {
                    fn_id: c.read_pv4()?,
                    args: c.read_pv4_vec_checked(256, |a| check_dag_child(a, id))?,
                },
                0x0A => Gfc3Term::AdtCtor {
                    type_id: c.read_pv4()?,
                    ctor_tag: c.read_pv4()?,
                    fields: c.read_pv4_vec_checked(256, |a| check_dag_child(a, id))?,
                },
                0x0B => Gfc3Term::AdtProj { ctor_tag: c.read_pv4()?, field_idx: c.read_pv4()?, arg: child(&mut c)? },
                other => return Err(WireError::InvalidEnum { field: "Gfc3Term.tag", value: u32::from(other) }),
            };
            terms.push(term);
        }

        // Section 2: Input Clauses
        let clause_count = c.read_pv4()? as usize;
        check_dos("GFC3.input_clause_count", clause_count, GFC3_MAX_CLAUSES)?;
        let mut clauses = Vec::with_capacity(clause_count.min(4096));
        for _ in 0..clause_count {
            let flags = c.read_u8()?;
            check_flags(u32::from(flags), u32::from(GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK))?;
            let lits = c.read_pv4_vec_checked(256, |lit| {
                if (lit >> 1) as usize >= term_count {
                    Err(WireError::InvariantViolation("GFC3 clause literal references out-of-range term_id"))
                } else {
                    Ok(lit)
                }
            })?;
            clauses.push(Gfc3Clause { flags, lits });
        }

        // Section 3: 8-Opcode Proof Steps (consume until exact EOF)
        let mut steps = Vec::new();
        while c.remaining() > 0 {
            check_dos("GFC3.step_count", steps.len() + 1, GFC3_MAX_STEPS)?;
            let tag = c.read_u8()?;
            let (op, sub5) = (tag >> 5, tag & 0x1F);
            let step = match op {
                0b000 => {
                    check_flags(u32::from(sub5), 0x1F)?;
                    Gfc3Step::RupAdd { lits: c.read_pv4_vec(256)?, hints: c.read_pv4_vec(256)? }
                }
                0b001 => {
                    check_flags(u32::from(sub5), 0x1E)?;
                    Gfc3Step::EqChain {
                        is_cong: (sub5 & 1) != 0,
                        target_eq_term: c.read_pv4()?,
                        hops: c.read_pv4_vec(256)?,
                    }
                }
                0b010 => {
                    check_flags(u32::from(sub5), 0x1E)?;
                    let is_inject = (sub5 & 1) != 0;
                    Gfc3Step::AdtRule {
                        is_inject,
                        lhs_term: c.read_pv4()?,
                        rhs_term: c.read_pv4()?,
                        field_idx: if is_inject { Some(c.read_pv4()?) } else { None },
                    }
                }
                0b011 => {
                    check_flags(u32::from(sub5), 0x1E)?;
                    let derive_le = (sub5 & 1) != 0;
                    let pair_count = c.read_pv4()? as usize;
                    let mut pairs = Vec::with_capacity(pair_count.min(256));
                    for _ in 0..pair_count { pairs.push((c.read_pv4()?, c.read_array::<32>()?)); }
                    Gfc3Step::FarkasI256 {
                        derive_le,
                        pairs,
                        out_le_term: if derive_le { Some(c.read_pv4()?) } else { None },
                    }
                }
                0b100 => {
                    check_flags(u32::from(sub5), 0x1F)?;
                    let assign_count = c.read_pv4()? as usize;
                    let mut assigns = Vec::with_capacity(assign_count.min(256));
                    for _ in 0..assign_count {
                        let var_term_id = c.read_pv4()?;
                        let value = match c.read_u8()? {
                            0 => Gfc3AntiTautVal::Bool(c.read_bool_byte("AntiTaut.Bool")?),
                            1 => Gfc3AntiTautVal::I256(c.read_array::<32>()?),
                            2 => Gfc3AntiTautVal::I64(c.read_i64_le()?),
                            3 => Gfc3AntiTautVal::AdtCtorTag(c.read_pv4()?),
                            other => return Err(WireError::InvalidEnum { field: "AntiTaut.val_kind", value: u32::from(other) }),
                        };
                        assigns.push(Gfc3AntiTautAssign { var_term_id, value });
                    }
                    Gfc3Step::AntiTaut { assigns }
                }
                0b101 => { check_flags(u32::from(sub5), 0x1F)?; Gfc3Step::Del { clause_ids: c.read_pv4_vec(256)? } }
                0b110 => Gfc3Step::ExtCall(ExtCallFrame::decode_body(&mut c, sub5)?),
                0b111 => {
                    if (sub5 & 0x18) != 0 || (sub5 & 0x07) == 0 {
                        return Err(WireError::InvalidFlags { mask: 0x18, actual: u32::from(sub5) });
                    }
                    Gfc3Step::ResCons {
                        res_mask_3b: sub5 & 0x07,
                        in_terms: c.read_pv4_vec(256)?,
                        out_terms: c.read_pv4_vec(256)?,
                        budget_term: c.read_pv4()?,
                        proof_clause_id: c.read_pv4()?,
                    }
                }
                _ => unreachable!(),
            };
            steps.push(step);
        }

        Ok(Self { terms, clauses, steps })
    }
}

impl Gfc3RawCert {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let payload_bytes = self.payload.encode()?;
        if payload_bytes.is_empty() {
            return Err(WireError::InvariantViolation("GFC3 payload must be non-empty"));
        }
        check_dos("GFC3.payload_len", payload_bytes.len(), GFC3_RAW_MAX_PAYLOAD_LEN as usize)?;
        let mut hdr = self.header;
        hdr.payload_len = payload_bytes.len() as u32;
        let hdr_bytes = hdr.to_le_bytes();
        Gfc3RawHeader::decode(&hdr_bytes)?;
        let mut out = Vec::with_capacity(GFC3_RAW_HEADER_BYTES + payload_bytes.len());
        out.extend_from_slice(&hdr_bytes);
        out.extend_from_slice(&payload_bytes);
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_min_len(input, GFC3_RAW_HEADER_BYTES)?;
        let header = Gfc3RawHeader::decode(&input[..GFC3_RAW_HEADER_BYTES])?;
        check_exact_len(input, GFC3_RAW_HEADER_BYTES + header.payload_len as usize)?;
        Ok(Self { header, payload: Gfc3Payload::decode(&input[GFC3_RAW_HEADER_BYTES..])? })
    }
}

// ===========================================================================
// 4. GFUPQ1 (64B Header + 10 x 16B Section Directory)
// ===========================================================================

pub const GFUPQ1_MAGIC: [u8; 8] = *b"GFUPQ1\0\0";
pub const GFUPQ1_VERSION: u16 = 1;
pub const GFUPQ1_SECTION_COUNT: u32 = 10;
pub const GFUPQ1_HEADER_BYTES: usize = 64;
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

impl_to_le_bytes!(Gfupq1Header, GFUPQ1_HEADER_BYTES;
    magic, version, flags, section_count, spine_epoch, fn_def_id, content_sha256);

impl Gfupq1Header {
    #[must_use]
    pub const fn new(spine_epoch: u64, fn_def_id: u64, content_sha256: [u8; 32]) -> Self {
        Self {
            magic: GFUPQ1_MAGIC, version: GFUPQ1_VERSION, flags: 0,
            section_count: GFUPQ1_SECTION_COUNT, spine_epoch, fn_def_id, content_sha256,
        }
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFUPQ1_HEADER_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(GFUPQ1_MAGIC)?,
            version: c.expect_version(GFUPQ1_VERSION)?,
            flags: c.read_flags_u16(0xFFFF)?,
            section_count: c.expect_u32_eq(GFUPQ1_SECTION_COUNT, "GFUPQ1.section_count")?,
            spine_epoch: c.read_u64_le()?,
            fn_def_id: c.read_u64_le()?,
            content_sha256: c.read_array::<32>()?,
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

impl_to_le_bytes!(Gfupq1SectionEntry, GFUPQ1_SECTION_ENTRY_BYTES;
    section_kind, elem_align, elem_count, byte_offset, byte_len);

impl Gfupq1SectionEntry {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFUPQ1_SECTION_ENTRY_BYTES)?;
        let section_kind = c.read_u16_le()?;
        if section_kind >= GFUPQ1_SECTION_COUNT as u16 {
            return Err(WireError::InvalidEnum {
                field: "GFUPQ1_section_entry.section_kind", value: u32::from(section_kind),
            });
        }
        let elem_align = c.read_u16_le()?;
        check_pow2_align(u32::from(elem_align), "GFUPQ1_section_entry.elem_align must be power of two")?;
        Ok(Self {
            section_kind, elem_align, elem_count: c.read_u32_le()?,
            byte_offset: c.read_u32_le()?, byte_len: c.read_u32_le()?,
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
        let hdr_bytes = self.header.to_le_bytes();
        Gfupq1Header::decode(&hdr_bytes)?;
        if self.sections[0].elem_align != 16 {
            return Err(WireError::InvariantViolation("GFUPQ1 section 0 (UpqNode) requires elem_align == 16"));
        }
        let mut out = Vec::with_capacity(Self::PAYLOAD_BASE_OFFSET + self.payload.len());
        out.extend_from_slice(&hdr_bytes);
        for sec in &self.sections {
            let raw = sec.to_le_bytes();
            Gfupq1SectionEntry::decode(&raw)?;
            out.extend_from_slice(&raw);
        }
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_min_len(input, Self::PAYLOAD_BASE_OFFSET)?;
        let header = Gfupq1Header::decode(&input[..GFUPQ1_HEADER_BYTES])?;
        let mut sections = [Gfupq1SectionEntry::default(); 10];
        let dir_chunks = input[GFUPQ1_HEADER_BYTES..Self::PAYLOAD_BASE_OFFSET]
            .as_chunks::<GFUPQ1_SECTION_ENTRY_BYTES>().0;
        for (i, (slot, raw)) in sections.iter_mut().zip(dir_chunks).enumerate() {
            *slot = Gfupq1SectionEntry::decode(raw)?;
            if slot.section_kind != i as u16 {
                return Err(WireError::InvariantViolation("GFUPQ1 section directory must be ordered 0..=9"));
            }
            let end = (slot.byte_offset as usize)
                .checked_add(slot.byte_len as usize)
                .ok_or(WireError::InvariantViolation("GFUPQ1 section offset overflow"))?;
            if slot.byte_len > 0 && ((slot.byte_offset as usize) < Self::PAYLOAD_BASE_OFFSET || end > input.len()) {
                return Err(WireError::LengthMismatch { field: "GFUPQ1.section_bounds", expected: end, actual: input.len() });
            }
        }
        if sections[0].elem_align != 16 {
            return Err(WireError::InvariantViolation("GFUPQ1 section 0 (UpqNode) requires elem_align == 16"));
        }
        Ok(Self { header, sections, payload: input[Self::PAYLOAD_BASE_OFFSET..].to_vec() })
    }
}

// ===========================================================================
// 5. GFI2-GUA (256B Header + 144B Slot Entry + 64B Import Entry) & GFI2-PRIV (48B)
// ===========================================================================

pub const GFI2_GUA_MAGIC: [u8; 8] = *b"GFI2GUA\0";
pub const GFI2_GUA_VERSION: u16 = 2;
pub const GFI2_GUA_ABI_EPOCH: u16 = 1;
pub const GFI2_GUA_HEADER_BYTES: usize = 256;
pub const GFI2_SLOT_ENTRY_BYTES: usize = 144;
pub const GFI2_IMPORT_ENTRY_BYTES: usize = 64;
pub const GFI2_FLAG_HAS_PRIV_TRAILER: u32 = 1 << 0;
pub const GFI2_FLAG_HAS_GFABI1_EXPORTS: u32 = 1 << 1;
pub const GFI2_FLAG_HAS_EPOCH_LENS: u32 = 1 << 2;
pub const GFI2_FLAG_RESERVED_ZERO_MASK: u32 = 0xFFFF_FFF8;
pub const GFI2_PRIV_MAGIC: [u8; 8] = *b"GFI2PRV\0";
pub const GFI2_PRIV_HEADER_BYTES: usize = 48;

#[repr(u16)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gfi2SlotKind { Type = 1, Fn = 2, Port = 3, Trait = 4, Const = 5, Lens = 6 }
impl_u16_enum!(Gfi2SlotKind, "GFI2_slot_entry.slot_kind";
    Type = 1, Fn = 2, Port = 3, Trait = 4, Const = 5, Lens = 6);

#[repr(u16)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gfi2Visibility { Private = 0, Package = 1, Workspace = 2, Public = 3 }
impl_u16_enum!(Gfi2Visibility, "GFI2_slot_entry.visibility";
    Private = 0, Package = 1, Workspace = 2, Public = 3);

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

impl_to_le_bytes!(Gfi2GuaHeader, GFI2_GUA_HEADER_BYTES;
    magic, format_version, abi_epoch, flags, code_epoch, export_slot_count, import_dep_count,
    module_id_sha256, nominal_slot_root_sha256, abi_layout_root_sha256,
    proof_contract_root_sha256, dep_closure_sha256, reserved_zero, export_digest_sha256);

impl Gfi2GuaHeader {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFI2_GUA_HEADER_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(GFI2_GUA_MAGIC)?,
            format_version: c.expect_version(GFI2_GUA_VERSION)?,
            abi_epoch: c.expect_version(GFI2_GUA_ABI_EPOCH)?,
            flags: c.read_flags_u32(GFI2_FLAG_RESERVED_ZERO_MASK)?,
            code_epoch: c.read_u64_le()?,
            export_slot_count: c.read_u32_le()?,
            import_dep_count: c.read_u32_le()?,
            module_id_sha256: c.read_array::<32>()?,
            nominal_slot_root_sha256: c.read_array::<32>()?,
            abi_layout_root_sha256: c.read_array::<32>()?,
            proof_contract_root_sha256: c.read_array::<32>()?,
            dep_closure_sha256: c.read_array::<32>()?,
            reserved_zero: c.expect_zero_array::<32>("GFI2_GUA.reserved_zero")?,
            export_digest_sha256: c.read_array::<32>()?,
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

impl_to_le_bytes!(Gfi2SlotEntry, GFI2_SLOT_ENTRY_BYTES;
    slot_kind, visibility, flags, wire_tag_or_zero,
    slot_key_sha256, nominal_sig_sha256, abi_layout_sha256, proof_contract_sha256);

impl Gfi2SlotEntry {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFI2_SLOT_ENTRY_BYTES)?;
        let slot_kind = c.read_u16_le()?;
        let _ = Gfi2SlotKind::from_u16(slot_kind)?;
        let visibility = c.read_u16_le()?;
        let _ = Gfi2Visibility::from_u16(visibility)?;
        Ok(Self {
            slot_kind, visibility, flags: c.read_u32_le()?, wire_tag_or_zero: c.read_u64_le()?,
            slot_key_sha256: c.read_array::<32>()?, nominal_sig_sha256: c.read_array::<32>()?,
            abi_layout_sha256: c.read_array::<32>()?, proof_contract_sha256: c.read_array::<32>()?,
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

impl_to_le_bytes!(Gfi2ImportEntry, GFI2_IMPORT_ENTRY_BYTES;
    dep_module_id_sha256, dep_export_digest_sha256);

impl Gfi2ImportEntry {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFI2_IMPORT_ENTRY_BYTES)?;
        Ok(Self { dep_module_id_sha256: c.read_array::<32>()?, dep_export_digest_sha256: c.read_array::<32>()? })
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

impl_to_le_bytes!(Gfi2PrivHeader, GFI2_PRIV_HEADER_BYTES;
    magic, priv_slot_count, reserved_zero, priv_root_sha256);

impl Gfi2PrivHeader {
    #[must_use]
    pub const fn new(priv_slot_count: u32, priv_root_sha256: [u8; 32]) -> Self {
        Self { magic: GFI2_PRIV_MAGIC, priv_slot_count, reserved_zero: 0, priv_root_sha256 }
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFI2_PRIV_HEADER_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(GFI2_PRIV_MAGIC)?,
            priv_slot_count: c.read_u32_le()?,
            reserved_zero: c.expect_zero_u32("GFI2_PRIV_header.reserved_zero")?,
            priv_root_sha256: c.read_array::<32>()?,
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
        let hdr_bytes = hdr.to_le_bytes();
        Gfi2GuaHeader::decode(&hdr_bytes)?;
        let total = GFI2_GUA_HEADER_BYTES
            + self.slots.len() * GFI2_SLOT_ENTRY_BYTES
            + self.imports.len() * GFI2_IMPORT_ENTRY_BYTES;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&hdr_bytes);
        for s in &self.slots {
            let raw = s.to_le_bytes();
            Gfi2SlotEntry::decode(&raw)?;
            out.extend_from_slice(&raw);
        }
        for imp in &self.imports { out.extend_from_slice(&imp.to_le_bytes()); }
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_min_len(input, GFI2_GUA_HEADER_BYTES)?;
        let header = Gfi2GuaHeader::decode(&input[..GFI2_GUA_HEADER_BYTES])?;
        let slots_bytes = (header.export_slot_count as usize)
            .checked_mul(GFI2_SLOT_ENTRY_BYTES)
            .ok_or(WireError::InvariantViolation("GFI2 slot table size overflow"))?;
        let imports_bytes = (header.import_dep_count as usize)
            .checked_mul(GFI2_IMPORT_ENTRY_BYTES)
            .ok_or(WireError::InvariantViolation("GFI2 import table size overflow"))?;
        let slots_end = GFI2_GUA_HEADER_BYTES
            .checked_add(slots_bytes)
            .ok_or(WireError::InvariantViolation("GFI2 total size overflow"))?;
        let expected = slots_end
            .checked_add(imports_bytes)
            .ok_or(WireError::InvariantViolation("GFI2 total size overflow"))?;
        check_exact_len(input, expected)?;

        let slots = input[GFI2_GUA_HEADER_BYTES..slots_end]
            .as_chunks::<GFI2_SLOT_ENTRY_BYTES>().0
            .iter()
            .map(|raw| Gfi2SlotEntry::decode(raw))
            .collect::<Result<Vec<_>, _>>()?;
        let imports = input[slots_end..expected]
            .as_chunks::<GFI2_IMPORT_ENTRY_BYTES>().0
            .iter()
            .map(|raw| Gfi2ImportEntry::decode(raw))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { header, slots, imports })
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

impl_to_le_bytes!(VwtV1, VWT_V1_BYTES;
    abi_version, cap_flags, align, size, stride, type_id, clone_fn, drop_fn, move_fn, zero_pad_fn);

impl VwtV1 {
    pub const fn validate_cross_abi(&self) -> Result<(), WireError> {
        if (self.cap_flags & VWT_CAP_HAS_LINEAR) != 0 {
            Err(WireError::InvariantViolation("VWT_v1 HAS_LINEAR bit MUST be 0 across GFABI1"))
        } else {
            Ok(())
        }
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, VWT_V1_BYTES)?;
        let abi_version = c.expect_version(VWT_V1_ABI_VERSION)?;
        let cap_flags = c.read_flags_u16(VWT_CAP_RESERVED_ZERO_MASK)?;
        let align = c.read_u32_le()?;
        check_pow2_align(align, "VWT_v1.align must be power of two")?;
        Ok(Self {
            abi_version, cap_flags, align,
            size: c.read_u64_le()?, stride: c.read_u64_le()?, type_id: c.read_u64_le()?,
            clone_fn: c.read_u64_le()?, drop_fn: c.read_u64_le()?,
            move_fn: c.read_u64_le()?, zero_pad_fn: c.read_u64_le()?,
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

impl_to_le_bytes!(PwtV1, PWT_V1_BYTES;
    abi_version, flags, method_count, super_pwt_count, reserved_zero,
    trait_id, vwt_ptr, methods_ptr, super_pwts_ptr);

impl PwtV1 {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, PWT_V1_BYTES)?;
        Ok(Self {
            abi_version: c.expect_version(PWT_V1_ABI_VERSION)?,
            flags: c.read_flags_u16(0xFFFF)?,
            method_count: c.read_u32_le()?,
            super_pwt_count: c.read_u32_le()?,
            reserved_zero: c.expect_zero_u32("PWT_v1.reserved_zero")?,
            trait_id: c.read_u64_le()?,
            vwt_ptr: c.read_u64_le()?,
            methods_ptr: c.read_u64_le()?,
            super_pwts_ptr: c.read_u64_le()?,
        })
    }
}

// ===========================================================================
// 7. GFCBOR1 (RFC 8949 CDE Canonical CBOR + ZST 0xF6 + DoS Limits)
// ===========================================================================

pub const GFCBOR1_ZST_BYTE: u8 = 0xF6;
pub const GFCBOR1_MAX_DEPTH: usize = 64;
pub const GFCBOR1_MAX_ALLOC_BYTES: usize = 16 * 1024 * 1024;

/// Canonical `GFCBOR1` value tree (RFC 8949 §4.2.1 CDE subset).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum CborValue {
    Unsigned(u64),
    Negative(u64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<CborValue>),
    Map(Vec<(CborValue, CborValue)>),
    Bool(bool),
    Zst,
}

impl CborValue {
    pub const fn from_negative_i64(v: i64) -> Option<Self> {
        if v < 0 { Some(Self::Negative((-1i64).wrapping_sub(v) as u64)) } else { None }
    }
}

fn cbor_encode_head(out: &mut Vec<u8>, major: u8, val: u64) {
    let m = major << 5;
    if val < 24 { out.push(m | (val as u8)); }
    else if val <= u64::from(u8::MAX) { out.extend_from_slice(&[m | 24, val as u8]); }
    else if val <= u64::from(u16::MAX) { out.push(m | 25); out.extend_from_slice(&(val as u16).to_be_bytes()); }
    else if val <= u64::from(u32::MAX) { out.push(m | 26); out.extend_from_slice(&(val as u32).to_be_bytes()); }
    else { out.push(m | 27); out.extend_from_slice(&val.to_be_bytes()); }
}

fn cbor_encode_value(val: &CborValue, out: &mut Vec<u8>, depth: usize) -> Result<(), WireError> {
    check_dos("GFCBOR1.depth", depth, GFCBOR1_MAX_DEPTH)?;
    match val {
        CborValue::Unsigned(n) => cbor_encode_head(out, 0, *n),
        CborValue::Negative(n) => cbor_encode_head(out, 1, *n),
        CborValue::Bytes(b) => { cbor_encode_head(out, 2, b.len() as u64); out.extend_from_slice(b); }
        CborValue::Text(s) => { cbor_encode_head(out, 3, s.len() as u64); out.extend_from_slice(s.as_bytes()); }
        CborValue::Array(items) => {
            cbor_encode_head(out, 4, items.len() as u64);
            for item in items { cbor_encode_value(item, out, depth + 1)?; }
        }
        CborValue::Map(entries) => {
            let mut pairs = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                let (mut kb, mut vb) = (Vec::new(), Vec::new());
                cbor_encode_value(k, &mut kb, depth + 1)?;
                cbor_encode_value(v, &mut vb, depth + 1)?;
                pairs.push((kb, vb));
            }
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            if pairs.windows(2).any(|w| w[0].0 == w[1].0) {
                return Err(WireError::InvalidCbor("duplicate map key"));
            }
            cbor_encode_head(out, 5, pairs.len() as u64);
            for (kb, vb) in pairs { out.extend_from_slice(&kb); out.extend_from_slice(&vb); }
        }
        CborValue::Bool(b) => out.push(if *b { 0xF5 } else { 0xF4 }),
        CborValue::Zst => out.push(GFCBOR1_ZST_BYTE),
    }
    Ok(())
}

/// Encodes a [`CborValue`] into canonical `GFCBOR1` (RFC 8949 CDE) bytes.
pub fn encode_gfcbor1(val: &CborValue) -> Result<Vec<u8>, WireError> {
    let mut out = Vec::new();
    cbor_encode_value(val, &mut out, 0)?;
    check_dos("GFCBOR1.alloc_bytes", out.len(), GFCBOR1_MAX_ALLOC_BYTES)?;
    Ok(out)
}

struct CborDecoder<'a> {
    c: WireCursor<'a>,
    max_depth: usize,
    max_alloc: usize,
    alloc_used: usize,
}

impl<'a> CborDecoder<'a> {
    fn charge_alloc(&mut self, bytes: usize) -> Result<(), WireError> {
        self.alloc_used = self.alloc_used.saturating_add(bytes);
        check_dos("GFCBOR1.alloc_bytes", self.alloc_used, self.max_alloc)
    }

    fn read_uint_arg(&mut self, ai: u8) -> Result<u64, WireError> {
        let (v, min_v, msg) = match ai {
            0..=23 => return Ok(u64::from(ai)),
            24 => (u64::from(self.c.read_u8()?), 24, "non-canonical 1-byte uint"),
            25 => (u64::from(self.c.read_u16_be()?), u64::from(u8::MAX) + 1, "non-canonical 2-byte uint"),
            26 => (u64::from(self.c.read_u32_be()?), u64::from(u16::MAX) + 1, "non-canonical 4-byte uint"),
            27 => (self.c.read_u64_be()?, u64::from(u32::MAX) + 1, "non-canonical 8-byte uint"),
            31 => return Err(WireError::InvalidCbor("indefinite-length encoding forbidden")),
            _ => return Err(WireError::InvalidCbor("reserved additional info")),
        };
        if v < min_v { Err(WireError::InvalidCbor(msg)) } else { Ok(v) }
    }

    fn read_len(&mut self, ai: u8) -> Result<usize, WireError> {
        usize::try_from(self.read_uint_arg(ai)?).map_err(|_| WireError::DosLimitExceeded {
            limit: "GFCBOR1.alloc_bytes", max: self.max_alloc, actual: usize::MAX,
        })
    }

    fn decode_value(&mut self, depth: usize) -> Result<CborValue, WireError> {
        check_dos("GFCBOR1.depth", depth, self.max_depth)?;
        self.charge_alloc(size_of::<CborValue>())?;
        let ib = self.c.read_u8()?;
        let (major, ai) = (ib >> 5, ib & 0x1F);
        match major {
            0 => Ok(CborValue::Unsigned(self.read_uint_arg(ai)?)),
            1 => Ok(CborValue::Negative(self.read_uint_arg(ai)?)),
            2 => {
                let len = self.read_len(ai)?;
                self.charge_alloc(len)?;
                Ok(CborValue::Bytes(self.c.read_slice(len)?.to_vec()))
            }
            3 => {
                let len = self.read_len(ai)?;
                self.charge_alloc(len)?;
                let s = core::str::from_utf8(self.c.read_slice(len)?).map_err(|_| WireError::InvalidUtf8)?;
                Ok(CborValue::Text(s.to_owned()))
            }
            4 => {
                let count = self.read_len(ai)?;
                let mut items = Vec::with_capacity(count.min(256));
                for _ in 0..count { items.push(self.decode_value(depth + 1)?); }
                Ok(CborValue::Array(items))
            }
            5 => {
                let count = self.read_len(ai)?;
                let mut entries = Vec::with_capacity(count.min(256));
                let mut prev_key: Option<&'a [u8]> = None;
                for _ in 0..count {
                    let k_start = self.c.pos;
                    let key = self.decode_value(depth + 1)?;
                    let k_bytes = &self.c.buf[k_start..self.c.pos];
                    if let Some(prev) = prev_key {
                        match prev.cmp(k_bytes) {
                            core::cmp::Ordering::Less => {}
                            core::cmp::Ordering::Equal => return Err(WireError::InvalidCbor("duplicate map key")),
                            core::cmp::Ordering::Greater => {
                                return Err(WireError::InvalidCbor("map keys not in canonical sorted byte order"));
                            }
                        }
                    }
                    prev_key = Some(k_bytes);
                    entries.push((key, self.decode_value(depth + 1)?));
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

pub fn decode_gfcbor1(input: &[u8]) -> Result<CborValue, WireError> {
    decode_gfcbor1_with_limits(input, GFCBOR1_MAX_DEPTH, GFCBOR1_MAX_ALLOC_BYTES)
}

pub fn decode_gfcbor1_with_limits(
    input: &[u8],
    max_depth: usize,
    max_alloc: usize,
) -> Result<CborValue, WireError> {
    let mut dec = CborDecoder { c: WireCursor::new(input), max_depth, max_alloc, alloc_used: 0 };
    let val = dec.decode_value(0)?;
    dec.c.expect_eof()?;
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

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Gftrec01FrameKind {
    SessionStart, PortReq, PortResp, TimerTick, TaskSpawn, TaskCancel,
    SnapshotCommit, EpochLensMigrate, FaultOrHalt, SessionEnd, ReproMeta, ChoiceTape,
    ExtensionDiag(u16),
}

impl_ext_u16_enum!(Gftrec01FrameKind, "GFTREC01_frame_header.frame_kind", ExtensionDiag;
    SessionStart = 0x0001, PortReq = 0x0002, PortResp = 0x0003, TimerTick = 0x0004,
    TaskSpawn = 0x0005, TaskCancel = 0x0006, SnapshotCommit = 0x0007, EpochLensMigrate = 0x0008,
    FaultOrHalt = 0x0009, SessionEnd = 0x000A, ReproMeta = 0x000B, ChoiceTape = 0x000C);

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

impl_to_le_bytes!(Gftrec01FileHeader, GFTREC01_FILE_HEADER_BYTES;
    magic, version, flags, reserved_zero, trace_id);

impl Gftrec01FileHeader {
    #[must_use]
    pub const fn new(trace_id: u128) -> Self {
        Self {
            magic: GFTREC01_MAGIC, version: GFTREC01_VERSION, flags: 0,
            reserved_zero: 0, trace_id: trace_id.to_le_bytes(),
        }
    }

    #[must_use]
    pub const fn trace_id_u128(&self) -> u128 { u128::from_le_bytes(self.trace_id) }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFTREC01_FILE_HEADER_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(GFTREC01_MAGIC)?,
            version: c.expect_version(GFTREC01_VERSION)?,
            flags: c.read_flags_u16(0xFFFF)?,
            reserved_zero: c.expect_zero_u32("GFTREC01_file_header.reserved_zero")?,
            trace_id: c.read_array::<16>()?,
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

impl_to_le_bytes!(Gftrec01FrameHeader, GFTREC01_FRAME_HEADER_BYTES;
    seq_no, frame_kind, flags, payload_len, causal_frame_m64);

impl Gftrec01FrameHeader {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFTREC01_FRAME_HEADER_BYTES)?;
        let seq_no = c.read_u64_le()?;
        let frame_kind = c.read_u16_le()?;
        let _ = Gftrec01FrameKind::from_u16(frame_kind)?;
        Ok(Self {
            seq_no, frame_kind, flags: c.read_flags_u16(0xFFFF)?,
            payload_len: c.read_u32_le()?, causal_frame_m64: c.read_array::<32>()?,
        })
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01Frame { pub header: Gftrec01FrameHeader, pub payload: Vec<u8> }

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01Stream {
    pub file_header: Gftrec01FileHeader,
    pub frames: Vec<Gftrec01Frame>,
    pub tail_chain_blake3: [u8; 32],
}

impl Gftrec01Stream {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let fh_bytes = self.file_header.to_le_bytes();
        Gftrec01FileHeader::decode(&fh_bytes)?;
        let mut out = Vec::from(fh_bytes);
        for (idx, frame) in self.frames.iter().enumerate() {
            if frame.header.seq_no != idx as u64 {
                return Err(WireError::InvariantViolation("GFTREC01 frame seq_no must be strictly monotonic from 0"));
            }
            let mut fh = frame.header;
            fh.payload_len = frame.payload.len() as u32;
            let raw_fh = fh.to_le_bytes();
            Gftrec01FrameHeader::decode(&raw_fh)?;
            out.extend_from_slice(&raw_fh);
            out.extend_from_slice(&frame.payload);
        }
        out.extend_from_slice(&self.tail_chain_blake3);
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_min_len(input, GFTREC01_FILE_HEADER_BYTES + GFTREC01_TAIL_HASH_BYTES)?;
        let file_header = Gftrec01FileHeader::decode(&input[..GFTREC01_FILE_HEADER_BYTES])?;
        let body_end = input.len() - GFTREC01_TAIL_HASH_BYTES;
        let mut c = WireCursor::new(&input[GFTREC01_FILE_HEADER_BYTES..body_end]);
        let mut frames = Vec::new();
        while c.remaining() > 0 {
            let fh = Gftrec01FrameHeader::decode(c.read_slice(GFTREC01_FRAME_HEADER_BYTES)?)?;
            if fh.seq_no != frames.len() as u64 {
                return Err(WireError::InvariantViolation("GFTREC01 frame seq_no must be strictly monotonic from 0"));
            }
            let payload = c.read_slice(fh.payload_len as usize)?.to_vec();
            frames.push(Gftrec01Frame { header: fh, payload });
        }
        let mut tail_chain_blake3 = [0u8; 32];
        tail_chain_blake3.copy_from_slice(&input[body_end..]);
        Ok(Self { file_header, frames, tail_chain_blake3 })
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

impl_to_le_bytes!(Gsp2Header, GSP2_HEADER_BYTES;
    magic, version, flags, epoch_id, fence_token, state_machine_blake3, state_tag, payload_len);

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
            magic: GSP2_MAGIC, version: GSP2_VERSION, flags: 0,
            epoch_id, fence_token, state_machine_blake3, state_tag, payload_len,
        }
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GSP2_HEADER_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(GSP2_MAGIC)?,
            version: c.expect_version(GSP2_VERSION)?,
            flags: c.read_flags_u16(0xFFFF)?,
            epoch_id: c.read_u64_le()?,
            fence_token: c.read_u64_le()?,
            state_machine_blake3: c.read_array::<32>()?,
            state_tag: c.read_u32_le()?,
            payload_len: c.read_u32_le()?,
        })
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gsp2Snapshot { pub header: Gsp2Header, pub payload: Vec<u8>, pub mac_blake3: [u8; 32] }

impl Gsp2Snapshot {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut hdr = self.header;
        hdr.payload_len = self.payload.len() as u32;
        let hdr_bytes = hdr.to_le_bytes();
        Gsp2Header::decode(&hdr_bytes)?;
        let mut out = Vec::with_capacity(GSP2_HEADER_BYTES + self.payload.len() + GSP2_MAC_BYTES);
        out.extend_from_slice(&hdr_bytes);
        out.extend_from_slice(&self.payload);
        out.extend_from_slice(&self.mac_blake3);
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_min_len(input, GSP2_HEADER_BYTES + GSP2_MAC_BYTES)?;
        let header = Gsp2Header::decode(&input[..GSP2_HEADER_BYTES])?;
        let payload_end = GSP2_HEADER_BYTES + header.payload_len as usize;
        check_exact_len(input, payload_end + GSP2_MAC_BYTES)?;
        let mut mac_blake3 = [0u8; 32];
        mac_blake3.copy_from_slice(&input[payload_end..]);
        Ok(Self { header, payload: input[GSP2_HEADER_BYTES..payload_end].to_vec(), mac_blake3 })
    }
}

// ===========================================================================
// 10. GFTSPAN1 (16B Header + N x 8B DebugSpan)
// ===========================================================================

pub const GFTSPAN1_VERSION: u16 = 1;
pub const GFTSPAN1_HEADER_BYTES: usize = 16;

#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Gftspan1Header { pub magic: [u8; 8], pub version: u16, pub flags: u16, pub span_count: u32 }

impl_to_le_bytes!(Gftspan1Header, GFTSPAN1_HEADER_BYTES; magic, version, flags, span_count);

impl Gftspan1Header {
    #[must_use]
    pub const fn new(span_count: u32) -> Self {
        Self { magic: GFTSPAN1_MAGIC, version: GFTSPAN1_VERSION, flags: 0, span_count }
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFTSPAN1_HEADER_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(GFTSPAN1_MAGIC)?,
            version: c.expect_version(GFTSPAN1_VERSION)?,
            flags: c.read_flags_u16(0xFFFF)?,
            span_count: c.read_u32_le()?,
        })
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftspan1Table { pub spans: Vec<DebugSpan> }

impl Gftspan1Table {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut out = Vec::with_capacity(GFTSPAN1_HEADER_BYTES + self.spans.len() * 8);
        out.extend_from_slice(&Gftspan1Header::new(self.spans.len() as u32).to_le_bytes());
        for span in &self.spans {
            if span.start > span.end {
                return Err(WireError::InvalidSpan { start: span.start, end: span.end });
            }
            out.extend_from_slice(&span.to_le_bytes());
        }
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_min_len(input, GFTSPAN1_HEADER_BYTES)?;
        let hdr = Gftspan1Header::decode(&input[..GFTSPAN1_HEADER_BYTES])?;
        let expected = GFTSPAN1_HEADER_BYTES
            .checked_add((hdr.span_count as usize).saturating_mul(8))
            .ok_or(WireError::InvariantViolation("GFTSPAN1 size overflow"))?;
        check_exact_len(input, expected)?;
        let spans = input[GFTSPAN1_HEADER_BYTES..]
            .as_chunks::<8>().0
            .iter()
            .map(|&raw| {
                let start = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                let end = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
                DebugSpan::from_le_bytes(raw).ok_or(WireError::InvalidSpan { start, end })
            })
            .collect::<Result<Vec<_>, _>>()?;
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

impl_to_le_bytes!(Gfport1, GFPORT1_BYTES;
    magic, version, op_flags, port_id, op_id, req_ptr, req_len, resp_cap,
    resp_ptr, resp_len, budget_count, budget_ptr, causal_seq, outcome, reserved_zero);

impl Gfport1 {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, GFPORT1_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(GFPORT1_MAGIC)?,
            version: c.expect_version(GFPORT1_VERSION)?,
            op_flags: c.read_flags_u16(GFPORT1_OP_FLAG_RESERVED_ZERO_MASK)?,
            port_id: c.read_u32_le()?, op_id: c.read_u32_le()?, req_ptr: c.read_u64_le()?,
            req_len: c.read_u32_le()?, resp_cap: c.read_u32_le()?, resp_ptr: c.read_u64_le()?,
            resp_len: c.read_u32_le()?, budget_count: c.read_u32_le()?, budget_ptr: c.read_u64_le()?,
            causal_seq: c.read_u64_le()?,
            outcome: Outcome4::decode_from_cursor(&mut c)?,
            reserved_zero: c.expect_zero_u64("GFPORT1.reserved_zero")?,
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

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum BudgetResourceKind {
    CpuFuel, HeapBytes, IoOps, IoBytes, LogicalTimeNs, ProofSteps, SpawnTasks, GftrecBytes,
    ExtensionCustom(u16),
}

impl_ext_u16_enum!(BudgetResourceKind, "BudgetEntryV1.resource_kind", ExtensionCustom;
    CpuFuel = 0x0001, HeapBytes = 0x0002, IoOps = 0x0003, IoBytes = 0x0004,
    LogicalTimeNs = 0x0005, ProofSteps = 0x0006, SpawnTasks = 0x0007, GftrecBytes = 0x0008);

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

impl_to_le_bytes!(BudgetEntryV1, BUDGET_ENTRY_V1_BYTES; resource_kind, flags, pad0, limit, consumed);

impl BudgetEntryV1 {
    #[must_use]
    pub const fn new(kind: BudgetResourceKind, flags: u16, limit: u64, consumed: u64) -> Self {
        Self { resource_kind: kind.to_u16(), flags, pad0: 0, limit, consumed }
    }

    pub const fn validate_post_call(&self, after: &Self) -> Result<(), WireError> {
        if after.pad0 != 0 { return Err(WireError::NonZeroReserved { field: "BudgetEntryV1.pad0" }); }
        if after.resource_kind != self.resource_kind || after.flags != self.flags || after.limit != self.limit {
            return Err(WireError::InvariantViolation("BudgetEntryV1 immutable fields modified across S2 seam"));
        }
        if after.consumed < self.consumed || after.consumed > after.limit {
            return Err(WireError::InvariantViolation(
                "BudgetEntryV1 consumed must satisfy consumed_before <= consumed_after <= limit",
            ));
        }
        Ok(())
    }

    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, BUDGET_ENTRY_V1_BYTES)?;
        let resource_kind = c.read_u16_le()?;
        let _ = BudgetResourceKind::from_u16(resource_kind)?;
        Ok(Self {
            resource_kind,
            flags: c.read_flags_u16(BUDGET_FLAG_RESERVED_ZERO_MASK)?,
            pad0: c.expect_zero_u32("BudgetEntryV1.pad0")?,
            limit: c.read_u64_le()?,
            consumed: c.read_u64_le()?,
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
pub struct UpqSliceRef { pub ptr: u64, pub len: u32, pub elem_stride: u32 }

impl_to_le_bytes!(UpqSliceRef, UPQ_SLICE_REF_BYTES; ptr, len, elem_stride);

impl UpqSliceRef {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        Self::decode_from_cursor(&mut WireCursor::exact(input, UPQ_SLICE_REF_BYTES)?)
    }
    fn decode_from_cursor(c: &mut WireCursor<'_>) -> Result<Self, WireError> {
        Ok(Self { ptr: c.read_u64_le()?, len: c.read_u32_le()?, elem_stride: c.read_u32_le()? })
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

impl_to_le_bytes!(UpqViewV1, UPQ_VIEW_V1_BYTES;
    magic, version, flags, struct_size, reserved_zero, spine_epoch, fn_def_id,
    nodes, ext_operands, block_spans, types, quant_weights, res_cons,
    debug_spans, proof_obls, unwind_edges, cov_hooks, reserved_ext);

impl UpqViewV1 {
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, UPQ_VIEW_V1_BYTES)?;
        Ok(Self {
            magic: c.expect_magic(UPQ_VIEW_V1_MAGIC)?,
            version: c.expect_version(UPQ_VIEW_V1_VERSION)?,
            flags: c.read_flags_u16(0xFFFF)?,
            struct_size: c.expect_u32_eq(UPQ_VIEW_V1_BYTES as u32, "UpqViewV1.struct_size")?,
            reserved_zero: c.expect_zero_u32("UpqViewV1.reserved_zero")?,
            spine_epoch: c.read_u64_le()?,
            fn_def_id: c.read_u64_le()?,
            nodes: UpqSliceRef::decode_from_cursor(&mut c)?,
            ext_operands: UpqSliceRef::decode_from_cursor(&mut c)?,
            block_spans: UpqSliceRef::decode_from_cursor(&mut c)?,
            types: UpqSliceRef::decode_from_cursor(&mut c)?,
            quant_weights: UpqSliceRef::decode_from_cursor(&mut c)?,
            res_cons: UpqSliceRef::decode_from_cursor(&mut c)?,
            debug_spans: UpqSliceRef::decode_from_cursor(&mut c)?,
            proof_obls: UpqSliceRef::decode_from_cursor(&mut c)?,
            unwind_edges: UpqSliceRef::decode_from_cursor(&mut c)?,
            cov_hooks: UpqSliceRef::decode_from_cursor(&mut c)?,
            reserved_ext: c.expect_zero_array::<16>("UpqViewV1.reserved_ext")?,
        })
    }
}

// ===========================================================================
// Compile-Time Layout Proofs Against wire_protocols_v1.json (All 17 Structs)
// ===========================================================================

const _: () = {
    macro_rules! assert_layout {
        ($ty:ty, size = $sz:expr $(, align = $al:expr)?; $($field:ident => $off:expr),* $(,)?) => {
            assert!(size_of::<$ty>() == $sz);
            $(assert!(align_of::<$ty>() == $al);)?
            $(assert!(offset_of!($ty, $field) == $off);)*
        };
    }

    assert_layout!(Outcome4, size = 24, align = 8; tag => 0, pad0 => 1, code_or_meta => 8, payload_or_ptr => 16);
    assert_layout!(Gfc3RawHeader, size = GFC3_RAW_HEADER_BYTES;
        magic => 0, version => 8, flags => 10, payload_len => 12, target_sha256 => 16);
    assert_layout!(Gfupq1Header, size = GFUPQ1_HEADER_BYTES;
        magic => 0, version => 8, flags => 10, section_count => 12,
        spine_epoch => 16, fn_def_id => 24, content_sha256 => 32);
    assert_layout!(Gfupq1SectionEntry, size = GFUPQ1_SECTION_ENTRY_BYTES;
        section_kind => 0, elem_align => 2, elem_count => 4, byte_offset => 8, byte_len => 12);
    assert_layout!(Gfi2GuaHeader, size = GFI2_GUA_HEADER_BYTES;
        magic => 0, format_version => 8, abi_epoch => 10, flags => 12, code_epoch => 16,
        export_slot_count => 24, import_dep_count => 28, module_id_sha256 => 32,
        nominal_slot_root_sha256 => 64, abi_layout_root_sha256 => 96,
        proof_contract_root_sha256 => 128, dep_closure_sha256 => 160,
        reserved_zero => 192, export_digest_sha256 => 224);
    assert_layout!(Gfi2SlotEntry, size = GFI2_SLOT_ENTRY_BYTES;
        slot_kind => 0, visibility => 2, flags => 4, wire_tag_or_zero => 8,
        slot_key_sha256 => 16, nominal_sig_sha256 => 48,
        abi_layout_sha256 => 80, proof_contract_sha256 => 112);
    assert_layout!(Gfi2ImportEntry, size = GFI2_IMPORT_ENTRY_BYTES;
        dep_module_id_sha256 => 0, dep_export_digest_sha256 => 32);
    assert_layout!(Gfi2PrivHeader, size = GFI2_PRIV_HEADER_BYTES;
        magic => 0, priv_slot_count => 8, reserved_zero => 12, priv_root_sha256 => 16);
    assert_layout!(VwtV1, size = VWT_V1_BYTES;
        abi_version => 0, cap_flags => 2, align => 4, size => 8, stride => 16,
        type_id => 24, clone_fn => 32, drop_fn => 40, move_fn => 48, zero_pad_fn => 56);
    assert_layout!(PwtV1, size = PWT_V1_BYTES;
        abi_version => 0, flags => 2, method_count => 4, super_pwt_count => 8,
        reserved_zero => 12, trait_id => 16, vwt_ptr => 24, methods_ptr => 32, super_pwts_ptr => 40);
    assert_layout!(Gftrec01FileHeader, size = GFTREC01_FILE_HEADER_BYTES;
        magic => 0, version => 8, flags => 10, reserved_zero => 12, trace_id => 16);
    assert_layout!(Gftrec01FrameHeader, size = GFTREC01_FRAME_HEADER_BYTES;
        seq_no => 0, frame_kind => 8, flags => 10, payload_len => 12, causal_frame_m64 => 16);
    assert_layout!(Gsp2Header, size = GSP2_HEADER_BYTES;
        magic => 0, version => 4, flags => 6, epoch_id => 8, fence_token => 16,
        state_machine_blake3 => 24, state_tag => 56, payload_len => 60);
    assert_layout!(Gfport1, size = GFPORT1_BYTES, align = 8;
        magic => 0, version => 4, op_flags => 6, port_id => 8, op_id => 12, req_ptr => 16,
        req_len => 24, resp_cap => 28, resp_ptr => 32, resp_len => 40, budget_count => 44,
        budget_ptr => 48, causal_seq => 56, outcome => 64, reserved_zero => 88);
    assert_layout!(BudgetEntryV1, size = BUDGET_ENTRY_V1_BYTES, align = 8;
        resource_kind => 0, flags => 2, pad0 => 4, limit => 8, consumed => 16);
    assert_layout!(UpqSliceRef, size = UPQ_SLICE_REF_BYTES; ptr => 0, len => 8, elem_stride => 12);
    assert_layout!(UpqViewV1, size = UPQ_VIEW_V1_BYTES, align = 8;
        magic => 0, version => 4, flags => 6, struct_size => 8, reserved_zero => 12,
        spine_epoch => 16, fn_def_id => 24, nodes => 32, ext_operands => 48, block_spans => 64,
        types => 80, quant_weights => 96, res_cons => 112, debug_spans => 128,
        proof_obls => 144, unwind_edges => 160, cov_hooks => 176, reserved_ext => 192);
    assert_layout!(Gftspan1Header, size = GFTSPAN1_HEADER_BYTES;);
};

// ===========================================================================
// Comprehensive Unit Tests (All 17 Wire Protocols + Malformed Rejections)
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(bytes: &[u8], off: usize, rep: &[u8]) -> Vec<u8> {
        let mut out = bytes.to_vec();
        out[off..off + rep.len()].copy_from_slice(rep);
        out
    }

    macro_rules! assert_err {
        ($expr:expr, $pat:pat) => { assert!(matches!($expr, Err($pat))); };
    }

    #[test]
    fn outcome4_fail_closed_and_strict_decode() {
        let ok = Outcome4::ok(0xDEAD_BEEF);
        assert_eq!(Outcome4::from_raw_fail_closed(ok), ok);
        assert_eq!(Outcome4::from_le_bytes_fail_closed(ok.to_le_bytes()), ok);
        assert_eq!(Outcome4::decode_strict(&ok.to_le_bytes()), Ok(ok));

        for tag in 4u8..=10 {
            let malformed = Outcome4 { tag, pad0: [0; 7], code_or_meta: 123, payload_or_ptr: 456 };
            let closed = Outcome4::from_raw_fail_closed(malformed);
            assert_eq!((closed.tag, closed.code_or_meta), (Outcome4::TAG_HALT, Outcome4::HALT_CODE_MALFORMED_ABI));
            assert_err!(Outcome4::decode_strict(&malformed.to_le_bytes()), WireError::InvalidEnum { .. });
        }

        let mut bad_pad = ok.to_le_bytes();
        bad_pad[3] = 0x01;
        assert_eq!(Outcome4::from_le_bytes_fail_closed(bad_pad).tag, Outcome4::TAG_HALT);
        assert_err!(Outcome4::decode_strict(&bad_pad), WireError::NonZeroReserved { .. });
        assert_err!(Outcome4::decode_strict(&bad_pad[..23]), WireError::Truncated { .. });
    }

    #[test]
    fn prefix_varint4_boundaries_and_rejections() {
        for (val, expected_len) in [
            (0u32, 1usize), (1, 1), (0x7F, 1), (0x80, 2), (0x3FFF, 2),
            (0x4000, 3), (0x1F_FFFF, 3), (0x20_0000, 4), (PREFIX_VARINT4_MAX, 4),
        ] {
            let (buf, len) = encode_prefix_varint4(val).expect("in-range value");
            assert_eq!(len, expected_len);
            assert_eq!(decode_prefix_varint4(&buf[..len]), Ok((val, expected_len)));
        }
        assert_eq!(encode_prefix_varint4(PREFIX_VARINT4_MAX + 1), Err(PrefixVarintError::ValueOutOfRange));
        for (raw, err) in [
            (&[][..], PrefixVarintError::UnexpectedEof),
            (&[0x00], PrefixVarintError::InvalidLowNibbleZero),
            (&[0x02, 0x00], PrefixVarintError::Overlong),
            (&[0x04, 0x00, 0x00], PrefixVarintError::Overlong),
            (&[0x08, 0x00, 0x00, 0x00], PrefixVarintError::Overlong),
        ] {
            assert_eq!(decode_prefix_varint4(raw), Err(err));
        }
    }

    #[test]
    fn gfc3_raw_full_3section_roundtrip_and_rejections() {
        let payload = Gfc3Payload {
            terms: vec![
                Gfc3Term::BoolConst(true), Gfc3Term::I256Const([0x11; 32]), Gfc3Term::I64Const(-42),
                Gfc3Term::Var { sort: 1, sym_id: 7 }, Gfc3Term::Not(0), Gfc3Term::Eq(1, 2),
                Gfc3Term::Le(2, 3), Gfc3Term::Add(2, 3),
                Gfc3Term::MulConst { coeff_le: [0x02; 32], a: 3 },
                Gfc3Term::App { fn_id: 9, args: vec![1, 2] },
                Gfc3Term::AdtCtor { type_id: 1, ctor_tag: 2, fields: vec![0, 3] },
                Gfc3Term::AdtProj { ctor_tag: 2, field_idx: 1, arg: 10 },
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
                Gfc3Step::FarkasI256 { derive_le: true, pairs: vec![(1, [0x01; 32])], out_le_term: Some(6) },
                Gfc3Step::AntiTaut {
                    assigns: vec![
                        Gfc3AntiTautAssign { var_term_id: 3, value: Gfc3AntiTautVal::I64(5) },
                        Gfc3AntiTautAssign { var_term_id: 0, value: Gfc3AntiTautVal::Bool(true) },
                    ],
                },
                Gfc3Step::Del { clause_ids: vec![1] },
                Gfc3Step::ExtCall(ExtCallFrame { ext_slot_id: 3, args: vec![0xCA, 0xFE], out_lits: vec![2] }),
                Gfc3Step::ResCons {
                    res_mask_3b: 0b111, in_terms: vec![2], out_terms: vec![3], budget_term: 1, proof_clause_id: 2,
                },
            ],
        };
        let mut cert = Gfc3RawCert { header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, [0xAB; 32]), payload };
        let encoded = cert.encode().expect("encode gfc3 cert");
        cert.header.payload_len = (encoded.len() - GFC3_RAW_HEADER_BYTES) as u32;
        assert_eq!(Gfc3RawCert::decode(&encoded), Ok(cert));
        assert_eq!(Gfc3RawCert::decode(&patch(&encoded, 0, b"X")), Err(WireError::BadMagic));
        let mut trailing = encoded;
        trailing.push(0);
        assert_err!(Gfc3RawCert::decode(&trailing), WireError::TrailingBytes { extra: 1 });
        let bad_dag = Gfc3Payload { terms: vec![Gfc3Term::Not(0)], clauses: vec![], steps: vec![] };
        assert_err!(bad_dag.encode(), WireError::InvariantViolation(_));
    }

    #[test]
    fn gfupq1_roundtrip_and_rejections() {
        let sections = core::array::from_fn(|i| Gfupq1SectionEntry {
            section_kind: i as u16, elem_align: if i == 0 { 16 } else { 8 }, elem_count: 1,
            byte_offset: Gfupq1File::PAYLOAD_BASE_OFFSET as u32, byte_len: 16,
        });
        let file = Gfupq1File { header: Gfupq1Header::new(7, 42, [0x33; 32]), sections, payload: vec![0xAA; 16] };
        let bytes = file.encode().expect("encode gfupq1");
        assert_eq!(Gfupq1File::decode(&bytes), Ok(file));
        assert_eq!(Gfupq1File::decode(&patch(&bytes, 0, b"Z")), Err(WireError::BadMagic));
        assert_err!(Gfupq1File::decode(&patch(&bytes, 8, &2u16.to_le_bytes())),
            WireError::UnsupportedVersion { expected: 1, actual: 2 });
        assert_err!(Gfupq1File::decode(&patch(&bytes, GFUPQ1_HEADER_BYTES + 2, &8u16.to_le_bytes())),
            WireError::InvariantViolation(_));
    }

    #[test]
    fn gfi2_gua_and_priv_roundtrip_and_rejections() {
        let slot = Gfi2SlotEntry {
            slot_kind: Gfi2SlotKind::Fn as u16, visibility: Gfi2Visibility::Public as u16,
            flags: 0, wire_tag_or_zero: 99, slot_key_sha256: [1; 32], nominal_sig_sha256: [2; 32],
            abi_layout_sha256: [3; 32], proof_contract_sha256: [4; 32],
        };
        let file = Gfi2GuaFile {
            header: Gfi2GuaHeader {
                magic: GFI2_GUA_MAGIC, format_version: GFI2_GUA_VERSION, abi_epoch: GFI2_GUA_ABI_EPOCH,
                flags: GFI2_FLAG_HAS_GFABI1_EXPORTS | GFI2_FLAG_HAS_EPOCH_LENS,
                code_epoch: 12, export_slot_count: 1, import_dep_count: 1,
                module_id_sha256: [7; 32], nominal_slot_root_sha256: [8; 32],
                abi_layout_root_sha256: [9; 32], proof_contract_root_sha256: [10; 32],
                dep_closure_sha256: [11; 32], reserved_zero: [0; 32], export_digest_sha256: [12; 32],
            },
            slots: vec![slot],
            imports: vec![Gfi2ImportEntry { dep_module_id_sha256: [5; 32], dep_export_digest_sha256: [6; 32] }],
        };
        let bytes = file.encode().expect("encode gfi2");
        assert_eq!(Gfi2GuaFile::decode(&bytes), Ok(file));
        assert_err!(Gfi2GuaFile::decode(&patch(&bytes, 200, &[1])), WireError::NonZeroReserved { .. });
        assert_err!(Gfi2SlotEntry::decode(&patch(&slot.to_le_bytes(), 0, &99u16.to_le_bytes())),
            WireError::InvalidEnum { .. });

        let priv_hdr = Gfi2PrivHeader::new(3, [0xEE; 32]);
        let priv_bytes = priv_hdr.to_le_bytes();
        assert_eq!(Gfi2PrivHeader::decode(&priv_bytes), Ok(priv_hdr));
        assert_err!(Gfi2PrivHeader::decode(&patch(&priv_bytes, 12, &[1])), WireError::NonZeroReserved { .. });
    }

    #[test]
    fn vwt_v1_and_pwt_v1_roundtrip_and_rejections() {
        let vwt = VwtV1 {
            abi_version: VWT_V1_ABI_VERSION, cap_flags: VWT_CAP_IS_SEND | VWT_CAP_IS_ZST_IMMORTAL,
            align: 1, size: 1, stride: 1, type_id: 0x1234,
            clone_fn: 0x100, drop_fn: 0x200, move_fn: 0x300, zero_pad_fn: 0x400,
        };
        assert!(vwt.validate_cross_abi().is_ok());
        let vb = vwt.to_le_bytes();
        assert_eq!(VwtV1::decode(&vb), Ok(vwt));
        let mut linear_vwt = vwt;
        linear_vwt.cap_flags |= VWT_CAP_HAS_LINEAR;
        assert!(linear_vwt.validate_cross_abi().is_err());
        assert_err!(VwtV1::decode(&patch(&vb, 2, &0x0100u16.to_le_bytes())), WireError::InvalidFlags { .. });

        let pwt = PwtV1 {
            abi_version: PWT_V1_ABI_VERSION, flags: 0, method_count: 4, super_pwt_count: 1,
            reserved_zero: 0, trait_id: 0x5678, vwt_ptr: 0x1000, methods_ptr: 0x2000, super_pwts_ptr: 0x3000,
        };
        let pb = pwt.to_le_bytes();
        assert_eq!(PwtV1::decode(&pb), Ok(pwt));
        assert_err!(PwtV1::decode(&patch(&pb, 12, &[1])), WireError::NonZeroReserved { .. });
    }

    #[test]
    fn gfcbor1_canonical_zst_sorted_keys_and_dos_guards() {
        let zst_bytes = encode_gfcbor1(&CborValue::Zst).expect("encode zst");
        assert_eq!(zst_bytes, vec![GFCBOR1_ZST_BYTE]);
        assert_eq!(decode_gfcbor1(&zst_bytes), Ok(CborValue::Zst));

        let arr = CborValue::Array(vec![
            CborValue::Zst, CborValue::from_negative_i64(-10).unwrap(), CborValue::Bytes(vec![1, 2, 3]),
        ]);
        let map = CborValue::Map(vec![
            (CborValue::Unsigned(100), CborValue::Text("hundred".into())),
            (CborValue::Unsigned(1), CborValue::Bool(true)),
            (CborValue::Unsigned(2), arr.clone()),
        ]);
        let decoded = decode_gfcbor1(&encode_gfcbor1(&map).expect("encode map")).expect("decode map");
        assert_eq!(decoded, CborValue::Map(vec![
            (CborValue::Unsigned(1), CborValue::Bool(true)),
            (CborValue::Unsigned(2), arr),
            (CborValue::Unsigned(100), CborValue::Text("hundred".into())),
        ]));

        for bad in [&[0xA2, 0x02, 0xF5, 0x01, 0xF5][..], &[0xA2, 0x01, 0xF5, 0x01, 0xF4], &[0x18, 0x00], &[0x9F, 0xFF]] {
            assert_err!(decode_gfcbor1(bad), WireError::InvalidCbor(_));
        }
        assert_err!(decode_gfcbor1(&[0xF6, 0x00]), WireError::TrailingBytes { extra: 1 });

        let mut deep = vec![0x81; GFCBOR1_MAX_DEPTH + 1];
        deep.push(0xF6);
        assert_err!(decode_gfcbor1(&deep), WireError::DosLimitExceeded { limit: "GFCBOR1.depth", .. });
        let big = encode_gfcbor1(&CborValue::Bytes(vec![0; 512])).unwrap();
        assert_err!(decode_gfcbor1_with_limits(&big, GFCBOR1_MAX_DEPTH, 256),
            WireError::DosLimitExceeded { limit: "GFCBOR1.alloc_bytes", .. });
    }

    #[test]
    fn gftrec01_roundtrip_and_rejections() {
        let stream = Gftrec01Stream {
            file_header: Gftrec01FileHeader::new(0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210),
            frames: vec![
                Gftrec01Frame {
                    header: Gftrec01FrameHeader {
                        seq_no: 0, frame_kind: Gftrec01FrameKind::SessionStart.to_u16(),
                        flags: 0, payload_len: 1, causal_frame_m64: [0x11; 32],
                    },
                    payload: vec![GFCBOR1_ZST_BYTE],
                },
                Gftrec01Frame {
                    header: Gftrec01FrameHeader {
                        seq_no: 1, frame_kind: Gftrec01FrameKind::ExtensionDiag(0x8001).to_u16(),
                        flags: 0, payload_len: 2, causal_frame_m64: [0x22; 32],
                    },
                    payload: vec![0x01, 0x02],
                },
            ],
            tail_chain_blake3: [0x99; 32],
        };
        let bytes = stream.encode().expect("encode gftrec01");
        assert_eq!(Gftrec01Stream::decode(&bytes), Ok(stream));
        assert_eq!(Gftrec01Stream::decode(&patch(&bytes, 0, b"X")), Err(WireError::BadMagic));
        assert_err!(Gftrec01Stream::decode(&patch(&bytes, GFTREC01_FILE_HEADER_BYTES, &5u64.to_le_bytes())),
            WireError::InvariantViolation(_));
        assert_err!(Gftrec01Stream::decode(&patch(&bytes, GFTREC01_FILE_HEADER_BYTES + 8, &0x000Du16.to_le_bytes())),
            WireError::InvalidEnum { .. });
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
        assert_err!(Gsp2Snapshot::decode(&patch(&bytes, 4, &1u16.to_le_bytes())),
            WireError::UnsupportedVersion { expected: 2, actual: 1 });
        assert_err!(Gsp2Snapshot::decode(&bytes[..bytes.len() - 1]), WireError::Truncated { .. });
    }

    #[test]
    fn gftspan1_roundtrip_and_rejections() {
        let table = Gftspan1Table { spans: vec![DebugSpan::new(0, 10).unwrap(), DebugSpan::new(10, 42).unwrap()] };
        let bytes = table.encode().expect("encode gftspan1");
        assert_eq!(Gftspan1Table::decode(&bytes), Ok(table));
        let bad = patch(&patch(&bytes, 16, &50u32.to_le_bytes()), 20, &10u32.to_le_bytes());
        assert_eq!(Gftspan1Table::decode(&bad), Err(WireError::InvalidSpan { start: 50, end: 10 }));
    }

    #[test]
    fn seams_s1_s2_s3_s4_roundtrip_and_rejections() {
        let port = Gfport1 {
            magic: GFPORT1_MAGIC, version: GFPORT1_VERSION,
            op_flags: GFPORT1_OP_FLAG_IDEMPOTENT_RETRY | GFPORT1_OP_FLAG_DETERMINISTIC_REPLAY,
            port_id: 7, op_id: 3, req_ptr: 0x1000, req_len: 16, resp_cap: 64, resp_ptr: 0x2000,
            resp_len: 8, budget_count: 2, budget_ptr: 0x3000, causal_seq: 99,
            outcome: Outcome4::ok(42), reserved_zero: 0,
        };
        let pbytes = port.to_le_bytes();
        assert_eq!(Gfport1::decode(&pbytes), Ok(port));
        assert_err!(Gfport1::decode(&patch(&pbytes, 6, &0x0008u16.to_le_bytes())), WireError::InvalidFlags { .. });

        let flags = BUDGET_FLAG_HARD_LIMIT | BUDGET_FLAG_MONOTONIC_STRICT;
        let b_before = BudgetEntryV1::new(BudgetResourceKind::CpuFuel, flags, 1000, 100);
        let b_after = BudgetEntryV1::new(BudgetResourceKind::CpuFuel, flags, 1000, 250);
        let b_over = BudgetEntryV1::new(BudgetResourceKind::CpuFuel, flags, 1000, 1001);
        assert!(b_before.validate_post_call(&b_after).is_ok());
        assert_eq!(BudgetEntryV1::decode(&b_before.to_le_bytes()), Ok(b_before));
        assert!(b_after.validate_post_call(&b_before).is_err());
        assert!(b_before.validate_post_call(&b_over).is_err());

        let ext = ExtCallFrame { ext_slot_id: 15, args: vec![1, 2, 3], out_lits: vec![4, 5] };
        assert_eq!(ExtCallFrame::decode(&ext.encode().expect("encode s3")), Ok(ext));
        let bad_ext = ExtCallFrame { ext_slot_id: 16, args: vec![], out_lits: vec![] };
        assert_err!(bad_ext.encode(), WireError::InvalidEnum { .. });
        assert!(validate_ext_mask(EXT_MASK_INTERVAL_PADE | EXT_MASK_AARA_LOG).is_ok());
        assert!(validate_ext_mask(0x0010).is_err());

        let sref = UpqSliceRef { ptr: 0xDEAD_0000, len: 64, elem_stride: 16 };
        assert_eq!(UpqSliceRef::decode(&sref.to_le_bytes()), Ok(sref));
        let d = UpqSliceRef::default();
        let view = UpqViewV1 {
            magic: UPQ_VIEW_V1_MAGIC, version: UPQ_VIEW_V1_VERSION, flags: 0,
            struct_size: UPQ_VIEW_V1_BYTES as u32, reserved_zero: 0, spine_epoch: 5, fn_def_id: 12,
            nodes: sref, ext_operands: d, block_spans: d, types: d, quant_weights: d,
            res_cons: d, debug_spans: d, proof_obls: d, unwind_edges: d, cov_hooks: d,
            reserved_ext: [0; 16],
        };
        let vbytes = view.to_le_bytes();
        assert_eq!(UpqViewV1::decode(&vbytes), Ok(view));
        assert_err!(UpqViewV1::decode(&patch(&vbytes, 200, &[0xFF])), WireError::NonZeroReserved { .. });
    }
}
