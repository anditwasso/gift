// SPDX-License-Identifier: MPL-2.0
//! Pure-Rust FIPS 180-4 SHA-256, BLAKE3, and Gift Core v1.0 domain-separated hashing.

#![forbid(unsafe_code)]

const H_INIT: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Streaming FIPS 180-4 SHA-256 hasher.
#[derive(Clone, Debug)]
pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    /// Creates a new streaming FIPS 180-4 [`Sha256`] hasher.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: H_INIT,
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    /// Absorbs `data` into the SHA-256 state.
    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        let (chunks, rem) = data.as_chunks::<64>();
        for block in chunks {
            Self::compress(&mut self.state, block);
        }
        if !rem.is_empty() {
            self.buf[..rem.len()].copy_from_slice(rem);
            self.buf_len = rem.len();
        }
    }

    /// Absorbs `data` prefixed by its 64-bit little-endian byte length.
    pub fn update_len_prefixed(&mut self, data: &[u8]) {
        self.update(&(data.len() as u64).to_le_bytes());
        self.update(data);
    }

    /// Finalizes padding and returns the 32-byte SHA-256 digest.
    #[must_use]
    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..].fill(0);
            let block = self.buf;
            Self::compress(&mut self.state, &block);
            self.buf = [0u8; 64];
        } else {
            self.buf[self.buf_len..56].fill(0);
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);

        let mut out = [0u8; 32];
        for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *chunk = word.to_be_bytes();
        }
        out
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (slot, &chunk) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *slot = u32::from_be_bytes(chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }
}

/// Computes the one-shot FIPS 180-4 SHA-256 digest of `bytes`.
#[must_use]
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize()
}

/// Computes a 256-bit BLAKE3 digest using the industrial `blake3` crate.
#[cfg(feature = "industrial-wheels")]
#[must_use]
pub fn blake3_256(data: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(data);
    *hasher.finalize().as_bytes()
}

/// Deterministic fallback for 256-bit hashing when `industrial-wheels` is disabled.
#[cfg(not(feature = "industrial-wheels"))]
#[must_use]
pub fn blake3_256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"GIFT-BLAKE3-FALLBACK-V1\0");
    hasher.update(data);
    hasher.finalize()
}

/// Computes a domain-separated 256-bit BLAKE3 digest using `blake3::Hasher::new_derive_key`.
#[cfg(feature = "industrial-wheels")]
#[must_use]
pub fn blake3_domain_hash(domain: &str, data: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    hasher.update(data);
    *hasher.finalize().as_bytes()
}

/// Deterministic domain-separated fallback when `industrial-wheels` is disabled.
#[cfg(not(feature = "industrial-wheels"))]
#[must_use]
pub fn blake3_domain_hash(domain: &str, data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"GIFT-BLAKE3-DOMAIN-FALLBACK-V1\0");
    hasher.update_len_prefixed(domain.as_bytes());
    hasher.update_len_prefixed(data);
    hasher.finalize()
}

/// Compares two 32-byte digests in constant time.
#[must_use]
pub fn ct_eq_digest(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b).fold(0u8, |diff, (&x, &y)| diff | (x ^ y)) == 0
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum HashPrimitive {
    Sha256,
    Blake3,
}

/// All 12 frozen domain-separation tags from `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` §2.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum HashDomain {
    Gfc3V1,
    Gfc3Vc,
    Gfupq1,
    Gfi2GuaSlot,
    Gfi2GuaMod,
    Gfi2Priv,
    CausalM64,
    Gsp2Sm,
    Gsp2Mac,
    Gftrec01,
    Gfcas2Pkg,
    Gfcas2Bld,
}

impl HashDomain {
    pub const ALL: [Self; 12] = [
        Self::Gfc3V1,
        Self::Gfc3Vc,
        Self::Gfupq1,
        Self::Gfi2GuaSlot,
        Self::Gfi2GuaMod,
        Self::Gfi2Priv,
        Self::CausalM64,
        Self::Gsp2Sm,
        Self::Gsp2Mac,
        Self::Gftrec01,
        Self::Gfcas2Pkg,
        Self::Gfcas2Bld,
    ];

    const DSTS: [&'static [u8]; 12] = [
        b"GFC3-v1\0",
        b"GFC3-VC\0",
        b"GFUPQ1\0",
        b"GFI2-GUA-SLOT\0",
        b"GFI2-GUA-MOD\0",
        b"GFI2-PRIV\0",
        b"CAUSAL-M64\0",
        b"GSP2-SM\0",
        b"GSP2-MAC\0",
        b"GFTREC01\0",
        b"GFCAS2-PKG\0",
        b"GFCAS2-BLD\0",
    ];

    const DST_STRS: [&'static str; 12] = [
        "GFC3-v1\0",
        "GFC3-VC\0",
        "GFUPQ1\0",
        "GFI2-GUA-SLOT\0",
        "GFI2-GUA-MOD\0",
        "GFI2-PRIV\0",
        "CAUSAL-M64\0",
        "GSP2-SM\0",
        "GSP2-MAC\0",
        "GFTREC01\0",
        "GFCAS2-PKG\0",
        "GFCAS2-BLD\0",
    ];

    /// Returns the NUL-terminated domain-separation tag bytes for `self`.
    #[must_use]
    pub const fn dst(self) -> &'static [u8] {
        Self::DSTS[self as usize]
    }

    /// Returns the NUL-terminated domain-separation tag string for `self`.
    #[must_use]
    pub const fn dst_str(self) -> &'static str {
        Self::DST_STRS[self as usize]
    }

    /// Returns the cryptographic [`HashPrimitive`] bound to `self`.
    #[must_use]
    pub const fn primitive(self) -> HashPrimitive {
        if (self as usize) < 6 {
            HashPrimitive::Sha256
        } else {
            HashPrimitive::Blake3
        }
    }
}

/// Computes a domain-separated 256-bit digest of `payload` under `domain`.
#[must_use]
pub fn domain_hash(domain: HashDomain, payload: &[u8]) -> [u8; 32] {
    match domain.primitive() {
        HashPrimitive::Sha256 => {
            let mut h = Sha256::new();
            h.update(domain.dst());
            h.update(payload);
            h.finalize()
        }
        HashPrimitive::Blake3 => blake3_domain_hash(domain.dst_str(), payload),
    }
}

/// Computes a domain-separated 256-bit digest over length-prefixed `fields`.
#[must_use]
pub fn domain_hash_fields(domain: HashDomain, fields: &[&[u8]]) -> [u8; 32] {
    match domain.primitive() {
        HashPrimitive::Sha256 => {
            let mut h = Sha256::new();
            h.update(domain.dst());
            for field in fields {
                h.update_len_prefixed(field);
            }
            h.finalize()
        }
        HashPrimitive::Blake3 => {
            let total_len: usize = fields.iter().map(|f| 8usize.saturating_add(f.len())).sum();
            let mut buf = Vec::with_capacity(total_len);
            for field in fields {
                buf.extend_from_slice(&(field.len() as u64).to_le_bytes());
                buf.extend_from_slice(field);
            }
            blake3_domain_hash(domain.dst_str(), &buf)
        }
    }
}

#[cfg(test)]
#[path = "hash_tests.rs"]
mod tests;
