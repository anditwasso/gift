//! Pure-Rust FIPS 180-4 SHA-256 and Gift Core v1.0 domain-separated hashing.
//!
//! Zero external dependencies; no `unsafe` code.
//! Domain-separation tags (DSTs) match `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`
//! and `spec/machine/wire_protocols_v1.json::crypto_domains` verbatim.

/// Initial SHA-256 hash state (FIPS 180-4 §5.3.3).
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

/// SHA-256 round constants (FIPS 180-4 §4.2.2).
const K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5,
    0x3956_c25b, 0x59f1_11f1, 0x923f_82a4, 0xab1c_5ed5,
    0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3,
    0x72be_5d74, 0x80de_b1fe, 0x9bdc_06a7, 0xc19b_f174,
    0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc,
    0x2de9_2c6f, 0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da,
    0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
    0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967,
    0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc, 0x5338_0d13,
    0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85,
    0xa2bf_e8a1, 0xa81a_664b, 0xc24b_8b70, 0xc76c_51a3,
    0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070,
    0x19a4_c116, 0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5,
    0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208,
    0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7, 0xc671_78f2,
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
    /// Creates a new SHA-256 hasher initialized to the FIPS 180-4 IV.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: H_INIT,
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    /// Feeds arbitrary bytes into the hasher.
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

        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    /// Feeds a variable-length slice prefixed with its `u64` little-endian byte length
    /// (per `07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` §2).
    pub fn update_len_prefixed(&mut self, data: &[u8]) {
        self.update(&(data.len() as u64).to_le_bytes());
        self.update(data);
    }

    /// Finalizes the hash and returns the 32-byte big-endian SHA-256 digest.
    #[must_use]
    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;

        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            Self::compress(&mut self.state, &block);
            self.buf = [0u8; 64];
            self.buf_len = 0;
        } else {
            for b in &mut self.buf[self.buf_len..56] {
                *b = 0;
            }
        }

        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, &chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(chunk);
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
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }
}

/// Computes the one-shot SHA-256 digest of `bytes`.
#[must_use]
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize()
}

/// Constant-time equality comparison for 32-byte digests.
#[must_use]
pub fn ct_eq_digest(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// Normative cryptographic primitive family assigned to a [`HashDomain`].
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum HashPrimitive {
    /// Code / Proof domain (FIPS 180-4 SHA-256).
    Sha256,
    /// Causal / CAS domain (BLAKE3 256-bit / keyed MAC).
    Blake3,
}

/// All 12 frozen domain-separation tags from `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` §2
/// and `spec/machine/wire_protocols_v1.json::crypto_domains`.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum HashDomain {
    // Code / Proof domain (6)
    Gfc3V1,
    Gfc3Vc,
    Gfupq1,
    Gfi2GuaSlot,
    Gfi2GuaMod,
    Gfi2Priv,

    // Causal / CAS domain (6)
    CausalM64,
    Gsp2Sm,
    Gsp2Mac,
    Gftrec01,
    Gfcas2Pkg,
    Gfcas2Bld,
}

impl HashDomain {
    /// All 12 registered domains in normative registry order.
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

    /// Exact NUL-terminated domain-separation prefix bytes (`DST`).
    #[must_use]
    pub const fn dst(self) -> &'static [u8] {
        match self {
            Self::Gfc3V1 => b"GFC3-v1\0",
            Self::Gfc3Vc => b"GFC3-VC\0",
            Self::Gfupq1 => b"GFUPQ1\0",
            Self::Gfi2GuaSlot => b"GFI2-GUA-SLOT\0",
            Self::Gfi2GuaMod => b"GFI2-GUA-MOD\0",
            Self::Gfi2Priv => b"GFI2-PRIV\0",
            Self::CausalM64 => b"CAUSAL-M64\0",
            Self::Gsp2Sm => b"GSP2-SM\0",
            Self::Gsp2Mac => b"GSP2-MAC\0",
            Self::Gftrec01 => b"GFTREC01\0",
            Self::Gfcas2Pkg => b"GFCAS2-PKG\0",
            Self::Gfcas2Bld => b"GFCAS2-BLD\0",
        }
    }

    /// Returns the normative primitive family for this domain.
    #[must_use]
    pub const fn primitive(self) -> HashPrimitive {
        match self {
            Self::Gfc3V1
            | Self::Gfc3Vc
            | Self::Gfupq1
            | Self::Gfi2GuaSlot
            | Self::Gfi2GuaMod
            | Self::Gfi2Priv => HashPrimitive::Sha256,
            Self::CausalM64
            | Self::Gsp2Sm
            | Self::Gsp2Mac
            | Self::Gftrec01
            | Self::Gfcas2Pkg
            | Self::Gfcas2Bld => HashPrimitive::Blake3,
        }
    }
}

/// Computes a domain-separated SHA-256 digest: `SHA-256(domain.dst() || payload)`.
#[must_use]
pub fn domain_hash(domain: HashDomain, payload: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(domain.dst());
    hasher.update(payload);
    hasher.finalize()
}

/// Computes a domain-separated SHA-256 digest over multiple variable-length fields,
/// each prefixed with its `u64` little-endian byte length per spec §2:
/// `SHA-256(domain.dst() || u64_le(|f_0|) || f_0 || ...)`.
#[must_use]
pub fn domain_hash_fields(domain: HashDomain, fields: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(domain.dst());
    for field in fields {
        hasher.update_len_prefixed(field);
    }
    hasher.finalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_hex(bytes: &[u8; 32]) -> String {
        let mut s = String::with_capacity(64);
        for b in bytes {
            use core::fmt::Write as _;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }

    #[test]
    fn nist_sha256_empty_and_abc() {
        assert_eq!(
            to_hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 448-bit (56-byte) NIST FIPS 180-4 two-block vector
        assert_eq!(
            to_hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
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
        for (dom, expected) in HashDomain::ALL.iter().zip(expected_dsts.iter()) {
            assert_eq!(dom.dst(), *expected);
        }

        let payload = b"gift-v1-domain-separation-test";
        let digests: Vec<[u8; 32]> = HashDomain::ALL
            .iter()
            .map(|&d| domain_hash(d, payload))
            .collect();
        for i in 0..digests.len() {
            assert_ne!(digests[i], sha256(payload));
            for j in (i + 1)..digests.len() {
                assert_ne!(
                    digests[i], digests[j],
                    "domains {:?} and {:?} collided",
                    HashDomain::ALL[i],
                    HashDomain::ALL[j]
                );
            }
        }
    }

    #[test]
    fn domain_hash_fields_prevents_concatenation_ambiguity() {
        let h1 = domain_hash_fields(HashDomain::Gfc3Vc, &[b"ab", b"c"]);
        let h2 = domain_hash_fields(HashDomain::Gfc3Vc, &[b"a", b"bc"]);
        assert_ne!(h1, h2);
    }
}
