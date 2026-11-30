#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Layer 4 operations core primitives: package identity keys, GFCAS-2
//! 4-tuple content digests, and Diverse Double-Compiling (DDC) convergence
//! reporting.

/// Package major-version compatibility epoch (`MajorCompat`).
pub type MajorCompat = u32;

/// 64-bit canonical content hash suffix (`Hash64`).
pub type Hash64 = u64;

/// Canonical package identity key `(Name, MajorCompat, Hash64)`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PkgKey {
    pub name: String,
    pub major_compat: MajorCompat,
    pub hash64: Hash64,
}

impl PkgKey {
    /// Creates a new package key from `(Name, MajorCompat, Hash64)`.
    pub fn new(name: impl Into<String>, major_compat: MajorCompat, hash64: Hash64) -> Self {
        Self {
            name: name.into(),
            major_compat,
            hash64,
        }
    }

    /// Projects the key as a canonical `(Name, MajorCompat, Hash64)` tuple.
    pub fn as_tuple(&self) -> (&str, MajorCompat, Hash64) {
        (&self.name, self.major_compat, self.hash64)
    }

    /// Returns true if both keys share package name and major compatibility epoch.
    pub fn is_major_compatible_with(&self, other: &Self) -> bool {
        self.name == other.name && self.major_compat == other.major_compat
    }

    /// Formats a deterministic ASCII identifier `name@vMajor#Hash64Hex`.
    pub fn canonical_id(&self) -> String {
        format!("{}@v{}#{:016x}", self.name, self.major_compat, self.hash64)
    }
}

/// GFCAS-2 4-tuple content-addressed digest covering source, IR, environment,
/// and toolchain commitments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Gfcas2Digest4 {
    pub source_digest: [u8; 32],
    pub ir_digest: [u8; 32],
    pub env_digest: [u8; 32],
    pub toolchain_digest: [u8; 32],
}

impl Gfcas2Digest4 {
    /// Constructs a GFCAS-2 4-tuple digest.
    pub const fn new(
        source_digest: [u8; 32],
        ir_digest: [u8; 32],
        env_digest: [u8; 32],
        toolchain_digest: [u8; 32],
    ) -> Self {
        Self {
            source_digest,
            ir_digest,
            env_digest,
            toolchain_digest,
        }
    }

    /// Projects the four 32-byte digest slots as a tuple.
    pub const fn as_tuple(&self) -> (&[u8; 32], &[u8; 32], &[u8; 32], &[u8; 32]) {
        (
            &self.source_digest,
            &self.ir_digest,
            &self.env_digest,
            &self.toolchain_digest,
        )
    }

    /// Counts how many of the 4 digest slots differ from `other` (0..=4).
    pub fn diff_slot_count(&self, other: &Self) -> u8 {
        let mut diffs = 0u8;
        if self.source_digest != other.source_digest {
            diffs += 1;
        }
        if self.ir_digest != other.ir_digest {
            diffs += 1;
        }
        if self.env_digest != other.env_digest {
            diffs += 1;
        }
        if self.toolchain_digest != other.toolchain_digest {
            diffs += 1;
        }
        diffs
    }
}

/// Diverse Double-Compiling (DDC) convergence comparison report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdcConvergenceReport {
    pub primary_compiler: String,
    pub independent_compiler: String,
    pub primary_digest: Gfcas2Digest4,
    pub independent_digest: Gfcas2Digest4,
    pub converged: bool,
    pub mismatched_slots: u8,
}

impl DdcConvergenceReport {
    /// Compares two independent compiler build digests and produces a
    /// convergence report.
    pub fn evaluate(
        primary_compiler: impl Into<String>,
        primary_digest: Gfcas2Digest4,
        independent_compiler: impl Into<String>,
        independent_digest: Gfcas2Digest4,
    ) -> Self {
        let mismatched_slots = primary_digest.diff_slot_count(&independent_digest);
        Self {
            primary_compiler: primary_compiler.into(),
            independent_compiler: independent_compiler.into(),
            primary_digest,
            independent_digest,
            converged: mismatched_slots == 0,
            mismatched_slots,
        }
    }

    /// Returns true iff all 4 GFCAS-2 digest slots matched identically.
    pub const fn is_converged(&self) -> bool {
        self.converged
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_digest(seed: u8) -> Gfcas2Digest4 {
        Gfcas2Digest4::new([seed; 32], [seed + 1; 32], [seed + 2; 32], [seed + 3; 32])
    }

    #[test]
    fn pkg_key_tuple_compatibility_and_canonical_id() {
        let a = PkgKey::new("std.crypto", 1, 0x0123_4567_89ab_cdef);
        let b = PkgKey::new("std.crypto", 1, 0xfedc_ba98_7654_3210);
        let c = PkgKey::new("std.crypto", 2, 0x0123_4567_89ab_cdef);

        assert_eq!(a.as_tuple(), ("std.crypto", 1, 0x0123_4567_89ab_cdef));
        assert_eq!(a.canonical_id(), "std.crypto@v1#0123456789abcdef");
        assert!(a.is_major_compatible_with(&b));
        assert_ne!(a, b);
        assert!(!a.is_major_compatible_with(&c));
        assert!(a < b);
    }

    #[test]
    fn gfcas2_digest4_and_ddc_convergence_report() {
        let d1 = sample_digest(10);
        let d2 = sample_digest(10);
        assert_eq!(d1.as_tuple().0, &[10u8; 32]);
        assert_eq!(d1.diff_slot_count(&d2), 0);

        let converged = DdcConvergenceReport::evaluate("giftc-stage1", d1, "giftc-alt", d2);
        assert!(converged.is_converged());
        assert_eq!(converged.mismatched_slots, 0);

        let mut d3 = d1;
        d3.ir_digest = [0xff; 32];
        d3.toolchain_digest = [0xee; 32];
        let diverged = DdcConvergenceReport::evaluate("giftc-stage1", d1, "giftc-alt", d3);
        assert!(!diverged.is_converged());
        assert_eq!(diverged.mismatched_slots, 2);
    }
}
