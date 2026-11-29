// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! Canonical 128-bit RFC 9562 UUIDv7 implementation for Pure Unified Gift.
//!
//! Layout per RFC 9562 Section 5.7 (big-endian network byte order):
//! - Octets 0..=5  (48 bits): `unix_ts_ms` (unsigned Unix epoch milliseconds)
//! - Octet  6      (4 bits):  version nibble `0b0111` (`0x7`)
//! - Octets 6..=7  (12 bits): `rand_a` (12-bit sub-millisecond / random bits)
//! - Octet  8      (2 bits):  RFC 4122 variant bits `0b10`
//! - Octets 8..=15 (62 bits): `rand_b` (62-bit random bits)
//!
//! Because `unix_ts_ms` occupies the most-significant 48 bits in big-endian
//! order and `to_canonical_string` formats lowercase hexadecimal digits in
//! octet order, lexicographic string order == byte order == timestamp order.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Maximum 48-bit unsigned Unix timestamp in milliseconds (`2^48 - 1`).
pub const MAX_UNIX_TS_MS: u64 = 0xFFFF_FFFF_FFFF;

/// Canonical UUIDv7 version nibble per RFC 9562 Section 5.7.
pub const UUID_VERSION_7: u8 = 0x7;

/// Bitmask for the 4-bit version field in octet 6.
const VERSION_SHIFT: u8 = 4;

/// Shifted version 7 prefix for octet 6 (`0x70`).
const VERSION_7_PREFIX: u8 = 0x70;

/// Bitmask for the 12-bit `rand_a` field.
const RAND_A_MASK: u16 = 0x0FFF;

/// Bitmask for the top 2 variant bits in octet 8 (`0b1100_0000`).
const VARIANT_MASK: u8 = 0xC0;

/// RFC 4122 variant prefix in octet 8 (`0b1000_0000`).
const VARIANT_RFC4122_PREFIX: u8 = 0x80;

/// Bitmask for the low 6 random bits in octet 8 (`0b0011_1111`).
const VARIANT_PAYLOAD_MASK: u8 = 0x3F;

/// Exact ASCII byte length of a canonical hyphenated UUID (`8-4-4-4-12`).
pub const CANONICAL_STR_LEN: usize = 36;

/// Error returned when constructing or parsing a canonical RFC 9562 [`UuidV7`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum UuidError {
    /// Provided `unix_ts_ms` exceeds the 48-bit RFC 9562 maximum (`0xFFFF_FFFF_FFFF`).
    TimestampOverflow { unix_ts_ms: u64 },
    /// Input string length is not exactly 36 ASCII bytes.
    InvalidLength { actual: usize },
    /// Expected ASCII hyphen `'-'` at a canonical separator offset (`8`, `13`, `18`, `23`).
    InvalidHyphen { position: usize },
    /// Encountered a non-hexadecimal ASCII byte at the given offset.
    InvalidHexDigit { position: usize },
    /// Parsed UUID does not carry version nibble `7`.
    InvalidVersion { actual: u8 },
    /// Parsed UUID does not carry the RFC 4122 variant bits `0b10`.
    InvalidVariant { octet: u8 },
}

impl fmt::Display for UuidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TimestampOverflow { unix_ts_ms } => write!(
                f,
                "UUIDv7 timestamp {unix_ts_ms} exceeds 48-bit maximum {MAX_UNIX_TS_MS}"
            ),
            Self::InvalidLength { actual } => write!(
                f,
                "UUIDv7 canonical string must be {CANONICAL_STR_LEN} bytes, got {actual}"
            ),
            Self::InvalidHyphen { position } => {
                write!(f, "UUIDv7 expected '-' separator at byte offset {position}")
            }
            Self::InvalidHexDigit { position } => {
                write!(
                    f,
                    "UUIDv7 invalid hexadecimal digit at byte offset {position}"
                )
            }
            Self::InvalidVersion { actual } => {
                write!(f, "UUIDv7 expected version {UUID_VERSION_7}, got {actual}")
            }
            Self::InvalidVariant { octet } => {
                write!(
                    f,
                    "UUIDv7 expected RFC 4122 variant bits 0b10 in octet 8, got 0x{octet:02x}"
                )
            }
        }
    }
}

impl Error for UuidError {}

/// Canonical 128-bit RFC 9562 UUIDv7 value.
///
/// Derived `PartialOrd` and `Ord` compare the 16 big-endian octets
/// lexicographically, matching both canonical string ordering and
/// chronological `unix_ts_ms` ordering.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UuidV7([u8; 16]);

impl UuidV7 {
    /// Constructs a canonical RFC 9562 UUIDv7 from its 48-bit millisecond
    /// timestamp, 12-bit `rand_a`, and 62-bit `rand_b` components.
    ///
    /// Sets version nibble `0x7` (bits 48..51) and RFC 4122 variant bits `0b10`
    /// (bits 64..65) strictly per RFC 9562 Section 5.7.
    ///
    /// Rejects any `unix_ts_ms > 0xFFFF_FFFF_FFFF`.
    pub const fn from_parts(
        unix_ts_ms: u64,
        rand_a_12bit: u16,
        rand_b_62bit: u64,
    ) -> Result<Self, UuidError> {
        if unix_ts_ms > MAX_UNIX_TS_MS {
            return Err(UuidError::TimestampOverflow { unix_ts_ms });
        }

        let [_, _, t0, t1, t2, t3, t4, t5] = unix_ts_ms.to_be_bytes();
        let masked_a = rand_a_12bit & RAND_A_MASK;
        let b6 = VERSION_7_PREFIX | ((masked_a >> 8) as u8);
        let b7 = (masked_a & 0x00FF) as u8;

        let [r0, r1, r2, r3, r4, r5, r6, r7] = rand_b_62bit.to_be_bytes();
        let b8 = VARIANT_RFC4122_PREFIX | (r0 & VARIANT_PAYLOAD_MASK);

        Ok(Self([
            t0, t1, t2, t3, t4, t5, b6, b7, b8, r1, r2, r3, r4, r5, r6, r7,
        ]))
    }

    /// Returns a shared reference to the raw 16 big-endian octets.
    #[inline]
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Consumes the identifier and returns the raw 16 big-endian octets.
    #[inline]
    #[must_use]
    pub const fn into_bytes(self) -> [u8; 16] {
        self.0
    }

    /// Extracts the 48-bit Unix epoch timestamp in milliseconds.
    #[inline]
    #[must_use]
    pub const fn timestamp_ms(&self) -> u64 {
        let [t0, t1, t2, t3, t4, t5, ..] = self.0;
        u64::from_be_bytes([0, 0, t0, t1, t2, t3, t4, t5])
    }

    /// Extracts the 4-bit UUID version nibble (always `7` for valid [`UuidV7`]).
    #[inline]
    #[must_use]
    pub const fn version(&self) -> u8 {
        let [_, _, _, _, _, _, b6, ..] = self.0;
        b6 >> VERSION_SHIFT
    }

    /// Returns `true` if the variant bits in octet 8 match RFC 4122 (`0b10`).
    #[inline]
    #[must_use]
    pub const fn variant_rfc4122(&self) -> bool {
        let [_, _, _, _, _, _, _, _, b8, ..] = self.0;
        (b8 & VARIANT_MASK) == VARIANT_RFC4122_PREFIX
    }

    /// Formats the UUIDv7 in strict lowercase canonical `8-4-4-4-12` hyphenated form.
    #[must_use]
    pub fn to_canonical_string(&self) -> String {
        let mut out = String::with_capacity(CANONICAL_STR_LEN);
        for (idx, &octet) in self.0.iter().enumerate() {
            if matches!(idx, 4 | 6 | 8 | 10) {
                out.push('-');
            }
            out.push(nibble_to_lower_hex(octet >> 4));
            out.push(nibble_to_lower_hex(octet & 0x0F));
        }
        out
    }

    /// Parses a strict 36-character RFC 9562 hyphenated UUIDv7 string (`8-4-4-4-12`).
    ///
    /// Accepts lowercase or uppercase ASCII hexadecimal digits and validates
    /// exact length, hyphen positions, version nibble `7`, and RFC 4122 variant `0b10`.
    pub fn parse(s: &str) -> Result<Self, UuidError> {
        let raw = s.as_bytes();
        if raw.len() != CANONICAL_STR_LEN {
            return Err(UuidError::InvalidLength { actual: raw.len() });
        }

        let mut octets = [0u8; 16];
        let mut iter = raw.iter().copied().enumerate();

        for (octet_idx, slot) in octets.iter_mut().enumerate() {
            if matches!(octet_idx, 4 | 6 | 8 | 10) {
                let Some((pos, sep)) = iter.next() else {
                    return Err(UuidError::InvalidLength { actual: raw.len() });
                };
                if sep != b'-' {
                    return Err(UuidError::InvalidHyphen { position: pos });
                }
            }

            let Some((hi_pos, hi_ch)) = iter.next() else {
                return Err(UuidError::InvalidLength { actual: raw.len() });
            };
            let hi =
                decode_hex_nibble(hi_ch).ok_or(UuidError::InvalidHexDigit { position: hi_pos })?;

            let Some((lo_pos, lo_ch)) = iter.next() else {
                return Err(UuidError::InvalidLength { actual: raw.len() });
            };
            let lo =
                decode_hex_nibble(lo_ch).ok_or(UuidError::InvalidHexDigit { position: lo_pos })?;

            *slot = (hi << 4) | lo;
        }

        let candidate = Self(octets);
        let ver = candidate.version();
        if ver != UUID_VERSION_7 {
            return Err(UuidError::InvalidVersion { actual: ver });
        }
        if !candidate.variant_rfc4122() {
            let [_, _, _, _, _, _, _, _, b8, ..] = candidate.0;
            return Err(UuidError::InvalidVariant { octet: b8 });
        }
        Ok(candidate)
    }
}

impl fmt::Display for UuidV7 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_canonical_string())
    }
}

impl FromStr for UuidV7 {
    type Err = UuidError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[inline]
const fn nibble_to_lower_hex(nibble: u8) -> char {
    match nibble & 0x0F {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        9 => '9',
        10 => 'a',
        11 => 'b',
        12 => 'c',
        13 => 'd',
        14 => 'e',
        _ => 'f',
    }
}

#[inline]
const fn decode_hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc9562_appendix_a6_bit_layout_and_roundtrip() {
        let ts_ms: u64 = 0x017F_22E2_79B0;
        let rand_a: u16 = 0x0CC3;
        let rand_b: u64 = 0x18C4_DC0C_0C07_398F;

        let id = match UuidV7::from_parts(ts_ms, rand_a, rand_b) {
            Ok(val) => val,
            Err(err) => panic!("valid RFC 9562 Appendix A.6 inputs failed: {err}"),
        };

        assert_eq!(id.timestamp_ms(), ts_ms);
        assert_eq!(id.version(), 7);
        assert!(id.variant_rfc4122());

        let expected = "017f22e2-79b0-7cc3-98c4-dc0c0c07398f";
        assert_eq!(id.to_canonical_string(), expected);
        assert_eq!(id.to_string(), expected);

        let parsed_lower = UuidV7::parse(expected);
        assert_eq!(parsed_lower, Ok(id));

        let parsed_upper = UuidV7::parse("017F22E2-79B0-7CC3-98C4-DC0C0C07398F");
        assert_eq!(parsed_upper, Ok(id));
    }

    #[test]
    fn rejects_timestamp_overflow_and_invalid_strings() {
        assert_eq!(
            UuidV7::from_parts(MAX_UNIX_TS_MS + 1, 0, 0),
            Err(UuidError::TimestampOverflow {
                unix_ts_ms: MAX_UNIX_TS_MS + 1,
            })
        );

        assert!(UuidV7::from_parts(MAX_UNIX_TS_MS, 0x0FFF, u64::MAX).is_ok());

        assert_eq!(
            UuidV7::parse("017f22e2-79b0-7cc3-98c4"),
            Err(UuidError::InvalidLength { actual: 23 })
        );
        assert_eq!(
            UuidV7::parse("017f22e2_79b0-7cc3-98c4-dc0c0c07398f"),
            Err(UuidError::InvalidHyphen { position: 8 })
        );
        assert_eq!(
            UuidV7::parse("017f22e2-79b0-7cc3-98c4-dc0c0c07398z"),
            Err(UuidError::InvalidHexDigit { position: 35 })
        );
        // Version 4 instead of 7
        assert_eq!(
            UuidV7::parse("017f22e2-79b0-4cc3-98c4-dc0c0c07398f"),
            Err(UuidError::InvalidVersion { actual: 4 })
        );
        // Variant bits 0b11 (0xd8) instead of 0b10
        assert_eq!(
            UuidV7::parse("017f22e2-79b0-7cc3-d8c4-dc0c0c07398f"),
            Err(UuidError::InvalidVariant { octet: 0xd8 })
        );
    }

    #[test]
    fn strict_monotonic_time_byte_and_string_ordering() {
        let timestamps = [
            0u64,
            1,
            1_700_000_000_000,
            1_700_000_000_001,
            MAX_UNIX_TS_MS,
        ];
        let mut ids = Vec::with_capacity(timestamps.len());
        for (i, &ts) in timestamps.iter().enumerate() {
            let rand_a = 0x0FFFu16.saturating_sub(i as u16);
            let rand_b = u64::MAX.saturating_sub(i as u64);
            match UuidV7::from_parts(ts, rand_a, rand_b) {
                Ok(id) => ids.push(id),
                Err(err) => panic!("unexpected construction failure: {err}"),
            }
        }

        for pair in ids.windows(2) {
            if let [earlier, later] = pair {
                assert!(earlier.timestamp_ms() < later.timestamp_ms());
                assert!(earlier < later);
                assert!(earlier.as_bytes() < later.as_bytes());
                assert!(earlier.to_canonical_string() < later.to_canonical_string());
            }
        }
    }
}
