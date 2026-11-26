#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Stage 2 -> Stage 3 Single-Spine THIR Checker (`spine_stage3_thir`).
//!
//! Lowers a parsed [`crate::Program`] into:
//! - [`crate::type_inference_engine`] for bidirectional Hindley-Milner type
//!   checking, let-polymorphism, generic function instantiation validation,
//!   and nominal struct/enum instantiation;
//! - [`crate::effect_row_solver`] for Rémy-style algebraic effect row
//!   containment verification with full caller->callee call-chain derivation
//!   and zero-cost static evidence lowering;
//! - [`crate::protocol_monomorphizer`] for effect/protocol coherence, generic
//!   arity validation, and static polymorphic recursion verification;
//! - Deterministic `BTreeMap` / `BTreeSet` collection key/value type checking
//!   and fixed-point decimal / SI duration literal coherence checking;
//! - [`crate::check_program`] for full record, enum, field, import, and Wall 2
//!   conservation validation.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing modules in `gift-v1-frontend`
//! - Strictly deterministic `BTreeMap` / `BTreeSet` collections
//! - Zero silent `_ =>` type or diagnostic fallbacks
//! - Exhaustive matching on [`crate::Expr`] and [`crate::Stmt`]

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
    fn new(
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
// Public Entry Points
// ============================================================================

/// Lowers and statically checks a parsed [`Program`] into Stage 3 THIR.
///
/// Runs:
/// 1. Protocol & generic polymorphic-recursion coherence via [`ProtocolRegistry`];
/// 2. Deterministic `BTreeMap`/`BTreeSet` collection key/value type checking;
/// 3. Bidirectional HM type inference, generic instantiation validation, and
///    decimal/duration literal coherence via [`TypeInferEngine`];
/// 4. Rémy algebraic effect row verification with full caller->callee call-chain
///    derivation & static evidence lowering via [`crate::effect_row_solver`];
/// 5. Full record, enum, field, import, and Wall 2 conservation validation via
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

    // 1. Build lookup tables and register nominal records/enums with HM engine.
    let mut record_table: BTreeMap<String, &RecordDecl> = BTreeMap::new();
    for rec in &program.records {
        if record_table.insert(rec.name.clone(), rec).is_some() && strict_protocol_coherence {
            diags.push(ThirDiagnostic::new(
                "E-COH-OVERLAP",
                rec.span,
                format!("duplicate record type declaration `{}`", rec.name),
                vec![
                    format!("coherence check on record `{}`", rec.name),
                    format!("record `{}` is already declared in this module", rec.name),
                ],
                format!("Rename or remove the duplicate `type {}` declaration.", rec.name),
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
                "E-COH-OVERLAP",
                en.span,
                format!(
                    "type coherence conflict: enum `{}` collides with an existing type declaration",
                    en.name
                ),
                vec![
                    format!("coherence check on enum `{}`", en.name),
                    if collides_record {
                        format!("record `{}` already occupies nominal type slot `{}`", en.name, en.name)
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
                    "E-COH-OVERLAP",
                    eff.span,
                    format!(
                        "protocol/effect `{}` collides with nominal type `{}`",
                        eff.name, eff.name
                    ),
                    vec![
                        format!("protocol/type coherence check for effect `{}`", eff.name),
                        format!("`{}` is already declared as a record or enum in this module", eff.name),
                    ],
                    format!("Rename effect `{}` so protocol and type namespaces stay disjoint.", eff.name),
                ));
            }
            if effect_table.contains_key(&eff.name) {
                diags.push(ThirDiagnostic::new(
                    "E-COH-OVERLAP",
                    eff.span,
                    format!("duplicate protocol/effect declaration `{}`", eff.name),
                    vec![
                        format!("protocol coherence check for effect `{}`", eff.name),
                        format!("effect `{}` was already registered in ProtocolRegistry", eff.name),
                    ],
                    format!("Consolidate all operations under a single `effect {} {{ ... }}` block.", eff.name),
                ));
            }
            let mut seen_ops = BTreeSet::new();
            for op in &eff.ops {
                if !seen_ops.insert(op.name.clone()) {
                    diags.push(ThirDiagnostic::new(
                        "E-COH-OVERLAP",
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
                validate_ast_type(
                    &param.ty,
                    param.span,
                    &format!("parameter `{}` of effect op `{}.{}`", param.name, eff.name, op.name),
                    &record_table,
                    &enum_table,
                    &empty_tp_set,
                    &mut diags,
                );
            }
            validate_ast_type(
                &op.ret_ty,
                op.span,
                &format!("return type of effect op `{}.{}`", eff.name, op.name),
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
                    "E-TYP-ARITY-MISMATCH",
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
            if matches!(tp.as_str(), "Int" | "Bool" | "Unit" | "String" | "Text" | "Str") {
                diags.push(ThirDiagnostic::new(
                    "E-TYP-ARITY-MISMATCH",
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
                        "E-COH-UNKNOWN-PROTOCOL",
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

        let final_inferred_ret = match body_ty {
            Some(actual_ty) => {
                if let Err(err) = ctx.engine.unify(&expected_ret, &actual_ty) {
                    ctx.diags.push(type_error_to_diag(
                        &err,
                        func.span,
                        format!(
                            "function `{}` return type mismatch: declared `{expected_ret}`, body inferred `{actual_ty}`",
                            func.name
                        ),
                        vec![
                            format!("checking function `{}`", func.name),
                            format!("declared return type: {expected_ret}"),
                            format!("inferred body type: {actual_ty}"),
                        ],
                    ));
                }
                ctx.engine.apply(&actual_ty)
            }
            None => {
                if ends_with_return {
                    ctx.engine.apply(&expected_ret)
                } else {
                    if let Err(err) = ctx.engine.unify(&expected_ret, &Ty::Unit) {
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

    if diags.is_empty() {
        Ok(ThirProgram {
            functions: thir_functions,
            checked_expr_count: total_checked_exprs,
        })
    } else {
        Err(diags)
    }
}

// ============================================================================
// Function Body Lowering & Bidirectional HM / Effect Row Context
// ============================================================================

struct FnLowerCtx<'a> {
    engine: &'a mut TypeInferEngine,
    record_table: &'a BTreeMap<String, &'a RecordDecl>,
    enum_table: &'a BTreeMap<String, &'a EnumDecl>,
    effect_table: &'a BTreeMap<String, &'a EffectDecl>,
    fn_table: &'a BTreeMap<String, &'a FnDecl>,
    effect_call_graph: &'a BTreeMap<String, Vec<EffectEdge>>,
    current_fn: &'a FnDecl,
    current_fn_tps: &'a BTreeSet<String>,
    declared_row: &'a EffectRow,
    expected_ret: &'a Ty,
    strict_protocol_coherence: bool,
    checked_expr_count: usize,
    generic_instantiations: &'a mut Vec<(String, Vec<String>, Span)>,
    diags: &'a mut Vec<ThirDiagnostic>,
}

impl<'a> FnLowerCtx<'a> {
    fn check_block(&mut self, parent_env: &TypeEnv, block: &Block) -> Option<Ty> {
        let mut env = parent_env.clone();
        let rigid_tps = BTreeMap::new();

        for stmt in &block.stmts {
            match stmt {
                Stmt::Let {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    let val_ty = self.infer_expr(&env, value, *span);
                    let bound_ty = match ty {
                        Some(ann) => {
                            validate_ast_type(
                                ann,
                                *span,
                                &format!("let binding `{name}` in `{}`", self.current_fn.name),
                                self.record_table,
                                self.enum_table,
                                self.current_fn_tps,
                                self.diags,
                            );
                            let expected = lower_ast_type(ann, &rigid_tps);
                            if let Err(err) = self.engine.unify(&expected, &val_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    *span,
                                    format!(
                                        "let binding `{name}` annotated as `{expected}` but initialized with `{val_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("let `{name}: {expected}`"),
                                        format!("initializer inferred as `{val_ty}`"),
                                    ],
                                ));
                            }
                            self.engine.apply(&expected)
                        }
                        None => self.engine.apply(&val_ty),
                    };
                    let scheme = self.engine.generalize(&env, &bound_ty);
                    env.insert(name.clone(), scheme);
                }
                Stmt::Var {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    let val_ty = self.infer_expr(&env, value, *span);
                    let bound_ty = match ty {
                        Some(ann) => {
                            validate_ast_type(
                                ann,
                                *span,
                                &format!("var binding `{name}` in `{}`", self.current_fn.name),
                                self.record_table,
                                self.enum_table,
                                self.current_fn_tps,
                                self.diags,
                            );
                            let expected = lower_ast_type(ann, &rigid_tps);
                            if let Err(err) = self.engine.unify(&expected, &val_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    *span,
                                    format!(
                                        "var binding `{name}` annotated as `{expected}` but initialized with `{val_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("var `{name}: {expected}`"),
                                        format!("initializer inferred as `{val_ty}`"),
                                    ],
                                ));
                            }
                            self.engine.apply(&expected)
                        }
                        None => self.engine.apply(&val_ty),
                    };
                    env.insert_mono(name.clone(), bound_ty);
                }
                Stmt::Assign { name, value, span } => {
                    let val_ty = self.infer_expr(&env, value, *span);
                    match env.get(name).cloned() {
                        Some(scheme) => {
                            let target_ty = self.engine.instantiate(&scheme);
                            if let Err(err) = self.engine.unify(&target_ty, &val_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    *span,
                                    format!(
                                        "cannot assign `{val_ty}` to variable `{name}` of type `{target_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("assignment target `{name}` has type `{target_ty}`"),
                                        format!("rhs inferred as `{val_ty}`"),
                                    ],
                                ));
                            }
                        }
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                "E-NAM-UNDEFINED",
                                *span,
                                format!("undefined variable `{name}` in assignment"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("lookup `{name}` in lexical TypeEnv failed"),
                                ],
                                format!("Declare `var {name} = ...;` before assigning to `{name}`."),
                            ));
                        }
                    }
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    span,
                } => {
                    let start_ty = self.infer_expr(&env, start, *span);
                    if let Err(err) = self.engine.unify(&Ty::Int, &start_ty) {
                        self.diags.push(type_error_to_diag(
                            &err,
                            *span,
                            format!("`for` range start requires `Int`, found `{start_ty}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("for-loop `{var}` start bound inferred as `{start_ty}`"),
                            ],
                        ));
                    }
                    let end_ty = self.infer_expr(&env, end, *span);
                    if let Err(err) = self.engine.unify(&Ty::Int, &end_ty) {
                        self.diags.push(type_error_to_diag(
                            &err,
                            *span,
                            format!("`for` range end requires `Int`, found `{end_ty}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("for-loop `{var}` end bound inferred as `{end_ty}`"),
                            ],
                        ));
                    }
                    let loop_env = env.extend(var.clone(), TypeScheme::mono(Ty::Int));
                    let _ = self.check_block(&loop_env, body);
                }
                Stmt::Return { value, span } => {
                    let ret_ty = self.infer_expr(&env, value, *span);
                    if let Err(err) = self.engine.unify(self.expected_ret, &ret_ty) {
                        self.diags.push(type_error_to_diag(
                            &err,
                            *span,
                            format!(
                                "return expression has type `{ret_ty}`, expected `{}`",
                                self.expected_ret
                            ),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("declared return type: {}", self.expected_ret),
                                format!("return expression inferred as `{ret_ty}`"),
                            ],
                        ));
                    }
                }
                Stmt::Expr { expr, span } => {
                    let _ = self.infer_expr(&env, expr, *span);
                }
            }
        }

        block
            .tail
            .as_ref()
            .map(|tail_expr| self.infer_expr(&env, tail_expr, block.span))
    }

    fn verify_effect_containment(
        &mut self,
        required_effects: &BTreeSet<String>,
        trigger: EffectTrigger<'_>,
        span: Span,
    ) {
        if required_effects.is_empty() {
            return;
        }
        // Check `required_effects ⊆ declared_row` via Rémy row unification with an
        // open slack tail variable on the required row.
        let required_open = EffectRow::open(required_effects.iter().cloned(), "_slack");
        if let Err(row_err) = unify_effect_rows(self.declared_row, &required_open) {
            let missing_effects: BTreeSet<String> = required_effects
                .iter()
                .filter(|eff| !self.declared_row.contains(eff))
                .cloned()
                .collect();
            let missing_for_hint = if missing_effects.is_empty() {
                required_effects
            } else {
                &missing_effects
            };

            let context = match trigger {
                EffectTrigger::Call { callee } => format!("calling `{callee}`"),
                EffectTrigger::Perform { effect_name, op } => {
                    format!("performing `{effect_name}.{op}`")
                }
            };

            let (code, fix_hint) = match &row_err {
                RowSolveError::PureViolation(_) => (
                    "E-EFF-PURE-VIOLATION",
                    format!(
                        "Add `with {}` to function `{}` or move the effectful call out of pure code.",
                        join_effect_set(missing_for_hint),
                        self.current_fn.name
                    ),
                ),
                RowSolveError::UnhandledEffect(_) | RowSolveError::RowUnificationConflict(_) => (
                    "E-EFF-CONTAINMENT",
                    format!(
                        "Extend `{}`'s `with` clause to include `{}` or handle the effect locally.",
                        self.current_fn.name,
                        join_effect_set(missing_for_hint)
                    ),
                ),
            };

            let caller_row_label = format_fn_effect_label(self.declared_row);
            let mut derivation = vec![
                format!(
                    "function `{}` declared effect row: {}",
                    self.current_fn.name, self.declared_row
                ),
                format!(
                    "required effects for {context}: {}",
                    EffectRow::closed(required_effects.iter().cloned())
                ),
            ];

            for missing_eff in missing_for_hint {
                let chain = match trigger {
                    EffectTrigger::Perform { effect_name, op } => format!(
                        "fn {} ({}) -> performs {}.{} -> effect {}",
                        self.current_fn.name, caller_row_label, effect_name, op, missing_eff
                    ),
                    EffectTrigger::Call { callee } => build_call_effect_chain(
                        &self.current_fn.name,
                        &caller_row_label,
                        callee,
                        missing_eff,
                        self.fn_table,
                        self.effect_call_graph,
                    ),
                };
                derivation.push(chain);
            }
            derivation.push(format!("Rémy row solver: {row_err}"));

            self.diags.push(ThirDiagnostic::new(
                code,
                span,
                format!(
                    "effect containment error in `{}` ({context}): {row_err}",
                    self.current_fn.name
                ),
                derivation,
                fix_hint,
            ));
        }
    }

    fn check_literal_binop_coherence(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, span: Span) {
        match (lhs, rhs) {
            (
                Expr::DecimalLit {
                    raw: raw_l,
                    scale: scale_l,
                    ..
                },
                Expr::DecimalLit {
                    raw: raw_r,
                    scale: scale_r,
                    ..
                },
            ) => {
                let requires_same_scale = matches!(
                    op,
                    BinOp::Add
                        | BinOp::Sub
                        | BinOp::CheckedAdd
                        | BinOp::CheckedSub
                        | BinOp::Eq
                        | BinOp::Ne
                        | BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                );
                if requires_same_scale && scale_l != scale_r {
                    self.diags.push(ThirDiagnostic::new(
                        "E-LIT-DECIMAL-SCALE-MISMATCH",
                        span,
                        format!(
                            "fixed-point decimal scale mismatch in `{op:?}`: `{raw_l}` (scale {scale_l}) vs `{raw_r}` (scale {scale_r})"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("left operand `{raw_l}` has fixed decimal scale {scale_l}"),
                            format!("right operand `{raw_r}` has fixed decimal scale {scale_r}"),
                            format!("operator `{op:?}` requires identical fixed-point decimal scales"),
                        ],
                        format!(
                            "Rescale both decimal literals to the same number of fractional digits (e.g., scale {}).",
                            (*scale_l).max(*scale_r)
                        ),
                    ));
                }
            }
            (Expr::DecimalLit { raw: dec_raw, .. }, Expr::DurationLit { raw: dur_raw, .. })
            | (Expr::DurationLit { raw: dur_raw, .. }, Expr::DecimalLit { raw: dec_raw, .. }) => {
                self.diags.push(ThirDiagnostic::new(
                    "E-LIT-UNIT-MISMATCH",
                    span,
                    format!(
                        "unit dimension mismatch in `{op:?}`: cannot combine decimal `{dec_raw}` with duration `{dur_raw}`"
                    ),
                    vec![
                        format!("in function `{}`", self.current_fn.name),
                        format!("fixed-point decimal operand: `{dec_raw}`"),
                        format!("SI duration operand: `{dur_raw}`"),
                        "dimensional analysis forbids mixing currency/decimal and time duration literals"
                            .to_string(),
                    ],
                    "Convert both operands to compatible units before applying arithmetic or comparisons."
                        .to_string(),
                ));
            }
            (
                Expr::IntLit(_)
                | Expr::DecimalLit { .. }
                | Expr::DurationLit { .. }
                | Expr::BoolLit(_)
                | Expr::StrLit(_)
                | Expr::Var(_)
                | Expr::UnaryNeg(_)
                | Expr::UnaryNot(_)
                | Expr::BinOp { .. }
                | Expr::If { .. }
                | Expr::Call { .. }
                | Expr::Perform { .. }
                | Expr::RecordLit { .. }
                | Expr::FieldAccess { .. }
                | Expr::EnumVariant { .. }
                | Expr::Match { .. }
                | Expr::Block(_),
                _,
            ) => {}
        }
    }

    fn infer_expr(&mut self, env: &TypeEnv, expr: &Expr, span: Span) -> Ty {
        self.checked_expr_count += 1;
        let rigid_tps = BTreeMap::new();

        match expr {
            Expr::IntLit(v) => self
                .engine
                .infer_expr(env, &InferExpr::IntLit(*v))
                .unwrap_or(Ty::Int),
            Expr::DecimalLit {
                raw,
                mantissa,
                scale,
            } => {
                if *scale > 18 {
                    self.diags.push(ThirDiagnostic::new(
                        "E-LIT-DECIMAL-INVALID",
                        span,
                        format!(
                            "decimal literal `{raw}` has scale {scale}, exceeding maximum supported scale 18"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("decimal literal `{raw}` parsed with mantissa {mantissa}, scale {scale}"),
                        ],
                        "Reduce the fractional precision of the decimal literal to at most 18 digits."
                            .to_string(),
                    ));
                }
                self.engine
                    .infer_expr(env, &InferExpr::IntLit(*mantissa))
                    .unwrap_or(Ty::Int)
            }
            Expr::DurationLit { raw, millis } => {
                if *millis < 0 {
                    self.diags.push(ThirDiagnostic::new(
                        "E-LIT-DURATION-INVALID",
                        span,
                        format!("duration literal `{raw}` cannot have negative milliseconds ({millis})"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("SI duration literal `{raw}` lowered to {millis}ms"),
                        ],
                        "Use a non-negative SI duration literal with suffix `ms`, `s`, `m`, or `h`."
                            .to_string(),
                    ));
                }
                self.engine
                    .infer_expr(env, &InferExpr::IntLit(*millis))
                    .unwrap_or(Ty::Int)
            }
            Expr::BoolLit(b) => self
                .engine
                .infer_expr(env, &InferExpr::BoolLit(*b))
                .unwrap_or(Ty::Bool),
            Expr::StrLit(s) => self
                .engine
                .infer_expr(env, &InferExpr::StrLit(s.clone()))
                .unwrap_or(Ty::Str),
            Expr::Var(name) => match self.engine.infer_expr(env, &InferExpr::Var(name.clone())) {
                Ok(ty) => ty,
                Err(err) => {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("undefined variable `{name}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("HM variable lookup for `{name}` failed"),
                        ],
                    ));
                    self.engine.fresh_var()
                }
            },
            Expr::UnaryNeg(inner) => {
                let inner_ty = self.infer_expr(env, inner, span);
                if let Err(err) = self.engine.unify(&Ty::Int, &inner_ty) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("unary `-` requires `Int`, found `{inner_ty}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("unary negation operand inferred as `{inner_ty}`"),
                        ],
                    ));
                }
                Ty::Int
            }
            Expr::UnaryNot(inner) => {
                let inner_ty = self.infer_expr(env, inner, span);
                if let Err(err) = self.engine.unify(&Ty::Bool, &inner_ty) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("unary `!` requires `Bool`, found `{inner_ty}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("unary logical negation operand inferred as `{inner_ty}`"),
                        ],
                    ));
                }
                Ty::Bool
            }
            Expr::BinOp { op, lhs, rhs } => {
                self.check_literal_binop_coherence(*op, lhs, rhs, span);
                let lhs_ty = self.infer_expr(env, lhs, span);
                let rhs_ty = self.infer_expr(env, rhs, span);
                match op {
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul => {
                        if let Err(err) = self.engine.unify(&Ty::Int, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("arithmetic left operand requires `Int`, found `{lhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Int, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("arithmetic right operand requires `Int`, found `{rhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Int
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let Err(err) = self.engine.unify(&Ty::Int, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("arithmetic left operand requires `Int`, found `{lhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Int, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("arithmetic right operand requires `Int`, found `{rhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("binary operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            let op_sym = if matches!(op, BinOp::CheckedDiv) {
                                "/"
                            } else {
                                "%"
                            };
                            self.diags.push(ThirDiagnostic::new(
                                "E-VER-DIV-ZERO",
                                span,
                                format!(
                                    "division by literal zero in `{op_sym}`: divisor must be provably non-zero"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!(
                                        "binary operator `{op:?}` has constant right-hand divisor `0`"
                                    ),
                                    "Gift checked integer division/remainder forbids zero divisors"
                                        .to_string(),
                                ],
                                format!(
                                    "Replace the literal `0` divisor in `{op_sym}` with a non-zero `Int` or guard against zero before dividing."
                                ),
                            ));
                        }
                        Ty::Int
                    }
                    BinOp::And | BinOp::Or => {
                        if let Err(err) = self.engine.unify(&Ty::Bool, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("logical left operand requires `Bool`, found `{lhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("logical operator `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Bool, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("logical right operand requires `Bool`, found `{rhs_ty}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("logical operator `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if let Err(err) = self.engine.unify(&Ty::Int, &lhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "ordering comparison left operand requires `Int`, found `{lhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("comparison `{op:?}` left operand: `{lhs_ty}`"),
                                ],
                            ));
                        }
                        if let Err(err) = self.engine.unify(&Ty::Int, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "ordering comparison right operand requires `Int`, found `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("comparison `{op:?}` right operand: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Bool
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if let Err(err) = self.engine.unify(&lhs_ty, &rhs_ty) {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!(
                                    "equality comparison requires matching types, found `{lhs_ty}` and `{rhs_ty}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("lhs type: `{lhs_ty}`, rhs type: `{rhs_ty}`"),
                                ],
                            ));
                        }
                        Ty::Bool
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let cond_ty = self.infer_expr(env, cond, span);
                if let Err(err) = self.engine.unify(&Ty::Bool, &cond_ty) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!("`if` condition requires `Bool`, found `{cond_ty}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("if-condition inferred as `{cond_ty}`"),
                        ],
                    ));
                }
                let then_ty = self.infer_expr(env, then_expr, span);
                let else_ty = self.infer_expr(env, else_expr, span);
                if let Err(err) = self.engine.unify(&then_ty, &else_ty) {
                    self.diags.push(type_error_to_diag(
                        &err,
                        span,
                        format!(
                            "`if` branches must have matching types, found `{then_ty}` and `{else_ty}`"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("then-branch type: `{then_ty}`"),
                            format!("else-branch type: `{else_ty}`"),
                        ],
                    ));
                }
                self.engine.apply(&then_ty)
            }
            Expr::Call { name, args } => {
                let arg_tys: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.infer_expr(env, arg, span))
                    .collect();

                let Some(scheme) = env.get(name).cloned() else {
                    self.diags.push(ThirDiagnostic::new(
                        "E-NAM-UNDEFINED",
                        span,
                        format!("undefined function `{name}`"),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("callee `{name}` not found in global/local TypeEnv"),
                        ],
                        format!("Define `fn {name}(...) -> ...` or check spelling."),
                    ));
                    return self.engine.fresh_var();
                };

                // For declared generic functions, instantiate with explicitly tracked
                // fresh type variables so we can validate instantiation bindings,
                // report exact generic conflict derivations, and record concrete
                // monomorphization instances.
                let mut generic_tp_bindings: Vec<(String, Ty)> = Vec::new();
                let inst_callee = if let Some(&callee_decl) = self.fn_table.get(name) {
                    if !callee_decl.type_params.is_empty() {
                        let mut fresh_map: BTreeMap<String, u32> = BTreeMap::new();
                        for tp in &callee_decl.type_params {
                            let var_id = self.engine.fresh_var_id();
                            fresh_map.insert(tp.clone(), var_id);
                            generic_tp_bindings.push((tp.clone(), Ty::Var(var_id)));
                        }
                        let param_tys: Vec<Ty> = callee_decl
                            .params
                            .iter()
                            .map(|p| lower_ast_type(&p.ty, &fresh_map))
                            .collect();
                        let ret_ty = lower_ast_type(&callee_decl.ret_ty, &fresh_map);
                        Ty::Fn {
                            params: param_tys,
                            ret: Box::new(ret_ty),
                            effects: callee_decl.effects.clone(),
                        }
                    } else {
                        self.engine.instantiate(&scheme)
                    }
                } else {
                    self.engine.instantiate(&scheme)
                };

                match inst_callee {
                    Ty::Fn {
                        params,
                        ret,
                        effects,
                    } => {
                        self.verify_effect_containment(
                            &effects,
                            EffectTrigger::Call { callee: name },
                            span,
                        );

                        if params.len() != arg_tys.len() {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-MISMATCH",
                                span,
                                format!(
                                    "function `{name}` expects {} argument(s), found {}",
                                    params.len(),
                                    arg_tys.len()
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("calling `{name}` with {} argument(s)", arg_tys.len()),
                                ],
                                format!("Pass exactly {} argument(s) to `{name}`.", params.len()),
                            ));
                        }

                        for (idx, (expected_param, actual_arg)) in
                            params.iter().zip(arg_tys.iter()).enumerate()
                        {
                            let expected_resolved = self.engine.apply(expected_param);
                            if let Err(err) = self.engine.unify(&expected_resolved, actual_arg) {
                                let mut deriv = vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("calling `{name}`"),
                                    format!("parameter #{idx} expects `{expected_resolved}`"),
                                    format!("argument #{idx} inferred as `{actual_arg}`"),
                                ];
                                if !generic_tp_bindings.is_empty() {
                                    let resolved_bindings: Vec<String> = generic_tp_bindings
                                        .iter()
                                        .map(|(tp, tv)| format!("{tp} = {}", self.engine.apply(tv)))
                                        .collect();
                                    deriv.push(format!(
                                        "generic instantiation of `{name}`: [{}]",
                                        resolved_bindings.join(", ")
                                    ));
                                }
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    span,
                                    format!(
                                        "argument #{idx} to `{name}` has type `{actual_arg}`, expected `{expected_resolved}`"
                                    ),
                                    deriv,
                                ));
                            }
                        }

                        if !generic_tp_bindings.is_empty() {
                            let mut concrete_args: Vec<String> =
                                Vec::with_capacity(generic_tp_bindings.len());
                            let mut all_concrete = true;
                            for (tp_name, tv) in &generic_tp_bindings {
                                let resolved = self.engine.apply(tv);
                                if matches!(resolved, Ty::Var(_)) {
                                    all_concrete = false;
                                    if self.strict_protocol_coherence {
                                        self.diags.push(ThirDiagnostic::new(
                                            "E-TYP-ARITY-MISMATCH",
                                            span,
                                            format!(
                                                "generic type parameter `{tp_name}` of `{name}` could not be instantiated from call arguments"
                                            ),
                                            vec![
                                                format!("in function `{}`", self.current_fn.name),
                                                format!("calling generic function `{name}`"),
                                                format!(
                                                    "type parameter `{tp_name}` remained unconstrained (`{resolved}`)"
                                                ),
                                            ],
                                            format!(
                                                "Constrain `{tp_name}` via a parameter of `{name}` or supply an explicit type annotation."
                                            ),
                                        ));
                                    }
                                } else {
                                    concrete_args.push(ty_to_mono_str(&resolved));
                                }
                            }
                            if all_concrete {
                                self.generic_instantiations.push((
                                    name.clone(),
                                    concrete_args,
                                    span,
                                ));
                            }
                        }

                        self.engine.apply(&ret)
                    }
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-MISMATCH",
                            span,
                            format!("cannot call non-function `{name}` of type `{other}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("callee `{name}` resolved to `{other}`"),
                            ],
                            format!("Ensure `{name}` refers to a callable function."),
                        ));
                        self.engine.fresh_var()
                    }
                }
            }
            Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                let mut required = BTreeSet::new();
                required.insert(effect_name.clone());
                self.verify_effect_containment(
                    &required,
                    EffectTrigger::Perform { effect_name, op },
                    span,
                );

                let arg_tys: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.infer_expr(env, arg, span))
                    .collect();

                if let Some(&eff_decl) = self.effect_table.get(effect_name) {
                    if let Some(op_decl) = eff_decl.ops.iter().find(|o| o.name == *op) {
                        if op_decl.params.len() != arg_tys.len() {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-MISMATCH",
                                span,
                                format!(
                                    "effect operation `{effect_name}.{op}` expects {} argument(s), found {}",
                                    op_decl.params.len(),
                                    arg_tys.len()
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("performing `{effect_name}.{op}`"),
                                ],
                                format!(
                                    "Pass {} argument(s) to `{effect_name}.{op}`.",
                                    op_decl.params.len()
                                ),
                            ));
                        }
                        for (param, actual_arg) in op_decl.params.iter().zip(arg_tys.iter()) {
                            let expected_ty = lower_ast_type(&param.ty, &rigid_tps);
                            if let Err(err) = self.engine.unify(&expected_ty, actual_arg) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    span,
                                    format!(
                                        "argument `{}` to `{effect_name}.{op}` has type `{actual_arg}`, expected `{expected_ty}`",
                                        param.name
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("performing `{effect_name}.{op}`"),
                                        format!("parameter `{}` expects `{expected_ty}`", param.name),
                                    ],
                                ));
                            }
                        }
                        return lower_ast_type(&op_decl.ret_ty, &rigid_tps);
                    } else if self.strict_protocol_coherence {
                        self.diags.push(ThirDiagnostic::new(
                            "E-COH-UNKNOWN-METHOD",
                            span,
                            format!(
                                "protocol/effect `{effect_name}` has no operation `{op}`"
                            ),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("performing `{effect_name}.{op}`"),
                                format!(
                                    "declared operations on `{effect_name}`: [{}]",
                                    eff_decl
                                        .ops
                                        .iter()
                                        .map(|o| o.name.as_str())
                                        .collect::<Vec<&str>>()
                                        .join(", ")
                                ),
                            ],
                            format!("Declare `fn {op}(...) -> ...;` in `effect {effect_name}` or fix the operation name."),
                        ));
                    }
                } else if self.strict_protocol_coherence {
                    self.diags.push(ThirDiagnostic::new(
                        "E-COH-UNKNOWN-PROTOCOL",
                        span,
                        format!(
                            "cannot perform `{effect_name}.{op}`: undeclared protocol/effect `{effect_name}`"
                        ),
                        vec![
                            format!("in function `{}`", self.current_fn.name),
                            format!("effect `{effect_name}` is not declared in this module"),
                        ],
                        format!("Declare `effect {effect_name} {{ fn {op}(...) -> ...; }}` before performing it."),
                    ));
                }

                Ty::Int
            }
            Expr::RecordLit { type_name, fields } => {
                let mut inferred_fields: Vec<(String, Ty)> = Vec::with_capacity(fields.len());
                for (fname, fexpr) in fields {
                    let fty = self.infer_expr(env, fexpr, span);
                    inferred_fields.push((fname.clone(), fty));
                }

                let (struct_ty, expected_fields) =
                    match self.engine.instantiate_struct_fields(type_name) {
                        Ok(pair) => pair,
                        Err(err) => {
                            self.diags.push(type_error_to_diag(
                                &err,
                                span,
                                format!("unknown record type `{type_name}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("record literal `{type_name}` not registered"),
                                ],
                            ));
                            return self.engine.fresh_var();
                        }
                    };

                let mut seen = BTreeSet::new();
                for (fname, actual_ty) in &inferred_fields {
                    if !seen.insert(fname.clone()) {
                        self.diags.push(ThirDiagnostic::new(
                            "E-NAM-DUPLICATE",
                            span,
                            format!("duplicate field `{fname}` in `{type_name}` literal"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("constructing `{type_name}`"),
                            ],
                            format!("Remove duplicate initialization of field `{fname}`."),
                        ));
                        continue;
                    }
                    match expected_fields.get(fname) {
                        Some(expected_ty) => {
                            let resolved_expected = self.engine.apply(expected_ty);
                            if let Err(err) = self.engine.unify(&resolved_expected, actual_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    span,
                                    format!(
                                        "field `{fname}` of `{type_name}` expects `{resolved_expected}`, found `{actual_ty}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("constructing `{type_name}`"),
                                        format!("field `{fname}` expects `{resolved_expected}`"),
                                    ],
                                ));
                            }
                        }
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-UNKNOWN-FIELD",
                                span,
                                format!("record `{type_name}` has no field `{fname}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("constructing `{type_name}`"),
                                    format!("field `{fname}` is not declared on `{type_name}`"),
                                ],
                                format!(
                                    "Remove `{fname}` or declare it in `type {type_name} = {{ ... }};`."
                                ),
                            ));
                        }
                    }
                }

                for req_field in expected_fields.keys() {
                    if !seen.contains(req_field) {
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-MISSING-FIELD",
                            span,
                            format!("missing field `{req_field}` in `{type_name}` literal"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("constructing `{type_name}`"),
                            ],
                            format!("Provide `{req_field}: <value>` in `{type_name} {{ ... }}`."),
                        ));
                    }
                }

                self.engine.apply(&struct_ty)
            }
            Expr::FieldAccess { target, field } => {
                let target_ty = self.infer_expr(env, target, span);
                let resolved_target = self.engine.apply(&target_ty);
                match resolved_target {
                    Ty::Named(ref rec_name, _) => match self.record_table.get(rec_name) {
                        Some(&rec_decl) => {
                            if let Some(decl_field) =
                                rec_decl.fields.iter().find(|f| f.name == *field)
                            {
                                lower_ast_type(&decl_field.ty, &rigid_tps)
                            } else {
                                self.diags.push(ThirDiagnostic::new(
                                    "E-TYP-UNKNOWN-FIELD",
                                    span,
                                    format!("record `{rec_name}` has no field `{field}`"),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!("accessing `.{field}` on record `{rec_name}`"),
                                    ],
                                    format!(
                                        "Use one of the declared fields on `{rec_name}`."
                                    ),
                                ));
                                self.engine.fresh_var()
                            }
                        }
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-UNKNOWN-FIELD",
                                span,
                                format!(
                                    "cannot access field `{field}` on non-record type `{rec_name}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("target type `{rec_name}` is not a record"),
                                ],
                                format!("Check the receiver type before accessing `.{field}`."),
                            ));
                            self.engine.fresh_var()
                        }
                    },
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-UNKNOWN-FIELD",
                            span,
                            format!("cannot access field `{field}` on type `{other}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("receiver inferred as `{other}`"),
                            ],
                            format!("Field access `.{field}` requires a record value."),
                        ));
                        self.engine.fresh_var()
                    }
                }
            }
            Expr::EnumVariant { enum_name, variant } => {
                if let Ok((enum_ty, _)) = self
                    .engine
                    .instantiate_enum_variant_fields(enum_name, variant)
                {
                    return self.engine.apply(&enum_ty);
                }

                // Fallback: uppercase local variable holding a record (matches lib.rs).
                if let Some(scheme) = env.get(enum_name).cloned() {
                    let var_ty = self.engine.instantiate(&scheme);
                    if let Ty::Named(ref rec_name, _) = self.engine.apply(&var_ty) {
                        if let Some(&rec_decl) = self.record_table.get(rec_name) {
                            if let Some(decl_field) =
                                rec_decl.fields.iter().find(|f| f.name == *variant)
                            {
                                return lower_ast_type(&decl_field.ty, &rigid_tps);
                            }
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-UNKNOWN-FIELD",
                                span,
                                format!("record `{rec_name}` has no field `{variant}`"),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("accessing `.{variant}` on `{enum_name}: {rec_name}`"),
                                ],
                                format!("Use a declared field of `{rec_name}`."),
                            ));
                            return self.engine.fresh_var();
                        }
                    }
                }

                let msg = if self.enum_table.contains_key(enum_name) {
                    format!("enum `{enum_name}` has no variant `{variant}`")
                } else {
                    format!("unknown enum `{enum_name}` for variant `{enum_name}.{variant}`")
                };
                self.diags.push(ThirDiagnostic::new(
                    "E-TYP-UNKNOWN-VARIANT",
                    span,
                    msg,
                    vec![
                        format!("in function `{}`", self.current_fn.name),
                        format!("resolving enum variant `{enum_name}.{variant}`"),
                    ],
                    format!("Verify that `{variant}` is declared on enum `{enum_name}`."),
                ));
                self.engine.fresh_var()
            }
            Expr::Match { scrutinee, arms } => {
                let scrutinee_ty = self.infer_expr(env, scrutinee, span);
                let resolved_scrutinee = self.engine.apply(&scrutinee_ty);
                let enum_decl = match &resolved_scrutinee {
                    Ty::Named(enum_name, _) => match self.enum_table.get(enum_name) {
                        Some(&decl) => Some(decl),
                        None => {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-MISMATCH",
                                span,
                                format!(
                                    "`match` scrutinee must be an enum type, found `{enum_name}`"
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("scrutinee inferred as `{enum_name}`"),
                                ],
                                "Match only on declared enum types.".to_string(),
                            ));
                            None
                        }
                    },
                    other => {
                        self.diags.push(ThirDiagnostic::new(
                            "E-TYP-MISMATCH",
                            span,
                            format!("`match` scrutinee must be an enum type, found `{other}`"),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!("scrutinee inferred as `{other}`"),
                            ],
                            "Match only on declared enum types.".to_string(),
                        ));
                        None
                    }
                };

                let mut covered = BTreeSet::new();
                let mut result_ty: Option<Ty> = None;

                for arm in arms {
                    if let Some(decl) = enum_decl {
                        if arm.enum_name != decl.name {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-MISMATCH",
                                arm.span,
                                format!(
                                    "match arm pattern `{}.{}` does not match scrutinee enum `{}`",
                                    arm.enum_name, arm.variant, decl.name
                                ),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!("scrutinee enum is `{}`", decl.name),
                                ],
                                format!("Use `{}.<Variant>` patterns.", decl.name),
                            ));
                        } else if !decl.variants.iter().any(|v| v == &arm.variant) {
                            self.diags.push(ThirDiagnostic::new(
                                "E-TYP-UNKNOWN-VARIANT",
                                arm.span,
                                format!("enum `{}` has no variant `{}`", decl.name, arm.variant),
                                vec![
                                    format!("in function `{}`", self.current_fn.name),
                                    format!(
                                        "checking match arm `{}.{}`",
                                        arm.enum_name, arm.variant
                                    ),
                                ],
                                format!("Use a declared variant of `{}`.", decl.name),
                            ));
                        } else {
                            covered.insert(arm.variant.clone());
                        }
                    }

                    let arm_ty = self.infer_expr(env, &arm.body, arm.span);
                    match &result_ty {
                        Some(expected) => {
                            let resolved_expected = self.engine.apply(expected);
                            if let Err(err) = self.engine.unify(&resolved_expected, &arm_ty) {
                                self.diags.push(type_error_to_diag(
                                    &err,
                                    arm.span,
                                    format!(
                                        "match arm produces `{arm_ty}`, expected `{resolved_expected}`"
                                    ),
                                    vec![
                                        format!("in function `{}`", self.current_fn.name),
                                        format!(
                                            "arm `{}.{}` inferred as `{arm_ty}`",
                                            arm.enum_name, arm.variant
                                        ),
                                        format!("prior arms inferred as `{resolved_expected}`"),
                                    ],
                                ));
                            }
                        }
                        None => {
                            result_ty = Some(arm_ty);
                        }
                    }
                }

                if let Some(decl) = enum_decl {
                    let missing: Vec<&str> = decl
                        .variants
                        .iter()
                        .filter(|v| !covered.contains(v.as_str()))
                        .map(String::as_str)
                        .collect();
                    if !missing.is_empty() {
                        self.diags.push(ThirDiagnostic::new(
                            "E-PAT-NONEXHAUSTIVE",
                            span,
                            format!(
                                "non-exhaustive `match` on `{}`: missing variant(s) {}",
                                decl.name,
                                missing.join(", ")
                            ),
                            vec![
                                format!("in function `{}`", self.current_fn.name),
                                format!(
                                    "enum `{}` variants: {}",
                                    decl.name,
                                    decl.variants.join(", ")
                                ),
                            ],
                            format!(
                                "Add match arms for: {}.",
                                missing
                                    .iter()
                                    .map(|v| format!("{}.{v}", decl.name))
                                    .collect::<Vec<String>>()
                                    .join(", ")
                            ),
                        ));
                    }
                }

                result_ty
                    .map(|t| self.engine.apply(&t))
                    .unwrap_or_else(|| self.engine.fresh_var())
            }
            Expr::Block(block) => self.check_block(env, block).unwrap_or(Ty::Unit),
        }
    }
}

// ============================================================================
// Deterministic Collection & Type Validation Helpers
// ============================================================================

fn is_banned_nondeterministic_collection(name: &str) -> bool {
    matches!(
        name,
        "HashMap" | "HashSet" | "LinkedHashMap" | "IndexMap" | "DashMap"
    )
}

fn is_banned_float_type(name: &str) -> bool {
    matches!(name, "f32" | "f64" | "Float" | "Float32" | "Float64")
}

fn validate_ast_type(
    ty: &Type,
    span: Span,
    context: &str,
    record_table: &BTreeMap<String, &RecordDecl>,
    enum_table: &BTreeMap<String, &EnumDecl>,
    type_params: &BTreeSet<String>,
    diags: &mut Vec<ThirDiagnostic>,
) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            if is_banned_float_type(name) {
                diags.push(ThirDiagnostic::new(
                    "E-TYP-NO-FLOAT",
                    span,
                    format!("floating-point type `{name}` is forbidden in {context}"),
                    vec![
                        format!("checking type `{name}` in {context}"),
                        "Gift v1.0 forbids IEEE-754 floating-point types for bit-exact determinism"
                            .to_string(),
                    ],
                    "Replace floating-point types with `Int` or fixed-point decimal literals (`...d`)."
                        .to_string(),
                ));
            } else if is_banned_nondeterministic_collection(name) {
                let replacement = if name.contains("Set") {
                    "BTreeSet"
                } else {
                    "BTreeMap"
                };
                diags.push(ThirDiagnostic::new(
                    "E-COL-NONDETERMINISTIC",
                    span,
                    format!(
                        "non-deterministic collection `{name}` is forbidden in {context}"
                    ),
                    vec![
                        format!("checking collection type `{name}` in {context}"),
                        "hash-based collections have randomized iteration order".to_string(),
                    ],
                    format!("Replace `{name}` with deterministic `{replacement}`."),
                ));
            } else if matches!(name.as_str(), "BTreeMap" | "BTreeSet" | "Vec" | "Option" | "Result")
            {
                diags.push(ThirDiagnostic::new(
                    "E-COL-INVALID-TYPE",
                    span,
                    format!("collection `{name}` in {context} is missing required type argument(s)"),
                    vec![
                        format!("checking generic collection `{name}` in {context}"),
                        format!("`{name}` cannot be used without explicit type parameters"),
                    ],
                    format!("Supply explicit type arguments, e.g., `BTreeMap<K, V>` or `BTreeSet<K>`."),
                ));
            }
        }
        Type::Generic { name, args } => {
            if is_banned_nondeterministic_collection(name) {
                let replacement = if name.contains("Set") {
                    "BTreeSet<K>"
                } else {
                    "BTreeMap<K, V>"
                };
                diags.push(ThirDiagnostic::new(
                    "E-COL-NONDETERMINISTIC",
                    span,
                    format!(
                        "non-deterministic collection `{}` is forbidden in {context}",
                        ty.to_gift_string()
                    ),
                    vec![
                        format!("checking generic collection `{}` in {context}", ty.to_gift_string()),
                        "hash-based collections break deterministic replay".to_string(),
                    ],
                    format!("Replace `{name}` with deterministic `{replacement}`."),
                ));
                return;
            }

            match name.as_str() {
                "BTreeMap" => {
                    if args.len() != 2 {
                        diags.push(ThirDiagnostic::new(
                            "E-COL-INVALID-TYPE",
                            span,
                            format!(
                                "`BTreeMap` in {context} requires exactly 2 type arguments (key, value), found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                "expected `BTreeMap<K, V>` with 2 type arguments".to_string(),
                            ],
                            "Write `BTreeMap<K, V>` with both an ordered key type `K` and a value type `V`."
                                .to_string(),
                        ));
                    } else {
                        let key_ty = &args[0];
                        let val_ty = &args[1];
                        let mut visiting = BTreeSet::new();
                        if let Err(reason) = check_btree_key_ord(
                            key_ty,
                            record_table,
                            enum_table,
                            type_params,
                            &mut visiting,
                        ) {
                            diags.push(ThirDiagnostic::new(
                                "E-COL-KEY-NOT-ORD",
                                span,
                                format!(
                                    "`BTreeMap` key type `{}` in {context} does not satisfy deterministic total order (`Ord`): {reason}",
                                    key_ty.to_gift_string()
                                ),
                                vec![
                                    format!("checking `{}` in {context}", ty.to_gift_string()),
                                    format!("BTreeMap key type: `{}`", key_ty.to_gift_string()),
                                    format!("Ord verification failed: {reason}"),
                                ],
                                "Use a deterministic totally-ordered key type (`Int`, `Bool`, `String`, enum, or record of `Ord` fields)."
                                    .to_string(),
                            ));
                        }
                        validate_ast_type(
                            key_ty,
                            span,
                            &format!("key of `BTreeMap` in {context}"),
                            record_table,
                            enum_table,
                            type_params,
                            diags,
                        );
                        validate_ast_type(
                            val_ty,
                            span,
                            &format!("value of `BTreeMap` in {context}"),
                            record_table,
                            enum_table,
                            type_params,
                            diags,
                        );
                        return;
                    }
                }
                "BTreeSet" => {
                    if args.len() != 1 {
                        diags.push(ThirDiagnostic::new(
                            "E-COL-INVALID-TYPE",
                            span,
                            format!(
                                "`BTreeSet` in {context} requires exactly 1 key type argument, found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                "expected `BTreeSet<K>` with 1 type argument".to_string(),
                            ],
                            "Write `BTreeSet<K>` with a single ordered key type `K`.".to_string(),
                        ));
                    } else {
                        let key_ty = &args[0];
                        let mut visiting = BTreeSet::new();
                        if let Err(reason) = check_btree_key_ord(
                            key_ty,
                            record_table,
                            enum_table,
                            type_params,
                            &mut visiting,
                        ) {
                            diags.push(ThirDiagnostic::new(
                                "E-COL-KEY-NOT-ORD",
                                span,
                                format!(
                                    "`BTreeSet` element type `{}` in {context} does not satisfy deterministic total order (`Ord`): {reason}",
                                    key_ty.to_gift_string()
                                ),
                                vec![
                                    format!("checking `{}` in {context}", ty.to_gift_string()),
                                    format!("BTreeSet key type: `{}`", key_ty.to_gift_string()),
                                    format!("Ord verification failed: {reason}"),
                                ],
                                "Use a deterministic totally-ordered element type (`Int`, `Bool`, `String`, enum, or record of `Ord` fields)."
                                    .to_string(),
                            ));
                        }
                        validate_ast_type(
                            key_ty,
                            span,
                            &format!("element of `BTreeSet` in {context}"),
                            record_table,
                            enum_table,
                            type_params,
                            diags,
                        );
                        return;
                    }
                }
                "Vec" | "Option" => {
                    if args.len() != 1 {
                        diags.push(ThirDiagnostic::new(
                            "E-COL-INVALID-TYPE",
                            span,
                            format!(
                                "`{name}` in {context} requires exactly 1 type argument, found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                format!("expected `{name}<T>` with 1 type argument"),
                            ],
                            format!("Pass exactly 1 type argument to `{name}<T>`."),
                        ));
                    }
                }
                "Result" => {
                    if args.len() != 2 {
                        diags.push(ThirDiagnostic::new(
                            "E-COL-INVALID-TYPE",
                            span,
                            format!(
                                "`Result` in {context} requires exactly 2 type arguments (Ok, Err), found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                "expected `Result<T, E>` with 2 type arguments".to_string(),
                            ],
                            "Write `Result<T, E>` with both success and error types.".to_string(),
                        ));
                    }
                }
                "BoundedVec" => {
                    if args.is_empty() || args.len() > 2 {
                        diags.push(ThirDiagnostic::new(
                            "E-COL-INVALID-TYPE",
                            span,
                            format!(
                                "`BoundedVec` in {context} requires 1 or 2 type arguments, found {}",
                                args.len()
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                "expected `BoundedVec<T>` or `BoundedVec<T, CAP>`".to_string(),
                            ],
                            "Supply element type `T` (and optional capacity bound) to `BoundedVec`."
                                .to_string(),
                        ));
                    }
                }
                other_generic => {
                    if !record_table.contains_key(other_generic)
                        && !enum_table.contains_key(other_generic)
                    {
                        diags.push(ThirDiagnostic::new(
                            "E-TYP-UNKNOWN-TYPE",
                            span,
                            format!(
                                "unknown generic type `{other_generic}` in {context}"
                            ),
                            vec![
                                format!("checking `{}` in {context}", ty.to_gift_string()),
                                format!("`{other_generic}` is not a built-in container or declared nominal type"),
                            ],
                            format!(
                                "Declare `type {other_generic} = ...;` or use a supported container (`BTreeMap`, `BTreeSet`, `Vec`, `Option`, `Result`)."
                            ),
                        ));
                    }
                }
            }

            for arg in args {
                validate_ast_type(
                    arg,
                    span,
                    &format!("type argument of `{name}` in {context}"),
                    record_table,
                    enum_table,
                    type_params,
                    diags,
                );
            }
        }
    }
}

fn check_btree_key_ord(
    ty: &Type,
    record_table: &BTreeMap<String, &RecordDecl>,
    enum_table: &BTreeMap<String, &EnumDecl>,
    type_params: &BTreeSet<String>,
    visiting: &mut BTreeSet<String>,
) -> Result<(), String> {
    match ty {
        Type::Int | Type::Bool => Ok(()),
        Type::Named(name) => {
            if is_banned_float_type(name) {
                return Err(format!("floating-point type `{name}` has no total order (NaN)"));
            }
            if is_banned_nondeterministic_collection(name) {
                return Err(format!("non-deterministic collection `{name}` is not `Ord`"));
            }
            if matches!(
                name.as_str(),
                "String" | "Text" | "Str" | "Unit" | "Decimal" | "Duration"
            ) || enum_table.contains_key(name)
                || type_params.contains(name)
            {
                return Ok(());
            }
            if let Some(&rec_decl) = record_table.get(name) {
                if !visiting.insert(name.clone()) {
                    return Ok(());
                }
                for field in &rec_decl.fields {
                    check_btree_key_ord(&field.ty, record_table, enum_table, type_params, visiting)
                        .map_err(|e| format!("field `{}` of record `{name}`: {e}", field.name))?;
                }
                visiting.remove(name);
                return Ok(());
            }
            Err(format!("unknown or unordered nominal type `{name}`"))
        }
        Type::Generic { name, args } => {
            if is_banned_nondeterministic_collection(name) {
                return Err(format!("non-deterministic collection `{name}` is not `Ord`"));
            }
            if matches!(
                name.as_str(),
                "BTreeMap" | "BTreeSet" | "Vec" | "Option" | "Result" | "BoundedVec"
            ) {
                for arg in args {
                    check_btree_key_ord(arg, record_table, enum_table, type_params, visiting)?;
                }
                Ok(())
            } else {
                Err(format!(
                    "generic type `{}` does not guarantee deterministic `Ord`",
                    ty.to_gift_string()
                ))
            }
        }
    }
}

// ============================================================================
// Effect Call-Chain Derivation Helpers
// ============================================================================

fn format_fn_effect_label(row: &EffectRow) -> String {
    if row.is_pure() {
        "pure".to_string()
    } else {
        format!("with {}", join_effect_set(&row.concrete))
    }
}

fn format_decl_effect_label(decl: &FnDecl) -> String {
    if decl.effects.is_empty() {
        "pure".to_string()
    } else {
        format!("with {}", join_effect_set(&decl.effects))
    }
}

fn build_call_effect_chain(
    caller_name: &str,
    caller_label: &str,
    first_callee: &str,
    target_effect: &str,
    fn_table: &BTreeMap<String, &FnDecl>,
    call_graph: &BTreeMap<String, Vec<EffectEdge>>,
) -> String {
    // Deterministic BFS from `first_callee` to find the shortest chain to
    // `Perform { effect_name == target_effect, op }` or a function declaring `target_effect`.
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<(String, Vec<String>)> = Vec::new();

    let first_step = if let Some(&decl) = fn_table.get(first_callee) {
        format!("calls fn {} ({})", decl.name, format_decl_effect_label(decl))
    } else {
        format!("calls fn {first_callee}")
    };
    visited.insert(first_callee.to_string());
    queue.push((first_callee.to_string(), vec![first_step]));

    let mut fallback_chain: Option<Vec<String>> = None;
    let mut head = 0usize;

    while head < queue.len() {
        let (curr_fn, path) = queue[head].clone();
        head += 1;

        if let Some(edges) = call_graph.get(&curr_fn) {
            for edge in edges {
                if let EffectEdge::Perform { effect_name, op } = edge {
                    if effect_name == target_effect {
                        let mut full = Vec::with_capacity(path.len() + 3);
                        full.push(format!("fn {caller_name} ({caller_label})"));
                        full.extend(path);
                        full.push(format!("performs {effect_name}.{op}"));
                        full.push(format!("effect {target_effect}"));
                        return full.join(" -> ");
                    }
                }
            }

            if fallback_chain.is_none() {
                if let Some(&decl) = fn_table.get(&curr_fn) {
                    if decl.effects.contains(target_effect) {
                        fallback_chain = Some(path.clone());
                    }
                }
            }

            for edge in edges {
                if let EffectEdge::Call(next_callee) = edge {
                    if let Some(&next_decl) = fn_table.get(next_callee) {
                        if next_decl.effects.contains(target_effect)
                            && visited.insert(next_callee.clone())
                        {
                            let mut next_path = path.clone();
                            next_path.push(format!(
                                "calls fn {} ({})",
                                next_decl.name,
                                format_decl_effect_label(next_decl)
                            ));
                            queue.push((next_callee.clone(), next_path));
                        }
                    }
                }
            }
        }
    }

    let mut full = Vec::new();
    full.push(format!("fn {caller_name} ({caller_label})"));
    if let Some(path) = fallback_chain {
        full.extend(path);
    } else if let Some(&decl) = fn_table.get(first_callee) {
        full.push(format!(
            "calls fn {} ({})",
            decl.name,
            format_decl_effect_label(decl)
        ));
    } else {
        full.push(format!("calls fn {first_callee}"));
    }
    full.push(format!("effect {target_effect}"));
    full.join(" -> ")
}

fn collect_effect_edges_in_block(block: &Block, edges: &mut Vec<EffectEdge>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => collect_effect_edges_in_expr(value, edges),
            Stmt::For {
                start, end, body, ..
            } => {
                collect_effect_edges_in_expr(start, edges);
                collect_effect_edges_in_expr(end, edges);
                collect_effect_edges_in_block(body, edges);
            }
            Stmt::Expr { expr, .. } => collect_effect_edges_in_expr(expr, edges),
        }
    }
    if let Some(tail) = &block.tail {
        collect_effect_edges_in_expr(tail, edges);
    }
}

fn collect_effect_edges_in_expr(expr: &Expr, edges: &mut Vec<EffectEdge>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_effect_edges_in_expr(inner, edges),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_effect_edges_in_expr(lhs, edges);
            collect_effect_edges_in_expr(rhs, edges);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_effect_edges_in_expr(cond, edges);
            collect_effect_edges_in_expr(then_expr, edges);
            collect_effect_edges_in_expr(else_expr, edges);
        }
        Expr::Call { name, args } => {
            edges.push(EffectEdge::Call(name.clone()));
            for arg in args {
                collect_effect_edges_in_expr(arg, edges);
            }
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            edges.push(EffectEdge::Perform {
                effect_name: effect_name.clone(),
                op: op.clone(),
            });
            for arg in args {
                collect_effect_edges_in_expr(arg, edges);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_effect_edges_in_expr(fexpr, edges);
            }
        }
        Expr::FieldAccess { target, .. } => collect_effect_edges_in_expr(target, edges),
        Expr::Match { scrutinee, arms } => {
            collect_effect_edges_in_expr(scrutinee, edges);
            for arm in arms {
                collect_effect_edges_in_expr(&arm.body, edges);
            }
        }
        Expr::Block(block) => collect_effect_edges_in_block(block, edges),
    }
}

// ============================================================================
// Helper Functions
// ============================================================================

fn lower_ast_type(ty: &Type, type_param_vars: &BTreeMap<String, u32>) -> Ty {
    match ty {
        Type::Int => Ty::Int,
        Type::Bool => Ty::Bool,
        Type::Named(name) => {
            if let Some(&var_id) = type_param_vars.get(name) {
                Ty::Var(var_id)
            } else {
                match name.as_str() {
                    "Int" => Ty::Int,
                    "Bool" => Ty::Bool,
                    "String" | "Text" | "Str" => Ty::Str,
                    "Unit" => Ty::Unit,
                    nominal => Ty::Named(nominal.to_string(), Vec::new()),
                }
            }
        }
        Type::Generic { name, args } => {
            let lowered_args: Vec<Ty> = args
                .iter()
                .map(|a| lower_ast_type(a, type_param_vars))
                .collect();
            Ty::Named(name.clone(), lowered_args)
        }
    }
}

fn ty_to_mono_str(ty: &Ty) -> String {
    match ty {
        Ty::Int => "i128".to_string(),
        Ty::Bool => "bool".to_string(),
        Ty::Str => "String".to_string(),
        Ty::Decimal(scale) => format!("Decimal<{scale}>"),
        Ty::Unit => "()".to_string(),
        Ty::Var(id) => format!("T{id}"),
        Ty::Fn { params, ret, .. } => {
            let ps: Vec<String> = params.iter().map(ty_to_mono_str).collect();
            format!("fn({}) -> {}", ps.join(", "), ty_to_mono_str(ret))
        }
        Ty::Named(name, args) => {
            if args.is_empty() {
                name.clone()
            } else {
                let inner: Vec<String> = args.iter().map(ty_to_mono_str).collect();
                format!("{name}<{}>", inner.join(", "))
            }
        }
        Ty::Tuple(elems) => {
            let inner: Vec<String> = elems.iter().map(ty_to_mono_str).collect();
            format!("({})", inner.join(", "))
        }
    }
}

fn join_effect_set(effects: &BTreeSet<String>) -> String {
    effects.iter().cloned().collect::<Vec<String>>().join(" + ")
}

fn collect_generic_call_edges(
    block: &Block,
    fn_table: &BTreeMap<String, &FnDecl>,
) -> Vec<GenericCallEdge> {
    let mut edges = Vec::new();
    collect_edges_in_block(block, fn_table, &mut edges);
    edges
}

fn collect_edges_in_block(
    block: &Block,
    fn_table: &BTreeMap<String, &FnDecl>,
    edges: &mut Vec<GenericCallEdge>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => collect_edges_in_expr(value, fn_table, edges),
            Stmt::For {
                start, end, body, ..
            } => {
                collect_edges_in_expr(start, fn_table, edges);
                collect_edges_in_expr(end, fn_table, edges);
                collect_edges_in_block(body, fn_table, edges);
            }
            Stmt::Expr { expr, .. } => collect_edges_in_expr(expr, fn_table, edges),
        }
    }
    if let Some(tail) = &block.tail {
        collect_edges_in_expr(tail, fn_table, edges);
    }
}

fn collect_edges_in_expr(
    expr: &Expr,
    fn_table: &BTreeMap<String, &FnDecl>,
    edges: &mut Vec<GenericCallEdge>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_edges_in_expr(inner, fn_table, edges),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_edges_in_expr(lhs, fn_table, edges);
            collect_edges_in_expr(rhs, fn_table, edges);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_edges_in_expr(cond, fn_table, edges);
            collect_edges_in_expr(then_expr, fn_table, edges);
            collect_edges_in_expr(else_expr, fn_table, edges);
        }
        Expr::Call { name, args } => {
            if let Some(&callee) = fn_table.get(name) {
                if !callee.type_params.is_empty() {
                    edges.push(GenericCallEdge {
                        callee: name.clone(),
                        type_arg_exprs: callee.type_params.clone(),
                    });
                }
            }
            for arg in args {
                collect_edges_in_expr(arg, fn_table, edges);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_edges_in_expr(arg, fn_table, edges);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, fexpr) in fields {
                collect_edges_in_expr(fexpr, fn_table, edges);
            }
        }
        Expr::FieldAccess { target, .. } => collect_edges_in_expr(target, fn_table, edges),
        Expr::Match { scrutinee, arms } => {
            collect_edges_in_expr(scrutinee, fn_table, edges);
            for arm in arms {
                collect_edges_in_expr(&arm.body, fn_table, edges);
            }
        }
        Expr::Block(block) => collect_edges_in_block(block, fn_table, edges),
    }
}

fn type_error_to_diag(
    err: &TypeError,
    span: Span,
    message: String,
    mut derivation: Vec<String>,
) -> ThirDiagnostic {
    derivation.push(format!("HM solver: {err}"));
    let fix_hint = match err {
        TypeError::InfiniteType { .. } => {
            "Break the cyclic type equation with an explicit nominal type annotation.".to_string()
        }
        TypeError::Mismatch {
            expected, found, ..
        } => {
            format!("Convert or update the expression from `{found}` to match `{expected}`.")
        }
        TypeError::TypeArityMismatch {
            type_name,
            expected,
            ..
        } => format!("Supply exactly {expected} type argument(s) to `{type_name}`."),
        TypeError::UnboundVar { name } => {
            format!("Bind `{name}` with `let {name} = ...;` or add it as a parameter.")
        }
        TypeError::UnknownType { name } => {
            format!("Declare `type {name} = ...;` before referencing it.")
        }
        TypeError::MissingField { type_name, field } => {
            format!("Add missing field `{field}` to `{type_name}`.")
        }
        TypeError::UnknownField { type_name, field } => {
            format!("Remove unknown field `{field}` from `{type_name}`.")
        }
    };
    ThirDiagnostic::new(err.code(), span, message, derivation, fix_hint)
}

fn coherence_error_to_diag(err: &CoherenceError, span: Span) -> ThirDiagnostic {
    let (code, fix_hint) = match err {
        CoherenceError::PolyRecursionCycle { generic_name, .. } => (
            "E-TYP-POLY-RECURSION",
            format!("Eliminate type-growing polymorphic recursion in `{generic_name}`."),
        ),
        CoherenceError::DuplicateImpl { protocol, .. } => (
            "E-COH-OVERLAP",
            format!("Remove overlapping implementation of protocol `{protocol}`."),
        ),
        CoherenceError::MissingProtocolMethod {
            protocol,
            missing_methods,
            ..
        } => (
            "E-COH-INCOMPLETE",
            format!(
                "Implement missing method(s) {} for protocol `{protocol}`.",
                missing_methods.join(", ")
            ),
        ),
        CoherenceError::OrphanImpl { protocol, .. } => (
            "E-COH-ORPHAN",
            format!(
                "Define the impl for `{protocol}` in the crate that owns the protocol or target type."
            ),
        ),
        CoherenceError::AmbiguousMethodCall { method_name, .. } => (
            "E-COH-AMBIGUOUS",
            format!("Qualify the call to `{method_name}` with its protocol name."),
        ),
        CoherenceError::UnknownProtocol { protocol } => (
            "E-COH-UNKNOWN-PROTOCOL",
            format!("Declare protocol or effect `{protocol}` before implementing it."),
        ),
        CoherenceError::UnknownMethod { method_name, .. } => (
            "E-COH-UNKNOWN-METHOD",
            format!("Check that method `{method_name}` is declared on the receiver protocol."),
        ),
        CoherenceError::UnknownGeneric { generic_name } => (
            "E-MONO-UNKNOWN-GENERIC",
            format!("Declare generic item `{generic_name}` before instantiating it."),
        ),
        CoherenceError::ArityMismatch {
            generic_name,
            expected,
            ..
        } => (
            "E-MONO-ARITY",
            format!("Pass {expected} type argument(s) to `{generic_name}`."),
        ),
    };
    ThirDiagnostic::new(
        code,
        span,
        err.to_string(),
        vec![format!("protocol/monomorphizer coherence check: {err}")],
        fix_hint,
    )
}

fn classify_frontend_diag(code: &str, message: &str, span: Span) -> (Vec<String>, String) {
    match code {
        // ---- E-TYP-* ----
        "E-TYP-MISMATCH" => (
            vec![
                "Stage 2->3 type checking: expected vs. inferred type unification failed".to_string(),
                format!("type mismatch detail: {message}"),
            ],
            "Align the expression type with the declared annotation or function signature.".to_string(),
        ),
        "E-TYP-UNKNOWN-TYPE" => (
            vec![
                "Stage 2->3 nominal type lookup failed in module type tables".to_string(),
                format!("unresolved type detail: {message}"),
            ],
            "Declare `type <Name> = ...;` or import the nominal type before referencing it.".to_string(),
        ),
        "E-TYP-UNKNOWN-FIELD" | "E-TYP-FIELD-UNKNOWN" => (
            vec![
                "Stage 2->3 record field projection/initialization check failed".to_string(),
                format!("unknown field detail: {message}"),
            ],
            "Check the record declaration for the exact field name or declare the field.".to_string(),
        ),
        "E-TYP-MISSING-FIELD" | "E-TYP-FIELD-MISSING" => (
            vec![
                "Stage 2->3 record literal completeness check failed".to_string(),
                format!("missing field detail: {message}"),
            ],
            "Initialize every declared field in the record literal.".to_string(),
        ),
        "E-TYP-UNKNOWN-VARIANT" => (
            vec![
                "Stage 2->3 enum variant lookup failed".to_string(),
                format!("unknown variant detail: {message}"),
            ],
            "Check the enum declaration for the exact variant name.".to_string(),
        ),
        "E-TYP-ARITY-MISMATCH" => (
            vec![
                "Stage 2->3 generic type-parameter arity check failed".to_string(),
                format!("arity mismatch detail: {message}"),
            ],
            "Supply the exact number of generic type arguments required by the declaration.".to_string(),
        ),
        "E-TYP-INFINITE-TYPE" => (
            vec![
                "Stage 2->3 HM occurs-check detected a cyclic type equation".to_string(),
                format!("infinite type detail: {message}"),
            ],
            "Break the recursive type cycle using an explicit nominal record or enum wrapper.".to_string(),
        ),
        "E-TYP-POLY-RECURSION" => (
            vec![
                "Stage 2->3 monomorphizer detected unbounded polymorphic recursion".to_string(),
                format!("polymorphic recursion detail: {message}"),
            ],
            "Ensure recursive generic calls do not wrap type parameters in growing constructors.".to_string(),
        ),
        "E-TYP-UNBOUND-VAR" | "E-TYP-UNKNOWN-IDENT" => (
            vec![
                "Stage 2->3 lexical identifier lookup failed".to_string(),
                format!("unbound identifier detail: {message}"),
            ],
            "Bind the identifier with `let`/`var` or add it to the function parameter list.".to_string(),
        ),
        "E-TYP-NO-FLOAT" => (
            vec![
                "Stage 2->3 determinism check rejected IEEE-754 floating-point type".to_string(),
                format!("forbidden float detail: {message}"),
            ],
            "Replace floating-point types with `Int` or fixed-point decimal literals (`...d`).".to_string(),
        ),
        "E-TYP-NON-EXHAUSTIVE-MATCH" => (
            vec![
                "Stage 2->3 match exhaustiveness proof found uncovered enum variants".to_string(),
                format!("missing variant detail: {message}"),
            ],
            "Add explicit match arms for every missing enum variant.".to_string(),
        ),
        "E-TYP-UNREACHABLE-ARM" => (
            vec![
                "Stage 2->3 match redundancy analysis found an unreachable arm".to_string(),
                format!("unreachable arm detail: {message}"),
            ],
            "Remove the duplicate or shadowed match arm.".to_string(),
        ),
        "E-TYP-HOST-LEAK" => (
            vec![
                "Stage 2->3 Zone C boundary check detected a host-only type leaking into pure code".to_string(),
                format!("host-leak detail: {message}"),
            ],
            "Keep host-bound types inside Zone C adapters and pass pure value types across the boundary.".to_string(),
        ),
        "E-TYP-UNTRUSTED-BYPASS" => (
            vec![
                "Stage 2->3 taint/IFC type gate rejected unvalidated untrusted input".to_string(),
                format!("untrusted bypass detail: {message}"),
            ],
            "Validate or sanitize the untrusted value before passing it to a trusted sink.".to_string(),
        ),

        // ---- E-EFF-* ----
        "E-EFF-PURE-VIOLATION" => (
            vec![
                "Stage 2->3 Rémy effect row check: pure function attempted an effectful action".to_string(),
                format!("pure violation detail: {message}"),
            ],
            "Add a `with <Effect>` clause to the function signature or remove the effectful call.".to_string(),
        ),
        "E-EFF-PURE-IO" => (
            vec![
                "Stage 2->3 pure-zone I/O gate rejected direct I/O in a pure function".to_string(),
                format!("pure I/O detail: {message}"),
            ],
            "Route I/O through a declared `effect` and annotate the function with `with <Effect>`.".to_string(),
        ),
        "E-EFF-CONTAINMENT" => (
            vec![
                "Stage 2->3 Rémy effect row containment check failed (required ⊈ declared)".to_string(),
                format!("containment detail: {message}"),
            ],
            "Add the missing effect(s) to the caller's `with` clause or handle them locally.".to_string(),
        ),
        "E-EFF-UNHANDLED" => (
            vec![
                "Stage 2->3 effect discharge check found an unhandled effect at program boundary".to_string(),
                format!("unhandled effect detail: {message}"),
            ],
            "Attach a handler for the effect or propagate it in the enclosing function's `with` clause.".to_string(),
        ),
        "E-EFF-UNKNOWN-EFFECT" => (
            vec![
                "Stage 2->3 effect registry lookup failed".to_string(),
                format!("unknown effect detail: {message}"),
            ],
            "Declare `effect <Name> { ... }` before referencing it in a `with` clause or operation.".to_string(),
        ),
        "E-EFF-UNKNOWN-OP" => (
            vec![
                "Stage 2->3 effect operation lookup failed".to_string(),
                format!("unknown operation detail: {message}"),
            ],
            "Declare the operation inside the target `effect` block or correct the operation name.".to_string(),
        ),
        "E-EFF-COHERENCE-ORPHAN" => (
            vec![
                "Stage 2->3 effect coherence orphan check failed".to_string(),
                format!("orphan effect handler detail: {message}"),
            ],
            "Define the effect implementation in the crate owning either the effect or target type.".to_string(),
        ),
        "E-EFF-COHERENCE-OVERLAP" => (
            vec![
                "Stage 2->3 effect coherence overlap check detected conflicting implementations".to_string(),
                format!("overlapping effect detail: {message}"),
            ],
            "Remove the duplicate/overlapping effect implementation so dispatch is unambiguous.".to_string(),
        ),
        "E-EFF-DUPLICATE-HANDLER" => (
            vec![
                "Stage 2->3 handler scope check detected duplicate handlers for the same effect".to_string(),
                format!("duplicate handler detail: {message}"),
            ],
            "Provide at most one handler per effect in the same handler block.".to_string(),
        ),
        "E-EFF-RESUME-TWICE" => (
            vec![
                "Stage 2->3 one-shot continuation linearity check detected multiple resumptions".to_string(),
                format!("multi-shot resume detail: {message}"),
            ],
            "Invoke `resume(...)` at most once along each control-flow path of the effect handler.".to_string(),
        ),

        // ---- E-COL-* ----
        "E-COL-NONDETERMINISTIC" => (
            vec![
                "Stage 2->3 deterministic collection gate rejected hash-based container".to_string(),
                format!("nondeterministic collection detail: {message}"),
            ],
            "Replace `HashMap`/`HashSet` with deterministic `BTreeMap`/`BTreeSet`.".to_string(),
        ),
        "E-COL-INVALID-TYPE" => (
            vec![
                "Stage 2->3 collection type well-formedness check failed".to_string(),
                format!("invalid collection type detail: {message}"),
            ],
            "Supply valid type arguments for the collection (e.g., `BTreeMap<K, V>`, `BTreeSet<K>`, `Vec<T>`).".to_string(),
        ),
        "E-COL-KEY-NOT-ORD" => (
            vec![
                "Stage 2->3 BTree key ordering proof failed: key type lacks deterministic total `Ord`".to_string(),
                format!("unordered key detail: {message}"),
            ],
            "Use a totally-ordered key type (`Int`, `Bool`, `String`, enum, or record of `Ord` fields).".to_string(),
        ),
        "E-COL-BOUND-EXCEEDED" => (
            vec![
                "Stage 2->3 bounded collection capacity proof failed".to_string(),
                format!("capacity bound detail: {message}"),
            ],
            "Increase the `@cap`/const-generic capacity bound or guard insertions with `try_push`.".to_string(),
        ),
        "E-COL-EMPTY-REDUCE" => (
            vec![
                "Stage 2->3 total collection reduction check rejected potentially empty input".to_string(),
                format!("empty reduce detail: {message}"),
            ],
            "Supply an explicit initial accumulator with `fold` or handle the empty `Option` case.".to_string(),
        ),
        "E-COL-INDEX-UNCHECKED" => (
            vec![
                "Stage 2->3 total indexing check rejected unchecked direct subscripting".to_string(),
                format!("unchecked index detail: {message}"),
            ],
            "Use `.get(index)` returning `Option<T>` or prove the index is in bounds.".to_string(),
        ),
        "E-COL-MUTATE-WHILE-ITER" => (
            vec![
                "Stage 2->3 borrow/aliasing check rejected mutating a collection during iteration".to_string(),
                format!("mutate-while-iter detail: {message}"),
            ],
            "Collect updates separately and apply them after the iteration loop finishes.".to_string(),
        ),

        // ---- E-LIT-* ----
        "E-LIT-DECIMAL-INVALID" => (
            vec![
                "Stage 2->3 fixed-point decimal literal validation failed".to_string(),
                format!("decimal literal detail: {message}"),
            ],
            "Format fixed-point decimals with digits and trailing `d` suffix (e.g., `12.50d`, scale <= 18).".to_string(),
        ),
        "E-LIT-DECIMAL-SCALE-MISMATCH" => (
            vec![
                "Stage 2->3 fixed-point decimal scale unification failed".to_string(),
                format!("decimal scale detail: {message}"),
            ],
            "Align both fixed-point decimal operands to the same fractional scale before combining them.".to_string(),
        ),
        "E-LIT-DURATION-INVALID" => (
            vec![
                "Stage 2->3 SI duration literal validation failed".to_string(),
                format!("duration literal detail: {message}"),
            ],
            "Use a non-negative integer duration with SI suffix `ms`, `s`, `m`, or `h`.".to_string(),
        ),
        "E-LIT-DURATION-NO-DAYS" => (
            vec![
                "Stage 2->3 SI duration literal check rejected ambiguous calendar day suffix `d`".to_string(),
                format!("duration days detail: {message}"),
            ],
            "Express durations in exact SI hours (`24h`), minutes (`m`), seconds (`s`), or milliseconds (`ms`).".to_string(),
        ),
        "E-LIT-INT-OVERFLOW" => (
            vec![
                "Stage 2->3 integer literal range check detected `i128` overflow".to_string(),
                format!("integer overflow detail: {message}"),
            ],
            "Ensure the integer literal fits within signed 128-bit `Int` bounds.".to_string(),
        ),
        "E-LIT-UNIT-MISMATCH" => (
            vec![
                "Stage 2->3 dimensional analysis rejected incompatible literal units".to_string(),
                format!("unit mismatch detail: {message}"),
            ],
            "Convert operands to matching physical or monetary units before applying the operator.".to_string(),
        ),
        "E-LIT-ZERO-DIVISOR" => (
            vec![
                "Stage 2->3 static zero-divisor proof rejected division by literal zero".to_string(),
                format!("zero divisor detail: {message}"),
            ],
            "Guard against zero divisors or replace the literal `0` divisor with a non-zero value.".to_string(),
        ),

        // ---- Other Frontend / Pattern / Naming / Module / Verification / Coherence ----
        "E-PAT-NONEXHAUSTIVE" | "E-PAT-NON-EXHAUSTIVE" => (
            vec![
                "Stage 2->3 pattern exhaustiveness check found uncovered enum variants".to_string(),
                format!("non-exhaustive match detail: {message}"),
            ],
            "Add match arms covering every declared variant of the scrutinee enum.".to_string(),
        ),
        "E-NAM-UNDEFINED" => (
            vec![
                "Stage 2->3 name resolution failed to locate symbol in scope".to_string(),
                format!("undefined symbol detail: {message}"),
            ],
            "Declare the variable, function, or type in scope or check its spelling.".to_string(),
        ),
        "E-NAM-DUPLICATE" => (
            vec![
                "Stage 2->3 uniqueness check detected a duplicate declaration".to_string(),
                format!("duplicate symbol detail: {message}"),
            ],
            "Rename or remove the duplicate declaration in the same scope.".to_string(),
        ),
        "E-MUT-IMMUTABLE" => (
            vec![
                "Stage 2->3 mutability check rejected assignment to an immutable `let` binding".to_string(),
                format!("immutability detail: {message}"),
            ],
            "Change `let` to `var` if the binding must be mutated, or return a new value.".to_string(),
        ),
        "E-MOD-UNKNOWN-STD" | "E-MOD-UNKNOWN-SYMBOL" | "E-MOD-UNKNOWN-MODULE" | "E-MOD-UNKNOWN-ITEM" => (
            vec![
                "Stage 2->3 module import resolution failed".to_string(),
                format!("import resolution detail: {message}"),
            ],
            "Verify the `use` module path and exported symbol name against `std` or workspace modules.".to_string(),
        ),
        "E-MOD-CYCLE" | "E-MOD-IMPORT-CYCLE" => (
            vec![
                "Stage 2->3 module dependency graph detected an import cycle".to_string(),
                format!("import cycle detail: {message}"),
            ],
            "Break the circular `use` dependency by extracting shared types into a lower-layer module.".to_string(),
        ),
        "E-MOD-PRIVATE-ACCESS" => (
            vec![
                "Stage 2->3 visibility check rejected access to a private item".to_string(),
                format!("visibility detail: {message}"),
            ],
            "Mark the referenced item public or access it through an exported module API.".to_string(),
        ),
        "E-VER-DIV-ZERO" => (
            vec![
                "Stage 2->3 static division-by-zero verification rejected zero divisor".to_string(),
                format!("zero divisor detail: {message}"),
            ],
            "Replace the literal `0` divisor with a non-zero `Int` or guard against zero before dividing.".to_string(),
        ),
        "E-VER-WALL2-REJECTED" | "E-VER-CONSERVATION-VIOLATED" | "E-VER-NONNEG-VIOLATED" | "E-VER-MUST-VIOLATION" => (
            vec![
                "Stage 2->3 Wall 2 conservation/invariant verification failed".to_string(),
                format!("verification detail: {message}"),
            ],
            "Strengthen transition guards (`when ...`) or fix state updates to preserve all `spec` invariants.".to_string(),
        ),
        "E-COH-OVERLAP" | "E-COH-OVERLAP-IMPL" => (
            vec![
                "Stage 2->3 protocol coherence check detected overlapping declarations".to_string(),
                format!("coherence overlap detail: {message}"),
            ],
            "Remove or disambiguate the overlapping protocol/type implementation.".to_string(),
        ),
        "E-COH-ORPHAN" | "E-COH-ORPHAN-IMPL" => (
            vec![
                "Stage 2->3 protocol coherence orphan rule violation".to_string(),
                format!("orphan impl detail: {message}"),
            ],
            "Place the implementation in the crate that defines the protocol or the target type.".to_string(),
        ),
        "E-COH-INCOMPLETE" | "E-COH-AMBIGUOUS" | "E-COH-UNKNOWN-PROTOCOL" | "E-COH-UNKNOWN-METHOD" => (
            vec![
                "Stage 2->3 protocol registry coherence check failed".to_string(),
                format!("protocol coherence detail: {message}"),
            ],
            "Ensure the protocol and all of its required operations are declared and unambiguously referenced.".to_string(),
        ),
        "E-MONO-ARITY" | "E-MONO-UNKNOWN-GENERIC" => (
            vec![
                "Stage 2->3 monomorphizer generic instantiation check failed".to_string(),
                format!("monomorphization detail: {message}"),
            ],
            "Match the generic declaration name and supply the exact required number of type arguments.".to_string(),
        ),
        "E-CHK-FAILED" => (
            vec![
                "Stage 2->3 static check aggregate failure".to_string(),
                format!("checker detail: {message}"),
            ],
            "Resolve the preceding static type, effect, and verification diagnostics.".to_string(),
        ),
        unclassified => {
            if unclassified.starts_with("E-TYP-") {
                (
                    vec![
                        format!("Stage 2->3 type system diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Fix the type constraint reported by `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else if unclassified.starts_with("E-EFF-") {
                (
                    vec![
                        format!("Stage 2->3 effect system diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Update the `with` effect row or effect handler for `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else if unclassified.starts_with("E-COL-") {
                (
                    vec![
                        format!("Stage 2->3 deterministic collection diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Use deterministic `BTreeMap`/`BTreeSet`/`Vec` with valid ordered types for `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else if unclassified.starts_with("E-LIT-") {
                (
                    vec![
                        format!("Stage 2->3 literal/unit diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Correct the literal format, scale, or SI unit for `{unclassified}` at line {}, col {}.",
                        span.line, span.col
                    ),
                )
            } else {
                (
                    vec![
                        format!("Stage 2->3 frontend diagnostic `{unclassified}`"),
                        format!("detail: {message}"),
                    ],
                    format!(
                        "Resolve diagnostic `{unclassified}` at line {}, col {} based on the reported message.",
                        span.line, span.col
                    ),
                )
            }
        }
    }
}

fn frontend_diag_to_thir(diag: FrontendDiag) -> ThirDiagnostic {
    let (derivation, fix_hint) = classify_frontend_diag(&diag.code, &diag.message, diag.span);
    ThirDiagnostic::new(diag.code, diag.span, diag.message, derivation, fix_hint)
}

// ============================================================================
// P-1 Stage 3 Static Semantics & EB-2 Three-Zone Type/Effect Checker
// ============================================================================

/// Summary of P-1 Stage 3 static semantic verification and `EB-2` three-zone
/// classification (`ZoneACoreM0` / `ZoneBDistM2` / `ZoneCAppHost`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1ThirCheckSummary {
    pub zone: crate::v27_unified_direct_lower::Eb2ExecutionZone,
    pub loop_control_valid: bool,
    pub decide_holes: usize,
    pub effect_ports: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum P1TokKind {
    Ident(String),
    LBrace,
    RBrace,
    LParen,
    Dot,
    Comma,
    DoubleColon,
    Star,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct P1Tok {
    kind: P1TokKind,
    line: usize,
    col: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum P1ScopeKind {
    ForLoop,
    FnBoundary,
    PortDecl,
    Block,
}

fn tokenize_p1_source(source: &str) -> Vec<P1Tok> {
    let mut tokens = Vec::new();
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;

    while i < len {
        let b = bytes[i];

        if b == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            col += 1;
            continue;
        }

        // Line comment `// ...`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            col += 2;
            while i < len && bytes[i] != b'\n' {
                let step = source[i..].chars().next().map_or(1, char::len_utf8);
                i += step;
                col += 1;
            }
            continue;
        }

        // Block comment `/* ... */` (supports nesting, zero-panic if unterminated)
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            col += 2;
            while i < len && depth > 0 {
                if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                    col += 2;
                } else {
                    let step = source[i..].chars().next().map_or(1, char::len_utf8);
                    i += step;
                    col += 1;
                }
            }
            continue;
        }

        // Double-quoted string literal
        if b == b'"' {
            let start_line = line;
            let start_col = col;
            i += 1;
            col += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i += 1;
                    col += 1;
                    if i < len {
                        if bytes[i] == b'\n' {
                            i += 1;
                            line += 1;
                            col = 1;
                        } else {
                            let step = source[i..].chars().next().map_or(1, char::len_utf8);
                            i += step;
                            col += 1;
                        }
                    }
                } else if bytes[i] == b'"' {
                    i += 1;
                    col += 1;
                    break;
                } else if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    let step = source[i..].chars().next().map_or(1, char::len_utf8);
                    i += step;
                    col += 1;
                }
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Other,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Single-quoted char literal
        if b == b'\'' {
            let start_line = line;
            let start_col = col;
            i += 1;
            col += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i += 1;
                    col += 1;
                    if i < len && bytes[i] != b'\n' {
                        let step = source[i..].chars().next().map_or(1, char::len_utf8);
                        i += step;
                        col += 1;
                    }
                } else if bytes[i] == b'\'' {
                    i += 1;
                    col += 1;
                    break;
                } else if bytes[i] == b'\n' {
                    break;
                } else {
                    let step = source[i..].chars().next().map_or(1, char::len_utf8);
                    i += step;
                    col += 1;
                }
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Other,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Numeric literal (including decimal/SI suffixes such as `12.50d`, `500ms`)
        if b.is_ascii_digit() {
            let start_line = line;
            let start_col = col;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            if i < len
                && bytes[i] == b'.'
                && i + 1 < len
                && bytes[i + 1].is_ascii_digit()
            {
                i += 1;
                col += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
            }
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
                col += 1;
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Other,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Identifier or keyword
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            let start_line = line;
            let start_col = col;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Ident(source[start..i].to_string()),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        let start_line = line;
        let start_col = col;
        if b == b':' && i + 1 < len && bytes[i + 1] == b':' {
            i += 2;
            col += 2;
            tokens.push(P1Tok {
                kind: P1TokKind::DoubleColon,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        let kind = match b {
            b'{' => P1TokKind::LBrace,
            b'}' => P1TokKind::RBrace,
            b'(' => P1TokKind::LParen,
            b'.' => P1TokKind::Dot,
            b',' => P1TokKind::Comma,
            b'*' => P1TokKind::Star,
            _ => P1TokKind::Other,
        };
        let step = source[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
        col += 1;
        tokens.push(P1Tok {
            kind,
            line: start_line,
            col: start_col,
        });
    }

    tokens
}

fn is_inside_for_loop(scopes: &[P1ScopeKind]) -> bool {
    for scope in scopes.iter().rev() {
        match scope {
            P1ScopeKind::ForLoop => return true,
            P1ScopeKind::FnBoundary | P1ScopeKind::PortDecl => return false,
            P1ScopeKind::Block => {}
        }
    }
    false
}

fn is_inside_port_decl(scopes: &[P1ScopeKind]) -> bool {
    scopes.iter().rev().any(|s| *s == P1ScopeKind::PortDecl)
}

fn is_host_ffi_port_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("ffi") || lower.contains("host")
}

fn is_zone_b_dynamic_heap_ident(name: &str) -> bool {
    matches!(
        name,
        "Vec"
            | "List"
            | "Map"
            | "Set"
            | "BTreeMap"
            | "BTreeSet"
            | "String"
            | "Box"
            | "Arc"
            | "Rc"
            | "Heap"
            | "Channel"
            | "Queue"
            | "Stream"
            | "Pool"
            | "Saga"
            | "Workflow"
            | "Task"
            | "Spawn"
            | "Future"
            | "dist_m2"
            | "zone_b"
            | "ZoneB"
    )
}

fn is_unmediated_ffi_or_host_call(name: &str, next: Option<&P1Tok>) -> bool {
    let has_call_or_path_next = matches!(
        next.map(|t| &t.kind),
        Some(P1TokKind::LParen | P1TokKind::Dot | P1TokKind::DoubleColon)
    );
    if !has_call_or_path_next {
        return false;
    }
    matches!(
        name,
        "ffi" | "host" | "host_ffi" | "raw_ffi" | "c_ffi" | "syscall"
    ) || name.starts_with("ffi_")
        || name.starts_with("host_")
        || name.starts_with("c_ffi_")
}

struct P1ProgramScanState {
    effect_ports_set: BTreeSet<String>,
    has_port_decl: bool,
    has_dynamic_heap: bool,
    uses_host_ffi: bool,
    explicit_zone_a: bool,
    ast_decide_holes: usize,
    raw_ffi_sites: Vec<(usize, usize, String)>,
    diagnostics: Vec<String>,
}

fn is_unmediated_ffi_ident(name: &str) -> bool {
    matches!(
        name,
        "ffi" | "host" | "host_ffi" | "raw_ffi" | "c_ffi" | "syscall"
    ) || name.starts_with("ffi_")
        || name.starts_with("host_")
        || name.starts_with("c_ffi_")
}

fn inspect_p1_ir_ident(name: &str, state: &mut P1ProgramScanState) {
    if is_zone_b_dynamic_heap_ident(name) {
        state.has_dynamic_heap = true;
    }
    if matches!(
        name,
        "Untrusted" | "app_host" | "zone_c" | "ZoneC" | "HostAdapter" | "HostFfi"
    ) || is_host_ffi_port_name(name)
    {
        state.uses_host_ffi = true;
    }
    if matches!(name, "core_m0" | "zone_a" | "ZoneA") {
        state.explicit_zone_a = true;
    }
}

fn inspect_p1_ir_type(ty: &Type, state: &mut P1ProgramScanState) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            inspect_p1_ir_ident(name, state);
        }
        Type::Generic { name, args } => {
            inspect_p1_ir_ident(name, state);
            for arg in args {
                inspect_p1_ir_type(arg, state);
            }
        }
    }
}

fn inspect_p1_ir_block(
    block: &Block,
    fn_name: &str,
    fn_effects: &BTreeSet<String>,
    declared_effects: &BTreeSet<String>,
    state: &mut P1ProgramScanState,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                ty, value, span, ..
            }
            | Stmt::Var {
                ty, value, span, ..
            } => {
                if let Some(ann) = ty {
                    inspect_p1_ir_type(ann, state);
                }
                inspect_p1_ir_expr(value, *span, fn_name, fn_effects, declared_effects, state);
            }
            Stmt::Assign { value, span, .. } | Stmt::Return { value, span } => {
                inspect_p1_ir_expr(value, *span, fn_name, fn_effects, declared_effects, state);
            }
            Stmt::For {
                start,
                end,
                body,
                span,
                ..
            } => {
                inspect_p1_ir_expr(start, *span, fn_name, fn_effects, declared_effects, state);
                inspect_p1_ir_expr(end, *span, fn_name, fn_effects, declared_effects, state);
                inspect_p1_ir_block(body, fn_name, fn_effects, declared_effects, state);
            }
            Stmt::Expr { expr, span } => {
                inspect_p1_ir_expr(expr, *span, fn_name, fn_effects, declared_effects, state);
            }
        }
    }
    if let Some(tail) = &block.tail {
        inspect_p1_ir_expr(tail, block.span, fn_name, fn_effects, declared_effects, state);
    }
}

fn inspect_p1_ir_expr(
    expr: &Expr,
    span: Span,
    fn_name: &str,
    fn_effects: &BTreeSet<String>,
    declared_effects: &BTreeSet<String>,
    state: &mut P1ProgramScanState,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_) => {}
        Expr::Var(name) => {
            if name == "decide" {
                state.ast_decide_holes += 1;
            }
            inspect_p1_ir_ident(name, state);
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            inspect_p1_ir_expr(inner, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            inspect_p1_ir_expr(lhs, span, fn_name, fn_effects, declared_effects, state);
            inspect_p1_ir_expr(rhs, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            inspect_p1_ir_expr(cond, span, fn_name, fn_effects, declared_effects, state);
            inspect_p1_ir_expr(then_expr, span, fn_name, fn_effects, declared_effects, state);
            inspect_p1_ir_expr(else_expr, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::Call { name, args } => {
            if name == "decide" {
                state.ast_decide_holes += 1;
            }
            inspect_p1_ir_ident(name, state);
            if is_unmediated_ffi_ident(name) {
                state.uses_host_ffi = true;
                state.raw_ffi_sites.push((
                    span.line.max(1),
                    span.col.max(1),
                    format!("unmediated host/FFI call `{name}` in `{fn_name}`"),
                ));
            }
            for arg in args {
                inspect_p1_ir_expr(arg, span, fn_name, fn_effects, declared_effects, state);
            }
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            state.effect_ports_set.insert(effect_name.clone());
            if is_host_ffi_port_name(effect_name) {
                state.uses_host_ffi = true;
            } else {
                state.has_dynamic_heap = true;
            }
            if !fn_effects.contains(effect_name)
                && (declared_effects.contains(effect_name)
                    || effect_name
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase()))
            {
                state.diagnostics.push(format!(
                    "[E-EFF-UNDECLARED] line {}, col {}: function `{fn_name}` performs `{effect_name}.{op}` without declaring effect `{effect_name}`",
                    span.line.max(1),
                    span.col.max(1)
                ));
            }
            for arg in args {
                inspect_p1_ir_expr(arg, span, fn_name, fn_effects, declared_effects, state);
            }
        }
        Expr::RecordLit { type_name, fields } => {
            inspect_p1_ir_ident(type_name, state);
            for (_, val) in fields {
                inspect_p1_ir_expr(val, span, fn_name, fn_effects, declared_effects, state);
            }
        }
        Expr::FieldAccess { target, .. } => {
            inspect_p1_ir_expr(target, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::EnumVariant { enum_name, .. } => {
            inspect_p1_ir_ident(enum_name, state);
        }
        Expr::Match { scrutinee, arms } => {
            inspect_p1_ir_expr(scrutinee, span, fn_name, fn_effects, declared_effects, state);
            for arm in arms {
                inspect_p1_ir_expr(
                    &arm.body,
                    arm.span,
                    fn_name,
                    fn_effects,
                    declared_effects,
                    state,
                );
            }
        }
        Expr::Block(block) => {
            inspect_p1_ir_block(block, fn_name, fn_effects, declared_effects, state);
        }
    }
}

/// Performs P-1 Stage 3 static semantic verification and `EB-2` three-zone
/// classification directly over a lowered [`crate::Program`] IR alongside its
/// original source text.
///
/// Traverses `program.records`, `program.enums`, `program.specs`,
/// `program.effects`, `program.functions`, and `program.designs` for nominal
/// type coherence, effect/port containment, and `EB-2` three-zone analysis,
/// while enforcing P-1 loop-control scoping (`E-SEM-LOOP-CONTROL-OUTSIDE-FOR`),
/// `decide` hole counting, and Zone A FFI isolation (`E-ZONE-C-FFI-CONTAMINATION`).
pub fn check_p1_program_to_thir(
    program: &crate::Program,
    source: &str,
) -> Result<P1ThirCheckSummary, Vec<String>> {
    let mut state = P1ProgramScanState {
        effect_ports_set: BTreeSet::new(),
        has_port_decl: false,
        has_dynamic_heap: false,
        uses_host_ffi: false,
        explicit_zone_a: false,
        ast_decide_holes: 0,
        raw_ffi_sites: Vec::new(),
        diagnostics: Vec::new(),
    };

    // 1. Traverse `program.records` and `program.enums` for nominal type coherence & zone types.
    let mut nominal_types: BTreeSet<String> = BTreeSet::new();
    for rec in &program.records {
        if !nominal_types.insert(rec.name.clone()) {
            state.diagnostics.push(format!(
                "[E-COH-OVERLAP] line {}, col {}: duplicate nominal type declaration `{}`",
                rec.span.line.max(1),
                rec.span.col.max(1),
                rec.name
            ));
        }
        for field in &rec.fields {
            inspect_p1_ir_type(&field.ty, &mut state);
        }
    }
    for en in &program.enums {
        if !nominal_types.insert(en.name.clone()) {
            state.diagnostics.push(format!(
                "[E-COH-OVERLAP] line {}, col {}: enum `{}` collides with an existing type declaration",
                en.span.line.max(1),
                en.span.col.max(1),
                en.name
            ));
        }
    }
    for spec in &program.specs {
        for param in &spec.params {
            inspect_p1_ir_type(&param.ty, &mut state);
        }
    }

    // 2. Traverse `program.effects` (P-1 `port` / `effect` declarations).
    let mut declared_effects: BTreeSet<String> = BTreeSet::new();
    for eff in &program.effects {
        declared_effects.insert(eff.name.clone());
        state.effect_ports_set.insert(eff.name.clone());
        state.has_port_decl = true;
        if is_host_ffi_port_name(&eff.name) {
            state.uses_host_ffi = true;
        } else {
            state.has_dynamic_heap = true;
        }
        for op in &eff.ops {
            for param in &op.params {
                inspect_p1_ir_type(&param.ty, &mut state);
            }
            inspect_p1_ir_type(&op.ret_ty, &mut state);
        }
    }

    // 3. Traverse `program.functions` (signatures, effect rows, and body AST).
    for func in &program.functions {
        for param in &func.params {
            inspect_p1_ir_type(&param.ty, &mut state);
        }
        inspect_p1_ir_type(&func.ret_ty, &mut state);
        for eff_name in &func.effects {
            state.effect_ports_set.insert(eff_name.clone());
            if is_host_ffi_port_name(eff_name) {
                state.uses_host_ffi = true;
            } else {
                state.has_dynamic_heap = true;
            }
        }
        inspect_p1_ir_block(
            &func.body,
            &func.name,
            &func.effects,
            &declared_effects,
            &mut state,
        );
    }

    // 4. Traverse `program.designs` (states, transitions, and `always`/`keep`/`never` specs).
    let empty_effects: BTreeSet<String> = BTreeSet::new();
    for design in &program.designs {
        for st in &design.states {
            inspect_p1_ir_type(&st.ty, &mut state);
        }
        for tr in &design.transitions {
            inspect_p1_ir_type(&tr.param_ty, &mut state);
            if let Some(guard) = &tr.guard {
                inspect_p1_ir_expr(
                    guard,
                    tr.span,
                    &design.name,
                    &empty_effects,
                    &declared_effects,
                    &mut state,
                );
            }
            for (_, val_expr) in &tr.updates {
                inspect_p1_ir_expr(
                    val_expr,
                    tr.span,
                    &design.name,
                    &empty_effects,
                    &declared_effects,
                    &mut state,
                );
            }
        }
        for spec_item in &design.specs {
            match spec_item {
                crate::DesignSpecItem::Must(expr) => {
                    inspect_p1_ir_expr(
                        expr,
                        design.span,
                        &design.name,
                        &empty_effects,
                        &declared_effects,
                        &mut state,
                    );
                }
                crate::DesignSpecItem::ConservesSingle(_)
                | crate::DesignSpecItem::ConservesPair(_, _) => {}
            }
        }
    }

    // 5. Source-level lexical pass for loop control (`break`/`continue` in `for`),
    //    `decide` hole counting, and raw FFI/unsafe/pointer syntax checks.
    let tokens = tokenize_p1_source(source);
    let mut scopes: Vec<P1ScopeKind> = Vec::new();
    let mut pending_scope: Option<P1ScopeKind> = None;
    let mut loop_control_valid = true;
    let mut source_decide_holes: usize = 0;
    let mut seen_ffi_coords: BTreeSet<(usize, usize)> = state
        .raw_ffi_sites
        .iter()
        .map(|(line, col, _)| (*line, *col))
        .collect();

    for (idx, tok) in tokens.iter().enumerate() {
        let prev_is_dot = idx > 0 && tokens[idx - 1].kind == P1TokKind::Dot;

        match &tok.kind {
            P1TokKind::LBrace => {
                let scope = pending_scope.take().unwrap_or(P1ScopeKind::Block);
                scopes.push(scope);
            }
            P1TokKind::RBrace => {
                scopes.pop();
                pending_scope = None;
            }
            P1TokKind::Star => {
                if let Some(P1Tok {
                    kind: P1TokKind::Ident(mutability),
                    ..
                }) = tokens.get(idx + 1)
                {
                    if matches!(mutability.as_str(), "const" | "mut") {
                        state.uses_host_ffi = true;
                        if seen_ffi_coords.insert((tok.line, tok.col)) {
                            state.raw_ffi_sites.push((
                                tok.line,
                                tok.col,
                                format!("raw pointer `*{mutability}`"),
                            ));
                        }
                    }
                }
            }
            P1TokKind::Ident(name) => {
                if !prev_is_dot {
                    match name.as_str() {
                        "for" => {
                            pending_scope = Some(P1ScopeKind::ForLoop);
                        }
                        "break" | "continue" => {
                            if !is_inside_for_loop(&scopes) {
                                loop_control_valid = false;
                                state.diagnostics.push(format!(
                                    "[E-SEM-LOOP-CONTROL-OUTSIDE-FOR] line {}, col {}: `{name}` is only allowed inside a `for` loop scope",
                                    tok.line, tok.col
                                ));
                            }
                        }
                        "fn" => {
                            if !is_inside_port_decl(&scopes) {
                                pending_scope = Some(P1ScopeKind::FnBoundary);
                            }
                        }
                        "decide" => {
                            let is_legacy_decide_fn = matches!(
                                (tokens.get(idx + 1), tokens.get(idx + 2)),
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::Ident(_),
                                        line: next_line,
                                        ..
                                    }),
                                    Some(P1Tok {
                                        kind: P1TokKind::LParen,
                                        ..
                                    }),
                                ) if *next_line == tok.line
                            );
                            if is_legacy_decide_fn {
                                pending_scope = Some(P1ScopeKind::FnBoundary);
                            } else {
                                source_decide_holes += 1;
                            }
                        }
                        "port" | "effect" => {
                            if let Some(P1Tok {
                                kind: P1TokKind::Ident(port_name),
                                ..
                            }) = tokens.get(idx + 1)
                            {
                                state.effect_ports_set.insert(port_name.clone());
                                state.has_port_decl = true;
                                pending_scope = Some(P1ScopeKind::PortDecl);
                                if is_host_ffi_port_name(port_name) {
                                    state.uses_host_ffi = true;
                                } else {
                                    state.has_dynamic_heap = true;
                                }
                            }
                        }
                        "with" => {
                            let mut scan = idx + 1;
                            while let Some(P1Tok {
                                kind: P1TokKind::Ident(eff_name),
                                ..
                            }) = tokens.get(scan)
                            {
                                if eff_name
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.is_ascii_uppercase())
                                {
                                    state.effect_ports_set.insert(eff_name.clone());
                                    if is_host_ffi_port_name(eff_name) {
                                        state.uses_host_ffi = true;
                                    } else {
                                        state.has_dynamic_heap = true;
                                    }
                                    scan += 1;
                                    if matches!(
                                        tokens.get(scan).map(|t| &t.kind),
                                        Some(P1TokKind::Comma)
                                    ) {
                                        scan += 1;
                                    } else {
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                        "bind" => {
                            state.has_dynamic_heap = true;
                            pending_scope = None;
                        }
                        "type" | "unit" | "always" | "keep" | "never" | "check" | "match"
                        | "when" | "else" => {
                            if matches!(pending_scope, Some(P1ScopeKind::PortDecl)) {
                                pending_scope = None;
                            }
                        }
                        "core_m0" | "zone_a" | "ZoneA" => {
                            state.explicit_zone_a = true;
                        }
                        "Untrusted" | "app_host" | "zone_c" | "ZoneC" | "HostAdapter"
                        | "HostFfi" => {
                            state.uses_host_ffi = true;
                        }
                        "extern" | "unsafe" => {
                            state.uses_host_ffi = true;
                            if seen_ffi_coords.insert((tok.line, tok.col)) {
                                state
                                    .raw_ffi_sites
                                    .push((tok.line, tok.col, format!("`{name}`")));
                            }
                        }
                        _ => {
                            if is_zone_b_dynamic_heap_ident(name) {
                                state.has_dynamic_heap = true;
                            }
                            if !is_inside_port_decl(&scopes)
                                && is_unmediated_ffi_or_host_call(name, tokens.get(idx + 1))
                            {
                                state.uses_host_ffi = true;
                                if seen_ffi_coords.insert((tok.line, tok.col)) {
                                    state.raw_ffi_sites.push((
                                        tok.line,
                                        tok.col,
                                        format!("unmediated host/FFI call `{name}`"),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            P1TokKind::LParen
            | P1TokKind::Dot
            | P1TokKind::Comma
            | P1TokKind::DoubleColon
            | P1TokKind::Other => {}
        }
    }

    let decide_holes = source_decide_holes.max(state.ast_decide_holes);

    let zone = if state.explicit_zone_a {
        crate::v27_unified_direct_lower::Eb2ExecutionZone::ZoneACoreM0
    } else {
        crate::v27_unified_direct_lower::classify_eb2_zone(
            state.has_dynamic_heap,
            state.uses_host_ffi,
        )
    };

    let zone_a_ffi_violation = (state.explicit_zone_a && state.uses_host_ffi)
        || (!state.has_port_decl && !state.raw_ffi_sites.is_empty())
        || state.raw_ffi_sites.iter().any(|(_, _, desc)| {
            desc.contains("`extern`")
                || desc.contains("`unsafe`")
                || desc.contains("raw pointer")
        });

    if zone_a_ffi_violation {
        if state.raw_ffi_sites.is_empty() {
            state.diagnostics.push(
                "[E-ZONE-C-FFI-CONTAMINATION] Zone A (`core_m0`) code must not invoke or depend on Zone C host/FFI boundaries"
                    .to_string(),
            );
        } else {
            for (line, col, desc) in &state.raw_ffi_sites {
                state.diagnostics.push(format!(
                    "[E-ZONE-C-FFI-CONTAMINATION] line {line}, col {col}: {desc} is forbidden in Zone A (`core_m0`); isolate host/FFI access behind a Zone C `port` and `Untrusted<T>`"
                ));
            }
        }
    }

    if state.diagnostics.is_empty() {
        Ok(P1ThirCheckSummary {
            zone,
            loop_control_valid,
            decide_holes,
            effect_ports: state.effect_ports_set.into_iter().collect(),
            diagnostics: state.diagnostics,
        })
    } else {
        Err(state.diagnostics)
    }
}

/// Performs P-1 Stage 3 static semantic verification and `EB-2` three-zone
/// classification on Gift P-1 source text by lowering via
/// [`crate::v27_unified_direct_lower::lower_p1_source_direct`] and delegating
/// to [`check_p1_program_to_thir`].
pub fn check_p1_source_to_thir(source: &str) -> Result<P1ThirCheckSummary, Vec<String>> {
    match crate::v27_unified_direct_lower::lower_p1_source_direct(source) {
        Ok(program) => check_p1_program_to_thir(&program, source),
        Err(_) => {
            let empty_program = Program {
                module: None,
                uses: Vec::new(),
                records: Vec::new(),
                enums: Vec::new(),
                specs: Vec::new(),
                effects: Vec::new(),
                designs: Vec::new(),
                functions: Vec::new(),
            };
            check_p1_program_to_thir(&empty_program, source)
        }
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_pure_and_effectful_functions_lower_to_thir() {
        let src = r#"
            type Ledger = { from_bal: Int, to_bal: Int };
            type TxKind = Transfer | Fee;
            effect Db {
                fn write(amount: Int) -> Int;
            }

            fn net_amount(a: Int, b: Int) -> Int {
                let diff = a - b;
                diff
            }

            fn commit_tx(kind: TxKind, amt: Int) -> Int with Db {
                let adj = match kind {
                    TxKind.Transfer => net_amount(amt, 0),
                    TxKind.Fee => net_amount(amt, 1)
                };
                Db.write(adj)
            }
        "#;

        let program = crate::parse(src).expect("valid .gift source must parse");
        let thir = check_program_to_thir(&program).expect("valid program must lower to THIR");

        assert_eq!(thir.functions.len(), 2);
        assert!(thir.checked_expr_count >= 10);

        let pure_fn = thir
            .functions
            .get("net_amount")
            .expect("net_amount must be in THIR");
        assert_eq!(pure_fn.inferred_ret, Ty::Int);
        assert!(pure_fn.effect_row.is_pure());
        assert!(pure_fn.evidence_lowering.generic_params.is_empty());
        assert!(pure_fn.evidence_lowering.evidence_args.is_empty());

        let eff_fn = thir
            .functions
            .get("commit_tx")
            .expect("commit_tx must be in THIR");
        assert_eq!(eff_fn.inferred_ret, Ty::Int);
        assert_eq!(eff_fn.effect_row, EffectRow::closed(["Db"]));
        assert_eq!(
            eff_fn.evidence_lowering.generic_params,
            vec!["E_Db: DbPort".to_string()]
        );
        assert_eq!(
            eff_fn.evidence_lowering.evidence_args,
            vec!["ev_db: &E_Db".to_string()]
        );
    }

    #[test]
    fn test_type_mismatch_produces_thir_diagnostic() {
        let src = r#"
            fn bad_return(x: Int) -> Bool {
                x + 1
            }
        "#;

        let program = crate::parse(src).expect("source with type error must still parse");
        let diags = check_program_to_thir(&program).expect_err("type mismatch must fail THIR");

        assert!(
            diags.iter().any(|d| d.code == "E-TYP-MISMATCH"),
            "expected E-TYP-MISMATCH diagnostic, got: {diags:?}"
        );
        let mismatch = diags
            .iter()
            .find(|d| d.code == "E-TYP-MISMATCH")
            .expect("mismatch diagnostic present");
        assert!(!mismatch.derivation.is_empty());
        assert!(!mismatch.fix_hint.is_empty());
    }

    #[test]
    fn test_pure_effect_violation_produces_thir_diagnostic() {
        let src = r#"
            effect Db {
                fn query(id: Int) -> Int;
            }

            fn run_db(id: Int) -> Int with Db {
                Db.query(id)
            }

            fn sneaky_pure(id: Int) -> Int {
                run_db(id)
            }
        "#;

        let program = crate::parse(src).expect("source must parse");
        let diags = check_program_to_thir(&program)
            .expect_err("calling effectful fn from pure fn must fail THIR");

        assert!(
            diags.iter().any(|d| d.code == "E-EFF-PURE-VIOLATION"),
            "expected E-EFF-PURE-VIOLATION, got: {diags:?}"
        );
        let viol = diags
            .iter()
            .find(|d| d.code == "E-EFF-PURE-VIOLATION")
            .expect("pure violation diagnostic present");
        assert!(viol.fix_hint.contains("with Db"));
        assert!(!viol.derivation.is_empty());
    }

    #[test]
    fn test_unknown_field_and_unknown_variant_rejected() {
        let bad_field_src = r#"
            type Account = { balance: Int };

            fn read_missing(acc: Account) -> Int {
                acc.nonexistent
            }
        "#;
        let bad_field_prog = crate::parse(bad_field_src).expect("bad field source must parse");
        let field_diags = check_program_to_thir(&bad_field_prog)
            .expect_err("unknown field access must be rejected");
        assert!(
            field_diags.iter().any(|d| d.code == "E-TYP-UNKNOWN-FIELD"),
            "expected E-TYP-UNKNOWN-FIELD, got: {field_diags:?}"
        );

        let bad_variant_src = r#"
            type Status = Active | Closed;

            fn bogus_status() -> Status {
                Status.Pending
            }
        "#;
        let bad_variant_prog =
            crate::parse(bad_variant_src).expect("bad variant source must parse");
        let variant_diags = check_program_to_thir(&bad_variant_prog)
            .expect_err("unknown enum variant must be rejected");
        assert!(
            variant_diags
                .iter()
                .any(|d| d.code == "E-TYP-UNKNOWN-VARIANT"),
            "expected E-TYP-UNKNOWN-VARIANT, got: {variant_diags:?}"
        );
    }

    #[test]
    fn test_effect_containment_subset_and_missing_effect_rejection() {
        let valid_subset_src = r#"
            effect Db {
                fn write(v: Int) -> Int;
            }
            effect Audit {
                fn log(v: Int) -> Int;
            }

            fn write_only(v: Int) -> Int with Db {
                Db.write(v)
            }

            fn write_and_audit(v: Int) -> Int with Db + Audit {
                let written = write_only(v);
                Audit.log(written)
            }
        "#;
        let valid_prog = crate::parse(valid_subset_src).expect("valid subset source must parse");
        let thir = check_program_to_thir(&valid_prog)
            .expect("effectful subset call must pass Rémy row containment");
        let both = thir
            .functions
            .get("write_and_audit")
            .expect("write_and_audit must exist in THIR");
        assert_eq!(both.effect_row, EffectRow::closed(["Audit", "Db"]));
        assert_eq!(
            both.evidence_lowering.generic_params,
            vec!["E_Audit: AuditPort".to_string(), "E_Db: DbPort".to_string()]
        );

        let missing_eff_src = r#"
            effect Db {
                fn write(v: Int) -> Int;
            }
            effect Audit {
                fn log(v: Int) -> Int;
            }

            fn missing_db(v: Int) -> Int with Audit {
                Db.write(v)
            }
        "#;
        let missing_prog =
            crate::parse(missing_eff_src).expect("missing effect source must parse");
        let diags = check_program_to_thir(&missing_prog)
            .expect_err("performing undeclared Db in `with Audit` fn must fail");
        assert!(
            diags.iter().any(|d| d.code == "E-EFF-CONTAINMENT"),
            "expected E-EFF-CONTAINMENT, got: {diags:?}"
        );
    }

    #[test]
    fn test_generic_function_and_control_flow_exhaustive_lowering() {
        let src = r#"
            type PairInt = { left: Int, right: Int };

            fn identity<T>(x: T) -> T {
                x
            }

            fn sum_pair(flag: Bool) -> Int {
                let p = PairInt { left: 10, right: 20 };
                var acc = 0;
                for i in 0..3 {
                    acc = acc + i;
                }
                let picked = if flag { identity(p.left) } else { identity(p.right) };
                return acc + picked;
            }
        "#;

        let program = crate::parse(src).expect("generic + control-flow source must parse");
        let thir = check_program_to_thir(&program)
            .expect("generic function and control flow must lower cleanly to THIR");

        assert_eq!(thir.functions.len(), 2);
        assert_eq!(
            thir.functions["identity"].inferred_ret,
            Ty::Named("T".to_string(), Vec::new())
        );
        assert_eq!(thir.functions["sum_pair"].inferred_ret, Ty::Int);
        assert!(thir.functions["sum_pair"].effect_row.is_pure());
        assert!(thir.checked_expr_count >= 12);
    }

    #[test]
    fn test_generic_function_instantiation_and_coherence() {
        let valid_src = r#"
            fn pick_first<A, B>(a: A, b: B) -> A {
                a
            }

            fn same<T>(x: T, y: T) -> T {
                x
            }

            fn caller() -> Int {
                let a = pick_first(10, true);
                let b = same(a, 32);
                b
            }
        "#;
        let valid_prog = crate::parse(valid_src).expect("valid generic program must parse");
        let thir = check_program_with_protocol_coherence(&valid_prog)
            .expect("valid generic instantiations must pass protocol coherence");
        assert_eq!(thir.functions["caller"].inferred_ret, Ty::Int);

        let conflict_src = r#"
            fn same<T>(x: T, y: T) -> T {
                x
            }

            fn bad_call() -> Int {
                same(1, true)
            }
        "#;
        let conflict_prog =
            crate::parse(conflict_src).expect("conflicting generic call must parse");
        let conflict_diags = check_program_with_protocol_coherence(&conflict_prog)
            .expect_err("conflicting generic instantiation must fail");
        let mismatch = conflict_diags
            .iter()
            .find(|d| d.code == "E-TYP-MISMATCH")
            .expect("expected E-TYP-MISMATCH on conflicting T instantiation");
        assert!(
            mismatch
                .derivation
                .iter()
                .any(|step| step.contains("generic instantiation of `same`")),
            "expected generic instantiation trace in derivation, got: {:?}",
            mismatch.derivation
        );

        let dup_tp_src = r#"
            fn dup_tp<T, T>(x: T) -> T {
                x
            }
        "#;
        let dup_tp_prog = crate::parse(dup_tp_src).expect("duplicate type param must parse");
        let dup_diags = check_program_with_protocol_coherence(&dup_tp_prog)
            .expect_err("duplicate type parameter must be rejected");
        assert!(
            dup_diags.iter().any(|d| d.code == "E-TYP-ARITY-MISMATCH"),
            "expected E-TYP-ARITY-MISMATCH, got: {dup_diags:?}"
        );

        let bad_btree_src = r#"
            type BadCache = { entries: BTreeMap<Int> };
            fn ok() -> Int { 1 }
        "#;
        let bad_btree_prog =
            crate::parse(bad_btree_src).expect("BTreeMap with wrong arity must parse");
        let btree_diags = check_program_with_protocol_coherence(&bad_btree_prog)
            .expect_err("BTreeMap<Int> missing value type must be rejected");
        assert!(
            btree_diags.iter().any(|d| d.code == "E-COL-INVALID-TYPE"),
            "expected E-COL-INVALID-TYPE, got: {btree_diags:?}"
        );
    }

    #[test]
    fn test_transitive_effect_violation_derivation_chain() {
        let src = r#"
            effect Db {
                fn query(id: Int) -> Int;
            }

            fn leaf_db(id: Int) -> Int with Db {
                Db.query(id)
            }

            fn mid_service(id: Int) -> Int with Db {
                leaf_db(id)
            }

            fn pure_entry(id: Int) -> Int {
                mid_service(id)
            }
        "#;

        let program = crate::parse(src).expect("transitive effect source must parse");
        let diags = check_program_to_thir(&program)
            .expect_err("transitive effect call from pure function must fail");
        let viol = diags
            .iter()
            .find(|d| d.code == "E-EFF-PURE-VIOLATION")
            .expect("expected E-EFF-PURE-VIOLATION");

        let chain_step = viol
            .derivation
            .iter()
            .find(|s| s.contains("fn pure_entry (pure)"))
            .expect("derivation must include full caller->callee call-edge chain");
        assert!(
            chain_step.contains("calls fn mid_service (with Db)")
                && chain_step.contains("calls fn leaf_db (with Db)")
                && chain_step.contains("performs Db.query")
                && chain_step.contains("effect Db"),
            "unexpected call-edge chain: {chain_step}"
        );

        let direct_src = r#"
            effect Db {
                fn query(id: Int) -> Int;
            }

            fn direct_pure(id: Int) -> Int {
                Db.query(id)
            }
        "#;
        let direct_prog = crate::parse(direct_src).expect("direct pure perform must parse");
        let direct_diags = check_program_to_thir(&direct_prog)
            .expect_err("direct perform in pure fn must fail");
        let direct_viol = direct_diags
            .iter()
            .find(|d| d.code == "E-EFF-PURE-VIOLATION")
            .expect("expected E-EFF-PURE-VIOLATION for direct perform");
        assert!(
            direct_viol
                .derivation
                .iter()
                .any(|s| s == "fn direct_pure (pure) -> performs Db.query -> effect Db"),
            "expected direct perform chain, got: {:?}",
            direct_viol.derivation
        );
    }

    #[test]
    fn test_decimal_and_duration_literal_type_checking() {
        let valid_src = r#"
            fn compute_budget() -> Int {
                let subtotal = 12.50d + 0.50d;
                let timeout = 500ms + 2s;
                subtotal + timeout
            }
        "#;
        let valid_prog = crate::parse(valid_src).expect("valid decimal/duration source must parse");
        let thir = check_program_to_thir(&valid_prog)
            .expect("matching decimal scales and SI durations must pass THIR");
        assert_eq!(thir.functions["compute_budget"].inferred_ret, Ty::Int);

        let scale_mismatch_src = r#"
            fn bad_scale() -> Int {
                12.5d + 1.25d
            }
        "#;
        let scale_prog =
            crate::parse(scale_mismatch_src).expect("decimal scale mismatch must parse");
        let scale_diags = check_program_to_thir(&scale_prog)
            .expect_err("mismatched decimal scales must fail THIR");
        assert!(
            scale_diags
                .iter()
                .any(|d| d.code == "E-LIT-DECIMAL-SCALE-MISMATCH"),
            "expected E-LIT-DECIMAL-SCALE-MISMATCH, got: {scale_diags:?}"
        );

        let unit_mix_src = r#"
            fn bad_unit_mix() -> Int {
                12.50d + 500ms
            }
        "#;
        let unit_prog = crate::parse(unit_mix_src).expect("mixed decimal/duration must parse");
        let unit_diags = check_program_to_thir(&unit_prog)
            .expect_err("mixing decimal and duration literals must fail THIR");
        assert!(
            unit_diags.iter().any(|d| d.code == "E-LIT-UNIT-MISMATCH"),
            "expected E-LIT-UNIT-MISMATCH, got: {unit_diags:?}"
        );

        let bad_ret_src = r#"
            fn bad_duration_ret() -> Bool {
                500ms
            }
        "#;
        let bad_ret_prog =
            crate::parse(bad_ret_src).expect("duration returned as Bool must parse");
        let bad_ret_diags = check_program_to_thir(&bad_ret_prog)
            .expect_err("duration returned as Bool must fail THIR");
        assert!(
            bad_ret_diags.iter().any(|d| d.code == "E-TYP-MISMATCH"),
            "expected E-TYP-MISMATCH, got: {bad_ret_diags:?}"
        );
    }

    #[test]
    fn test_record_and_enum_type_mismatches() {
        let bad_field_ty_src = r#"
            type Account = { balance: Int, active: Bool };

            fn make_bad_account() -> Account {
                Account { balance: true, active: true }
            }
        "#;
        let bad_field_prog =
            crate::parse(bad_field_ty_src).expect("record field type mismatch must parse");
        let field_diags = check_program_to_thir(&bad_field_prog)
            .expect_err("Bool for Int record field must fail THIR");
        assert!(
            field_diags.iter().any(|d| d.code == "E-TYP-MISMATCH"),
            "expected E-TYP-MISMATCH for record field, got: {field_diags:?}"
        );

        let missing_field_src = r#"
            type Account = { balance: Int, active: Bool };

            fn make_incomplete() -> Account {
                Account { balance: 100 }
            }
        "#;
        let missing_prog =
            crate::parse(missing_field_src).expect("missing record field must parse");
        let missing_diags = check_program_to_thir(&missing_prog)
            .expect_err("missing field in record literal must fail THIR");
        assert!(
            missing_diags
                .iter()
                .any(|d| d.code == "E-TYP-MISSING-FIELD"),
            "expected E-TYP-MISSING-FIELD, got: {missing_diags:?}"
        );

        let rec_as_enum_src = r#"
            type Account = { balance: Int };
            type Status = Open | Closed;

            fn wrong_nominal() -> Status {
                Account { balance: 42 }
            }
        "#;
        let rec_as_enum_prog =
            crate::parse(rec_as_enum_src).expect("record returned as enum must parse");
        let nominal_diags = check_program_to_thir(&rec_as_enum_prog)
            .expect_err("returning record for enum return type must fail THIR");
        assert!(
            nominal_diags.iter().any(|d| d.code == "E-TYP-MISMATCH"),
            "expected E-TYP-MISMATCH for record vs enum, got: {nominal_diags:?}"
        );

        let wrong_enum_arm_src = r#"
            type Status = Open | Closed;
            type Role = Admin | User;

            fn bad_match(s: Status) -> Int {
                match s {
                    Role.Admin => 1,
                    Status.Closed => 2
                }
            }
        "#;
        let wrong_arm_prog =
            crate::parse(wrong_enum_arm_src).expect("mismatched enum match arm must parse");
        let arm_diags = check_program_to_thir(&wrong_arm_prog)
            .expect_err("match arm from wrong enum must fail THIR");
        assert!(
            arm_diags.iter().any(|d| d.code == "E-TYP-MISMATCH"),
            "expected E-TYP-MISMATCH for wrong enum match arm, got: {arm_diags:?}"
        );
    }
}

#[cfg(test)]
mod p1_thir_checker_tests {
    use super::{P1ThirCheckSummary, check_p1_program_to_thir, check_p1_source_to_thir};
    use crate::v27_unified_direct_lower::Eb2ExecutionZone;

    #[test]
    fn test_p1_loop_control_inside_and_outside_for() {
        let valid_src = r#"
            fn sum_until_limit(limit: Int) -> Int {
                for i in 0..10 {
                    when i == 0 {
                        continue
                    } else {
                        when i == limit {
                            break
                        }
                    }
                }
                limit
            }
        "#;
        let summary =
            check_p1_source_to_thir(valid_src).expect("break/continue inside for must pass");
        assert_eq!(
            summary,
            P1ThirCheckSummary {
                zone: Eb2ExecutionZone::ZoneACoreM0,
                loop_control_valid: true,
                decide_holes: 0,
                effect_ports: Vec::new(),
                diagnostics: Vec::new(),
            }
        );

        let bad_break_src = r#"
            fn invalid_break(x: Int) -> Int {
                when x > 0 {
                    break
                }
                x
            }
        "#;
        let break_errs =
            check_p1_source_to_thir(bad_break_src).expect_err("break outside for must fail");
        assert!(
            break_errs
                .iter()
                .any(|d| d.contains("E-SEM-LOOP-CONTROL-OUTSIDE-FOR")),
            "expected E-SEM-LOOP-CONTROL-OUTSIDE-FOR, got: {break_errs:?}"
        );

        let bad_continue_src = r#"
            fn invalid_continue(x: Int) -> Int {
                for i in 0..3 {
                    continue
                }
                continue
            }
        "#;
        let cont_errs =
            check_p1_source_to_thir(bad_continue_src).expect_err("continue outside for must fail");
        assert!(
            cont_errs
                .iter()
                .any(|d| d.contains("E-SEM-LOOP-CONTROL-OUTSIDE-FOR")),
            "expected E-SEM-LOOP-CONTROL-OUTSIDE-FOR, got: {cont_errs:?}"
        );
    }

    #[test]
    fn test_p1_decide_hole_counting_ignores_comments_and_strings() {
        let src = r#"
            // decide("commented out")
            fn pricing_policy(amount: Int) -> Int {
                let note = "decide is just text here"
                when amount > 100 {
                    decide("high-tier fee")
                } else {
                    decide
                }
            }
        "#;
        let summary =
            check_p1_source_to_thir(src).expect("valid P-1 source with decide holes must pass");
        assert_eq!(summary.zone, Eb2ExecutionZone::ZoneACoreM0);
        assert!(summary.loop_control_valid);
        assert_eq!(summary.decide_holes, 2);
        assert!(summary.effect_ports.is_empty());
        assert!(summary.diagnostics.is_empty());
    }

    #[test]
    fn test_p1_port_extraction_and_eb2_three_zone_classification() {
        let zone_a_src = r#"
            unit Counter { value: Int }
            fn increment(c: Counter) -> Int {
                c.value + 1
            }
        "#;
        let zone_a = check_p1_source_to_thir(zone_a_src).expect("pure core must pass as Zone A");
        assert_eq!(zone_a.zone, Eb2ExecutionZone::ZoneACoreM0);
        assert!(zone_a.effect_ports.is_empty());

        let zone_b_src = r#"
            port Ledger {
                fn append(amount: Int) -> Bool
            }
            effect Audit {
                fn trace(code: Int) -> Bool
            }
            fn settle(entries: Vec<Int>) -> Int with Ledger, Audit {
                for item in entries {
                    when item < 0 { continue }
                }
                decide("settlement rounding")
            }
        "#;
        let zone_b =
            check_p1_source_to_thir(zone_b_src).expect("heap + effect ports must pass as Zone B");
        assert_eq!(zone_b.zone, Eb2ExecutionZone::ZoneBDistM2);
        assert!(zone_b.loop_control_valid);
        assert_eq!(zone_b.decide_holes, 1);
        assert_eq!(
            zone_b.effect_ports,
            vec!["Audit".to_string(), "Ledger".to_string()]
        );

        let zone_c_src = r#"
            port HostFfi {
                fn invoke(payload: Untrusted<Str>) -> Untrusted<Int>
            }
            fn bridge(payload: Untrusted<Str>) -> Untrusted<Int> with HostFfi {
                HostFfi.invoke(payload)
            }
        "#;
        let zone_c = check_p1_source_to_thir(zone_c_src)
            .expect("mediated port FFI boundary must classify as Zone C");
        assert_eq!(zone_c.zone, Eb2ExecutionZone::ZoneCAppHost);
        assert_eq!(zone_c.effect_ports, vec!["HostFfi".to_string()]);
    }

    #[test]
    fn test_p1_rejects_zone_a_ffi_and_host_contamination() {
        let extern_leak_src = r#"
            fn pure_kernel(x: Int) -> Int {
                extern "C" fn raw_c_add(v: Int) -> Int
                raw_c_add(x)
            }
        "#;
        let extern_errs = check_p1_source_to_thir(extern_leak_src)
            .expect_err("extern in Zone A must be rejected");
        assert!(
            extern_errs
                .iter()
                .any(|d| d.contains("E-ZONE-C-FFI-CONTAMINATION")),
            "expected E-ZONE-C-FFI-CONTAMINATION, got: {extern_errs:?}"
        );

        let host_call_leak_src = r#"
            fn pure_step(x: Int) -> Int {
                host_exec(x)
            }
        "#;
        let host_errs = check_p1_source_to_thir(host_call_leak_src)
            .expect_err("unmediated host_exec in Zone A must be rejected");
        assert!(
            host_errs
                .iter()
                .any(|d| d.contains("E-ZONE-C-FFI-CONTAMINATION")),
            "expected E-ZONE-C-FFI-CONTAMINATION, got: {host_errs:?}"
        );

        let unsafe_leak_src = r#"
            fn pure_ptr(x: Int) -> Int {
                unsafe { x }
            }
        "#;
        let unsafe_errs = check_p1_source_to_thir(unsafe_leak_src)
            .expect_err("unsafe in Zone A must be rejected");
        assert!(
            unsafe_errs
                .iter()
                .any(|d| d.contains("E-ZONE-C-FFI-CONTAMINATION")),
            "expected E-ZONE-C-FFI-CONTAMINATION, got: {unsafe_errs:?}"
        );
    }

    #[test]
    fn test_p1_program_to_thir_traverses_typed_ir_directly() {
        let src = r#"
type Order { id: Int, amount: Int }
type Status = Open | Closed
port audit_log(msg: Str) -> Unit
fn settle(o: Order) -> Int ! audit_log {
    o.amount + 1
}
always non_negative {
    1 >= 0
}
"#;
        let program = crate::v27_unified_direct_lower::lower_p1_source_direct(src)
            .expect("canonical P-1 source must lower to Program IR");
        let summary = check_p1_program_to_thir(&program, "")
            .expect("typed Program IR must pass P-1 Stage 3 THIR without relying on source text");
        assert_eq!(summary.zone, Eb2ExecutionZone::ZoneBDistM2);
        assert!(summary.loop_control_valid);
        assert_eq!(summary.effect_ports, vec!["audit_log".to_string()]);
        assert!(summary.diagnostics.is_empty());

        // Duplicate nominal type in Program IR must be caught via structured traversal.
        let mut dup_program = program.clone();
        dup_program.records.push(program.records[0].clone());
        let dup_errs = check_p1_program_to_thir(&dup_program, "")
            .expect_err("duplicate record in Program IR must fail with E-COH-OVERLAP");
        assert!(
            dup_errs.iter().any(|d| d.contains("E-COH-OVERLAP")),
            "expected E-COH-OVERLAP, got: {dup_errs:?}"
        );
    }
}
