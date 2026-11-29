//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 4 MIR lossless pass-through for type-owned invariant obligations,
//! type method bodies, and construction-site invariant check hooks (Phase B.3).

use std::collections::{BTreeMap, BTreeSet};

use crate::mir_ssa_optimizer::{BlockId, LocalId, MirFunction, MirStmt, Operand, Rvalue};
use crate::pattern_decision_tree::TypeConstructors;
use crate::spine_stage3_thir::{
    ThirProgram, ThirTypeMethod, TypeObligation, TypeObligationKind,
    extract_type_members_from_program,
};
use crate::{Expr, Program, Type};

use super::{
    MirCompiledFn, MirDiagnostic, MirProgram, build_enum_discriminants, build_type_constructors,
    cfg_lowering::{build_record_field_types, collect_fn_borrowed_params},
    compile_single_fn_to_mir, lower_and_optimize_mir,
};

/// Lossless Stage 4 MIR representation of a type-owned invariant obligation
/// (`always` / `keep` / `never`), carrying its canonical check hook symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirTypeObligation {
    pub type_name: String,
    pub kind: TypeObligationKind,
    pub clause_index: usize,
    pub predicate: Expr,
    pub predicate_summary: String,
    pub referenced_fields: BTreeSet<String>,
    pub proof_by: Option<String>,
    pub check_fn_name: String,
}

impl MirTypeObligation {
    /// Converts a Stage 3 [`TypeObligation`] losslessly into a Stage 4 [`MirTypeObligation`].
    #[must_use]
    pub fn from_thir(ob: &TypeObligation) -> Self {
        let check_fn_name = match ob.kind {
            TypeObligationKind::Always | TypeObligationKind::Never => {
                format!("{}::__check_invariants", ob.type_name)
            }
            TypeObligationKind::Keep => format!("{}::__check_keep", ob.type_name),
        };
        Self {
            type_name: ob.type_name.clone(),
            kind: ob.kind,
            clause_index: ob.clause_index,
            predicate: ob.predicate.clone(),
            predicate_summary: ob.predicate_summary.clone(),
            referenced_fields: ob.referenced_fields.clone(),
            proof_by: ob.proof_by.clone(),
            check_fn_name,
        }
    }

    /// Returns the effective boolean predicate (`!predicate` for `never`, `predicate` otherwise).
    #[must_use]
    pub fn effective_predicate(&self) -> Expr {
        match self.kind {
            TypeObligationKind::Never => Expr::UnaryNot(Box::new(self.predicate.clone())),
            TypeObligationKind::Always | TypeObligationKind::Keep => self.predicate.clone(),
        }
    }
}

/// Record of an injected MIR construction-site invariant check hook (`__check_invariants`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MirInvariantHook {
    pub caller_fn: String,
    pub type_name: String,
    pub check_fn_name: String,
    pub block_id: BlockId,
    pub constructed_local: LocalId,
    pub obligation_count: usize,
}

/// Lossless Stage 4 MIR representation of a type-owned method, including its
/// compiled MIR body (when available) and construction-site invariant hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirTypeMethod {
    pub type_name: String,
    pub method_name: String,
    pub mangled_name: String,
    pub receiver_param: Option<String>,
    pub compiled_body: Option<MirCompiledFn>,
    pub invariant_check_hooks: Vec<MirInvariantHook>,
}

struct MethodLowerCtx<'a> {
    ctors: &'a TypeConstructors,
    enum_discriminants: &'a BTreeMap<(String, String), i128>,
    record_fields: &'a BTreeMap<String, Vec<Type>>,
    enum_names: &'a BTreeSet<String>,
    borrowed_fn_params: &'a BTreeMap<String, Vec<bool>>,
    type_obligations: &'a BTreeMap<String, Vec<MirTypeObligation>>,
}

/// Extracts and lowers any type-owned obligations and methods declared directly
/// on [`Program::records`], injecting construction-site invariant check hooks.
pub(super) fn lower_record_members_into_mir(
    program: &Program,
    mir_program: &mut MirProgram,
    diagnostics: &mut Vec<MirDiagnostic>,
) {
    let Ok((thir_obs, thir_methods)) = extract_type_members_from_program(program) else {
        return;
    };
    if thir_obs.is_empty() && thir_methods.is_empty() {
        return;
    }
    apply_thir_type_members_to_mir(program, &thir_obs, &thir_methods, mir_program, diagnostics);
}

/// Lowers and optimizes a [`Program`] into Stage 4 [`MirProgram`] while losslessly
/// threading Stage 3 [`ThirProgram`] `type_obligations` and `type_methods`,
/// compiling method bodies through the full Stage 4 MIR/CFG/Maranget pipeline,
/// and injecting construction-site invariant check hooks on `Rvalue::Construct`.
pub fn lower_and_optimize_mir_with_thir(
    program: &Program,
    thir: &ThirProgram,
) -> Result<MirProgram, Vec<MirDiagnostic>> {
    let mut mir_program = lower_and_optimize_mir(program)?;
    let mut method_diags: Vec<MirDiagnostic> = Vec::new();
    apply_thir_type_members_to_mir(
        program,
        &thir.type_obligations,
        &thir.type_methods,
        &mut mir_program,
        &mut method_diags,
    );

    if method_diags.is_empty() {
        Ok(mir_program)
    } else {
        Err(method_diags)
    }
}

fn apply_thir_type_members_to_mir(
    program: &Program,
    thir_obligations: &BTreeMap<String, Vec<TypeObligation>>,
    thir_methods: &BTreeMap<(String, String), ThirTypeMethod>,
    mir_program: &mut MirProgram,
    method_diags: &mut Vec<MirDiagnostic>,
) {
    let mut new_obligations: BTreeMap<String, Vec<MirTypeObligation>> = BTreeMap::new();
    for (type_name, obligations) in thir_obligations {
        if mir_program.type_obligations.contains_key(type_name) {
            continue;
        }
        let lowered: Vec<MirTypeObligation> = obligations
            .iter()
            .map(MirTypeObligation::from_thir)
            .collect();
        if !lowered.is_empty() {
            new_obligations.insert(type_name.clone(), lowered);
        }
    }

    if !new_obligations.is_empty() {
        for compiled_fn in mir_program.functions.values_mut() {
            let hooks =
                inject_construction_invariant_hooks(&mut compiled_fn.mir, &new_obligations);
            mir_program.construction_invariant_hooks.extend(hooks);
        }
        for (ty, obs) in new_obligations {
            mir_program.type_obligations.insert(ty, obs);
        }
    }

    if thir_methods.is_empty() {
        return;
    }

    let ctors = build_type_constructors(program);
    let enum_discriminants = build_enum_discriminants(program);
    let record_fields = build_record_field_types(program);
    let enum_names: BTreeSet<String> = program.enums.iter().map(|e| e.name.clone()).collect();
    let borrowed_fn_params = collect_fn_borrowed_params(program, &record_fields, &enum_names);
    let ctx = MethodLowerCtx {
        ctors: &ctors,
        enum_discriminants: &enum_discriminants,
        record_fields: &record_fields,
        enum_names: &enum_names,
        borrowed_fn_params: &borrowed_fn_params,
        type_obligations: &mir_program.type_obligations,
    };

    for ((type_name, method_name), thir_method) in thir_methods {
        let key = (type_name.clone(), method_name.clone());
        if mir_program.type_methods.contains_key(&key) {
            continue;
        }
        let mir_method = lower_thir_type_method(
            thir_method,
            &ctx,
            &mut mir_program.total_constants_folded,
            &mut mir_program.total_dead_stmts_removed,
            method_diags,
        );
        mir_program
            .construction_invariant_hooks
            .extend(mir_method.invariant_check_hooks.iter().cloned());
        mir_program.type_methods.insert(key, mir_method);
    }
}

fn lower_thir_type_method(
    method: &ThirTypeMethod,
    ctx: &MethodLowerCtx<'_>,
    total_constants_folded: &mut usize,
    total_dead_stmts_removed: &mut usize,
    diagnostics: &mut Vec<MirDiagnostic>,
) -> MirTypeMethod {
    let mut invariant_check_hooks = Vec::new();
    let compiled_body = method.decl.as_ref().map(|fn_decl| {
        let mut compiled = compile_single_fn_to_mir(
            fn_decl,
            ctx.ctors,
            ctx.enum_discriminants,
            ctx.record_fields,
            ctx.enum_names,
            ctx.borrowed_fn_params,
            diagnostics,
        );
        *total_constants_folded += compiled.opt_stats.constants_folded;
        *total_dead_stmts_removed += compiled.opt_stats.dead_stmts_removed;
        if !ctx.type_obligations.is_empty() {
            invariant_check_hooks =
                inject_construction_invariant_hooks(&mut compiled.mir, ctx.type_obligations);
        }
        compiled
    });

    MirTypeMethod {
        type_name: method.type_name.clone(),
        method_name: method.method_name.clone(),
        mangled_name: method.mangled_name.clone(),
        receiver_param: method.receiver_param.clone(),
        compiled_body,
        invariant_check_hooks,
    }
}

/// Scans every basic block of `mir` for `Rvalue::Construct { type_name, .. }`
/// statements whose nominal type owns `always`/`never` obligations, injects a
/// preserved `Rvalue::Call` to `{type_name}::__check_invariants` immediately
/// after construction, and returns the recorded [`MirInvariantHook`] entries.
pub fn inject_construction_invariant_hooks(
    mir: &mut MirFunction,
    type_obligations: &BTreeMap<String, Vec<MirTypeObligation>>,
) -> Vec<MirInvariantHook> {
    let mut next_local_id: u32 = 0;
    for bb in mir.blocks.values() {
        for stmt in &bb.stmts {
            next_local_id = next_local_id.max(stmt.dst.0.saturating_add(1));
        }
    }

    let caller_fn = mir.name.clone();
    let mut hooks: Vec<MirInvariantHook> = Vec::new();

    for (&block_id, bb) in &mut mir.blocks {
        let mut rewritten: Vec<MirStmt> = Vec::with_capacity(bb.stmts.len());
        for stmt in bb.stmts.drain(..) {
            let hook_info = if let Rvalue::Construct { ref type_name, .. } = stmt.rhs {
                type_obligations.get(type_name).and_then(|obs| {
                    let ctor_obs_count = obs
                        .iter()
                        .filter(|o| {
                            matches!(
                                o.kind,
                                TypeObligationKind::Always | TypeObligationKind::Never
                            )
                        })
                        .count();
                    if ctor_obs_count > 0 {
                        Some((
                            type_name.clone(),
                            format!("{type_name}::__check_invariants"),
                            stmt.dst,
                            ctor_obs_count,
                        ))
                    } else {
                        None
                    }
                })
            } else {
                None
            };

            rewritten.push(stmt);

            if let Some((type_name, check_fn_name, constructed_local, obligation_count)) = hook_info
            {
                let hook_dst = LocalId(next_local_id);
                next_local_id = next_local_id.saturating_add(1);
                rewritten.push(MirStmt {
                    dst: hook_dst,
                    rhs: Rvalue::Call {
                        callee: check_fn_name.clone(),
                        args: vec![Operand::Local(constructed_local)],
                    },
                });
                hooks.push(MirInvariantHook {
                    caller_fn: caller_fn.clone(),
                    type_name,
                    check_fn_name,
                    block_id,
                    constructed_local,
                    obligation_count,
                });
            }
        }
        bb.stmts = rewritten;
    }

    hooks
}
