#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

//! Layer 1 type-checking and lattice foundations for Gift Core v1.0 (`gift-typeck`).
//!
//! Implements joint principal inference (`jpi5`), security/effect lattices (`lattice`),
//! pattern exhaustiveness checking (`exhaustiveness`), exact decimal/unit arithmetic
//! (`decimal_unit`), module graph & visibility enforcement (`module_graph`, `visibility`),
//! and the unified type-check driver (`driver`). Emits canonical `E-TYP-*` diagnostics.

pub mod decimal_unit;
pub mod driver;
pub mod exhaustiveness;
pub mod jpi5;
pub mod lattice;
pub mod module_graph;
pub mod visibility;

pub use driver::{TypeckReport, check_upq_module};

use gift_syntax::is_file_private_ident;

pub const E_VIS_LEAK: &str = "E-VIS-LEAK";
pub const E_SEC_FORBIDDEN_IMPL: &str = "E-SEC-FORBIDDEN-IMPL";
pub const E_CAP_PERSISTED_INVARIANT: &str = "E-CAP-PERSISTED-INVARIANT";

/// Three-zone security and isolation lattice (`ZoneA <= ZoneB <= ZoneC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Zone {
    ZoneA = 0,
    ZoneB = 1,
    ZoneC = 2,
}

impl Zone {
    /// Returns the numeric privilege rank (`0..=2`) of this zone.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Returns the least upper bound (most permissive) of two zones.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        if self as u8 >= other as u8 {
            self
        } else {
            other
        }
    }
}

/// Four-tier single-SSOT visibility lattice (`Priv < Pkg < Workspace < Pub`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Vis {
    Priv = 0,
    Pkg = 1,
    Workspace = 2,
    Pub = 3,
}

/// Caller-to-callee access relation used to verify visibility soundness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessRelation {
    SameFile,
    WhiteBoxTestPair,
    SamePackage,
    SameWorkspace,
    ExternalPackage,
}

impl Vis {
    /// Returns the numeric rank (`0..=3`) of this visibility tier.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Infers default visibility (`Private` if leading `_`, else `Package`).
    #[must_use]
    pub fn default_for_ident(ident: &str) -> Self {
        if is_file_private_ident(ident) {
            Self::Priv
        } else {
            Self::Pkg
        }
    }

    /// Returns `true` if a declaration with `self` visibility is accessible across `rel`.
    #[must_use]
    pub const fn can_access(self, rel: AccessRelation) -> bool {
        let required = match rel {
            AccessRelation::SameFile | AccessRelation::WhiteBoxTestPair => Self::Priv,
            AccessRelation::SamePackage => Self::Pkg,
            AccessRelation::SameWorkspace => Self::Workspace,
            AccessRelation::ExternalPackage => Self::Pub,
        };
        (self as u8) >= (required as u8)
    }

    /// Verifies that a public/exported signature does not leak a narrower-visibility type.
    ///
    /// # Errors
    /// Returns an error message if any referenced type has strictly lower visibility.
    pub fn check_signature_visibility(self, referenced: &[Self]) -> Result<(), &'static str> {
        if referenced.iter().all(|r| self <= *r) {
            Ok(())
        } else {
            Err(E_VIS_LEAK)
        }
    }
}

/// Five-axis negative capability lattice (`B^5`) derived by `JPI_5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CapVec5 {
    pub can_copy: bool,
    pub can_send: bool,
    pub can_codec: bool,
    pub can_persisted: bool,
    pub is_pure_frozen: bool,
}

/// Structural type properties used to soundly derive `CapVec5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TypeProps {
    pub is_send: bool,
    pub has_linear: bool,
    pub has_arena: bool,
    pub has_interior_mut: bool,
    pub has_finalizer: bool,
    pub is_secret: bool,
    pub is_ptr_int: bool,
    pub is_frozen_view: bool,
}

impl CapVec5 {
    pub const TOP: Self = Self {
        can_copy: true,
        can_send: true,
        can_codec: true,
        can_persisted: true,
        is_pure_frozen: true,
    };
    pub const BOT: Self = Self {
        can_copy: false,
        can_send: false,
        can_codec: false,
        can_persisted: false,
        is_pure_frozen: false,
    };

    /// Constructs a [`TypeProps`] after verifying `persisted => (codec && send)`.
    ///
    /// # Errors
    /// Returns an error message if `persisted` is `true` while `codec` or `send` is `false`.
    pub const fn checked(
        can_copy: bool,
        can_send: bool,
        can_codec: bool,
        can_persisted: bool,
        is_pure_frozen: bool,
    ) -> Result<Self, &'static str> {
        if can_persisted && !(can_codec && can_send) {
            return Err(E_CAP_PERSISTED_INVARIANT);
        }
        Ok(Self {
            can_copy,
            can_send,
            can_codec,
            can_persisted,
            is_pure_frozen,
        })
    }

    /// Derives the 5-axis capability vector from [`TypeProps`] and `is_copy`.
    #[must_use]
    pub const fn derive(props: TypeProps, is_copy: bool) -> Self {
        let can_copy = is_copy && !props.has_linear && !props.is_secret;
        let can_send = props.is_send && !props.has_arena;
        let can_codec = !props.has_linear
            && !props.has_arena
            && !props.is_secret
            && !props.is_ptr_int
            && !props.is_frozen_view;
        let can_persisted = can_send && can_codec && !props.has_interior_mut;
        let is_pure_frozen = can_send
            && !props.has_linear
            && !props.has_interior_mut
            && !props.has_finalizer
            && !props.is_secret;
        Self {
            can_copy,
            can_send,
            can_codec,
            can_persisted,
            is_pure_frozen,
        }
    }

    /// Returns `true` if `persisted => (codec && send)` holds.
    #[must_use]
    pub const fn satisfies_persisted_invariant(self) -> bool {
        !self.can_persisted || (self.can_codec && self.can_send)
    }

    /// Computes the component-wise meet (AND) of two capability vectors.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        Self {
            can_copy: self.can_copy && other.can_copy,
            can_send: self.can_send && other.can_send,
            can_codec: self.can_codec && other.can_codec,
            can_persisted: self.can_persisted && other.can_persisted,
            is_pure_frozen: self.is_pure_frozen && other.is_pure_frozen,
        }
    }

    /// Returns `true` if `self` is pointwise less-than-or-equal to `other`.
    #[must_use]
    pub const fn le(self, other: Self) -> bool {
        (!self.can_copy || other.can_copy)
            && (!self.can_send || other.can_send)
            && (!self.can_codec || other.can_codec)
            && (!self.can_persisted || other.can_persisted)
            && (!self.is_pure_frozen || other.is_pure_frozen)
    }
}

/// SI 7-dimensional physical exponent vector (`m, kg, s, A, K, mol, cd`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DimVec {
    pub m: i32,
    pub kg: i32,
    pub s: i32,
    pub amp: i32,
    pub k: i32,
    pub mol: i32,
    pub cd: i32,
}

impl DimVec {
    pub const ZERO: Self = Self {
        m: 0,
        kg: 0,
        s: 0,
        amp: 0,
        k: 0,
        mol: 0,
        cd: 0,
    };

    /// Multiplies two SI dimension vectors by adding their exponents.
    #[must_use]
    pub const fn mul(self, rhs: Self) -> Self {
        Self {
            m: self.m + rhs.m,
            kg: self.kg + rhs.kg,
            s: self.s + rhs.s,
            amp: self.amp + rhs.amp,
            k: self.k + rhs.k,
            mol: self.mol + rhs.mol,
            cd: self.cd + rhs.cd,
        }
    }

    /// Divides two SI dimension vectors by subtracting `rhs` exponents from `self`.
    #[must_use]
    pub const fn div(self, rhs: Self) -> Self {
        Self {
            m: self.m - rhs.m,
            kg: self.kg - rhs.kg,
            s: self.s - rhs.s,
            amp: self.amp - rhs.amp,
            k: self.k - rhs.k,
            mol: self.mol - rhs.mol,
            cd: self.cd - rhs.cd,
        }
    }
}

/// Nominal unit discriminator isolating currencies (`USD != EUR`) and custom units.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum NominalUnit {
    #[default]
    None,
    Currency(String),
    Custom(u64),
}

/// Complete unit tag combining SI 7-dimensional vector and nominal discriminator.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct UnitTag {
    pub dim: DimVec,
    pub nominal: NominalUnit,
}

impl UnitTag {
    /// Returns the dimensionless scalar unit.
    #[must_use]
    pub fn dimensionless() -> Self {
        Self::default()
    }
    /// Constructs a physical SI unit from an exponent vector.
    #[must_use]
    pub fn si(dim: DimVec) -> Self {
        Self {
            dim,
            nominal: NominalUnit::None,
        }
    }
    /// Constructs a nominal currency unit keyed by ISO-4217 code.
    #[must_use]
    pub fn currency(iso4217: impl Into<String>) -> Self {
        Self {
            dim: DimVec::ZERO,
            nominal: NominalUnit::Currency(iso4217.into()),
        }
    }
    /// Constructs a nominal custom unit keyed by `id`.
    #[must_use]
    pub fn custom(id: u64) -> Self {
        Self {
            dim: DimVec::ZERO,
            nominal: NominalUnit::Custom(id),
        }
    }
    /// Returns `true` if `self` and `other` can be added or compared.
    #[must_use]
    pub fn add_compatible(&self, other: &Self) -> bool {
        self == other
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
