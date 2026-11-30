//! Frozen wire protocol primitives:
//! - 24-byte `GFABI1` [`Outcome4`] with fail-closed ingress normalization
//! - `PrefixVarint-4` branchless LSB-tag little-endian codec
//! - 48-byte `GFC3-v1 Raw` certificate header constants and layout
//!
//! Bit-exact with `07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` and `machine/wire_protocols_v1.json`.

use core::mem::{align_of, offset_of, size_of};

/// Four-state outcome lattice tag (`OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`).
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
}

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

// ---------------------------------------------------------------------------
// GFC3-v1 Raw 48-byte Header Constants & Layout
// ---------------------------------------------------------------------------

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
}

const _: () = {
    assert!(size_of::<Outcome4>() == 24);
    assert!(align_of::<Outcome4>() == 8);
    assert!(offset_of!(Outcome4, tag) == 0);
    assert!(offset_of!(Outcome4, pad0) == 1);
    assert!(offset_of!(Outcome4, code_or_meta) == 8);
    assert!(offset_of!(Outcome4, payload_or_ptr) == 16);

    assert!(size_of::<Gfc3RawHeader>() == GFC3_RAW_HEADER_BYTES);
    assert!(offset_of!(Gfc3RawHeader, magic) == 0);
    assert!(offset_of!(Gfc3RawHeader, version) == 8);
    assert!(offset_of!(Gfc3RawHeader, flags) == 10);
    assert!(offset_of!(Gfc3RawHeader, payload_len) == 12);
    assert!(offset_of!(Gfc3RawHeader, target_sha256) == 16);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome4_fail_closed_on_bad_tag_or_nonzero_pad() {
        let ok = Outcome4::ok(0xDEAD_BEEF);
        assert_eq!(Outcome4::from_raw_fail_closed(ok), ok);
        assert_eq!(Outcome4::from_le_bytes_fail_closed(ok.to_le_bytes()), ok);

        // tag >= 4 must close to HALT(3)
        for bad_tag in 4u8..=10 {
            let malformed = Outcome4 {
                tag: bad_tag,
                pad0: [0u8; 7],
                code_or_meta: 123,
                payload_or_ptr: 456,
            };
            let closed = Outcome4::from_raw_fail_closed(malformed);
            assert_eq!(closed.tag, Outcome4::TAG_HALT);
            assert_eq!(closed.pad0, [0u8; 7]);
            assert_eq!(closed.code_or_meta, Outcome4::HALT_CODE_MALFORMED_ABI);
            assert_eq!(closed.payload_or_ptr, 0);
        }

        // Any non-zero byte in pad0 must close to HALT(3)
        for idx in 0..7 {
            let mut pad = [0u8; 7];
            pad[idx] = 0x01;
            let malformed = Outcome4 {
                tag: Outcome4::TAG_OK,
                pad0: pad,
                code_or_meta: 0,
                payload_or_ptr: 99,
            };
            let closed = Outcome4::from_raw_fail_closed(malformed);
            assert_eq!(closed.tag, Outcome4::TAG_HALT);
            assert_eq!(closed.pad0, [0u8; 7]);
        }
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
            let (buf, len) = encode_prefix_varint4(val).expect("in-range value must encode");
            assert_eq!(len, expected_len, "wrong encoded length for {val}");
            let (decoded, consumed) =
                decode_prefix_varint4(&buf[..len]).expect("canonical bytes must decode");
            assert_eq!(decoded, val);
            assert_eq!(consumed, expected_len);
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
            decode_prefix_varint4(&[0xF0, 0x01, 0x02, 0x03]),
            Err(PrefixVarintError::InvalidLowNibbleZero)
        );
        // Truncated 2-byte tag
        assert_eq!(
            decode_prefix_varint4(&[0x02]),
            Err(PrefixVarintError::UnexpectedEof)
        );
        // Overlong encodings (0 encoded in 2, 3, 4 bytes)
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
    fn gfc3_raw_header_roundtrip_and_validation() {
        let hdr = Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1024, [0xAB; 32]);
        assert!(hdr.validate().is_ok());
        assert!(hdr.requires_anti_taut());
        assert_eq!(hdr.step_quota(), 16 * (48 + 1024));

        let bytes = hdr.to_le_bytes();
        assert_eq!(&bytes[0..8], b"GFC3RAW\0");
        assert_eq!(Gfc3RawHeader::from_le_bytes(&bytes), hdr);

        let mut bad_flags = hdr;
        bad_flags.flags = 0x0002;
        assert_eq!(bad_flags.validate(), Err(Gfc3HeaderError::NonZeroReservedFlags));

        let mut empty = hdr;
        empty.payload_len = 0;
        assert_eq!(empty.validate(), Err(Gfc3HeaderError::EmptyPayload));

        let mut oversized = hdr;
        oversized.payload_len = GFC3_RAW_MAX_PAYLOAD_LEN + 1;
        assert_eq!(oversized.validate(), Err(Gfc3HeaderError::PayloadTooLarge));
    }
}
