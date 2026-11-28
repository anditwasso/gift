//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

// ============================================================================
// 9. Zero-dependency, zero-`unsafe`, zero-indexing pure Rust SHA-256 (FIPS 180-4) and BLAKE3 digest kernels.
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_bytes(input: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(input.len() + 72);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let (blocks, _) = padded.as_chunks::<64>();
    for chunk in blocks {
        let mut w = [0u32; 64];
        for (i, word_bytes) in chunk.as_chunks::<4>().0.iter().enumerate() {
            if let Some(slot) = w.get_mut(i) {
                *slot = u32::from_be_bytes(*word_bytes);
            }
        }
        for i in 16..64 {
            let w15 = w.get(i - 15).copied().unwrap_or(0);
            let w2 = w.get(i - 2).copied().unwrap_or(0);
            let w16 = w.get(i - 16).copied().unwrap_or(0);
            let w7 = w.get(i - 7).copied().unwrap_or(0);
            let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
            let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
            if let Some(slot) = w.get_mut(i) {
                *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
            }
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let ki = SHA256_K.get(i).copied().unwrap_or(0);
            let wi = w.get(i).copied().unwrap_or(0);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(ki)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        let add = [a, b, c, d, e, f, g, hh];
        for (dst, src) in h.iter_mut().zip(add.iter()) {
            *dst = dst.wrapping_add(*src);
        }
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        if let Some(dst) = out.get_mut(i * 4..i * 4 + 4) {
            dst.copy_from_slice(&word.to_be_bytes());
        }
    }
    out
}

const BLAKE3_IV: [u32; 8] = [
    0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19,
];
const BLAKE3_MSG_PERM: [usize; 16] = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];
const B3_CHUNK_START: u32 = 1 << 0;
const B3_CHUNK_END: u32 = 1 << 1;
const B3_PARENT: u32 = 1 << 2;
const B3_ROOT: u32 = 1 << 3;

fn b3_g(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, mx: u32, my: u32) {
    let va = s.get(a).copied().unwrap_or(0);
    let vb = s.get(b).copied().unwrap_or(0);
    let vc = s.get(c).copied().unwrap_or(0);
    let vd = s.get(d).copied().unwrap_or(0);

    let va = va.wrapping_add(vb).wrapping_add(mx);
    let vd = (vd ^ va).rotate_right(16);
    let vc = vc.wrapping_add(vd);
    let vb = (vb ^ vc).rotate_right(12);
    let va = va.wrapping_add(vb).wrapping_add(my);
    let vd = (vd ^ va).rotate_right(8);
    let vc = vc.wrapping_add(vd);
    let vb = (vb ^ vc).rotate_right(7);

    if let Some(x) = s.get_mut(a) {
        *x = va;
    }
    if let Some(x) = s.get_mut(b) {
        *x = vb;
    }
    if let Some(x) = s.get_mut(c) {
        *x = vc;
    }
    if let Some(x) = s.get_mut(d) {
        *x = vd;
    }
}

fn b3_round(s: &mut [u32; 16], m: &[u32; 16]) {
    let g = |i: usize| m.get(i).copied().unwrap_or(0);
    b3_g(s, 0, 4, 8, 12, g(0), g(1));
    b3_g(s, 1, 5, 9, 13, g(2), g(3));
    b3_g(s, 2, 6, 10, 14, g(4), g(5));
    b3_g(s, 3, 7, 11, 15, g(6), g(7));
    b3_g(s, 0, 5, 10, 15, g(8), g(9));
    b3_g(s, 1, 6, 11, 12, g(10), g(11));
    b3_g(s, 2, 7, 8, 13, g(12), g(13));
    b3_g(s, 3, 4, 9, 14, g(14), g(15));
}

fn b3_compress(
    cv: &[u32; 8],
    block: &[u32; 16],
    counter: u64,
    block_len: u32,
    flags: u32,
) -> [u32; 16] {
    let [cv0, cv1, cv2, cv3, cv4, cv5, cv6, cv7] = *cv;
    let [iv0, iv1, iv2, iv3, ..] = BLAKE3_IV;
    let mut state = [
        cv0,
        cv1,
        cv2,
        cv3,
        cv4,
        cv5,
        cv6,
        cv7,
        iv0,
        iv1,
        iv2,
        iv3,
        counter as u32,
        (counter >> 32) as u32,
        block_len,
        flags,
    ];
    let mut m = *block;
    for r in 0..7 {
        b3_round(&mut state, &m);
        if r < 6 {
            let mut permuted = [0u32; 16];
            for (i, &p) in BLAKE3_MSG_PERM.iter().enumerate() {
                if let (Some(dst), Some(&src)) = (permuted.get_mut(i), m.get(p)) {
                    *dst = src;
                }
            }
            m = permuted;
        }
    }
    for i in 0..8 {
        let hi_opt = state.get(i + 8).copied();
        if let (Some(lo), Some(hi)) = (state.get_mut(i), hi_opt) {
            *lo ^= hi;
        }
        if let (Some(hi), Some(&c)) = (state.get_mut(i + 8), cv.get(i)) {
            *hi ^= c;
        }
    }
    state
}

fn b3_words_from_le(block: &[u8]) -> [u32; 16] {
    let mut words = [0u32; 16];
    let mut padded = [0u8; 64];
    let copy_len = block.len().min(64);
    if let (Some(dst), Some(src)) = (padded.get_mut(..copy_len), block.get(..copy_len)) {
        dst.copy_from_slice(src);
    }
    for (i, c) in padded.as_chunks::<4>().0.iter().enumerate() {
        if let Some(dst) = words.get_mut(i) {
            *dst = u32::from_le_bytes(*c);
        }
    }
    words
}

/// Full Merkle-tree pure Rust BLAKE3 implementation (zero dependencies, zero `unsafe`).
pub fn blake3_bytes(input: &[u8]) -> [u8; 32] {
    let mut cv_stack: Vec<[u32; 8]> = Vec::new();
    let total_chunks = if input.is_empty() {
        1
    } else {
        input.len().div_ceil(1024)
    };

    for chunk_idx in 0..total_chunks {
        let start = chunk_idx * 1024;
        let end = (start + 1024).min(input.len());
        let chunk = input.get(start..end).unwrap_or(&[]);
        let mut cv = BLAKE3_IV;
        let blocks = if chunk.is_empty() {
            1
        } else {
            chunk.len().div_ceil(64)
        };
        let is_single_chunk = total_chunks == 1;

        for b_idx in 0..blocks {
            let b_start = b_idx * 64;
            let b_end = (b_start + 64).min(chunk.len());
            let b_slice = chunk.get(b_start..b_end).unwrap_or(&[]);
            let mut flags = 0u32;
            if b_idx == 0 {
                flags |= B3_CHUNK_START;
            }
            if b_idx + 1 == blocks {
                flags |= B3_CHUNK_END;
                if is_single_chunk {
                    flags |= B3_ROOT;
                }
            }
            let words = b3_words_from_le(b_slice);
            let out16 = b3_compress(&cv, &words, chunk_idx as u64, b_slice.len() as u32, flags);
            let mut next_cv = [0u32; 8];
            if let Some(lo) = out16.get(..8) {
                next_cv.copy_from_slice(lo);
            }
            cv = next_cv;
        }

        if is_single_chunk {
            return words_to_le_32(&cv);
        }

        cv_stack.push(cv);
        let mut total = (chunk_idx + 1) as u64;
        while (total & 1) == 0 {
            let right = cv_stack.pop().unwrap_or(BLAKE3_IV);
            let left = cv_stack.pop().unwrap_or(BLAKE3_IV);
            let mut parent_block = [0u32; 16];
            if let Some(l) = parent_block.get_mut(..8) {
                l.copy_from_slice(&left);
            }
            if let Some(r) = parent_block.get_mut(8..16) {
                r.copy_from_slice(&right);
            }
            let is_root = (chunk_idx + 1 == total_chunks) && cv_stack.is_empty();
            let flags = B3_PARENT | if is_root { B3_ROOT } else { 0 };
            let out16 = b3_compress(&BLAKE3_IV, &parent_block, 0, 64, flags);
            let mut pcv = [0u32; 8];
            if let Some(lo) = out16.get(..8) {
                pcv.copy_from_slice(lo);
            }
            if is_root {
                return words_to_le_32(&pcv);
            }
            cv_stack.push(pcv);
            total >>= 1;
        }
    }

    while cv_stack.len() > 1 {
        let right = cv_stack.pop().unwrap_or(BLAKE3_IV);
        let left = cv_stack.pop().unwrap_or(BLAKE3_IV);
        let mut parent_block = [0u32; 16];
        if let Some(l) = parent_block.get_mut(..8) {
            l.copy_from_slice(&left);
        }
        if let Some(r) = parent_block.get_mut(8..16) {
            r.copy_from_slice(&right);
        }
        let is_root = cv_stack.is_empty();
        let flags = B3_PARENT | if is_root { B3_ROOT } else { 0 };
        let out16 = b3_compress(&BLAKE3_IV, &parent_block, 0, 64, flags);
        let mut pcv = [0u32; 8];
        if let Some(lo) = out16.get(..8) {
            pcv.copy_from_slice(lo);
        }
        cv_stack.push(pcv);
    }

    let root = cv_stack.pop().unwrap_or(BLAKE3_IV);
    words_to_le_32(&root)
}

fn words_to_le_32(w: &[u32; 8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, word) in w.iter().enumerate() {
        if let Some(dst) = out.get_mut(i * 4..i * 4 + 4) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
    }
    out
}
