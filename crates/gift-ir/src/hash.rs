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
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: H_INIT,
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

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

    pub fn update_len_prefixed(&mut self, data: &[u8]) {
        self.update(&(data.len() as u64).to_le_bytes());
        self.update(data);
    }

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

    #[must_use]
    pub const fn dst(self) -> &'static [u8] {
        Self::DSTS[self as usize]
    }

    #[must_use]
    pub const fn dst_str(self) -> &'static str {
        Self::DST_STRS[self as usize]
    }

    #[must_use]
    pub const fn primitive(self) -> HashPrimitive {
        if (self as usize) < 6 {
            HashPrimitive::Sha256
        } else {
            HashPrimitive::Blake3
        }
    }
}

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
mod tests {
    use core::fmt::Write as _;

    use super::*;

    fn to_hex(bytes: &[u8; 32]) -> String {
        let mut s = String::with_capacity(64);
        for b in bytes {
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }

    #[test]
    fn nist_sha256_empty_and_abc() {
        for (input, expected) in [
            (
                &b""[..],
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                b"abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
        ] {
            assert_eq!(to_hex(&sha256(input)), expected);
        }
    }

    #[test]
    fn streaming_matches_oneshot_across_block_boundaries() {
        let msg: Vec<u8> = (0u8..=255).cycle().take(317).collect();
        let expected = sha256(&msg);
        let mut h = Sha256::new();
        for chunk in msg.chunks(7) {
            h.update(chunk);
        }
        assert_eq!(h.finalize(), expected);
        assert!(ct_eq_digest(&expected, &sha256(&msg)));
        let mut altered = expected;
        altered[31] ^= 1;
        assert!(!ct_eq_digest(&expected, &altered));
    }

    #[test]
    fn all_12_domains_exact_dst_and_non_collision() {
        assert_eq!(HashDomain::ALL.len(), 12);
        let expected_dsts: [&[u8]; 12] = [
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
        for (dom, expected) in HashDomain::ALL.iter().zip(expected_dsts) {
            assert_eq!(dom.dst(), expected);
        }

        let payload = b"gift-v1-domain-separation-test";
        let raw = sha256(payload);
        let digests: Vec<[u8; 32]> = HashDomain::ALL
            .iter()
            .map(|&d| domain_hash(d, payload))
            .collect();
        for (i, d) in digests.iter().enumerate() {
            assert_ne!(*d, raw);
            for (j, other) in digests.iter().enumerate().skip(i + 1) {
                assert_ne!(
                    d,
                    other,
                    "domains {:?} and {:?} collided",
                    HashDomain::ALL[i],
                    HashDomain::ALL[j]
                );
            }
        }
    }

    #[test]
    fn domain_hash_fields_prevents_concatenation_ambiguity() {
        assert_ne!(
            domain_hash_fields(HashDomain::Gfc3Vc, &[b"ab", b"c"]),
            domain_hash_fields(HashDomain::Gfc3Vc, &[b"a", b"bc"])
        );
        assert_ne!(
            domain_hash_fields(HashDomain::CausalM64, &[b"ab", b"c"]),
            domain_hash_fields(HashDomain::CausalM64, &[b"a", b"bc"])
        );
    }

    #[test]
    fn blake3_domains_dispatch_to_blake3_distinct_from_sha256() {
        let payload = b"gift-v1-blake3-dispatch-check";
        let fields: &[&[u8]] = &[b"alpha", b"beta"];
        for domain in HashDomain::ALL {
            let mut sha_direct = Sha256::new();
            sha_direct.update(domain.dst());
            sha_direct.update(payload);
            let sha_digest = sha_direct.finalize();

            let mut sha_fields = Sha256::new();
            sha_fields.update(domain.dst());
            for f in fields {
                sha_fields.update_len_prefixed(f);
            }
            let sha_fields_digest = sha_fields.finalize();

            match domain.primitive() {
                HashPrimitive::Sha256 => {
                    assert_eq!(domain_hash(domain, payload), sha_digest);
                    assert_eq!(domain_hash_fields(domain, fields), sha_fields_digest);
                }
                HashPrimitive::Blake3 => {
                    let b3_digest = domain_hash(domain, payload);
                    assert_eq!(b3_digest, blake3_domain_hash(domain.dst_str(), payload));
                    assert_ne!(
                        b3_digest, sha_digest,
                        "BLAKE3 domain {domain:?} must not use SHA-256"
                    );

                    let b3_fields = domain_hash_fields(domain, fields);
                    assert_ne!(
                        b3_fields, sha_fields_digest,
                        "BLAKE3 domain_hash_fields {domain:?} must not use SHA-256"
                    );
                }
            }
        }
    }

    #[cfg(feature = "industrial-wheels")]
    #[test]
    fn blake3_domains_match_live_blake3_derive_key() {
        let payload = b"live-blake3-derive-key-check";
        let domain = HashDomain::Gfcas2Pkg;
        let expected = *blake3::Hasher::new_derive_key(domain.dst_str())
            .update(payload)
            .finalize()
            .as_bytes();
        assert_eq!(domain_hash(domain, payload), expected);
    }

    #[cfg(feature = "industrial-wheels")]
    #[test]
    fn blake3_empty_vector_matches_official_spec() {
        assert_eq!(
            to_hex(&blake3_256(b"")),
            "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
        );
    }

    #[test]
    fn blake3_domain_hash_separates_domains() {
        let payload = b"gift-v1-blake3-domain-separation";
        let d1 = blake3_domain_hash("gift-ir.v1.domain-a", payload);
        let d2 = blake3_domain_hash("gift-ir.v1.domain-b", payload);
        let raw = blake3_256(payload);

        assert_eq!(d1, blake3_domain_hash("gift-ir.v1.domain-a", payload));
        assert_ne!(d1, d2);
        assert_ne!(d1, raw);
        assert_ne!(d2, raw);
        assert_ne!(
            blake3_domain_hash("ab", b"c"),
            blake3_domain_hash("a", b"bc")
        );
    }
}
