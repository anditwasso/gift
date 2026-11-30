#![forbid(unsafe_code)]

//! Unified $\mathbf{JPI}_5$ bidirectional Hindley-Milner + refinement + capability
//! inference solver (`Jpi5Solver`) for Gift Core v1.0.
//!
//! Implements:
//! - Rank-1 Hindley-Milner unification with occurs check, generalization, and instantiation.
//! - Bidirectional `infer` / `check` over core expressions with `Secret<T>` non-leakage.
//! - Five-axis capability inference (`CapMask`) integrated with unification bounds.
//! - `when` refinement predicate attachment and interval consistency checking.
//! - Polymorphic recursion depth guard (`E-TYP-POLY-RECURSION`).
//! - Deterministic `MonoKey × ShapeKey` canonicalization using `gift_ir::hash::Sha256`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::hash::Sha256;

use crate::lattice::{
    CapLattice, CapMask, CapViolation, E_SEC_FORBIDDEN_IMPL, TypeModifiers, derive_struct_caps,
};

/// Diagnostic code: polymorphic recursion exceeded depth/growth guard.
pub const E_TYP_POLY_RECURSION: &str = "E-TYP-POLY-RECURSION";

/// Diagnostic code: type inference could not determine a principal type.
pub const E_TYP_AMBIGUOUS: &str = "E-TYP-AMBIGUOUS";

/// Diagnostic code: `Secret<T>::expose_scoped` attempted a CPS/persisted effect or leaked secret.
pub const E_SEC_EXPOSE_CPS: &str = "E-SEC-EXPOSE-CPS";

/// Default maximum polymorphic recursion depth before rejecting with `E-TYP-POLY-RECURSION`.
pub const DEFAULT_MAX_POLY_REC_DEPTH: usize = 16;

/// Core type representation for the $\mathbf{JPI}_5$ solver.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ty {
    /// Unit type `()`.
    Unit,
    /// Boolean type `Bool`.
    Bool,
    /// Signed 64-bit integer `I64`.
    I64,
    /// Unsigned 64-bit integer `U64`.
    U64,
    /// IEEE 754-2019 64-bit float `F64`.
    F64,
    /// Fixed-point decimal `Decimal<scale>`.
    Decimal(u8),
    /// Immutable UTF-8 string `Str`.
    Str,
    /// Constant-time secret wrapper `Secret<T>`.
    Secret(Box<Ty>),
    /// Unification type variable `?v`.
    Var(u32),
    /// Nominal type constructor with generic arguments `Name<T0, T1, ...>`.
    Named(String, Vec<Ty>),
    /// Function type `(P0, P1, ...) -> Ret by Eff0, Eff1, ...`.
    Fn(Vec<Ty>, Box<Ty>, Vec<String>),
    /// Tuple type `(T0, T1, ...)`.
    Tuple(Vec<Ty>),
    /// Bottom / uninhabited type `!`.
    Never,
}

impl Ty {
    /// Collects all type variable IDs appearing in `self`.
    #[must_use]
    pub fn free_vars(&self) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        self.collect_vars(&mut out);
        out
    }

    fn collect_vars(&self, out: &mut BTreeSet<u32>) {
        match self {
            Self::Unit
            | Self::Bool
            | Self::I64
            | Self::U64
            | Self::F64
            | Self::Decimal(_)
            | Self::Str
            | Self::Never => {}
            Self::Var(v) => {
                out.insert(*v);
            }
            Self::Secret(inner) => inner.collect_vars(out),
            Self::Named(_, args) | Self::Tuple(args) => {
                for a in args {
                    a.collect_vars(out);
                }
            }
            Self::Fn(params, ret, _) => {
                for p in params {
                    p.collect_vars(out);
                }
                ret.collect_vars(out);
            }
        }
    }

    /// Returns `true` if `Secret<_>` occurs anywhere inside `self`.
    #[must_use]
    pub fn contains_secret(&self) -> bool {
        match self {
            Self::Secret(_) => true,
            Self::Unit
            | Self::Bool
            | Self::I64
            | Self::U64
            | Self::F64
            | Self::Decimal(_)
            | Self::Str
            | Self::Var(_)
            | Self::Never => false,
            Self::Named(_, args) | Self::Tuple(args) => args.iter().any(Self::contains_secret),
            Self::Fn(params, ret, _) => {
                params.iter().any(Self::contains_secret) || ret.contains_secret()
            }
        }
    }

    /// Structural nesting depth used by the polymorphic recursion growth guard.
    #[must_use]
    pub fn structural_depth(&self) -> usize {
        match self {
            Self::Unit
            | Self::Bool
            | Self::I64
            | Self::U64
            | Self::F64
            | Self::Decimal(_)
            | Self::Str
            | Self::Var(_)
            | Self::Never => 1,
            Self::Secret(inner) => 1 + inner.structural_depth(),
            Self::Named(_, args) | Self::Tuple(args) => {
                1 + args.iter().map(Self::structural_depth).max().unwrap_or(0)
            }
            Self::Fn(params, ret, _) => {
                let max_p = params.iter().map(Self::structural_depth).max().unwrap_or(0);
                1 + max_p.max(ret.structural_depth())
            }
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unit => f.write_str("()"),
            Self::Bool => f.write_str("Bool"),
            Self::I64 => f.write_str("I64"),
            Self::U64 => f.write_str("U64"),
            Self::F64 => f.write_str("F64"),
            Self::Decimal(s) => write!(f, "Decimal<{s}>"),
            Self::Str => f.write_str("Str"),
            Self::Secret(inner) => write!(f, "Secret<{inner}>"),
            Self::Var(v) => write!(f, "?{v}"),
            Self::Named(name, args) => {
                f.write_str(name)?;
                if !args.is_empty() {
                    f.write_str("<")?;
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            f.write_str(", ")?;
                        }
                        write!(f, "{a}")?;
                    }
                    f.write_str(">")?;
                }
                Ok(())
            }
            Self::Fn(params, ret, effs) => {
                f.write_str("(")?;
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{p}")?;
                }
                write!(f, ") -> {ret}")?;
                if !effs.is_empty() {
                    f.write_str(" by ")?;
                    for (i, e) in effs.iter().enumerate() {
                        if i > 0 {
                            f.write_str(", ")?;
                        }
                        f.write_str(e)?;
                    }
                }
                Ok(())
            }
            Self::Tuple(elems) => {
                f.write_str("(")?;
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{e}")?;
                }
                f.write_str(")")
            }
            Self::Never => f.write_str("!"),
        }
    }
}

/// Relational operator for `when` refinement predicates (`QF_IDL` / Octagon slice).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefinementOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl fmt::Display for RefinementOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        };
        f.write_str(s)
    }
}

/// Right-hand-side term in a `when` refinement predicate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RefinementTerm {
    /// Integer constant.
    IntConst(i64),
    /// Named variable reference.
    Var(String),
    /// Slice/array length `len(x)`.
    Len(String),
    /// Affine offset `term + delta`.
    Add(Box<RefinementTerm>, i64),
}

impl fmt::Display for RefinementTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IntConst(c) => write!(f, "{c}"),
            Self::Var(v) => f.write_str(v),
            Self::Len(v) => write!(f, "len({v})"),
            Self::Add(base, delta) => {
                if *delta >= 0 {
                    write!(f, "{base} + {delta}")
                } else {
                    write!(f, "{base} - {}", delta.unsigned_abs())
                }
            }
        }
    }
}

/// A `when` refinement predicate attached to a binding or type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RefinementPred {
    pub lhs: String,
    pub op: RefinementOp,
    pub rhs: RefinementTerm,
}

impl RefinementPred {
    /// Creates a new `when` predicate `lhs <op> rhs`.
    #[must_use]
    pub fn new(lhs: impl Into<String>, op: RefinementOp, rhs: RefinementTerm) -> Self {
        Self {
            lhs: lhs.into(),
            op,
            rhs,
        }
    }
}

impl fmt::Display for RefinementPred {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.lhs, self.op, self.rhs)
    }
}

/// Rank-1 polymorphic type scheme (`forall vars. ty where caps, refinements`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheme {
    /// Universally quantified type variable IDs.
    pub quantified: Vec<u32>,
    /// Underlying monotype body.
    pub ty: Ty,
    /// Capability bounds attached to quantified type variables.
    pub required_caps: BTreeMap<u32, CapMask>,
    /// Attached `when` refinement predicates.
    pub refinements: Vec<RefinementPred>,
}

impl Scheme {
    /// Wraps a monomorphic type as a scheme with no quantified variables.
    #[must_use]
    pub fn mono(ty: Ty) -> Self {
        Self {
            quantified: Vec::new(),
            ty,
            required_caps: BTreeMap::new(),
            refinements: Vec::new(),
        }
    }
}

/// Lexical typing environment mapping variable names to Rank-1 schemes.
#[derive(Debug, Clone, Default)]
pub struct TypeEnv {
    bindings: BTreeMap<String, Scheme>,
}

impl TypeEnv {
    /// Creates an empty typing environment.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or shadows a binding in the environment.
    pub fn insert(&mut self, name: impl Into<String>, scheme: Scheme) {
        self.bindings.insert(name.into(), scheme);
    }

    /// Looks up a binding by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Scheme> {
        self.bindings.get(name)
    }

    /// Returns a cloned environment with an additional binding.
    #[must_use]
    pub fn extend(&self, name: impl Into<String>, scheme: Scheme) -> Self {
        let mut next = self.clone();
        next.insert(name, scheme);
        next
    }

    /// Collects all free (non-quantified) type variables across the environment.
    #[must_use]
    pub fn free_vars(&self) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        for scheme in self.bindings.values() {
            let mut fvs = scheme.ty.free_vars();
            for q in &scheme.quantified {
                fvs.remove(q);
            }
            out.extend(fvs);
        }
        out
    }
}

/// Core expression AST for bidirectional `Jpi5Solver::infer` / `Jpi5Solver::check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    LitUnit,
    LitBool(bool),
    LitI64(i64),
    LitU64(u64),
    /// IEEE 754 `f64` stored as `to_bits()` for deterministic `Eq`.
    LitF64(u64),
    LitDecimal { scale: u8 },
    LitStr(String),
    Var(String),
    Tuple(Vec<Expr>),
    Lam {
        params: Vec<(String, Option<Ty>)>,
        body: Box<Expr>,
        effects: Vec<String>,
    },
    App {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Let {
        name: String,
        ann: Option<Ty>,
        when_preds: Vec<RefinementPred>,
        value: Box<Expr>,
        body: Box<Expr>,
    },
    If {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Box<Expr>,
    },
    /// Wraps a value into `Secret<T>`.
    WrapSecret(Box<Expr>),
    /// Built-in Rank-2 `Secret<T>::expose_scoped(|plain| body)` (Gate 3).
    ExposeScoped {
        secret: Box<Expr>,
        param: String,
        body: Box<Expr>,
    },
    /// Explicit type annotation switching bidirectional mode to `check`.
    Ann {
        expr: Box<Expr>,
        ty: Ty,
    },
}

/// Result of bidirectional $\mathbf{JPI}_5$ inference for an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inferred {
    pub ty: Ty,
    pub caps: CapMask,
    pub effects: Vec<String>,
    pub refinements: Vec<RefinementPred>,
    pub pc_secret: bool,
}

/// Canonical monomorphization key uniquely identifying a generic specialization.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonoKey {
    pub item: String,
    pub canonical_args: Vec<String>,
    pub digest: [u8; 32],
}

/// Canonical ABI/layout erasure shape key shared across layout-isomorphic specializations.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShapeKey {
    pub shape_sig: String,
    pub digest: [u8; 32],
}

/// Combined `MonoKey × ShapeKey` canonicalization pair.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CanonicalPair {
    pub mono: MonoKey,
    pub shape: ShapeKey,
}

/// Errors produced by `Jpi5Solver`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Jpi5Error {
    UnboundVariable(String),
    TypeMismatch {
        expected: Ty,
        found: Ty,
    },
    OccursCheck {
        var: u32,
        ty: Ty,
    },
    ArityMismatch {
        expected: usize,
        found: usize,
    },
    NotCallable(Ty),
    /// Attempted to leak `Secret<T>` into a non-secret type or across `expose_scoped`.
    SecretLeak {
        context: String,
        ty: Ty,
    },
    /// Attempted to run a CPS/persisted effect inside `Secret<T>::expose_scoped`.
    SecretExposeCps {
        effect: String,
    },
    /// Capability bound violation (including `E-SEC-FORBIDDEN-IMPL`).
    CapabilityViolation(CapViolation),
    /// Polymorphic recursion depth or structural growth limit exceeded.
    PolyRecursion {
        fn_name: String,
        depth: usize,
        max_depth: usize,
    },
    /// Contradictory `when` refinement predicates on a binding.
    RefinementContradiction {
        symbol: String,
        detail: String,
    },
    /// Expected a `Secret<T>` receiver for `expose_scoped`.
    ExpectedSecret(Ty),
}

impl Jpi5Error {
    /// Returns the canonical diagnostic code for this solver error.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::PolyRecursion { .. } => E_TYP_POLY_RECURSION,
            Self::SecretExposeCps { .. } => E_SEC_EXPOSE_CPS,
            Self::SecretLeak { .. } => E_SEC_FORBIDDEN_IMPL,
            Self::CapabilityViolation(v) => v.code,
            Self::UnboundVariable(_)
            | Self::TypeMismatch { .. }
            | Self::OccursCheck { .. }
            | Self::ArityMismatch { .. }
            | Self::NotCallable(_)
            | Self::RefinementContradiction { .. }
            | Self::ExpectedSecret(_) => E_TYP_AMBIGUOUS,
        }
    }
}

impl fmt::Display for Jpi5Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnboundVariable(v) => write!(f, "unbound variable `{v}`"),
            Self::TypeMismatch { expected, found } => {
                write!(f, "type mismatch: expected `{expected}`, found `{found}`")
            }
            Self::OccursCheck { var, ty } => {
                write!(f, "occurs check failed: infinite type `?{var} = {ty}`")
            }
            Self::ArityMismatch { expected, found } => {
                write!(f, "arity mismatch: expected {expected} argument(s), found {found}")
            }
            Self::NotCallable(ty) => write!(f, "type `{ty}` is not callable"),
            Self::SecretLeak { context, ty } => {
                write!(f, "secret non-leakage violation in {context}: `{ty}`")
            }
            Self::SecretExposeCps { effect } => {
                write!(
                    f,
                    "[{E_SEC_EXPOSE_CPS}] CPS/persisted effect `{effect}` forbidden inside expose_scoped"
                )
            }
            Self::CapabilityViolation(v) => write!(f, "{v}"),
            Self::PolyRecursion {
                fn_name,
                depth,
                max_depth,
            } => write!(
                f,
                "[{E_TYP_POLY_RECURSION}] polymorphic recursion in `{fn_name}` exceeded depth {depth}/{max_depth}"
            ),
            Self::RefinementContradiction { symbol, detail } => {
                write!(f, "contradictory `when` refinement on `{symbol}`: {detail}")
            }
            Self::ExpectedSecret(ty) => {
                write!(f, "expected `Secret<T>` for `expose_scoped`, found `{ty}`")
            }
        }
    }
}

/// Unified $\mathbf{JPI}_5$ bidirectional Hindley-Milner + refinement + capability solver.
#[derive(Debug, Clone)]
pub struct Jpi5Solver {
    next_var: u32,
    subst: BTreeMap<u32, Ty>,
    var_caps: BTreeMap<u32, CapMask>,
    nominal_modifiers: BTreeMap<String, TypeModifiers>,
    refinements: BTreeMap<String, Vec<RefinementPred>>,
    poly_rec_stacks: BTreeMap<String, Vec<usize>>,
    max_poly_rec_depth: usize,
}

impl Default for Jpi5Solver {
    fn default() -> Self {
        Self::new()
    }
}

impl Jpi5Solver {
    /// Creates a new `Jpi5Solver` pre-populated with built-in Gift nominal type modifiers.
    #[must_use]
    pub fn new() -> Self {
        let mut nominal_modifiers = BTreeMap::new();
        nominal_modifiers.insert(
            "PtrInt".to_owned(),
            TypeModifiers {
                is_ptr_int: true,
                ..TypeModifiers::default()
            },
        );
        nominal_modifiers.insert(
            "FrozenView".to_owned(),
            TypeModifiers {
                is_frozen_view: true,
                ..TypeModifiers::default()
            },
        );
        nominal_modifiers.insert(
            "BufLease".to_owned(),
            TypeModifiers {
                has_linear: true,
                ..TypeModifiers::default()
            },
        );
        nominal_modifiers.insert(
            "Cell".to_owned(),
            TypeModifiers {
                has_interior_mut: true,
                non_copy: true,
                ..TypeModifiers::default()
            },
        );
        nominal_modifiers.insert(
            "Atomic".to_owned(),
            TypeModifiers {
                has_interior_mut: true,
                non_copy: true,
                ..TypeModifiers::default()
            },
        );
        nominal_modifiers.insert(
            "Mutex".to_owned(),
            TypeModifiers {
                has_interior_mut: true,
                non_copy: true,
                ..TypeModifiers::default()
            },
        );
        nominal_modifiers.insert(
            "Arena".to_owned(),
            TypeModifiers {
                has_arena: true,
                non_copy: true,
                ..TypeModifiers::default()
            },
        );

        Self {
            next_var: 0,
            subst: BTreeMap::new(),
            var_caps: BTreeMap::new(),
            nominal_modifiers,
            refinements: BTreeMap::new(),
            poly_rec_stacks: BTreeMap::new(),
            max_poly_rec_depth: DEFAULT_MAX_POLY_REC_DEPTH,
        }
    }

    /// Configures a custom maximum polymorphic recursion depth.
    #[must_use]
    pub const fn with_max_poly_rec_depth(mut self, max_depth: usize) -> Self {
        self.max_poly_rec_depth = max_depth;
        self
    }

    /// Registers capability modifiers for a user-defined nominal type.
    pub fn register_nominal_modifiers(&mut self, name: impl Into<String>, mods: TypeModifiers) {
        self.nominal_modifiers.insert(name.into(), mods);
    }

    /// Allocates a fresh unification type variable `?n`.
    pub fn fresh_var(&mut self) -> Ty {
        let id = self.next_var;
        self.next_var += 1;
        Ty::Var(id)
    }

    /// Allocates a fresh unification type variable with a required capability bound.
    pub fn fresh_var_with_caps(&mut self, required: CapMask) -> Ty {
        let id = self.next_var;
        self.next_var += 1;
        if required.bits() != 0 {
            self.var_caps.insert(id, required);
        }
        Ty::Var(id)
    }

    /// Attaches a required capability bound to type variable `var`.
    pub fn require_var_caps(&mut self, var: u32, required: CapMask) -> Result<(), Jpi5Error> {
        let resolved = self.resolve(&Ty::Var(var));
        if let Ty::Var(v) = resolved {
            let merged = self.var_caps.get(&v).copied().unwrap_or(CapMask::EMPTY).join(required);
            self.var_caps.insert(v, merged);
            Ok(())
        } else {
            self.check_type_caps(&resolved, required)
        }
    }

    /// Fully resolves a type through the current substitution map.
    #[must_use]
    pub fn resolve(&self, ty: &Ty) -> Ty {
        match ty {
            Ty::Var(v) => {
                if let Some(bound) = self.subst.get(v) {
                    self.resolve(bound)
                } else {
                    Ty::Var(*v)
                }
            }
            Ty::Secret(inner) => Ty::Secret(Box::new(self.resolve(inner))),
            Ty::Named(name, args) => {
                Ty::Named(name.clone(), args.iter().map(|a| self.resolve(a)).collect())
            }
            Ty::Fn(params, ret, effs) => Ty::Fn(
                params.iter().map(|p| self.resolve(p)).collect(),
                Box::new(self.resolve(ret)),
                effs.clone(),
            ),
            Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(|e| self.resolve(e)).collect()),
            other => other.clone(),
        }
    }

    /// Occurs check: returns `true` if `var` occurs freely inside `ty` after resolution.
    #[must_use]
    pub fn occurs(&self, var: u32, ty: &Ty) -> bool {
        match self.resolve(ty) {
            Ty::Var(v) => v == var,
            Ty::Secret(inner) => self.occurs(var, &inner),
            Ty::Named(_, args) | Ty::Tuple(args) => args.iter().any(|a| self.occurs(var, a)),
            Ty::Fn(params, ret, _) => {
                params.iter().any(|p| self.occurs(var, p)) || self.occurs(var, &ret)
            }
            Ty::Unit
            | Ty::Bool
            | Ty::I64
            | Ty::U64
            | Ty::F64
            | Ty::Decimal(_)
            | Ty::Str
            | Ty::Never => false,
        }
    }

    /// Unifies two types with occurs check, `Secret<T>` isolation, and capability bound checks.
    pub fn unify(&mut self, lhs: &Ty, rhs: &Ty) -> Result<(), Jpi5Error> {
        let a = self.resolve(lhs);
        let b = self.resolve(rhs);

        if a == b {
            return Ok(());
        }

        match (a, b) {
            (Ty::Never, _) | (_, Ty::Never) => Ok(()),
            (Ty::Var(v), other) | (other, Ty::Var(v)) => self.bind_var(v, other),
            (Ty::Secret(i1), Ty::Secret(i2)) => self.unify(&i1, &i2),
            (s @ Ty::Secret(_), other) | (other, s @ Ty::Secret(_)) => {
                Err(Jpi5Error::SecretLeak {
                    context: format!("cannot unify `{s}` with non-secret `{other}`"),
                    ty: s,
                })
            }
            (Ty::Named(n1, a1), Ty::Named(n2, a2)) => {
                if n1 != n2 {
                    return Err(Jpi5Error::TypeMismatch {
                        expected: Ty::Named(n1, a1),
                        found: Ty::Named(n2, a2),
                    });
                }
                if a1.len() != a2.len() {
                    return Err(Jpi5Error::ArityMismatch {
                        expected: a1.len(),
                        found: a2.len(),
                    });
                }
                for (x, y) in a1.iter().zip(a2.iter()) {
                    self.unify(x, y)?;
                }
                Ok(())
            }
            (Ty::Tuple(e1), Ty::Tuple(e2)) => {
                if e1.len() != e2.len() {
                    return Err(Jpi5Error::ArityMismatch {
                        expected: e1.len(),
                        found: e2.len(),
                    });
                }
                for (x, y) in e1.iter().zip(e2.iter()) {
                    self.unify(x, y)?;
                }
                Ok(())
            }
            (Ty::Fn(p1, r1, e1), Ty::Fn(p2, r2, e2)) => {
                if p1.len() != p2.len() {
                    return Err(Jpi5Error::ArityMismatch {
                        expected: p1.len(),
                        found: p2.len(),
                    });
                }
                for (x, y) in p1.iter().zip(p2.iter()) {
                    self.unify(x, y)?;
                }
                self.unify(&r1, &r2)?;
                let mut s1 = e1;
                let mut s2 = e2;
                s1.sort();
                s1.dedup();
                s2.sort();
                s2.dedup();
                if s1 != s2 {
                    return Err(Jpi5Error::TypeMismatch {
                        expected: Ty::Fn(p1, r1, s1),
                        found: Ty::Fn(p2, r2, s2),
                    });
                }
                Ok(())
            }
            (expected, found) => Err(Jpi5Error::TypeMismatch { expected, found }),
        }
    }

    fn bind_var(&mut self, var: u32, ty: Ty) -> Result<(), Jpi5Error> {
        if let Ty::Var(other_v) = ty {
            if other_v == var {
                return Ok(());
            }
            if let Some(req) = self.var_caps.get(&var).copied() {
                let merged = self
                    .var_caps
                    .get(&other_v)
                    .copied()
                    .unwrap_or(CapMask::EMPTY)
                    .join(req);
                self.var_caps.insert(other_v, merged);
            }
            self.subst.insert(var, Ty::Var(other_v));
            return Ok(());
        }

        if self.occurs(var, &ty) {
            return Err(Jpi5Error::OccursCheck { var, ty });
        }

        if let Some(req) = self.var_caps.get(&var).copied() {
            self.check_type_caps(&ty, req)?;
        }

        self.subst.insert(var, ty);
        Ok(())
    }

    /// Infers the 5-axis capability mask of `ty` after resolving substitutions.
    #[must_use]
    pub fn infer_caps(&self, ty: &Ty) -> CapMask {
        match self.resolve(ty) {
            Ty::Unit
            | Ty::Bool
            | Ty::I64
            | Ty::U64
            | Ty::F64
            | Ty::Decimal(_)
            | Ty::Never => CapMask::ALL,
            Ty::Str => CapMask::SEND | CapMask::CODEC | CapMask::PERSISTED | CapMask::PURE_FROZEN,
            Ty::Secret(inner) => {
                let inner_caps = self.infer_caps(&inner);
                derive_struct_caps(
                    &[inner_caps],
                    &[],
                    TypeModifiers {
                        is_secret: true,
                        ..TypeModifiers::default()
                    },
                )
            }
            Ty::Tuple(elems) => {
                let elem_caps: Vec<CapMask> = elems.iter().map(|e| self.infer_caps(e)).collect();
                derive_struct_caps(&elem_caps, &[], TypeModifiers::default())
            }
            Ty::Named(name, args) => {
                let arg_caps: Vec<CapMask> = args.iter().map(|a| self.infer_caps(a)).collect();
                let mods = self
                    .nominal_modifiers
                    .get(&name)
                    .copied()
                    .unwrap_or_default();
                derive_struct_caps(&[], &arg_caps, mods)
            }
            Ty::Fn(_, _, _) => CapMask::COPY | CapMask::SEND | CapMask::PURE_FROZEN,
            Ty::Var(v) => self.var_caps.get(&v).copied().unwrap_or(CapMask::EMPTY),
        }
    }

    /// Verifies that `ty` satisfies `required` capabilities, enforcing `E-SEC-FORBIDDEN-IMPL`
    /// on `Secret<T>`.
    pub fn check_type_caps(&self, ty: &Ty, required: CapMask) -> Result<(), Jpi5Error> {
        let resolved = self.resolve(ty);
        if resolved.contains_secret() {
            CapLattice::check_secret_bound(&resolved.to_string(), required)
                .map_err(Jpi5Error::CapabilityViolation)?;
        }
        let actual = self.infer_caps(&resolved);
        CapLattice::check_satisfies(&resolved.to_string(), actual, required)
            .map_err(Jpi5Error::CapabilityViolation)
    }

    /// Generalizes `ty` into a Rank-1 `Scheme` by quantifying all free variables not in `env`.
    #[must_use]
    pub fn generalize(&self, env: &TypeEnv, ty: &Ty) -> Scheme {
        let resolved = self.resolve(ty);
        let mut env_fvs = BTreeSet::new();
        for v in env.free_vars() {
            env_fvs.extend(self.resolve(&Ty::Var(v)).free_vars());
        }
        let quantified: Vec<u32> = resolved
            .free_vars()
            .into_iter()
            .filter(|v| !env_fvs.contains(v))
            .collect();
        let mut required_caps = BTreeMap::new();
        for &q in &quantified {
            if let Some(&caps) = self.var_caps.get(&q) {
                required_caps.insert(q, caps);
            }
        }
        Scheme {
            quantified,
            ty: resolved,
            required_caps,
            refinements: Vec::new(),
        }
    }

    /// Instantiates a Rank-1 `Scheme` with fresh unification variables and copies its
    /// capability bounds onto the fresh variables.
    pub fn instantiate(&mut self, scheme: &Scheme) -> Ty {
        let mut mapping = BTreeMap::new();
        for &q in &scheme.quantified {
            let fresh = if let Some(&req) = scheme.required_caps.get(&q) {
                self.fresh_var_with_caps(req)
            } else {
                self.fresh_var()
            };
            mapping.insert(q, fresh);
        }
        substitute_vars(&scheme.ty, &mapping)
    }

    /// Attaches a `when` refinement predicate to `symbol` and checks simple integer interval
    /// consistency.
    pub fn attach_when(
        &mut self,
        symbol: impl Into<String>,
        pred: RefinementPred,
    ) -> Result<(), Jpi5Error> {
        let sym = symbol.into();
        self.refinements.entry(sym.clone()).or_default().push(pred);
        self.check_refinement_consistency(&sym)
    }

    /// Returns all `when` refinement predicates attached to `symbol`.
    #[must_use]
    pub fn refinements_for(&self, symbol: &str) -> &[RefinementPred] {
        self.refinements.get(symbol).map_or(&[], Vec::as_slice)
    }

    /// Checks whether integer constant bounds attached to `symbol` are mutually consistent.
    pub fn check_refinement_consistency(&self, symbol: &str) -> Result<(), Jpi5Error> {
        let Some(preds) = self.refinements.get(symbol) else {
            return Ok(());
        };
        let mut lower: Option<i64> = None;
        let mut upper: Option<i64> = None;
        for p in preds {
            if p.lhs != symbol {
                continue;
            }
            if let RefinementTerm::IntConst(c) = p.rhs {
                match p.op {
                    RefinementOp::Eq => {
                        lower = Some(lower.map_or(c, |l| l.max(c)));
                        upper = Some(upper.map_or(c, |u| u.min(c)));
                    }
                    RefinementOp::Ge => {
                        lower = Some(lower.map_or(c, |l| l.max(c)));
                    }
                    RefinementOp::Gt => {
                        let inc = c.saturating_add(1);
                        lower = Some(lower.map_or(inc, |l| l.max(inc)));
                    }
                    RefinementOp::Le => {
                        upper = Some(upper.map_or(c, |u| u.min(c)));
                    }
                    RefinementOp::Lt => {
                        let dec = c.saturating_sub(1);
                        upper = Some(upper.map_or(dec, |u| u.min(dec)));
                    }
                    RefinementOp::Ne => {}
                }
            }
        }
        if let (Some(l), Some(u)) = (lower, upper)
            && l > u
        {
            return Err(Jpi5Error::RefinementContradiction {
                symbol: symbol.to_owned(),
                detail: format!("unsatisfiable integer bounds: lower {l} > upper {u}"),
            });
        }
        Ok(())
    }

    /// Enters a polymorphic instantiation frame for `fn_name`, enforcing the polymorphic
    /// recursion depth and structural-growth guard (`E-TYP-POLY-RECURSION`).
    pub fn enter_poly_instantiation(
        &mut self,
        fn_name: &str,
        type_args: &[Ty],
    ) -> Result<(), Jpi5Error> {
        let max_arg_depth = type_args
            .iter()
            .map(|t| self.resolve(t).structural_depth())
            .max()
            .unwrap_or(0);
        let stack = self.poly_rec_stacks.entry(fn_name.to_owned()).or_default();
        let next_depth = stack.len() + 1;
        if next_depth > self.max_poly_rec_depth {
            return Err(Jpi5Error::PolyRecursion {
                fn_name: fn_name.to_owned(),
                depth: next_depth,
                max_depth: self.max_poly_rec_depth,
            });
        }
        // Detect unbounded strictly-growing polymorphic recursion (e.g. f<T> -> f<Box<T>>)
        if stack.len() >= 3
            && stack
                .windows(2)
                .all(|w| w[1] > w[0])
            && stack.last().is_some_and(|&prev| max_arg_depth > prev)
        {
            return Err(Jpi5Error::PolyRecursion {
                fn_name: fn_name.to_owned(),
                depth: next_depth,
                max_depth: self.max_poly_rec_depth,
            });
        }
        stack.push(max_arg_depth);
        Ok(())
    }

    /// Exits the most recent polymorphic instantiation frame for `fn_name`.
    pub fn exit_poly_instantiation(&mut self, fn_name: &str) {
        if let Some(stack) = self.poly_rec_stacks.get_mut(fn_name) {
            stack.pop();
            if stack.is_empty() {
                self.poly_rec_stacks.remove(fn_name);
            }
        }
    }

    /// Bidirectional synthesis mode ($\Gamma \vdash e \Rightarrow \tau$).
    pub fn infer(&mut self, env: &TypeEnv, expr: &Expr) -> Result<Inferred, Jpi5Error> {
        self.infer_inner(env, expr, false)
    }

    /// Bidirectional checking mode ($\Gamma \vdash e \Leftarrow \tau$).
    pub fn check(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        expected: &Ty,
    ) -> Result<Inferred, Jpi5Error> {
        self.check_inner(env, expr, expected, false)
    }

    fn infer_inner(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        pc_secret: bool,
    ) -> Result<Inferred, Jpi5Error> {
        match expr {
            Expr::LitUnit => Ok(self.mk_inferred(Ty::Unit, Vec::new(), Vec::new(), pc_secret)),
            Expr::LitBool(_) => Ok(self.mk_inferred(Ty::Bool, Vec::new(), Vec::new(), pc_secret)),
            Expr::LitI64(_) => Ok(self.mk_inferred(Ty::I64, Vec::new(), Vec::new(), pc_secret)),
            Expr::LitU64(_) => Ok(self.mk_inferred(Ty::U64, Vec::new(), Vec::new(), pc_secret)),
            Expr::LitF64(_) => Ok(self.mk_inferred(Ty::F64, Vec::new(), Vec::new(), pc_secret)),
            Expr::LitDecimal { scale } => {
                Ok(self.mk_inferred(Ty::Decimal(*scale), Vec::new(), Vec::new(), pc_secret))
            }
            Expr::LitStr(_) => Ok(self.mk_inferred(Ty::Str, Vec::new(), Vec::new(), pc_secret)),
            Expr::Var(name) => {
                let scheme = env
                    .get(name)
                    .ok_or_else(|| Jpi5Error::UnboundVariable(name.clone()))?
                    .clone();
                let ty = self.instantiate(&scheme);
                let refs = self.refinements_for(name).to_vec();
                Ok(self.mk_inferred(ty, Vec::new(), refs, pc_secret))
            }
            Expr::Tuple(elems) => {
                let mut tys = Vec::with_capacity(elems.len());
                let mut effs = Vec::new();
                let mut tainted = pc_secret;
                for e in elems {
                    let inf = self.infer_inner(env, e, pc_secret)?;
                    tys.push(inf.ty);
                    effs.extend(inf.effects);
                    tainted |= inf.pc_secret;
                }
                dedup_effects(&mut effs);
                Ok(self.mk_inferred(Ty::Tuple(tys), effs, Vec::new(), tainted))
            }
            Expr::Lam {
                params,
                body,
                effects,
            } => {
                let mut body_env = env.clone();
                let mut param_tys = Vec::with_capacity(params.len());
                for (name, ann) in params {
                    let pty = match ann {
                        Some(t) => t.clone(),
                        None => self.fresh_var(),
                    };
                    body_env.insert(name.clone(), Scheme::mono(pty.clone()));
                    param_tys.push(pty);
                }
                let body_inf = self.infer_inner(&body_env, body, pc_secret)?;
                let mut all_effs = effects.clone();
                all_effs.extend(body_inf.effects);
                dedup_effects(&mut all_effs);
                let fn_ty = Ty::Fn(
                    param_tys.into_iter().map(|t| self.resolve(&t)).collect(),
                    Box::new(self.resolve(&body_inf.ty)),
                    all_effs,
                );
                Ok(self.mk_inferred(fn_ty, Vec::new(), Vec::new(), pc_secret))
            }
            Expr::App { callee, args } => {
                let callee_inf = self.infer_inner(env, callee, pc_secret)?;
                let mut arg_tys = Vec::with_capacity(args.len());
                let mut effs = callee_inf.effects;
                let mut tainted = pc_secret | callee_inf.pc_secret;
                for arg in args {
                    let a = self.infer_inner(env, arg, pc_secret)?;
                    arg_tys.push(a.ty);
                    effs.extend(a.effects);
                    tainted |= a.pc_secret;
                }
                let ret_var = self.fresh_var();
                let callee_resolved = self.resolve(&callee_inf.ty);
                match callee_resolved {
                    Ty::Fn(param_tys, ret_ty, fn_effs) => {
                        if param_tys.len() != arg_tys.len() {
                            return Err(Jpi5Error::ArityMismatch {
                                expected: param_tys.len(),
                                found: arg_tys.len(),
                            });
                        }
                        for (pt, at) in param_tys.iter().zip(arg_tys.iter()) {
                            self.unify(pt, at)?;
                        }
                        effs.extend(fn_effs);
                        dedup_effects(&mut effs);
                        Ok(self.mk_inferred(self.resolve(&ret_ty), effs, Vec::new(), tainted))
                    }
                    Ty::Var(_) => {
                        let expected_fn = Ty::Fn(arg_tys, Box::new(ret_var.clone()), Vec::new());
                        self.unify(&callee_resolved, &expected_fn)?;
                        dedup_effects(&mut effs);
                        Ok(self.mk_inferred(self.resolve(&ret_var), effs, Vec::new(), tainted))
                    }
                    other => Err(Jpi5Error::NotCallable(other)),
                }
            }
            Expr::Let {
                name,
                ann,
                when_preds,
                value,
                body,
            } => {
                let val_inf = match ann {
                    Some(expected) => self.check_inner(env, value, expected, pc_secret)?,
                    None => self.infer_inner(env, value, pc_secret)?,
                };
                for pred in when_preds {
                    self.attach_when(name.clone(), pred.clone())?;
                }
                let mut scheme = self.generalize(env, &val_inf.ty);
                scheme.refinements = when_preds.clone();
                let next_env = env.extend(name.clone(), scheme);
                let mut body_inf =
                    self.infer_inner(&next_env, body, pc_secret | val_inf.pc_secret)?;
                body_inf.effects.extend(val_inf.effects);
                dedup_effects(&mut body_inf.effects);
                Ok(body_inf)
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let cond_inf = self.check_inner(env, cond, &Ty::Bool, pc_secret)?;
                let branch_secret = pc_secret | cond_inf.pc_secret | cond_inf.ty.contains_secret();
                let then_inf = self.infer_inner(env, then_branch, branch_secret)?;
                let else_inf = self.check_inner(env, else_branch, &then_inf.ty, branch_secret)?;
                let mut effs = cond_inf.effects;
                effs.extend(then_inf.effects);
                effs.extend(else_inf.effects);
                dedup_effects(&mut effs);
                Ok(self.mk_inferred(
                    self.resolve(&then_inf.ty),
                    effs,
                    Vec::new(),
                    branch_secret | then_inf.pc_secret | else_inf.pc_secret,
                ))
            }
            Expr::WrapSecret(inner) => {
                let inner_inf = self.infer_inner(env, inner, pc_secret)?;
                let wrapped = Ty::Secret(Box::new(self.resolve(&inner_inf.ty)));
                Ok(self.mk_inferred(wrapped, inner_inf.effects, Vec::new(), true))
            }
            Expr::ExposeScoped {
                secret,
                param,
                body,
            } => {
                let sec_inf = self.infer_inner(env, secret, pc_secret)?;
                let sec_ty = self.resolve(&sec_inf.ty);
                let inner_ty = match sec_ty {
                    Ty::Secret(inner) => *inner,
                    other => return Err(Jpi5Error::ExpectedSecret(other)),
                };
                // Gate 3: scoped exposure binds `param` to inner `T`, sets `pc_secret = true`,
                // forbids CPS/persisted effects, and prevents leaking unmasked `Secret` or
                // escaping secret-tainted raw values unless re-wrapped in `Secret<_>` or `Bool`/`Unit`.
                let scoped_env = env.extend(param.clone(), Scheme::mono(inner_ty.clone()));
                let body_inf = self.infer_inner(&scoped_env, body, true)?;
                for eff in &body_inf.effects {
                    if is_cps_or_persist_effect(eff) {
                        return Err(Jpi5Error::SecretExposeCps {
                            effect: eff.clone(),
                        });
                    }
                }
                let out_ty = self.resolve(&body_inf.ty);
                // Non-leakage: returning the exposed raw plaintext type directly escapes the scope
                // unless explicitly re-wrapped in `Secret<_>` or reduced to `Unit`.
                if out_ty == inner_ty && !matches!(out_ty, Ty::Unit | Ty::Secret(_)) {
                    return Err(Jpi5Error::SecretLeak {
                        context: "expose_scoped return value cannot leak unwrapped secret plaintext"
                            .to_owned(),
                        ty: out_ty,
                    });
                }
                let mut effs = sec_inf.effects;
                effs.extend(body_inf.effects);
                dedup_effects(&mut effs);
                Ok(self.mk_inferred(out_ty, effs, Vec::new(), true))
            }
            Expr::Ann { expr: inner, ty } => self.check_inner(env, inner, ty, pc_secret),
        }
    }

    fn check_inner(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        expected: &Ty,
        pc_secret: bool,
    ) -> Result<Inferred, Jpi5Error> {
        let expected_resolved = self.resolve(expected);
        if let (
            Expr::Lam {
                params,
                body,
                effects,
            },
            Ty::Fn(exp_params, exp_ret, exp_effs),
        ) = (expr, &expected_resolved)
        {
            if params.len() != exp_params.len() {
                return Err(Jpi5Error::ArityMismatch {
                    expected: exp_params.len(),
                    found: params.len(),
                });
            }
            let mut body_env = env.clone();
            for ((name, ann), exp_p) in params.iter().zip(exp_params.iter()) {
                if let Some(a) = ann {
                    self.unify(a, exp_p)?;
                }
                body_env.insert(name.clone(), Scheme::mono(self.resolve(exp_p)));
            }
            let body_inf = self.check_inner(&body_env, body, exp_ret, pc_secret)?;
            let mut all_effs = effects.clone();
            all_effs.extend(body_inf.effects);
            dedup_effects(&mut all_effs);
            let mut want_effs = exp_effs.clone();
            dedup_effects(&mut want_effs);
            if all_effs != want_effs {
                let found_fn = Ty::Fn(exp_params.clone(), Box::new(body_inf.ty), all_effs);
                return Err(Jpi5Error::TypeMismatch {
                    expected: expected_resolved,
                    found: found_fn,
                });
            }
            return Ok(self.mk_inferred(
                self.resolve(&expected_resolved),
                Vec::new(),
                Vec::new(),
                pc_secret,
            ));
        }

        let inf = self.infer_inner(env, expr, pc_secret)?;
        self.unify(&expected_resolved, &inf.ty)?;
        Ok(self.mk_inferred(
            self.resolve(&expected_resolved),
            inf.effects,
            inf.refinements,
            inf.pc_secret,
        ))
    }

    fn mk_inferred(
        &self,
        ty: Ty,
        effects: Vec<String>,
        refinements: Vec<RefinementPred>,
        pc_secret: bool,
    ) -> Inferred {
        let resolved = self.resolve(&ty);
        let caps = self.infer_caps(&resolved);
        Inferred {
            ty: resolved,
            caps,
            effects,
            refinements,
            pc_secret,
        }
    }

    /// Computes deterministic `MonoKey × ShapeKey` canonicalization for `item<type_args...>`.
    ///
    /// Alpha-normalizes any remaining free type variables left-to-right (`?0`, `?1`, ...)
    /// and sorts/deduplicates effect rows so that equivalent specializations always hash
    /// to identical `MonoKey` and `ShapeKey` digests.
    #[must_use]
    pub fn canonicalize(&self, item: &str, type_args: &[Ty]) -> CanonicalPair {
        let mut alpha_map = BTreeMap::new();
        let mut next_alpha = 0u32;
        let mut canonical_args = Vec::with_capacity(type_args.len());
        let mut shape_parts = Vec::with_capacity(type_args.len());

        for arg in type_args {
            let resolved = self.resolve(arg);
            canonical_args.push(canonical_ty_string(&resolved, &mut alpha_map, &mut next_alpha));
            shape_parts.push(shape_ty_string(&resolved));
        }

        let mut mono_hasher = Sha256::new();
        mono_hasher.update(b"GIFT-MONO-KEY-V1:");
        mono_hasher.update_len_prefixed(item.as_bytes());
        for ca in &canonical_args {
            mono_hasher.update_len_prefixed(ca.as_bytes());
        }
        let mono_digest = mono_hasher.finalize();

        let shape_sig = format!("({})", shape_parts.join(","));
        let mut shape_hasher = Sha256::new();
        shape_hasher.update(b"GIFT-SHAPE-KEY-V1:");
        shape_hasher.update_len_prefixed(shape_sig.as_bytes());
        let shape_digest = shape_hasher.finalize();

        CanonicalPair {
            mono: MonoKey {
                item: item.to_owned(),
                canonical_args,
                digest: mono_digest,
            },
            shape: ShapeKey {
                shape_sig,
                digest: shape_digest,
            },
        }
    }
}

fn substitute_vars(ty: &Ty, mapping: &BTreeMap<u32, Ty>) -> Ty {
    match ty {
        Ty::Var(v) => mapping.get(v).cloned().unwrap_or(Ty::Var(*v)),
        Ty::Secret(inner) => Ty::Secret(Box::new(substitute_vars(inner, mapping))),
        Ty::Named(name, args) => Ty::Named(
            name.clone(),
            args.iter().map(|a| substitute_vars(a, mapping)).collect(),
        ),
        Ty::Fn(params, ret, effs) => Ty::Fn(
            params.iter().map(|p| substitute_vars(p, mapping)).collect(),
            Box::new(substitute_vars(ret, mapping)),
            effs.clone(),
        ),
        Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(|e| substitute_vars(e, mapping)).collect()),
        other => other.clone(),
    }
}

fn dedup_effects(effs: &mut Vec<String>) {
    effs.sort();
    effs.dedup();
}

fn is_cps_or_persist_effect(eff: &str) -> bool {
    matches!(eff, "Cps" | "CPS" | "Persist" | "Persisted" | "Yield" | "Snapshot")
}

fn canonical_ty_string(
    ty: &Ty,
    alpha_map: &mut BTreeMap<u32, u32>,
    next_alpha: &mut u32,
) -> String {
    match ty {
        Ty::Unit => "Unit".to_owned(),
        Ty::Bool => "Bool".to_owned(),
        Ty::I64 => "I64".to_owned(),
        Ty::U64 => "U64".to_owned(),
        Ty::F64 => "F64".to_owned(),
        Ty::Decimal(s) => format!("Decimal<{s}>"),
        Ty::Str => "Str".to_owned(),
        Ty::Never => "Never".to_owned(),
        Ty::Var(v) => {
            let norm = *alpha_map.entry(*v).or_insert_with(|| {
                let id = *next_alpha;
                *next_alpha += 1;
                id
            });
            format!("?{norm}")
        }
        Ty::Secret(inner) => format!(
            "Secret<{}>",
            canonical_ty_string(inner, alpha_map, next_alpha)
        ),
        Ty::Named(name, args) => {
            if args.is_empty() {
                name.clone()
            } else {
                let parts: Vec<String> = args
                    .iter()
                    .map(|a| canonical_ty_string(a, alpha_map, next_alpha))
                    .collect();
                format!("{name}<{}>", parts.join(","))
            }
        }
        Ty::Tuple(elems) => {
            let parts: Vec<String> = elems
                .iter()
                .map(|e| canonical_ty_string(e, alpha_map, next_alpha))
                .collect();
            format!("({})", parts.join(","))
        }
        Ty::Fn(params, ret, effs) => {
            let p_parts: Vec<String> = params
                .iter()
                .map(|p| canonical_ty_string(p, alpha_map, next_alpha))
                .collect();
            let r_str = canonical_ty_string(ret, alpha_map, next_alpha);
            let mut sorted_effs = effs.clone();
            dedup_effects(&mut sorted_effs);
            format!("fn({})->{r_str}[{}]", p_parts.join(","), sorted_effs.join(","))
        }
    }
}

fn shape_ty_string(ty: &Ty) -> String {
    match ty {
        Ty::Unit | Ty::Never => "ZST".to_owned(),
        Ty::Bool => "B8".to_owned(),
        Ty::I64 | Ty::U64 | Ty::F64 => "W64".to_owned(),
        Ty::Decimal(_) => "W128".to_owned(),
        Ty::Str => "SLICE_PTR".to_owned(),
        Ty::Var(_) => "OPAQUE".to_owned(),
        Ty::Secret(inner) => format!("CT({})", shape_ty_string(inner)),
        Ty::Fn(_, _, _) => "FN_PTR".to_owned(),
        Ty::Tuple(elems) => {
            let parts: Vec<String> = elems.iter().map(shape_ty_string).collect();
            format!("TUP({})", parts.join(","))
        }
        Ty::Named(name, args) => {
            if matches!(name.as_str(), "Box" | "View" | "FrozenView") {
                "PTR".to_owned()
            } else if args.is_empty() {
                format!("NOM({name})")
            } else {
                let parts: Vec<String> = args.iter().map(shape_ty_string).collect();
                format!("NOM({name};{})", parts.join(","))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hm_inference_and_generic_instantiation() {
        let mut solver = Jpi5Solver::new();
        let env = TypeEnv::new();

        // let id = |x| x in (id(42_i64), id(true))
        let expr = Expr::Let {
            name: "id".to_owned(),
            ann: None,
            when_preds: Vec::new(),
            value: Box::new(Expr::Lam {
                params: vec![("x".to_owned(), None)],
                body: Box::new(Expr::Var("x".to_owned())),
                effects: Vec::new(),
            }),
            body: Box::new(Expr::Tuple(vec![
                Expr::App {
                    callee: Box::new(Expr::Var("id".to_owned())),
                    args: vec![Expr::LitI64(42)],
                },
                Expr::App {
                    callee: Box::new(Expr::Var("id".to_owned())),
                    args: vec![Expr::LitBool(true)],
                },
            ])),
        };

        let inferred = solver.infer(&env, &expr).expect("HM let-polymorphism should infer");
        assert_eq!(inferred.ty, Ty::Tuple(vec![Ty::I64, Ty::Bool]));
        assert_eq!(inferred.caps, CapMask::ALL);
    }

    #[test]
    fn occurs_check_rejects_infinite_type() {
        let mut solver = Jpi5Solver::new();
        let v = solver.fresh_var();
        let recursive_fn = Ty::Fn(vec![v.clone()], Box::new(Ty::I64), Vec::new());

        let err = solver
            .unify(&v, &recursive_fn)
            .expect_err("occurs check must reject ?0 = (?0) -> I64");
        assert!(matches!(err, Jpi5Error::OccursCheck { var: 0, .. }));

        // Also via self-application lambda: |x| x(x)
        let self_app = Expr::Lam {
            params: vec![("x".to_owned(), None)],
            body: Box::new(Expr::App {
                callee: Box::new(Expr::Var("x".to_owned())),
                args: vec![Expr::Var("x".to_owned())],
            }),
            effects: Vec::new(),
        };
        let err2 = solver
            .infer(&TypeEnv::new(), &self_app)
            .expect_err("self-application must fail occurs check");
        assert!(matches!(err2, Jpi5Error::OccursCheck { .. }));
    }

    #[test]
    fn secret_non_leakage_and_expose_scoped_gate() {
        let mut solver = Jpi5Solver::new();

        // 1. Secret<I64> cannot unify with bare I64
        let leak_err = solver
            .unify(&Ty::Secret(Box::new(Ty::I64)), &Ty::I64)
            .expect_err("Secret<I64> must not unify with I64");
        assert!(matches!(leak_err, Jpi5Error::SecretLeak { .. }));
        assert_eq!(leak_err.code(), E_SEC_FORBIDDEN_IMPL);

        // 2. Type variable bounded by PureFrozen rejects Secret<I64>
        let pf_var = solver.fresh_var_with_caps(CapMask::PURE_FROZEN);
        let cap_err = solver
            .unify(&pf_var, &Ty::Secret(Box::new(Ty::I64)))
            .expect_err("Secret<I64> must fail PureFrozen bound");
        assert_eq!(cap_err.code(), E_SEC_FORBIDDEN_IMPL);

        // 3. expose_scoped rejects leaking raw plaintext out of closure
        let mut env = TypeEnv::new();
        env.insert("key".to_owned(), Scheme::mono(Ty::Secret(Box::new(Ty::I64))));
        let bad_expose = Expr::ExposeScoped {
            secret: Box::new(Expr::Var("key".to_owned())),
            param: "plain".to_owned(),
            body: Box::new(Expr::Var("plain".to_owned())),
        };
        let expose_err = solver
            .infer(&env, &bad_expose)
            .expect_err("expose_scoped must reject returning raw plaintext");
        assert!(matches!(expose_err, Jpi5Error::SecretLeak { .. }));

        // 4. expose_scoped allows re-wrapping in Secret or returning Unit
        let good_expose = Expr::ExposeScoped {
            secret: Box::new(Expr::Var("key".to_owned())),
            param: "plain".to_owned(),
            body: Box::new(Expr::WrapSecret(Box::new(Expr::Var("plain".to_owned())))),
        };
        let ok = solver
            .infer(&env, &good_expose)
            .expect("re-wrapping inside expose_scoped is sound");
        assert_eq!(ok.ty, Ty::Secret(Box::new(Ty::I64)));
        assert!(ok.pc_secret);
        assert!(!ok.caps.is_pure_frozen());
        assert!(!ok.caps.is_codec());
    }

    #[test]
    fn monokey_and_shapekey_stability() {
        let mut solver = Jpi5Solver::new();

        // Two distinct fresh type variables alpha-normalize to identical MonoKey & ShapeKey
        let v1 = solver.fresh_var();
        let v2 = solver.fresh_var();
        let p1 = solver.canonicalize("std::vec::push", &[v1, Ty::I64]);
        let p2 = solver.canonicalize("std::vec::push", &[v2, Ty::I64]);
        assert_eq!(p1.mono, p2.mono);
        assert_eq!(p1.shape, p2.shape);

        // I64 vs U64: distinct MonoKey, identical W64 ShapeKey!
        let m_i64 = solver.canonicalize("core::swap", &[Ty::I64]);
        let m_u64 = solver.canonicalize("core::swap", &[Ty::U64]);
        assert_ne!(m_i64.mono, m_u64.mono);
        assert_eq!(m_i64.shape, m_u64.shape);
        assert_eq!(m_i64.shape.shape_sig, "(W64)");

        // Effect ordering in Fn type does not change MonoKey digest
        let fn_a = Ty::Fn(
            vec![Ty::I64],
            Box::new(Ty::Unit),
            vec!["Net".to_owned(), "Clock".to_owned()],
        );
        let fn_b = Ty::Fn(
            vec![Ty::I64],
            Box::new(Ty::Unit),
            vec!["Clock".to_owned(), "Net".to_owned()],
        );
        assert_eq!(
            solver.canonicalize("run_task", &[fn_a]).mono,
            solver.canonicalize("run_task", &[fn_b]).mono
        );
    }

    #[test]
    fn poly_recursion_guard_and_when_refinements() {
        let mut solver = Jpi5Solver::new().with_max_poly_rec_depth(4);

        // Strictly growing polymorphic recursion: f<I64> -> f<Box<I64>> -> f<Box<Box<I64>>> -> ...
        let t0 = Ty::I64;
        let t1 = Ty::Named("Box".to_owned(), vec![t0.clone()]);
        let t2 = Ty::Named("Box".to_owned(), vec![t1.clone()]);
        let t3 = Ty::Named("Box".to_owned(), vec![t2.clone()]);

        assert!(solver.enter_poly_instantiation("grow", &[t0]).is_ok());
        assert!(solver.enter_poly_instantiation("grow", &[t1]).is_ok());
        assert!(solver.enter_poly_instantiation("grow", &[t2]).is_ok());
        let err = solver
            .enter_poly_instantiation("grow", &[t3])
            .expect_err("strictly growing polymorphic recursion must be rejected");
        assert_eq!(err.code(), E_TYP_POLY_RECURSION);

        // `when` refinement attachment and contradiction detection
        assert!(
            solver
                .attach_when("idx", RefinementPred::new("idx", RefinementOp::Ge, RefinementTerm::IntConst(0)))
                .is_ok()
        );
        assert!(
            solver
                .attach_when("idx", RefinementPred::new("idx", RefinementOp::Lt, RefinementTerm::IntConst(10)))
                .is_ok()
        );
        assert_eq!(solver.refinements_for("idx").len(), 2);

        let contra = solver
            .attach_when("idx", RefinementPred::new("idx", RefinementOp::Gt, RefinementTerm::IntConst(20)))
            .expect_err("contradictory bounds must be rejected");
        assert!(matches!(contra, Jpi5Error::RefinementContradiction { .. }));
    }
}
