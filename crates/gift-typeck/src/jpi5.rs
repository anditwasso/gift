#![forbid(unsafe_code)]

//! Unified $\mathbf{JPI}_5$ bidirectional Hindley-Milner + refinement + capability
//! inference solver (`Jpi5Solver`) and $\lambda_{\mathrm{GUA}}$ Zero-Proof-Tax
//! Principal Inference for Gift Core v1.0.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::hash::Sha256;
use gift_ir::unified_kernel::{ClosedInterval, Lattice, UnionFind};

use crate::lattice::{
    CapLattice, CapMask, CapViolation, E_SEC_FORBIDDEN_IMPL, TypeModifiers, derive_struct_caps,
};

pub const E_TYP_POLY_RECURSION: &str = "E-TYP-POLY-RECURSION";
pub const E_TYP_AMBIGUOUS: &str = "E-TYP-AMBIGUOUS";
pub const E_SEC_EXPOSE_CPS: &str = "E-SEC-EXPOSE-CPS";
pub const DEFAULT_MAX_POLY_REC_DEPTH: usize = 16;

/// Core type representation for the $\mathbf{JPI}_5$ solver.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ty {
    Unit,
    Bool,
    I64,
    U64,
    F64,
    Decimal(u8),
    Str,
    Never,
    Secret(Box<Ty>),
    Var(u32),
    Named(String, Vec<Ty>),
    Fn(Vec<Ty>, Box<Ty>, Vec<String>),
    Tuple(Vec<Ty>),
}

impl Ty {
    /// Collects all type variable IDs appearing in `self`.
    #[must_use]
    pub fn free_vars(&self) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        self.visit_vars(&mut |v| {
            out.insert(v);
        });
        out
    }

    fn visit_vars(&self, f: &mut impl FnMut(u32)) {
        match self {
            Self::Var(v) => f(*v),
            Self::Secret(i) => i.visit_vars(f),
            Self::Named(_, a) | Self::Tuple(a) => a.iter().for_each(|t| t.visit_vars(f)),
            Self::Fn(p, r, _) => {
                p.iter().for_each(|t| t.visit_vars(f));
                r.visit_vars(f);
            }
            _ => {}
        }
    }

    fn map_vars(&self, f: &mut impl FnMut(u32) -> Self) -> Self {
        match self {
            Self::Var(v) => f(*v),
            Self::Secret(i) => Self::Secret(Box::new(i.map_vars(f))),
            Self::Named(n, a) => Self::Named(n.clone(), a.iter().map(|t| t.map_vars(f)).collect()),
            Self::Fn(p, r, e) => Self::Fn(
                p.iter().map(|t| t.map_vars(f)).collect(),
                Box::new(r.map_vars(f)),
                e.clone(),
            ),
            Self::Tuple(e) => Self::Tuple(e.iter().map(|t| t.map_vars(f)).collect()),
            other => other.clone(),
        }
    }

    /// Returns `true` if `Secret<_>` occurs anywhere inside `self`.
    #[must_use]
    pub fn contains_secret(&self) -> bool {
        match self {
            Self::Secret(_) => true,
            Self::Named(_, a) | Self::Tuple(a) => a.iter().any(Self::contains_secret),
            Self::Fn(p, r, _) => p.iter().any(Self::contains_secret) || r.contains_secret(),
            _ => false,
        }
    }

    /// Structural nesting depth used by the polymorphic recursion growth guard.
    #[must_use]
    pub fn structural_depth(&self) -> usize {
        match self {
            Self::Secret(i) => 1 + i.structural_depth(),
            Self::Named(_, a) | Self::Tuple(a) => {
                1 + a.iter().map(Self::structural_depth).max().unwrap_or(0)
            }
            Self::Fn(p, r, _) => {
                1 + p
                    .iter()
                    .map(Self::structural_depth)
                    .max()
                    .unwrap_or(0)
                    .max(r.structural_depth())
            }
            _ => 1,
        }
    }
}

fn fmt_joined<T: fmt::Display>(f: &mut fmt::Formatter<'_>, items: &[T], sep: &str) -> fmt::Result {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(sep)?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unit => f.write_str("()"),
            Self::Bool => f.write_str("Bool"),
            Self::I64 => f.write_str("I64"),
            Self::U64 => f.write_str("U64"),
            Self::F64 => f.write_str("F64"),
            Self::Str => f.write_str("Str"),
            Self::Never => f.write_str("!"),
            Self::Decimal(s) => write!(f, "Decimal<{s}>"),
            Self::Secret(inner) => write!(f, "Secret<{inner}>"),
            Self::Var(v) => write!(f, "?{v}"),
            Self::Named(name, args) => {
                f.write_str(name)?;
                if !args.is_empty() {
                    f.write_str("<")?;
                    fmt_joined(f, args, ", ")?;
                    f.write_str(">")?;
                }
                Ok(())
            }
            Self::Fn(params, ret, effs) => {
                f.write_str("(")?;
                fmt_joined(f, params, ", ")?;
                write!(f, ") -> {ret}")?;
                if !effs.is_empty() {
                    f.write_str(" by ")?;
                    fmt_joined(f, effs, ", ")?;
                }
                Ok(())
            }
            Self::Tuple(elems) => {
                f.write_str("(")?;
                fmt_joined(f, elems, ", ")?;
                f.write_str(")")
            }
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
        f.write_str(match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        })
    }
}

/// Right-hand-side term in a `when` refinement predicate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RefinementTerm {
    IntConst(i64),
    Var(String),
    Len(String),
    Add(Box<RefinementTerm>, i64),
}

impl fmt::Display for RefinementTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IntConst(c) => write!(f, "{c}"),
            Self::Var(v) => f.write_str(v),
            Self::Len(v) => write!(f, "len({v})"),
            Self::Add(base, d) if *d >= 0 => write!(f, "{base} + {d}"),
            Self::Add(base, d) => write!(f, "{base} - {}", d.unsigned_abs()),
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
    pub quantified: Vec<u32>,
    pub ty: Ty,
    pub required_caps: BTreeMap<u32, CapMask>,
    pub refinements: Vec<RefinementPred>,
}

impl Scheme {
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
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn insert(&mut self, name: impl Into<String>, scheme: Scheme) {
        self.bindings.insert(name.into(), scheme);
    }
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Scheme> {
        self.bindings.get(name)
    }
    #[must_use]
    pub fn extend(&self, name: impl Into<String>, scheme: Scheme) -> Self {
        let mut next = self.clone();
        next.insert(name, scheme);
        next
    }
    #[must_use]
    pub fn free_vars(&self) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        for s in self.bindings.values() {
            let mut fvs = s.ty.free_vars();
            for q in &s.quantified {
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
    LitF64(u64),
    LitDecimal {
        scale: u8,
    },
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
    WrapSecret(Box<Expr>),
    ExposeScoped {
        secret: Box<Expr>,
        param: String,
        body: Box<Expr>,
    },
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

/// Graded `{0, 1, ω}` linear/affine multiplicity semiring for $\lambda_{\mathrm{GUA}}$.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Multiplicity {
    Zero,
    One,
    Omega,
}

impl Multiplicity {
    /// Graded semiring addition (`0 + x = x`, `1 + 1 = ω`, `ω + _ = ω`).
    #[must_use]
    pub const fn add(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Zero, x) | (x, Self::Zero) => x,
            _ => Self::Omega,
        }
    }
    /// Graded semiring multiplication (`0 * _ = 0`, `1 * x = x`, `ω * ω = ω`).
    #[must_use]
    pub const fn mul(self, rhs: Self) -> Self {
        match (self, rhs) {
            (Self::Zero, _) | (_, Self::Zero) => Self::Zero,
            (Self::One, x) | (x, Self::One) => x,
            (Self::Omega, Self::Omega) => Self::Omega,
        }
    }
    /// Lattice join across control-flow branches (`0 < 1 < ω`).
    #[must_use]
    pub const fn join(self, rhs: Self) -> Self {
        if (self as u8) >= (rhs as u8) {
            self
        } else {
            rhs
        }
    }
}

impl fmt::Display for Multiplicity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Zero => "0",
            Self::One => "1",
            Self::Omega => "ω",
        })
    }
}

/// Single deterministic judgment unifying HM principal types, `{0, 1, ω}` multiplicity grades,
/// `ClosedInterval` refinement bounds, 5-axis capabilities, and AARA linear fuel potential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrincipalJudgment {
    pub ty: Ty,
    pub caps: CapMask,
    pub effects: Vec<String>,
    pub refinements: Vec<RefinementPred>,
    pub pc_secret: bool,
    pub multiplicity: Multiplicity,
    pub var_multiplicities: BTreeMap<String, Multiplicity>,
    pub interval: ClosedInterval,
    pub fuel_potential: u64,
    pub zero_annotations: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonoKey {
    pub item: String,
    pub canonical_args: Vec<String>,
    pub digest: [u8; 32],
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShapeKey {
    pub shape_sig: String,
    pub digest: [u8; 32],
}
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
    SecretLeak {
        context: String,
        ty: Ty,
    },
    SecretExposeCps {
        effect: String,
    },
    CapabilityViolation(CapViolation),
    PolyRecursion {
        fn_name: String,
        depth: usize,
        max_depth: usize,
    },
    RefinementContradiction {
        symbol: String,
        detail: String,
    },
    ExpectedSecret(Ty),
}

impl Jpi5Error {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::PolyRecursion { .. } => E_TYP_POLY_RECURSION,
            Self::SecretExposeCps { .. } => E_SEC_EXPOSE_CPS,
            Self::SecretLeak { .. } => E_SEC_FORBIDDEN_IMPL,
            Self::CapabilityViolation(v) => v.code,
            _ => E_TYP_AMBIGUOUS,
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
            Self::ArityMismatch { expected, found } => write!(
                f,
                "arity mismatch: expected {expected} argument(s), found {found}"
            ),
            Self::NotCallable(ty) => write!(f, "type `{ty}` is not callable"),
            Self::SecretLeak { context, ty } => {
                write!(f, "secret non-leakage violation in {context}: `{ty}`")
            }
            Self::SecretExposeCps { effect } => write!(
                f,
                "[{E_SEC_EXPOSE_CPS}] CPS/persisted effect `{effect}` forbidden inside expose_scoped"
            ),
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

const M_LIN: u8 = 1;
const M_ARENA: u8 = 2;
const M_IMUT: u8 = 4;
const M_PTR: u8 = 8;
const M_FROZ: u8 = 16;
const M_NCOPY: u8 = 32;

const fn nom_mods(bits: u8) -> TypeModifiers {
    TypeModifiers {
        has_linear: bits & M_LIN != 0,
        has_arena: bits & M_ARENA != 0,
        has_interior_mut: bits & M_IMUT != 0,
        has_finalizer: false,
        is_secret: false,
        is_ptr_int: bits & M_PTR != 0,
        is_frozen_view: bits & M_FROZ != 0,
        non_copy: bits & M_NCOPY != 0,
    }
}

const BUILTIN_NOMINALS: &[(&str, u8)] = &[
    ("PtrInt", M_PTR),
    ("FrozenView", M_FROZ),
    ("BufLease", M_LIN),
    ("Cell", M_IMUT | M_NCOPY),
    ("Atomic", M_IMUT | M_NCOPY),
    ("Mutex", M_IMUT | M_NCOPY),
    ("Arena", M_ARENA | M_NCOPY),
];

/// Unified $\mathbf{JPI}_5$ bidirectional Hindley-Milner + refinement + capability solver.
#[derive(Debug, Clone)]
pub struct Jpi5Solver {
    uf: UnionFind,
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
    #[must_use]
    pub fn new() -> Self {
        Self {
            uf: UnionFind::default(),
            subst: BTreeMap::new(),
            var_caps: BTreeMap::new(),
            nominal_modifiers: BUILTIN_NOMINALS
                .iter()
                .map(|&(n, b)| (n.to_owned(), nom_mods(b)))
                .collect(),
            refinements: BTreeMap::new(),
            poly_rec_stacks: BTreeMap::new(),
            max_poly_rec_depth: DEFAULT_MAX_POLY_REC_DEPTH,
        }
    }

    #[must_use]
    pub const fn with_max_poly_rec_depth(mut self, max_depth: usize) -> Self {
        self.max_poly_rec_depth = max_depth;
        self
    }
    pub fn register_nominal_modifiers(&mut self, name: impl Into<String>, mods: TypeModifiers) {
        self.nominal_modifiers.insert(name.into(), mods);
    }
    fn ensure_var(&mut self, var: u32) {
        while self.uf.len() <= var as usize {
            self.uf.push();
        }
    }
    pub fn fresh_var(&mut self) -> Ty {
        Ty::Var(self.uf.push())
    }

    pub fn fresh_var_with_caps(&mut self, required: CapMask) -> Ty {
        let id = self.uf.push();
        if required.bits() != 0 {
            self.var_caps.insert(id, required);
        }
        Ty::Var(id)
    }

    pub fn require_var_caps(&mut self, var: u32, required: CapMask) -> Result<(), Jpi5Error> {
        match self.resolve(&Ty::Var(var)) {
            Ty::Var(v) => {
                let merged = self
                    .var_caps
                    .get(&v)
                    .copied()
                    .unwrap_or(CapMask::EMPTY)
                    .join(required);
                self.var_caps.insert(v, merged);
                Ok(())
            }
            resolved => self.check_type_caps(&resolved, required),
        }
    }

    #[must_use]
    pub fn resolve(&self, ty: &Ty) -> Ty {
        ty.map_vars(&mut |v| {
            let root = self.uf.find_const(v);
            self.subst
                .get(&root)
                .map_or(Ty::Var(root), |bound| self.resolve(bound))
        })
    }

    #[must_use]
    pub fn occurs(&self, var: u32, ty: &Ty) -> bool {
        self.resolve(ty)
            .free_vars()
            .contains(&self.uf.find_const(var))
    }

    fn unify_slice(&mut self, lhs: &[Ty], rhs: &[Ty]) -> Result<(), Jpi5Error> {
        if lhs.len() != rhs.len() {
            return Err(Jpi5Error::ArityMismatch {
                expected: lhs.len(),
                found: rhs.len(),
            });
        }
        for (x, y) in lhs.iter().zip(rhs.iter()) {
            self.unify(x, y)?;
        }
        Ok(())
    }

    pub fn unify(&mut self, lhs: &Ty, rhs: &Ty) -> Result<(), Jpi5Error> {
        let (a, b) = (self.resolve(lhs), self.resolve(rhs));
        if a == b {
            return Ok(());
        }
        match (a, b) {
            (Ty::Never, _) | (_, Ty::Never) => Ok(()),
            (Ty::Var(v), other) | (other, Ty::Var(v)) => self.bind_var(v, other),
            (Ty::Secret(i1), Ty::Secret(i2)) => self.unify(&i1, &i2),
            (s @ Ty::Secret(_), other) | (other, s @ Ty::Secret(_)) => Err(Jpi5Error::SecretLeak {
                context: format!("cannot unify `{s}` with non-secret `{other}`"),
                ty: s,
            }),
            (Ty::Named(n1, a1), Ty::Named(n2, a2)) if n1 != n2 => Err(Jpi5Error::TypeMismatch {
                expected: Ty::Named(n1, a1),
                found: Ty::Named(n2, a2),
            }),
            (Ty::Named(_, a1), Ty::Named(_, a2)) | (Ty::Tuple(a1), Ty::Tuple(a2)) => {
                self.unify_slice(&a1, &a2)
            }
            (Ty::Fn(p1, r1, mut s1), Ty::Fn(p2, r2, mut s2)) => {
                self.unify_slice(&p1, &p2)?;
                self.unify(&r1, &r2)?;
                dedup_effects(&mut s1);
                dedup_effects(&mut s2);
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
        self.ensure_var(var);
        let r_var = self.uf.find(var);
        if let Ty::Var(other_v) = ty {
            self.ensure_var(other_v);
            let r_other = self.uf.find(other_v);
            if r_var == r_other {
                return Ok(());
            }
            let merged = self
                .var_caps
                .remove(&r_var)
                .unwrap_or(CapMask::EMPTY)
                .join(self.var_caps.remove(&r_other).unwrap_or(CapMask::EMPTY));
            let root = self.uf.union(r_var, r_other);
            if merged.bits() != 0 {
                self.var_caps.insert(root, merged);
            }
            return Ok(());
        }
        if self.occurs(r_var, &ty) {
            return Err(Jpi5Error::OccursCheck { var: r_var, ty });
        }
        if let Some(req) = self.var_caps.get(&r_var).copied() {
            self.check_type_caps(&ty, req)?;
        }
        self.subst.insert(r_var, ty);
        Ok(())
    }

    #[must_use]
    pub fn infer_caps(&self, ty: &Ty) -> CapMask {
        match self.resolve(ty) {
            Ty::Unit | Ty::Bool | Ty::I64 | Ty::U64 | Ty::F64 | Ty::Decimal(_) | Ty::Never => {
                CapMask::ALL
            }
            Ty::Str => CapMask::SEND | CapMask::CODEC | CapMask::PERSISTED | CapMask::PURE_FROZEN,
            Ty::Secret(inner) => derive_struct_caps(
                &[self.infer_caps(&inner)],
                &[],
                TypeModifiers {
                    is_secret: true,
                    ..TypeModifiers::default()
                },
            ),
            Ty::Tuple(elems) => derive_struct_caps(
                &elems.iter().map(|e| self.infer_caps(e)).collect::<Vec<_>>(),
                &[],
                TypeModifiers::default(),
            ),
            Ty::Named(name, args) => derive_struct_caps(
                &[],
                &args.iter().map(|a| self.infer_caps(a)).collect::<Vec<_>>(),
                self.nominal_modifiers
                    .get(&name)
                    .copied()
                    .unwrap_or_default(),
            ),
            Ty::Fn(_, _, _) => CapMask::COPY | CapMask::SEND | CapMask::PURE_FROZEN,
            Ty::Var(v) => self.var_caps.get(&v).copied().unwrap_or(CapMask::EMPTY),
        }
    }

    pub fn check_type_caps(&self, ty: &Ty, required: CapMask) -> Result<(), Jpi5Error> {
        let resolved = self.resolve(ty);
        if resolved.contains_secret() {
            CapLattice::check_secret_bound(&resolved.to_string(), required)
                .map_err(Jpi5Error::CapabilityViolation)?;
        }
        CapLattice::check_satisfies(&resolved.to_string(), self.infer_caps(&resolved), required)
            .map_err(Jpi5Error::CapabilityViolation)
    }

    #[must_use]
    pub fn generalize(&self, env: &TypeEnv, ty: &Ty) -> Scheme {
        let resolved = self.resolve(ty);
        let env_fvs: BTreeSet<u32> = env
            .free_vars()
            .into_iter()
            .flat_map(|v| self.resolve(&Ty::Var(v)).free_vars())
            .collect();
        let quantified: Vec<u32> = resolved
            .free_vars()
            .into_iter()
            .filter(|v| !env_fvs.contains(v))
            .collect();
        let required_caps = quantified
            .iter()
            .filter_map(|&q| self.var_caps.get(&q).map(|&c| (q, c)))
            .collect();
        Scheme {
            quantified,
            ty: resolved,
            required_caps,
            refinements: Vec::new(),
        }
    }

    pub fn instantiate(&mut self, scheme: &Scheme) -> Ty {
        let mapping: BTreeMap<u32, Ty> = scheme
            .quantified
            .iter()
            .map(|&q| {
                let fresh = match scheme.required_caps.get(&q) {
                    Some(&r) => self.fresh_var_with_caps(r),
                    None => self.fresh_var(),
                };
                (q, fresh)
            })
            .collect();
        scheme
            .ty
            .map_vars(&mut |v| mapping.get(&v).cloned().unwrap_or(Ty::Var(v)))
    }

    pub fn attach_when(
        &mut self,
        symbol: impl Into<String>,
        pred: RefinementPred,
    ) -> Result<(), Jpi5Error> {
        let sym = symbol.into();
        self.refinements.entry(sym.clone()).or_default().push(pred);
        self.check_refinement_consistency(&sym)
    }

    #[must_use]
    pub fn refinements_for(&self, symbol: &str) -> &[RefinementPred] {
        self.refinements.get(symbol).map_or(&[], Vec::as_slice)
    }

    pub fn check_refinement_consistency(&self, symbol: &str) -> Result<(), Jpi5Error> {
        let Some(preds) = self.refinements.get(symbol) else {
            return Ok(());
        };
        refinement_bounds_i64(symbol, preds)
            .map(|_| ())
            .map_err(|(l, u)| Jpi5Error::RefinementContradiction {
                symbol: symbol.to_owned(),
                detail: format!("unsatisfiable integer bounds: lower {l} > upper {u}"),
            })
    }

    pub fn enter_poly_instantiation(
        &mut self,
        fn_name: &str,
        type_args: &[Ty],
    ) -> Result<(), Jpi5Error> {
        let max_depth = type_args
            .iter()
            .map(|t| self.resolve(t).structural_depth())
            .max()
            .unwrap_or(0);
        let stack = self.poly_rec_stacks.entry(fn_name.to_owned()).or_default();
        let next = stack.len() + 1;
        let growing = stack.len() >= 3
            && stack.windows(2).all(|w| w[1] > w[0])
            && stack.last().is_some_and(|&p| max_depth > p);
        if next > self.max_poly_rec_depth || growing {
            return Err(Jpi5Error::PolyRecursion {
                fn_name: fn_name.to_owned(),
                depth: next,
                max_depth: self.max_poly_rec_depth,
            });
        }
        stack.push(max_depth);
        Ok(())
    }

    pub fn exit_poly_instantiation(&mut self, fn_name: &str) {
        if let Some(stack) = self.poly_rec_stacks.get_mut(fn_name) {
            stack.pop();
            if stack.is_empty() {
                self.poly_rec_stacks.remove(fn_name);
            }
        }
    }

    pub fn infer(&mut self, env: &TypeEnv, expr: &Expr) -> Result<Inferred, Jpi5Error> {
        self.infer_inner(env, expr, false)
    }
    pub fn check(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        expected: &Ty,
    ) -> Result<Inferred, Jpi5Error> {
        self.check_inner(env, expr, expected, false)
    }
    pub fn infer_zero_tax_principal(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
    ) -> Result<PrincipalJudgment, Jpi5Error> {
        infer_zero_tax_principal(self, env, expr)
    }

    fn infer_list(
        &mut self,
        env: &TypeEnv,
        exprs: &[Expr],
        pc_secret: bool,
    ) -> Result<(Vec<Ty>, Vec<String>, bool), Jpi5Error> {
        let (mut tys, mut effs, mut tainted) =
            (Vec::with_capacity(exprs.len()), Vec::new(), pc_secret);
        for e in exprs {
            let inf = self.infer_inner(env, e, pc_secret)?;
            tys.push(inf.ty);
            effs.extend(inf.effects);
            tainted |= inf.pc_secret;
        }
        Ok((tys, effs, tainted))
    }

    fn infer_inner(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        pc_secret: bool,
    ) -> Result<Inferred, Jpi5Error> {
        if let Some(ty) = lit_ty(expr) {
            return Ok(self.mk_inferred(ty, Vec::new(), Vec::new(), pc_secret));
        }
        match expr {
            Expr::Var(name) => {
                let scheme = env
                    .get(name)
                    .ok_or_else(|| Jpi5Error::UnboundVariable(name.clone()))?
                    .clone();
                let ty = self.instantiate(&scheme);
                Ok(self.mk_inferred(
                    ty,
                    Vec::new(),
                    self.refinements_for(name).to_vec(),
                    pc_secret,
                ))
            }
            Expr::Tuple(elems) => {
                let (tys, mut effs, tainted) = self.infer_list(env, elems, pc_secret)?;
                dedup_effects(&mut effs);
                Ok(self.mk_inferred(Ty::Tuple(tys), effs, Vec::new(), tainted))
            }
            Expr::Lam {
                params,
                body,
                effects,
            } => {
                let mut body_env = env.clone();
                let param_tys: Vec<Ty> = params
                    .iter()
                    .map(|(name, ann)| {
                        let pty = ann.clone().unwrap_or_else(|| self.fresh_var());
                        body_env.insert(name.clone(), Scheme::mono(pty.clone()));
                        pty
                    })
                    .collect();
                let body_inf = self.infer_inner(&body_env, body, pc_secret)?;
                let mut all_effs = effects.clone();
                merge_effects(&mut all_effs, body_inf.effects);
                let fn_ty = Ty::Fn(
                    param_tys.into_iter().map(|t| self.resolve(&t)).collect(),
                    Box::new(self.resolve(&body_inf.ty)),
                    all_effs,
                );
                Ok(self.mk_inferred(fn_ty, Vec::new(), Vec::new(), pc_secret))
            }
            Expr::App { callee, args } => {
                let callee_inf = self.infer_inner(env, callee, pc_secret)?;
                let (arg_tys, arg_effs, arg_tainted) = self.infer_list(env, args, pc_secret)?;
                let mut effs = callee_inf.effects;
                effs.extend(arg_effs);
                let tainted = pc_secret | callee_inf.pc_secret | arg_tainted;
                let ret_var = self.fresh_var();
                match self.resolve(&callee_inf.ty) {
                    Ty::Fn(param_tys, ret_ty, fn_effs) => {
                        self.unify_slice(&param_tys, &arg_tys)?;
                        merge_effects(&mut effs, fn_effs);
                        Ok(self.mk_inferred(self.resolve(&ret_ty), effs, Vec::new(), tainted))
                    }
                    callee_var @ Ty::Var(_) => {
                        self.unify(
                            &callee_var,
                            &Ty::Fn(arg_tys, Box::new(ret_var.clone()), Vec::new()),
                        )?;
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
                    Some(exp) => self.check_inner(env, value, exp, pc_secret)?,
                    None => self.infer_inner(env, value, pc_secret)?,
                };
                for pred in when_preds {
                    self.attach_when(name.clone(), pred.clone())?;
                }
                let mut scheme = self.generalize(env, &val_inf.ty);
                scheme.refinements = when_preds.clone();
                let mut body_inf = self.infer_inner(
                    &env.extend(name.clone(), scheme),
                    body,
                    pc_secret | val_inf.pc_secret,
                )?;
                merge_effects(&mut body_inf.effects, val_inf.effects);
                Ok(body_inf)
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let cond_inf = self.check_inner(env, cond, &Ty::Bool, pc_secret)?;
                let branch_sec = pc_secret | cond_inf.pc_secret | cond_inf.ty.contains_secret();
                let then_inf = self.infer_inner(env, then_branch, branch_sec)?;
                let else_inf = self.check_inner(env, else_branch, &then_inf.ty, branch_sec)?;
                let mut effs = cond_inf.effects;
                effs.extend(then_inf.effects);
                merge_effects(&mut effs, else_inf.effects);
                Ok(self.mk_inferred(
                    self.resolve(&then_inf.ty),
                    effs,
                    Vec::new(),
                    branch_sec | then_inf.pc_secret | else_inf.pc_secret,
                ))
            }
            Expr::WrapSecret(inner) => {
                let inf = self.infer_inner(env, inner, pc_secret)?;
                Ok(self.mk_inferred(
                    Ty::Secret(Box::new(self.resolve(&inf.ty))),
                    inf.effects,
                    Vec::new(),
                    true,
                ))
            }
            Expr::ExposeScoped {
                secret,
                param,
                body,
            } => {
                let sec_inf = self.infer_inner(env, secret, pc_secret)?;
                let Ty::Secret(inner_box) = self.resolve(&sec_inf.ty) else {
                    return Err(Jpi5Error::ExpectedSecret(self.resolve(&sec_inf.ty)));
                };
                let inner_ty = *inner_box;
                let body_inf = self.infer_inner(
                    &env.extend(param.clone(), Scheme::mono(inner_ty.clone())),
                    body,
                    true,
                )?;
                if let Some(eff) = body_inf
                    .effects
                    .iter()
                    .find(|e| is_cps_or_persist_effect(e))
                {
                    return Err(Jpi5Error::SecretExposeCps {
                        effect: eff.clone(),
                    });
                }
                let out_ty = self.resolve(&body_inf.ty);
                if out_ty == inner_ty && !matches!(out_ty, Ty::Unit | Ty::Secret(_)) {
                    return Err(Jpi5Error::SecretLeak {
                        context:
                            "expose_scoped return value cannot leak unwrapped secret plaintext"
                                .to_owned(),
                        ty: out_ty,
                    });
                }
                let mut effs = sec_inf.effects;
                merge_effects(&mut effs, body_inf.effects);
                Ok(self.mk_inferred(out_ty, effs, Vec::new(), true))
            }
            Expr::Ann { expr: inner, ty } => self.check_inner(env, inner, ty, pc_secret),
            _ => unreachable!("handled by lit_ty"),
        }
    }

    fn check_inner(
        &mut self,
        env: &TypeEnv,
        expr: &Expr,
        expected: &Ty,
        pc_secret: bool,
    ) -> Result<Inferred, Jpi5Error> {
        let exp_res = self.resolve(expected);
        if let (
            Expr::Lam {
                params,
                body,
                effects,
            },
            Ty::Fn(exp_p, exp_r, exp_e),
        ) = (expr, &exp_res)
        {
            if params.len() != exp_p.len() {
                return Err(Jpi5Error::ArityMismatch {
                    expected: exp_p.len(),
                    found: params.len(),
                });
            }
            let mut body_env = env.clone();
            for ((name, ann), ep) in params.iter().zip(exp_p.iter()) {
                if let Some(a) = ann {
                    self.unify(a, ep)?;
                }
                body_env.insert(name.clone(), Scheme::mono(self.resolve(ep)));
            }
            let body_inf = self.check_inner(&body_env, body, exp_r, pc_secret)?;
            let mut all_effs = effects.clone();
            merge_effects(&mut all_effs, body_inf.effects);
            let mut want_effs = exp_e.clone();
            dedup_effects(&mut want_effs);
            if all_effs != want_effs {
                return Err(Jpi5Error::TypeMismatch {
                    expected: exp_res.clone(),
                    found: Ty::Fn(exp_p.clone(), Box::new(body_inf.ty), all_effs),
                });
            }
            return Ok(self.mk_inferred(self.resolve(&exp_res), Vec::new(), Vec::new(), pc_secret));
        }
        let inf = self.infer_inner(env, expr, pc_secret)?;
        self.unify(&exp_res, &inf.ty)?;
        Ok(self.mk_inferred(
            self.resolve(&exp_res),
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
        Inferred {
            caps: self.infer_caps(&resolved),
            ty: resolved,
            effects,
            refinements,
            pc_secret,
        }
    }

    #[must_use]
    pub fn canonicalize(&self, item: &str, type_args: &[Ty]) -> CanonicalPair {
        let (mut alpha_map, mut next_alpha) = (BTreeMap::new(), 0u32);
        let (mut canonical_args, mut shape_parts) = (
            Vec::with_capacity(type_args.len()),
            Vec::with_capacity(type_args.len()),
        );
        for arg in type_args {
            let resolved = self.resolve(arg);
            canonical_args.push(canonical_ty_string(
                &resolved,
                &mut alpha_map,
                &mut next_alpha,
            ));
            shape_parts.push(shape_ty_string(&resolved));
        }
        let mono_digest = hash_len_prefixed(
            b"GIFT-MONO-KEY-V1:",
            std::iter::once(item).chain(canonical_args.iter().map(String::as_str)),
        );
        let shape_sig = format!("({})", shape_parts.join(","));
        let shape_digest =
            hash_len_prefixed(b"GIFT-SHAPE-KEY-V1:", std::iter::once(shape_sig.as_str()));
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

/// Zero-Proof-Tax Principal Inference ($\lambda_{\mathrm{GUA}}$): unifies HM principal types,
/// `{0, 1, ω}` multiplicity grades, `ClosedInterval` refinement bounds, and AARA fuel potential.
pub fn infer_zero_tax_principal(
    solver: &mut Jpi5Solver,
    env: &TypeEnv,
    expr: &Expr,
) -> Result<PrincipalJudgment, Jpi5Error> {
    let inferred = solver.infer(env, expr)?;
    let mut ctx = PrincipalCtx {
        solver,
        var_intervals: BTreeMap::new(),
        recorded_mults: BTreeMap::new(),
        has_annotation: false,
    };
    let (expr_mult, usage, interval, fuel_potential) = ctx.analyze(expr);
    let multiplicity = usage.values().copied().fold(expr_mult, Multiplicity::join);
    let mut var_multiplicities = ctx.recorded_mults;
    merge_usage(&mut var_multiplicities, usage, Multiplicity::join);
    Ok(PrincipalJudgment {
        ty: inferred.ty,
        caps: inferred.caps,
        effects: inferred.effects,
        refinements: inferred.refinements,
        pc_secret: inferred.pc_secret,
        multiplicity,
        var_multiplicities,
        interval,
        fuel_potential,
        zero_annotations: !ctx.has_annotation,
    })
}

struct PrincipalCtx<'a> {
    solver: &'a Jpi5Solver,
    var_intervals: BTreeMap<String, ClosedInterval>,
    recorded_mults: BTreeMap<String, Multiplicity>,
    has_annotation: bool,
}

impl PrincipalCtx<'_> {
    fn analyze_many(
        &mut self,
        exprs: &[Expr],
    ) -> (Multiplicity, BTreeMap<String, Multiplicity>, u64) {
        let (mut mult, mut usage, mut fuel) = (Multiplicity::Zero, BTreeMap::new(), 0u64);
        for e in exprs {
            let (em, eu, _, ef) = self.analyze(e);
            mult = mult.join(em);
            merge_usage(&mut usage, eu, Multiplicity::add);
            fuel = fuel.saturating_add(ef);
        }
        (mult, usage, fuel)
    }

    fn bind_and_analyze(
        &mut self,
        name: &str,
        iv: ClosedInterval,
        body: &Expr,
    ) -> (
        Multiplicity,
        Multiplicity,
        BTreeMap<String, Multiplicity>,
        ClosedInterval,
        u64,
    ) {
        let prev = self.var_intervals.insert(name.to_owned(), iv);
        let (bm, mut bu, bi, bf) = self.analyze(body);
        restore_interval(&mut self.var_intervals, name.to_owned(), prev);
        let pm = bu.remove(name).unwrap_or(Multiplicity::Zero);
        self.recorded_mults.insert(name.to_owned(), pm);
        (pm, bm, bu, bi, bf)
    }

    fn analyze(
        &mut self,
        expr: &Expr,
    ) -> (
        Multiplicity,
        BTreeMap<String, Multiplicity>,
        ClosedInterval,
        u64,
    ) {
        match expr {
            Expr::LitUnit => (
                Multiplicity::Zero,
                BTreeMap::new(),
                ClosedInterval::singleton(0),
                1,
            ),
            Expr::LitBool(b) => (
                Multiplicity::One,
                BTreeMap::new(),
                ClosedInterval::singleton(i128::from(*b)),
                1,
            ),
            Expr::LitI64(n) => (
                Multiplicity::One,
                BTreeMap::new(),
                ClosedInterval::singleton(i128::from(*n)),
                1,
            ),
            Expr::LitU64(n) => (
                Multiplicity::One,
                BTreeMap::new(),
                ClosedInterval::singleton(i128::from(*n)),
                1,
            ),
            Expr::LitF64(_) | Expr::LitDecimal { .. } | Expr::LitStr(_) => {
                (Multiplicity::One, BTreeMap::new(), ClosedInterval::Top, 1)
            }
            Expr::Var(name) => {
                let bound_iv = self
                    .var_intervals
                    .get(name)
                    .copied()
                    .unwrap_or(ClosedInterval::Top);
                let ref_iv = preds_to_interval(name, self.solver.refinements_for(name));
                (
                    Multiplicity::One,
                    BTreeMap::from([(name.clone(), Multiplicity::One)]),
                    intersect_intervals(bound_iv, ref_iv),
                    1,
                )
            }
            Expr::Tuple(elems) => {
                let (mult, usage, fuel) = self.analyze_many(elems);
                (mult, usage, ClosedInterval::Top, 1u64.saturating_add(fuel))
            }
            Expr::Lam { params, body, .. } => {
                self.has_annotation |= params.iter().any(|(_, ann)| ann.is_some());
                let saved: Vec<_> = params
                    .iter()
                    .map(|(p, _)| {
                        (
                            p.clone(),
                            self.var_intervals.insert(p.clone(), ClosedInterval::Top),
                        )
                    })
                    .collect();
                let (body_mult, mut body_usage, body_iv, body_fuel) = self.analyze(body);
                for (p, prev) in saved {
                    restore_interval(&mut self.var_intervals, p, prev);
                }
                let mut param_mult = if params.is_empty() {
                    body_mult
                } else {
                    Multiplicity::Zero
                };
                for (p, _) in params {
                    let pm = body_usage.remove(p).unwrap_or(Multiplicity::Zero);
                    self.recorded_mults.insert(p.clone(), pm);
                    param_mult = param_mult.join(pm);
                }
                (
                    param_mult,
                    body_usage,
                    body_iv,
                    1u64.saturating_add(body_fuel),
                )
            }
            Expr::App { callee, args } => {
                let (cm, mut usage, _, cf) = self.analyze(callee);
                let (am, au, af) = self.analyze_many(args);
                merge_usage(&mut usage, au, Multiplicity::add);
                (
                    cm.join(am),
                    usage,
                    ClosedInterval::Top,
                    1u64.saturating_add(cf).saturating_add(af),
                )
            }
            Expr::Let {
                name,
                ann,
                when_preds,
                value,
                body,
            } => {
                self.has_annotation |= ann.is_some();
                let (_, val_usage, val_iv, val_fuel) = self.analyze(value);
                let narrowed = intersect_intervals(val_iv, preds_to_interval(name, when_preds));
                let (bound_mult, body_mult, mut body_usage, body_iv, body_fuel) =
                    self.bind_and_analyze(name, narrowed, body);
                merge_usage(
                    &mut body_usage,
                    val_usage.into_iter().filter_map(|(k, v)| {
                        let s = bound_mult.mul(v);
                        (s != Multiplicity::Zero).then_some((k, s))
                    }),
                    Multiplicity::add,
                );
                (
                    bound_mult.join(body_mult),
                    body_usage,
                    body_iv,
                    1u64.saturating_add(val_fuel).saturating_add(body_fuel),
                )
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let (cm, mut usage, _, cf) = self.analyze(cond);
                let (tm, mut bu, ti, tf) = self.analyze(then_branch);
                let (em, eu, ei, ef) = self.analyze(else_branch);
                merge_usage(&mut bu, eu, Multiplicity::join);
                merge_usage(&mut usage, bu, Multiplicity::add);
                (
                    cm.join(tm.join(em)),
                    usage,
                    ti.join(&ei),
                    1u64.saturating_add(cf).saturating_add(tf.max(ef)),
                )
            }
            Expr::WrapSecret(inner) => {
                let (m, u, _, f) = self.analyze(inner);
                (m, u, ClosedInterval::Top, 1u64.saturating_add(f))
            }
            Expr::ExposeScoped {
                secret,
                param,
                body,
            } => {
                let (sm, mut usage, _, sf) = self.analyze(secret);
                let (pm, bm, bu, _, bf) = self.bind_and_analyze(param, ClosedInterval::Top, body);
                merge_usage(&mut usage, bu, Multiplicity::add);
                (
                    sm.join(bm).join(pm),
                    usage,
                    ClosedInterval::Top,
                    1u64.saturating_add(sf).saturating_add(bf),
                )
            }
            Expr::Ann { expr: inner, .. } => {
                self.has_annotation = true;
                self.analyze(inner)
            }
        }
    }
}

fn lit_ty(expr: &Expr) -> Option<Ty> {
    Some(match expr {
        Expr::LitUnit => Ty::Unit,
        Expr::LitBool(_) => Ty::Bool,
        Expr::LitI64(_) => Ty::I64,
        Expr::LitU64(_) => Ty::U64,
        Expr::LitF64(_) => Ty::F64,
        Expr::LitDecimal { scale } => Ty::Decimal(*scale),
        Expr::LitStr(_) => Ty::Str,
        _ => return None,
    })
}

fn hash_len_prefixed<'a>(tag: &[u8], parts: impl IntoIterator<Item = &'a str>) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(tag);
    for p in parts {
        h.update_len_prefixed(p.as_bytes());
    }
    h.finalize()
}

fn merge_usage(
    dst: &mut BTreeMap<String, Multiplicity>,
    src: impl IntoIterator<Item = (String, Multiplicity)>,
    f: fn(Multiplicity, Multiplicity) -> Multiplicity,
) {
    for (k, v) in src {
        dst.entry(k).and_modify(|c| *c = f(*c, v)).or_insert(v);
    }
}

fn restore_interval(
    map: &mut BTreeMap<String, ClosedInterval>,
    key: String,
    prev: Option<ClosedInterval>,
) {
    if let Some(iv) = prev {
        map.insert(key, iv);
    } else {
        map.remove(&key);
    }
}

fn refinement_bounds_i64(
    symbol: &str,
    preds: &[RefinementPred],
) -> Result<(Option<i64>, Option<i64>), (i64, i64)> {
    let (mut lo, mut hi): (Option<i64>, Option<i64>) = (None, None);
    for p in preds.iter().filter(|p| p.lhs == symbol) {
        if let RefinementTerm::IntConst(c) = p.rhs {
            let (nl, nh) = match p.op {
                RefinementOp::Eq => (Some(c), Some(c)),
                RefinementOp::Ge => (Some(c), None),
                RefinementOp::Gt => (Some(c.saturating_add(1)), None),
                RefinementOp::Le => (None, Some(c)),
                RefinementOp::Lt => (None, Some(c.saturating_sub(1))),
                RefinementOp::Ne => (None, None),
            };
            if let Some(v) = nl {
                lo = Some(lo.map_or(v, |l| l.max(v)));
            }
            if let Some(v) = nh {
                hi = Some(hi.map_or(v, |u| u.min(v)));
            }
        }
    }
    if let (Some(l), Some(u)) = (lo, hi)
        && l > u
    {
        return Err((l, u));
    }
    Ok((lo, hi))
}

fn preds_to_interval(symbol: &str, preds: &[RefinementPred]) -> ClosedInterval {
    match refinement_bounds_i64(symbol, preds) {
        Err(_) => ClosedInterval::Bottom,
        Ok((None, None)) => ClosedInterval::Top,
        Ok((lo, hi)) => ClosedInterval::range(
            i128::from(lo.unwrap_or(i64::MIN)),
            i128::from(hi.unwrap_or(i64::MAX)),
        ),
    }
}

const fn intersect_intervals(a: ClosedInterval, b: ClosedInterval) -> ClosedInterval {
    match (a, b) {
        (ClosedInterval::Bottom, _) | (_, ClosedInterval::Bottom) => ClosedInterval::Bottom,
        (ClosedInterval::Top, x) | (x, ClosedInterval::Top) => x,
        (ClosedInterval::Range(a0, a1), ClosedInterval::Range(b0, b1)) => {
            ClosedInterval::range(if a0 > b0 { a0 } else { b0 }, if a1 < b1 { a1 } else { b1 })
        }
    }
}

fn dedup_effects(effs: &mut Vec<String>) {
    effs.sort();
    effs.dedup();
}
fn merge_effects(dst: &mut Vec<String>, extra: Vec<String>) {
    dst.extend(extra);
    dedup_effects(dst);
}
fn is_cps_or_persist_effect(eff: &str) -> bool {
    matches!(
        eff,
        "Cps" | "CPS" | "Persist" | "Persisted" | "Yield" | "Snapshot"
    )
}
fn join_mapped<T>(items: &[T], mut f: impl FnMut(&T) -> String) -> String {
    items.iter().map(&mut f).collect::<Vec<_>>().join(",")
}

fn canonical_ty_string(
    ty: &Ty,
    alpha_map: &mut BTreeMap<u32, u32>,
    next_alpha: &mut u32,
) -> String {
    match ty {
        Ty::Unit => "Unit".into(),
        Ty::Bool => "Bool".into(),
        Ty::I64 => "I64".into(),
        Ty::U64 => "U64".into(),
        Ty::F64 => "F64".into(),
        Ty::Decimal(s) => format!("Decimal<{s}>"),
        Ty::Str => "Str".into(),
        Ty::Never => "Never".into(),
        Ty::Var(v) => format!(
            "?{}",
            *alpha_map.entry(*v).or_insert_with(|| {
                let id = *next_alpha;
                *next_alpha += 1;
                id
            })
        ),
        Ty::Secret(i) => format!("Secret<{}>", canonical_ty_string(i, alpha_map, next_alpha)),
        Ty::Named(n, a) if a.is_empty() => n.clone(),
        Ty::Named(n, a) => format!(
            "{n}<{}>",
            join_mapped(a, |t| canonical_ty_string(t, alpha_map, next_alpha))
        ),
        Ty::Tuple(e) => format!(
            "({})",
            join_mapped(e, |t| canonical_ty_string(t, alpha_map, next_alpha))
        ),
        Ty::Fn(p, r, e) => {
            let p_str = join_mapped(p, |t| canonical_ty_string(t, alpha_map, next_alpha));
            let r_str = canonical_ty_string(r, alpha_map, next_alpha);
            let mut sorted = e.clone();
            dedup_effects(&mut sorted);
            format!("fn({p_str})->{r_str}[{}]", sorted.join(","))
        }
    }
}

fn shape_ty_string(ty: &Ty) -> String {
    match ty {
        Ty::Unit | Ty::Never => "ZST".into(),
        Ty::Bool => "B8".into(),
        Ty::I64 | Ty::U64 | Ty::F64 => "W64".into(),
        Ty::Decimal(_) => "W128".into(),
        Ty::Str => "SLICE_PTR".into(),
        Ty::Var(_) => "OPAQUE".into(),
        Ty::Secret(i) => format!("CT({})", shape_ty_string(i)),
        Ty::Fn(_, _, _) => "FN_PTR".into(),
        Ty::Tuple(e) => format!("TUP({})", join_mapped(e, shape_ty_string)),
        Ty::Named(n, _) if matches!(n.as_str(), "Box" | "View" | "FrozenView") => "PTR".into(),
        Ty::Named(n, a) if a.is_empty() => format!("NOM({n})"),
        Ty::Named(n, a) => format!("NOM({n};{})", join_mapped(a, shape_ty_string)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str) -> Expr {
        Expr::Var(name.to_owned())
    }
    fn lam(params: &[&str], body: Expr) -> Expr {
        Expr::Lam {
            params: params.iter().map(|&p| (p.to_owned(), None)).collect(),
            body: Box::new(body),
            effects: Vec::new(),
        }
    }
    fn app(callee: Expr, args: Vec<Expr>) -> Expr {
        Expr::App {
            callee: Box::new(callee),
            args,
        }
    }
    fn let_e(name: &str, when_preds: Vec<RefinementPred>, value: Expr, body: Expr) -> Expr {
        Expr::Let {
            name: name.to_owned(),
            ann: None,
            when_preds,
            value: Box::new(value),
            body: Box::new(body),
        }
    }

    #[test]
    fn hm_inference_and_generic_instantiation() {
        let mut solver = Jpi5Solver::new();
        let expr = let_e(
            "id",
            Vec::new(),
            lam(&["x"], var("x")),
            Expr::Tuple(vec![
                app(var("id"), vec![Expr::LitI64(42)]),
                app(var("id"), vec![Expr::LitBool(true)]),
            ]),
        );
        let inf = solver
            .infer(&TypeEnv::new(), &expr)
            .expect("HM let-polymorphism");
        assert_eq!(
            (inf.ty, inf.caps),
            (Ty::Tuple(vec![Ty::I64, Ty::Bool]), CapMask::ALL)
        );
    }

    #[test]
    fn occurs_check_rejects_infinite_type() {
        let mut solver = Jpi5Solver::new();
        let v = solver.fresh_var();
        let rec = Ty::Fn(vec![v.clone()], Box::new(Ty::I64), Vec::new());
        assert!(matches!(
            solver.unify(&v, &rec),
            Err(Jpi5Error::OccursCheck { var: 0, .. })
        ));
        assert!(matches!(
            solver.infer(&TypeEnv::new(), &lam(&["x"], app(var("x"), vec![var("x")]))),
            Err(Jpi5Error::OccursCheck { .. })
        ));
    }

    #[test]
    fn secret_non_leakage_and_expose_scoped_gate() {
        let mut solver = Jpi5Solver::new();
        let sec_i64 = Ty::Secret(Box::new(Ty::I64));
        let leak_err = solver.unify(&sec_i64, &Ty::I64).expect_err("Secret leak");
        assert!(
            matches!(leak_err, Jpi5Error::SecretLeak { .. })
                && leak_err.code() == E_SEC_FORBIDDEN_IMPL
        );
        let pf_var = solver.fresh_var_with_caps(CapMask::PURE_FROZEN);
        assert_eq!(
            solver
                .unify(&pf_var, &sec_i64)
                .expect_err("PureFrozen")
                .code(),
            E_SEC_FORBIDDEN_IMPL
        );
        let env = TypeEnv::new().extend("key", Scheme::mono(sec_i64.clone()));
        let bad = Expr::ExposeScoped {
            secret: Box::new(var("key")),
            param: "plain".into(),
            body: Box::new(var("plain")),
        };
        assert!(matches!(
            solver.infer(&env, &bad),
            Err(Jpi5Error::SecretLeak { .. })
        ));
        let good = Expr::ExposeScoped {
            secret: Box::new(var("key")),
            param: "plain".into(),
            body: Box::new(Expr::WrapSecret(Box::new(var("plain")))),
        };
        let ok = solver
            .infer(&env, &good)
            .expect("re-wrapping inside expose_scoped");
        assert!(
            ok.ty == sec_i64 && ok.pc_secret && !ok.caps.is_pure_frozen() && !ok.caps.is_codec()
        );
    }

    #[test]
    fn monokey_and_shapekey_stability() {
        let mut solver = Jpi5Solver::new();
        let (v1, v2) = (solver.fresh_var(), solver.fresh_var());
        let (p1, p2) = (
            solver.canonicalize("std::vec::push", &[v1, Ty::I64]),
            solver.canonicalize("std::vec::push", &[v2, Ty::I64]),
        );
        assert_eq!((p1.mono, p1.shape), (p2.mono, p2.shape));
        let (m_i64, m_u64) = (
            solver.canonicalize("core::swap", &[Ty::I64]),
            solver.canonicalize("core::swap", &[Ty::U64]),
        );
        assert!(
            m_i64.mono != m_u64.mono
                && m_i64.shape == m_u64.shape
                && m_i64.shape.shape_sig == "(W64)"
        );
        let fn_a = Ty::Fn(
            vec![Ty::I64],
            Box::new(Ty::Unit),
            vec!["Net".into(), "Clock".into()],
        );
        let fn_b = Ty::Fn(
            vec![Ty::I64],
            Box::new(Ty::Unit),
            vec!["Clock".into(), "Net".into()],
        );
        assert_eq!(
            solver.canonicalize("run_task", &[fn_a]).mono,
            solver.canonicalize("run_task", &[fn_b]).mono
        );
    }

    #[test]
    fn poly_recursion_guard_and_when_refinements() {
        let mut solver = Jpi5Solver::new().with_max_poly_rec_depth(4);
        let mut cur = Ty::I64;
        for step in 0..4 {
            let res = solver.enter_poly_instantiation("grow", std::slice::from_ref(&cur));
            if step < 3 {
                assert!(res.is_ok());
            } else {
                assert_eq!(
                    res.expect_err("growing poly rec").code(),
                    E_TYP_POLY_RECURSION
                );
            }
            cur = Ty::Named("Box".into(), vec![cur]);
        }
        assert!(
            solver
                .attach_when(
                    "idx",
                    RefinementPred::new("idx", RefinementOp::Ge, RefinementTerm::IntConst(0))
                )
                .is_ok()
        );
        assert!(
            solver
                .attach_when(
                    "idx",
                    RefinementPred::new("idx", RefinementOp::Lt, RefinementTerm::IntConst(10))
                )
                .is_ok()
        );
        assert_eq!(solver.refinements_for("idx").len(), 2);
        assert!(matches!(
            solver.attach_when(
                "idx",
                RefinementPred::new("idx", RefinementOp::Gt, RefinementTerm::IntConst(20))
            ),
            Err(Jpi5Error::RefinementContradiction { .. })
        ));
    }

    #[test]
    fn zero_tax_principal_inference_pure_erased_linear_omega() {
        let (mut solver, env) = (Jpi5Solver::new(), TypeEnv::new());
        let pure_if = Expr::If {
            cond: Box::new(Expr::LitBool(true)),
            then_branch: Box::new(Expr::LitI64(10)),
            else_branch: Box::new(Expr::LitI64(42)),
        };
        let j_pure = infer_zero_tax_principal(&mut solver, &env, &pure_if).expect("pure if");
        assert!(
            j_pure.ty == Ty::I64
                && j_pure.effects.is_empty()
                && j_pure.zero_annotations
                && j_pure.interval == ClosedInterval::Range(10, 42)
                && j_pure.fuel_potential == 3
        );

        for (expr, var_name, mult, iv, fuel) in [
            (
                lam(&["ghost"], Expr::LitUnit),
                "ghost",
                Multiplicity::Zero,
                Some(ClosedInterval::singleton(0)),
                None,
            ),
            (lam(&["x"], var("x")), "x", Multiplicity::One, None, Some(2)),
            (
                lam(&["x"], Expr::Tuple(vec![var("x"), var("x")])),
                "x",
                Multiplicity::Omega,
                None,
                Some(4),
            ),
        ] {
            let j = infer_zero_tax_principal(&mut solver, &env, &expr).expect("lambda judgment");
            assert!(
                j.zero_annotations
                    && j.multiplicity == mult
                    && j.var_multiplicities.get(var_name) == Some(&mult)
            );
            if let Some(exp_iv) = iv {
                assert_eq!(j.interval, exp_iv);
            }
            if let Some(exp_f) = fuel {
                assert_eq!(j.fuel_potential, exp_f);
            }
        }

        let lease_env = TypeEnv::new().extend(
            "buf",
            Scheme::mono(Ty::Named("BufLease".into(), Vec::new())),
        );
        let j_lease =
            infer_zero_tax_principal(&mut solver, &lease_env, &var("buf")).expect("linear lease");
        assert!(j_lease.multiplicity == Multiplicity::One && !j_lease.caps.is_copy());

        let refined = let_e(
            "n",
            vec![
                RefinementPred::new("n", RefinementOp::Ge, RefinementTerm::IntConst(0)),
                RefinementPred::new("n", RefinementOp::Le, RefinementTerm::IntConst(100)),
            ],
            Expr::LitI64(25),
            var("n"),
        );
        let j_ref = infer_zero_tax_principal(&mut solver, &env, &refined).expect("refined let");
        assert!(
            j_ref.zero_annotations
                && j_ref.ty == Ty::I64
                && j_ref.multiplicity == Multiplicity::One
                && j_ref.interval == ClosedInterval::singleton(25)
                && j_ref.fuel_potential == 3
        );
    }
}
