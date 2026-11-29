// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M4)
//!
//! Deterministic RFC 2104 HMAC-SHA256 and RFC 5869 HKDF-SHA256 built strictly
//! on workspace `sha2` with zero unsafe code, zero slice indexing, and
//! zeroizing key-pad material.

use std::error::Error;
use std::fmt;
use std::sync::atomic::{Ordering, compiler_fence};

use sha2::{Digest, Sha256};

/// HMAC-SHA256 compression block size in octets (RFC 2104 / FIPS 198-1).
pub const HMAC_SHA256_BLOCK_LEN: usize = 64;
/// SHA-256 output digest length in octets (`HashLen`).
pub const SHA256_DIGEST_LEN: usize = 32;
/// Maximum HKDF-SHA256 output keying material length (`255 * HashLen` = `8160` octets).
pub const HKDF_SHA256_MAX_OUTPUT_LEN: usize = 255 * SHA256_DIGEST_LEN;

const IPAD_BYTE: u8 = 0x36;
const OPAD_BYTE: u8 = 0x5c;

/// Canonical diagnostic code for HKDF output lengths exceeding `255 * HashLen`.
pub const ERR_HKDF_OUTPUT_TOO_LONG: &str = "E-SEC-HKDF-OUTPUT-TOO-LONG";
/// Canonical diagnostic code for HKDF-Expand pseudorandom keys shorter than `HashLen`.
pub const ERR_HKDF_INVALID_PRK: &str = "E-SEC-HKDF-INVALID-PRK";

/// Errors returned by RFC 5869 HKDF-SHA256 operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HkdfError {
    /// Requested output keying material exceeds `255 * HashLen` (`8160` bytes).
    OutputTooLong { requested: usize, max: usize },
    /// Pseudorandom key (PRK) is shorter than `HashLen` (`32` bytes).
    InvalidPrkLength { len: usize, min_len: usize },
}

impl HkdfError {
    /// Returns the canonical diagnostic code for this HKDF error.
    #[must_use]
    pub const fn diagnostic_code(self) -> &'static str {
        match self {
            Self::OutputTooLong { .. } => ERR_HKDF_OUTPUT_TOO_LONG,
            Self::InvalidPrkLength { .. } => ERR_HKDF_INVALID_PRK,
        }
    }
}

impl fmt::Display for HkdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutputTooLong { requested, max } => write!(
                f,
                "[{ERR_HKDF_OUTPUT_TOO_LONG}] requested HKDF output length {requested} exceeds max {max}"
            ),
            Self::InvalidPrkLength { len, min_len } => write!(
                f,
                "[{ERR_HKDF_INVALID_PRK}] HKDF PRK length {len} is below required HashLen {min_len}"
            ),
        }
    }
}

impl Error for HkdfError {}

/// Streaming RFC 2104 HMAC-SHA256 state with automatic key-pad zeroization on drop.
#[derive(Clone)]
pub struct HmacSha256 {
    inner: Sha256,
    opad: [u8; HMAC_SHA256_BLOCK_LEN],
}

impl HmacSha256 {
    /// Initializes an HMAC-SHA256 instance from `key`.
    #[must_use]
    pub fn new(key: &[u8]) -> Self {
        let mut key_block = [0_u8; HMAC_SHA256_BLOCK_LEN];
        if key.len() > HMAC_SHA256_BLOCK_LEN {
            let mut hashed: [u8; SHA256_DIGEST_LEN] = Sha256::digest(key).into();
            for (dst, &src) in key_block.iter_mut().zip(hashed.iter()) {
                *dst = src;
            }
            zeroize_digest(&mut hashed);
        } else {
            for (dst, &src) in key_block.iter_mut().zip(key.iter()) {
                *dst = src;
            }
        }

        let mut ipad = [0_u8; HMAC_SHA256_BLOCK_LEN];
        let mut opad = [0_u8; HMAC_SHA256_BLOCK_LEN];
        for ((ip, op), &k) in ipad.iter_mut().zip(opad.iter_mut()).zip(key_block.iter()) {
            *ip = k ^ IPAD_BYTE;
            *op = k ^ OPAD_BYTE;
        }
        zeroize_block(&mut key_block);

        let mut inner = Sha256::new();
        inner.update(ipad);
        zeroize_block(&mut ipad);

        Self { inner, opad }
    }

    /// Feeds additional message bytes into the inner HMAC hash.
    pub fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
    }

    /// Finalizes and returns the 32-byte HMAC-SHA256 tag.
    #[must_use]
    pub fn finalize(self) -> [u8; SHA256_DIGEST_LEN] {
        let mut inner_digest: [u8; SHA256_DIGEST_LEN] = self.inner.clone().finalize().into();
        let mut outer = Sha256::new();
        outer.update(self.opad);
        outer.update(inner_digest);
        zeroize_digest(&mut inner_digest);
        outer.finalize().into()
    }
}

impl fmt::Debug for HmacSha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HmacSha256([REDACTED])")
    }
}

impl Drop for HmacSha256 {
    fn drop(&mut self) {
        zeroize_block(&mut self.opad);
    }
}

fn zeroize_block(block: &mut [u8; HMAC_SHA256_BLOCK_LEN]) {
    for byte in block.iter_mut() {
        *byte = core::hint::black_box(0_u8);
        let _ = core::hint::black_box(*byte);
        compiler_fence(Ordering::SeqCst);
    }
    let _ = core::hint::black_box(block.as_slice());
    compiler_fence(Ordering::SeqCst);
}

fn zeroize_digest(digest: &mut [u8; SHA256_DIGEST_LEN]) {
    for byte in digest.iter_mut() {
        *byte = core::hint::black_box(0_u8);
        let _ = core::hint::black_box(*byte);
        compiler_fence(Ordering::SeqCst);
    }
    let _ = core::hint::black_box(digest.as_slice());
    compiler_fence(Ordering::SeqCst);
}

/// Computes RFC 2104 HMAC-SHA256(`key`, `data`).
#[must_use]
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; SHA256_DIGEST_LEN] {
    let mut mac = HmacSha256::new(key);
    mac.update(data);
    mac.finalize()
}

/// Verifies an HMAC-SHA256 tag in constant time over the 32-byte digest.
#[must_use]
pub fn hmac_sha256_verify(key: &[u8], data: &[u8], expected_tag: &[u8]) -> bool {
    if expected_tag.len() != SHA256_DIGEST_LEN {
        return false;
    }
    let mut actual = hmac_sha256(key, data);
    let mut diff: u8 = 0;
    for (&a, &b) in actual.iter().zip(expected_tag.iter()) {
        diff |= core::hint::black_box(a ^ b);
    }
    zeroize_digest(&mut actual);
    core::hint::black_box(diff) == 0
}

/// RFC 5869 Section 2.2 HKDF-Extract (`PRK = HMAC-SHA256(salt, ikm)`).
///
/// If `salt` is empty, it defaults to `HashLen` (`32`) zero octets per RFC 5869.
#[must_use]
pub fn hkdf_extract(salt: &[u8], ikm: &[u8]) -> [u8; SHA256_DIGEST_LEN] {
    let zero_salt = [0_u8; SHA256_DIGEST_LEN];
    let effective_salt = if salt.is_empty() { &zero_salt } else { salt };
    hmac_sha256(effective_salt, ikm)
}

/// RFC 5869 Section 2.3 HKDF-Expand deriving `okm_len` bytes from `prk` and `info`.
pub fn hkdf_expand(prk: &[u8], info: &[u8], okm_len: usize) -> Result<Vec<u8>, HkdfError> {
    if prk.len() < SHA256_DIGEST_LEN {
        return Err(HkdfError::InvalidPrkLength {
            len: prk.len(),
            min_len: SHA256_DIGEST_LEN,
        });
    }
    if okm_len > HKDF_SHA256_MAX_OUTPUT_LEN {
        return Err(HkdfError::OutputTooLong {
            requested: okm_len,
            max: HKDF_SHA256_MAX_OUTPUT_LEN,
        });
    }
    if okm_len == 0 {
        return Ok(Vec::new());
    }

    let blocks = okm_len.div_ceil(SHA256_DIGEST_LEN);
    let mut okm = Vec::with_capacity(blocks * SHA256_DIGEST_LEN);
    let mut prev: [u8; SHA256_DIGEST_LEN] = [0_u8; SHA256_DIGEST_LEN];
    let mut has_prev = false;

    for counter in 1..=blocks {
        let mut mac = HmacSha256::new(prk);
        if has_prev {
            mac.update(&prev);
        }
        mac.update(info);
        mac.update(&[counter as u8]);
        prev = mac.finalize();
        has_prev = true;
        okm.extend_from_slice(&prev);
    }

    zeroize_digest(&mut prev);
    okm.truncate(okm_len);
    Ok(okm)
}

/// One-shot RFC 5869 HKDF-SHA256 (`hkdf_extract` followed by `hkdf_expand`).
pub fn hkdf_sha256(
    salt: &[u8],
    ikm: &[u8],
    info: &[u8],
    okm_len: usize,
) -> Result<Vec<u8>, HkdfError> {
    let mut prk = hkdf_extract(salt, ikm);
    let result = hkdf_expand(&prk, info, okm_len);
    zeroize_digest(&mut prk);
    result
}

#[cfg(test)]
mod hkdf_hmac_rfc5869_tests {
    use super::*;

    fn hex_to_bytes(hex: &str) -> Vec<u8> {
        let bytes = hex.as_bytes();
        let mut out = Vec::with_capacity(bytes.len() / 2);
        let (chunks, rem) = bytes.as_chunks::<2>();
        assert!(rem.is_empty());
        for &[hi, lo] in chunks {
            let h = char::from(hi).to_digit(16).expect("hex hi") as u8;
            let l = char::from(lo).to_digit(16).expect("hex lo") as u8;
            out.push((h << 4) | l);
        }
        out
    }

    #[test]
    fn rfc4231_hmac_sha256_test_vectors() {
        // Test Case 1
        let key1 = [0x0b_u8; 20];
        let mac1 = hmac_sha256(&key1, b"Hi There");
        assert_eq!(
            mac1.as_slice(),
            hex_to_bytes("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7")
                .as_slice()
        );
        assert!(hmac_sha256_verify(&key1, b"Hi There", &mac1));
        assert!(!hmac_sha256_verify(&key1, b"Hi There!", &mac1));

        // Test Case 2
        let mac2 = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            mac2.as_slice(),
            hex_to_bytes("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843")
                .as_slice()
        );
    }

    #[test]
    fn rfc5869_appendix_a_test_case_1() {
        let ikm = [0x0b_u8; 22];
        let salt = hex_to_bytes("000102030405060708090a0b0c");
        let info = hex_to_bytes("f0f1f2f3f4f5f6f7f8f9");
        let prk = hkdf_extract(&salt, &ikm);
        assert_eq!(
            prk.as_slice(),
            hex_to_bytes("077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5")
                .as_slice()
        );
        let okm = hkdf_expand(&prk, &info, 42).expect("tc1 expand");
        assert_eq!(
            okm,
            hex_to_bytes(
                "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
            )
        );
    }

    #[test]
    fn rfc5869_appendix_a_test_case_2() {
        let ikm: Vec<u8> = (0x00_u8..=0x4f_u8).collect();
        let salt: Vec<u8> = (0x60_u8..=0xaf_u8).collect();
        let info: Vec<u8> = (0xb0_u8..=0xff_u8).collect();
        let prk = hkdf_extract(&salt, &ikm);
        assert_eq!(
            prk.as_slice(),
            hex_to_bytes("06a6b88c5853361a06104c9ceb35b45cef760014904671014a193f40c15fc244")
                .as_slice()
        );
        let okm = hkdf_expand(&prk, &info, 82).expect("tc2 expand");
        assert_eq!(
            okm,
            hex_to_bytes(
                "b11e398dc80327a1c8e7f78c596a49344f012eda2d4efad8a050cc4c19afa97c59045a99cac7827271cb41c65e590e09da3275600c2f09b8367793a9aca3db71cc30c58179ec3e87c14c01d5c1f3434f1d87"
            )
        );
    }

    #[test]
    fn rfc5869_appendix_a_test_case_3() {
        let ikm = [0x0b_u8; 22];
        let prk = hkdf_extract(&[], &ikm);
        assert_eq!(
            prk.as_slice(),
            hex_to_bytes("19ef24a32c717b167f33a91d6f648bdf96596776afdb6377ac434c1c293ccb04")
                .as_slice()
        );
        let okm = hkdf_sha256(&[], &ikm, &[], 42).expect("tc3 hkdf");
        assert_eq!(
            okm,
            hex_to_bytes(
                "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8"
            )
        );
    }

    #[test]
    fn hkdf_rejects_oversized_output_and_short_prk() {
        let short = hkdf_expand(&[0_u8; 31], b"ctx", 32).unwrap_err();
        assert_eq!(short.diagnostic_code(), ERR_HKDF_INVALID_PRK);

        let too_long =
            hkdf_expand(&[0_u8; 32], b"ctx", HKDF_SHA256_MAX_OUTPUT_LEN + 1).unwrap_err();
        assert_eq!(too_long.diagnostic_code(), ERR_HKDF_OUTPUT_TOO_LONG);

        assert_eq!(
            hkdf_expand(&[0_u8; 32], b"ctx", 0).unwrap(),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn hmac_sha256_verify_rejects_every_single_bit_flip_and_length_mismatch() {
        let key = b"gift-constant-time-audit-key-2026";
        let msg = b"canonical-signed-payload";
        let tag = hmac_sha256(key, msg);
        assert!(hmac_sha256_verify(key, msg, &tag));

        for byte_idx in 0..SHA256_DIGEST_LEN {
            for bit in 0..8_u8 {
                let mut tampered = tag;
                tampered[byte_idx] ^= 1_u8 << bit;
                assert!(!hmac_sha256_verify(key, msg, &tampered));
            }
        }

        assert!(!hmac_sha256_verify(key, msg, &[]));
        assert!(!hmac_sha256_verify(key, msg, &tag[..SHA256_DIGEST_LEN - 1]));
        let mut extended = tag.to_vec();
        extended.push(0x00);
        assert!(!hmac_sha256_verify(key, msg, &extended));
    }

    #[test]
    fn hmac_sha256_zeroizes_key_pads_and_redacts_debug() {
        let mac = HmacSha256::new(b"TOP_SECRET_HMAC_KEY_MATERIAL");
        let dbg_text = format!("{mac:?}");
        assert_eq!(dbg_text, "HmacSha256([REDACTED])");
        assert!(!dbg_text.contains("TOP_SECRET"));

        let mut block = [0xCC_u8; HMAC_SHA256_BLOCK_LEN];
        zeroize_block(&mut block);
        assert!(block.iter().all(|&b| b == 0));

        let mut digest = [0x5A_u8; SHA256_DIGEST_LEN];
        zeroize_digest(&mut digest);
        assert!(digest.iter().all(|&b| b == 0));
    }
}
