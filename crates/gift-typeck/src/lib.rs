#![forbid(unsafe_code)]

//! Layer 1 type-checking and lattice foundations for Gift Core v1.0 (`gift-typeck`).
//!
//! Defines the three-zone isolation lattice (`ZoneA <= ZoneB <= ZoneC`),
//! four-tier visibility lattice (`Priv < Pkg < Workspace < Pub`),
//! five-axis negative capability lattice (`CapVec5`), SI 7-dimensional
//! plus nominal unit tags (`UnitTag`, isolating `USD != EUR`), and exposes
//! the modular type-checking subsystems (`decimal_unit`, `exhaustiveness`,
//! `jpi5`, `lattice`, `module_graph`, `visibility`).

pub mod decimal_unit;
pub mod driver;
pub mod exhaustiveness;
pub mod jpi5;
pub mod lattice;
pub mod module_graph;
pub mod visibility;

pub use driver::{TypeckReport, check_upq_module};

use gift_syntax::is_file_private_ident;

/// Diagnostic code for visibility leakage (`decl_vis > ref_vis`).
pub const E_VIS_LEAK: &str = "E-VIS-LEAK";

/// Diagnostic code for forbidden capability/trait impl on `Secret<T>` (e.g. `PureFrozen`).
pub const E_SEC_FORBIDDEN_IMPL: &str = "E-SEC-FORBIDDEN-IMPL";

/// Diagnostic code when a capability vector violates `Persisted => Codec && Send`.
pub const E_CAP_PERSISTED_INVARIANT: &str = "E-CAP-PERSISTED-INVARIANT";

/// Three-zone security and isolation lattice (`ZoneA <= ZoneB <= ZoneC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Zone {
    /// Core deterministic, formally verifiable zone.
    ZoneA = 0,
    /// Controlled systems / effectful zone.
    ZoneB = 1,
    /// Host adapter / FFI boundary zone.
    ZoneC = 2,
}

impl Zone {
    /// Numeric lattice rank (`0`, `1`, `2`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Lattice join (least upper bound).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::ZoneC, _) | (_, Self::ZoneC) => Self::ZoneC,
            (Self::ZoneB, _) | (_, Self::ZoneB) => Self::ZoneB,
            (Self::ZoneA, Self::ZoneA) => Self::ZoneA,
        }
    }
}

/// Four-tier single-SSOT visibility lattice (`Priv < Pkg < Workspace < Pub`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Vis {
    /// File-private (`_` prefix).
    Priv = 0,
    /// Package-internal default visibility.
    Pkg = 1,
    /// Workspace-wide visibility.
    Workspace = 2,
    /// Publicly exported visibility.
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
    /// Numeric lattice rank (`0..=3`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Infers default visibility from an identifier's lexical `_` prefix.
    #[must_use]
    pub fn default_for_ident(ident: &str) -> Self {
        if is_file_private_ident(ident) {
            Self::Priv
        } else {
            Self::Pkg
        }
    }

    /// Returns `true` if a declaration with visibility `self` is accessible under `rel`.
    #[must_use]
    pub const fn can_access(self, rel: AccessRelation) -> bool {
        match (self, rel) {
            (Self::Priv, AccessRelation::SameFile | AccessRelation::WhiteBoxTestPair) => true,
            (Self::Priv, _) => false,
            (Self::Pkg, AccessRelation::ExternalPackage | AccessRelation::SameWorkspace) => false,
            (Self::Pkg, _) => true,
            (Self::Workspace, AccessRelation::ExternalPackage) => false,
            (Self::Workspace, _) => true,
            (Self::Pub, _) => true,
        }
    }

    /// Checks `E-VIS-LEAK`: every referenced type in a declaration's signature must be at least
    /// as visible as the declaration itself (`decl_vis <= ref_vis`).
    pub fn check_signature_visibility(self, referenced: &[Self]) -> Result<(), &'static str> {
        if referenced.iter().all(|r| self <= *r) {
            Ok(())
        } else {
            Err(E_VIS_LEAK)
        }
    }
}

/// Five-axis negative capability lattice (`B^5`) derived by `JPI_5`.
///
/// Invariants:
/// - `can_persisted => can_codec && can_send`
/// - `!PureFrozen(Secret<T>)`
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
    /// Lattice top (`true` on all 5 axes).
    pub const TOP: Self = Self {
        can_copy: true,
        can_send: true,
        can_codec: true,
        can_persisted: true,
        is_pure_frozen: true,
    };

    /// Lattice bottom (`false` on all 5 axes).
    pub const BOT: Self = Self {
        can_copy: false,
        can_send: false,
        can_codec: false,
        can_persisted: false,
        is_pure_frozen: false,
    };

    /// Constructs a validated `CapVec5`, rejecting violations of `Persisted => Codec && Send`.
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

    /// Soundly derives `CapVec5` from structural `TypeProps`, guaranteeing:
    /// - `can_persisted => can_codec && can_send`
    /// - `Secret<T>` is never `Copy`, `Codec`, `Persisted`, or `PureFrozen`.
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

    /// Returns `true` iff `Persisted => Codec && Send` holds.
    #[must_use]
    pub const fn satisfies_persisted_invariant(self) -> bool {
        !self.can_persisted || (self.can_codec && self.can_send)
    }

    /// Pointwise lattice meet (`&&`) used when combining struct/enum field capabilities.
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

    /// Pointwise partial order (`self <= other`).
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
    /// Dimensionless identity element (`0^7`).
    pub const ZERO: Self = Self {
        m: 0,
        kg: 0,
        s: 0,
        amp: 0,
        k: 0,
        mol: 0,
        cd: 0,
    };

    /// Multiplies two physical dimensions (component-wise exponent addition).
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

    /// Divides two physical dimensions (component-wise exponent subtraction).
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
    /// ISO-4217 currency code (e.g. `"USD"`, `"EUR"`).
    Currency(String),
    /// User-defined nominal unit identifier.
    Custom(u64),
}

/// Complete unit tag combining SI 7-dimensional vector and nominal discriminator.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct UnitTag {
    pub dim: DimVec,
    pub nominal: NominalUnit,
}

impl UnitTag {
    /// Dimensionless, non-nominal unit tag.
    #[must_use]
    pub fn dimensionless() -> Self {
        Self::default()
    }

    /// Pure SI physical unit tag.
    #[must_use]
    pub fn si(dim: DimVec) -> Self {
        Self {
            dim,
            nominal: NominalUnit::None,
        }
    }

    /// Nominal ISO-4217 currency unit tag.
    #[must_use]
    pub fn currency(iso4217: impl Into<String>) -> Self {
        Self {
            dim: DimVec::ZERO,
            nominal: NominalUnit::Currency(iso4217.into()),
        }
    }

    /// Nominal custom unit tag.
    #[must_use]
    pub fn custom(id: u64) -> Self {
        Self {
            dim: DimVec::ZERO,
            nominal: NominalUnit::Custom(id),
        }
    }

    /// Returns `true` iff two quantities with these unit tags can be added or subtracted.
    #[must_use]
    pub fn add_compatible(&self, other: &Self) -> bool {
        self == other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_ordering_and_join() {
        assert!(Zone::ZoneA <= Zone::ZoneB);
        assert!(Zone::ZoneB <= Zone::ZoneC);
        assert!(Zone::ZoneA < Zone::ZoneC);
        assert_eq!(Zone::ZoneA.join(Zone::ZoneB), Zone::ZoneB);
        assert_eq!(Zone::ZoneB.join(Zone::ZoneC), Zone::ZoneC);
        assert_eq!(Zone::ZoneC.join(Zone::ZoneA), Zone::ZoneC);
        assert_eq!(Zone::ZoneA.join(Zone::ZoneA), Zone::ZoneA);
    }

    #[test]
    fn vis_lattice_and_leak_check() {
        assert!(Vis::Priv < Vis::Pkg);
        assert!(Vis::Pkg < Vis::Workspace);
        assert!(Vis::Workspace < Vis::Pub);

        assert_eq!(Vis::default_for_ident("_secret_fn"), Vis::Priv);
        assert_eq!(Vis::default_for_ident("public_in_pkg"), Vis::Pkg);

        assert!(Vis::Priv.can_access(AccessRelation::SameFile));
        assert!(Vis::Priv.can_access(AccessRelation::WhiteBoxTestPair));
        assert!(!Vis::Priv.can_access(AccessRelation::SamePackage));
        assert!(!Vis::Pkg.can_access(AccessRelation::SameWorkspace));
        assert!(Vis::Workspace.can_access(AccessRelation::SameWorkspace));
        assert!(!Vis::Workspace.can_access(AccessRelation::ExternalPackage));
        assert!(Vis::Pub.can_access(AccessRelation::ExternalPackage));

        assert_eq!(
            Vis::Pub.check_signature_visibility(&[Vis::Pub, Vis::Pkg]),
            Err(E_VIS_LEAK)
        );
        assert_eq!(
            Vis::Pkg.check_signature_visibility(&[Vis::Pub, Vis::Workspace, Vis::Pkg]),
            Ok(())
        );
    }

    #[test]
    fn capvec5_invariants_and_secret_pure_frozen_forbid() {
        assert_eq!(
            CapVec5::checked(true, false, true, true, false),
            Err(E_CAP_PERSISTED_INVARIANT)
        );
        assert_eq!(
            CapVec5::checked(true, true, false, true, false),
            Err(E_CAP_PERSISTED_INVARIANT)
        );
        assert!(CapVec5::checked(true, true, true, true, true).is_ok());

        let plain = CapVec5::derive(
            TypeProps {
                is_send: true,
                ..TypeProps::default()
            },
            true,
        );
        assert_eq!(plain, CapVec5::TOP);
        assert!(plain.satisfies_persisted_invariant());

        let secret = CapVec5::derive(
            TypeProps {
                is_send: true,
                is_secret: true,
                has_finalizer: true,
                ..TypeProps::default()
            },
            true,
        );
        assert!(!secret.can_copy);
        assert!(secret.can_send);
        assert!(!secret.can_codec);
        assert!(!secret.can_persisted);
        assert!(!secret.is_pure_frozen);
        assert!(secret.satisfies_persisted_invariant());

        // Even if has_finalizer were omitted, Secret<T> is still never PureFrozen.
        let secret_without_flag = CapVec5::derive(
            TypeProps {
                is_send: true,
                is_secret: true,
                ..TypeProps::default()
            },
            true,
        );
        assert!(!secret_without_flag.is_pure_frozen);

        let interior_mut = CapVec5::derive(
            TypeProps {
                is_send: true,
                has_interior_mut: true,
                ..TypeProps::default()
            },
            false,
        );
        assert!(!interior_mut.can_persisted);
        assert!(!interior_mut.is_pure_frozen);

        let combined = plain.meet(secret);
        assert!(combined.le(plain));
        assert!(combined.le(secret));
        assert!(!combined.is_pure_frozen);
    }

    #[test]
    fn unit_tag_si_algebra_and_currency_isolation() {
        let meter = DimVec {
            m: 1,
            ..DimVec::ZERO
        };
        let second = DimVec {
            s: 1,
            ..DimVec::ZERO
        };
        let velocity = meter.div(second);
        assert_eq!(velocity.mul(second), meter);

        let usd = UnitTag::currency("USD");
        let eur = UnitTag::currency("EUR");
        assert_ne!(usd, eur);
        assert!(!usd.add_compatible(&eur));
        assert!(usd.add_compatible(&UnitTag::currency("USD")));
        assert!(!UnitTag::si(meter).add_compatible(&UnitTag::si(second)));
    }
}
