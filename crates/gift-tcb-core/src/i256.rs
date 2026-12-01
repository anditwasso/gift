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
        Self::ZERO.checked_add_sub(self, true)
    }

    #[must_use]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        self.checked_add_sub(rhs, false)
    }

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

    #[must_use]
    pub const fn checked_mul(self, rhs: Self) -> Option<Self> {
        let neg = self.is_neg() ^ rhs.is_neg();
        let (a, b) = (abs_limbs(self), abs_limbs(rhs));
        let mut prod = [0u64; 8];
        let mut i = 0;
        while i < 4 {
            let (mut carry, mut j) = (0u128, 0);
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
        } else if !top_bit || matches!(lo, [0, 0, 0, 0x8000_0000_0000_0000]) {
            Some(Self(add_limbs([0; 4], lo, true)))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn cmp_const(self, other: Self) -> Ordering {
        if self.is_neg() != other.is_neg() {
            return if self.is_neg() {
                Ordering::Less
            } else {
                Ordering::Greater
            };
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

const fn abs_limbs(x: I256) -> [u64; 4] {
    if x.is_neg() {
        add_limbs([0; 4], x.0, true)
    } else {
        x.0
    }
}

const fn add_limbs(a: [u64; 4], b: [u64; 4], sub: bool) -> [u64; 4] {
    let mut out = [0u64; 4];
    let mut carry = sub as u64;
    let mut i = 0;
    while i < 4 {
        let rhs = if sub { !b[i] } else { b[i] };
        let (s1, c1) = a[i].overflowing_add(rhs);
        let (s2, c2) = s1.overflowing_add(carry);
        out[i] = s2;
        carry = (c1 as u64) + (c2 as u64);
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

    const Z: I256 = I256::ZERO;
    const O: I256 = I256::ONE;
    const N: I256 = I256::NEG_ONE;
    const MIN: I256 = I256::MIN;
    const MAX: I256 = I256::MAX;
    const fn f(v: i64) -> I256 {
        I256::from_i64(v)
    }

    #[test]
    fn basics_bytes_and_ordering() {
        assert!(Z.is_zero() && !Z.is_neg() && !Z.is_pos());
        assert!(O.is_pos() && !O.is_neg());
        assert!(N.is_neg() && !N.is_pos());
        assert_eq!((f(-1), f(0), f(42).to_le_bytes()[0]), (N, Z, 42));
        let sample = I256([
            0x0123_4567_89ab_cdef,
            0xfedc_ba98_7654_3210,
            7,
            0x7fff_ffff_ffff_ffff,
        ]);
        assert_eq!(I256::from_le_bytes(sample.to_le_bytes()), sample);
        for w in [MIN, f(-100), f(-50), N, Z, O, MAX].windows(2) {
            assert_eq!(w[0].cmp(&w[1]), Ordering::Less);
        }
    }

    #[test]
    fn checked_add_sub_neg_and_overflows() {
        let a = I256([u64::MAX, u64::MAX, 0, 0]);
        let c = I256([0, 0, 1, 0]);
        let max_m1 = I256([u64::MAX - 1, u64::MAX, u64::MAX, (1 << 63) - 1]);
        for (sub, x, y, want) in [
            (false, f(10), f(-3), Some(f(7))),
            (false, MAX, O, None),
            (false, MIN, N, None),
            (false, MAX, N, Some(max_m1)),
            (false, a, O, Some(c)),
            (true, MIN, O, None),
            (true, MAX, N, None),
            (true, Z, MIN, None),
            (true, c, O, Some(a)),
        ] {
            assert_eq!(
                if sub {
                    x.checked_sub(y)
                } else {
                    x.checked_add(y)
                },
                want
            );
        }
        assert_eq!(MIN.checked_neg(), None);
        assert_eq!(MAX.checked_neg(), Some(MIN.checked_add(O).unwrap()));
    }

    #[test]
    fn checked_mul_exact_and_boundaries() {
        let p128 = I256([0, 0, 1, 0]);
        let p127 = I256([0, 1u64 << 63, 0, 0]);
        let big = I256([0, 1, 0, 0]);
        for (x, y, want) in [
            (f(-7), f(9), Some(f(-63))),
            (f(-7), f(-9), Some(f(63))),
            (MIN, Z, Some(Z)),
            (MIN, O, Some(MIN)),
            (MIN, N, None),
            (MAX, f(2), None),
            (p128, p127, None),
            (p128.checked_neg().unwrap(), p127, Some(MIN)),
            (big, big, Some(p128)),
        ] {
            assert_eq!(x.checked_mul(y), want);
        }
    }
}
