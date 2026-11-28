// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Damas-Milner / Robinson First-Order Type Unifier with Occurs Check & Idempotent MGU.
//!
//! 1:1 Rust realization of Lean 4 formal proof `Gift32_BidirectionalUnificationMgu.lean`:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` substitutions (zero `HashMap`/`HashSet`, zero floats)
//!
//!   Soundness (`apply_subst(u, t1) == apply_subst(u, t2)`)
//!
//!   Strict idempotency (`dom(u) ∩ FV(rng(u)) = ∅`, so `apply_subst(u, apply_subst(u, t)) == apply_subst(u, t)`)
//!
//!   Occurs-check acyclicity guard rejecting infinite cyclic types (`E-TYP-INFINITE-TYPE`)
//!
//!   Structural mismatch rejection (`E-TYP-MISMATCH`)

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Diagnostic code for occurs-check failure (infinite cyclic type).
pub const ERR_INFINITE_TYPE: &str = "E-TYP-INFINITE-TYPE";

/// Diagnostic code for concrete/structural type mismatch.
pub const ERR_TYPE_MISMATCH: &str = "E-TYP-MISMATCH";

// ============================================================================
// Section 1: First-Order Types & Occurs Check (Gift32 Section 1)
// ============================================================================

/// First-order monomorphic unification type (`UTy` in `Gift32_BidirectionalUnificationMgu.lean`,
/// extended with nominal `Named(String)` types for Gift v1 frontend checking).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UTy {
    Var(u32),
    Int,
    Bool,
    Named(String),
    Fn(Box<UTy>, Box<UTy>),
}

impl UTy {
    /// Construct a function arrow type `param -> ret`.
    pub fn arrow(param: UTy, ret: UTy) -> Self {
        Self::Fn(Box::new(param), Box::new(ret))
    }

    /// Construct a nominal named type.
    pub fn named(name: impl Into<String>) -> Self {
        Self::Named(name.into())
    }

    /// Structural size of a type (strictly positive; mirrors `UTy.size` in Lean 4).
    pub fn size(&self) -> usize {
        match self {
            Self::Var(_) | Self::Int | Self::Bool | Self::Named(_) => 1,
            Self::Fn(a, b) => 1 + a.size() + b.size(),
        }
    }
}

impl fmt::Display for UTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Var(id) => write!(f, "?t{id}"),
            Self::Int => write!(f, "Int"),
            Self::Bool => write!(f, "Bool"),
            Self::Named(name) => write!(f, "{name}"),
            Self::Fn(a, b) => match a.as_ref() {
                Self::Fn(_, _) => write!(f, "({a}) -> {b}"),
                _ => write!(f, "{a} -> {b}"),
            },
        }
    }
}

/// Decidable occurs-check predicate: returns `true` iff type variable `var` occurs in `ty`.
///
/// Mirrors `Gift32.occurs`.
pub fn occurs_in(var: u32, ty: &UTy) -> bool {
    match ty {
        UTy::Var(y) => var == *y,
        UTy::Int | UTy::Bool | UTy::Named(_) => false,
        UTy::Fn(a, b) => occurs_in(var, a) || occurs_in(var, b),
    }
}

// ============================================================================
// Section 2: Substitutions & Algebraic Laws (Gift32 Section 2)
// ============================================================================

/// Deterministic finite substitution mapping type variable IDs to `UTy`.
///
/// Any variable not present in the map is mapped to itself (`UTy::Var(x)`),
/// matching `idSubst` in `Gift32_BidirectionalUnificationMgu.lean`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Subst(pub BTreeMap<u32, UTy>);

impl Subst {
    /// Empty (identity) substitution.
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Singleton substitution `[var ↦ ty]`.
    pub fn singleton(var: u32, ty: UTy) -> Self {
        let mut map = BTreeMap::new();
        if ty != UTy::Var(var) {
            map.insert(var, ty);
        }
        Self(map)
    }

    /// Look up the binding for a type variable.
    pub fn get(&self, var: u32) -> Option<&UTy> {
        self.0.get(&var)
    }

    /// Number of non-trivial variable bindings.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` if this is the identity substitution.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns `true` iff `dom(self) ∩ FV(rng(self)) = ∅` (strict idempotency invariant).
    pub fn is_idempotent(&self) -> bool {
        self.0
            .keys()
            .all(|&var| self.0.values().all(|rhs| !occurs_in(var, rhs)))
    }

    /// Composition of substitutions: `(compose(s2, s1))(x) = apply_subst(s2, s1(x))`.
    ///
    /// Mirrors `Gift32.compSubst`.
    pub fn compose(s2: &Subst, s1: &Subst) -> Self {
        let mut out = BTreeMap::new();
        for (&var, ty) in &s1.0 {
            let mapped = apply_subst(s2, ty);
            if mapped != UTy::Var(var) {
                out.insert(var, mapped);
            }
        }
        for (&var, ty) in &s2.0 {
            if !s1.0.contains_key(&var) && *ty != UTy::Var(var) {
                out.insert(var, ty.clone());
            }
        }
        Self(out)
    }
}

/// Homomorphic application of substitution `subst` to type `ty`.
///
/// Mirrors `Gift32.applySubst`.
pub fn apply_subst(subst: &Subst, ty: &UTy) -> UTy {
    match ty {
        UTy::Var(x) => subst.0.get(x).cloned().unwrap_or(UTy::Var(*x)),
        UTy::Int => UTy::Int,
        UTy::Bool => UTy::Bool,
        UTy::Named(name) => UTy::Named(name.clone()),
        UTy::Fn(a, b) => UTy::Fn(
            Box::new(apply_subst(subst, a)),
            Box::new(apply_subst(subst, b)),
        ),
    }
}

// ============================================================================
// Section 3: Unification Diagnostics
// ============================================================================

/// Structured unification diagnostic with deterministic Gift error code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifyDiag {
    pub code: String,
    pub message: String,
    pub lhs: UTy,
    pub rhs: UTy,
}

impl UnifyDiag {
    pub fn infinite_type(lhs: UTy, rhs: UTy) -> Self {
        let message = format!("infinite cyclic type: cannot unify `{lhs}` with `{rhs}`");
        Self {
            code: ERR_INFINITE_TYPE.to_string(),
            message,
            lhs,
            rhs,
        }
    }

    pub fn mismatch(lhs: UTy, rhs: UTy) -> Self {
        let message = format!("type mismatch: cannot unify `{lhs}` with `{rhs}`");
        Self {
            code: ERR_TYPE_MISMATCH.to_string(),
            message,
            lhs,
            rhs,
        }
    }
}

impl fmt::Display for UnifyDiag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for UnifyDiag {}

// ============================================================================
// Section 4: Robinson Unification with Occurs Check & Idempotent MGU
// ============================================================================

/// Bind `var ↦ ty` into `subst` after enforcing the occurs check, composing
/// `singleSubst var ty` on the left of `subst` so `subst` remains strictly idempotent.
fn bind_var(var: u32, ty: UTy, subst: &mut Subst) -> Result<(), UnifyDiag> {
    if ty == UTy::Var(var) {
        return Ok(());
    }
    if occurs_in(var, &ty) {
        return Err(UnifyDiag::infinite_type(UTy::Var(var), ty));
    }

    let delta = Subst::singleton(var, ty.clone());
    let mut updated = BTreeMap::new();
    for (&k, v) in &subst.0 {
        let mapped = apply_subst(&delta, v);
        if mapped != UTy::Var(k) {
            updated.insert(k, mapped);
        }
    }
    updated.insert(var, ty);
    subst.0 = updated;
    Ok(())
}

fn unify_in_place(t1: &UTy, t2: &UTy, subst: &mut Subst) -> Result<(), UnifyDiag> {
    let lhs = apply_subst(subst, t1);
    let rhs = apply_subst(subst, t2);

    match (lhs, rhs) {
        (UTy::Int, UTy::Int) | (UTy::Bool, UTy::Bool) => Ok(()),
        (UTy::Named(a), UTy::Named(b)) if a == b => Ok(()),
        (UTy::Var(x), UTy::Var(y)) if x == y => Ok(()),
        (UTy::Var(x), rhs) => bind_var(x, rhs, subst),
        (lhs, UTy::Var(x)) => bind_var(x, lhs, subst),
        (UTy::Fn(a1, b1), UTy::Fn(a2, b2)) => {
            unify_in_place(&a1, &a2, subst)?;
            unify_in_place(&b1, &b2, subst)
        }
        (lhs, rhs) => Err(UnifyDiag::mismatch(lhs, rhs)),
    }
}

/// Robinson / Damas-Milner first-order unification with occurs check.
///
/// Updates `subst` atomically to the idempotent Most-General Unifier (MGU) extending `subst`
/// such that `apply_subst(subst, t1) == apply_subst(subst, t2)`.
/// On error (`E-TYP-INFINITE-TYPE` or `E-TYP-MISMATCH`), `subst` is left unmodified.
///
/// Mirrors `Gift32.unify`, `Gift32.unify_sound`, and `Gift32.unify_mgu`.
pub fn unify(t1: &UTy, t2: &UTy, subst: &mut Subst) -> Result<(), UnifyDiag> {
    let mut next = subst.clone();
    unify_in_place(t1, t2, &mut next)?;
    *subst = next;
    Ok(())
}

/// Constraint-list unification solver: sequentially unifies each `(t1, t2)` pair and
/// returns the idempotent MGU for the entire constraint system.
///
/// Mirrors `Gift32.unifyConstraints`, `Gift32.unifyConstraints_sound`, and `Gift32.unifyConstraints_mgu`.
pub fn unify_constraints(constraints: &[(UTy, UTy)]) -> Result<Subst, UnifyDiag> {
    let mut subst = Subst::new();
    for (t1, t2) in constraints {
        unify_in_place(t1, t2, &mut subst)?;
    }
    Ok(subst)
}

// ============================================================================
// Unit Tests (1:1 with Gift32_BidirectionalUnificationMgu.lean)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lean_example_1_arrow_mgu() {
        // Unifying (α0 -> Int) with (Bool -> α1) yields α0 ↦ Bool, α1 ↦ Int.
        let t1 = UTy::arrow(UTy::Var(0), UTy::Int);
        let t2 = UTy::arrow(UTy::Bool, UTy::Var(1));
        let mut subst = Subst::new();

        unify(&t1, &t2, &mut subst).expect("unification should succeed");

        assert_eq!(subst.get(0), Some(&UTy::Bool));
        assert_eq!(subst.get(1), Some(&UTy::Int));
        assert_eq!(apply_subst(&subst, &t1), apply_subst(&subst, &t2));
        assert!(subst.is_idempotent());
        assert_eq!(
            apply_subst(&subst, &apply_subst(&subst, &t1)),
            apply_subst(&subst, &t1)
        );
    }

    #[test]
    fn lean_example_2_occurs_check_rejects_infinite_type() {
        // Var(0) unified with Fn(Var(0), Int) -> E-TYP-INFINITE-TYPE.
        let t1 = UTy::Var(0);
        let t2 = UTy::arrow(UTy::Var(0), UTy::Int);
        let mut subst = Subst::new();

        let err = unify(&t1, &t2, &mut subst).expect_err("cyclic type must fail");
        assert_eq!(err.code, ERR_INFINITE_TYPE);
        assert!(subst.is_empty());

        // Symmetric direction: Fn(Var(0), Int) unified with Var(0).
        let err_sym = unify(&t2, &t1, &mut subst).expect_err("symmetric cyclic type must fail");
        assert_eq!(err_sym.code, ERR_INFINITE_TYPE);
        assert!(subst.is_empty());
    }

    #[test]
    fn lean_example_3_rejects_mismatched_concrete_types() {
        let mut subst = Subst::new();

        let err = unify(&UTy::Int, &UTy::Bool, &mut subst).expect_err("Int vs Bool must fail");
        assert_eq!(err.code, ERR_TYPE_MISMATCH);
        assert!(subst.is_empty());

        let err_named = unify(&UTy::named("Order"), &UTy::named("Ledger"), &mut subst)
            .expect_err("distinct Named types must fail");
        assert_eq!(err_named.code, ERR_TYPE_MISMATCH);

        let err_arrow = unify(&UTy::Int, &UTy::arrow(UTy::Int, UTy::Int), &mut subst)
            .expect_err("Int vs Fn must fail");
        assert_eq!(err_arrow.code, ERR_TYPE_MISMATCH);
    }

    #[test]
    fn named_types_unify_and_bind() {
        let t1 = UTy::arrow(UTy::Var(0), UTy::named("Account"));
        let t2 = UTy::arrow(UTy::named("Ledger"), UTy::named("Account"));
        let mut subst = Subst::new();

        unify(&t1, &t2, &mut subst).expect("matching Named types should unify");
        assert_eq!(subst.get(0), Some(&UTy::named("Ledger")));
        assert_eq!(apply_subst(&subst, &t1), apply_subst(&subst, &t2));
        assert!(subst.is_idempotent());
    }

    #[test]
    fn transitive_chain_produces_idempotent_mgu() {
        let constraints = vec![
            (UTy::Var(0), UTy::Var(1)),
            (UTy::Var(1), UTy::Var(2)),
            (UTy::Var(2), UTy::Int),
        ];
        let subst = unify_constraints(&constraints).expect("chain should unify");

        assert!(subst.is_idempotent());
        assert_eq!(subst.get(0), Some(&UTy::Int));
        assert_eq!(subst.get(1), Some(&UTy::Int));
        assert_eq!(subst.get(2), Some(&UTy::Int));
        for (a, b) in &constraints {
            assert_eq!(apply_subst(&subst, a), apply_subst(&subst, b));
        }
    }

    #[test]
    fn indirect_cycle_rejected_and_subst_is_atomic_on_error() {
        let mut subst = Subst::new();
        unify(&UTy::Var(0), &UTy::arrow(UTy::Var(1), UTy::Int), &mut subst)
            .expect("first constraint is acyclic");
        let snapshot = subst.clone();

        // Closing the cycle: Var(1) = Var(0) -> Bool introduces Var(1) -> Fn(Var(1), Int) -> Bool.
        let err = unify(
            &UTy::Var(1),
            &UTy::arrow(UTy::Var(0), UTy::Bool),
            &mut subst,
        )
        .expect_err("indirect cycle must be rejected");
        assert_eq!(err.code, ERR_INFINITE_TYPE);
        assert_eq!(subst, snapshot, "subst must remain unmodified on failure");
    }

    #[test]
    fn higher_order_fn_unification_is_sound_and_idempotent() {
        let t1 = UTy::arrow(UTy::arrow(UTy::Var(0), UTy::Var(1)), UTy::Var(0));
        let t2 = UTy::arrow(UTy::arrow(UTy::Int, UTy::Bool), UTy::Var(2));
        let mut subst = Subst::new();

        unify(&t1, &t2, &mut subst).expect("higher-order unification should succeed");
        assert!(subst.is_idempotent());
        assert_eq!(apply_subst(&subst, &t1), apply_subst(&subst, &t2));
        assert_eq!(
            apply_subst(&subst, &t1),
            UTy::arrow(UTy::arrow(UTy::Int, UTy::Bool), UTy::Int)
        );
    }

    #[test]
    fn subst_composition_law() {
        let s1 = Subst::singleton(0, UTy::arrow(UTy::Var(1), UTy::Int));
        let s2 = Subst::singleton(1, UTy::Bool);
        let composed = Subst::compose(&s2, &s1);

        let ty = UTy::arrow(UTy::Var(0), UTy::Var(1));
        assert_eq!(
            apply_subst(&composed, &ty),
            apply_subst(&s2, &apply_subst(&s1, &ty))
        );
    }
}
