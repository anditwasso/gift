#![forbid(unsafe_code)]

//! Five-axis negative capability lattice (`CapMask` / `CapLattice`) for Gift Core v1.0.
//!
//! Implements the Boolean lattice $\mathbb{B}^5$ over `(Copy, Send, Codec, Persisted, PureFrozen)`:
//! - Persistence Implication Law: `Persisted(T) => Codec(T) && Send(T)`.
//! - `PureFrozen(T) <=> Send(T) && !HasLinear(T) && !HasArena(T) && !HasInteriorMut(T) && !HasFinalizer(T)`.
//! - `!PureFrozen(Secret<T>)` (and `!Copy`, `!Codec`, `!Persisted` for `Secret<T>`).

use std::fmt;
use std::ops::{BitAnd, BitOr};

pub const E_CAP_NOT_PERSISTED: &str = "E-CAP-NOT-PERSISTED";
pub const E_CAP_NOT_SEND: &str = "E-CAP-NOT-SEND";
pub const E_CAP_NO_CODEC: &str = "E-CAP-NO-CODEC";
pub const E_MEM_PUREFROZEN_VIOLATION: &str = "E-MEM-PUREFROZEN-VIOLATION";
pub const E_SEC_FORBIDDEN_IMPL: &str = "E-SEC-FORBIDDEN-IMPL";
pub const E_CAP_PERSISTED_INVARIANT: &str = "E-CAP-PERSISTED-INVARIANT";
pub const E_CAP_NOT_COPY: &str = "E-CAP-NOT-COPY";

/// Individual axis of the 5-axis Gift capability lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CapAxis {
    Copy = 1 << 0,
    Send = 1 << 1,
    Codec = 1 << 2,
    Persisted = 1 << 3,
    PureFrozen = 1 << 4,
}

impl CapAxis {
    pub const ALL: [Self; 5] = [
        Self::Copy,
        Self::Send,
        Self::Codec,
        Self::Persisted,
        Self::PureFrozen,
    ];

    #[must_use]
    pub const fn bit(self) -> u8 {
        self as u8
    }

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CapMask(u8);

const SECRET_FORBIDDEN_BITS: u8 = CapAxis::Copy.bit()
    | CapAxis::Codec.bit()
    | CapAxis::Persisted.bit()
    | CapAxis::PureFrozen.bit();

impl CapMask {
    pub const EMPTY: Self = Self(0);
    pub const BOT: Self = Self::EMPTY;
    pub const COPY: Self = Self(CapAxis::Copy.bit());
    pub const SEND: Self = Self(CapAxis::Send.bit());
    pub const CODEC: Self = Self(CapAxis::Codec.bit());
    pub const PERSISTED: Self = Self(CapAxis::Persisted.bit());
    pub const PURE_FROZEN: Self = Self(CapAxis::PureFrozen.bit());
    pub const ALL: Self = Self(0b0001_1111);
    pub const TOP: Self = Self::ALL;

    #[must_use]
    pub const fn from_bits_truncate(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    #[must_use]
    pub const fn from_axes(
        copy: bool,
        send: bool,
        codec: bool,
        persisted: bool,
        pure_frozen: bool,
    ) -> Self {
        Self(
            (copy as u8)
                | ((send as u8) << 1)
                | ((codec as u8) << 2)
                | ((persisted as u8) << 3)
                | ((pure_frozen as u8) << 4),
        )
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
    #[must_use]
    pub const fn has(self, axis: CapAxis) -> bool {
        (self.0 & axis.bit()) != 0
    }
    #[must_use]
    pub const fn is_copy(self) -> bool {
        self.has(CapAxis::Copy)
    }
    #[must_use]
    pub const fn is_send(self) -> bool {
        self.has(CapAxis::Send)
    }
    #[must_use]
    pub const fn is_codec(self) -> bool {
        self.has(CapAxis::Codec)
    }
    #[must_use]
    pub const fn is_persisted(self) -> bool {
        self.has(CapAxis::Persisted)
    }
    #[must_use]
    pub const fn is_pure_frozen(self) -> bool {
        self.has(CapAxis::PureFrozen)
    }
    #[must_use]
    pub const fn with(self, axis: CapAxis) -> Self {
        Self(self.0 | axis.bit())
    }
    #[must_use]
    pub const fn without(self, axis: CapAxis) -> Self {
        Self(self.0 & !axis.bit())
    }
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    #[must_use]
    pub const fn le(self, other: Self) -> bool {
        (self.0 & other.0) == self.0
    }
    #[must_use]
    pub const fn satisfies(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }
    #[must_use]
    pub const fn missing(self, required: Self) -> Self {
        Self(required.0 & !self.0)
    }

    #[must_use]
    pub const fn persisted_invariant_holds(self) -> bool {
        !self.is_persisted() || (self.is_codec() && self.is_send())
    }

    #[must_use]
    pub const fn normalize(self) -> Self {
        if self.persisted_invariant_holds() {
            self
        } else {
            self.without(CapAxis::Persisted)
        }
    }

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
        f.write_str("{")?;
        let mut first = true;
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
    pub has_linear: bool,
    pub has_arena: bool,
    pub has_interior_mut: bool,
    pub has_finalizer: bool,
    pub is_secret: bool,
    pub is_ptr_int: bool,
    pub is_frozen_view: bool,
    pub non_copy: bool,
}

/// Classification of a capability lattice violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapViolationKind {
    MissingCapability {
        required: CapMask,
        actual: CapMask,
        missing: CapMask,
    },
    PersistedInvariantViolation {
        actual: CapMask,
    },
    SecretForbiddenCapability {
        forbidden: CapMask,
    },
}

/// Structured diagnostic violation emitted by `CapLattice` checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapViolation {
    pub code: &'static str,
    pub subject: String,
    pub message: String,
    pub kind: CapViolationKind,
}

impl fmt::Display for CapViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}: {}", self.code, self.subject, self.message)
    }
}

fn violation(
    code: &'static str,
    subject: &str,
    message: String,
    kind: CapViolationKind,
) -> CapViolation {
    CapViolation {
        code,
        subject: subject.to_owned(),
        message,
        kind,
    }
}

/// Five-axis capability lattice operations, compound derivation, and gate diagnostics.
#[derive(Debug, Clone, Copy, Default)]
pub struct CapLattice;

impl CapLattice {
    #[must_use]
    pub const fn meet(a: CapMask, b: CapMask) -> CapMask {
        a.meet(b)
    }
    #[must_use]
    pub const fn join(a: CapMask, b: CapMask) -> CapMask {
        a.join(b)
    }
    #[must_use]
    pub const fn satisfies(actual: CapMask, required: CapMask) -> bool {
        actual.satisfies(required)
    }

    pub fn validate_mask(subject: &str, mask: CapMask) -> Result<CapMask, CapViolation> {
        if mask.persisted_invariant_holds() {
            Ok(mask)
        } else {
            Err(violation(
                E_CAP_PERSISTED_INVARIANT,
                subject,
                format!("capability mask {mask} violates Persisted => Codec && Send invariant"),
                CapViolationKind::PersistedInvariantViolation { actual: mask },
            ))
        }
    }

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
        Err(violation(
            code,
            subject,
            format!(
                "type `{subject}` has capabilities {actual}, missing required {missing} (required {required})"
            ),
            CapViolationKind::MissingCapability {
                required,
                actual,
                missing,
            },
        ))
    }

    pub fn check_secret_bound(subject: &str, required: CapMask) -> Result<(), CapViolation> {
        let forbidden = required.meet(CapMask(SECRET_FORBIDDEN_BITS));
        if forbidden.bits() == 0 {
            Ok(())
        } else {
            Err(violation(
                E_SEC_FORBIDDEN_IMPL,
                subject,
                format!("`Secret<T>` cannot satisfy forbidden capabilities {forbidden}"),
                CapViolationKind::SecretForbiddenCapability { forbidden },
            ))
        }
    }

    #[must_use]
    pub fn derive_struct_caps(
        fields: &[CapMask],
        generic_params: &[CapMask],
        modifiers: TypeModifiers,
    ) -> CapMask {
        derive_struct_caps(fields, generic_params, modifiers)
    }

    #[must_use]
    pub fn derive_enum_caps(
        variants: &[&[CapMask]],
        generic_params: &[CapMask],
        modifiers: TypeModifiers,
    ) -> CapMask {
        derive_enum_caps(variants, generic_params, modifiers)
    }

    #[must_use]
    pub fn derive_fn_caps(
        captures: &[CapMask],
        is_capturing_closure: bool,
        touches_secret: bool,
    ) -> CapMask {
        derive_fn_caps(captures, is_capturing_closure, touches_secret)
    }
}

/// Applies structural negative modifiers to an accumulated capability mask and enforces `Persisted => Codec && Send`.
#[must_use]
pub const fn apply_modifiers(mask: CapMask, m: TypeModifiers) -> CapMask {
    let mut strip = 0u8;
    if m.non_copy {
        strip |= CapAxis::Copy.bit();
    }
    if m.has_linear || m.is_secret {
        strip |= SECRET_FORBIDDEN_BITS;
    }
    if m.has_arena {
        strip |= CapAxis::Send.bit()
            | CapAxis::Codec.bit()
            | CapAxis::Persisted.bit()
            | CapAxis::PureFrozen.bit();
    }
    if m.has_interior_mut {
        strip |= CapAxis::Persisted.bit() | CapAxis::PureFrozen.bit();
    }
    if m.has_finalizer {
        strip |= CapAxis::Copy.bit() | CapAxis::PureFrozen.bit();
    }
    if m.is_ptr_int || m.is_frozen_view {
        strip |= CapAxis::Codec.bit() | CapAxis::Persisted.bit();
    }
    CapMask(mask.0 & !strip).normalize()
}

fn meet_normalized(init: CapMask, masks: impl IntoIterator<Item = CapMask>) -> CapMask {
    masks
        .into_iter()
        .fold(init, |acc, m| acc.meet(m.normalize()))
}

#[must_use]
pub fn derive_struct_caps(
    fields: &[CapMask],
    generic_params: &[CapMask],
    modifiers: TypeModifiers,
) -> CapMask {
    apply_modifiers(
        meet_normalized(CapMask::ALL, fields.iter().chain(generic_params).copied()),
        modifiers,
    )
}

#[must_use]
pub fn derive_enum_caps(
    variants: &[&[CapMask]],
    generic_params: &[CapMask],
    modifiers: TypeModifiers,
) -> CapMask {
    let all = variants
        .iter()
        .flat_map(|v| v.iter())
        .chain(generic_params)
        .copied();
    apply_modifiers(meet_normalized(CapMask::ALL, all), modifiers)
}

#[must_use]
pub fn derive_fn_caps(
    captures: &[CapMask],
    is_capturing_closure: bool,
    touches_secret: bool,
) -> CapMask {
    let fn_ceiling = CapMask::COPY | CapMask::SEND | CapMask::PURE_FROZEN;
    let mut acc = if is_capturing_closure || !captures.is_empty() {
        meet_normalized(fn_ceiling, captures.iter().copied())
    } else {
        fn_ceiling
    };
    if touches_secret {
        acc = acc.without(CapAxis::PureFrozen);
    }
    acc.normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lattice_laws_exhaustive_b5() {
        let masks: Vec<CapMask> = (0u8..=31).map(CapMask::from_bits_truncate).collect();
        for &a in &masks {
            assert_eq!(CapLattice::meet(a, a), a);
            assert_eq!(CapLattice::join(a, a), a);
            assert_eq!(CapLattice::meet(a, CapMask::TOP), a);
            assert_eq!(CapLattice::meet(a, CapMask::BOT), CapMask::BOT);
            assert_eq!(CapLattice::join(a, CapMask::BOT), a);
            assert_eq!(CapLattice::join(a, CapMask::TOP), CapMask::TOP);

            for &b in &masks {
                assert_eq!(CapLattice::meet(a, b), CapLattice::meet(b, a));
                assert_eq!(CapLattice::join(a, b), CapLattice::join(b, a));
                assert_eq!(CapLattice::meet(a, CapLattice::join(a, b)), a);
                assert_eq!(CapLattice::join(a, CapLattice::meet(a, b)), a);
                assert_eq!(CapLattice::satisfies(a, b), CapLattice::meet(a, b) == b);

                for &c in &masks {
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
        assert_eq!(
            CapLattice::validate_mask("LocalHandle", bad_no_send)
                .unwrap_err()
                .code,
            E_CAP_PERSISTED_INVARIANT
        );
        assert!(!bad_no_send.normalize().is_persisted());
        assert!(bad_no_send.normalize().persisted_invariant_holds());

        let bad_no_codec = CapMask::COPY | CapMask::SEND | CapMask::PERSISTED;
        assert!(!bad_no_codec.persisted_invariant_holds());
        assert!(!bad_no_codec.normalize().is_persisted());

        let good = CapMask::SEND | CapMask::CODEC | CapMask::PERSISTED;
        assert!(good.persisted_invariant_holds());
        assert_eq!(CapLattice::validate_mask("Snapshot", good), Ok(good));

        for (name, actual, req, expected) in [
            (
                "PtrInt",
                CapMask::COPY | CapMask::SEND,
                CapMask::PERSISTED,
                E_CAP_NOT_PERSISTED,
            ),
            ("ArenaRef", CapMask::COPY, CapMask::SEND, E_CAP_NOT_SEND),
            (
                "PtrInt",
                CapMask::COPY | CapMask::SEND,
                CapMask::CODEC,
                E_CAP_NO_CODEC,
            ),
            (
                "MutexInt",
                CapMask::SEND | CapMask::CODEC,
                CapMask::PURE_FROZEN,
                E_MEM_PUREFROZEN_VIOLATION,
            ),
        ] {
            assert_eq!(
                CapLattice::check_satisfies(name, actual, req)
                    .unwrap_err()
                    .code,
                expected
            );
        }
    }

    #[test]
    fn pure_frozen_propagation_across_generic_params() {
        let t_pure = CapMask::ALL;
        let u_interior_mut = derive_struct_caps(
            &[CapMask::ALL],
            &[],
            TypeModifiers {
                has_interior_mut: true,
                ..TypeModifiers::default()
            },
        );
        assert!(
            u_interior_mut.is_send()
                && !u_interior_mut.is_pure_frozen()
                && !u_interior_mut.is_persisted()
        );

        let boxed_pure = derive_struct_caps(&[], &[t_pure], TypeModifiers::default());
        assert!(boxed_pure.is_pure_frozen() && boxed_pure.is_persisted());

        let boxed_mut = derive_struct_caps(&[], &[u_interior_mut], TypeModifiers::default());
        assert!(!boxed_mut.is_pure_frozen() && !boxed_mut.is_persisted() && boxed_mut.is_send());

        let secret_e = derive_struct_caps(
            &[CapMask::ALL],
            &[],
            TypeModifiers {
                is_secret: true,
                ..TypeModifiers::default()
            },
        );
        assert!(
            secret_e.is_send()
                && !secret_e.is_pure_frozen()
                && !secret_e.is_codec()
                && !secret_e.is_persisted()
                && !secret_e.is_copy()
        );

        let result_with_secret = derive_enum_caps(
            &[&[t_pure], &[secret_e]],
            &[t_pure, secret_e],
            TypeModifiers::default(),
        );
        assert!(
            !result_with_secret.is_pure_frozen()
                && !result_with_secret.is_persisted()
                && result_with_secret.is_send()
        );

        assert_eq!(
            CapLattice::check_secret_bound("Secret<ApiKey>", CapMask::PURE_FROZEN)
                .unwrap_err()
                .code,
            E_SEC_FORBIDDEN_IMPL
        );
        assert!(CapLattice::check_secret_bound("Secret<ApiKey>", CapMask::SEND).is_ok());
    }

    #[test]
    fn derive_fn_caps_closures_and_secret_taint() {
        let pure_fn = derive_fn_caps(&[], false, false);
        assert!(
            pure_fn.is_copy()
                && pure_fn.is_send()
                && pure_fn.is_pure_frozen()
                && !pure_fn.is_codec()
                && !pure_fn.is_persisted()
        );

        let secret_fn = derive_fn_caps(&[], false, true);
        assert!(!secret_fn.is_pure_frozen() && secret_fn.is_send());

        let local_arena = derive_struct_caps(
            &[],
            &[],
            TypeModifiers {
                has_arena: true,
                ..TypeModifiers::default()
            },
        );
        let closure_with_arena = derive_fn_caps(&[CapMask::ALL, local_arena], true, false);
        assert!(!closure_with_arena.is_send() && !closure_with_arena.is_pure_frozen());
    }
}
