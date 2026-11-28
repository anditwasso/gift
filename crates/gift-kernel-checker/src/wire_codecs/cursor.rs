//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

use std::fmt;

use super::limits::MAX_SYM_LEN;

// ============================================================================
// 3. Unified error type and bounds-checked zero-index cursor.
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    UnexpectedEof,
    TrailingBytes(usize),
    InvalidMagic,
    UnsupportedVersion(u16),
    NonZeroReserved,
    DigestMismatch,
    LengthMismatch { expected: usize, actual: usize },
    NonCanonicalOrder(&'static str),
    NonCanonicalVarint,
    NonContiguousSection,
    DuplicateKey,
    LimitExceeded(&'static str),
    MaxDepthExceeded(usize),
    InvalidUtf8OrNul,
    InvalidOpcode(u8),
    DevHoleForbiddenInStrictMode,
    InvalidDagTopology { idx: u32, child: u32 },
    MissingMandatorySection(&'static str),
    IndexOutOfBounds(&'static str),
    UnsupportedCborFeature(&'static str),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for WireError {}

pub struct Cursor<'a> {
    buf: &'a [u8],
    pub(super) pos: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub(super) fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub(super) fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.pos.checked_add(len).ok_or(WireError::UnexpectedEof)?;
        let slice = self
            .buf
            .get(self.pos..end)
            .ok_or(WireError::UnexpectedEof)?;
        self.pos = end;
        Ok(slice)
    }

    pub(super) fn read_u8(&mut self) -> Result<u8, WireError> {
        let b = self.read_bytes(1)?;
        b.first().copied().ok_or(WireError::UnexpectedEof)
    }

    pub(super) fn read_u16_le(&mut self) -> Result<u16, WireError> {
        let b = self.read_bytes(2)?;
        let arr: [u8; 2] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u16::from_le_bytes(arr))
    }

    pub(super) fn read_u32_le(&mut self) -> Result<u32, WireError> {
        let b = self.read_bytes(4)?;
        let arr: [u8; 4] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u32::from_le_bytes(arr))
    }

    pub(super) fn read_u64_le(&mut self) -> Result<u64, WireError> {
        let b = self.read_bytes(8)?;
        let arr: [u8; 8] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u64::from_le_bytes(arr))
    }

    pub(super) fn read_array_32(&mut self) -> Result<[u8; 32], WireError> {
        let b = self.read_bytes(32)?;
        b.try_into().map_err(|_| WireError::UnexpectedEof)
    }

    pub(super) fn read_utf8_no_nul(&mut self, len: usize) -> Result<String, WireError> {
        if len > MAX_SYM_LEN {
            return Err(WireError::LimitExceeded("symbol len"));
        }
        let raw = self.read_bytes(len)?;
        if raw.contains(&0) {
            return Err(WireError::InvalidUtf8OrNul);
        }
        let s = std::str::from_utf8(raw).map_err(|_| WireError::InvalidUtf8OrNul)?;
        Ok(s.to_owned())
    }

    pub(super) fn finish_exact(&self) -> Result<(), WireError> {
        let rem = self.remaining();
        if rem != 0 {
            return Err(WireError::TrailingBytes(rem));
        }
        Ok(())
    }
}

/// Strictly minimal ULEB128 encoding (rejects redundant leading zero bytes).
pub fn encode_uleb128(mut val: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

pub fn decode_uleb128_canonical(cur: &mut Cursor<'_>) -> Result<u64, WireError> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    let mut byte_count: usize = 0;
    loop {
        let byte = cur.read_u8()?;
        byte_count += 1;
        if byte_count > 10 {
            return Err(WireError::NonCanonicalVarint);
        }
        if byte_count == 10 && byte > 1 {
            return Err(WireError::NonCanonicalVarint);
        }
        // The final byte of a multi-byte encoding cannot be 0 (otherwise non-minimal).
        if byte_count > 1 && byte == 0 {
            return Err(WireError::NonCanonicalVarint);
        }
        let low = u64::from(byte & 0x7F);
        result |= low << shift;
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
}

/// Strictly minimal SLEB128 encoding.
pub fn encode_sleb128(mut val: i64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        let sign_bit = (byte & 0x40) != 0;
        let done = (val == 0 && !sign_bit) || (val == -1 && sign_bit);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

pub fn decode_sleb128_canonical(cur: &mut Cursor<'_>) -> Result<i64, WireError> {
    let start_pos = cur.pos;
    let mut result: i64 = 0;
    let mut shift: u32 = 0;
    let mut byte_count: usize = 0;
    let last_byte: u8;
    loop {
        let byte = cur.read_u8()?;
        byte_count += 1;
        if byte_count > 10 {
            return Err(WireError::NonCanonicalVarint);
        }
        let low = i64::from(byte & 0x7F);
        if shift < 64 {
            result |= low.wrapping_shl(shift);
        }
        shift += 7;
        if (byte & 0x80) == 0 {
            last_byte = byte;
            break;
        }
    }
    if shift < 64 && (last_byte & 0x40) != 0 {
        result |= !0i64 << shift;
    }
    // Round-trip length check guarantees strictly minimal SLEB128.
    let mut re = Vec::with_capacity(10);
    encode_sleb128(result, &mut re);
    let consumed = cur.pos.saturating_sub(start_pos);
    if re.len() != consumed {
        return Err(WireError::NonCanonicalVarint);
    }
    Ok(result)
}

pub(super) fn bounded_cap(count: usize, cap: usize, rem: usize, min_elem: usize) -> usize {
    let max_by_rem = if min_elem == 0 {
        count
    } else {
        match rem.checked_div(min_elem) {
            Some(value) => value,
            None => count,
        }
    };
    count.min(cap).min(max_by_rem)
}
