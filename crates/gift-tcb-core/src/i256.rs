// SPDX-License-Identifier: MPL-2.0
//! Exact checked 256-bit signed two's-complement arithmetic for Wall 2 proof checking.
//!
//! All arithmetic operations are total and overflow-checked (`Option<I256>`), using
//! fixed-limb destructuring with zero heap allocation and zero slice indexing.

use core::cmp::Ordering;

/// Exact checked 256-bit signed two's-complement integer (`[u64; 4]`, little-endian limbs).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct I256(pub [u64; 4]);

impl I256 {
    /// Additive identity (`0`).
    pub const ZERO: Self = Self([0, 0, 0, 0]);
    /// Multiplicative identity (`1`).
    pub const ONE: Self = Self([1, 0, 0, 0]);
    /// Negative unity (`-1`).
    pub const NEG_ONE: Self = Self([u64::MAX, u64::MAX, u64::MAX, u64::MAX]);
    /// Minimum representable signed 256-bit integer (`-2^255`).
    pub const MIN: Self = Self([0, 0, 0, 1u64 << 63]);
    /// Maximum representable signed 256-bit integer (`2^255 - 1`).
    pub const MAX: Self = Self([u64::MAX, u64::MAX, u64::MAX, (1u64 << 63) - 1]);

    /// Sign-extends a 64-bit signed integer into a 256-bit signed value.
    #[must_use]
    pub const fn from_i64(v: i64) -> Self {
        let ext = if v < 0 { u64::MAX } else { 0 };
        Self([v as u64, ext, ext, ext])
    }

    /// Zero-extends a 64-bit unsigned integer into a non-negative 256-bit signed value.
    #[must_use]
    pub const fn from_u64(v: u64) -> Self {
        Self([v, 0, 0, 0])
    }

    /// Decodes a 32-byte little-endian two's-complement byte array into an `I256`.
    #[must_use]
    pub const fn from_le_bytes(b: [u8; 32]) -> Self {
        let [
            b0,
            b1,
            b2,
            b3,
            b4,
            b5,
            b6,
            b7,
            b8,
            b9,
            b10,
            b11,
            b12,
            b13,
            b14,
            b15,
            b16,
            b17,
            b18,
            b19,
            b20,
            b21,
            b22,
            b23,
            b24,
            b25,
            b26,
            b27,
            b28,
            b29,
            b30,
            b31,
        ] = b;
        Self([
            u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7]),
            u64::from_le_bytes([b8, b9, b10, b11, b12, b13, b14, b15]),
            u64::from_le_bytes([b16, b17, b18, b19, b20, b21, b22, b23]),
            u64::from_le_bytes([b24, b25, b26, b27, b28, b29, b30, b31]),
        ])
    }

    /// Encodes this value as a 32-byte little-endian two's-complement byte array.
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 32] {
        let [l0, l1, l2, l3] = self.0;
        let b0 = l0.to_le_bytes();
        let b1 = l1.to_le_bytes();
        let b2 = l2.to_le_bytes();
        let b3 = l3.to_le_bytes();
        [
            b0[0], b0[1], b0[2], b0[3], b0[4], b0[5], b0[6], b0[7], b1[0], b1[1], b1[2], b1[3],
            b1[4], b1[5], b1[6], b1[7], b2[0], b2[1], b2[2], b2[3], b2[4], b2[5], b2[6], b2[7],
            b3[0], b3[1], b3[2], b3[3], b3[4], b3[5], b3[6], b3[7],
        ]
    }

    /// Returns `true` if all 256 bits are zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        let [l0, l1, l2, l3] = self.0;
        (l0 | l1 | l2 | l3) == 0
    }

    /// Returns `true` if this value is strictly negative (sign bit set).
    #[must_use]
    pub const fn is_neg(self) -> bool {
        let [_, _, _, l3] = self.0;
        (l3 >> 63) != 0
    }

    /// Returns `true` if this value is strictly positive.
    #[must_use]
    pub const fn is_pos(self) -> bool {
        !self.is_neg() && !self.is_zero()
    }

    /// Returns `-self`, or `None` if `self == I256::MIN`.
    #[must_use]
    pub const fn checked_neg(self) -> Option<Self> {
        Self::ZERO.checked_add_sub(self, true)
    }

    /// Returns `self + rhs`, or `None` on signed 256-bit overflow.
    #[must_use]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        self.checked_add_sub(rhs, false)
    }

    /// Returns `self - rhs`, or `None` on signed 256-bit overflow.
    #[must_use]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.checked_add_sub(rhs, true)
    }

    const fn checked_add_sub(self, rhs: Self, sub: bool) -> Option<Self> {
        let res = Self(add_limbs(self.0, rhs.0, sub));
        if (self.is_neg() == (rhs.is_neg() ^ sub)) && res.is_neg() != self.is_neg() {
            None
        } else {
            Some(res)
        }
    }

    /// Returns `self * rhs`, or `None` if the exact product exceeds signed 256-bit bounds.
    #[must_use]
    pub const fn checked_mul(self, rhs: Self) -> Option<Self> {
        let neg = self.is_neg() ^ rhs.is_neg();
        let [a0, a1, a2, a3] = abs_limbs(self);
        let b = abs_limbs(rhs);
        let (p0, acc1) = mul_row(a0, b, [0; 4]);
        let (p1, acc2) = mul_row(a1, b, acc1);
        let (p2, acc3) = mul_row(a2, b, acc2);
        let (p3, [p4, p5, p6, p7]) = mul_row(a3, b, acc3);
        if (p4 | p5 | p6 | p7) != 0 {
            return None;
        }
        let lo = [p0, p1, p2, p3];
        if (p0 | p1 | p2 | p3) == 0 {
            return Some(Self::ZERO);
        }
        let top_bit = (p3 >> 63) != 0;
        if !neg {
            if top_bit { None } else { Some(Self(lo)) }
        } else if !top_bit || matches!(lo, [0, 0, 0, 0x8000_0000_0000_0000]) {
            Some(Self(add_limbs([0; 4], lo, true)))
        } else {
            None
        }
    }

    /// Compares `self` and `other` in signed two's-complement order in a `const` context.
    #[must_use]
    pub const fn cmp_const(self, other: Self) -> Ordering {
        if self.is_neg() != other.is_neg() {
            return if self.is_neg() {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let [a0, a1, a2, a3] = self.0;
        let [b0, b1, b2, b3] = other.0;
        if a3 != b3 {
            return cmp_u64(a3, b3);
        }
        if a2 != b2 {
            return cmp_u64(a2, b2);
        }
        if a1 != b1 {
            return cmp_u64(a1, b1);
        }
        cmp_u64(a0, b0)
    }
}

const fn cmp_u64(a: u64, b: u64) -> Ordering {
    if a < b {
        Ordering::Less
    } else if a > b {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

const fn abs_limbs(x: I256) -> [u64; 4] {
    if x.is_neg() {
        add_limbs([0; 4], x.0, true)
    } else {
        x.0
    }
}

const fn add_limb(a: u64, b: u64, carry: u64, sub: bool) -> (u64, u64) {
    let rhs = if sub { !b } else { b };
    let (s1, c1) = a.overflowing_add(rhs);
    let (s2, c2) = s1.overflowing_add(carry);
    (s2, (c1 as u64) + (c2 as u64))
}

const fn add_limbs(a: [u64; 4], b: [u64; 4], sub: bool) -> [u64; 4] {
    let [a0, a1, a2, a3] = a;
    let [b0, b1, b2, b3] = b;
    let (o0, c0) = add_limb(a0, b0, sub as u64, sub);
    let (o1, c1) = add_limb(a1, b1, c0, sub);
    let (o2, c2) = add_limb(a2, b2, c1, sub);
    let (o3, _) = add_limb(a3, b3, c2, sub);
    [o0, o1, o2, o3]
}

const fn mul_row(a: u64, b: [u64; 4], acc: [u64; 4]) -> (u64, [u64; 4]) {
    let [b0, b1, b2, b3] = b;
    let [c0, c1, c2, c3] = acc;
    let a = a as u128;
    let t0 = a * (b0 as u128) + (c0 as u128);
    let t1 = a * (b1 as u128) + (c1 as u128) + (t0 >> 64);
    let t2 = a * (b2 as u128) + (c2 as u128) + (t1 >> 64);
    let t3 = a * (b3 as u128) + (c3 as u128) + (t2 >> 64);
    (
        t0 as u64,
        [t1 as u64, t2 as u64, t3 as u64, (t3 >> 64) as u64],
    )
}

impl Ord for I256 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_const(*other)
    }
}

impl PartialOrd for I256 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
