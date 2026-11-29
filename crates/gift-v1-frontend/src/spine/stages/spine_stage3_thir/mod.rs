//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 2 -> Stage 3 Single-Spine THIR Checker (`spine_stage3_thir`).
//!
//! Lowers a parsed [`crate::Program`] into:
//!
//!   [`crate::type_inference_engine`] for bidirectional Hindley-Milner type
//!   checking, let-polymorphism, generic function instantiation validation,
//!   and nominal struct/enum instantiation;
//!
//!   [`crate::effect_row_solver`] for Rémy-style algebraic effect row
//!   containment verification with full caller->callee call-chain derivation
//!   and zero-cost static evidence lowering;
//!
//!   [`crate::protocol_monomorphizer`] for effect/protocol coherence, generic
//!   arity validation, and static polymorphic recursion verification;
//!
//!   Deterministic `BTreeMap` / `BTreeSet` collection key/value type checking
//!   and fixed-point decimal / SI duration literal coherence checking;
//!
//!   [`crate::check_program`] for full record, enum, field, import, and Wall 2
//!   conservation validation.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing modules in `gift-v1-frontend`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections
//!
//!   Zero silent `_ =>` type or diagnostic fallbacks
//!
//!   Exhaustive matching on [`crate::Expr`] and [`crate::Stmt`]

const ERR_E_COH_OVERLAP: &str = "E-COH-OVERLAP";
const ERR_E_COH_UNKNOWN_PROTOCOL: &str = "E-COH-UNKNOWN-PROTOCOL";
const ERR_E_TYP_ARITY_MISMATCH: &str = "E-TYP-ARITY-MISMATCH";

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::effect_row_solver::{
    EffectRow, EvidenceLowering, RowSolveError, lower_to_static_evidence, unify_effect_rows,
};
use crate::protocol_monomorphizer::{
    CoherenceError, GenericCallEdge, ProtocolDef, ProtocolRegistry,
};
use crate::type_inference_engine::{
    EnumDef, EnumVariantDef, InferExpr, StructDef, Ty, TypeEnv, TypeError, TypeInferEngine,
    TypeScheme,
};
use crate::{
    BinOp, Block, EffectDecl, EnumDecl, Expr, FnDecl, FrontendDiag, Program, RecordDecl, Span,
    Stmt, Type,
};

// ============================================================================
// Public Stage 3 THIR Types
// ============================================================================

/// Typed High-Level IR (THIR) summary for a verified Gift v1.0 function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThirFunction {
    pub name: String,
    pub inferred_ret: Ty,
    pub effect_row: EffectRow,
    pub evidence_lowering: EvidenceLowering,
}

/// Verified Stage 3 THIR program output produced from a parsed [`Program`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThirProgram {
    pub functions: BTreeMap<String, ThirFunction>,
    pub type_obligations: BTreeMap<String, Vec<TypeObligation>>,
    pub type_methods: BTreeMap<(String, String), ThirTypeMethod>,
    pub checked_expr_count: usize,
}

/// Structured Stage 3 diagnostic with stable error code, source span,
/// derivation trace, and actionable fix hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThirDiagnostic {
    pub code: String,
    pub span: Span,
    pub message: String,
    pub derivation: Vec<String>,
    pub fix_hint: String,
}

impl ThirDiagnostic {
    pub(super) fn new(
        code: impl Into<String>,
        span: Span,
        message: impl Into<String>,
        derivation: Vec<String>,
        fix_hint: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            span,
            message: message.into(),
            derivation,
            fix_hint: fix_hint.into(),
        }
    }
}

impl fmt::Display for ThirDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (line {}, col {})",
            self.code, self.message, self.span.line, self.span.col
        )
    }
}

impl std::error::Error for ThirDiagnostic {}

// ============================================================================
// O(n alpha(n)) Disjoint-Set Union-Find Hindley-Milner Unifier
// ============================================================================

/// Disjoint-set Union-Find Hindley-Milner unifier with iterative path
/// compression, union by rank (`O(n alpha(n))` amortized), and occurs-check
/// rejecting infinite recursive types (`TypeError::InfiniteType`).
#[derive(Debug, Clone, Default)]
pub struct UnionFindUnifier {
    parent: Vec<u32>,
    rank: Vec<u8>,
    bound: Vec<Option<Ty>>,
}

impl UnionFindUnifier {
    /// Creates an empty Union-Find unifier.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Ensures `var` and all lower IDs exist as initialized singleton sets.
    pub fn ensure_var(&mut self, var: u32) {
        let target = (var as usize).saturating_add(1);
        while self.parent.len() < target {
            let id = self.parent.len() as u32;
            self.parent.push(id);
            self.rank.push(0);
            self.bound.push(None);
        }
    }

    /// Allocates a fresh type variable ID inside the Union-Find forest.
    pub fn fresh_var_id(&mut self) -> u32 {
        let id = self.parent.len() as u32;
        self.parent.push(id);
        self.rank.push(0);
        self.bound.push(None);
        id
    }

    /// Allocates a fresh `Ty::Var` inside the Union-Find forest.
    pub fn fresh_var(&mut self) -> Ty {
        Ty::Var(self.fresh_var_id())
    }

    /// Returns the immediate parent link of `var` (useful for verifying path compression).
    #[must_use]
    pub fn parent_of(&self, var: u32) -> Option<u32> {
        self.parent.get(var as usize).copied()
    }

    /// Returns the current union-by-rank value of `var`.
    #[must_use]
    pub fn rank_of(&self, var: u32) -> Option<u8> {
        self.rank.get(var as usize).copied()
    }

    /// Finds the canonical representative of `var` with iterative path compression.
    pub fn find(&mut self, var: u32) -> u32 {
        self.ensure_var(var);
        let mut root = var;
        while let Some(&p) = self.parent.get(root as usize) {
            if p == root {
                break;
            }
            root = p;
        }
        let mut cur = var;
        while let Some(&p) = self.parent.get(cur as usize) {
            if p == root {
                break;
            }
            if let Some(slot) = self.parent.get_mut(cur as usize) {
                *slot = root;
            }
            cur = p;
        }
        root
    }

    /// Resolves `ty` transitively through the Union-Find equivalence classes
    /// and bindings, compressing variable paths along the way.
    pub fn resolve(&mut self, ty: &Ty) -> Ty {
        let mut visiting = BTreeSet::new();
        self.resolve_inner(ty, &mut visiting)
    }

    fn resolve_inner(&mut self, ty: &Ty, visiting: &mut BTreeSet<u32>) -> Ty {
        match ty {
            Ty::Var(id) => {
                let root = self.find(*id);
                if !visiting.insert(root) {
                    return Ty::Var(root);
                }
                let bound = self.bound.get(root as usize).and_then(Clone::clone);
                let out = match bound {
                    Some(b) => self.resolve_inner(&b, visiting),
                    None => Ty::Var(root),
                };
                visiting.remove(&root);
                out
            }
            Ty::Fn {
                params,
                ret,
                effects,
            } => Ty::Fn {
                params: params
                    .iter()
                    .map(|p| self.resolve_inner(p, visiting))
                    .collect(),
                ret: Box::new(self.resolve_inner(ret, visiting)),
                effects: effects.clone(),
            },
            Ty::Named(name, args) => Ty::Named(
                name.clone(),
                args.iter()
                    .map(|a| self.resolve_inner(a, visiting))
                    .collect(),
            ),
            Ty::Tuple(elems) => Ty::Tuple(
                elems
                    .iter()
                    .map(|e| self.resolve_inner(e, visiting))
                    .collect(),
            ),
            Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit => ty.clone(),
        }
    }

    fn resolve_head(&mut self, ty: &Ty) -> Ty {
        let mut current = ty.clone();
        let mut seen = BTreeSet::new();
        while let Ty::Var(id) = current {
            let root = self.find(id);
            if !seen.insert(root) {
                return Ty::Var(root);
            }
            if let Some(bound) = self.bound.get(root as usize).and_then(Clone::clone) {
                current = bound;
            } else {
                return Ty::Var(root);
            }
        }
        current
    }

    /// Iterative occurs-check: returns `true` iff `var`'s equivalence class occurs
    /// anywhere inside `ty` under current bindings.
    pub fn occurs_in(&mut self, var: u32, ty: &Ty) -> bool {
        let target_root = self.find(var);
        let mut stack: Vec<Ty> = vec![ty.clone()];
        let mut visited_roots: BTreeSet<u32> = BTreeSet::new();
        while let Some(cur) = stack.pop() {
            match cur {
                Ty::Var(v) => {
                    let root = self.find(v);
                    if root == target_root {
                        return true;
                    }
                    if visited_roots.insert(root)
                        && let Some(bound) = self.bound.get(root as usize).and_then(Clone::clone)
                    {
                        stack.push(bound);
                    }
                }
                Ty::Fn { params, ret, .. } => {
                    for p in params {
                        stack.push(p);
                    }
                    stack.push(*ret);
                }
                Ty::Named(_, args) | Ty::Tuple(args) => {
                    for a in args {
                        stack.push(a);
                    }
                }
                Ty::Int | Ty::Bool | Ty::Str | Ty::Decimal(_) | Ty::Unit => {}
            }
        }
        false
    }

    /// Unifies `expected` and `found` using Union-Find (path compression + union by rank)
    /// and occurs-check (`TypeError::InfiniteType`).
    ///
    /// # Errors
    /// Returns [`TypeError::InfiniteType`] on cyclic recursive types or
    /// [`TypeError::Mismatch`] on incompatible type constructors.
    pub fn unify(&mut self, expected: &Ty, found: &Ty) -> Result<(), TypeError> {
        let lhs = self.resolve_head(expected);
        let rhs = self.resolve_head(found);
        if lhs == rhs {
            return Ok(());
        }
        match (lhs, rhs) {
            (Ty::Var(a), Ty::Var(b)) => self.union_vars(a, b),
            (Ty::Var(v), other) => self.bind_root(v, other),
            (other, Ty::Var(v)) => self.bind_root(v, other),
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
                        context: "union-find unification".to_string(),
                    });
                }
                for (a, b) in p1.iter().zip(p2.iter()) {
                    self.unify(a, b)?;
                }
                self.unify(&r1, &r2)
            }
            (Ty::Named(n1, args1), Ty::Named(n2, args2))
                if n1 == n2 && args1.len() == args2.len() =>
            {
                for (a, b) in args1.iter().zip(args2.iter()) {
                    self.unify(a, b)?;
                }
                Ok(())
            }
            (Ty::Tuple(e1), Ty::Tuple(e2)) if e1.len() == e2.len() => {
                for (a, b) in e1.iter().zip(e2.iter()) {
                    self.unify(a, b)?;
                }
                Ok(())
            }
            (l, r) => Err(TypeError::Mismatch {
                expected: l,
                found: r,
                context: "union-find unification".to_string(),
            }),
        }
    }

    fn union_vars(&mut self, a: u32, b: u32) -> Result<(), TypeError> {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return Ok(());
        }
        let bound_a = self.bound.get(ra as usize).and_then(Clone::clone);
        let bound_b = self.bound.get(rb as usize).and_then(Clone::clone);
        if let (Some(ta), Some(tb)) = (&bound_a, &bound_b) {
            self.unify(ta, tb)?;
        }
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return Ok(());
        }
        let rank_a = self.rank.get(ra as usize).copied().unwrap_or(0);
        let rank_b = self.rank.get(rb as usize).copied().unwrap_or(0);
        let (new_root, child) = if rank_a < rank_b {
            (rb, ra)
        } else {
            if rank_a == rank_b
                && let Some(r_slot) = self.rank.get_mut(ra as usize)
            {
                *r_slot = r_slot.saturating_add(1);
            }
            (ra, rb)
        };
        if let Some(p_slot) = self.parent.get_mut(child as usize) {
            *p_slot = new_root;
        }
        let merged_bound = self
            .bound
            .get(new_root as usize)
            .and_then(Clone::clone)
            .or_else(|| self.bound.get(child as usize).and_then(Clone::clone));
        if let Some(b_slot) = self.bound.get_mut(new_root as usize) {
            *b_slot = merged_bound;
        }
        Ok(())
    }

    fn bind_root(&mut self, var: u32, ty: Ty) -> Result<(), TypeError> {
        let root = self.find(var);
        if let Ty::Var(other) = ty {
            return self.union_vars(root, other);
        }
        if self.occurs_in(root, &ty) {
            let resolved = self.resolve(&ty);
            return Err(TypeError::InfiniteType {
                var: root,
                ty: resolved,
            });
        }
        if let Some(existing) = self.bound.get(root as usize).and_then(Clone::clone) {
            return self.unify(&existing, &ty);
        }
        if let Some(slot) = self.bound.get_mut(root as usize) {
            *slot = Some(ty);
        }
        Ok(())
    }
}

// ============================================================================
// Public Entry Points
// ============================================================================

/// Lowers and statically checks a parsed [`Program`] into Stage 3 THIR.
///
/// Runs:
///
///   Protocol & generic polymorphic-recursion coherence via [`ProtocolRegistry`];
///
///   Deterministic `BTreeMap`/`BTreeSet` collection key/value type checking;
///
///   Bidirectional HM type inference, generic instantiation validation, and
///    decimal/duration literal coherence via [`TypeInferEngine`];
///
///   Rémy algebraic effect row verification with full caller->callee call-chain
///    derivation & static evidence lowering via [`crate::effect_row_solver`];
///
///   Full record, enum, field, import, and Wall 2 conservation validation via
///    [`crate::check_program`].
pub fn check_program_to_thir(program: &Program) -> Result<ThirProgram, Vec<ThirDiagnostic>> {
    check_program_thir_internal(program, false)
}

/// Lowers and statically checks a parsed [`Program`] into Stage 3 THIR while
/// additionally enforcing strict generic function arity, unconstrained type
/// parameter rejection, and protocol/type coherence rules via [`ProtocolRegistry`].
pub fn check_program_with_protocol_coherence(
    program: &crate::Program,
) -> Result<ThirProgram, Vec<ThirDiagnostic>> {
    check_program_thir_internal(program, true)
}

// ============================================================================
// Core Stage 3 THIR Implementation
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum EffectEdge {
    Call(String),
    Perform { effect_name: String, op: String },
}

enum EffectTrigger<'a> {
    Call { callee: &'a str },
    Perform { effect_name: &'a str, op: &'a str },
}

fn check_program_thir_internal(
    program: &Program,
    strict_protocol_coherence: bool,
) -> Result<ThirProgram, Vec<ThirDiagnostic>> {
    let mut diags: Vec<ThirDiagnostic> = Vec::new();
    let mut engine = TypeInferEngine::new();
    let mut unifier = UnionFindUnifier::new();

    // 1. Build lookup tables and register nominal records/enums with HM engine.
    let mut record_table: BTreeMap<String, &RecordDecl> = BTreeMap::new();
    for rec in &program.records {
        if record_table.insert(rec.name.clone(), rec).is_some() && strict_protocol_coherence {
            diags.push(ThirDiagnostic::new(
                ERR_E_COH_OVERLAP,
                rec.span,
                format!("duplicate record type declaration `{}`", rec.name),
                vec![
                    format!("coherence check on record `{}`", rec.name),
                    format!("record `{}` is already declared in this module", rec.name),
                ],
                format!(
                    "Rename or remove the duplicate `type {}` declaration.",
                    rec.name
                ),
            ));
        }
        let mut fields = BTreeMap::new();
        let empty_tps = BTreeMap::new();
        for field in &rec.fields {
            fields.insert(field.name.clone(), lower_ast_type(&field.ty, &empty_tps));
        }
        engine.register_struct(StructDef {
            name: rec.name.clone(),
            type_params: Vec::new(),
            fields,
        });
    }

    let mut enum_table: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &program.enums {
        let collides_record = record_table.contains_key(&en.name);
        let duplicate_enum = enum_table.insert(en.name.clone(), en).is_some();
        if (collides_record || duplicate_enum) && strict_protocol_coherence {
            diags.push(ThirDiagnostic::new(
                ERR_E_COH_OVERLAP,
                en.span,
                format!(
                    "type coherence conflict: enum `{}` collides with an existing type declaration",
                    en.name
                ),
                vec![
                    format!("coherence check on enum `{}`", en.name),
                    if collides_record {
                        format!(
                            "record `{}` already occupies nominal type slot `{}`",
                            en.name, en.name
                        )
                    } else {
                        format!("enum `{}` was declared more than once", en.name)
                    },
                ],
                format!("Give enum `{}` a unique nominal type name.", en.name),
            ));
        }
        let mut variants = BTreeMap::new();
        for variant_name in &en.variants {
            variants.insert(
                variant_name.clone(),
                EnumVariantDef {
                    name: variant_name.clone(),
                    fields: BTreeMap::new(),
                },
            );
        }
        engine.register_enum(EnumDef {
            name: en.name.clone(),
            type_params: Vec::new(),
            variants,
        });
    }

    let mut effect_table: BTreeMap<String, &EffectDecl> = BTreeMap::new();
    for eff in &program.effects {
        if strict_protocol_coherence {
            if record_table.contains_key(&eff.name) || enum_table.contains_key(&eff.name) {
                diags.push(ThirDiagnostic::new(
                    ERR_E_COH_OVERLAP,
                    eff.span,
                    format!(
                        "protocol/effect `{}` collides with nominal type `{}`",
                        eff.name, eff.name
                    ),
                    vec![
                        format!("protocol/type coherence check for effect `{}`", eff.name),
                        format!(
                            "`{}` is already declared as a record or enum in this module",
                            eff.name
                        ),
                    ],
                    format!(
                        "Rename effect `{}` so protocol and type namespaces stay disjoint.",
                        eff.name
                    ),
                ));
            }
            if effect_table.contains_key(&eff.name) {
                diags.push(ThirDiagnostic::new(
                    ERR_E_COH_OVERLAP,
                    eff.span,
                    format!("duplicate protocol/effect declaration `{}`", eff.name),
                    vec![
                        format!("protocol coherence check for effect `{}`", eff.name),
                        format!(
                            "effect `{}` was already registered in ProtocolRegistry",
                            eff.name
                        ),
                    ],
                    format!(
                        "Consolidate all operations under a single `effect {} {{ ... }}` block.",
                        eff.name
                    ),
                ));
            }
            let mut seen_ops = BTreeSet::new();
            for op in &eff.ops {
                if !seen_ops.insert(op.name.clone()) {
                    diags.push(ThirDiagnostic::new(
                        ERR_E_COH_OVERLAP,
                        op.span,
                        format!(
                            "duplicate operation `{}` in protocol/effect `{}`",
                            op.name, eff.name
                        ),
                        vec![
                            format!("checking operations of effect `{}`", eff.name),
                            format!("operation `{}` declared more than once", op.name),
                        ],
                        format!(
                            "Remove or rename the duplicate operation `{}` in `effect {}`.",
                            op.name, eff.name
                        ),
                    ));
                }
            }
        }
        effect_table.insert(eff.name.clone(), eff);
    }

    let mut fn_table: BTreeMap<String, &FnDecl> = BTreeMap::new();
    for func in &program.functions {
        fn_table.insert(func.name.clone(), func);
    }

    // 1b. Validate deterministic BTree collection key/value types and nominal
    //     references across all record fields, effect ops, and function signatures.
    let empty_tp_set: BTreeSet<String> = BTreeSet::new();
    for rec in &program.records {
        for field in &rec.fields {
            validate_ast_type(
                &field.ty,
                field.span,
                &format!("field `{}` of record `{}`", field.name, rec.name),
                &record_table,
                &enum_table,
                &empty_tp_set,
                &mut diags,
            );
        }
    }
    for eff in &program.effects {
        for op in &eff.ops {
            for param in &op.params {
                let param_ctx = format!(
                    "parameter `{}` of effect op `{}.{}`",
                    param.name, eff.name, op.name
                );
                reject_inferred_on_boundary(&param.ty, param.span, &param_ctx, &mut diags);
                validate_ast_type(
                    &param.ty,
                    param.span,
                    &param_ctx,
                    &record_table,
                    &enum_table,
                    &empty_tp_set,
                    &mut diags,
                );
            }
            let ret_ctx = format!("return type of effect op `{}.{}`", eff.name, op.name);
            reject_inferred_on_boundary(&op.ret_ty, op.span, &ret_ctx, &mut diags);
            validate_ast_type(
                &op.ret_ty,
                op.span,
                &ret_ctx,
                &record_table,
                &enum_table,
                &empty_tp_set,
                &mut diags,
            );
        }
    }
    for func in &program.functions {
        // Validate generic type parameter declarations (no duplicates, no primitive shadowing).
        let mut seen_tps: BTreeSet<String> = BTreeSet::new();
        for tp in &func.type_params {
            if !seen_tps.insert(tp.clone()) {
                diags.push(ThirDiagnostic::new(
                    ERR_E_TYP_ARITY_MISMATCH,
                    func.span,
                    format!(
                        "duplicate generic type parameter `{tp}` on function `{}`",
                        func.name
                    ),
                    vec![
                        format!("checking generic signature of function `{}`", func.name),
                        format!("type parameter list: <{}>", func.type_params.join(", ")),
                        format!("`{tp}` is declared more than once"),
                    ],
                    format!(
                        "Remove the duplicate type parameter `{tp}` from `fn {}<...>`.",
                        func.name
                    ),
                ));
            }
            if matches!(
                tp.as_str(),
                "Int" | "Bool" | "Unit" | "String" | "Text" | "Str"
            ) {
                diags.push(ThirDiagnostic::new(
                    ERR_E_TYP_ARITY_MISMATCH,
                    func.span,
                    format!(
                        "generic type parameter `{tp}` on function `{}` shadows built-in type `{tp}`",
                        func.name
                    ),
                    vec![
                        format!("checking generic signature of function `{}`", func.name),
                        format!("`{tp}` is a reserved built-in type name"),
                    ],
                    format!("Rename generic type parameter `{tp}` (e.g. `T`, `U`, `K`, `V`)."),
                ));
            }
        }

        for param in &func.params {
            validate_ast_type(
                &param.ty,
                param.span,
                &format!("parameter `{}` of function `{}`", param.name, func.name),
                &record_table,
                &enum_table,
                &seen_tps,
                &mut diags,
            );
        }
        validate_ast_type(
            &func.ret_ty,
            func.span,
            &format!("return type of function `{}`", func.name),
            &record_table,
            &enum_table,
            &seen_tps,
            &mut diags,
        );

        if strict_protocol_coherence {
            for eff_name in &func.effects {
                if !effect_table.contains_key(eff_name) {
                    diags.push(ThirDiagnostic::new(
                        ERR_E_COH_UNKNOWN_PROTOCOL,
                        func.span,
                        format!(
                            "function `{}` declares undeclared effect `{eff_name}` in `with` clause",
                            func.name
                        ),
                        vec![
                            format!("checking effect row of function `{}`", func.name),
                            format!("`{eff_name}` is not registered in module ProtocolRegistry"),
                        ],
                        format!("Declare `effect {eff_name} {{ ... }}` before referencing it in `with {eff_name}`."),
                    ));
                }
            }
        }
    }

    // 2. Register protocols and generic function templates for coherence &
    //    static polymorphic recursion verification.
    let crate_owner = program
        .module
        .as_ref()
        .map(|m| m.path.join("."))
        .unwrap_or_else(|| "main".to_string());
    let mut protocol_registry = ProtocolRegistry::new(crate_owner.clone());

    for rec in &program.records {
        protocol_registry.register_type_owner(rec.name.clone(), crate_owner.clone());
    }
    for en in &program.enums {
        protocol_registry.register_type_owner(en.name.clone(), crate_owner.clone());
    }
    for eff in &program.effects {
        let mut methods = BTreeMap::new();
        for op in &eff.ops {
            let sig: Vec<String> = op.params.iter().map(|p| p.ty.to_gift_string()).collect();
            methods.insert(op.name.clone(), sig);
        }
        protocol_registry.register_protocol(ProtocolDef {
            name: eff.name.clone(),
            methods,
        });
    }

    for func in &program.functions {
        if !func.type_params.is_empty() {
            let fn_params: Vec<(String, String)> = func
                .params
                .iter()
                .map(|p| (p.name.clone(), p.ty.to_gift_string()))
                .collect();
            let recursive_calls = collect_generic_call_edges(&func.body, &fn_table);
            protocol_registry.register_generic_function(
                func.name.clone(),
                func.type_params.clone(),
                fn_params,
                func.ret_ty.to_gift_string(),
                format!("/* body of {} */", func.name),
                recursive_calls,
            );
        }
    }

    if let Err(coh_err) = protocol_registry.check_poly_recursion_all() {
        diags.push(coherence_error_to_diag(&coh_err, Span::zero()));
    }

    // 2b. Build deterministic function call/effect graph for full caller->callee
    //     call-chain derivation in effect containment diagnostics.
    let mut effect_call_graph: BTreeMap<String, Vec<EffectEdge>> = BTreeMap::new();
    for func in &program.functions {
        let mut edges = Vec::new();
        collect_effect_edges_in_block(&func.body, &mut edges);
        effect_call_graph.insert(func.name.clone(), edges);
    }

    // 3. Populate global polymorphic typing environment with all functions.
    let mut global_env = TypeEnv::new();
    for func in &program.functions {
        let mut tp_vars: BTreeMap<String, u32> = BTreeMap::new();
        let mut quantified: Vec<u32> = Vec::with_capacity(func.type_params.len());
        for tp in &func.type_params {
            let var_id = engine.fresh_var_id();
            tp_vars.insert(tp.clone(), var_id);
            quantified.push(var_id);
        }
        let param_tys: Vec<Ty> = func
            .params
            .iter()
            .map(|p| lower_ast_type(&p.ty, &tp_vars))
            .collect();
        let ret_ty = lower_ast_type(&func.ret_ty, &tp_vars);
        let fn_ty = Ty::Fn {
            params: param_tys,
            ret: Box::new(ret_ty),
            effects: func.effects.clone(),
        };
        let scheme = if quantified.is_empty() {
            TypeScheme::mono(fn_ty)
        } else {
            TypeScheme::poly(quantified, fn_ty)
        };
        global_env.insert(func.name.clone(), scheme);
    }

    // 4. Lower and verify every function with HM inference + Rémy effect rows.
    let mut thir_functions: BTreeMap<String, ThirFunction> = BTreeMap::new();
    let mut total_checked_exprs: usize = 0;
    let mut recorded_generic_instantiations: Vec<(String, Vec<String>, Span)> = Vec::new();

    for func in &program.functions {
        let declared_row = if func.effects.is_empty() {
            EffectRow::pure()
        } else {
            EffectRow::closed(func.effects.iter().cloned())
        };

        // Inside the function's own body, type parameters are treated as rigid
        // nominal types (`Ty::Named(tp, [])`) so the body cannot silently unify
        // an unconstrained `T` with a concrete type like `Int`.
        let rigid_tps = BTreeMap::new();
        let expected_ret = lower_ast_type(&func.ret_ty, &rigid_tps);
        let fn_tp_set: BTreeSet<String> = func.type_params.iter().cloned().collect();

        let mut fn_env = global_env.clone();
        for param in &func.params {
            let p_ty = lower_ast_type(&param.ty, &rigid_tps);
            fn_env.insert_mono(param.name.clone(), p_ty);
        }

        let mut ctx = FnLowerCtx {
            engine: &mut engine,
            unifier: &mut unifier,
            record_table: &record_table,
            enum_table: &enum_table,
            effect_table: &effect_table,
            fn_table: &fn_table,
            effect_call_graph: &effect_call_graph,
            current_fn: func,
            current_fn_tps: &fn_tp_set,
            declared_row: &declared_row,
            expected_ret: &expected_ret,
            strict_protocol_coherence,
            checked_expr_count: 0,
            generic_instantiations: &mut recorded_generic_instantiations,
            diags: &mut diags,
        };

        let body_ty = ctx.check_block(&fn_env, &func.body);
        let ends_with_return = matches!(func.body.stmts.last(), Some(Stmt::Return { .. }));
        let ret_was_inferred = ty_contains_inferred(&expected_ret);

        let final_inferred_ret = match body_ty {
            Some(actual_ty) => {
                let resolved_actual = ctx.unifier.resolve(&ctx.engine.apply(&actual_ty));
                if !ret_was_inferred
                    && let Err(err) = ctx.engine.unify(&expected_ret, &resolved_actual)
                {
                    ctx.diags.push(type_error_to_diag(
                        &err,
                        func.span,
                        format!(
                            "function `{}` return type mismatch: declared `{expected_ret}`, body inferred `{resolved_actual}`",
                            func.name
                        ),
                        vec![
                            format!("checking function `{}`", func.name),
                            format!("declared return type: {expected_ret}"),
                            format!("inferred body type: {resolved_actual}"),
                        ],
                    ));
                }
                ctx.unifier.resolve(&ctx.engine.apply(&resolved_actual))
            }
            None => {
                if ends_with_return {
                    ctx.unifier.resolve(&ctx.engine.apply(&expected_ret))
                } else {
                    if !ret_was_inferred
                        && let Err(err) = ctx.engine.unify(&expected_ret, &Ty::Unit)
                    {
                        ctx.diags.push(type_error_to_diag(
                            &err,
                            func.span,
                            format!(
                                "function `{}` declares return type `{expected_ret}` but produces `()`",
                                func.name
                            ),
                            vec![
                                format!("checking function `{}`", func.name),
                                format!("declared return type: {expected_ret}"),
                                "block has no trailing expression or return statement".to_string(),
                            ],
                        ));
                    }
                    Ty::Unit
                }
            }
        };

        total_checked_exprs += ctx.checked_expr_count;
        let evidence_lowering = lower_to_static_evidence(&func.name, &declared_row);

        thir_functions.insert(
            func.name.clone(),
            ThirFunction {
                name: func.name.clone(),
                inferred_ret: final_inferred_ret,
                effect_row: declared_row,
                evidence_lowering,
            },
        );
    }

    // 4b. In strict protocol coherence mode, verify every concrete generic
    //     instantiation against ProtocolRegistry::monomorphize (validating
    //     generic arity and polymorphic-recursion-free specialization).
    if strict_protocol_coherence {
        for (callee_name, type_args, call_span) in &recorded_generic_instantiations {
            if let Err(coh_err) = protocol_registry.monomorphize(callee_name, type_args) {
                diags.push(coherence_error_to_diag(&coh_err, *call_span));
            }
        }
    }

    // 5. Run full frontend checker for record/enum/field/import/Wall-2 validation
    //    and merge any diagnostics not already reported by Stage 3 passes.
    if let Err(frontend_diags) = crate::check_program(program) {
        let mut seen: BTreeSet<(String, usize, usize)> = diags
            .iter()
            .map(|d| (d.code.clone(), d.span.start, d.span.end))
            .collect();
        for fdiag in frontend_diags {
            let key = (fdiag.code.clone(), fdiag.span.start, fdiag.span.end);
            if seen.insert(key) {
                diags.push(frontend_diag_to_thir(fdiag));
            }
        }
    }

    // 6. Run native HIR -> FinalParadigmChecker bridge for MVS-2A paradigm,
    //    Maranget exhaustiveness/redundancy, and runtime type-inspection checks.
    merge_final_paradigm_diagnostics(program, &mut diags);

    let (type_obligations, type_methods) = match extract_type_members_from_program(program) {
        Ok(members) => members,
        Err(member_diags) => {
            diags.extend(member_diags);
            (BTreeMap::new(), BTreeMap::new())
        }
    };

    if diags.is_empty() {
        Ok(ThirProgram {
            functions: thir_functions,
            type_obligations,
            type_methods,
            checked_expr_count: total_checked_exprs,
        })
    } else {
        Err(diags)
    }
}

// ============================================================================
// Submodules
// ============================================================================

mod diagnostics;
mod lowering;
mod type_members;
mod validation;

pub use type_members::{
    ThirTypeMethod, TypeObligation, TypeObligationKind, check_program_to_thir_with_source,
    check_program_to_thir_with_type_members, extract_type_members_from_p1_source,
    extract_type_members_from_program,
};

use diagnostics::*;
use lowering::*;
use validation::*;

// ============================================================================
// P-1 Stage 3 Static Semantics & EB-2 Three-Zone Type/Effect Checker (Submodule)
// ============================================================================

#[path = "../../passes/thir_pass.rs"]
mod p1_thir_pass;
pub use p1_thir_pass::*;

/// Stage 3 P-1 THIR entry point wiring [`crate::unified_paradigm_checker`] into
/// [`p1_thir_pass::check_p1_program_to_thir`] as the single source of truth for
/// MVS-2A `E-PAR-*` diagnostics (`OPEN_GAPS.md §3.6`).
pub fn check_p1_program_to_thir(
    program: &crate::Program,
    source: &str,
) -> Result<p1_thir_pass::P1ThirCheckSummary, Vec<String>> {
    match p1_thir_pass::check_p1_program_to_thir(program, source) {
        Ok(summary) => {
            let mut paradigm_diags = Vec::new();
            merge_p1_final_paradigm_diagnostics(program, &mut paradigm_diags);
            if paradigm_diags.is_empty() {
                Ok(summary)
            } else {
                Err(paradigm_diags)
            }
        }
        Err(mut diags) => {
            merge_p1_final_paradigm_diagnostics(program, &mut diags);
            Err(diags)
        }
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests;
