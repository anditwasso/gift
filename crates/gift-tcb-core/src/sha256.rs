// SPDX-License-Identifier: MPL-2.0
//! Zero-allocation streaming FIPS 180-4 SHA-256 implementation for Wall 2 TCB hashing.
//!
//! Uses only checked slice accessors and iterator combinators so compression and
//! padding paths cannot panic under any input length or call sequence.

const H0: [u32; 8] = [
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

/// Zero-allocation streaming FIPS 180-4 SHA-256 hasher.
#[derive(Clone, Debug)]
pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bytes: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    /// Creates a new streaming FIPS 180-4 SHA-256 hasher initialized to the standard IV.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: H0,
            buf: [0u8; 64],
            buf_len: 0,
            total_bytes: 0,
        }
    }

    /// Absorbs `data` into the running SHA-256 state, compressing full 64-byte blocks.
    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let take = data.len().min(64usize.saturating_sub(self.buf_len));
            let Some((head, tail)) = data.split_at_checked(take) else {
                break;
            };
            let Some(end) = self.buf_len.checked_add(take) else {
                break;
            };
            if let Some(dst) = self.buf.get_mut(self.buf_len..end) {
                dst.copy_from_slice(head);
            }
            self.buf_len = end;
            data = tail;
            if self.buf_len == 64 {
                compress(&mut self.state, &self.buf);
                self.buf_len = 0;
            }
        }
    }

    /// Applies FIPS 180-4 padding and returns the 32-byte big-endian SHA-256 digest.
    #[must_use]
    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_bytes.wrapping_mul(8);
        if let Some(slot) = self.buf.get_mut(self.buf_len) {
            *slot = 0x80;
        }
        self.buf_len = self.buf_len.saturating_add(1);
        if self.buf_len > 56 {
            if let Some(pad) = self.buf.get_mut(self.buf_len..64) {
                pad.fill(0);
            }
            compress(&mut self.state, &self.buf);
            self.buf_len = 0;
        }
        if let Some(pad) = self.buf.get_mut(self.buf_len..56) {
            pad.fill(0);
        }
        if let Some(len_slot) = self.buf.get_mut(56..64) {
            len_slot.copy_from_slice(&bit_len.to_be_bytes());
        }
        compress(&mut self.state, &self.buf);

        let mut out = [0u8; 32];
        for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.state.iter()) {
            *chunk = word.to_be_bytes();
        }
        out
    }

    /// Computes the one-shot 32-byte SHA-256 digest of `data`.
    #[must_use]
    pub fn digest(data: &[u8]) -> [u8; 32] {
        let mut h = Self::new();
        h.update(data);
        h.finalize()
    }
}

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (slot, &chunk) in w.iter_mut().take(16).zip(block.as_chunks::<4>().0.iter()) {
        *slot = u32::from_be_bytes(chunk);
    }
    for i in 16usize..64 {
        let x = w.get(i.saturating_sub(15)).copied().unwrap_or(0);
        let y = w.get(i.saturating_sub(2)).copied().unwrap_or(0);
        let w16 = w.get(i.saturating_sub(16)).copied().unwrap_or(0);
        let w7 = w.get(i.saturating_sub(7)).copied().unwrap_or(0);
        let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
        let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
        let t = w16.wrapping_add(s0);
        if let Some(slot) = w.get_mut(i) {
            *slot = t.wrapping_add(w7).wrapping_add(s1);
        }
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (&wi, &ki) in w.iter().zip(K.iter()) {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(ki)
            .wrapping_add(wi);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *s = s.wrapping_add(v);
    }
}
