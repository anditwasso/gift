#![forbid(unsafe_code)]

//! Five-axis negative capability lattice (`CapMask` / `CapLattice`) for Gift Core v1.0.
//!
//! Implements the Boolean lattice $\mathbb{B}^5$ over
//! `(Copy, Send, Codec, Persisted, PureFrozen)` as specified in
//! `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §5:
//! - Persistence Implication Law: `Persisted(T) => Codec(T) && Send(T)`.
//! - `PureFrozen(T) <=> Send(T) && !HasLinear(T) && !HasArena(T) && !HasInteriorMut(T) && !HasFinalizer(T)`.
//! - `!PureFrozen(Secret<T>)` (and `!Copy`, `!Codec`, `!Persisted` for `Secret<T>`).

use std::fmt;
use std::ops::{BitAnd, BitOr};

/// Diagnostic code: capability required `Persisted` across a CPS yield boundary (Gate 1).
pub const E_CAP_NOT_PERSISTED: &str = "E-CAP-NOT-PERSISTED";

/// Diagnostic code: capability required `Send` across a task/thread boundary (Gate 2).
pub const E_CAP_NOT_SEND: &str = "E-CAP-NOT-SEND";

/// Diagnostic code: capability required `Codec` across a wire boundary (Gate 5).
pub const E_CAP_NO_CODEC: &str = "E-CAP-NO-CODEC";

/// Diagnostic code: capability required `PureFrozen` for shared read-only transfer (Gate 2).
pub const E_MEM_PUREFROZEN_VIOLATION: &str = "E-MEM-PUREFROZEN-VIOLATION";

/// Diagnostic code: forbidden capability or trait impl on `Secret<T>`.
pub const E_SEC_FORBIDDEN_IMPL: &str = "E-SEC-FORBIDDEN-IMPL";

/// Diagnostic code: capability mask violates `Persisted => Codec && Send`.
pub const E_CAP_PERSISTED_INVARIANT: &str = "E-CAP-PERSISTED-INVARIANT";

/// Diagnostic code: capability required `Copy`.
pub const E_CAP_NOT_COPY: &str = "E-CAP-NOT-COPY";

/// Individual axis of the 5-axis Gift capability lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CapAxis {
    /// Bitwise-copyable value semantics (`Copy`).
    Copy = 1 << 0,
    /// Safe to transfer across threads/tasks (`Send`).
    Send = 1 << 1,
    /// Deterministic wire serialization (`GFCBOR1`/JSON `Codec`).
    Codec = 1 << 2,
    /// Safe to capture across persistent CPS suspension points (`Persisted`).
    Persisted = 1 << 3,
    /// Deeply immutable, `Send`, linear-free, arena-free, finalizer-free (`PureFrozen`).
    PureFrozen = 1 << 4,
}

impl CapAxis {
    /// All five capability axes in canonical order.
    pub const ALL: [Self; 5] = [
        Self::Copy,
        Self::Send,
        Self::Codec,
        Self::Persisted,
        Self::PureFrozen,
    ];

    /// Underlying bit position mask.
    #[must_use]
    pub const fn bit(self) -> u8 {
        self as u8
    }

    /// Canonical spec axis name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Copy => "Copy",
            Self::Send => "Send",
            Self::Codec => "Codec",
            Self::Persisted => "Persisted",
            Self::PureFrozen => "PureFrozen",
        }
    }
}

impl fmt::Display for CapAxis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Bitflag representation of the 5-axis capability lattice $\mathbb{B}^5$.
///
/// Ordering: `a <= b` iff every capability bit set in `a` is also set in `b`
/// (`(a & b) == a`). `meet` (`&`) is greatest lower bound; `join` (`|`) is least upper bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CapMask(u8);

impl CapMask {
    /// Bottom element ($\bot$): no capabilities.
    pub const EMPTY: Self = Self(0);
    /// Alias for `EMPTY` (lattice bottom).
    pub const BOT: Self = Self::EMPTY;
    /// `Copy` axis bit.
    pub const COPY: Self = Self(CapAxis::Copy.bit());
    /// `Send` axis bit.
    pub const SEND: Self = Self(CapAxis::Send.bit());
    /// `Codec` axis bit.
    pub const CODEC: Self = Self(CapAxis::Codec.bit());
    /// `Persisted` axis bit.
    pub const PERSISTED: Self = Self(CapAxis::Persisted.bit());
    /// `PureFrozen` axis bit.
    pub const PURE_FROZEN: Self = Self(CapAxis::PureFrozen.bit());
    /// Top element ($\top$): all 5 capabilities present.
    pub const ALL: Self = Self(0b0001_1111);
    /// Alias for `ALL` (lattice top).
    pub const TOP: Self = Self::ALL;

    /// Constructs a `CapMask` from raw bits, truncating any bits above bit 4.
    #[must_use]
    pub const fn from_bits_truncate(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// Constructs a `CapMask` from explicit booleans for each of the 5 axes.
    #[must_use]
    pub const fn from_axes(
        copy: bool,
        send: bool,
        codec: bool,
        persisted: bool,
        pure_frozen: bool,
    ) -> Self {
        let mut bits = 0u8;
        if copy {
            bits |= Self::COPY.0;
        }
        if send {
            bits |= Self::SEND.0;
        }
        if codec {
            bits |= Self::CODEC.0;
        }
        if persisted {
            bits |= Self::PERSISTED.0;
        }
        if pure_frozen {
            bits |= Self::PURE_FROZEN.0;
        }
        Self(bits)
    }

    /// Returns the raw 5-bit representation.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` if `axis` is set.
    #[must_use]
    pub const fn has(self, axis: CapAxis) -> bool {
        (self.0 & axis.bit()) != 0
    }

    /// Returns `true` if `Copy` is set.
    #[must_use]
    pub const fn is_copy(self) -> bool {
        self.has(CapAxis::Copy)
    }

    /// Returns `true` if `Send` is set.
    #[must_use]
    pub const fn is_send(self) -> bool {
        self.has(CapAxis::Send)
    }

    /// Returns `true` if `Codec` is set.
    #[must_use]
    pub const fn is_codec(self) -> bool {
        self.has(CapAxis::Codec)
    }

    /// Returns `true` if `Persisted` is set.
    #[must_use]
    pub const fn is_persisted(self) -> bool {
        self.has(CapAxis::Persisted)
    }

    /// Returns `true` if `PureFrozen` is set.
    #[must_use]
    pub const fn is_pure_frozen(self) -> bool {
        self.has(CapAxis::PureFrozen)
    }

    /// Returns a copy with `axis` enabled.
    #[must_use]
    pub const fn with(self, axis: CapAxis) -> Self {
        Self(self.0 | axis.bit())
    }

    /// Returns a copy with `axis` cleared.
    #[must_use]
    pub const fn without(self, axis: CapAxis) -> Self {
        Self(self.0 & !axis.bit())
    }

    /// Lattice meet ($\sqcap$, bitwise AND): greatest lower bound.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// Lattice join ($\sqcup$, bitwise OR): least upper bound.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Partial order check: `self <= other` (every capability in `self` is in `other`).
    #[must_use]
    pub const fn le(self, other: Self) -> bool {
        (self.0 & other.0) == self.0
    }

    /// Returns `true` iff `self` provides all capabilities demanded by `required`
    /// (`required <= self`).
    #[must_use]
    pub const fn satisfies(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }

    /// Returns the subset of `required` capabilities absent from `self`.
    #[must_use]
    pub const fn missing(self, required: Self) -> Self {
        Self(required.0 & !self.0)
    }

    /// Returns `true` iff the Persistence Implication Law (`Persisted => Codec && Send`) holds.
    #[must_use]
    pub const fn persisted_invariant_holds(self) -> bool {
        !self.is_persisted() || (self.is_codec() && self.is_send())
    }

    /// Enforces `Persisted => Codec && Send` by clearing `Persisted` if either
    /// `Codec` or `Send` is absent.
    #[must_use]
    pub const fn normalize(self) -> Self {
        if self.persisted_invariant_holds() {
            self
        } else {
            self.without(CapAxis::Persisted)
        }
    }

    /// Returns the list of axes currently set in this mask.
    #[must_use]
    pub fn axes(self) -> Vec<CapAxis> {
        CapAxis::ALL
            .into_iter()
            .filter(|&axis| self.has(axis))
            .collect()
    }
}

impl BitAnd for CapMask {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        self.meet(rhs)
    }
}

impl BitOr for CapMask {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.join(rhs)
    }
}

impl fmt::Display for CapMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        f.write_str("{")?;
        for axis in CapAxis::ALL {
            if self.has(axis) {
                if !first {
                    f.write_str(", ")?;
                }
                f.write_str(axis.name())?;
                first = false;
            }
        }
        f.write_str("}")
    }
}

/// Structural modifiers that negatively restrict derived type capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TypeModifiers {
    /// Contains a strictly linear (`q = 1`) resource (e.g. `ZstLinear`, `BufLease`).
    pub has_linear: bool,
    /// Bound to a thread-local arena handle.
    pub has_arena: bool,
    /// Contains interior mutability (`Cell`, `Atomic`, `Mutex`).
    pub has_interior_mut: bool,
    /// Carries a drop/finalizer side effect.
    pub has_finalizer: bool,
    /// Wrapped in or tainted by `Secret<T>`.
    pub is_secret: bool,
    /// Platform pointer-width integer (`PtrInt` in Zone C).
    pub is_ptr_int: bool,
    /// Read-only `FrozenView<T>` handle.
    pub is_frozen_view: bool,
    /// Non-copyable by declaration (e.g. owned heap buffer or move-only struct).
    pub non_copy: bool,
}

/// Classification of a capability lattice violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapViolationKind {
    /// Actual capabilities fail to cover all required capabilities.
    MissingCapability {
        required: CapMask,
        actual: CapMask,
        missing: CapMask,
    },
    /// A mask claimed `Persisted` without both `Codec` and `Send`.
    PersistedInvariantViolation { actual: CapMask },
    /// A `Secret<T>` value was constrained by a forbidden capability (`Copy`, `Codec`, `Persisted`, `PureFrozen`).
    SecretForbiddenCapability { forbidden: CapMask },
}

/// Structured diagnostic violation emitted by `CapLattice` checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapViolation {
    /// Canonical Gift diagnostic code (e.g. `E-CAP-NOT-PERSISTED`).
    pub code: &'static str,
    /// Type name, binding, or expression subject.
    pub subject: String,
    /// Human-readable diagnostic explanation.
    pub message: String,
    /// Structured violation details.
    pub kind: CapViolationKind,
}

impl fmt::Display for CapViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}: {}", self.code, self.subject, self.message)
    }
}

/// Five-axis capability lattice operations, compound derivation, and gate diagnostics.
#[derive(Debug, Clone, Copy, Default)]
pub struct CapLattice;

impl CapLattice {
    /// Lattice meet ($\sqcap$).
    #[must_use]
    pub const fn meet(a: CapMask, b: CapMask) -> CapMask {
        a.meet(b)
    }

    /// Lattice join ($\sqcup$).
    #[must_use]
    pub const fn join(a: CapMask, b: CapMask) -> CapMask {
        a.join(b)
    }

    /// Returns `true` iff `actual` satisfies all capabilities in `required`.
    #[must_use]
    pub const fn satisfies(actual: CapMask, required: CapMask) -> bool {
        actual.satisfies(required)
    }

    /// Validates the Persistence Implication Law (`Persisted => Codec && Send`).
    pub fn validate_mask(subject: &str, mask: CapMask) -> Result<CapMask, CapViolation> {
        if mask.persisted_invariant_holds() {
            Ok(mask)
        } else {
            Err(CapViolation {
                code: E_CAP_PERSISTED_INVARIANT,
                subject: subject.to_owned(),
                message: format!(
                    "capability mask {mask} violates Persisted => Codec && Send invariant"
                ),
                kind: CapViolationKind::PersistedInvariantViolation { actual: mask },
            })
        }
    }

    /// Checks whether `actual` satisfies `required`, returning a `CapViolation` with the
    /// highest-priority canonical diagnostic code on failure.
    pub fn check_satisfies(
        subject: &str,
        actual: CapMask,
        required: CapMask,
    ) -> Result<(), CapViolation> {
        if actual.satisfies(required) {
            return Ok(());
        }
        let missing = actual.missing(required);
        let code = if missing.is_persisted() {
            E_CAP_NOT_PERSISTED
        } else if missing.is_pure_frozen() {
            E_MEM_PUREFROZEN_VIOLATION
        } else if missing.is_send() {
            E_CAP_NOT_SEND
        } else if missing.is_codec() {
            E_CAP_NO_CODEC
        } else {
            E_CAP_NOT_COPY
        };
        Err(CapViolation {
            code,
            subject: subject.to_owned(),
            message: format!(
                "type `{subject}` has capabilities {actual}, missing required {missing} (required {required})"
            ),
            kind: CapViolationKind::MissingCapability {
                required,
                actual,
                missing,
            },
        })
    }

    /// Enforces `E-SEC-FORBIDDEN-IMPL`: `Secret<T>` may never satisfy `Copy`, `Codec`,
    /// `Persisted`, or `PureFrozen`.
    pub fn check_secret_bound(subject: &str, required: CapMask) -> Result<(), CapViolation> {
        let forbidden_axes =
            CapMask::COPY | CapMask::CODEC | CapMask::PERSISTED | CapMask::PURE_FROZEN;
        let forbidden = required.meet(forbidden_axes);
        if forbidden.bits() == 0 {
            Ok(())
        } else {
            Err(CapViolation {
                code: E_SEC_FORBIDDEN_IMPL,
                subject: subject.to_owned(),
                message: format!(
                    "`Secret<T>` cannot satisfy forbidden capabilities {forbidden}"
                ),
                kind: CapViolationKind::SecretForbiddenCapability { forbidden },
            })
        }
    }

    /// Derives the 5-axis capability mask for a struct from its field capabilities,
    /// generic type parameter capabilities, and structural negative modifiers.
    #[must_use]
    pub fn derive_struct_caps(
        fields: &[CapMask],
        generic_params: &[CapMask],
        modifiers: TypeModifiers,
    ) -> CapMask {
        derive_struct_caps(fields, generic_params, modifiers)
    }

    /// Derives the 5-axis capability mask for an enum from its variants' field capabilities,
    /// generic type parameter capabilities, and structural negative modifiers.
    #[must_use]
    pub fn derive_enum_caps(
        variants: &[&[CapMask]],
        generic_params: &[CapMask],
        modifiers: TypeModifiers,
    ) -> CapMask {
        derive_enum_caps(variants, generic_params, modifiers)
    }

    /// Derives the 5-axis capability mask for a function or closure from its captured
    /// environment capabilities, whether it captures state, and whether it touches `Secret<T>`.
    #[must_use]
    pub fn derive_fn_caps(
        captures: &[CapMask],
        is_capturing_closure: bool,
        touches_secret: bool,
    ) -> CapMask {
        derive_fn_caps(captures, is_capturing_closure, touches_secret)
    }
}

/// Applies structural negative modifiers to an accumulated capability mask and enforces
/// `Persisted => Codec && Send`.
#[must_use]
pub const fn apply_modifiers(mut mask: CapMask, modifiers: TypeModifiers) -> CapMask {
    if modifiers.non_copy {
        mask = mask.without(CapAxis::Copy);
    }
    if modifiers.has_linear {
        mask = mask
            .without(CapAxis::Copy)
            .without(CapAxis::Codec)
            .without(CapAxis::Persisted)
            .without(CapAxis::PureFrozen);
    }
    if modifiers.has_arena {
        mask = mask
            .without(CapAxis::Send)
            .without(CapAxis::Codec)
            .without(CapAxis::Persisted)
            .without(CapAxis::PureFrozen);
    }
    if modifiers.has_interior_mut {
        mask = mask
            .without(CapAxis::Persisted)
            .without(CapAxis::PureFrozen);
    }
    if modifiers.has_finalizer {
        mask = mask
            .without(CapAxis::Copy)
            .without(CapAxis::PureFrozen);
    }
    if modifiers.is_secret {
        mask = mask
            .without(CapAxis::Copy)
            .without(CapAxis::Codec)
            .without(CapAxis::Persisted)
            .without(CapAxis::PureFrozen);
    }
    if modifiers.is_ptr_int || modifiers.is_frozen_view {
        mask = mask
            .without(CapAxis::Codec)
            .without(CapAxis::Persisted);
    }
    mask.normalize()
}

/// Derives the 5-axis capability mask of a struct as the lattice meet of all field masks
/// and generic parameter masks, restricted by `modifiers` and normalized.
#[must_use]
pub fn derive_struct_caps(
    fields: &[CapMask],
    generic_params: &[CapMask],
    modifiers: TypeModifiers,
) -> CapMask {
    let mut acc = CapMask::ALL;
    for &field in fields {
        acc = acc.meet(field.normalize());
    }
    for &param in generic_params {
        acc = acc.meet(param.normalize());
    }
    apply_modifiers(acc, modifiers)
}

/// Derives the 5-axis capability mask of an enum as the lattice meet across all variants'
/// payload fields and generic parameter masks, restricted by `modifiers` and normalized.
#[must_use]
pub fn derive_enum_caps(
    variants: &[&[CapMask]],
    generic_params: &[CapMask],
    modifiers: TypeModifiers,
) -> CapMask {
    let mut acc = CapMask::ALL;
    for variant_fields in variants {
        for &field in *variant_fields {
            acc = acc.meet(field.normalize());
        }
    }
    for &param in generic_params {
        acc = acc.meet(param.normalize());
    }
    apply_modifiers(acc, modifiers)
}

/// Derives the 5-axis capability mask of a function item or closure.
///
/// Function pointers and closures are never `Codec` or `Persisted`.
/// Non-capturing functions are `Copy | Send | PureFrozen` (unless `touches_secret`, which
/// strips `PureFrozen`). Capturing closures inherit the meet of their captured environment
/// projected onto `Copy | Send | PureFrozen`.
#[must_use]
pub fn derive_fn_caps(
    captures: &[CapMask],
    is_capturing_closure: bool,
    touches_secret: bool,
) -> CapMask {
    let fn_ceiling = CapMask::COPY | CapMask::SEND | CapMask::PURE_FROZEN;
    let mut acc = fn_ceiling;
    if is_capturing_closure || !captures.is_empty() {
        for &cap in captures {
            acc = acc.meet(cap.normalize());
        }
        acc = acc.meet(fn_ceiling);
    }
    if touches_secret {
        acc = acc.without(CapAxis::PureFrozen);
    }
    acc.normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enumerates all 32 elements of the Boolean lattice `B^5`.
    fn all_masks() -> Vec<CapMask> {
        (0u8..=31).map(CapMask::from_bits_truncate).collect()
    }

    #[test]
    fn lattice_laws_exhaustive_b5() {
        let masks = all_masks();
        for &a in &masks {
            // Idempotence
            assert_eq!(CapLattice::meet(a, a), a);
            assert_eq!(CapLattice::join(a, a), a);
            // Identity and annihilator bounds
            assert_eq!(CapLattice::meet(a, CapMask::TOP), a);
            assert_eq!(CapLattice::meet(a, CapMask::BOT), CapMask::BOT);
            assert_eq!(CapLattice::join(a, CapMask::BOT), a);
            assert_eq!(CapLattice::join(a, CapMask::TOP), CapMask::TOP);

            for &b in &masks {
                // Commutativity
                assert_eq!(CapLattice::meet(a, b), CapLattice::meet(b, a));
                assert_eq!(CapLattice::join(a, b), CapLattice::join(b, a));
                // Absorption
                assert_eq!(CapLattice::meet(a, CapLattice::join(a, b)), a);
                assert_eq!(CapLattice::join(a, CapLattice::meet(a, b)), a);
                // Consistency of satisfies with meet
                assert_eq!(CapLattice::satisfies(a, b), CapLattice::meet(a, b) == b);

                for &c in &masks {
                    // Associativity
                    assert_eq!(
                        CapLattice::meet(CapLattice::meet(a, b), c),
                        CapLattice::meet(a, CapLattice::meet(b, c))
                    );
                    assert_eq!(
                        CapLattice::join(CapLattice::join(a, b), c),
                        CapLattice::join(a, CapLattice::join(b, c))
                    );
                }
            }
        }
    }

    #[test]
    fn persisted_implication_law_and_diagnostics() {
        let bad_no_send = CapMask::COPY | CapMask::CODEC | CapMask::PERSISTED;
        assert!(!bad_no_send.persisted_invariant_holds());
        let err = CapLattice::validate_mask("LocalHandle", bad_no_send).unwrap_err();
        assert_eq!(err.code, E_CAP_PERSISTED_INVARIANT);
        assert!(!bad_no_send.normalize().is_persisted());
        assert!(bad_no_send.normalize().persisted_invariant_holds());

        let bad_no_codec = CapMask::COPY | CapMask::SEND | CapMask::PERSISTED;
        assert!(!bad_no_codec.persisted_invariant_holds());
        assert!(!bad_no_codec.normalize().is_persisted());

        let good = CapMask::SEND | CapMask::CODEC | CapMask::PERSISTED;
        assert!(good.persisted_invariant_holds());
        assert_eq!(CapLattice::validate_mask("Snapshot", good), Ok(good));

        // Diagnostic priority on missing capabilities
        let v_persisted =
            CapLattice::check_satisfies("PtrInt", CapMask::COPY | CapMask::SEND, CapMask::PERSISTED)
                .unwrap_err();
        assert_eq!(v_persisted.code, E_CAP_NOT_PERSISTED);

        let v_send =
            CapLattice::check_satisfies("ArenaRef", CapMask::COPY, CapMask::SEND).unwrap_err();
        assert_eq!(v_send.code, E_CAP_NOT_SEND);

        let v_codec =
            CapLattice::check_satisfies("PtrInt", CapMask::COPY | CapMask::SEND, CapMask::CODEC)
                .unwrap_err();
        assert_eq!(v_codec.code, E_CAP_NO_CODEC);

        let v_pf = CapLattice::check_satisfies(
            "MutexInt",
            CapMask::SEND | CapMask::CODEC,
            CapMask::PURE_FROZEN,
        )
        .unwrap_err();
        assert_eq!(v_pf.code, E_MEM_PUREFROZEN_VIOLATION);
    }

    #[test]
    fn pure_frozen_propagation_across_generic_params() {
        // Pure scalar T: all 5 axes
        let t_pure = CapMask::ALL;
        // Interior-mutable U: Send + Codec, but NOT PureFrozen or Persisted
        let u_interior_mut = derive_struct_caps(
            &[CapMask::ALL],
            &[],
            TypeModifiers {
                has_interior_mut: true,
                ..TypeModifiers::default()
            },
        );
        assert!(u_interior_mut.is_send());
        assert!(!u_interior_mut.is_pure_frozen());
        assert!(!u_interior_mut.is_persisted());

        // Generic wrapper `Boxed<T>` with pure T remains PureFrozen
        let boxed_pure = derive_struct_caps(&[], &[t_pure], TypeModifiers::default());
        assert!(boxed_pure.is_pure_frozen());
        assert!(boxed_pure.is_persisted());

        // Generic wrapper `Boxed<U>` loses PureFrozen because generic param U is !PureFrozen
        let boxed_mut = derive_struct_caps(&[], &[u_interior_mut], TypeModifiers::default());
        assert!(!boxed_mut.is_pure_frozen());
        assert!(!boxed_mut.is_persisted());
        assert!(boxed_mut.is_send());

        // Generic enum `Result<T, Secret<E>>`: Secret param strips PureFrozen, Codec, Persisted, Copy
        let secret_e = derive_struct_caps(
            &[CapMask::ALL],
            &[],
            TypeModifiers {
                is_secret: true,
                ..TypeModifiers::default()
            },
        );
        assert!(secret_e.is_send());
        assert!(!secret_e.is_pure_frozen());
        assert!(!secret_e.is_codec());
        assert!(!secret_e.is_persisted());
        assert!(!secret_e.is_copy());

        let result_with_secret = derive_enum_caps(
            &[&[t_pure], &[secret_e]],
            &[t_pure, secret_e],
            TypeModifiers::default(),
        );
        assert!(!result_with_secret.is_pure_frozen());
        assert!(!result_with_secret.is_persisted());
        assert!(result_with_secret.is_send());

        // Explicit Secret<T> bound check fails with E-SEC-FORBIDDEN-IMPL
        let sec_err =
            CapLattice::check_secret_bound("Secret<ApiKey>", CapMask::PURE_FROZEN).unwrap_err();
        assert_eq!(sec_err.code, E_SEC_FORBIDDEN_IMPL);
        assert!(CapLattice::check_secret_bound("Secret<ApiKey>", CapMask::SEND).is_ok());
    }

    #[test]
    fn derive_fn_caps_closures_and_secret_taint() {
        let pure_fn = derive_fn_caps(&[], false, false);
        assert!(pure_fn.is_copy());
        assert!(pure_fn.is_send());
        assert!(pure_fn.is_pure_frozen());
        assert!(!pure_fn.is_codec());
        assert!(!pure_fn.is_persisted());

        let secret_fn = derive_fn_caps(&[], false, true);
        assert!(!secret_fn.is_pure_frozen());
        assert!(secret_fn.is_send());

        let local_arena = derive_struct_caps(
            &[],
            &[],
            TypeModifiers {
                has_arena: true,
                ..TypeModifiers::default()
            },
        );
        let closure_with_arena = derive_fn_caps(&[CapMask::ALL, local_arena], true, false);
        assert!(!closure_with_arena.is_send());
        assert!(!closure_with_arena.is_pure_frozen());
    }
}
