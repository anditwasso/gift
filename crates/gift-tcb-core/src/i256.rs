use core::cmp::Ordering;

/// Exact checked 256-bit signed two's-complement integer (`[u64; 4]`, little-endian limbs).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct I256(pub [u64; 4]);

impl I256 {
    pub const ZERO: Self = Self([0, 0, 0, 0]);
    pub const ONE: Self = Self([1, 0, 0, 0]);
    pub const NEG_ONE: Self = Self([u64::MAX, u64::MAX, u64::MAX, u64::MAX]);
    pub const MIN: Self = Self([0, 0, 0, 1u64 << 63]);
    pub const MAX: Self = Self([u64::MAX, u64::MAX, u64::MAX, (1u64 << 63) - 1]);

    #[must_use]
    pub const fn from_i64(v: i64) -> Self {
        let ext = if v < 0 { u64::MAX } else { 0 };
        Self([v as u64, ext, ext, ext])
    }

    #[must_use]
    pub const fn from_u64(v: u64) -> Self {
        Self([v, 0, 0, 0])
    }

    #[must_use]
    pub const fn from_le_bytes(b: [u8; 32]) -> Self {
        Self([
            u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
            u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]),
            u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]),
            u64::from_le_bytes([b[24], b[25], b[26], b[27], b[28], b[29], b[30], b[31]]),
        ])
    }

    #[must_use]
    pub fn to_le_bytes(self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for i in 0..4 {
            out[i * 8..(i + 1) * 8].copy_from_slice(&self.0[i].to_le_bytes());
        }
        out
    }

    #[must_use]
    pub const fn is_zero(self) -> bool {
        (self.0[0] | self.0[1] | self.0[2] | self.0[3]) == 0
    }

    #[must_use]
    pub const fn is_neg(self) -> bool {
        (self.0[3] >> 63) != 0
    }

    #[must_use]
    pub const fn is_pos(self) -> bool {
        !self.is_neg() && !self.is_zero()
    }

    #[must_use]
    pub const fn checked_neg(self) -> Option<Self> {
        if self.0[0] == 0 && self.0[1] == 0 && self.0[2] == 0 && self.0[3] == (1u64 << 63) {
            return None;
        }
        Some(Self(wrapping_neg_limbs(self.0)))
    }

    #[must_use]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        let mut out = [0u64; 4];
        let mut carry = 0u64;
        let mut i = 0;
        while i < 4 {
            let (s1, c1) = self.0[i].overflowing_add(rhs.0[i]);
            let (s2, c2) = s1.overflowing_add(carry);
            out[i] = s2;
            carry = (c1 as u64) + (c2 as u64);
            i += 1;
        }
        let sum = Self(out);
        if self.is_neg() == rhs.is_neg() && sum.is_neg() != self.is_neg() {
            None
        } else {
            Some(sum)
        }
    }

    #[must_use]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        let mut out = [0u64; 4];
        let mut borrow = 0u64;
        let mut i = 0;
        while i < 4 {
            let (d1, b1) = self.0[i].overflowing_sub(rhs.0[i]);
            let (d2, b2) = d1.overflowing_sub(borrow);
            out[i] = d2;
            borrow = (b1 as u64) + (b2 as u64);
            i += 1;
        }
        let diff = Self(out);
        if self.is_neg() != rhs.is_neg() && diff.is_neg() != self.is_neg() {
            None
        } else {
            Some(diff)
        }
    }

    #[must_use]
    pub const fn checked_mul(self, rhs: Self) -> Option<Self> {
        let neg = self.is_neg() ^ rhs.is_neg();
        let a = if self.is_neg() { wrapping_neg_limbs(self.0) } else { self.0 };
        let b = if rhs.is_neg() { wrapping_neg_limbs(rhs.0) } else { rhs.0 };

        let mut prod = [0u64; 8];
        let mut i = 0;
        while i < 4 {
            let mut carry = 0u128;
            let mut j = 0;
            while j < 4 {
                let acc = (a[i] as u128) * (b[j] as u128) + (prod[i + j] as u128) + carry;
                prod[i + j] = acc as u64;
                carry = acc >> 64;
                j += 1;
            }
            prod[i + 4] = carry as u64;
            i += 1;
        }
        if (prod[4] | prod[5] | prod[6] | prod[7]) != 0 {
            return None;
        }
        let lo = [prod[0], prod[1], prod[2], prod[3]];
        if (lo[0] | lo[1] | lo[2] | lo[3]) == 0 {
            return Some(Self::ZERO);
        }
        let top_bit = (lo[3] >> 63) != 0;
        if !neg {
            if top_bit { None } else { Some(Self(lo)) }
        } else if !top_bit || (lo[0] == 0 && lo[1] == 0 && lo[2] == 0 && lo[3] == (1u64 << 63)) {
            Some(Self(wrapping_neg_limbs(lo)))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn cmp_const(self, other: Self) -> Ordering {
        let a_neg = self.is_neg();
        let b_neg = other.is_neg();
        if a_neg != b_neg {
            return if a_neg { Ordering::Less } else { Ordering::Greater };
        }
        let mut i = 4;
        while i > 0 {
            i -= 1;
            if self.0[i] < other.0[i] {
                return Ordering::Less;
            }
            if self.0[i] > other.0[i] {
                return Ordering::Greater;
            }
        }
        Ordering::Equal
    }
}

const fn wrapping_neg_limbs(limbs: [u64; 4]) -> [u64; 4] {
    let mut out = [0u64; 4];
    let mut carry = 1u64;
    let mut i = 0;
    while i < 4 {
        let (s, c) = (!limbs[i]).overflowing_add(carry);
        out[i] = s;
        carry = c as u64;
        i += 1;
    }
    out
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

#[cfg(test)]
mod tests {
    use super::I256;
    use core::cmp::Ordering;

    #[test]
    fn basics_bytes_and_ordering() {
        assert!(I256::ZERO.is_zero() && !I256::ZERO.is_neg() && !I256::ZERO.is_pos());
        assert!(I256::ONE.is_pos() && !I256::ONE.is_neg());
        assert!(I256::NEG_ONE.is_neg() && !I256::NEG_ONE.is_pos());
        assert_eq!(I256::from_i64(-1), I256::NEG_ONE);
        assert_eq!(I256::from_i64(0), I256::ZERO);
        assert_eq!(I256::from_i64(42).to_le_bytes()[0], 42);
        let sample = I256([0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210, 7, 0x7fff_ffff_ffff_ffff]);
        assert_eq!(I256::from_le_bytes(sample.to_le_bytes()), sample);
        assert_eq!(I256::MIN.cmp(&I256::NEG_ONE), Ordering::Less);
        assert_eq!(I256::NEG_ONE.cmp(&I256::ZERO), Ordering::Less);
        assert_eq!(I256::ZERO.cmp(&I256::ONE), Ordering::Less);
        assert_eq!(I256::ONE.cmp(&I256::MAX), Ordering::Less);
        assert_eq!(I256::from_i64(-100).cmp(&I256::from_i64(-50)), Ordering::Less);
    }

    #[test]
    fn checked_add_sub_neg_and_overflows() {
        assert_eq!(I256::from_i64(10).checked_add(I256::from_i64(-3)), Some(I256::from_i64(7)));
        assert_eq!(I256::MAX.checked_add(I256::ONE), None);
        assert_eq!(I256::MIN.checked_add(I256::NEG_ONE), None);
        assert_eq!(
            I256::MAX.checked_add(I256::NEG_ONE),
            Some(I256([u64::MAX - 1, u64::MAX, u64::MAX, (1 << 63) - 1]))
        );
        assert_eq!(I256::MIN.checked_sub(I256::ONE), None);
        assert_eq!(I256::MAX.checked_sub(I256::NEG_ONE), None);
        assert_eq!(I256::ZERO.checked_sub(I256::MIN), None);
        assert_eq!(I256::MIN.checked_neg(), None);
        assert_eq!(I256::MAX.checked_neg(), Some(I256::MIN.checked_add(I256::ONE).unwrap()));
        let a = I256([u64::MAX, u64::MAX, 0, 0]);
        assert_eq!(a.checked_add(I256::ONE), Some(I256([0, 0, 1, 0])));
        assert_eq!(I256([0, 0, 1, 0]).checked_sub(I256::ONE), Some(a));
    }

    #[test]
    fn checked_mul_exact_and_boundaries() {
        assert_eq!(I256::from_i64(-7).checked_mul(I256::from_i64(9)), Some(I256::from_i64(-63)));
        assert_eq!(I256::from_i64(-7).checked_mul(I256::from_i64(-9)), Some(I256::from_i64(63)));
        assert_eq!(I256::MIN.checked_mul(I256::ZERO), Some(I256::ZERO));
        assert_eq!(I256::MIN.checked_mul(I256::ONE), Some(I256::MIN));
        assert_eq!(I256::MIN.checked_mul(I256::NEG_ONE), None);
        assert_eq!(I256::MAX.checked_mul(I256::from_i64(2)), None);
        let p128 = I256([0, 0, 1, 0]);
        let p127 = I256([0, 1u64 << 63, 0, 0]);
        assert_eq!(p128.checked_mul(p127), None);
        assert_eq!(p128.checked_neg().unwrap().checked_mul(p127), Some(I256::MIN));
        let big = I256([0, 1, 0, 0]);
        assert_eq!(big.checked_mul(big), Some(p128));
    }
}
