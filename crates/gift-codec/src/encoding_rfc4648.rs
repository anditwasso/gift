//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! RFC 4648 deterministic, zero-dependency, pure safe Rust encoders and decoders:
//! - Standard Base64 (RFC 4648 Section 4) with strict canonical padding and non-zero
//!   trailing pad-bit rejection.
//! - URL-safe unpadded Base64url (RFC 4648 Section 5 / RFC 7515 JWT/JWS).
//! - Lowercase Hex / Base16 (RFC 4648 Section 8) with case-insensitive decoding.

use std::error::Error;
use std::fmt;

/// Deterministic error returned by RFC 4648 decoders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodingError {
    /// Input byte length is incompatible with the codec quantum.
    InvalidLength {
        expected_multiple: usize,
        actual: usize,
    },
    /// Padding character `=` appeared in an illegal position or in an unpadded codec.
    InvalidPadding { offset: usize },
    /// Trailing unused bits in the final Base64/Base64url quantum were non-zero.
    NonCanonicalPadBits { offset: usize },
    /// Input byte is outside the codec alphabet.
    InvalidByte { byte: u8, offset: usize },
}

impl fmt::Display for EncodingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength {
                expected_multiple,
                actual,
            } => write!(
                f,
                "invalid encoded length {actual} (expected multiple of {expected_multiple})"
            ),
            Self::InvalidPadding { offset } => {
                write!(f, "invalid padding character at byte offset {offset}")
            }
            Self::NonCanonicalPadBits { offset } => {
                write!(f, "non-zero trailing pad bits at byte offset {offset}")
            }
            Self::InvalidByte { byte, offset } => {
                write!(f, "invalid encoded byte 0x{byte:02x} at offset {offset}")
            }
        }
    }
}

impl Error for EncodingError {}

#[inline]
const fn encode_b64_digit(six_bits: u8, url_safe: bool) -> char {
    match six_bits & 0x3F {
        v @ 0..=25 => (b'A' + v) as char,
        v @ 26..=51 => (b'a' + (v - 26)) as char,
        v @ 52..=61 => (b'0' + (v - 52)) as char,
        62 => {
            if url_safe {
                '-'
            } else {
                '+'
            }
        }
        _ => {
            if url_safe {
                '_'
            } else {
                '/'
            }
        }
    }
}

#[inline]
const fn decode_b64_digit(byte: u8, url_safe: bool) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' if !url_safe => Some(62),
        b'/' if !url_safe => Some(63),
        b'-' if url_safe => Some(62),
        b'_' if url_safe => Some(63),
        _ => None,
    }
}

#[inline]
const fn encode_hex_nibble(nibble: u8) -> char {
    match nibble & 0x0F {
        v @ 0..=9 => (b'0' + v) as char,
        v => (b'a' + (v - 10)) as char,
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

fn encode_base64_inner(input: &[u8], url_safe: bool, with_padding: bool) -> String {
    let cap = input.len().div_ceil(3).saturating_mul(4);
    let mut out = String::with_capacity(cap);
    for chunk in input.chunks(3) {
        match chunk {
            [b0, b1, b2] => {
                out.push(encode_b64_digit(b0 >> 2, url_safe));
                out.push(encode_b64_digit(((b0 & 0x03) << 4) | (b1 >> 4), url_safe));
                out.push(encode_b64_digit(((b1 & 0x0F) << 2) | (b2 >> 6), url_safe));
                out.push(encode_b64_digit(b2 & 0x3F, url_safe));
            }
            [b0, b1] => {
                out.push(encode_b64_digit(b0 >> 2, url_safe));
                out.push(encode_b64_digit(((b0 & 0x03) << 4) | (b1 >> 4), url_safe));
                out.push(encode_b64_digit((b1 & 0x0F) << 2, url_safe));
                if with_padding {
                    out.push('=');
                }
            }
            [b0] => {
                out.push(encode_b64_digit(b0 >> 2, url_safe));
                out.push(encode_b64_digit((b0 & 0x03) << 4, url_safe));
                if with_padding {
                    out.push('=');
                    out.push('=');
                }
            }
            _ => {}
        }
    }
    out
}

/// Encodes `input` using standard RFC 4648 Section 4 Base64 with canonical `=` padding.
#[must_use]
pub fn base64_encode(input: &[u8]) -> String {
    encode_base64_inner(input, false, true)
}

/// Decodes standard RFC 4648 Section 4 Base64 with strict canonical padding and
/// non-zero trailing pad-bit rejection.
///
/// # Errors
/// Returns [`EncodingError`] on invalid length, misplaced padding, non-canonical
/// trailing pad bits, or invalid alphabet bytes.
pub fn base64_decode(input: &str) -> Result<Vec<u8>, EncodingError> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return Err(EncodingError::InvalidLength {
            expected_multiple: 4,
            actual: bytes.len(),
        });
    }

    let total_chunks = bytes.len() / 4;
    let mut out = Vec::with_capacity(total_chunks.saturating_mul(3));

    for (chunk_idx, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let base_offset = chunk_idx.saturating_mul(4);
        let is_last = chunk_idx + 1 == total_chunks;
        let [c0, c1, c2, c3] = *chunk;

        if c0 == b'=' {
            return Err(EncodingError::InvalidPadding {
                offset: base_offset,
            });
        }
        if c1 == b'=' {
            return Err(EncodingError::InvalidPadding {
                offset: base_offset + 1,
            });
        }

        let v0 = decode_b64_digit(c0, false).ok_or(EncodingError::InvalidByte {
            byte: c0,
            offset: base_offset,
        })?;
        let v1 = decode_b64_digit(c1, false).ok_or(EncodingError::InvalidByte {
            byte: c1,
            offset: base_offset + 1,
        })?;

        match (c2, c3) {
            (b'=', b'=') => {
                if !is_last {
                    return Err(EncodingError::InvalidPadding {
                        offset: base_offset + 2,
                    });
                }
                if (v1 & 0x0F) != 0 {
                    return Err(EncodingError::NonCanonicalPadBits {
                        offset: base_offset + 1,
                    });
                }
                out.push((v0 << 2) | (v1 >> 4));
            }
            (b'=', _) => {
                return Err(EncodingError::InvalidPadding {
                    offset: base_offset + 2,
                });
            }
            (_, b'=') => {
                if !is_last {
                    return Err(EncodingError::InvalidPadding {
                        offset: base_offset + 3,
                    });
                }
                let v2 = decode_b64_digit(c2, false).ok_or(EncodingError::InvalidByte {
                    byte: c2,
                    offset: base_offset + 2,
                })?;
                if (v2 & 0x03) != 0 {
                    return Err(EncodingError::NonCanonicalPadBits {
                        offset: base_offset + 2,
                    });
                }
                out.push((v0 << 2) | (v1 >> 4));
                out.push(((v1 & 0x0F) << 4) | (v2 >> 2));
            }
            _ => {
                let v2 = decode_b64_digit(c2, false).ok_or(EncodingError::InvalidByte {
                    byte: c2,
                    offset: base_offset + 2,
                })?;
                let v3 = decode_b64_digit(c3, false).ok_or(EncodingError::InvalidByte {
                    byte: c3,
                    offset: base_offset + 3,
                })?;
                out.push((v0 << 2) | (v1 >> 4));
                out.push(((v1 & 0x0F) << 4) | (v2 >> 2));
                out.push(((v2 & 0x03) << 6) | v3);
            }
        }
    }

    Ok(out)
}

/// Encodes `input` using RFC 4648 Section 5 / RFC 7515 URL-safe Base64 without `=` padding.
#[must_use]
pub fn base64url_nopad_encode(input: &[u8]) -> String {
    encode_base64_inner(input, true, false)
}

/// Decodes RFC 4648 Section 5 / RFC 7515 URL-safe unpadded Base64 with strict
/// non-zero trailing pad-bit rejection.
///
/// # Errors
/// Returns [`EncodingError`] on invalid length (`len % 4 == 1`), any `=` padding
/// character, non-canonical trailing pad bits, or invalid alphabet bytes.
pub fn base64url_nopad_decode(input: &str) -> Result<Vec<u8>, EncodingError> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % 4 == 1 {
        return Err(EncodingError::InvalidLength {
            expected_multiple: 4,
            actual: bytes.len(),
        });
    }

    let (chunks, rem) = bytes.as_chunks::<4>();
    let full_count = chunks.len();
    let mut out = Vec::with_capacity(full_count.saturating_mul(3).saturating_add(2));

    for (chunk_idx, chunk) in chunks.iter().enumerate() {
        let base_offset = chunk_idx.saturating_mul(4);
        let [c0, c1, c2, c3] = *chunk;
        for (delta, byte) in [(0usize, c0), (1, c1), (2, c2), (3, c3)] {
            if byte == b'=' {
                return Err(EncodingError::InvalidPadding {
                    offset: base_offset + delta,
                });
            }
        }
        let v0 = decode_b64_digit(c0, true).ok_or(EncodingError::InvalidByte {
            byte: c0,
            offset: base_offset,
        })?;
        let v1 = decode_b64_digit(c1, true).ok_or(EncodingError::InvalidByte {
            byte: c1,
            offset: base_offset + 1,
        })?;
        let v2 = decode_b64_digit(c2, true).ok_or(EncodingError::InvalidByte {
            byte: c2,
            offset: base_offset + 2,
        })?;
        let v3 = decode_b64_digit(c3, true).ok_or(EncodingError::InvalidByte {
            byte: c3,
            offset: base_offset + 3,
        })?;
        out.push((v0 << 2) | (v1 >> 4));
        out.push(((v1 & 0x0F) << 4) | (v2 >> 2));
        out.push(((v2 & 0x03) << 6) | v3);
    }

    let rem_offset = full_count.saturating_mul(4);
    match rem {
        [] => {}
        [c0, c1] => {
            if *c0 == b'=' {
                return Err(EncodingError::InvalidPadding { offset: rem_offset });
            }
            if *c1 == b'=' {
                return Err(EncodingError::InvalidPadding {
                    offset: rem_offset + 1,
                });
            }
            let v0 = decode_b64_digit(*c0, true).ok_or(EncodingError::InvalidByte {
                byte: *c0,
                offset: rem_offset,
            })?;
            let v1 = decode_b64_digit(*c1, true).ok_or(EncodingError::InvalidByte {
                byte: *c1,
                offset: rem_offset + 1,
            })?;
            if (v1 & 0x0F) != 0 {
                return Err(EncodingError::NonCanonicalPadBits {
                    offset: rem_offset + 1,
                });
            }
            out.push((v0 << 2) | (v1 >> 4));
        }
        [c0, c1, c2] => {
            for (delta, byte) in [(0usize, *c0), (1, *c1), (2, *c2)] {
                if byte == b'=' {
                    return Err(EncodingError::InvalidPadding {
                        offset: rem_offset + delta,
                    });
                }
            }
            let v0 = decode_b64_digit(*c0, true).ok_or(EncodingError::InvalidByte {
                byte: *c0,
                offset: rem_offset,
            })?;
            let v1 = decode_b64_digit(*c1, true).ok_or(EncodingError::InvalidByte {
                byte: *c1,
                offset: rem_offset + 1,
            })?;
            let v2 = decode_b64_digit(*c2, true).ok_or(EncodingError::InvalidByte {
                byte: *c2,
                offset: rem_offset + 2,
            })?;
            if (v2 & 0x03) != 0 {
                return Err(EncodingError::NonCanonicalPadBits {
                    offset: rem_offset + 2,
                });
            }
            out.push((v0 << 2) | (v1 >> 4));
            out.push(((v1 & 0x0F) << 4) | (v2 >> 2));
        }
        _ => {
            return Err(EncodingError::InvalidLength {
                expected_multiple: 4,
                actual: bytes.len(),
            });
        }
    }

    Ok(out)
}

/// Encodes `input` as lowercase RFC 4648 Section 8 hexadecimal (`0-9a-f`).
#[must_use]
pub fn hex_lower_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().saturating_mul(2));
    for &byte in input {
        out.push(encode_hex_nibble(byte >> 4));
        out.push(encode_hex_nibble(byte & 0x0F));
    }
    out
}

/// Decodes RFC 4648 Section 8 hexadecimal (accepting both lowercase and uppercase digits).
///
/// # Errors
/// Returns [`EncodingError`] on odd length or any non-hexadecimal byte.
pub fn hex_decode(input: &str) -> Result<Vec<u8>, EncodingError> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(EncodingError::InvalidLength {
            expected_multiple: 2,
            actual: bytes.len(),
        });
    }

    let mut out = Vec::with_capacity(bytes.len() / 2);
    for (pair_idx, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let base_offset = pair_idx.saturating_mul(2);
        let [hi_b, lo_b] = *pair;
        let hi = decode_hex_nibble(hi_b).ok_or(EncodingError::InvalidByte {
            byte: hi_b,
            offset: base_offset,
        })?;
        let lo = decode_hex_nibble(lo_b).ok_or(EncodingError::InvalidByte {
            byte: lo_b,
            offset: base_offset + 1,
        })?;
        out.push((hi << 4) | lo);
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc4648_section_10_base64_and_hex_vectors() {
        let b64_vectors: [(&[u8], &str); 7] = [
            (b"", ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
        ];
        for (plain, expected) in b64_vectors {
            let encoded = base64_encode(plain);
            assert_eq!(encoded, expected);
            let decoded = base64_decode(&encoded).expect("canonical RFC 4648 vector must decode");
            assert_eq!(decoded, plain);
        }

        let hex_vectors: [(&[u8], &str); 7] = [
            (b"", ""),
            (b"f", "66"),
            (b"fo", "666f"),
            (b"foo", "666f6f"),
            (b"foob", "666f6f62"),
            (b"fooba", "666f6f6261"),
            (b"foobar", "666f6f626172"),
        ];
        for (plain, expected) in hex_vectors {
            let encoded = hex_lower_encode(plain);
            assert_eq!(encoded, expected);
            assert_eq!(hex_decode(&encoded).expect("lowercase hex"), plain);
            assert_eq!(
                hex_decode(&encoded.to_ascii_uppercase()).expect("uppercase hex"),
                plain
            );
        }
    }

    #[test]
    fn base64_rejects_non_canonical_pad_bits_and_bad_padding() {
        // Canonical for b"f" is "Zg=="; 'h' sets low pad bit 0x01.
        assert_eq!(
            base64_decode("Zh=="),
            Err(EncodingError::NonCanonicalPadBits { offset: 1 })
        );
        // Canonical for b"fo" is "Zm8="; '9' sets low pad bit 0x01.
        assert_eq!(
            base64_decode("Zm9="),
            Err(EncodingError::NonCanonicalPadBits { offset: 2 })
        );
        // Padding in non-final quantum must fail.
        assert_eq!(
            base64_decode("Zg==Zg=="),
            Err(EncodingError::InvalidPadding { offset: 2 })
        );
        // Unpadded or bad length must fail.
        assert_eq!(
            base64_decode("Zg"),
            Err(EncodingError::InvalidLength {
                expected_multiple: 4,
                actual: 2,
            })
        );
    }

    #[test]
    fn base64url_nopad_roundtrip_and_strict_pad_bits() {
        let sample = [0xFB_u8, 0xEF, 0xFF, 0x00, 0x7F];
        let encoded = base64url_nopad_encode(&sample);
        assert!(!encoded.contains('+'));
        assert!(!encoded.contains('/'));
        assert!(!encoded.contains('='));
        assert!(encoded.contains('-') || encoded.contains('_'));
        assert_eq!(
            base64url_nopad_decode(&encoded).expect("url-safe nopad decode"),
            sample
        );

        // RFC 4648 Section 10 unpadded variants
        assert_eq!(base64url_nopad_encode(b"f"), "Zg");
        assert_eq!(base64url_nopad_encode(b"fo"), "Zm8");
        assert_eq!(base64url_nopad_decode("Zg").expect("f"), b"f");
        assert_eq!(base64url_nopad_decode("Zm8").expect("fo"), b"fo");

        // Rejects padding and non-canonical trailing bits
        assert_eq!(
            base64url_nopad_decode("Zg=="),
            Err(EncodingError::InvalidPadding { offset: 2 })
        );
        assert_eq!(
            base64url_nopad_decode("Zh"),
            Err(EncodingError::NonCanonicalPadBits { offset: 1 })
        );
        assert_eq!(
            base64url_nopad_decode("Zm9"),
            Err(EncodingError::NonCanonicalPadBits { offset: 2 })
        );
        assert_eq!(
            base64url_nopad_decode("A"),
            Err(EncodingError::InvalidLength {
                expected_multiple: 4,
                actual: 1,
            })
        );
    }

    #[test]
    fn hex_decode_rejects_odd_length_and_invalid_bytes() {
        assert_eq!(
            hex_decode("abc"),
            Err(EncodingError::InvalidLength {
                expected_multiple: 2,
                actual: 3,
            })
        );
        assert_eq!(
            hex_decode("6g"),
            Err(EncodingError::InvalidByte {
                byte: b'g',
                offset: 1,
            })
        );
    }
}
