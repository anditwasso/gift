// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Bidirectional Hindley-Milner Type Inference, Let-Polymorphism, and
//! Generic Struct/Enum Instantiation Engine for Gift v1.0.
//!
//! All collections use deterministic `BTreeMap` and `BTreeSet` structures
//! from `std::collections` with zero `unsafe` code.

const ERR_E_TYP_FIELD_MISSING: &str = "E-TYP-FIELD-MISSING";
const ERR_E_TYP_FIELD_UNKNOWN: &str = "E-TYP-FIELD-UNKNOWN";
const ERR_E_TYP_INFINITE_TYPE: &str = "E-TYP-INFINITE-TYPE";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNBOUND_VAR: &str = "E-TYP-UNBOUND-VAR";
const ERR_E_TYP_UNKNOWN_TYPE: &str = "E-TYP-UNKNOWN-TYPE";

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Core type representation for Gift v1.0 type inference.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ty {
    Int,
    Bool,
    Str,
    Decimal(u8),
    Unit,
    Var(u32),
    Fn {
        params: Vec<Ty>,
        ret: Box<Ty>,
        effects: BTreeSet<String>,
    },
    Named(String, Vec<Ty>),
    Tuple(Vec<Ty>),
}

impl Ty {
    /// Collects all free type variable identifiers occurring in this type.
    pub fn free_vars(&self) -> BTreeSet<u32> {
        let mut vars = BTreeSet::new();
        self.collect_free_vars(&mut vars);
        vars
    }

    fn collect_free_vars(&self, out: &mut BTreeSet<u32>) {
        match self {
            Ty::Var(id) => {
                out.insert(*id);
            }
            Ty::Fn { params, ret, .. } => {
                for param in params {
                    param.collect_free_vars(out);
                }
                ret.collect_free_vars(out);
            }
            Ty::Named(_, args) | Ty::Tuple(args) => {
                for arg in args {
                    arg.collect_free_vars(out);
                }
            }
            Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit => {}
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Int => write!(f, "Int"),
            Ty::Bool => write!(f, "Bool"),
            Ty::Str => write!(f, "Str"),
            Ty::Decimal(scale) => write!(f, "Decimal<{scale}>"),
            Ty::Unit => write!(f, "()"),
            Ty::Var(id) => write!(f, "?t{id}"),
            Ty::Fn {
                params,
                ret,
                effects,
            } => {
                write!(f, "fn(")?;
                for (idx, param) in params.iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{param}")?;
                }
                write!(f, ") -> {ret}")?;
                if !effects.is_empty() {
                    write!(f, " ! {{")?;
                    for (idx, eff) in effects.iter().enumerate() {
                        if idx > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{eff}")?;
                    }
                    write!(f, "}}")?;
                }
                Ok(())
            }
            Ty::Named(name, args) => {
                write!(f, "{name}")?;
                if !args.is_empty() {
                    write!(f, "<")?;
                    for (idx, arg) in args.iter().enumerate() {
                        if idx > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{arg}")?;
                    }
                    write!(f, ">")?;
                }
                Ok(())
            }
            Ty::Tuple(elems) => {
                write!(f, "(")?;
                for (idx, elem) in elems.iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{elem}")?;
                }
                write!(f, ")")
            }
        }
    }
}

/// Polymorphic type scheme (`forall a1, ..., an. ty`) supporting let-polymorphism.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeScheme {
    pub quantified: Vec<u32>,
    pub ty: Ty,
}

impl TypeScheme {
    /// Wraps a monomorphic type with no universally quantified variables.
    pub fn mono(ty: Ty) -> Self {
        Self {
            quantified: Vec::new(),
            ty,
        }
    }

    /// Constructs a polymorphic scheme with explicitly quantified type variables.
    pub fn poly(quantified: Vec<u32>, ty: Ty) -> Self {
        Self { quantified, ty }
    }

    /// Returns free type variables of this scheme (type free vars minus quantified vars).
    pub fn free_vars(&self) -> BTreeSet<u32> {
        let mut fvs = self.ty.free_vars();
        for q in &self.quantified {
            fvs.remove(q);
        }
        fvs
    }
}

impl fmt::Display for TypeScheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.quantified.is_empty() {
            write!(f, "{}", self.ty)
        } else {
            write!(f, "forall ")?;
            for (idx, q) in self.quantified.iter().enumerate() {
                if idx > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "?t{q}")?;
            }
            write!(f, ". {}", self.ty)
        }
    }
}

/// Core expression AST for bidirectional Hindley-Milner type inference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InferExpr {
    IntLit(i128),
    BoolLit(bool),
    StrLit(String),
    Var(String),
    Let {
        name: String,
        ann: Option<Ty>,
        val: Box<InferExpr>,
        body: Box<InferExpr>,
    },
    Lambda {
        params: Vec<(String, Option<Ty>)>,
        body: Box<InferExpr>,
    },
    Call {
        callee: Box<InferExpr>,
        args: Vec<InferExpr>,
    },
    If {
        cond: Box<InferExpr>,
        then_br: Box<InferExpr>,
        else_br: Box<InferExpr>,
    },
    Construct {
        type_name: String,
        fields: Vec<(String, InferExpr)>,
    },
}

/// Generic struct declaration registered with the inference engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDef {
    pub name: String,
    pub type_params: Vec<u32>,
    pub fields: BTreeMap<String, Ty>,
}

/// Variant declaration inside a generic enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumVariantDef {
    pub name: String,
    pub fields: BTreeMap<String, Ty>,
}

/// Generic enum declaration registered with the inference engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDef {
    pub name: String,
    pub type_params: Vec<u32>,
    pub variants: BTreeMap<String, EnumVariantDef>,
}

/// Lexical typing environment mapping identifiers to polymorphic type schemes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeEnv {
    bindings: BTreeMap<String, TypeScheme>,
}

impl TypeEnv {
    /// Creates an empty typing environment.
    pub fn new() -> Self {
        Self {
            bindings: BTreeMap::new(),
        }
    }

    /// Binds a variable name to a polymorphic type scheme.
    pub fn insert(&mut self, name: impl Into<String>, scheme: TypeScheme) {
        self.bindings.insert(name.into(), scheme);
    }

    /// Binds a variable name to a monomorphic type.
    pub fn insert_mono(&mut self, name: impl Into<String>, ty: Ty) {
        self.bindings.insert(name.into(), TypeScheme::mono(ty));
    }

    /// Returns a cloned environment extended with a single binding.
    pub fn extend(&self, name: impl Into<String>, scheme: TypeScheme) -> Self {
        let mut next = self.clone();
        next.insert(name, scheme);
        next
    }

    /// Looks up a variable's type scheme in the environment.
    pub fn get(&self, name: &str) -> Option<&TypeScheme> {
        self.bindings.get(name)
    }

    /// Returns a read-only view of all environment bindings.
    pub fn bindings(&self) -> &BTreeMap<String, TypeScheme> {
        &self.bindings
    }
}

/// Structured type inference and unification diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeError {
    /// Occurs-check violation (`E-TYP-INFINITE-TYPE`).
    InfiniteType { var: u32, ty: Ty },
    /// Type or signature mismatch (`E-TYP-MISMATCH`).
    Mismatch {
        expected: Ty,
        found: Ty,
        context: String,
    },
    /// Unbound variable reference (`E-TYP-UNBOUND-VAR`).
    UnboundVar { name: String },
    /// Unknown nominal struct, enum, or variant (`E-TYP-UNKNOWN-TYPE`).
    UnknownType { name: String },
    /// Missing required field during struct or variant construction (`E-TYP-FIELD-MISSING`).
    MissingField { type_name: String, field: String },
    /// Unknown or duplicate field during struct or variant construction (`E-TYP-FIELD-UNKNOWN`).
    UnknownField { type_name: String, field: String },
    /// Wrong number of type arguments for a generic nominal type (`E-TYP-MISMATCH`).
    TypeArityMismatch {
        type_name: String,
        expected: usize,
        found: usize,
    },
}

impl TypeError {
    /// Returns the stable Gift v1.0 diagnostic error code.
    pub fn code(&self) -> &'static str {
        match self {
            TypeError::InfiniteType { .. } => ERR_E_TYP_INFINITE_TYPE,
            TypeError::Mismatch { .. } | TypeError::TypeArityMismatch { .. } => ERR_E_TYP_MISMATCH,
            TypeError::UnboundVar { .. } => ERR_E_TYP_UNBOUND_VAR,
            TypeError::UnknownType { .. } => ERR_E_TYP_UNKNOWN_TYPE,
            TypeError::MissingField { .. } => ERR_E_TYP_FIELD_MISSING,
            TypeError::UnknownField { .. } => ERR_E_TYP_FIELD_UNKNOWN,
        }
    }
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeError::InfiniteType { var, ty } => {
                write!(
                    f,
                    "[{}] cannot construct infinite type: ?t{var} occurs in {ty}",
                    self.code()
                )
            }
            TypeError::Mismatch {
                expected,
                found,
                context,
            } => {
                write!(
                    f,
                    "[{}] type mismatch in {context}: expected {expected}, found {found}",
                    self.code()
                )
            }
            TypeError::UnboundVar { name } => {
                write!(f, "[{}] unbound variable `{name}`", self.code())
            }
            TypeError::UnknownType { name } => {
                write!(f, "[{}] unknown type or variant `{name}`", self.code())
            }
            TypeError::MissingField { type_name, field } => {
                write!(
                    f,
                    "[{}] missing field `{field}` when constructing `{type_name}`",
                    self.code()
                )
            }
            TypeError::UnknownField { type_name, field } => {
                write!(
                    f,
                    "[{}] unknown or duplicate field `{field}` when constructing `{type_name}`",
                    self.code()
                )
            }
            TypeError::TypeArityMismatch {
                type_name,
                expected,
                found,
            } => {
                write!(
                    f,
                    "[{}] generic type `{type_name}` expects {expected} type argument(s), found {found}",
                    self.code()
                )
            }
        }
    }
}

impl std::error::Error for TypeError {}

/// Bidirectional Hindley-Milner type inference engine with Robinson unification,
/// occurs-check, let-polymorphism, and generic struct/enum instantiation.
#[derive(Debug, Clone)]
pub struct TypeInferEngine {
    next_var: u32,
    subst: BTreeMap<u32, Ty>,
    structs: BTreeMap<String, StructDef>,
    enums: BTreeMap<String, EnumDef>,
    builtin_arities: BTreeMap<String, usize>,
}

impl Default for TypeInferEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeInferEngine {
    /// Creates a new inference engine pre-populated with Gift v1.0 generic
    /// standard types (`Option<T>`, `Vec<T>`, and `BTreeMap<K, V>`).
    pub fn new() -> Self {
        let mut engine = Self {
            next_var: 0,
            subst: BTreeMap::new(),
            structs: BTreeMap::new(),
            enums: BTreeMap::new(),
            builtin_arities: BTreeMap::new(),
        };
        engine.register_standard_generics();
        engine
    }

    fn register_standard_generics(&mut self) {
        self.builtin_arities.insert("Option".to_string(), 1);
        self.builtin_arities.insert("Vec".to_string(), 1);
        self.builtin_arities.insert("BTreeMap".to_string(), 2);

        // Option<T> = Some { value: T } | None {}
        let t_param = self.fresh_var_id();
        let mut option_variants = BTreeMap::new();
        let mut some_fields = BTreeMap::new();
        some_fields.insert("value".to_string(), Ty::Var(t_param));
        option_variants.insert(
            "Some".to_string(),
            EnumVariantDef {
                name: "Some".to_string(),
                fields: some_fields,
            },
        );
        option_variants.insert(
            "None".to_string(),
            EnumVariantDef {
                name: "None".to_string(),
                fields: BTreeMap::new(),
            },
        );
        self.enums.insert(
            "Option".to_string(),
            EnumDef {
                name: "Option".to_string(),
                type_params: vec![t_param],
                variants: option_variants,
            },
        );
    }

    /// Allocates a fresh type variable identifier.
    pub fn fresh_var_id(&mut self) -> u32 {
        let id = self.next_var;
        self.next_var = self.next_var.saturating_add(1);
        id
    }

    /// Allocates a fresh type variable wrapped in `Ty::Var`.
    pub fn fresh_var(&mut self) -> Ty {
        Ty::Var(self.fresh_var_id())
    }

    /// Registers a custom generic struct definition.
    pub fn register_struct(&mut self, def: StructDef) {
        self.structs.insert(def.name.clone(), def);
    }

    /// Registers a custom generic enum definition.
    pub fn register_enum(&mut self, def: EnumDef) {
        self.enums.insert(def.name.clone(), def);
    }

    /// Instantiates `Option<T>` using an explicit element type or a fresh variable.
    pub fn instantiate_option(&mut self, elem: Option<Ty>) -> Ty {
        let t = elem.unwrap_or_else(|| self.fresh_var());
        Ty::Named("Option".to_string(), vec![t])
    }

    /// Instantiates `Vec<T>` using an explicit element type or a fresh variable.
    pub fn instantiate_vec(&mut self, elem: Option<Ty>) -> Ty {
        let t = elem.unwrap_or_else(|| self.fresh_var());
        Ty::Named("Vec".to_string(), vec![t])
    }

    /// Instantiates `BTreeMap<K, V>` using explicit types or fresh variables.
    pub fn instantiate_btree_map(&mut self, key: Option<Ty>, val: Option<Ty>) -> Ty {
        let k = key.unwrap_or_else(|| self.fresh_var());
        let v = val.unwrap_or_else(|| self.fresh_var());
        Ty::Named("BTreeMap".to_string(), vec![k, v])
    }

    /// Instantiates a registered generic struct, enum, or built-in nominal type
    /// (`Option`, `Vec`, `BTreeMap`, or custom type) with either explicit type
    /// arguments or freshly allocated type variables.
    pub fn instantiate_named(
        &mut self,
        name: &str,
        explicit_args: Option<Vec<Ty>>,
    ) -> Result<Ty, TypeError> {
        let expected_arity = if let Some(s) = self.structs.get(name) {
            s.type_params.len()
        } else if let Some(e) = self.enums.get(name) {
            e.type_params.len()
        } else if let Some(arity) = self.builtin_arities.get(name) {
            *arity
        } else {
            return Err(TypeError::UnknownType {
                name: name.to_string(),
            });
        };

        let args = match explicit_args {
            Some(provided) => {
                if provided.len() != expected_arity {
                    return Err(TypeError::TypeArityMismatch {
                        type_name: name.to_string(),
                        expected: expected_arity,
                        found: provided.len(),
                    });
                }
                provided
            }
            None => (0..expected_arity).map(|_| self.fresh_var()).collect(),
        };

        Ok(Ty::Named(name.to_string(), args))
    }

    /// Instantiates a struct definition with fresh type variables, returning the
    /// resulting nominal type and instantiated field types.
    pub fn instantiate_struct_fields(
        &mut self,
        name: &str,
    ) -> Result<(Ty, BTreeMap<String, Ty>), TypeError> {
        let def = self
            .structs
            .get(name)
            .cloned()
            .ok_or_else(|| TypeError::UnknownType {
                name: name.to_string(),
            })?;

        let mut mapping = BTreeMap::new();
        let mut type_args = Vec::with_capacity(def.type_params.len());
        for param_id in &def.type_params {
            let fresh = self.fresh_var();
            mapping.insert(*param_id, fresh.clone());
            type_args.push(fresh);
        }

        let mut inst_fields = BTreeMap::new();
        for (field_name, field_ty) in &def.fields {
            inst_fields.insert(field_name.clone(), substitute_vars(field_ty, &mapping));
        }

        Ok((Ty::Named(def.name, type_args), inst_fields))
    }

    /// Instantiates an enum variant (`EnumName::VariantName`) with fresh type
    /// variables, returning the enum's nominal type and instantiated variant fields.
    pub fn instantiate_enum_variant_fields(
        &mut self,
        enum_name: &str,
        variant_name: &str,
    ) -> Result<(Ty, BTreeMap<String, Ty>), TypeError> {
        let enum_def =
            self.enums
                .get(enum_name)
                .cloned()
                .ok_or_else(|| TypeError::UnknownType {
                    name: format!("{enum_name}::{variant_name}"),
                })?;

        let variant_def =
            enum_def
                .variants
                .get(variant_name)
                .ok_or_else(|| TypeError::UnknownType {
                    name: format!("{enum_name}::{variant_name}"),
                })?;

        let mut mapping = BTreeMap::new();
        let mut type_args = Vec::with_capacity(enum_def.type_params.len());
        for param_id in &enum_def.type_params {
            let fresh = self.fresh_var();
            mapping.insert(*param_id, fresh.clone());
            type_args.push(fresh);
        }

        let mut inst_fields = BTreeMap::new();
        for (field_name, field_ty) in &variant_def.fields {
            inst_fields.insert(field_name.clone(), substitute_vars(field_ty, &mapping));
        }

        Ok((Ty::Named(enum_def.name, type_args), inst_fields))
    }

    /// Applies the current unification substitution transitively to a type.
    pub fn apply(&self, ty: &Ty) -> Ty {
        match ty {
            Ty::Var(id) => match self.subst.get(id) {
                Some(bound) => self.apply(bound),
                None => Ty::Var(*id),
            },
            Ty::Fn {
                params,
                ret,
                effects,
            } => Ty::Fn {
                params: params.iter().map(|p| self.apply(p)).collect(),
                ret: Box::new(self.apply(ret)),
                effects: effects.clone(),
            },
            Ty::Named(name, args) => {
                Ty::Named(name.clone(), args.iter().map(|a| self.apply(a)).collect())
            }
            Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(|e| self.apply(e)).collect()),
            Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit => ty.clone(),
        }
    }

    /// Applies the current substitution to a type scheme without touching
    /// its universally quantified variables.
    pub fn apply_scheme(&self, scheme: &TypeScheme) -> TypeScheme {
        let bound_set: BTreeSet<u32> = scheme.quantified.iter().copied().collect();
        let mut filtered = BTreeMap::new();
        for (var_id, bound_ty) in &self.subst {
            if !bound_set.contains(var_id) {
                filtered.insert(*var_id, self.apply(bound_ty));
            }
        }
        TypeScheme {
            quantified: scheme.quantified.clone(),
            ty: substitute_vars(&scheme.ty, &filtered),
        }
    }

    /// Checks whether type variable `var` occurs anywhere inside `ty` after
    /// applying the current substitution.
    pub fn occurs_in(&self, var: u32, ty: &Ty) -> bool {
        let resolved = self.apply(ty);
        match resolved {
            Ty::Var(other) => other == var,
            Ty::Fn { params, ret, .. } => {
                params.iter().any(|p| self.occurs_in(var, p)) || self.occurs_in(var, &ret)
            }
            Ty::Named(_, args) | Ty::Tuple(args) => args.iter().any(|a| self.occurs_in(var, a)),
            Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit => false,
        }
    }

    /// Performs Robinson unification with occurs-check (`E-TYP-INFINITE-TYPE`)
    /// and structural mismatch diagnostics (`E-TYP-MISMATCH`).
    pub fn unify(&mut self, expected: &Ty, found: &Ty) -> Result<(), TypeError> {
        self.unify_with_context(expected, found, "unification")
    }

    fn unify_with_context(
        &mut self,
        expected: &Ty,
        found: &Ty,
        context: &str,
    ) -> Result<(), TypeError> {
        let lhs = self.apply(expected);
        let rhs = self.apply(found);

        if lhs == rhs {
            return Ok(());
        }

        match (lhs, rhs) {
            (Ty::Var(var), other) => self.bind_var(var, other),
            (other, Ty::Var(var)) => self.bind_var(var, other),
            (
                Ty::Fn {
                    params: p1,
                    ret: r1,
                    effects: e1,
                },
                Ty::Fn {
                    params: p2,
                    ret: r2,
                    effects: e2,
                },
            ) => {
                if p1.len() != p2.len() || e1 != e2 {
                    return Err(TypeError::Mismatch {
                        expected: Ty::Fn {
                            params: p1,
                            ret: r1,
                            effects: e1,
                        },
                        found: Ty::Fn {
                            params: p2,
                            ret: r2,
                            effects: e2,
                        },
                        context: context.to_string(),
                    });
                }
                for (a, b) in p1.iter().zip(p2.iter()) {
                    self.unify_with_context(a, b, context)?;
                }
                self.unify_with_context(&r1, &r2, context)
            }
            (Ty::Named(n1, args1), Ty::Named(n2, args2))
                if n1 == n2 && args1.len() == args2.len() =>
            {
                for (a, b) in args1.iter().zip(args2.iter()) {
                    self.unify_with_context(a, b, context)?;
                }
                Ok(())
            }
            (Ty::Tuple(elems1), Ty::Tuple(elems2)) if elems1.len() == elems2.len() => {
                for (a, b) in elems1.iter().zip(elems2.iter()) {
                    self.unify_with_context(a, b, context)?;
                }
                Ok(())
            }
            (l, r) => Err(TypeError::Mismatch {
                expected: l,
                found: r,
                context: context.to_string(),
            }),
        }
    }

    fn bind_var(&mut self, var: u32, ty: Ty) -> Result<(), TypeError> {
        let resolved = self.apply(&ty);
        if resolved == Ty::Var(var) {
            return Ok(());
        }
        if self.occurs_in(var, &resolved) {
            return Err(TypeError::InfiniteType { var, ty: resolved });
        }
        self.subst.insert(var, resolved);
        Ok(())
    }

    /// Generalizes `ty` into a `TypeScheme` by quantifying all free type
    /// variables in `ty` that are not free in `env` (Hindley-Milner let-polymorphism).
    pub fn generalize(&self, env: &TypeEnv, ty: &Ty) -> TypeScheme {
        let resolved_ty = self.apply(ty);
        let ty_fvs = resolved_ty.free_vars();
        let env_fvs = self.env_free_vars(env);
        let quantified: Vec<u32> = ty_fvs.difference(&env_fvs).copied().collect();
        TypeScheme {
            quantified,
            ty: resolved_ty,
        }
    }

    /// Instantiates a polymorphic `TypeScheme` by replacing every universally
    /// quantified variable with a fresh type variable.
    pub fn instantiate(&mut self, scheme: &TypeScheme) -> Ty {
        if scheme.quantified.is_empty() {
            return self.apply(&scheme.ty);
        }
        let mut mapping = BTreeMap::new();
        for q in &scheme.quantified {
            mapping.insert(*q, self.fresh_var());
        }
        let inst = substitute_vars(&scheme.ty, &mapping);
        self.apply(&inst)
    }

    fn env_free_vars(&self, env: &TypeEnv) -> BTreeSet<u32> {
        let mut fvs = BTreeSet::new();
        for scheme in env.bindings().values() {
            let applied = self.apply_scheme(scheme);
            fvs.extend(applied.free_vars());
        }
        fvs
    }

    /// Synthesis mode (`Gamma |- expr => ty`): infers the type of `expr` under `env`.
    pub fn infer_expr(&mut self, env: &TypeEnv, expr: &InferExpr) -> Result<Ty, TypeError> {
        match expr {
            InferExpr::IntLit(_) => Ok(Ty::Int),
            InferExpr::BoolLit(_) => Ok(Ty::Bool),
            InferExpr::StrLit(_) => Ok(Ty::Str),
            InferExpr::Var(name) => {
                let scheme = env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| TypeError::UnboundVar { name: name.clone() })?;
                Ok(self.instantiate(&scheme))
            }
            InferExpr::Let {
                name,
                ann,
                val,
                body,
            } => {
                let val_ty = match ann {
                    Some(expected_ty) => self.check_expr(env, val, expected_ty)?,
                    None => self.infer_expr(env, val)?,
                };
                let scheme = self.generalize(env, &val_ty);
                let body_env = env.extend(name.clone(), scheme);
                self.infer_expr(&body_env, body)
            }
            InferExpr::Lambda { params, body } => {
                let mut body_env = env.clone();
                let mut param_tys = Vec::with_capacity(params.len());
                for (param_name, param_ann) in params {
                    let param_ty = match param_ann {
                        Some(ann_ty) => self.apply(ann_ty),
                        None => self.fresh_var(),
                    };
                    body_env.insert_mono(param_name.clone(), param_ty.clone());
                    param_tys.push(param_ty);
                }
                let ret_ty = self.infer_expr(&body_env, body)?;
                Ok(self.apply(&Ty::Fn {
                    params: param_tys,
                    ret: Box::new(ret_ty),
                    effects: BTreeSet::new(),
                }))
            }
            InferExpr::Call { callee, args } => {
                let callee_ty = self.infer_expr(env, callee)?;
                let resolved_callee = self.apply(&callee_ty);

                if let Ty::Fn {
                    params,
                    ret,
                    effects: _,
                } = &resolved_callee
                {
                    if params.len() != args.len() {
                        let mut arg_tys = Vec::with_capacity(args.len());
                        for arg in args {
                            arg_tys.push(self.infer_expr(env, arg)?);
                        }
                        let ret_var = self.fresh_var();
                        return Err(TypeError::Mismatch {
                            expected: resolved_callee,
                            found: Ty::Fn {
                                params: arg_tys,
                                ret: Box::new(ret_var),
                                effects: BTreeSet::new(),
                            },
                            context: "function call arity".to_string(),
                        });
                    }
                    for (arg, param_ty) in args.iter().zip(params.iter()) {
                        let expected_param = self.apply(param_ty);
                        self.check_expr(env, arg, &expected_param)?;
                    }
                    return Ok(self.apply(ret));
                }

                let mut arg_tys = Vec::with_capacity(args.len());
                for arg in args {
                    arg_tys.push(self.infer_expr(env, arg)?);
                }
                let ret_var = self.fresh_var();
                let expected_fn = Ty::Fn {
                    params: arg_tys,
                    ret: Box::new(ret_var.clone()),
                    effects: BTreeSet::new(),
                };
                self.unify_with_context(&resolved_callee, &expected_fn, "function call")?;
                Ok(self.apply(&ret_var))
            }
            InferExpr::If {
                cond,
                then_br,
                else_br,
            } => {
                self.check_expr(env, cond, &Ty::Bool)?;
                let then_ty = self.infer_expr(env, then_br)?;
                self.check_expr(env, else_br, &then_ty)?;
                Ok(self.apply(&then_ty))
            }
            InferExpr::Construct { type_name, fields } => {
                let (constructed_ty, expected_fields) = self.resolve_construct_target(type_name)?;
                self.check_construct_fields(env, type_name, fields, &expected_fields)?;
                Ok(self.apply(&constructed_ty))
            }
        }
    }

    /// Checking mode (`Gamma |- expr <= expected`): bidirectionally pushes an
    /// expected type into `expr` (propagating parameter types into lambdas,
    /// branch types into conditionals, and generic arguments into constructors).
    pub fn check_expr(
        &mut self,
        env: &TypeEnv,
        expr: &InferExpr,
        expected: &Ty,
    ) -> Result<Ty, TypeError> {
        let expected_resolved = self.apply(expected);

        match (expr, &expected_resolved) {
            (
                InferExpr::Lambda { params, body },
                Ty::Fn {
                    params: exp_params,
                    ret: exp_ret,
                    effects: exp_effects,
                },
            ) => {
                if params.len() != exp_params.len() {
                    let inferred = self.infer_expr(env, expr)?;
                    return Err(TypeError::Mismatch {
                        expected: expected_resolved,
                        found: inferred,
                        context: "lambda parameter arity".to_string(),
                    });
                }
                let mut body_env = env.clone();
                let mut resolved_params = Vec::with_capacity(params.len());
                for ((param_name, param_ann), exp_param) in params.iter().zip(exp_params.iter()) {
                    if let Some(ann_ty) = param_ann {
                        self.unify_with_context(exp_param, ann_ty, "lambda parameter annotation")?;
                    }
                    let final_param = self.apply(exp_param);
                    body_env.insert_mono(param_name.clone(), final_param.clone());
                    resolved_params.push(final_param);
                }
                let resolved_ret = self.apply(exp_ret);
                let checked_ret = self.check_expr(&body_env, body, &resolved_ret)?;
                Ok(self.apply(&Ty::Fn {
                    params: resolved_params,
                    ret: Box::new(checked_ret),
                    effects: exp_effects.clone(),
                }))
            }
            (
                InferExpr::If {
                    cond,
                    then_br,
                    else_br,
                },
                _,
            ) => {
                self.check_expr(env, cond, &Ty::Bool)?;
                self.check_expr(env, then_br, &expected_resolved)?;
                self.check_expr(env, else_br, &expected_resolved)?;
                Ok(self.apply(&expected_resolved))
            }
            (
                InferExpr::Let {
                    name,
                    ann,
                    val,
                    body,
                },
                _,
            ) => {
                let val_ty = match ann {
                    Some(ann_ty) => self.check_expr(env, val, ann_ty)?,
                    None => self.infer_expr(env, val)?,
                };
                let scheme = self.generalize(env, &val_ty);
                let body_env = env.extend(name.clone(), scheme);
                self.check_expr(&body_env, body, &expected_resolved)
            }
            (InferExpr::Construct { type_name, fields }, _) => {
                let (constructed_ty, expected_fields) = self.resolve_construct_target(type_name)?;
                // Propagate expected generic type arguments into fields before checking them.
                self.unify_with_context(&expected_resolved, &constructed_ty, "type construction")?;
                self.check_construct_fields(env, type_name, fields, &expected_fields)?;
                Ok(self.apply(&constructed_ty))
            }
            _ => {
                let inferred = self.infer_expr(env, expr)?;
                self.unify_with_context(&expected_resolved, &inferred, "type check")?;
                Ok(self.apply(&expected_resolved))
            }
        }
    }

    fn resolve_construct_target(
        &mut self,
        type_name: &str,
    ) -> Result<(Ty, BTreeMap<String, Ty>), TypeError> {
        if let Some((enum_name, variant_name)) = type_name.split_once("::") {
            self.instantiate_enum_variant_fields(enum_name, variant_name)
        } else {
            self.instantiate_struct_fields(type_name)
        }
    }

    fn check_construct_fields(
        &mut self,
        env: &TypeEnv,
        type_name: &str,
        provided_fields: &[(String, InferExpr)],
        expected_fields: &BTreeMap<String, Ty>,
    ) -> Result<(), TypeError> {
        let mut seen = BTreeSet::new();
        for (field_name, field_expr) in provided_fields {
            if !seen.insert(field_name.clone()) {
                return Err(TypeError::UnknownField {
                    type_name: type_name.to_string(),
                    field: field_name.clone(),
                });
            }
            let expected_field_ty =
                expected_fields
                    .get(field_name)
                    .ok_or_else(|| TypeError::UnknownField {
                        type_name: type_name.to_string(),
                        field: field_name.clone(),
                    })?;
            let resolved_field_ty = self.apply(expected_field_ty);
            self.check_expr(env, field_expr, &resolved_field_ty)?;
        }

        for required_field in expected_fields.keys() {
            if !seen.contains(required_field) {
                return Err(TypeError::MissingField {
                    type_name: type_name.to_string(),
                    field: required_field.clone(),
                });
            }
        }
        Ok(())
    }
}

fn substitute_vars(ty: &Ty, mapping: &BTreeMap<u32, Ty>) -> Ty {
    match ty {
        Ty::Var(id) => mapping.get(id).cloned().unwrap_or(Ty::Var(*id)),
        Ty::Fn {
            params,
            ret,
            effects,
        } => Ty::Fn {
            params: params.iter().map(|p| substitute_vars(p, mapping)).collect(),
            ret: Box::new(substitute_vars(ret, mapping)),
            effects: effects.clone(),
        },
        Ty::Named(name, args) => Ty::Named(
            name.clone(),
            args.iter().map(|a| substitute_vars(a, mapping)).collect(),
        ),
        Ty::Tuple(elems) => Ty::Tuple(elems.iter().map(|e| substitute_vars(e, mapping)).collect()),
        Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit => ty.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn register_pair_and_boxed(engine: &mut TypeInferEngine) {
        let a = engine.fresh_var_id();
        let b = engine.fresh_var_id();
        let mut pair_fields = BTreeMap::new();
        pair_fields.insert("first".to_string(), Ty::Var(a));
        pair_fields.insert("second".to_string(), Ty::Var(b));
        engine.register_struct(StructDef {
            name: "Pair".to_string(),
            type_params: vec![a, b],
            fields: pair_fields,
        });

        let t = engine.fresh_var_id();
        let mut boxed_fields = BTreeMap::new();
        boxed_fields.insert("value".to_string(), Ty::Var(t));
        engine.register_struct(StructDef {
            name: "Boxed".to_string(),
            type_params: vec![t],
            fields: boxed_fields,
        });
    }

    #[test]
    fn test_let_polymorphism_id_instantiated_at_int_and_bool() {
        let mut engine = TypeInferEngine::new();
        register_pair_and_boxed(&mut engine);
        let env = TypeEnv::new();

        // let id = |x| x in Pair { first: id(42), second: id(true) }
        let expr = InferExpr::Let {
            name: "id".to_string(),
            ann: None,
            val: Box::new(InferExpr::Lambda {
                params: vec![("x".to_string(), None)],
                body: Box::new(InferExpr::Var("x".to_string())),
            }),
            body: Box::new(InferExpr::Construct {
                type_name: "Pair".to_string(),
                fields: vec![
                    (
                        "first".to_string(),
                        InferExpr::Call {
                            callee: Box::new(InferExpr::Var("id".to_string())),
                            args: vec![InferExpr::IntLit(42)],
                        },
                    ),
                    (
                        "second".to_string(),
                        InferExpr::Call {
                            callee: Box::new(InferExpr::Var("id".to_string())),
                            args: vec![InferExpr::BoolLit(true)],
                        },
                    ),
                ],
            }),
        };

        let inferred = engine
            .infer_expr(&env, &expr)
            .expect("polymorphic id should type-check");
        assert_eq!(
            inferred,
            Ty::Named("Pair".to_string(), vec![Ty::Int, Ty::Bool])
        );
    }

    #[test]
    fn test_let_polymorphism_id_inside_if_branch_and_condition() {
        let mut engine = TypeInferEngine::new();
        let env = TypeEnv::new();

        // let id = |x| x in if id(true) { id(10) } else { id(20) }
        let expr = InferExpr::Let {
            name: "id".to_string(),
            ann: None,
            val: Box::new(InferExpr::Lambda {
                params: vec![("x".to_string(), None)],
                body: Box::new(InferExpr::Var("x".to_string())),
            }),
            body: Box::new(InferExpr::If {
                cond: Box::new(InferExpr::Call {
                    callee: Box::new(InferExpr::Var("id".to_string())),
                    args: vec![InferExpr::BoolLit(true)],
                }),
                then_br: Box::new(InferExpr::Call {
                    callee: Box::new(InferExpr::Var("id".to_string())),
                    args: vec![InferExpr::IntLit(10)],
                }),
                else_br: Box::new(InferExpr::Call {
                    callee: Box::new(InferExpr::Var("id".to_string())),
                    args: vec![InferExpr::IntLit(20)],
                }),
            }),
        };

        let inferred = engine
            .infer_expr(&env, &expr)
            .expect("let-polymorphic id should unify at both Bool and Int");
        assert_eq!(inferred, Ty::Int);
    }

    #[test]
    fn test_generic_struct_field_inference_and_nesting() {
        let mut engine = TypeInferEngine::new();
        register_pair_and_boxed(&mut engine);
        let env = TypeEnv::new();

        // Boxed { value: Pair { first: "gift", second: 2026 } }
        let expr = InferExpr::Construct {
            type_name: "Boxed".to_string(),
            fields: vec![(
                "value".to_string(),
                InferExpr::Construct {
                    type_name: "Pair".to_string(),
                    fields: vec![
                        ("first".to_string(), InferExpr::StrLit("gift".to_string())),
                        ("second".to_string(), InferExpr::IntLit(2026)),
                    ],
                },
            )],
        };

        let inferred = engine
            .infer_expr(&env, &expr)
            .expect("nested generic struct inference should succeed");
        assert_eq!(
            inferred,
            Ty::Named(
                "Boxed".to_string(),
                vec![Ty::Named("Pair".to_string(), vec![Ty::Str, Ty::Int])]
            )
        );
    }

    #[test]
    fn test_builtin_generics_option_vec_and_btreemap() {
        let mut engine = TypeInferEngine::new();
        let env = TypeEnv::new();

        // Option::Some { value: 99 } => Option<Int>
        let some_expr = InferExpr::Construct {
            type_name: "Option::Some".to_string(),
            fields: vec![("value".to_string(), InferExpr::IntLit(99))],
        };
        let some_ty = engine
            .infer_expr(&env, &some_expr)
            .expect("Option::Some should infer Option<Int>");
        assert_eq!(some_ty, Ty::Named("Option".to_string(), vec![Ty::Int]));

        // Option::None {} checked against Option<Str>
        let none_expr = InferExpr::Construct {
            type_name: "Option::None".to_string(),
            fields: Vec::new(),
        };
        let expected_opt_str = engine.instantiate_option(Some(Ty::Str));
        let checked_none = engine
            .check_expr(&env, &none_expr, &expected_opt_str)
            .expect("Option::None should check against Option<Str>");
        assert_eq!(checked_none, Ty::Named("Option".to_string(), vec![Ty::Str]));

        // Generic Vec<T> and BTreeMap<K, V> fresh instantiation & unification
        let vec_fresh = engine.instantiate_vec(None);
        let map_fresh = engine.instantiate_btree_map(None, Some(vec_fresh.clone()));
        let concrete_map = Ty::Named(
            "BTreeMap".to_string(),
            vec![Ty::Str, Ty::Named("Vec".to_string(), vec![Ty::Decimal(2)])],
        );
        engine
            .unify(&map_fresh, &concrete_map)
            .expect("BTreeMap<K, Vec<T>> should unify with concrete types");
        assert_eq!(
            engine.apply(&vec_fresh),
            Ty::Named("Vec".to_string(), vec![Ty::Decimal(2)])
        );
        assert_eq!(engine.apply(&map_fresh), concrete_map);
    }

    #[test]
    fn test_bidirectional_checking_propagates_expected_types() {
        let mut engine = TypeInferEngine::new();
        register_pair_and_boxed(&mut engine);
        let env = TypeEnv::new();

        // Check `Boxed { value: |b| b }` against `Boxed<fn(Bool) -> Bool>`
        let expected = Ty::Named(
            "Boxed".to_string(),
            vec![Ty::Fn {
                params: vec![Ty::Bool],
                ret: Box::new(Ty::Bool),
                effects: BTreeSet::new(),
            }],
        );
        let expr = InferExpr::Construct {
            type_name: "Boxed".to_string(),
            fields: vec![(
                "value".to_string(),
                InferExpr::Lambda {
                    params: vec![("b".to_string(), None)],
                    body: Box::new(InferExpr::Var("b".to_string())),
                },
            )],
        };

        let checked = engine
            .check_expr(&env, &expr, &expected)
            .expect("bidirectional check should propagate fn(Bool) -> Bool into lambda");
        assert_eq!(checked, expected);
    }

    #[test]
    fn test_occurs_check_rejects_infinite_type() {
        let mut engine = TypeInferEngine::new();
        let env = TypeEnv::new();

        // Self-application `|f| f(f)` requires ?t0 = fn(?t0) -> ?t1
        let self_app = InferExpr::Lambda {
            params: vec![("f".to_string(), None)],
            body: Box::new(InferExpr::Call {
                callee: Box::new(InferExpr::Var("f".to_string())),
                args: vec![InferExpr::Var("f".to_string())],
            }),
        };

        let err = engine
            .infer_expr(&env, &self_app)
            .expect_err("self-application must fail occurs-check");
        assert_eq!(err.code(), ERR_E_TYP_INFINITE_TYPE);
        assert!(matches!(err, TypeError::InfiniteType { .. }));

        // Direct unification occurs-check: ?t = Vec<?t>
        let v = engine.fresh_var_id();
        let cyclic = Ty::Named("Vec".to_string(), vec![Ty::Var(v)]);
        let direct_err = engine
            .unify(&Ty::Var(v), &cyclic)
            .expect_err("direct cyclic unification must fail occurs-check");
        assert_eq!(direct_err.code(), ERR_E_TYP_INFINITE_TYPE);
    }

    #[test]
    fn test_type_mismatch_rejections() {
        let mut engine = TypeInferEngine::new();
        let env = TypeEnv::new();

        // 1. Non-Bool condition in `if`
        let bad_cond = InferExpr::If {
            cond: Box::new(InferExpr::IntLit(1)),
            then_br: Box::new(InferExpr::StrLit("yes".to_string())),
            else_br: Box::new(InferExpr::StrLit("no".to_string())),
        };
        let err_cond = engine
            .infer_expr(&env, &bad_cond)
            .expect_err("non-Bool condition must be rejected");
        assert_eq!(err_cond.code(), ERR_E_TYP_MISMATCH);

        // 2. Mismatched `if` branches (Int vs Str)
        let bad_branches = InferExpr::If {
            cond: Box::new(InferExpr::BoolLit(true)),
            then_br: Box::new(InferExpr::IntLit(1)),
            else_br: Box::new(InferExpr::StrLit("oops".to_string())),
        };
        let err_branches = engine
            .infer_expr(&env, &bad_branches)
            .expect_err("mismatched if branches must be rejected");
        assert_eq!(err_branches.code(), ERR_E_TYP_MISMATCH);

        // 3. Let annotation mismatch
        let bad_let = InferExpr::Let {
            name: "flag".to_string(),
            ann: Some(Ty::Bool),
            val: Box::new(InferExpr::IntLit(7)),
            body: Box::new(InferExpr::Var("flag".to_string())),
        };
        let err_let = engine
            .infer_expr(&env, &bad_let)
            .expect_err("let annotation mismatch must be rejected");
        assert_eq!(err_let.code(), ERR_E_TYP_MISMATCH);

        // 4. Decimal scale mismatch
        let err_dec = engine
            .unify(&Ty::Decimal(2), &Ty::Decimal(4))
            .expect_err("Decimal<2> vs Decimal<4> must be rejected");
        assert_eq!(err_dec.code(), ERR_E_TYP_MISMATCH);
    }
}
