// SPDX-License-Identifier: MPL-2.0
//! Frozen wire protocol codecs and ABI seam layouts for Gift Core v1.0.
//! Bit-exact with `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` and `spec/machine/wire_protocols_v1.json`.
//! Zero external dependencies; `#![forbid(unsafe_code)]` (inherited from `lib.rs`).

use crate::hash::sha256;
use crate::module::UpqModule;
use crate::span::{DebugSpan, GFTSPAN1_MAGIC};
use crate::upq::{NodeId, UpqFunctionArena, UpqNode};
use core::fmt::{self, Write as _};
use core::mem::{align_of, offset_of, size_of};
use std::collections::BTreeMap;

// --- Common WireError & Zero-Copy WireCursor / WireWriter / WireCodec ---

/// Unified fail-closed error returned by all wire protocol encoders and decoders.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum WireError {
    Truncated {
        expected: usize,
        actual: usize,
    },
    TrailingBytes {
        extra: usize,
    },
    BadMagic,
    UnsupportedVersion {
        expected: u16,
        actual: u16,
    },
    NonZeroReserved {
        field: &'static str,
    },
    InvalidFlags {
        mask: u32,
        actual: u32,
    },
    InvalidEnum {
        field: &'static str,
        value: u32,
    },
    LengthMismatch {
        field: &'static str,
        expected: usize,
        actual: usize,
    },
    DosLimitExceeded {
        limit: &'static str,
        max: usize,
        actual: usize,
    },
    InvalidVarint(PrefixVarintError),
    InvalidCbor(&'static str),
    InvalidUtf8,
    InvalidSpan {
        start: u32,
        end: u32,
    },
    InvariantViolation(&'static str),
}
impl From<PrefixVarintError> for WireError {
    fn from(err: PrefixVarintError) -> Self {
        Self::InvalidVarint(err)
    }
}
impl std::error::Error for WireError {}
impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { expected, actual } => write!(
                f,
                "truncated wire input: expected {expected} bytes, got {actual}"
            ),
            Self::TrailingBytes { extra } => write!(f, "unexpected {extra} trailing byte(s)"),
            Self::BadMagic => f.write_str("invalid protocol magic header"),
            Self::UnsupportedVersion { expected, actual } => write!(
                f,
                "unsupported protocol version {actual} (expected {expected})"
            ),
            Self::NonZeroReserved { field } => write!(f, "non-zero reserved field `{field}`"),
            Self::InvalidFlags { mask, actual } => write!(
                f,
                "reserved flag bits set: 0x{actual:x} (reserved mask 0x{mask:x})"
            ),
            Self::InvalidEnum { field, value } => {
                write!(f, "invalid enum value {value} for `{field}`")
            }
            Self::LengthMismatch {
                field,
                expected,
                actual,
            } => write!(
                f,
                "length mismatch for `{field}`: expected {expected}, got {actual}"
            ),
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
fn check_min_len(input: &[u8], min_len: usize) -> Result<(), WireError> {
    if input.len() < min_len {
        Err(WireError::Truncated {
            expected: min_len,
            actual: input.len(),
        })
    } else {
        Ok(())
    }
}
const fn check_flags(actual: u32, mask: u32) -> Result<(), WireError> {
    if (actual & mask) != 0 {
        Err(WireError::InvalidFlags { mask, actual })
    } else {
        Ok(())
    }
}
const fn check_dos(limit: &'static str, actual: usize, max: usize) -> Result<(), WireError> {
    if actual > max {
        Err(WireError::DosLimitExceeded { limit, max, actual })
    } else {
        Ok(())
    }
}
const fn check_pow2_align(align: u32, msg: &'static str) -> Result<(), WireError> {
    if align == 0 || !align.is_power_of_two() {
        Err(WireError::InvariantViolation(msg))
    } else {
        Ok(())
    }
}
fn checked_table_len(count: u32, stride: usize, msg: &'static str) -> Result<usize, WireError> {
    (count as usize)
        .checked_mul(stride)
        .ok_or(WireError::InvariantViolation(msg))
}
fn decode_prefix<H>(
    input: &[u8],
    min_len: usize,
    hdr_len: usize,
    dec: fn(&[u8]) -> Result<H, WireError>,
) -> Result<(H, &[u8]), WireError> {
    check_min_len(input, min_len)?;
    Ok((dec(&input[..hdr_len])?, &input[hdr_len..]))
}
fn decode_chunks<T, const N: usize>(
    slice: &[u8],
    dec: fn(&[u8]) -> Result<T, WireError>,
) -> Result<Vec<T>, WireError> {
    slice
        .as_chunks::<N>()
        .0
        .iter()
        .map(|raw| dec(raw))
        .collect()
}

macro_rules! pub_consts {
    ($($ty:ty: $($name:ident = $val:expr),+ $(,)?;)+) => { $($(pub const $name: $ty = $val;)+)+ };
}
macro_rules! read_int {
    ($($fn:ident: $ty:ty => $conv:ident),+ $(,)?) => { $(fn $fn(&mut self) -> Result<$ty, WireError> { Ok(<$ty>::$conv(self.read_array()?)) })+ };
}

struct WireCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}
impl<'a> WireCursor<'a> {
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn exact(buf: &'a [u8], expected: usize) -> Result<Self, WireError> {
        check_exact_len(buf, expected)?;
        Ok(Self::new(buf))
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
        let mut a = [0u8; N];
        a.copy_from_slice(self.read_slice(N)?);
        Ok(a)
    }
    fn read_u8(&mut self) -> Result<u8, WireError> {
        Ok(self.read_array::<1>()?[0])
    }
    read_int!(read_u16_le: u16 => from_le_bytes, read_u32_le: u32 => from_le_bytes, read_u64_le: u64 => from_le_bytes,
              read_i64_le: i64 => from_le_bytes, read_u16_be: u16 => from_be_bytes, read_u32_be: u32 => from_be_bytes, read_u64_be: u64 => from_be_bytes);
    fn read_bool_byte(&mut self, field: &'static str) -> Result<bool, WireError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(WireError::InvalidEnum {
                field,
                value: u32::from(v),
            }),
        }
    }
    fn expect_magic<const N: usize>(&mut self, expected: [u8; N]) -> Result<[u8; N], WireError> {
        let m = self.read_array::<N>()?;
        if m != expected {
            Err(WireError::BadMagic)
        } else {
            Ok(m)
        }
    }
    fn expect_version(&mut self, expected: u16) -> Result<u16, WireError> {
        let actual = self.read_u16_le()?;
        if actual != expected {
            Err(WireError::UnsupportedVersion { expected, actual })
        } else {
            Ok(actual)
        }
    }
    fn read_flags<T: WireCodec + Into<u32> + Copy>(&mut self, mask: T) -> Result<T, WireError> {
        let f = T::read_le(self)?;
        check_flags(f.into(), mask.into())?;
        Ok(f)
    }
    fn expect_zero<T: WireCodec + PartialEq + Default>(
        &mut self,
        field: &'static str,
    ) -> Result<T, WireError> {
        let v = T::read_le(self)?;
        if v != T::default() {
            Err(WireError::NonZeroReserved { field })
        } else {
            Ok(v)
        }
    }
    fn expect_u32_eq(&mut self, expected: u32, field: &'static str) -> Result<u32, WireError> {
        let actual = self.read_u32_le()?;
        if actual != expected {
            Err(WireError::LengthMismatch {
                field,
                expected: expected as usize,
                actual: actual as usize,
            })
        } else {
            Ok(actual)
        }
    }
    fn read_enum_u16<T>(
        &mut self,
        parse: fn(u16) -> Result<T, WireError>,
    ) -> Result<u16, WireError> {
        let v = self.read_u16_le()?;
        let _ = parse(v)?;
        Ok(v)
    }
    fn read_u16_lt(&mut self, limit: u16, field: &'static str) -> Result<u16, WireError> {
        let v = self.read_u16_le()?;
        if v >= limit {
            Err(WireError::InvalidEnum {
                field,
                value: u32::from(v),
            })
        } else {
            Ok(v)
        }
    }
    fn read_pow2<T: WireCodec + Into<u32> + Copy>(
        &mut self,
        msg: &'static str,
    ) -> Result<T, WireError> {
        let v = T::read_le(self)?;
        check_pow2_align(v.into(), msg)?;
        Ok(v)
    }
    fn read_pv4(&mut self) -> Result<u32, WireError> {
        let (v, n) = decode_prefix_varint4(&self.buf[self.pos..])?;
        self.pos += n;
        Ok(v)
    }
    fn read_opt_pv4(&mut self, present: bool) -> Result<Option<u32>, WireError> {
        if present {
            Ok(Some(self.read_pv4()?))
        } else {
            Ok(None)
        }
    }
    fn read_pv4_vec_with<T>(
        &mut self,
        cap: usize,
        mut f: impl FnMut(&mut Self) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        let n = self.read_pv4()? as usize;
        let mut out = Vec::with_capacity(n.min(cap));
        for _ in 0..n {
            out.push(f(self)?);
        }
        Ok(out)
    }
    fn read_pv4_vec(&mut self, cap: usize) -> Result<Vec<u32>, WireError> {
        self.read_pv4_vec_with(cap, Self::read_pv4)
    }
    fn read_pv4_vec_checked(
        &mut self,
        cap: usize,
        mut check: impl FnMut(u32) -> Result<u32, WireError>,
    ) -> Result<Vec<u32>, WireError> {
        self.read_pv4_vec_with(cap, |c| check(c.read_pv4()?))
    }
    fn expect_eof(&self) -> Result<(), WireError> {
        let extra = self.remaining();
        if extra != 0 {
            Err(WireError::TrailingBytes { extra })
        } else {
            Ok(())
        }
    }
}

struct WireWriter<'a>(&'a mut Vec<u8>);
impl<'a> WireWriter<'a> {
    fn push_u8(&mut self, b: u8) {
        self.0.push(b);
    }
    fn push_bytes(&mut self, s: &[u8]) {
        self.0.extend_from_slice(s);
    }
    fn push_i64_le(&mut self, v: i64) {
        self.push_bytes(&v.to_le_bytes());
    }
    fn push_checked<T, const N: usize>(
        &mut self,
        raw: [u8; N],
        dec: fn(&[u8]) -> Result<T, WireError>,
    ) -> Result<(), WireError> {
        let _ = dec(&raw)?;
        self.push_bytes(&raw);
        Ok(())
    }
    fn push_pv4(&mut self, val: u32) -> Result<(), WireError> {
        let (buf, len) = encode_prefix_varint4(val)?;
        self.push_bytes(&buf[..len]);
        Ok(())
    }
    fn push_pv4s(&mut self, vals: &[u32]) -> Result<(), WireError> {
        for &v in vals {
            self.push_pv4(v)?;
        }
        Ok(())
    }
    fn push_tag_pv4s(&mut self, tag: u8, vals: &[u32]) -> Result<(), WireError> {
        self.push_u8(tag);
        self.push_pv4s(vals)
    }
    fn push_pv4_slice(&mut self, vals: &[u32]) -> Result<(), WireError> {
        self.push_pv4(vals.len() as u32)?;
        self.push_pv4s(vals)
    }
    fn push_checked_pv4_slice(
        &mut self,
        vals: &[u32],
        mut check: impl FnMut(u32) -> Result<u32, WireError>,
    ) -> Result<(), WireError> {
        for &v in vals {
            let _ = check(v)?;
        }
        self.push_pv4_slice(vals)
    }
    fn push_opt_pv4(
        &mut self,
        flag: bool,
        opt: Option<u32>,
        req: &'static str,
        forbid: &'static str,
    ) -> Result<(), WireError> {
        match (flag, opt) {
            (true, Some(v)) => self.push_pv4(v),
            (true, None) => Err(WireError::InvariantViolation(req)),
            (false, Some(_)) => Err(WireError::InvariantViolation(forbid)),
            (false, None) => Ok(()),
        }
    }
}

trait WireCodec: Sized {
    fn write_le(&self, buf: &mut [u8], pos: &mut usize);
    fn read_le(c: &mut WireCursor<'_>) -> Result<Self, WireError>;
}
fn write_at(buf: &mut [u8], pos: &mut usize, src: &[u8]) {
    let end = *pos + src.len();
    buf[*pos..end].copy_from_slice(src);
    *pos = end;
}
macro_rules! impl_wire_codec {
    ($($ty:ty => |$c:ident| $read:expr),+ $(,)?) => { $(
        impl WireCodec for $ty {
            fn write_le(&self, b: &mut [u8], p: &mut usize) { write_at(b, p, &self.to_le_bytes()); }
            fn read_le($c: &mut WireCursor<'_>) -> Result<Self, WireError> { $read }
        }
    )+ };
}
impl_wire_codec!(
    u16 => |c| c.read_u16_le(), u32 => |c| c.read_u32_le(), u64 => |c| c.read_u64_le(),
    Outcome4 => |c| Self::decode_strict(c.read_slice(OUTCOME4_BYTES)?),
    UpqSliceRef => |c| Self::decode(c.read_slice(UPQ_SLICE_REF_BYTES)?),
);
impl<const N: usize> WireCodec for [u8; N] {
    fn write_le(&self, b: &mut [u8], p: &mut usize) {
        write_at(b, p, self);
    }
    fn read_le(c: &mut WireCursor<'_>) -> Result<Self, WireError> {
        c.read_array()
    }
}

/// Table-driven fixed wire struct: emits `#[repr(C)]` struct, `to_le_bytes`/`decode`, and compile-time size/align/offset proofs.
macro_rules! wire_struct {
    (@r $c:expr;) => { WireCodec::read_le($c)? };
    (@r $c:expr; magic($e:expr)) => { $c.expect_magic($e)? };
    (@r $c:expr; ver($e:expr)) => { $c.expect_version($e)? };
    (@r $c:expr; flags($e:expr)) => { $c.read_flags($e)? };
    (@r $c:expr; zero($f:expr)) => { $c.expect_zero($f)? };
    (@r $c:expr; eq($e:expr, $f:expr)) => { $c.expect_u32_eq($e, $f)? };
    (@r $c:expr; enum16($t:ty)) => { $c.read_enum_u16(<$t>::from_u16)? };
    (@r $c:expr; lt($lim:expr, $f:expr)) => { $c.read_u16_lt($lim, $f)? };
    (@r $c:expr; pow2($m:expr)) => { $c.read_pow2($m)? };
    ($name:ident, size = $size:expr $(, align = $al:literal)? $(, derive($der:ident))?; $($off:expr => $field:ident: $ty:ty $(= $kind:ident($($arg:tt)*))?),+ $(,)?) => {
        #[repr(C $(, align($al))?)] #[derive(Debug, Copy, Clone, Eq, PartialEq, Hash $(, $der)?)]
        pub struct $name { $(pub $field: $ty,)+ }
        impl $name {
            #[must_use] pub fn to_le_bytes(&self) -> [u8; $size] {
                let mut out = [0u8; $size]; let mut pos = 0;
                $(WireCodec::write_le(&self.$field, &mut out, &mut pos);)+
                debug_assert_eq!(pos, $size); out
            }
            /// Decodes this fixed-size wire struct from `input`.
            ///
            /// # Errors
            ///
            /// Returns [`WireError`] if `input` has the wrong length or fails field validation.
            pub fn decode(input: &[u8]) -> Result<Self, WireError> {
                let mut c = WireCursor::exact(input, $size)?;
                Ok(Self { $($field: wire_struct!(@r &mut c; $($kind($($arg)*))?)),+ })
            }
        }
        const _: () = { assert!(size_of::<$name>() == $size); $(assert!(align_of::<$name>() == $al);)? $(assert!(offset_of!($name, $field) == $off);)+ };
    };
}

macro_rules! wire_enum {
    ($name:ident, $field:literal; $($var:ident = $val:expr),+ $(,)?) => {
        #[repr(u16)] #[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
        pub enum $name { $($var = $val),+ }
        impl $name {
            /// Converts a raw `u16` discriminant into this enum variant.
            ///
            /// # Errors
            ///
            /// Returns [`WireError::InvalidEnum`] if `v` does not match a defined variant.
            pub const fn from_u16(v: u16) -> Result<Self, WireError> {
                match v { $($val => Ok(Self::$var),)+ _ => Err(WireError::InvalidEnum { field: $field, value: v as u32 }) }
            }
        }
    };
    ($name:ident, $field:literal, $ext:ident; $($var:ident = $val:expr),+ $(,)?) => {
        #[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
        pub enum $name { $($var,)+ $ext(u16) }
        impl $name {
            /// Converts a raw `u16` discriminant into a known or extension enum variant.
            ///
            /// # Errors
            ///
            /// Returns [`WireError::InvalidEnum`] if `v` is neither a defined variant nor in `0x8000..=0xFFFF`.
            #[must_use] pub const fn to_u16(self) -> u16 { match self { $(Self::$var => $val,)+ Self::$ext(v) => v } }
            pub const fn from_u16(v: u16) -> Result<Self, WireError> {
                match v { $($val => Ok(Self::$var),)+ 0x8000..=0xFFFF => Ok(Self::$ext(v)), _ => Err(WireError::InvalidEnum { field: $field, value: v as u32 }) }
            }
        }
    };
}

// --- 1. GFABI1 Outcome4 (24B, align 8) ---

pub const OUTCOME4_BYTES: usize = 24;

#[repr(u8)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum OutcomeTag {
    Ok = 0,
    Fail = 1,
    Cancel = 2,
    Halt = 3,
}
impl OutcomeTag {
    /// Decodes an [`OutcomeTag`] from a raw byte, failing closed to [`OutcomeTag::Halt`] for unknown tags.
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
    pub tag: u8,
    pub pad0: [u8; 7],
    pub code_or_meta: u64,
    pub payload_or_ptr: u64,
}
impl Outcome4 {
    pub_consts! { u8: TAG_OK = 0, TAG_FAIL = 1, TAG_CANCEL = 2, TAG_HALT = 3; u64: HALT_CODE_MALFORMED_ABI = 0xFFFF_0001; }
    /// Constructs an `Ok` [`Outcome4`] envelope carrying `payload_or_ptr`.
    #[must_use]
    pub const fn ok(payload_or_ptr: u64) -> Self {
        Self {
            tag: Self::TAG_OK,
            pad0: [0; 7],
            code_or_meta: 0,
            payload_or_ptr,
        }
    }
    /// Constructs a `Fail` [`Outcome4`] envelope with `code_or_meta` and `payload_or_ptr`.
    #[must_use]
    pub const fn fail(code_or_meta: u64, payload_or_ptr: u64) -> Self {
        Self {
            tag: Self::TAG_FAIL,
            pad0: [0; 7],
            code_or_meta,
            payload_or_ptr,
        }
    }
    /// Constructs a `Cancel` [`Outcome4`] envelope with `code_or_meta`.
    #[must_use]
    pub const fn cancel(code_or_meta: u64) -> Self {
        Self {
            tag: Self::TAG_CANCEL,
            pad0: [0; 7],
            code_or_meta,
            payload_or_ptr: 0,
        }
    }
    /// Constructs a `Halt` [`Outcome4`] envelope with `code_or_meta`.
    #[must_use]
    pub const fn halt(code_or_meta: u64) -> Self {
        Self {
            tag: Self::TAG_HALT,
            pad0: [0; 7],
            code_or_meta,
            payload_or_ptr: 0,
        }
    }
    /// Validates an [`Outcome4`] envelope, failing closed to `Halt` if `tag >= 4` or `pad0` is non-zero.
    #[must_use]
    pub const fn from_raw_fail_closed(raw: Self) -> Self {
        if raw.tag < 4 && matches!(raw.pad0, [0, 0, 0, 0, 0, 0, 0]) {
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
    /// Serializes this [`Outcome4`] envelope into canonical 24-byte little-endian layout.
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 24] {
        let (c, p, d) = (
            self.code_or_meta.to_le_bytes(),
            self.payload_or_ptr.to_le_bytes(),
            self.pad0,
        );
        [
            self.tag, d[0], d[1], d[2], d[3], d[4], d[5], d[6], c[0], c[1], c[2], c[3], c[4], c[5],
            c[6], c[7], p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7],
        ]
    }
    /// Deserializes an [`Outcome4`] from 24 little-endian bytes, failing closed on malformed fields.
    #[must_use]
    pub const fn from_le_bytes_fail_closed(b: [u8; 24]) -> Self {
        Self::from_raw_fail_closed(Self {
            tag: b[0],
            pad0: [b[1], b[2], b[3], b[4], b[5], b[6], b[7]],
            code_or_meta: u64::from_le_bytes([
                b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15],
            ]),
            payload_or_ptr: u64::from_le_bytes([
                b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23],
            ]),
        })
    }
    /// Strictly decodes an [`Outcome4`] envelope from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if `input.len() != 24`, `tag >= 4`, or `pad0` is non-zero.
    pub fn decode_strict(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::exact(input, OUTCOME4_BYTES)?;
        let tag = c.read_u8()?;
        if tag >= 4 {
            return Err(WireError::InvalidEnum {
                field: "Outcome4.tag",
                value: u32::from(tag),
            });
        }
        Ok(Self {
            tag,
            pad0: c.expect_zero::<[u8; 7]>("Outcome4.pad0")?,
            code_or_meta: c.read_u64_le()?,
            payload_or_ptr: c.read_u64_le()?,
        })
    }
}

// --- 2. PrefixVarint-4 (Little-Endian LSB-Tag) ---

pub const PREFIX_VARINT4_MAX: u32 = 0x0FFF_FFFF;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum PrefixVarintError {
    ValueOutOfRange,
    UnexpectedEof,
    InvalidLowNibbleZero,
    Overlong,
}

/// Encodes a `u32` into 1..=4-byte prefix-varint4 format and returns `(bytes, len)`.
///
/// # Errors
///
/// Returns [`PrefixVarintError::ValueOutOfRange`] if `val > PREFIX_VARINT4_MAX`.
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
/// Decodes a prefix-varint4 value from `input` and returns `(value, bytes_read)`.
///
/// # Errors
///
/// Returns [`PrefixVarintError`] on empty/truncated input, zero low nibble, or overlong encoding.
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
    if val < [0, 0x80, 0x4000, 0x20_0000][len - 1] {
        Err(PrefixVarintError::Overlong)
    } else {
        Ok((val, len))
    }
}

// --- 3. GFC3-v1 Raw (48B Header + 3-Section DAG / Clauses / 8-Opcode Stream) ---

pub_consts! {
    [u8; 8]: GFC3_RAW_MAGIC = *b"GFC3RAW\0";
    &[u8; 8]: GFC3_DST_CERT = b"GFC3-v1\0", GFC3_DST_VC = b"GFC3-VC\0";
    u8: GFC3_CLAUSE_FLAG_IS_PREMISE = 0x01, GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK = 0xFE, GFC3_OP_EXT_CALL = 0b110, EXT_CALL_MAX_SLOT_ID = 15;
    u16: GFC3_RAW_VERSION = 1, GFC3_FLAG_REQ_ANTI_TAUT = 0x0001, GFC3_FLAG_RESERVED_ZERO_MASK = 0xFFFE,
         EXT_MASK_INTERVAL_PADE = 1 << 0, EXT_MASK_POLYCONE_SOS = 1 << 1, EXT_MASK_LYAPUNOV_CBF = 1 << 2,
         EXT_MASK_AARA_LOG = 1 << 3, EXT_MASK_RESERVED_ZERO_MASK = 0xFFF0;
    u32: GFC3_RAW_MAX_PAYLOAD_LEN = 67_108_864;
    u64: GFC3_QUOTA_MULTIPLIER = 16;
    usize: GFC3_RAW_HEADER_BYTES = 48, GFC3_MAX_TERMS = 262_144, GFC3_MAX_CLAUSES = 131_072, GFC3_MAX_STEPS = 524_288;
}
/// Validates that no reserved bits are set in an extension mask.
///
/// # Errors
///
/// Returns [`WireError::InvalidFlags`] if any reserved bit in `mask` is non-zero.
pub const fn validate_ext_mask(mask: u16) -> Result<(), WireError> {
    check_flags(mask as u32, EXT_MASK_RESERVED_ZERO_MASK as u32)
}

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
    /// Constructs a [`Gfc3RawHeader`] with canonical magic and version.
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
    /// Validates the header magic, version, reserved flags, and payload length bounds.
    ///
    /// # Errors
    ///
    /// Returns [`Gfc3HeaderError`] if magic, version, reserved flags, or `payload_len` are invalid.
    pub const fn validate(&self) -> Result<(), Gfc3HeaderError> {
        let [b'G', b'F', b'C', b'3', b'R', b'A', b'W', 0] = self.magic else {
            return Err(Gfc3HeaderError::BadMagic);
        };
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
    /// Returns `true` if `GFC3_FLAG_REQ_ANTI_TAUT` is set.
    #[must_use]
    pub const fn requires_anti_taut(&self) -> bool {
        (self.flags & GFC3_FLAG_REQ_ANTI_TAUT) != 0
    }
    /// Computes the deterministic verification step quota for this certificate header.
    #[must_use]
    pub const fn step_quota(&self) -> u64 {
        GFC3_QUOTA_MULTIPLIER * (GFC3_RAW_HEADER_BYTES as u64 + self.payload_len as u64)
    }
    /// Serializes this [`Gfc3RawHeader`] into canonical 48-byte little-endian layout.
    #[must_use]
    pub const fn to_le_bytes(&self) -> [u8; GFC3_RAW_HEADER_BYTES] {
        let mut out = [0u8; GFC3_RAW_HEADER_BYTES];
        let (v, fl, pl) = (
            self.version.to_le_bytes(),
            self.flags.to_le_bytes(),
            self.payload_len.to_le_bytes(),
        );
        let mut i = 0;
        while i < 8 {
            out[i] = self.magic[i];
            i += 1;
        }
        (
            out[8], out[9], out[10], out[11], out[12], out[13], out[14], out[15],
        ) = (v[0], v[1], fl[0], fl[1], pl[0], pl[1], pl[2], pl[3]);
        let mut j = 0;
        while j < 32 {
            out[16 + j] = self.target_sha256[j];
            j += 1;
        }
        out
    }
    /// Deserializes a [`Gfc3RawHeader`] from 48 little-endian bytes without validating invariants.
    #[must_use]
    pub const fn from_le_bytes(b: &[u8; GFC3_RAW_HEADER_BYTES]) -> Self {
        let mut target_sha256 = [0u8; 32];
        let mut j = 0;
        while j < 32 {
            target_sha256[j] = b[16 + j];
            j += 1;
        }
        Self {
            magic: [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]],
            version: u16::from_le_bytes([b[8], b[9]]),
            flags: u16::from_le_bytes([b[10], b[11]]),
            payload_len: u32::from_le_bytes([b[12], b[13], b[14], b[15]]),
            target_sha256,
        }
    }
    /// Decodes and validates a [`Gfc3RawHeader`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if `input` has the wrong length or fails header invariant checks.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let hdr =
            Self::from_le_bytes(&WireCursor::exact(input, GFC3_RAW_HEADER_BYTES)?.read_array()?);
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
            Err(Gfc3HeaderError::EmptyPayload) => Err(WireError::InvariantViolation(
                "GFC3 payload_len must be > 0",
            )),
            Err(Gfc3HeaderError::PayloadTooLarge) => Err(WireError::DosLimitExceeded {
                limit: "GFC3.payload_len",
                max: GFC3_RAW_MAX_PAYLOAD_LEN as usize,
                actual: hdr.payload_len as usize,
            }),
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3Term {
    BoolConst(bool),
    I256Const([u8; 32]),
    I64Const(i64),
    Var {
        sort: u8,
        sym_id: u32,
    },
    Not(u32),
    Eq(u32, u32),
    Le(u32, u32),
    Add(u32, u32),
    MulConst {
        coeff_le: [u8; 32],
        a: u32,
    },
    App {
        fn_id: u32,
        args: Vec<u32>,
    },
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
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3Clause {
    pub flags: u8,
    pub lits: Vec<u32>,
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Gfc3AntiTautVal {
    Bool(bool),
    I256([u8; 32]),
    I64(i64),
    AdtCtorTag(u32),
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3AntiTautAssign {
    pub var_term_id: u32,
    pub value: Gfc3AntiTautVal,
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct ExtCallFrame {
    pub ext_slot_id: u8,
    pub args: Vec<u8>,
    pub out_lits: Vec<u32>,
}
impl ExtCallFrame {
    /// Encodes this [`ExtCallFrame`] into canonical wire bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if `ext_slot_id` exceeds `EXT_CALL_MAX_SLOT_ID` or varint encoding fails.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut out = Vec::new();
        self.encode_into(&mut out)?;
        Ok(out)
    }
    /// Appends the canonical wire encoding of this [`ExtCallFrame`] into `out`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if `ext_slot_id` exceeds `EXT_CALL_MAX_SLOT_ID` or varint encoding fails.
    pub fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), WireError> {
        if self.ext_slot_id > EXT_CALL_MAX_SLOT_ID {
            return Err(WireError::InvalidEnum {
                field: "ExtCallFrame.ext_slot_id",
                value: u32::from(self.ext_slot_id),
            });
        }
        let mut w = WireWriter(out);
        w.push_u8((GFC3_OP_EXT_CALL << 5) | self.ext_slot_id);
        w.push_pv4(self.args.len() as u32)?;
        w.push_bytes(&self.args);
        w.push_pv4_slice(&self.out_lits)
    }
    /// Decodes an [`ExtCallFrame`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on invalid opcode, truncated input, trailing bytes, or DoS limit violation.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let mut c = WireCursor::new(input);
        let tag = c.read_u8()?;
        let (op, sub5) = (tag >> 5, tag & 0x1F);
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
    fn decode_body(c: &mut WireCursor<'_>, sub5: u8) -> Result<Self, WireError> {
        if sub5 > EXT_CALL_MAX_SLOT_ID {
            return Err(WireError::InvalidEnum {
                field: "ExtCallFrame.ext_slot_id",
                value: u32::from(sub5),
            });
        }
        let arg_len = c.read_pv4()? as usize;
        Ok(Self {
            ext_slot_id: sub5,
            args: c.read_slice(arg_len)?.to_vec(),
            out_lits: c.read_pv4_vec(1024)?,
        })
    }
}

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
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3Payload {
    pub terms: Vec<Gfc3Term>,
    pub clauses: Vec<Gfc3Clause>,
    pub steps: Vec<Gfc3Step>,
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfc3RawCert {
    pub header: Gfc3RawHeader,
    pub payload: Gfc3Payload,
}

const fn check_dag_child(child: u32, node_id: usize) -> Result<u32, WireError> {
    if (child as usize) >= node_id {
        Err(WireError::InvariantViolation(
            "GFC3 term DAG child_id must be < node_id",
        ))
    } else {
        Ok(child)
    }
}
const fn check_clause_lit(lit: u32, term_count: usize) -> Result<u32, WireError> {
    if (lit >> 1) as usize >= term_count {
        Err(WireError::InvariantViolation(
            "GFC3 clause literal references out-of-range term_id",
        ))
    } else {
        Ok(lit)
    }
}
const fn check_var_sort(sort: u8) -> Result<u8, WireError> {
    if sort > 2 {
        Err(WireError::InvalidEnum {
            field: "Gfc3Term.Var.sort",
            value: sort as u32,
        })
    } else {
        Ok(sort)
    }
}

impl Gfc3Payload {
    /// Encodes this [`Gfc3Payload`] into canonical `GFC3RAW` payload bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if term/clause/step counts exceed DoS limits, DAG order is violated, or a field is invalid.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        check_dos("GFC3.term_count", self.terms.len(), GFC3_MAX_TERMS)?;
        check_dos(
            "GFC3.input_clause_count",
            self.clauses.len(),
            GFC3_MAX_CLAUSES,
        )?;
        check_dos("GFC3.step_count", self.steps.len(), GFC3_MAX_STEPS)?;
        let (mut out, term_len) = (Vec::new(), self.terms.len());
        let mut w = WireWriter(&mut out);
        w.push_pv4(term_len as u32)?;
        for (id, term) in self.terms.iter().enumerate() {
            match term {
                Gfc3Term::BoolConst(v) => w.push_bytes(&[0x00, u8::from(*v)]),
                Gfc3Term::I256Const(b) => {
                    w.push_u8(0x01);
                    w.push_bytes(b);
                }
                Gfc3Term::I64Const(v) => {
                    w.push_u8(0x02);
                    w.push_i64_le(*v);
                }
                Gfc3Term::Var { sort, sym_id } => {
                    check_var_sort(*sort)?;
                    w.push_bytes(&[0x03, *sort]);
                    w.push_pv4(*sym_id)?;
                }
                Gfc3Term::Not(a) => {
                    check_dag_child(*a, id)?;
                    w.push_tag_pv4s(0x04, &[*a])?;
                }
                Gfc3Term::Eq(a, b) | Gfc3Term::Le(a, b) | Gfc3Term::Add(a, b) => {
                    check_dag_child(*a, id)?;
                    check_dag_child(*b, id)?;
                    w.push_tag_pv4s(
                        match term {
                            Gfc3Term::Eq(..) => 0x05,
                            Gfc3Term::Le(..) => 0x06,
                            _ => 0x07,
                        },
                        &[*a, *b],
                    )?;
                }
                Gfc3Term::MulConst { coeff_le, a } => {
                    check_dag_child(*a, id)?;
                    w.push_u8(0x08);
                    w.push_bytes(coeff_le);
                    w.push_pv4(*a)?;
                }
                Gfc3Term::App { fn_id, args } => {
                    w.push_tag_pv4s(0x09, &[*fn_id])?;
                    w.push_checked_pv4_slice(args, |a| check_dag_child(a, id))?;
                }
                Gfc3Term::AdtCtor {
                    type_id,
                    ctor_tag,
                    fields,
                } => {
                    w.push_tag_pv4s(0x0A, &[*type_id, *ctor_tag])?;
                    w.push_checked_pv4_slice(fields, |f| check_dag_child(f, id))?;
                }
                Gfc3Term::AdtProj {
                    ctor_tag,
                    field_idx,
                    arg,
                } => {
                    check_dag_child(*arg, id)?;
                    w.push_tag_pv4s(0x0B, &[*ctor_tag, *field_idx, *arg])?;
                }
            }
        }
        w.push_pv4(self.clauses.len() as u32)?;
        for clause in &self.clauses {
            check_flags(
                u32::from(clause.flags),
                u32::from(GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK),
            )?;
            w.push_u8(clause.flags);
            w.push_checked_pv4_slice(&clause.lits, |lit| check_clause_lit(lit, term_len))?;
        }
        for step in &self.steps {
            match step {
                Gfc3Step::RupAdd { lits, hints } => {
                    w.push_u8(0b000 << 5);
                    w.push_pv4_slice(lits)?;
                    w.push_pv4_slice(hints)?;
                }
                Gfc3Step::EqChain {
                    is_cong,
                    target_eq_term,
                    hops,
                } => {
                    w.push_tag_pv4s((0b001 << 5) | u8::from(*is_cong), &[*target_eq_term])?;
                    w.push_pv4_slice(hops)?;
                }
                Gfc3Step::AdtRule {
                    is_inject,
                    lhs_term,
                    rhs_term,
                    field_idx,
                } => {
                    w.push_tag_pv4s((0b010 << 5) | u8::from(*is_inject), &[*lhs_term, *rhs_term])?;
                    w.push_opt_pv4(
                        *is_inject,
                        *field_idx,
                        "ADT_RULE INJECT requires field_idx",
                        "ADT_RULE DISJOINT forbids field_idx",
                    )?;
                }
                Gfc3Step::FarkasI256 {
                    derive_le,
                    pairs,
                    out_le_term,
                } => {
                    w.push_tag_pv4s((0b011 << 5) | u8::from(*derive_le), &[pairs.len() as u32])?;
                    for (cid, coeff) in pairs {
                        w.push_pv4(*cid)?;
                        w.push_bytes(coeff);
                    }
                    w.push_opt_pv4(
                        *derive_le,
                        *out_le_term,
                        "FARKAS_I256 DERIVE_LE requires out_le_term",
                        "FARKAS_I256 DERIVE_EMPTY forbids out_le_term",
                    )?;
                }
                Gfc3Step::AntiTaut { assigns } => {
                    w.push_tag_pv4s(0b100 << 5, &[assigns.len() as u32])?;
                    for a in assigns {
                        w.push_pv4(a.var_term_id)?;
                        match &a.value {
                            Gfc3AntiTautVal::Bool(b) => w.push_bytes(&[0, u8::from(*b)]),
                            Gfc3AntiTautVal::I256(b) => {
                                w.push_u8(1);
                                w.push_bytes(b);
                            }
                            Gfc3AntiTautVal::I64(v) => {
                                w.push_u8(2);
                                w.push_i64_le(*v);
                            }
                            Gfc3AntiTautVal::AdtCtorTag(t) => w.push_tag_pv4s(3, &[*t])?,
                        }
                    }
                }
                Gfc3Step::Del { clause_ids } => {
                    w.push_u8(0b101 << 5);
                    w.push_pv4_slice(clause_ids)?;
                }
                Gfc3Step::ExtCall(frame) => frame.encode_into(w.0)?,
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
                    w.push_u8((0b111 << 5) | *res_mask_3b);
                    w.push_pv4_slice(in_terms)?;
                    w.push_pv4_slice(out_terms)?;
                    w.push_pv4s(&[*budget_term, *proof_clause_id])?;
                }
            }
        }
        Ok(out)
    }
    /// Decodes a [`Gfc3Payload`] from `input`, enforcing DAG ordering and DoS bounds.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on truncated/trailing bytes, invalid tags, DAG violations, or DoS limit exceeded.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        check_dos(
            "GFC3.payload_len",
            input.len(),
            GFC3_RAW_MAX_PAYLOAD_LEN as usize,
        )?;
        let mut c = WireCursor::new(input);
        let term_count = c.read_pv4()? as usize;
        check_dos("GFC3.term_count", term_count, GFC3_MAX_TERMS)?;
        let mut terms = Vec::with_capacity(term_count.min(4096));
        for id in 0..term_count {
            let child = |c: &mut WireCursor<'_>| check_dag_child(c.read_pv4()?, id);
            terms.push(match c.read_u8()? {
                0x00 => Gfc3Term::BoolConst(c.read_bool_byte("Gfc3Term.BoolConst")?),
                0x01 => Gfc3Term::I256Const(c.read_array()?),
                0x02 => Gfc3Term::I64Const(c.read_i64_le()?),
                0x03 => Gfc3Term::Var {
                    sort: check_var_sort(c.read_u8()?)?,
                    sym_id: c.read_pv4()?,
                },
                0x04 => Gfc3Term::Not(child(&mut c)?),
                0x05 => Gfc3Term::Eq(child(&mut c)?, child(&mut c)?),
                0x06 => Gfc3Term::Le(child(&mut c)?, child(&mut c)?),
                0x07 => Gfc3Term::Add(child(&mut c)?, child(&mut c)?),
                0x08 => Gfc3Term::MulConst {
                    coeff_le: c.read_array()?,
                    a: child(&mut c)?,
                },
                0x09 => Gfc3Term::App {
                    fn_id: c.read_pv4()?,
                    args: c.read_pv4_vec_checked(256, |a| check_dag_child(a, id))?,
                },
                0x0A => Gfc3Term::AdtCtor {
                    type_id: c.read_pv4()?,
                    ctor_tag: c.read_pv4()?,
                    fields: c.read_pv4_vec_checked(256, |a| check_dag_child(a, id))?,
                },
                0x0B => Gfc3Term::AdtProj {
                    ctor_tag: c.read_pv4()?,
                    field_idx: c.read_pv4()?,
                    arg: child(&mut c)?,
                },
                other => {
                    return Err(WireError::InvalidEnum {
                        field: "Gfc3Term.tag",
                        value: u32::from(other),
                    });
                }
            });
        }
        let clause_count = c.read_pv4()? as usize;
        check_dos("GFC3.input_clause_count", clause_count, GFC3_MAX_CLAUSES)?;
        let mut clauses = Vec::with_capacity(clause_count.min(4096));
        for _ in 0..clause_count {
            let flags = c.read_u8()?;
            check_flags(
                u32::from(flags),
                u32::from(GFC3_CLAUSE_FLAG_RESERVED_ZERO_MASK),
            )?;
            clauses.push(Gfc3Clause {
                flags,
                lits: c.read_pv4_vec_checked(256, |lit| check_clause_lit(lit, term_count))?,
            });
        }
        let mut steps = Vec::new();
        while c.remaining() > 0 {
            check_dos("GFC3.step_count", steps.len() + 1, GFC3_MAX_STEPS)?;
            let tag = c.read_u8()?;
            let (op, sub5) = (tag >> 5, tag & 0x1F);
            let flag_bit = |mask| check_flags(u32::from(sub5), mask).map(|()| (sub5 & 1) != 0);
            steps.push(match op {
                0b000 => {
                    flag_bit(0x1F)?;
                    Gfc3Step::RupAdd {
                        lits: c.read_pv4_vec(256)?,
                        hints: c.read_pv4_vec(256)?,
                    }
                }
                0b001 => Gfc3Step::EqChain {
                    is_cong: flag_bit(0x1E)?,
                    target_eq_term: c.read_pv4()?,
                    hops: c.read_pv4_vec(256)?,
                },
                0b010 => {
                    let is_inject = flag_bit(0x1E)?;
                    Gfc3Step::AdtRule {
                        is_inject,
                        lhs_term: c.read_pv4()?,
                        rhs_term: c.read_pv4()?,
                        field_idx: c.read_opt_pv4(is_inject)?,
                    }
                }
                0b011 => {
                    let derive_le = flag_bit(0x1E)?;
                    let pairs =
                        c.read_pv4_vec_with(256, |c| Ok((c.read_pv4()?, c.read_array()?)))?;
                    Gfc3Step::FarkasI256 {
                        derive_le,
                        pairs,
                        out_le_term: c.read_opt_pv4(derive_le)?,
                    }
                }
                0b100 => {
                    flag_bit(0x1F)?;
                    let assigns = c.read_pv4_vec_with(256, |c| {
                        let var_term_id = c.read_pv4()?;
                        let value = match c.read_u8()? {
                            0 => Gfc3AntiTautVal::Bool(c.read_bool_byte("AntiTaut.Bool")?),
                            1 => Gfc3AntiTautVal::I256(c.read_array()?),
                            2 => Gfc3AntiTautVal::I64(c.read_i64_le()?),
                            3 => Gfc3AntiTautVal::AdtCtorTag(c.read_pv4()?),
                            other => {
                                return Err(WireError::InvalidEnum {
                                    field: "AntiTaut.val_kind",
                                    value: u32::from(other),
                                });
                            }
                        };
                        Ok(Gfc3AntiTautAssign { var_term_id, value })
                    })?;
                    Gfc3Step::AntiTaut { assigns }
                }
                0b101 => {
                    flag_bit(0x1F)?;
                    Gfc3Step::Del {
                        clause_ids: c.read_pv4_vec(256)?,
                    }
                }
                0b110 => Gfc3Step::ExtCall(ExtCallFrame::decode_body(&mut c, sub5)?),
                0b111 => {
                    if (sub5 & 0x18) != 0 || (sub5 & 0x07) == 0 {
                        return Err(WireError::InvalidFlags {
                            mask: 0x18,
                            actual: u32::from(sub5),
                        });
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
            });
        }
        Ok(Self {
            terms,
            clauses,
            steps,
        })
    }
}
impl Gfc3RawCert {
    /// Encodes this [`Gfc3RawCert`] (48-byte header followed by canonical payload) into bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if the payload is empty, exceeds `GFC3_RAW_MAX_PAYLOAD_LEN`, or fails encoding.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let payload_bytes = self.payload.encode()?;
        if payload_bytes.is_empty() {
            return Err(WireError::InvariantViolation(
                "GFC3 payload must be non-empty",
            ));
        }
        check_dos(
            "GFC3.payload_len",
            payload_bytes.len(),
            GFC3_RAW_MAX_PAYLOAD_LEN as usize,
        )?;
        let mut hdr = self.header;
        hdr.payload_len = payload_bytes.len() as u32;
        let mut out = Vec::with_capacity(GFC3_RAW_HEADER_BYTES + payload_bytes.len());
        let mut w = WireWriter(&mut out);
        w.push_checked(hdr.to_le_bytes(), Gfc3RawHeader::decode)?;
        w.push_bytes(&payload_bytes);
        Ok(out)
    }
    /// Decodes and validates a complete [`Gfc3RawCert`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on header validation failure, length mismatch, or malformed payload.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let (header, rest) = decode_prefix(
            input,
            GFC3_RAW_HEADER_BYTES,
            GFC3_RAW_HEADER_BYTES,
            Gfc3RawHeader::decode,
        )?;
        check_exact_len(input, GFC3_RAW_HEADER_BYTES + header.payload_len as usize)?;
        Ok(Self {
            header,
            payload: Gfc3Payload::decode(rest)?,
        })
    }
}

// --- 4. GFUPQ1 (64B Header + 10 x 16B Section Directory) ---

pub_consts! {
    [u8; 8]: GFUPQ1_MAGIC = *b"GFUPQ1\0\0";
    u16: GFUPQ1_VERSION = 1;
    u32: GFUPQ1_SECTION_COUNT = 10;
    usize: GFUPQ1_HEADER_BYTES = 64, GFUPQ1_SECTION_ENTRY_BYTES = 16;
}
wire_struct!(Gfupq1Header, size = GFUPQ1_HEADER_BYTES;
    0 => magic: [u8; 8] = magic(GFUPQ1_MAGIC), 8 => version: u16 = ver(GFUPQ1_VERSION), 10 => flags: u16 = flags(0xFFFF),
    12 => section_count: u32 = eq(GFUPQ1_SECTION_COUNT, "GFUPQ1.section_count"), 16 => spine_epoch: u64,
    24 => fn_def_id: u64, 32 => content_sha256: [u8; 32],
);
impl Gfupq1Header {
    /// Constructs a [`Gfupq1Header`] for the given epoch, function ID, and content hash.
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
}
wire_struct!(Gfupq1SectionEntry, size = GFUPQ1_SECTION_ENTRY_BYTES, derive(Default);
    0 => section_kind: u16 = lt(GFUPQ1_SECTION_COUNT as u16, "GFUPQ1_section_entry.section_kind"),
    2 => elem_align: u16 = pow2("GFUPQ1_section_entry.elem_align must be power of two"),
    4 => elem_count: u32, 8 => byte_offset: u32, 12 => byte_len: u32,
);
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfupq1File {
    pub header: Gfupq1Header,
    pub sections: [Gfupq1SectionEntry; 10],
    pub payload: Vec<u8>,
}
impl Gfupq1File {
    pub const PAYLOAD_BASE_OFFSET: usize =
        GFUPQ1_HEADER_BYTES + (GFUPQ1_SECTION_COUNT as usize) * GFUPQ1_SECTION_ENTRY_BYTES;
    /// Encodes this [`Gfupq1File`] into canonical `GFUPQ1` binary bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if section 0 alignment is not 16 or header/directory validation fails.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        if self.sections[0].elem_align != 16 {
            return Err(WireError::InvariantViolation(
                "GFUPQ1 section 0 (UpqNode) requires elem_align == 16",
            ));
        }
        let mut out = Vec::with_capacity(Self::PAYLOAD_BASE_OFFSET + self.payload.len());
        let mut w = WireWriter(&mut out);
        w.push_checked(self.header.to_le_bytes(), Gfupq1Header::decode)?;
        for sec in &self.sections {
            w.push_checked(sec.to_le_bytes(), Gfupq1SectionEntry::decode)?;
        }
        w.push_bytes(&self.payload);
        Ok(out)
    }
    /// Decodes and validates a [`Gfupq1File`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on header/directory errors, out-of-order sections, or out-of-bounds offsets.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let (header, rest) = decode_prefix(
            input,
            Self::PAYLOAD_BASE_OFFSET,
            GFUPQ1_HEADER_BYTES,
            Gfupq1Header::decode,
        )?;
        let (mut sections, dir_len) = (
            [Gfupq1SectionEntry::default(); 10],
            Self::PAYLOAD_BASE_OFFSET - GFUPQ1_HEADER_BYTES,
        );
        for (i, (slot, raw)) in sections
            .iter_mut()
            .zip(rest[..dir_len].as_chunks::<GFUPQ1_SECTION_ENTRY_BYTES>().0)
            .enumerate()
        {
            *slot = Gfupq1SectionEntry::decode(raw)?;
            if slot.section_kind != i as u16 {
                return Err(WireError::InvariantViolation(
                    "GFUPQ1 section directory must be ordered 0..=9",
                ));
            }
            let end = (slot.byte_offset as usize)
                .checked_add(slot.byte_len as usize)
                .ok_or(WireError::InvariantViolation(
                    "GFUPQ1 section offset overflow",
                ))?;
            if slot.byte_len > 0
                && ((slot.byte_offset as usize) < Self::PAYLOAD_BASE_OFFSET || end > input.len())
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
        Ok(Self {
            header,
            sections,
            payload: rest[dir_len..].to_vec(),
        })
    }
}

// --- 5. GFI2-GUA (256B Header + 144B Slot + 64B Import) & GFI2-PRIV (48B) ---

pub_consts! {
    [u8; 8]: GFI2_GUA_MAGIC = *b"GFI2GUA\0", GFI2_PRIV_MAGIC = *b"GFI2PRV\0";
    u16: GFI2_GUA_VERSION = 2, GFI2_GUA_ABI_EPOCH = 1;
    u32: GFI2_FLAG_HAS_PRIV_TRAILER = 1 << 0, GFI2_FLAG_HAS_GFABI1_EXPORTS = 1 << 1, GFI2_FLAG_HAS_EPOCH_LENS = 1 << 2, GFI2_FLAG_RESERVED_ZERO_MASK = 0xFFFF_FFF8;
    usize: GFI2_GUA_HEADER_BYTES = 256, GFI2_SLOT_ENTRY_BYTES = 144, GFI2_IMPORT_ENTRY_BYTES = 64, GFI2_PRIV_HEADER_BYTES = 48;
}
wire_enum!(Gfi2SlotKind, "GFI2_slot_entry.slot_kind"; Type = 1, Fn = 2, Port = 3, Trait = 4, Const = 5, Lens = 6);
wire_enum!(Gfi2Visibility, "GFI2_slot_entry.visibility"; Private = 0, Package = 1, Workspace = 2, Public = 3);
wire_struct!(Gfi2GuaHeader, size = GFI2_GUA_HEADER_BYTES;
    0 => magic: [u8; 8] = magic(GFI2_GUA_MAGIC), 8 => format_version: u16 = ver(GFI2_GUA_VERSION),
    10 => abi_epoch: u16 = ver(GFI2_GUA_ABI_EPOCH), 12 => flags: u32 = flags(GFI2_FLAG_RESERVED_ZERO_MASK),
    16 => code_epoch: u64, 24 => export_slot_count: u32, 28 => import_dep_count: u32,
    32 => module_id_sha256: [u8; 32], 64 => nominal_slot_root_sha256: [u8; 32], 96 => abi_layout_root_sha256: [u8; 32],
    128 => proof_contract_root_sha256: [u8; 32], 160 => dep_closure_sha256: [u8; 32],
    192 => reserved_zero: [u8; 32] = zero("GFI2_GUA.reserved_zero"), 224 => export_digest_sha256: [u8; 32],
);
wire_struct!(Gfi2SlotEntry, size = GFI2_SLOT_ENTRY_BYTES;
    0 => slot_kind: u16 = enum16(Gfi2SlotKind), 2 => visibility: u16 = enum16(Gfi2Visibility),
    4 => flags: u32, 8 => wire_tag_or_zero: u64, 16 => slot_key_sha256: [u8; 32], 48 => nominal_sig_sha256: [u8; 32],
    80 => abi_layout_sha256: [u8; 32], 112 => proof_contract_sha256: [u8; 32],
);
wire_struct!(Gfi2ImportEntry, size = GFI2_IMPORT_ENTRY_BYTES;
    0 => dep_module_id_sha256: [u8; 32], 32 => dep_export_digest_sha256: [u8; 32],
);
wire_struct!(Gfi2PrivHeader, size = GFI2_PRIV_HEADER_BYTES;
    0 => magic: [u8; 8] = magic(GFI2_PRIV_MAGIC), 8 => priv_slot_count: u32,
    12 => reserved_zero: u32 = zero("GFI2_PRIV_header.reserved_zero"), 16 => priv_root_sha256: [u8; 32],
);
impl Gfi2PrivHeader {
    /// Constructs a `Gfi2PrivMeta` header for private interface metadata.
    #[must_use]
    pub const fn new(priv_slot_count: u32, priv_root_sha256: [u8; 32]) -> Self {
        Self {
            magic: GFI2_PRIV_MAGIC,
            priv_slot_count,
            reserved_zero: 0,
            priv_root_sha256,
        }
    }
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gfi2GuaFile {
    pub header: Gfi2GuaHeader,
    pub slots: Vec<Gfi2SlotEntry>,
    pub imports: Vec<Gfi2ImportEntry>,
}
impl Gfi2GuaFile {
    /// Encodes this [`Gfi2GuaFile`] into canonical `GFI2` binary bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if header or slot entry validation fails.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut hdr = self.header;
        hdr.export_slot_count = self.slots.len() as u32;
        hdr.import_dep_count = self.imports.len() as u32;
        let mut out = Vec::with_capacity(
            GFI2_GUA_HEADER_BYTES
                + self.slots.len() * GFI2_SLOT_ENTRY_BYTES
                + self.imports.len() * GFI2_IMPORT_ENTRY_BYTES,
        );
        let mut w = WireWriter(&mut out);
        w.push_checked(hdr.to_le_bytes(), Gfi2GuaHeader::decode)?;
        for s in &self.slots {
            w.push_checked(s.to_le_bytes(), Gfi2SlotEntry::decode)?;
        }
        for imp in &self.imports {
            w.push_bytes(&imp.to_le_bytes());
        }
        Ok(out)
    }
    /// Decodes and validates a [`Gfi2GuaFile`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on invalid header/entries, table size overflow, or length mismatch.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let (header, rest) = decode_prefix(
            input,
            GFI2_GUA_HEADER_BYTES,
            GFI2_GUA_HEADER_BYTES,
            Gfi2GuaHeader::decode,
        )?;
        let slots_bytes = checked_table_len(
            header.export_slot_count,
            GFI2_SLOT_ENTRY_BYTES,
            "GFI2 slot table size overflow",
        )?;
        let imports_bytes = checked_table_len(
            header.import_dep_count,
            GFI2_IMPORT_ENTRY_BYTES,
            "GFI2 import table size overflow",
        )?;
        let expected = GFI2_GUA_HEADER_BYTES
            .checked_add(slots_bytes)
            .and_then(|n| n.checked_add(imports_bytes))
            .ok_or(WireError::InvariantViolation("GFI2 total size overflow"))?;
        check_exact_len(input, expected)?;
        Ok(Self {
            header,
            slots: decode_chunks::<_, GFI2_SLOT_ENTRY_BYTES>(
                &rest[..slots_bytes],
                Gfi2SlotEntry::decode,
            )?,
            imports: decode_chunks::<_, GFI2_IMPORT_ENTRY_BYTES>(
                &rest[slots_bytes..],
                Gfi2ImportEntry::decode,
            )?,
        })
    }
}

// --- 6. VWT_v1 (64B) & PWT_v1 (48B) ---

pub_consts! {
    u16: VWT_V1_ABI_VERSION = 1, PWT_V1_ABI_VERSION = 1,
         VWT_CAP_IS_SEND = 1 << 0, VWT_CAP_IS_PURE_FROZEN = 1 << 1, VWT_CAP_IS_TRIVIAL_COPY = 1 << 2,
         VWT_CAP_IS_ZST_IMMORTAL = 1 << 3, VWT_CAP_HAS_LINEAR = 1 << 4, VWT_CAP_HAS_ARENA = 1 << 5,
         VWT_CAP_HAS_INTERIOR_MUT = 1 << 6, VWT_CAP_HAS_FINALIZER = 1 << 7, VWT_CAP_RESERVED_ZERO_MASK = 0xFF00;
    usize: VWT_V1_BYTES = 64, PWT_V1_BYTES = 48;
}
wire_struct!(VwtV1, size = VWT_V1_BYTES;
    0 => abi_version: u16 = ver(VWT_V1_ABI_VERSION), 2 => cap_flags: u16 = flags(VWT_CAP_RESERVED_ZERO_MASK),
    4 => align: u32 = pow2("VWT_v1.align must be power of two"), 8 => size: u64, 16 => stride: u64,
    24 => type_id: u64, 32 => clone_fn: u64, 40 => drop_fn: u64, 48 => move_fn: u64, 56 => zero_pad_fn: u64,
);
impl VwtV1 {
    /// Validates that `VWT_CAP_HAS_LINEAR` is cleared before crossing the `GFABI1` boundary.
    ///
    /// # Errors
    ///
    /// Returns [`WireError::InvariantViolation`] if `VWT_CAP_HAS_LINEAR` is set.
    pub const fn validate_cross_abi(&self) -> Result<(), WireError> {
        if (self.cap_flags & VWT_CAP_HAS_LINEAR) != 0 {
            Err(WireError::InvariantViolation(
                "VWT_v1 HAS_LINEAR bit MUST be 0 across GFABI1",
            ))
        } else {
            Ok(())
        }
    }
}
wire_struct!(PwtV1, size = PWT_V1_BYTES;
    0 => abi_version: u16 = ver(PWT_V1_ABI_VERSION), 2 => flags: u16 = flags(0xFFFF), 4 => method_count: u32,
    8 => super_pwt_count: u32, 12 => reserved_zero: u32 = zero("PWT_v1.reserved_zero"), 16 => trait_id: u64,
    24 => vwt_ptr: u64, 32 => methods_ptr: u64, 40 => super_pwts_ptr: u64,
);

// --- 7. GFCBOR1 (RFC 8949 CDE Canonical CBOR + ZST 0xF6 + DoS Limits) ---

pub_consts! { u8: GFCBOR1_ZST_BYTE = 0xF6; usize: GFCBOR1_MAX_DEPTH = 64, GFCBOR1_MAX_ALLOC_BYTES = 16 * 1024 * 1024; }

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
    /// Constructs a [`CborValue::Negative`] from a negative `i64`, returning `None` for non-negative values.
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
        out.extend_from_slice(&[m | 24, val as u8]);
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
    check_dos("GFCBOR1.depth", depth, GFCBOR1_MAX_DEPTH)?;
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
            for it in items {
                cbor_encode_value(it, out, depth + 1)?;
            }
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
            for (kb, vb) in pairs {
                out.extend_from_slice(&kb);
                out.extend_from_slice(&vb);
            }
        }
        CborValue::Bool(b) => out.push(if *b { 0xF5 } else { 0xF4 }),
        CborValue::Zst => out.push(GFCBOR1_ZST_BYTE),
    }
    Ok(())
}
/// Encodes `val` into canonical deterministic `GFCBOR1` bytes.
///
/// # Errors
///
/// Returns [`WireError`] if nesting depth, unsorted map keys, or allocation limits are violated.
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
            24 => (
                u64::from(self.c.read_u8()?),
                24,
                "non-canonical 1-byte uint",
            ),
            25 => (
                u64::from(self.c.read_u16_be()?),
                u64::from(u8::MAX) + 1,
                "non-canonical 2-byte uint",
            ),
            26 => (
                u64::from(self.c.read_u32_be()?),
                u64::from(u16::MAX) + 1,
                "non-canonical 4-byte uint",
            ),
            27 => (
                self.c.read_u64_be()?,
                u64::from(u32::MAX) + 1,
                "non-canonical 8-byte uint",
            ),
            31 => {
                return Err(WireError::InvalidCbor(
                    "indefinite-length encoding forbidden",
                ));
            }
            _ => return Err(WireError::InvalidCbor("reserved additional info")),
        };
        if v < min_v {
            Err(WireError::InvalidCbor(msg))
        } else {
            Ok(v)
        }
    }
    fn read_len(&mut self, ai: u8) -> Result<usize, WireError> {
        usize::try_from(self.read_uint_arg(ai)?).map_err(|_| WireError::DosLimitExceeded {
            limit: "GFCBOR1.alloc_bytes",
            max: self.max_alloc,
            actual: usize::MAX,
        })
    }
    fn read_cbor_bytes(&mut self, ai: u8) -> Result<&'a [u8], WireError> {
        let len = self.read_len(ai)?;
        self.charge_alloc(len)?;
        self.c.read_slice(len)
    }
    fn decode_value(&mut self, depth: usize) -> Result<CborValue, WireError> {
        check_dos("GFCBOR1.depth", depth, self.max_depth)?;
        self.charge_alloc(size_of::<CborValue>())?;
        let ib = self.c.read_u8()?;
        let (major, ai) = (ib >> 5, ib & 0x1F);
        match major {
            0 => Ok(CborValue::Unsigned(self.read_uint_arg(ai)?)),
            1 => Ok(CborValue::Negative(self.read_uint_arg(ai)?)),
            2 => Ok(CborValue::Bytes(self.read_cbor_bytes(ai)?.to_vec())),
            3 => Ok(CborValue::Text(
                core::str::from_utf8(self.read_cbor_bytes(ai)?)
                    .map_err(|_| WireError::InvalidUtf8)?
                    .to_owned(),
            )),
            4 => {
                let n = self.read_len(ai)?;
                let mut items = Vec::with_capacity(n.min(256));
                for _ in 0..n {
                    items.push(self.decode_value(depth + 1)?);
                }
                Ok(CborValue::Array(items))
            }
            5 => {
                let n = self.read_len(ai)?;
                let (mut entries, mut prev_key) =
                    (Vec::with_capacity(n.min(256)), None::<&'a [u8]>);
                for _ in 0..n {
                    let k_start = self.c.pos;
                    let key = self.decode_value(depth + 1)?;
                    let k_bytes = &self.c.buf[k_start..self.c.pos];
                    if let Some(prev) = prev_key {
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
                    prev_key = Some(k_bytes);
                    entries.push((key, self.decode_value(depth + 1)?));
                }
                Ok(CborValue::Map(entries))
            }
            6 => Err(WireError::InvalidCbor(
                "CBOR semantic tags not permitted in GFCBOR1",
            )),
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
/// Decodes a canonical `GFCBOR1` value from `input` using default depth and allocation limits.
///
/// # Errors
///
/// Returns [`WireError`] on malformed CBOR, non-canonical encoding, trailing bytes, or DoS limit exceeded.
pub fn decode_gfcbor1(input: &[u8]) -> Result<CborValue, WireError> {
    decode_gfcbor1_with_limits(input, GFCBOR1_MAX_DEPTH, GFCBOR1_MAX_ALLOC_BYTES)
}
/// Decodes a canonical `GFCBOR1` value from `input` with explicit `max_depth` and `max_alloc` bounds.
///
/// # Errors
///
/// Returns [`WireError`] on malformed CBOR, non-canonical encoding, trailing bytes, or limit exceeded.
pub fn decode_gfcbor1_with_limits(
    input: &[u8],
    max_depth: usize,
    max_alloc: usize,
) -> Result<CborValue, WireError> {
    let mut dec = CborDecoder {
        c: WireCursor::new(input),
        max_depth,
        max_alloc,
        alloc_used: 0,
    };
    let val = dec.decode_value(0)?;
    dec.c.expect_eof()?;
    Ok(val)
}

// --- 8. GFTREC01 (32B File Header + 48B Frame Header + 32B Tail BLAKE3 Chain) ---

pub_consts! {
    [u8; 8]: GFTREC01_MAGIC = *b"GFTREC01";
    u16: GFTREC01_VERSION = 1;
    usize: GFTREC01_FILE_HEADER_BYTES = 32, GFTREC01_FRAME_HEADER_BYTES = 48, GFTREC01_TAIL_HASH_BYTES = 32;
}
wire_enum!(Gftrec01FrameKind, "GFTREC01_frame_header.frame_kind", ExtensionDiag;
    SessionStart = 0x0001, PortReq = 0x0002, PortResp = 0x0003, TimerTick = 0x0004,
    TaskSpawn = 0x0005, TaskCancel = 0x0006, SnapshotCommit = 0x0007, EpochLensMigrate = 0x0008,
    FaultOrHalt = 0x0009, SessionEnd = 0x000A, ReproMeta = 0x000B, ChoiceTape = 0x000C);
wire_struct!(Gftrec01FileHeader, size = GFTREC01_FILE_HEADER_BYTES;
    0 => magic: [u8; 8] = magic(GFTREC01_MAGIC), 8 => version: u16 = ver(GFTREC01_VERSION),
    10 => flags: u16 = flags(0xFFFF), 12 => reserved_zero: u32 = zero("GFTREC01_file_header.reserved_zero"), 16 => trace_id: [u8; 16],
);
impl Gftrec01FileHeader {
    /// Constructs a [`Gftrec01FileHeader`] for the given 128-bit `trace_id`.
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
    /// Returns the little-endian `u128` trace identifier.
    #[must_use]
    pub const fn trace_id_u128(&self) -> u128 {
        u128::from_le_bytes(self.trace_id)
    }
}
wire_struct!(Gftrec01FrameHeader, size = GFTREC01_FRAME_HEADER_BYTES;
    0 => seq_no: u64, 8 => frame_kind: u16 = enum16(Gftrec01FrameKind), 10 => flags: u16 = flags(0xFFFF),
    12 => payload_len: u32, 16 => causal_frame_m64: [u8; 32],
);
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01Frame {
    pub header: Gftrec01FrameHeader,
    pub payload: Vec<u8>,
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftrec01Stream {
    pub file_header: Gftrec01FileHeader,
    pub frames: Vec<Gftrec01Frame>,
    pub tail_chain_blake3: [u8; 32],
}
impl Gftrec01Stream {
    /// Encodes this [`Gftrec01Stream`] into canonical `GFTREC01` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if frame `seq_no` is non-monotonic or header validation fails.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut out = Vec::new();
        let mut w = WireWriter(&mut out);
        w.push_checked(self.file_header.to_le_bytes(), Gftrec01FileHeader::decode)?;
        for (idx, frame) in self.frames.iter().enumerate() {
            if frame.header.seq_no != idx as u64 {
                return Err(WireError::InvariantViolation(
                    "GFTREC01 frame seq_no must be strictly monotonic from 0",
                ));
            }
            let mut fh = frame.header;
            fh.payload_len = frame.payload.len() as u32;
            w.push_checked(fh.to_le_bytes(), Gftrec01FrameHeader::decode)?;
            w.push_bytes(&frame.payload);
        }
        w.push_bytes(&self.tail_chain_blake3);
        Ok(out)
    }
    /// Decodes and validates a [`Gftrec01Stream`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on invalid headers, non-monotonic `seq_no`, or truncated frame payloads.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let (file_header, rest) = decode_prefix(
            input,
            GFTREC01_FILE_HEADER_BYTES + GFTREC01_TAIL_HASH_BYTES,
            GFTREC01_FILE_HEADER_BYTES,
            Gftrec01FileHeader::decode,
        )?;
        let body_len = rest.len() - GFTREC01_TAIL_HASH_BYTES;
        let (mut c, mut frames) = (WireCursor::new(&rest[..body_len]), Vec::new());
        while c.remaining() > 0 {
            let fh = Gftrec01FrameHeader::decode(c.read_slice(GFTREC01_FRAME_HEADER_BYTES)?)?;
            if fh.seq_no != frames.len() as u64 {
                return Err(WireError::InvariantViolation(
                    "GFTREC01 frame seq_no must be strictly monotonic from 0",
                ));
            }
            frames.push(Gftrec01Frame {
                header: fh,
                payload: c.read_slice(fh.payload_len as usize)?.to_vec(),
            });
        }
        Ok(Self {
            file_header,
            frames,
            tail_chain_blake3: WireCursor::new(&rest[body_len..]).read_array()?,
        })
    }
}

// --- 9. GSP2 (64B Header + GFCBOR1 Payload + 32B Keyed BLAKE3 MAC) ---

pub_consts! { [u8; 4]: GSP2_MAGIC = *b"GSP2"; u16: GSP2_VERSION = 2; usize: GSP2_HEADER_BYTES = 64, GSP2_MAC_BYTES = 32; }
wire_struct!(Gsp2Header, size = GSP2_HEADER_BYTES;
    0 => magic: [u8; 4] = magic(GSP2_MAGIC), 4 => version: u16 = ver(GSP2_VERSION), 6 => flags: u16 = flags(0xFFFF),
    8 => epoch_id: u64, 16 => fence_token: u64, 24 => state_machine_blake3: [u8; 32], 56 => state_tag: u32, 60 => payload_len: u32,
);
impl Gsp2Header {
    /// Constructs a [`Gsp2Header`] for a state snapshot.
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
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gsp2Snapshot {
    pub header: Gsp2Header,
    pub payload: Vec<u8>,
    pub mac_blake3: [u8; 32],
}
impl Gsp2Snapshot {
    /// Encodes this [`Gsp2Snapshot`] into canonical `GSP2` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if header validation fails.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut hdr = self.header;
        hdr.payload_len = self.payload.len() as u32;
        let mut out = Vec::with_capacity(GSP2_HEADER_BYTES + self.payload.len() + GSP2_MAC_BYTES);
        let mut w = WireWriter(&mut out);
        w.push_checked(hdr.to_le_bytes(), Gsp2Header::decode)?;
        w.push_bytes(&self.payload);
        w.push_bytes(&self.mac_blake3);
        Ok(out)
    }
    /// Decodes and validates a [`Gsp2Snapshot`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on invalid header, length mismatch, or truncated payload/MAC.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let (header, rest) = decode_prefix(
            input,
            GSP2_HEADER_BYTES + GSP2_MAC_BYTES,
            GSP2_HEADER_BYTES,
            Gsp2Header::decode,
        )?;
        check_exact_len(
            input,
            GSP2_HEADER_BYTES + header.payload_len as usize + GSP2_MAC_BYTES,
        )?;
        let mut c = WireCursor::new(rest);
        Ok(Self {
            header,
            payload: c.read_slice(header.payload_len as usize)?.to_vec(),
            mac_blake3: c.read_array()?,
        })
    }
}

// --- 10. GFTSPAN1 (16B Header + N x 8B DebugSpan) ---

pub_consts! { u16: GFTSPAN1_VERSION = 1; usize: GFTSPAN1_HEADER_BYTES = 16; }
wire_struct!(Gftspan1Header, size = GFTSPAN1_HEADER_BYTES;
    0 => magic: [u8; 8] = magic(GFTSPAN1_MAGIC), 8 => version: u16 = ver(GFTSPAN1_VERSION),
    10 => flags: u16 = flags(0xFFFF), 12 => span_count: u32,
);
impl Gftspan1Header {
    /// Constructs a [`Gftspan1Header`] for `span_count` entries.
    #[must_use]
    pub const fn new(span_count: u32) -> Self {
        Self {
            magic: GFTSPAN1_MAGIC,
            version: GFTSPAN1_VERSION,
            flags: 0,
            span_count,
        }
    }
}
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftspan1Table {
    pub spans: Vec<DebugSpan>,
}
impl Gftspan1Table {
    /// Builds a `GFTSPAN1` table from a single [`UpqFunctionArena`].
    #[must_use]
    pub fn from_arena(arena: &UpqFunctionArena) -> Self {
        Self {
            spans: arena.collect_gftspan1_spans(),
        }
    }

    /// Builds a flattened `GFTSPAN1` table across all functions in an [`UpqModule`].
    #[must_use]
    pub fn from_module(module: &UpqModule) -> Self {
        let total = module.functions.iter().map(|f| f.debug_spans.len()).sum();
        let mut spans = Vec::with_capacity(total);
        for func in &module.functions {
            spans.extend(func.collect_gftspan1_spans());
        }
        Self { spans }
    }

    /// Resolves a `GFTSPAN1` entry by its dense span index for reverse traceability.
    #[must_use]
    pub fn resolve(&self, index: usize) -> Option<DebugSpan> {
        self.spans.get(index).copied()
    }

    /// Encodes this [`Gftspan1Table`] into canonical `GFTSPAN1` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError::InvalidSpan`] if any span has `start > end`.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut out = Vec::with_capacity(GFTSPAN1_HEADER_BYTES + self.spans.len() * 8);
        out.extend_from_slice(&Gftspan1Header::new(self.spans.len() as u32).to_le_bytes());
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
    /// Decodes and validates a [`Gftspan1Table`] from `input`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] on invalid header, size overflow, length mismatch, or invalid span bounds.
    pub fn decode(input: &[u8]) -> Result<Self, WireError> {
        let (hdr, rest) = decode_prefix(
            input,
            GFTSPAN1_HEADER_BYTES,
            GFTSPAN1_HEADER_BYTES,
            Gftspan1Header::decode,
        )?;
        let spans_bytes = checked_table_len(hdr.span_count, 8, "GFTSPAN1 size overflow")?;
        check_exact_len(
            input,
            GFTSPAN1_HEADER_BYTES
                .checked_add(spans_bytes)
                .ok_or(WireError::InvariantViolation("GFTSPAN1 size overflow"))?,
        )?;
        let spans = decode_chunks::<_, 8>(rest, |raw| {
            let mut c = WireCursor::new(raw);
            let (start, end) = (c.read_u32_le()?, c.read_u32_le()?);
            DebugSpan::new(start, end).ok_or(WireError::InvalidSpan { start, end })
        })?;
        Ok(Self { spans })
    }
}

// --- 11. S1 Seam: GFPORT1 (96B, align 8) ---

pub_consts! {
    [u8; 4]: GFPORT1_MAGIC = *b"GFP1";
    u16: GFPORT1_VERSION = 1, GFPORT1_OP_FLAG_IDEMPOTENT_RETRY = 1 << 0, GFPORT1_OP_FLAG_READ_ONLY = 1 << 1,
         GFPORT1_OP_FLAG_DETERMINISTIC_REPLAY = 1 << 2, GFPORT1_OP_FLAG_RESERVED_ZERO_MASK = 0xFFF8;
    usize: GFPORT1_BYTES = 96;
}
wire_struct!(Gfport1, size = GFPORT1_BYTES, align = 8;
    0 => magic: [u8; 4] = magic(GFPORT1_MAGIC), 4 => version: u16 = ver(GFPORT1_VERSION),
    6 => op_flags: u16 = flags(GFPORT1_OP_FLAG_RESERVED_ZERO_MASK), 8 => port_id: u32, 12 => op_id: u32,
    16 => req_ptr: u64, 24 => req_len: u32, 28 => resp_cap: u32, 32 => resp_ptr: u64, 40 => resp_len: u32,
    44 => budget_count: u32, 48 => budget_ptr: u64, 56 => causal_seq: u64, 64 => outcome: Outcome4,
    88 => reserved_zero: u64 = zero("GFPORT1.reserved_zero"),
);

// --- 12. S2 Seam: BudgetEntryV1 (24B, align 8) ---

pub_consts! {
    u16: BUDGET_FLAG_HARD_LIMIT = 1 << 0, BUDGET_FLAG_MONOTONIC_STRICT = 1 << 1,
         BUDGET_FLAG_EXT_CUSTOM = 1 << 2, BUDGET_FLAG_SOFT_TELEMETRY_ONLY = 1 << 3, BUDGET_FLAG_RESERVED_ZERO_MASK = 0xFFF0;
    usize: BUDGET_ENTRY_V1_BYTES = 24;
}
wire_enum!(BudgetResourceKind, "BudgetEntryV1.resource_kind", ExtensionCustom;
    CpuFuel = 0x0001, HeapBytes = 0x0002, IoOps = 0x0003, IoBytes = 0x0004,
    LogicalTimeNs = 0x0005, ProofSteps = 0x0006, SpawnTasks = 0x0007, GftrecBytes = 0x0008);
wire_struct!(BudgetEntryV1, size = BUDGET_ENTRY_V1_BYTES, align = 8;
    0 => resource_kind: u16 = enum16(BudgetResourceKind), 2 => flags: u16 = flags(BUDGET_FLAG_RESERVED_ZERO_MASK),
    4 => pad0: u32 = zero("BudgetEntryV1.pad0"), 8 => limit: u64, 16 => consumed: u64,
);
impl BudgetEntryV1 {
    /// Constructs a [`BudgetEntryV1`] for the given resource kind, flags, limit, and consumed count.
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
    /// Validates that `after` preserves immutable budget fields and satisfies `consumed_before <= consumed_after <= limit`.
    ///
    /// # Errors
    ///
    /// Returns [`WireError::NonZeroReserved`] or [`WireError::InvariantViolation`] if any invariant is broken.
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
}

// --- 13. S4 Seam: UpqSliceRef (16B) & UpqViewV1 (208B, align 8) ---

pub_consts! { [u8; 4]: UPQ_VIEW_V1_MAGIC = *b"UPQV"; u16: UPQ_VIEW_V1_VERSION = 1; usize: UPQ_SLICE_REF_BYTES = 16, UPQ_VIEW_V1_BYTES = 208; }
wire_struct!(UpqSliceRef, size = UPQ_SLICE_REF_BYTES, derive(Default); 0 => ptr: u64, 8 => len: u32, 12 => elem_stride: u32);
wire_struct!(UpqViewV1, size = UPQ_VIEW_V1_BYTES, align = 8;
    0 => magic: [u8; 4] = magic(UPQ_VIEW_V1_MAGIC), 4 => version: u16 = ver(UPQ_VIEW_V1_VERSION),
    6 => flags: u16 = flags(0xFFFF), 8 => struct_size: u32 = eq(UPQ_VIEW_V1_BYTES as u32, "UpqViewV1.struct_size"),
    12 => reserved_zero: u32 = zero("UpqViewV1.reserved_zero"), 16 => spine_epoch: u64, 24 => fn_def_id: u64,
    32 => nodes: UpqSliceRef, 48 => ext_operands: UpqSliceRef, 64 => block_spans: UpqSliceRef, 80 => types: UpqSliceRef,
    96 => quant_weights: UpqSliceRef, 112 => res_cons: UpqSliceRef, 128 => debug_spans: UpqSliceRef,
    144 => proof_obls: UpqSliceRef, 160 => unwind_edges: UpqSliceRef, 176 => cov_hooks: UpqSliceRef,
    192 => reserved_ext: [u8; 16] = zero("UpqViewV1.reserved_ext"),
);

// --- Compile-Time Layout Proofs for Manual const-fn Structs (Other 16 Verified Inside wire_struct!) ---

const _: () = {
    assert!(
        size_of::<Outcome4>() == 24
            && align_of::<Outcome4>() == 8
            && offset_of!(Outcome4, tag) == 0
            && offset_of!(Outcome4, pad0) == 1
            && offset_of!(Outcome4, code_or_meta) == 8
            && offset_of!(Outcome4, payload_or_ptr) == 16
    );
    assert!(
        size_of::<Gfc3RawHeader>() == GFC3_RAW_HEADER_BYTES
            && offset_of!(Gfc3RawHeader, magic) == 0
            && offset_of!(Gfc3RawHeader, version) == 8
            && offset_of!(Gfc3RawHeader, flags) == 10
            && offset_of!(Gfc3RawHeader, payload_len) == 12
            && offset_of!(Gfc3RawHeader, target_sha256) == 16
    );
};

// --- 14. Production GFTSPAN1 / GFUPQ1 Module & Arena Traceability Pipeline (D23-02) ---

/// Function-level span directory entry mapping `(fn_def_id, node_id)` into a flattened
/// module-wide [`Gftspan1Table`].
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub struct Gftspan1FnRange {
    pub fn_def_id: u64,
    pub base_span_idx: u32,
    pub span_count: u32,
}

impl UpqModule {
    /// Builds the module-wide [`Gftspan1Table`] from all lowered/outlined functions so
    /// every IR lowering and Outlining run produces reversible `GFTSPAN1` records.
    #[must_use]
    pub fn build_gftspan1_table(&self) -> Gftspan1Table {
        Gftspan1Table::from_module(self)
    }

    /// Builds the per-function span index into [`Self::build_gftspan1_table`].
    #[must_use]
    pub fn build_gftspan1_index(&self) -> Vec<Gftspan1FnRange> {
        let mut index = Vec::with_capacity(self.functions.len());
        let mut offset: u32 = 0;
        for func in &self.functions {
            let count = u32::try_from(func.debug_spans.len()).unwrap_or(u32::MAX);
            index.push(Gftspan1FnRange {
                fn_def_id: func.fn_def_id,
                base_span_idx: offset,
                span_count: count,
            });
            offset = offset.saturating_add(count);
        }
        index
    }

    /// Encodes the module-wide [`Gftspan1Table`] into canonical `GFTSPAN1` binary bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if any span in the generated table has `start > end`.
    pub fn export_gftspan1_bytes(&self) -> Result<Vec<u8>, WireError> {
        self.build_gftspan1_table().encode()
    }

    /// Reverse-resolves `(fn_def_id, node_id)` from a serialized `GFTSPAN1` binary blob.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if `gftspan1_bytes` fails `GFTSPAN1` decoding or validation.
    pub fn resolve_gftspan1_from_bytes(
        &self,
        gftspan1_bytes: &[u8],
        fn_def_id: u64,
        node: NodeId,
    ) -> Result<Option<DebugSpan>, WireError> {
        if node.is_none() {
            return Ok(None);
        }
        let table = Gftspan1Table::decode(gftspan1_bytes)?;
        let index = self.build_gftspan1_index();
        let Some(range) = index.into_iter().find(|r| r.fn_def_id == fn_def_id) else {
            return Ok(None);
        };
        if node.index() >= range.span_count as usize {
            return Ok(None);
        }
        Ok(table.resolve((range.base_span_idx as usize).saturating_add(node.index())))
    }
}

impl UpqFunctionArena {
    /// Exports this function arena's source spans as canonical `GFTSPAN1` binary bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if any span in the arena has `start > end`.
    pub fn export_gftspan1_bytes(&self) -> Result<Vec<u8>, WireError> {
        Gftspan1Table::from_arena(self).encode()
    }

    /// Serializes this function arena into a `GFUPQ1` binary container whose section 6
    /// carries the validated `GFTSPAN1` span table bytes.
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if building or encoding the `GFUPQ1` file fails.
    pub fn export_gfupq1_bytes(&self) -> Result<Vec<u8>, WireError> {
        Gfupq1File::from_arena(self)?.encode()
    }
}

impl Gfupq1File {
    /// Packs an [`UpqFunctionArena`] into a [`Gfupq1File`], embedding encoded `GFTSPAN1`
    /// traceability data in section 6 (`debug_spans`).
    ///
    /// # Errors
    ///
    /// Returns [`WireError`] if encoding the arena's `GFTSPAN1` debug span table fails.
    pub fn from_arena(arena: &UpqFunctionArena) -> Result<Self, WireError> {
        let mut payload = Vec::new();
        let mut sections = [Gfupq1SectionEntry::default(); 10];
        let base = Self::PAYLOAD_BASE_OFFSET;

        let mut push_section = |kind: u16, align: u16, count: usize, bytes: &[u8]| {
            while !(base + payload.len()).is_multiple_of(usize::from(align)) {
                payload.push(0);
            }
            let byte_offset = u32::try_from(base + payload.len()).unwrap_or(u32::MAX);
            payload.extend_from_slice(bytes);
            sections[usize::from(kind)] = Gfupq1SectionEntry {
                section_kind: kind,
                elem_align: align,
                elem_count: u32::try_from(count).unwrap_or(u32::MAX),
                byte_offset,
                byte_len: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            };
        };

        // Section 0: UpqNode (16B align)
        let mut nodes_bytes = Vec::with_capacity(arena.nodes.len() * size_of::<UpqNode>());
        for n in &arena.nodes {
            nodes_bytes.push(n.op);
            nodes_bytes.push(n.meta);
            nodes_bytes.extend_from_slice(&n.flags.to_le_bytes());
            nodes_bytes.extend_from_slice(&n.a.to_le_bytes());
            nodes_bytes.extend_from_slice(&n.b.to_le_bytes());
            nodes_bytes.extend_from_slice(&n.c.to_le_bytes());
        }
        push_section(0, 16, arena.nodes.len(), &nodes_bytes);

        // Section 1: ext_operands (4B align)
        let mut ext_bytes = Vec::with_capacity(arena.ext_operands.len() * 4);
        for &v in &arena.ext_operands {
            ext_bytes.extend_from_slice(&v.to_le_bytes());
        }
        push_section(1, 4, arena.ext_operands.len(), &ext_bytes);

        // Section 2: block_spans count placeholder (4B align)
        push_section(2, 4, arena.block_spans.len(), &[]);

        // Section 3: types (4B align)
        let mut ty_bytes = Vec::with_capacity(arena.types.len() * 4);
        for &t in &arena.types {
            ty_bytes.extend_from_slice(&t.raw().to_le_bytes());
        }
        push_section(3, 4, arena.types.len(), &ty_bytes);

        // Section 4..5: warm quant_weights & res_cons (4B align)
        push_section(4, 4, arena.quant_weights.len(), &[]);
        push_section(5, 4, arena.res_cons.len(), &[]);

        // Section 6: GFTSPAN1 encoded table (4B align)
        let gftspan_bytes = Gftspan1Table::from_arena(arena).encode()?;
        push_section(6, 4, arena.debug_spans.len(), &gftspan_bytes);

        // Section 7..9: cold proof_obls, unwind_edges, cov_hooks (8B / 4B / 4B align)
        push_section(7, 8, arena.proof_obls.len(), &[]);
        push_section(8, 4, arena.unwind_edges.len(), &[]);
        push_section(9, 4, arena.cov_hooks.len(), &[]);

        let content_sha256 = sha256(&payload);
        Ok(Self {
            header: Gfupq1Header::new(arena.spine_epoch, arena.fn_def_id, content_sha256),
            sections,
            payload,
        })
    }
}

// --- 15. Bidirectional GFTSPAN1 Provenance & Cross-Layer Causal Quadruple (gift.causal_quadruple.v1) ---

/// Classification of bidirectional `GFTSPAN1` compiler provenance records.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(u8)]
pub enum Gftspan1ProvenanceKind {
    PerceusReuse = 1,
    BitwidthNarrowing = 2,
    ColdOutlining = 3,
    DecideHole = 4,
}

impl Gftspan1ProvenanceKind {
    /// Returns the canonical lowercase snake_case name of this decision kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PerceusReuse => "perceus_reuse",
            Self::BitwidthNarrowing => "bitwidth_narrowing",
            Self::ColdOutlining => "cold_outlining",
            Self::DecideHole => "decide_hole",
        }
    }
}

/// Bidirectional source-traceability record linking `(fn_def_id, node_id, span_id)`
/// to compiler decisions (Perceus reuse, bitwidth narrowing, cold outlining, `decide` holes).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Gftspan1ProvenanceRecord {
    pub kind: Gftspan1ProvenanceKind,
    pub fn_def_id: u64,
    pub node_id: NodeId,
    pub span_id: u32,
    pub span: DebugSpan,
    pub detail: String,
}

impl Gftspan1Table {
    /// Constructs a bidirectional provenance record anchored to `span_id` in this table.
    #[must_use]
    pub fn build_provenance_record(
        &self,
        fn_def_id: u64,
        node_id: NodeId,
        span_id: u32,
        kind: Gftspan1ProvenanceKind,
        detail: impl Into<String>,
    ) -> Option<Gftspan1ProvenanceRecord> {
        let span = self.resolve(span_id as usize)?;
        Some(Gftspan1ProvenanceRecord {
            kind,
            fn_def_id,
            node_id,
            span_id,
            span,
            detail: detail.into(),
        })
    }

    /// Extracts bidirectional Perceus reuse, bitwidth narrowing, and cold outlining
    /// provenance records from a [`CausalQuadrupleRecord`].
    #[must_use]
    pub fn provenance_from_quadruple(
        &self,
        record: &CausalQuadrupleRecord,
    ) -> Vec<Gftspan1ProvenanceRecord> {
        let fn_id = u64::from(record.l0_intent.fn_def_id);
        let mut out = Vec::with_capacity(
            record.mid_ir.perceus_decisions.len()
                + record.mid_ir.type_refinements.len()
                + record.physical_cost.layout_outlining.outlined_spans.len(),
        );
        for pd in &record.mid_ir.perceus_decisions {
            let span = self
                .resolve(pd.span_id as usize)
                .unwrap_or(DebugSpan::DUMMY);
            out.push(Gftspan1ProvenanceRecord {
                kind: Gftspan1ProvenanceKind::PerceusReuse,
                fn_def_id: fn_id,
                node_id: NodeId(pd.node_id),
                span_id: pd.span_id,
                span,
                detail: format!("{}:{}:{}", pd.opcode, pd.uniqueness, pd.strategy),
            });
        }
        for tr in &record.mid_ir.type_refinements {
            let span = self
                .resolve(tr.span_id as usize)
                .unwrap_or(DebugSpan::DUMMY);
            out.push(Gftspan1ProvenanceRecord {
                kind: Gftspan1ProvenanceKind::BitwidthNarrowing,
                fn_def_id: fn_id,
                node_id: NodeId(tr.node_id),
                span_id: tr.span_id,
                span,
                detail: format!(
                    "{}->{}[-{}b]",
                    tr.surface_type, tr.synthesized_repr, tr.bitwidth_saved_bits
                ),
            });
        }
        for os in &record.physical_cost.layout_outlining.outlined_spans {
            let span = self
                .resolve(os.span_id as usize)
                .unwrap_or(DebugSpan::DUMMY);
            out.push(Gftspan1ProvenanceRecord {
                kind: Gftspan1ProvenanceKind::ColdOutlining,
                fn_def_id: fn_id,
                node_id: NodeId::NONE,
                span_id: os.span_id,
                span,
                detail: format!("blk{}:{}:{}", os.block_id, os.category, os.section),
            });
        }
        out
    }
}

/// Frozen schema discriminator for `gift.causal_quadruple.v1`.
pub const CAUSAL_QUADRUPLE_SCHEMA_VERSION: &str = "gift.causal_quadruple.v1";

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum CausalUnitKind {
    Function,
    DecideHole,
    ContractObligation,
}

impl CausalUnitKind {
    /// Returns the canonical lowercase name of this causal node kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::DecideHole => "decide_hole",
            Self::ContractObligation => "contract_obligation",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum CausalZone {
    ZoneA,
    ZoneB,
    ZoneC,
    PolyZone,
}

impl CausalZone {
    /// Returns the canonical zone identifier string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ZoneA => "ZoneA",
            Self::ZoneB => "ZoneB",
            Self::ZoneC => "ZoneC",
            Self::PolyZone => "PolyZone",
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub struct Utf16Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub struct Gftspan1Ref {
    pub file_id: u32,
    pub span_id: u32,
    pub byte_start: u32,
    pub byte_end: u32,
    pub utf16_start: Utf16Position,
    pub utf16_end: Utf16Position,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct ModuleDescriptor {
    pub name: String,
    pub uri: String,
    pub gfi2_gua_sha256: String,
    pub gfi2_priv_sha256: String,
    pub zone: CausalZone,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct DeclaredContractRef {
    pub kind: String,
    pub name: Option<String>,
    pub expr_src: String,
    pub span_id: u32,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct L0Intent {
    pub symbol: String,
    pub fn_def_id: u32,
    pub span_gftspan1: Gftspan1Ref,
    pub ast_kind: String,
    pub source_excerpt: String,
    pub declared_contracts: Vec<DeclaredContractRef>,
    pub declared_effects: Vec<String>,
    pub decide_hint: Option<String>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub struct OptDeltas {
    pub ipo_inlined: u32,
    pub sccp_changes: u32,
    pub gvn_eliminated: u32,
    pub egraph_rewrites: u32,
    pub gcm_hoisted: u32,
    pub gcm_sunk: u32,
    pub slp_packs: u32,
    pub dce_eliminated: u32,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub struct VerifiedRangeRef {
    pub min: i64,
    pub max: i64,
    pub proof_cert_id: Option<u32>,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct TypeRefinement {
    pub node_id: u32,
    pub span_id: u32,
    pub surface_type: String,
    pub verified_range: VerifiedRangeRef,
    pub synthesized_repr: String,
    pub bitwidth_saved_bits: u32,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct PerceusDecisionRecord {
    pub node_id: u32,
    pub span_id: u32,
    pub opcode: String,
    pub uniqueness: String,
    pub strategy: String,
    pub forbid_cow_clone: bool,
    pub aliasing_span_id: Option<u32>,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct SmtConstraintRef {
    pub constraint_id: u32,
    pub origin_span_id: u32,
    pub logic: String,
    pub formula: String,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, Default)]
pub struct L1MidIrConstraints {
    pub spine_epoch: u32,
    pub node_count_pre_opt: u32,
    pub node_count_post_opt: u32,
    pub block_count: u32,
    pub opt_deltas: OptDeltas,
    pub type_refinements: Vec<TypeRefinement>,
    pub perceus_decisions: Vec<PerceusDecisionRecord>,
    pub constraints_smt: Vec<SmtConstraintRef>,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, Default)]
pub struct DecideResolutionRef {
    pub hole_id: Option<u32>,
    pub status: String,
    pub unique_witness_expr: Option<String>,
    pub ambiguous_witnesses: Vec<String>,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct MarcoSourceSpanRef {
    pub span_id: u32,
    pub line: u32,
    pub col_utf16: u32,
    pub excerpt: String,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct MarcoMusEntryRef {
    pub constraint_ids: Vec<u32>,
    pub source_spans: Vec<MarcoSourceSpanRef>,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, Default)]
pub struct MarcoMusReportRef {
    pub status: String,
    pub oracle_queries: u32,
    pub muses: Vec<MarcoMusEntryRef>,
    pub mcses: Vec<Vec<u32>>,
    pub counterexample_model: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, Default)]
pub struct L2ProofCounterexample {
    pub verdict: String,
    pub proof_tier: String,
    pub gfc3_cert_sha256: Option<String>,
    pub gfc3_bytes: u32,
    pub vc_sha256: Option<String>,
    pub obligations_total: u32,
    pub obligations_proved: u32,
    pub decide_resolution: DecideResolutionRef,
    pub marco_mus: MarcoMusReportRef,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub struct IrcRegallocStats {
    pub k_regs: u32,
    pub hit_rate_pct: u8,
    pub register_assigned: u32,
    pub total_values: u32,
    pub spill_slots: u32,
    pub actual_spills: u32,
    pub moves_coalesced: u32,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct OutlinedSpanRef {
    pub block_id: u32,
    pub category: String,
    pub section: String,
    pub span_id: u32,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, Default)]
pub struct LayoutOutliningStats {
    pub ordered_blocks: u32,
    pub hot_fallthroughs: u32,
    pub cold_blocks_sunk: u32,
    pub outlined_spans: Vec<OutlinedSpanRef>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub struct MemoryFootprintStats {
    pub stack_frame_bytes: u32,
    pub cps_resumable: bool,
    pub cps_suspension_points: u32,
    pub cps_live_fields: u32,
    pub cps_frame_bytes: u32,
    pub struct_packing_saved_bytes: u32,
    pub heap_alloc_sites: u32,
    pub reuse_sites: u32,
    pub cow_fallback_sites: u32,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub struct CostBoundsStats {
    pub static_cost_ticks: u64,
    pub worst_case_fuel: u64,
    pub calm_epoch_barriers: u32,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, Default)]
pub struct L3PhysicalCostProfile {
    pub target: String,
    pub irc_regalloc: IrcRegallocStats,
    pub layout_outlining: LayoutOutliningStats,
    pub memory_footprint: MemoryFootprintStats,
    pub cost_bounds: CostBoundsStats,
}

/// Deterministic, content-addressed four-layer causal alignment record
/// conforming to `spec/causal_quadruple.schema.json` (`gift.causal_quadruple.v1`).
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct CausalQuadrupleRecord {
    pub schema_version: String,
    pub quadruple_id: String,
    pub toolchain_version: String,
    pub unit_kind: CausalUnitKind,
    pub module: ModuleDescriptor,
    pub l0_intent: L0Intent,
    pub mid_ir: L1MidIrConstraints,
    pub verification: L2ProofCounterexample,
    pub physical_cost: L3PhysicalCostProfile,
}

impl CausalQuadrupleRecord {
    /// Constructs a [`CausalQuadrupleRecord`] and computes its content-addressed
    /// `quadruple_id` (`sha256:<64-hex>`) from the canonical JSON of the four layers.
    #[must_use]
    pub fn new(
        toolchain_version: impl Into<String>,
        unit_kind: CausalUnitKind,
        module: ModuleDescriptor,
        l0_intent: L0Intent,
        mid_ir: L1MidIrConstraints,
        verification: L2ProofCounterexample,
        physical_cost: L3PhysicalCostProfile,
    ) -> Self {
        let quadruple_id =
            Self::compute_quadruple_id(&l0_intent, &mid_ir, &verification, &physical_cost);
        Self {
            schema_version: String::from(CAUSAL_QUADRUPLE_SCHEMA_VERSION),
            quadruple_id,
            toolchain_version: toolchain_version.into(),
            unit_kind,
            module,
            l0_intent,
            mid_ir,
            verification,
            physical_cost,
        }
    }

    /// Recomputes and updates [`Self::quadruple_id`] in place after any mutation.
    pub fn recompute_quadruple_id(&mut self) {
        self.quadruple_id = Self::compute_quadruple_id(
            &self.l0_intent,
            &self.mid_ir,
            &self.verification,
            &self.physical_cost,
        );
    }

    /// Computes `"sha256:" || lower_hex(SHA256(canonical_json(4 layers)))`.
    #[must_use]
    pub fn compute_quadruple_id(
        l0: &L0Intent,
        l1: &L1MidIrConstraints,
        l2: &L2ProofCounterexample,
        l3: &L3PhysicalCostProfile,
    ) -> String {
        let mut canonical = String::with_capacity(512);
        canonical.push_str(r#"{"l0_intent":"#);
        write_l0_intent(&mut canonical, l0);
        canonical.push_str(r#","l1_mid_ir_constraints":"#);
        write_l1_mid_ir(&mut canonical, l1);
        canonical.push_str(r#","l2_proof_counterexample":"#);
        write_l2_proof(&mut canonical, l2);
        canonical.push_str(r#","l3_physical_cost_profile":"#);
        write_l3_cost(&mut canonical, l3);
        canonical.push('}');

        let digest = sha256(canonical.as_bytes());
        let mut out = String::with_capacity(7 + 64);
        out.push_str("sha256:");
        for b in digest {
            let _ = write!(out, "{b:02x}");
        }
        out
    }

    /// Serializes this record as one deterministic canonical JSONL line.
    #[must_use]
    pub fn to_jsonl_line(&self) -> String {
        let mut out = String::with_capacity(1024);
        out.push_str(r#"{"schema_version":"#);
        write_json_str(&mut out, &self.schema_version);
        out.push_str(r#","quadruple_id":"#);
        write_json_str(&mut out, &self.quadruple_id);
        out.push_str(r#","toolchain_version":"#);
        write_json_str(&mut out, &self.toolchain_version);
        out.push_str(r#","unit_kind":"#);
        write_json_str(&mut out, self.unit_kind.as_str());
        out.push_str(r#","module":"#);
        write_module_descriptor(&mut out, &self.module);
        out.push_str(r#","l0_intent":"#);
        write_l0_intent(&mut out, &self.l0_intent);
        out.push_str(r#","l1_mid_ir_constraints":"#);
        write_l1_mid_ir(&mut out, &self.mid_ir);
        out.push_str(r#","l2_proof_counterexample":"#);
        write_l2_proof(&mut out, &self.verification);
        out.push_str(r#","l3_physical_cost_profile":"#);
        write_l3_cost(&mut out, &self.physical_cost);
        out.push('}');
        out
    }

    /// Sorts records deterministically per `spec/04` §2.1.3 and serializes them to UTF-8 JSONL.
    #[must_use]
    pub fn sort_and_export_jsonl(records: &mut [Self]) -> String {
        records.sort_by(|a, b| {
            a.module
                .uri
                .cmp(&b.module.uri)
                .then_with(|| {
                    a.l0_intent
                        .span_gftspan1
                        .file_id
                        .cmp(&b.l0_intent.span_gftspan1.file_id)
                })
                .then_with(|| a.l0_intent.fn_def_id.cmp(&b.l0_intent.fn_def_id))
                .then_with(|| {
                    a.l0_intent
                        .span_gftspan1
                        .byte_start
                        .cmp(&b.l0_intent.span_gftspan1.byte_start)
                })
                .then_with(|| a.unit_kind.as_str().cmp(b.unit_kind.as_str()))
        });
        let mut out = String::new();
        for (i, rec) in records.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&rec.to_jsonl_line());
        }
        out
    }
}

fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str(r#"\""#),
            '\\' => out.push_str(r#"\\"#),
            '\n' => out.push_str(r#"\n"#),
            '\r' => out.push_str(r#"\r"#),
            '\t' => out.push_str(r#"\t"#),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_opt_str(out: &mut String, s: Option<&str>) {
    match s {
        Some(v) => write_json_str(out, v),
        None => out.push_str("null"),
    }
}

fn write_json_array<T>(out: &mut String, items: &[T], mut f: impl FnMut(&mut String, &T)) {
    out.push('[');
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        f(out, item);
    }
    out.push(']');
}

fn write_utf16_pos(out: &mut String, p: Utf16Position) {
    let _ = write!(out, r#"{{"line":{},"character":{}}}"#, p.line, p.character);
}

fn write_gftspan1_ref(out: &mut String, r: &Gftspan1Ref) {
    let _ = write!(
        out,
        r#"{{"file_id":{},"span_id":{},"byte_start":{},"byte_end":{},"utf16_start":"#,
        r.file_id, r.span_id, r.byte_start, r.byte_end
    );
    write_utf16_pos(out, r.utf16_start);
    out.push_str(r#","utf16_end":"#);
    write_utf16_pos(out, r.utf16_end);
    out.push('}');
}

fn write_module_descriptor(out: &mut String, m: &ModuleDescriptor) {
    out.push_str(r#"{"name":"#);
    write_json_str(out, &m.name);
    out.push_str(r#","uri":"#);
    write_json_str(out, &m.uri);
    out.push_str(r#","gfi2_gua_sha256":"#);
    write_json_str(out, &m.gfi2_gua_sha256);
    out.push_str(r#","gfi2_priv_sha256":"#);
    write_json_str(out, &m.gfi2_priv_sha256);
    out.push_str(r#","zone":"#);
    write_json_str(out, m.zone.as_str());
    out.push('}');
}

fn write_l0_intent(out: &mut String, l0: &L0Intent) {
    out.push_str(r#"{"symbol":"#);
    write_json_str(out, &l0.symbol);
    let _ = write!(out, r#","fn_def_id":{},"span_gftspan1":"#, l0.fn_def_id);
    write_gftspan1_ref(out, &l0.span_gftspan1);
    out.push_str(r#","ast_kind":"#);
    write_json_str(out, &l0.ast_kind);
    out.push_str(r#","source_excerpt":"#);
    write_json_str(out, &l0.source_excerpt);
    out.push_str(r#","declared_contracts":"#);
    write_json_array(out, &l0.declared_contracts, |o, c| {
        o.push_str(r#"{"kind":"#);
        write_json_str(o, &c.kind);
        o.push_str(r#","name":"#);
        write_opt_str(o, c.name.as_deref());
        o.push_str(r#","expr_src":"#);
        write_json_str(o, &c.expr_src);
        let _ = write!(o, r#","span_id":{}}}"#, c.span_id);
    });
    out.push_str(r#","declared_effects":"#);
    write_json_array(out, &l0.declared_effects, |o, e| write_json_str(o, e));
    out.push_str(r#","decide_hint":"#);
    write_opt_str(out, l0.decide_hint.as_deref());
    out.push('}');
}

fn write_l1_mid_ir(out: &mut String, l1: &L1MidIrConstraints) {
    let d = &l1.opt_deltas;
    let _ = write!(
        out,
        concat!(
            r#"{{"spine_epoch":{},"node_count_pre_opt":{},"node_count_post_opt":{},"block_count":{},"#,
            r#""opt_deltas":{{"ipo_inlined":{},"sccp_changes":{},"gvn_eliminated":{},"egraph_rewrites":{},"#,
            r#""gcm_hoisted":{},"gcm_sunk":{},"slp_packs":{},"dce_eliminated":{}}},"type_refinements":"#
        ),
        l1.spine_epoch,
        l1.node_count_pre_opt,
        l1.node_count_post_opt,
        l1.block_count,
        d.ipo_inlined,
        d.sccp_changes,
        d.gvn_eliminated,
        d.egraph_rewrites,
        d.gcm_hoisted,
        d.gcm_sunk,
        d.slp_packs,
        d.dce_eliminated
    );
    write_json_array(out, &l1.type_refinements, |o, tr| {
        let _ = write!(
            o,
            r#"{{"node_id":{},"span_id":{},"surface_type":"#,
            tr.node_id, tr.span_id
        );
        write_json_str(o, &tr.surface_type);
        let _ = write!(
            o,
            r#","verified_range":{{"min":{},"max":{},"proof_cert_id":"#,
            tr.verified_range.min, tr.verified_range.max
        );
        match tr.verified_range.proof_cert_id {
            Some(id) => {
                let _ = write!(o, "{id}");
            }
            None => o.push_str("null"),
        }
        o.push_str(r#"},"synthesized_repr":"#);
        write_json_str(o, &tr.synthesized_repr);
        let _ = write!(o, r#","bitwidth_saved_bits":{}}}"#, tr.bitwidth_saved_bits);
    });
    out.push_str(r#","perceus_decisions":"#);
    write_json_array(out, &l1.perceus_decisions, |o, pd| {
        let _ = write!(
            o,
            r#"{{"node_id":{},"span_id":{},"opcode":"#,
            pd.node_id, pd.span_id
        );
        write_json_str(o, &pd.opcode);
        o.push_str(r#","uniqueness":"#);
        write_json_str(o, &pd.uniqueness);
        o.push_str(r#","strategy":"#);
        write_json_str(o, &pd.strategy);
        let _ = write!(
            o,
            r#","forbid_cow_clone":{},"aliasing_span_id":"#,
            pd.forbid_cow_clone
        );
        match pd.aliasing_span_id {
            Some(id) => {
                let _ = write!(o, "{id}");
            }
            None => o.push_str("null"),
        }
        o.push('}');
    });
    out.push_str(r#","constraints_smt":"#);
    write_json_array(out, &l1.constraints_smt, |o, sc| {
        let _ = write!(
            o,
            r#"{{"constraint_id":{},"origin_span_id":{},"logic":"#,
            sc.constraint_id, sc.origin_span_id
        );
        write_json_str(o, &sc.logic);
        o.push_str(r#","formula":"#);
        write_json_str(o, &sc.formula);
        o.push('}');
    });
    out.push('}');
}

fn write_l2_proof(out: &mut String, l2: &L2ProofCounterexample) {
    out.push_str(r#"{"verdict":"#);
    write_json_str(out, &l2.verdict);
    out.push_str(r#","proof_tier":"#);
    write_json_str(out, &l2.proof_tier);
    out.push_str(r#","gfc3_cert_sha256":"#);
    write_opt_str(out, l2.gfc3_cert_sha256.as_deref());
    let _ = write!(out, r#","gfc3_bytes":{},"vc_sha256":"#, l2.gfc3_bytes);
    write_opt_str(out, l2.vc_sha256.as_deref());
    let _ = write!(
        out,
        r#","obligations_total":{},"obligations_proved":{},"decide_resolution":{{"hole_id":"#,
        l2.obligations_total, l2.obligations_proved
    );
    match l2.decide_resolution.hole_id {
        Some(id) => {
            let _ = write!(out, "{id}");
        }
        None => out.push_str("null"),
    }
    out.push_str(r#","status":"#);
    write_json_str(out, &l2.decide_resolution.status);
    out.push_str(r#","unique_witness_expr":"#);
    write_opt_str(out, l2.decide_resolution.unique_witness_expr.as_deref());
    out.push_str(r#","ambiguous_witnesses":"#);
    write_json_array(out, &l2.decide_resolution.ambiguous_witnesses, |o, w| {
        write_json_str(o, w);
    });
    out.push_str(r#"},"marco_mus":{"status":"#);
    write_json_str(out, &l2.marco_mus.status);
    let _ = write!(
        out,
        r#","oracle_queries":{},"muses":"#,
        l2.marco_mus.oracle_queries
    );
    write_json_array(out, &l2.marco_mus.muses, |o, m| {
        o.push_str(r#"{"constraint_ids":"#);
        write_json_array(o, &m.constraint_ids, |oo, cid| {
            let _ = write!(oo, "{cid}");
        });
        o.push_str(r#","source_spans":"#);
        write_json_array(o, &m.source_spans, |oo, sp| {
            let _ = write!(
                oo,
                r#"{{"span_id":{},"line":{},"col_utf16":{},"excerpt":"#,
                sp.span_id, sp.line, sp.col_utf16
            );
            write_json_str(oo, &sp.excerpt);
            oo.push('}');
        });
        o.push('}');
    });
    out.push_str(r#","mcses":"#);
    write_json_array(out, &l2.marco_mus.mcses, |o, mcs| {
        write_json_array(o, mcs, |oo, cid| {
            let _ = write!(oo, "{cid}");
        });
    });
    out.push_str(r#","counterexample_model":"#);
    match &l2.marco_mus.counterexample_model {
        None => out.push_str("null"),
        Some(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_str(out, k);
                out.push(':');
                write_json_str(out, v);
            }
            out.push('}');
        }
    }
    out.push_str("}}");
}

fn write_l3_cost(out: &mut String, l3: &L3PhysicalCostProfile) {
    let irc = &l3.irc_regalloc;
    let lay = &l3.layout_outlining;
    let mem = &l3.memory_footprint;
    let cb = &l3.cost_bounds;
    out.push_str(r#"{"target":"#);
    write_json_str(out, &l3.target);
    let _ = write!(
        out,
        concat!(
            r#","irc_regalloc":{{"k_regs":{},"hit_rate_pct":{},"register_assigned":{},"#,
            r#""total_values":{},"spill_slots":{},"actual_spills":{},"moves_coalesced":{}}},"#,
            r#""layout_outlining":{{"ordered_blocks":{},"hot_fallthroughs":{},"cold_blocks_sunk":{},"outlined_spans":"#
        ),
        irc.k_regs,
        irc.hit_rate_pct,
        irc.register_assigned,
        irc.total_values,
        irc.spill_slots,
        irc.actual_spills,
        irc.moves_coalesced,
        lay.ordered_blocks,
        lay.hot_fallthroughs,
        lay.cold_blocks_sunk
    );
    write_json_array(out, &lay.outlined_spans, |o, os| {
        let _ = write!(o, r#"{{"block_id":{},"category":"#, os.block_id);
        write_json_str(o, &os.category);
        o.push_str(r#","section":"#);
        write_json_str(o, &os.section);
        let _ = write!(o, r#","span_id":{}}}"#, os.span_id);
    });
    let _ = write!(
        out,
        concat!(
            r#"}},"memory_footprint":{{"stack_frame_bytes":{},"cps_resumable":{},"#,
            r#""cps_suspension_points":{},"cps_live_fields":{},"cps_frame_bytes":{},"#,
            r#""struct_packing_saved_bytes":{},"heap_alloc_sites":{},"reuse_sites":{},"cow_fallback_sites":{}}},"#,
            r#""cost_bounds":{{"static_cost_ticks":{},"worst_case_fuel":{},"calm_epoch_barriers":{}}}}}"#
        ),
        mem.stack_frame_bytes,
        mem.cps_resumable,
        mem.cps_suspension_points,
        mem.cps_live_fields,
        mem.cps_frame_bytes,
        mem.struct_packing_saved_bytes,
        mem.heap_alloc_sites,
        mem.reuse_sites,
        mem.cow_fallback_sites,
        cb.static_cost_ticks,
        cb.worst_case_fuel,
        cb.calm_epoch_barriers
    );
}

// --- Comprehensive Unit Tests (All 17 Wire Protocols + Malformed Rejections) ---

#[cfg(test)]
#[path = "wire_p1_tests.rs"]
mod p1_tests;

#[cfg(test)]
#[path = "wire_p2_tests.rs"]
mod p2_tests;

#[cfg(test)]
#[path = "wire_p3_tests.rs"]
mod p3_tests;

#[cfg(test)]
#[path = "wire_p4_tests.rs"]
mod p4_tests;
