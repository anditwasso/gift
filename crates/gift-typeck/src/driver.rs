#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

//! Module-level GPQ-SSA type-checking driver (`gift-typeck::driver`).
//!
//! Validates [`UpqModule`] type tables (`IrTypeInfo`), function signatures
//! (`IrFnSig`), SSA function arenas (`UpqFunctionArena`), execution-zone
//! boundaries (`ZoneTag`), and $\lambda_{\mathrm{GUA}}$ zero-proof-tax principal
//! inference with `{0, 1, ω}` multiplicity constraints via [`crate::jpi5`].

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::module::{
    BuiltinIntrinsic, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64, TY_UNIT,
    UpqModule,
};
use gift_ir::span::{DebugSpan, FileId, Span};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode, ZoneTag};

use crate::decimal_unit::{Decimal, MAX_DECIMAL_SCALE};
use crate::jpi5::{
    Expr, Jpi5Error, Jpi5Solver, Multiplicity, PrincipalJudgment, Scheme, Ty, TypeEnv,
    infer_zero_tax_principal,
};
use crate::lattice::TypeModifiers;
use crate::visibility::{IdentCase, Visibility, classify_ident_case};

/// Aggregate outcome of running [`check_upq_module`] over a [`UpqModule`].
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct TypeckReport {
    /// Total number of [`UpqFunctionArena`] bodies checked in the module.
    pub checked_functions: usize,
    /// Total number of [`IrTypeInfo`] entries checked in the module.
    pub checked_types: usize,
    /// Diagnostics emitted during type, zone, multiplicity, and principal inference checks.
    pub diagnostics: Vec<Diagnostic>,
}

impl TypeckReport {
    /// Returns `true` if no error-level diagnostics were emitted.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.diagnostics
            .iter()
            .all(|d| d.severity != DiagSeverity::Error)
    }
}

fn push_err(diags: &mut Vec<Diagnostic>, code: DiagCode, span: Span, msg: impl Into<String>) {
    diags.push(Diagnostic::error(code, span, msg));
}

fn err(diags: &mut Vec<Diagnostic>, code: DiagCode, msg: impl Into<String>) {
    push_err(diags, code, Span::DUMMY, msg);
}

fn typ_err(diags: &mut Vec<Diagnostic>, span: Span, msg: impl Into<String>) {
    push_err(diags, DiagCode::ETypAmbiguous, span, msg);
}

const fn is_int_type(ty: TypeId) -> bool {
    ty.0 == TY_I64.0 || ty.0 == TY_U64.0
}

fn is_int_type_info(ty: TypeId, type_by_id: &BTreeMap<TypeId, &IrTypeInfo>) -> bool {
    is_int_type(ty)
        || type_by_id.get(&ty).is_some_and(|info| {
            matches!(
                info.name.as_str(),
                "I8" | "I16"
                    | "I32"
                    | "I64"
                    | "I128"
                    | "U8"
                    | "U16"
                    | "U32"
                    | "U64"
                    | "U128"
                    | "Int"
                    | "i8"
                    | "i16"
                    | "i32"
                    | "i64"
                    | "i128"
                    | "u8"
                    | "u16"
                    | "u32"
                    | "u64"
                    | "u128"
            )
        })
}

fn is_float_type_info(ty: TypeId, type_by_id: &BTreeMap<TypeId, &IrTypeInfo>) -> bool {
    ty == TY_F64
        || type_by_id
            .get(&ty)
            .is_some_and(|info| matches!(info.name.as_str(), "F32" | "F64" | "f32" | "f64"))
}

#[derive(Clone, Copy)]
enum ArithKind {
    IntBin,
    IntUn,
    FloatBin,
    FloatUn,
}

const fn classify_arith(op: OpCode) -> Option<ArithKind> {
    match op {
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU => Some(ArithKind::IntBin),
        OpCode::INeg => Some(ArithKind::IntUn),
        OpCode::FAdd | OpCode::FSub | OpCode::FMul | OpCode::FDiv | OpCode::FRem => {
            Some(ArithKind::FloatBin)
        }
        OpCode::FNeg => Some(ArithKind::FloatUn),
        _ => None,
    }
}

const fn zone_rank(zone: ZoneTag) -> Option<u8> {
    match zone {
        ZoneTag::ZoneA => Some(0),
        ZoneTag::ZoneB => Some(1),
        ZoneTag::ZoneC => Some(2),
        ZoneTag::PolyZone => None,
    }
}

const fn zone_label(zone: ZoneTag) -> &'static str {
    match zone {
        ZoneTag::ZoneA => "ZoneA",
        ZoneTag::ZoneB => "ZoneB",
        ZoneTag::ZoneC => "ZoneC",
        ZoneTag::PolyZone => "PolyZone",
    }
}

fn map_jpi5_error_code(err: &Jpi5Error) -> DiagCode {
    match err {
        Jpi5Error::PolyRecursion { .. } => DiagCode::ETypPolyRecursion,
        Jpi5Error::SecretExposeCps { .. } => DiagCode::ESecExposeCps,
        Jpi5Error::SecretLeak { .. } => DiagCode::ESecForbiddenImpl,
        Jpi5Error::CapabilityViolation(_) => DiagCode::ECapNotSend,
        Jpi5Error::UnboundVariable(_)
        | Jpi5Error::TypeMismatch { .. }
        | Jpi5Error::OccursCheck { .. }
        | Jpi5Error::ArityMismatch { .. }
        | Jpi5Error::NotCallable(_)
        | Jpi5Error::RefinementContradiction { .. }
        | Jpi5Error::ExpectedSecret(_) => DiagCode::ETypAmbiguous,
    }
}

fn validate_ident(
    name: &str,
    expected: IdentCase,
    empty_msg: String,
    reserved_prefix: &str,
    ns_msg: String,
    diags: &mut Vec<Diagnostic>,
) {
    if name.is_empty() {
        err(diags, DiagCode::ETypAmbiguous, empty_msg);
    } else if name.starts_with("__") {
        err(
            diags,
            DiagCode::ELexDoubleUnderscore,
            format!("{reserved_prefix} `{name}` uses reserved `__` prefix"),
        );
    } else if classify_ident_case(name) != expected {
        err(diags, DiagCode::EResModValCollision, ns_msg);
    }
}

/// Validates every [`IrTypeInfo`], [`IrFnSig`], and [`UpqFunctionArena`] in `module`,
/// including zone-boundary checks and `JPI_5` zero-proof-tax principal inference with
/// `{0, 1, ω}` multiplicity enforcement.
#[must_use]
pub fn check_upq_module(module: &UpqModule) -> TypeckReport {
    let mut diagnostics = Vec::new();
    let mut type_by_id = BTreeMap::new();
    for ty in &module.types {
        validate_type_info(ty, &mut type_by_id, &mut diagnostics);
    }

    let (mut fn_by_name, mut sig_by_id) = (BTreeMap::new(), BTreeMap::new());
    for sig in &module.fn_sigs {
        validate_fn_sig(
            sig,
            module,
            &type_by_id,
            &mut fn_by_name,
            &mut sig_by_id,
            &mut diagnostics,
        );
    }

    if let Some(entry_id) = module.entry_fn_id
        && !sig_by_id.contains_key(&entry_id)
    {
        err(
            &mut diagnostics,
            DiagCode::ETypAmbiguous,
            format!(
                "module `{}` entry_fn_id {entry_id} has no matching IrFnSig",
                module.name
            ),
        );
    }

    let base_env = build_module_jpi5_env(module, &type_by_id);

    for arena in &module.functions {
        validate_function_arena(
            arena,
            module,
            &type_by_id,
            &sig_by_id,
            &base_env,
            &mut diagnostics,
        );
    }

    TypeckReport {
        checked_functions: module.functions.len(),
        checked_types: module.types.len(),
        diagnostics,
    }
}

/// Backfills any `TY_UNIT` or unresolved function return types in `module.fn_sigs`
/// from the corresponding function arena's `Return` value node type, then runs
/// [`check_upq_module`].
#[must_use]
pub fn infer_and_check_upq_module(module: &mut UpqModule) -> TypeckReport {
    let known_types: BTreeSet<TypeId> = module.types.iter().map(|t| t.id).collect();
    let mut inferred_returns: BTreeMap<u64, TypeId> = BTreeMap::new();

    for arena in &module.functions {
        for node in &arena.nodes {
            if node.opcode() != Some(OpCode::Return) || node.a == NodeId::NONE.raw() {
                continue;
            }
            if let Some(&ret_ty) = arena.types.get(node.a as usize)
                && ret_ty != TY_UNIT
                && ret_ty.is_some()
                && (known_types.is_empty() || known_types.contains(&ret_ty))
            {
                inferred_returns.insert(arena.fn_def_id, ret_ty);
                break;
            }
        }
    }

    for sig in &mut module.fn_sigs {
        let needs_backfill = sig.ret_type == TY_UNIT
            || (!known_types.is_empty() && !known_types.contains(&sig.ret_type));
        if needs_backfill && let Some(&inferred_ty) = inferred_returns.get(&sig.fn_def_id) {
            sig.ret_type = inferred_ty;
        }
    }

    check_upq_module(module)
}

/// Converts a canonical Gift surface/IR type string (including `Outcome4<T, E>`,
/// `Slice<u8>`, `Secret<T>`, `Decimal<S>`, tuples, and generic nominal types) into a
/// [`crate::jpi5::Ty`].
#[must_use]
pub fn parse_ir_type_name(name: &str) -> Ty {
    let trimmed = name.trim();
    match trimmed {
        "()" | "Unit" => return Ty::Unit,
        "Bool" => return Ty::Bool,
        "I64" => return Ty::I64,
        "U64" => return Ty::U64,
        "F64" => return Ty::F64,
        "Str" | "Text" => return Ty::Str,
        "!" | "Never" => return Ty::Never,
        "u8" | "U8" => return Ty::Named(String::from("u8"), Vec::new()),
        _ => {}
    }

    if trimmed.starts_with('(') && trimmed.ends_with(')') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        let elems = split_top_level_args(inner)
            .into_iter()
            .map(parse_ir_type_name)
            .collect();
        return Ty::Tuple(elems);
    }

    if let Some((head, raw_args)) = split_generic_head(trimmed) {
        let args: Vec<Ty> = split_top_level_args(raw_args)
            .into_iter()
            .map(parse_ir_type_name)
            .collect();
        if head == "Secret" && args.len() == 1 {
            return Ty::Secret(Box::new(args[0].clone()));
        }
        if head == "Decimal" {
            let scale = raw_args
                .split(',')
                .next_back()
                .and_then(|s| s.trim().parse::<u8>().ok())
                .unwrap_or(0);
            return Ty::Decimal(scale);
        }
        if head == "Outcome4" {
            return Ty::Named(String::from("Outcome4"), args);
        }
        if head == "Slice" {
            return Ty::Named(String::from("Slice"), args);
        }
        return Ty::Named(head.to_owned(), args);
    }

    if let Some(scale_str) = trimmed
        .strip_prefix("Decimal:")
        .or_else(|| trimmed.strip_prefix("Decimal_"))
        && let Ok(scale) = scale_str.trim().parse::<u8>()
    {
        return Ty::Decimal(scale);
    }

    Ty::Named(trimmed.to_owned(), Vec::new())
}

/// Converts a [`TypeId`] into a [`crate::jpi5::Ty`] using the module's [`IrTypeInfo`] table.
#[must_use]
pub fn ir_type_to_jpi5_ty(ty_id: TypeId, type_by_id: &BTreeMap<TypeId, &IrTypeInfo>) -> Ty {
    match ty_id {
        TY_UNIT => Ty::Unit,
        TY_BOOL => Ty::Bool,
        TY_I64 => Ty::I64,
        TY_U64 => Ty::U64,
        TY_F64 => Ty::F64,
        TY_STR => Ty::Str,
        _ => match type_by_id.get(&ty_id) {
            Some(info) => {
                let parsed = parse_ir_type_name(&info.name);
                if info.is_secret && !matches!(parsed, Ty::Secret(_)) {
                    Ty::Secret(Box::new(parsed))
                } else {
                    parsed
                }
            }
            None => Ty::Named(format!("TypeId({})", ty_id.raw()), Vec::new()),
        },
    }
}

/// Unifies two type expressions (supporting `Outcome4<T, E>`, `Slice<u8>`, generic
/// parameters, and type variables) under a [`Jpi5Solver`].
///
/// # Errors
///
/// Returns [`Jpi5Error`] when `lhs` and `rhs` fail unification, arity checking, occurs-check,
/// or `Secret<T>` non-leakage constraints.
pub fn unify_generic_types(solver: &mut Jpi5Solver, lhs: &Ty, rhs: &Ty) -> Result<Ty, Jpi5Error> {
    solver.unify(lhs, rhs)?;
    Ok(solver.resolve(lhs))
}

/// Unifies `Slice<u8>` against a concrete `Ty` expression, resolving generic parameters if
/// present.
///
/// # Errors
///
/// Returns [`Jpi5Error`] if `ty` cannot unify with `Slice<u8>`.
pub fn unify_slice_u8(solver: &mut Jpi5Solver, ty: &Ty) -> Result<Ty, Jpi5Error> {
    let slice_u8 = Ty::Named(
        String::from("Slice"),
        vec![Ty::Named(String::from("u8"), Vec::new())],
    );
    unify_generic_types(solver, &slice_u8, ty)
}

/// Unifies an `Outcome4<ok_ty, err_ty>` type expression against a target `Ty` expression.
///
/// # Errors
///
/// Returns [`Jpi5Error`] if `ty` is incompatible with `Outcome4<ok_ty, err_ty>`.
pub fn unify_outcome4(
    solver: &mut Jpi5Solver,
    ok_ty: Ty,
    err_ty: Ty,
    target: &Ty,
) -> Result<Ty, Jpi5Error> {
    let outcome = Ty::Named(String::from("Outcome4"), vec![ok_ty, err_ty]);
    unify_generic_types(solver, &outcome, target)
}

fn split_generic_head(s: &str) -> Option<(&str, &str)> {
    if let Some(open) = s.find('<')
        && s.ends_with('>')
    {
        return Some((s[..open].trim(), &s[open + 1..s.len() - 1]));
    }
    if let Some(open) = s.find('(')
        && s.ends_with(')')
        && open > 0
    {
        return Some((s[..open].trim(), &s[open + 1..s.len() - 1]));
    }
    None
}

fn split_top_level_args(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut start = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            ',' if angle == 0 && paren == 0 => {
                let seg = inner[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn build_module_jpi5_env(
    module: &UpqModule,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
) -> TypeEnv {
    let mut env = TypeEnv::new();
    for sig in &module.fn_sigs {
        let param_tys: Vec<Ty> = sig
            .param_types
            .iter()
            .map(|&tid| ir_type_to_jpi5_ty(tid, type_by_id))
            .collect();
        let ret_ty = ir_type_to_jpi5_ty(sig.ret_type, type_by_id);
        let effs: Vec<String> = sig
            .declared_effects
            .iter()
            .filter_map(|&idx| module.effect_names.get(idx as usize).cloned())
            .collect();
        let fn_ty = Ty::Fn(param_tys, Box::new(ret_ty), effs);
        let scheme = Scheme::mono(fn_ty);
        env.insert(format!("fn#{}", sig.fn_def_id), scheme.clone());
        env.insert(sig.name.clone(), scheme);
    }
    env
}

fn validate_type_info<'a>(
    ty: &'a IrTypeInfo,
    type_by_id: &mut BTreeMap<TypeId, &'a IrTypeInfo>,
    diags: &mut Vec<Diagnostic>,
) {
    if ty.id.is_none() {
        err(
            diags,
            DiagCode::ETypAmbiguous,
            format!("type `{}` uses sentinel TypeId::NONE", ty.name),
        );
    } else if let Some(prev) = type_by_id.insert(ty.id, ty) {
        err(
            diags,
            DiagCode::ETypAmbiguous,
            format!(
                "duplicate TypeId({}) for type `{}` (already bound to `{}`)",
                ty.id.raw(),
                ty.name,
                prev.name
            ),
        );
    }

    validate_ident(
        &ty.name,
        IdentCase::UpperIdent,
        format!("TypeId({}) has an empty type name", ty.id.raw()),
        "type name",
        format!(
            "type `{}` violates TypeNs UpperIdent naming convention",
            ty.name
        ),
        diags,
    );

    if !ty.align_bytes.is_power_of_two() {
        err(
            diags,
            DiagCode::ELayInfSize,
            format!(
                "type `{}` has non-power-of-two alignment ({})",
                ty.name, ty.align_bytes
            ),
        );
    }
    if ty.is_linear && ty.size_bytes == 0 {
        err(
            diags,
            DiagCode::EAbiLinearZstForbidden,
            format!(
                "linear type `{}` has size_bytes == 0 (zero-sized linear type forbidden)",
                ty.name
            ),
        );
    }
    if ty.is_linear && ty.is_copy {
        err(
            diags,
            DiagCode::ETypAmbiguous,
            format!("type `{}` cannot be both linear and Copy", ty.name),
        );
    }
    if ty.is_secret && ty.is_copy {
        err(
            diags,
            DiagCode::ESecForbiddenImpl,
            format!("Secret type `{}` cannot satisfy Copy", ty.name),
        );
    }
    if let Some(Err(reason)) = check_decimal_type_scale(&ty.name) {
        err(
            diags,
            DiagCode::ETypAmbiguous,
            format!("invalid Decimal type `{}`: {reason}", ty.name),
        );
    }
}

fn validate_fn_sig<'a>(
    sig: &'a IrFnSig,
    module: &UpqModule,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
    fn_by_name: &mut BTreeMap<&'a str, u64>,
    sig_by_id: &mut BTreeMap<u64, &'a IrFnSig>,
    diags: &mut Vec<Diagnostic>,
) {
    if let Some(&prev_id) = fn_by_name.get(sig.name.as_str()) {
        err(
            diags,
            DiagCode::EVisExportCollision,
            format!(
                "duplicate function name `{}` (fn_def_id {} collides with {})",
                sig.name, sig.fn_def_id, prev_id
            ),
        );
    } else {
        fn_by_name.insert(sig.name.as_str(), sig.fn_def_id);
    }

    if let Some(prev) = sig_by_id.insert(sig.fn_def_id, sig) {
        err(
            diags,
            DiagCode::EVisExportCollision,
            format!(
                "duplicate fn_def_id {} for function `{}` (already bound to `{}`)",
                sig.fn_def_id, sig.name, prev.name
            ),
        );
    }

    let is_intrinsic = BuiltinIntrinsic::from_name(&sig.name).is_some();
    if !is_intrinsic {
        validate_ident(
            &sig.name,
            IdentCase::LowerIdent,
            format!("function fn_def_id={} has an empty name", sig.fn_def_id),
            "function",
            format!(
                "function `{}` violates ValueNs LowerIdent naming convention",
                sig.name
            ),
            diags,
        );
    }

    if sig.param_count as usize != sig.param_types.len() {
        err(
            diags,
            DiagCode::ETypAmbiguous,
            format!(
                "function `{}` declares param_count={} but lists {} param_types",
                sig.name,
                sig.param_count,
                sig.param_types.len()
            ),
        );
    }

    let fn_vis = Visibility::from_ident(&sig.name);
    let check_types_present = !module.types.is_empty();
    for ty_id in sig
        .param_types
        .iter()
        .copied()
        .chain(std::iter::once(sig.ret_type))
    {
        if ty_id.is_none() {
            err(
                diags,
                DiagCode::ETypAmbiguous,
                format!(
                    "function `{}` references unresolved TypeId::NONE in signature",
                    sig.name
                ),
            );
        } else if let Some(ty_info) = type_by_id.get(&ty_id) {
            if !is_intrinsic
                && let Err(vis_err) = fn_vis.check_signature_leak(
                    &sig.name,
                    &[(&ty_info.name, Visibility::from_ident(&ty_info.name))],
                )
            {
                err(diags, vis_err.diag_code(), vis_err.to_string());
            }
        } else if check_types_present {
            err(
                diags,
                DiagCode::ETypAmbiguous,
                format!(
                    "function `{}` references unknown TypeId({})",
                    sig.name,
                    ty_id.raw()
                ),
            );
        }
    }

    for &eff_idx in &sig.declared_effects {
        if (eff_idx as usize) >= module.effect_names.len() {
            err(
                diags,
                DiagCode::EPkgEffectMismatch,
                format!(
                    "function `{}` references out-of-bounds effect index {eff_idx} (effect_names len = {})",
                    sig.name,
                    module.effect_names.len()
                ),
            );
        }
    }
}

fn is_type_assignable(module: &UpqModule, got: TypeId, expected: TypeId) -> bool {
    if got == expected {
        return true;
    }
    if let (
        Some(gift_ir::types::IrCompoundLayout::Slice { elem: exp_elem, .. }),
        Some(
            gift_ir::types::IrCompoundLayout::Array { elem: got_elem, .. }
            | gift_ir::types::IrCompoundLayout::Slice { elem: got_elem, .. },
        ),
    ) = (
        module.compound_layout_of(expected),
        module.compound_layout_of(got),
    ) && got_elem == exp_elem
    {
        return true;
    }
    false
}

fn check_call_args(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    callee_sig: &IrFnSig,
    callee_id: u64,
    arg_nodes: &[u32],
    span: Span,
    diags: &mut Vec<Diagnostic>,
) {
    for (arg_idx, (&arg_raw, &expected_ty)) in
        arg_nodes.iter().zip(&callee_sig.param_types).enumerate()
    {
        match arena.types.get(arg_raw as usize).copied() {
            Some(actual_ty) if !is_type_assignable(module, actual_ty, expected_ty) => typ_err(
                diags,
                span,
                format!(
                    "call to `{}` (fn_def_id={callee_id}) argument {arg_idx} expects TypeId({}), got TypeId({})",
                    callee_sig.name,
                    expected_ty.raw(),
                    actual_ty.raw()
                ),
            ),
            None => typ_err(
                diags,
                span,
                format!(
                    "call to `{}` (fn_def_id={callee_id}) argument {arg_idx} references out-of-bounds NodeId({arg_raw})",
                    callee_sig.name
                ),
            ),
            Some(_) => {}
        }
    }
}

fn validate_call_node(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    idx: usize,
    node: &UpqNode,
    caller_sig: Option<&IrFnSig>,
    sig_by_id: &BTreeMap<u64, &IrFnSig>,
    span: Span,
    diags: &mut Vec<Diagnostic>,
) {
    let callee_id = u64::from(node.a);
    let Some(callee_sig) = sig_by_id.get(&callee_id).copied() else {
        typ_err(
            diags,
            span,
            format!(
                "call in fn_def_id={} references unknown callee fn_def_id={callee_id}",
                arena.fn_def_id
            ),
        );
        return;
    };

    if let Some(caller) = caller_sig
        && let (Some(caller_rank), Some(callee_rank)) =
            (zone_rank(caller.zone), zone_rank(callee_sig.zone))
        && callee_rank > caller_rank
    {
        push_err(
            diags,
            DiagCode::EZoneBoundary,
            span,
            format!(
                "zone boundary violation: {} function `{}` cannot call {} function `{}`",
                zone_label(caller.zone),
                caller.name,
                zone_label(callee_sig.zone),
                callee_sig.name
            ),
        );
    }

    if let Some(res_ty) = arena.types.get(idx).copied()
        && res_ty != callee_sig.ret_type
    {
        typ_err(
            diags,
            span,
            format!(
                "call to `{}` (fn_def_id={callee_id}) returns TypeId({}), but call node has TypeId({})",
                callee_sig.name,
                callee_sig.ret_type.raw(),
                res_ty.raw()
            ),
        );
    }

    let check_arity = |got: u32, diags: &mut Vec<Diagnostic>| {
        if got != callee_sig.param_count {
            typ_err(
                diags,
                span,
                format!(
                    "call to `{}` (fn_def_id={callee_id}) expects {} argument(s), got {got}",
                    callee_sig.name, callee_sig.param_count
                ),
            );
        }
    };

    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => {
            let Some(args) = arena.ext_slice(node.b, node.c) else {
                typ_err(
                    diags,
                    span,
                    format!(
                        "call in fn_def_id={} has out-of-bounds ExtSlice(offset={}, len={})",
                        arena.fn_def_id, node.b, node.c
                    ),
                );
                return;
            };
            check_arity(node.c, diags);
            check_call_args(module, arena, callee_sig, callee_id, args, span, diags);
        }
        OperandEnc::Inline3 => {
            let none = NodeId::NONE.raw();
            let inline_args: &[u32] = match (node.b == none, node.c == none) {
                (true, true) => &[],
                (false, true) => std::slice::from_ref(&node.b),
                (false, false) => &[node.b, node.c],
                (true, false) => {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "inline call to `{}` (fn_def_id={callee_id}) has malformed Inline3 operands (arg0 is NONE while arg1 is NodeId({}))",
                            callee_sig.name, node.c
                        ),
                    );
                    return;
                }
            };
            if callee_sig.param_count > 2 {
                typ_err(
                    diags,
                    span,
                    format!(
                        "inline call to `{}` (fn_def_id={callee_id}) expects {} argument(s), but Inline3 carries at most 2",
                        callee_sig.name, callee_sig.param_count
                    ),
                );
            } else {
                check_arity(inline_args.len() as u32, diags);
            }
            check_call_args(
                module,
                arena,
                callee_sig,
                callee_id,
                inline_args,
                span,
                diags,
            );
        }
        OperandEnc::Imm64 | OperandEnc::VecDesc => {}
    }
}

fn check_arith_op(
    arena: &UpqFunctionArena,
    idx: usize,
    node: &UpqNode,
    op: OpCode,
    kind: ArithKind,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
    span: Span,
    diags: &mut Vec<Diagnostic>,
) {
    let is_float = matches!(kind, ArithKind::FloatBin | ArithKind::FloatUn);
    let label = if is_float { "float" } else { "integer" };
    let valid_ty = |t: TypeId| {
        if is_float {
            is_float_type_info(t, type_by_id)
        } else {
            is_int_type_info(t, type_by_id)
        }
    };

    match kind {
        ArithKind::IntBin | ArithKind::FloatBin => {
            let lhs = arena.types.get(node.a as usize).copied();
            let rhs = arena.types.get(node.b as usize).copied();
            match (lhs, rhs) {
                (Some(lt), Some(rt)) if valid_ty(lt) && lt == rt => {
                    if let Some(res_ty) = arena.types.get(idx).copied()
                        && res_ty != lt
                    {
                        let exp = if is_float {
                            format!("F64 (TypeId({}))", TY_F64.raw())
                        } else {
                            format!("TypeId({})", lt.raw())
                        };
                        typ_err(
                            diags,
                            span,
                            format!(
                                "{label} op `{}` produces TypeId({}), expected {exp}",
                                op.name(),
                                res_ty.raw()
                            ),
                        );
                    }
                }
                (Some(lt), Some(rt)) => {
                    let req = if is_float {
                        "F64 operands"
                    } else {
                        "matching integer operands"
                    };
                    typ_err(
                        diags,
                        span,
                        format!(
                            "{label} op `{}` requires {req}, got TypeId({}) and TypeId({})",
                            op.name(),
                            lt.raw(),
                            rt.raw()
                        ),
                    );
                }
                _ => typ_err(
                    diags,
                    span,
                    format!(
                        "{label} op `{}` references out-of-bounds operand(s) ({}, {})",
                        op.name(),
                        node.a,
                        node.b
                    ),
                ),
            }
        }
        ArithKind::IntUn | ArithKind::FloatUn => match arena.types.get(node.a as usize).copied() {
            Some(lt) if valid_ty(lt) => {}
            Some(lt) => {
                let req = if is_float {
                    "F64 operand"
                } else {
                    "integer operand"
                };
                typ_err(
                    diags,
                    span,
                    format!(
                        "{label} op `{}` requires {req}, got TypeId({})",
                        op.name(),
                        lt.raw()
                    ),
                );
            }
            None => typ_err(
                diags,
                span,
                format!(
                    "{label} op `{}` references out-of-bounds NodeId({})",
                    op.name(),
                    node.a
                ),
            ),
        },
    }
}

fn validate_function_arena(
    arena: &UpqFunctionArena,
    module: &UpqModule,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
    sig_by_id: &BTreeMap<u64, &IrFnSig>,
    base_env: &TypeEnv,
    diags: &mut Vec<Diagnostic>,
) {
    let arena_valid = arena.validate();
    if !arena_valid {
        err(
            diags,
            DiagCode::ETypAmbiguous,
            format!(
                "UPQ function arena (fn_def_id={}) failed structural validation",
                arena.fn_def_id
            ),
        );
    }
    let fn_sig = sig_by_id.get(&arena.fn_def_id).copied();
    if fn_sig.is_none() {
        err(
            diags,
            DiagCode::ETypAmbiguous,
            format!(
                "UPQ function arena (fn_def_id={}) has no matching IrFnSig",
                arena.fn_def_id
            ),
        );
    }

    for (idx, node) in arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else { continue };
        let debug_span = u32::try_from(idx)
            .ok()
            .and_then(|raw| arena.node_span(NodeId(raw)))
            .unwrap_or(DebugSpan::DUMMY);
        let span = Span::from_debug_span(FileId::DUMMY, debug_span);

        if let Some(sig) = fn_sig {
            let node_zone = node.meta_decoded().zone();
            if let (Some(fn_rank), Some(n_rank)) = (zone_rank(sig.zone), zone_rank(node_zone))
                && n_rank > fn_rank
            {
                push_err(
                    diags,
                    DiagCode::EZoneBoundary,
                    span,
                    format!(
                        "zone boundary violation in `{}`: {} node `{}` exceeds function {}",
                        sig.name,
                        zone_label(node_zone),
                        op.name(),
                        zone_label(sig.zone)
                    ),
                );
            }
        }

        match op {
            OpCode::Call | OpCode::TailCall => {
                validate_call_node(module, arena, idx, node, fn_sig, sig_by_id, span, diags)
            }
            OpCode::Return => {
                if let Some(sig) = fn_sig
                    && sig.ret_type != TY_UNIT
                {
                    if node.a == NodeId::NONE.raw() {
                        typ_err(
                            diags,
                            span,
                            format!(
                                "return in `{}` expects TypeId({}), got no value",
                                sig.name,
                                sig.ret_type.raw()
                            ),
                        );
                    } else {
                        match arena.types.get(node.a as usize).copied() {
                            Some(got) if !is_type_assignable(module, got, sig.ret_type) => {
                                typ_err(
                                    diags,
                                    span,
                                    format!(
                                        "return in `{}` expects TypeId({}), got TypeId({})",
                                        sig.name,
                                        sig.ret_type.raw(),
                                        got.raw()
                                    ),
                                );
                            }
                            None => typ_err(
                                diags,
                                span,
                                format!(
                                    "return in `{}` references out-of-bounds NodeId({})",
                                    sig.name, node.a
                                ),
                            ),
                            Some(_) => {}
                        }
                    }
                }
            }
            OpCode::Branch => match arena.types.get(node.a as usize).copied() {
                Some(TY_BOOL) => {}
                Some(got) => typ_err(
                    diags,
                    span,
                    format!(
                        "branch condition in fn_def_id={} must be Bool (TypeId({})), got TypeId({})",
                        arena.fn_def_id,
                        TY_BOOL.raw(),
                        got.raw()
                    ),
                ),
                None => typ_err(
                    diags,
                    span,
                    format!(
                        "branch condition in fn_def_id={} references out-of-bounds NodeId({})",
                        arena.fn_def_id, node.a
                    ),
                ),
            },
            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IDivU
            | OpCode::IRemS
            | OpCode::IRemU
            | OpCode::INeg
            | OpCode::FAdd
            | OpCode::FSub
            | OpCode::FMul
            | OpCode::FDiv
            | OpCode::FNeg
            | OpCode::FRem => {
                if let Some(kind) = classify_arith(op) {
                    check_arith_op(arena, idx, node, op, kind, type_by_id, span, diags);
                }
            }
            OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::Shl
            | OpCode::ShrU
            | OpCode::ShrS => {
                match (
                    arena.types.get(node.a as usize).copied(),
                    arena.types.get(node.b as usize).copied(),
                ) {
                    (Some(lt), Some(rt))
                        if (is_int_type_info(lt, type_by_id) || lt == TY_BOOL)
                            && (is_int_type_info(rt, type_by_id) || rt == TY_BOOL) => {}
                    (Some(lt), Some(rt)) => typ_err(
                        diags,
                        span,
                        format!(
                            "bitwise/shift op `{}` requires integer or Bool operands, got TypeId({}) and TypeId({})",
                            op.name(),
                            lt.raw(),
                            rt.raw()
                        ),
                    ),
                    _ => typ_err(
                        diags,
                        span,
                        format!(
                            "bitwise/shift op `{}` references out-of-bounds operand(s) ({}, {})",
                            op.name(),
                            node.a,
                            node.b
                        ),
                    ),
                }
            }
            OpCode::BitNot => match arena.types.get(node.a as usize).copied() {
                Some(lt) if is_int_type_info(lt, type_by_id) || lt == TY_BOOL => {}
                Some(lt) => typ_err(
                    diags,
                    span,
                    format!(
                        "bitwise op `{}` requires integer or Bool operand, got TypeId({})",
                        op.name(),
                        lt.raw()
                    ),
                ),
                None => typ_err(
                    diags,
                    span,
                    format!(
                        "bitwise op `{}` references out-of-bounds NodeId({})",
                        op.name(),
                        node.a
                    ),
                ),
            },
            OpCode::ICmp => {
                if arena.types.get(node.a as usize).is_none()
                    || arena.types.get(node.b as usize).is_none()
                {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "comparison op `ICmp` references out-of-bounds operand(s) ({}, {})",
                            node.a, node.b
                        ),
                    );
                } else if let Some(res_ty) = arena.types.get(idx).copied()
                    && res_ty != TY_BOOL
                {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "comparison op `ICmp` produces TypeId({}), expected Bool (TypeId({}))",
                            res_ty.raw(),
                            TY_BOOL.raw()
                        ),
                    );
                }
            }
            OpCode::FCmp => {
                match (
                    arena.types.get(node.a as usize).copied(),
                    arena.types.get(node.b as usize).copied(),
                ) {
                    (Some(lt), Some(rt))
                        if is_float_type_info(lt, type_by_id)
                            && is_float_type_info(rt, type_by_id) =>
                    {
                        if let Some(res_ty) = arena.types.get(idx).copied()
                            && res_ty != TY_BOOL
                        {
                            typ_err(
                                diags,
                                span,
                                format!(
                                    "float comparison `FCmp` produces TypeId({}), expected Bool (TypeId({}))",
                                    res_ty.raw(),
                                    TY_BOOL.raw()
                                ),
                            );
                        }
                    }
                    (Some(lt), Some(rt)) => typ_err(
                        diags,
                        span,
                        format!(
                            "float comparison `FCmp` requires float operands, got TypeId({}) and TypeId({})",
                            lt.raw(),
                            rt.raw()
                        ),
                    ),
                    _ => typ_err(
                        diags,
                        span,
                        format!(
                            "float comparison `FCmp` references out-of-bounds operand(s) ({}, {})",
                            node.a, node.b
                        ),
                    ),
                }
            }
            OpCode::Select | OpCode::CtSelect => {
                match arena.types.get(node.a as usize).copied() {
                    Some(TY_BOOL) => {}
                    Some(got) => typ_err(
                        diags,
                        span,
                        format!(
                            "`{}` condition must be Bool (TypeId({})), got TypeId({})",
                            op.name(),
                            TY_BOOL.raw(),
                            got.raw()
                        ),
                    ),
                    None => typ_err(
                        diags,
                        span,
                        format!(
                            "`{}` condition references out-of-bounds NodeId({})",
                            op.name(),
                            node.a
                        ),
                    ),
                }
                if arena.types.get(node.b as usize).is_none()
                    || arena.types.get(node.c as usize).is_none()
                {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "`{}` branch value references out-of-bounds NodeId ({}, {})",
                            op.name(),
                            node.b,
                            node.c
                        ),
                    );
                }
            }
            OpCode::SExt | OpCode::ZExt | OpCode::Trunc | OpCode::BitCast => {
                if arena.types.get(node.a as usize).is_none() {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "cast op `{}` references out-of-bounds NodeId({})",
                            op.name(),
                            node.a
                        ),
                    );
                }
            }
            OpCode::IntToFloat => match arena.types.get(node.a as usize).copied() {
                Some(src_ty) if is_int_type_info(src_ty, type_by_id) => {
                    if let Some(res_ty) = arena.types.get(idx).copied()
                        && !is_float_type_info(res_ty, type_by_id)
                    {
                        typ_err(
                            diags,
                            span,
                            format!("`IntToFloat` produces non-float TypeId({})", res_ty.raw()),
                        );
                    }
                }
                Some(src_ty) => typ_err(
                    diags,
                    span,
                    format!(
                        "`IntToFloat` requires integer operand, got TypeId({})",
                        src_ty.raw()
                    ),
                ),
                None => typ_err(
                    diags,
                    span,
                    format!("`IntToFloat` references out-of-bounds NodeId({})", node.a),
                ),
            },
            OpCode::FloatToInt => match arena.types.get(node.a as usize).copied() {
                Some(src_ty) if is_float_type_info(src_ty, type_by_id) => {
                    if let Some(res_ty) = arena.types.get(idx).copied()
                        && !is_int_type_info(res_ty, type_by_id)
                    {
                        typ_err(
                            diags,
                            span,
                            format!("`FloatToInt` produces non-integer TypeId({})", res_ty.raw()),
                        );
                    }
                }
                Some(src_ty) => typ_err(
                    diags,
                    span,
                    format!(
                        "`FloatToInt` requires float operand, got TypeId({})",
                        src_ty.raw()
                    ),
                ),
                None => typ_err(
                    diags,
                    span,
                    format!("`FloatToInt` references out-of-bounds NodeId({})", node.a),
                ),
            },
            OpCode::Switch
            | OpCode::Load
            | OpCode::StructProj
            | OpCode::TupleProj
            | OpCode::EnumTag
            | OpCode::EnumPayload
            | OpCode::SliceLen
            | OpCode::Assert
            | OpCode::Assume => {
                if node.a != NodeId::NONE.raw() && arena.types.get(node.a as usize).is_none() {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "`{}` references out-of-bounds NodeId({})",
                            op.name(),
                            node.a
                        ),
                    );
                }
            }
            OpCode::Store | OpCode::SliceGet => {
                if (node.a != NodeId::NONE.raw() && arena.types.get(node.a as usize).is_none())
                    || (node.b != NodeId::NONE.raw() && arena.types.get(node.b as usize).is_none())
                {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "`{}` references out-of-bounds operand(s) ({}, {})",
                            op.name(),
                            node.a,
                            node.b
                        ),
                    );
                }
            }
            OpCode::SliceSet => {
                if (node.a != NodeId::NONE.raw() && arena.types.get(node.a as usize).is_none())
                    || (node.b != NodeId::NONE.raw() && arena.types.get(node.b as usize).is_none())
                    || (node.c != NodeId::NONE.raw() && arena.types.get(node.c as usize).is_none())
                {
                    typ_err(
                        diags,
                        span,
                        format!(
                            "`SliceSet` references out-of-bounds operand(s) ({}, {}, {})",
                            node.a, node.b, node.c
                        ),
                    );
                }
            }
            OpCode::Phi => {
                if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice
                    && let Some(pairs) = arena.ext_slice(node.a, node.b)
                {
                    for pair in pairs.as_chunks::<2>().0 {
                        let val_id = pair[1];
                        if val_id != NodeId::NONE.raw()
                            && arena.types.get(val_id as usize).is_none()
                        {
                            typ_err(
                                diags,
                                span,
                                format!(
                                    "`Phi` incoming value references out-of-bounds NodeId({val_id})"
                                ),
                            );
                        }
                    }
                }
            }
            OpCode::StructNew | OpCode::TupleNew | OpCode::ArrayNew | OpCode::SliceNew => {
                if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice
                    && let Some(elems) = arena.ext_slice(node.a, node.b)
                {
                    for &elem in elems {
                        if elem != NodeId::NONE.raw() && arena.types.get(elem as usize).is_none() {
                            typ_err(
                                diags,
                                span,
                                format!(
                                    "`{}` element references out-of-bounds NodeId({elem})",
                                    op.name()
                                ),
                            );
                        }
                    }
                }
            }
            OpCode::EnumNew => {
                if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                    if let Some(elems) = arena.ext_slice(node.b, node.c) {
                        for &elem in elems {
                            if elem != NodeId::NONE.raw()
                                && arena.types.get(elem as usize).is_none()
                            {
                                typ_err(
                                    diags,
                                    span,
                                    format!(
                                        "`EnumNew` element references out-of-bounds NodeId({elem})"
                                    ),
                                );
                            }
                        }
                    }
                } else {
                    for &elem in &[node.b, node.c] {
                        if elem != NodeId::NONE.raw() && arena.types.get(elem as usize).is_none() {
                            typ_err(
                                diags,
                                span,
                                format!(
                                    "`EnumNew` operand references out-of-bounds NodeId({elem})"
                                ),
                            );
                        }
                    }
                }
            }
            OpCode::Nop
            | OpCode::Param
            | OpCode::Jump
            | OpCode::CallIndirect
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::ConstInt
            | OpCode::ConstFloat
            | OpCode::ConstBool
            | OpCode::ConstSym
            | OpCode::ConstUnit
            | OpCode::ZeroInit
            | OpCode::StackSlot
            | OpCode::FieldAddr
            | OpCode::IndexAddr
            | OpCode::BorrowShared
            | OpCode::BorrowMut
            | OpCode::EndLoan
            | OpCode::Alloc
            | OpCode::Dup
            | OpCode::Drop
            | OpCode::DropReuse
            | OpCode::ReuseConstruct
            | OpCode::CowCheck
            | OpCode::MemCopy
            | OpCode::Fence
            | OpCode::EffPerform
            | OpCode::EffHandle
            | OpCode::EffResume
            | OpCode::EffAbort
            | OpCode::EvidenceGet
            | OpCode::EvidencePush
            | OpCode::EvidencePop
            | OpCode::ClosureNew
            | OpCode::ClosureEnv
            | OpCode::EpochBarrier
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::CtDeclassify
            | OpCode::ZoneBridge
            | OpCode::VecSplat
            | OpCode::VecLoad
            | OpCode::VecStore
            | OpCode::VecBinOp
            | OpCode::VecReduce
            | OpCode::VecShuffle => {}
        }
    }

    if arena_valid && let Some(sig) = fn_sig {
        run_jpi5_principal_check(arena, module, sig, type_by_id, sig_by_id, base_env, diags);
    }
}

fn run_jpi5_principal_check(
    arena: &UpqFunctionArena,
    module: &UpqModule,
    sig: &IrFnSig,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
    sig_by_id: &BTreeMap<u64, &IrFnSig>,
    base_env: &TypeEnv,
    diags: &mut Vec<Diagnostic>,
) {
    let mut env = base_env.clone();
    let mut linear_bindings: BTreeMap<String, (Span, String)> = BTreeMap::new();
    let mut linear_params: BTreeSet<String> = BTreeSet::new();

    for (idx, node) in arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else { continue };
        let Some(&ty_id) = arena.types.get(idx) else {
            continue;
        };
        let is_linear = type_by_id.get(&ty_id).is_some_and(|info| info.is_linear);
        let name = format!("n{idx}");
        let jpi_ty = ir_type_to_jpi5_ty(ty_id, type_by_id);
        let debug_span = u32::try_from(idx)
            .ok()
            .and_then(|raw| arena.node_span(NodeId(raw)))
            .unwrap_or(DebugSpan::DUMMY);
        let span = Span::from_debug_span(FileId::DUMMY, debug_span);

        if is_linear && !matches!(op, OpCode::Return | OpCode::Drop | OpCode::DropReuse) {
            let type_name = type_by_id
                .get(&ty_id)
                .map_or_else(|| format!("TypeId({})", ty_id.raw()), |i| i.name.clone());
            linear_bindings.insert(name.clone(), (span, type_name));
            if op == OpCode::Param {
                linear_params.insert(name.clone());
            }
        }

        if op == OpCode::Param {
            env.insert(name, Scheme::mono(jpi_ty));
        }
    }

    let Some(expr) = lower_arena_to_jpi5_expr(arena, type_by_id, sig_by_id) else {
        return;
    };

    let mut solver = Jpi5Solver::new();
    register_module_nominal_modifiers(&mut solver, module);
    match infer_zero_tax_principal(&mut solver, &env, &expr) {
        Ok(judgment) => {
            check_principal_multiplicities(
                sig,
                module,
                &judgment,
                &linear_bindings,
                &linear_params,
                diags,
            );
        }
        Err(jpi_err) => {
            let code = map_jpi5_error_code(&jpi_err);
            // Avoid duplicating type/arity errors already emitted by SSA node checks.
            let already_reported = matches!(
                jpi_err,
                Jpi5Error::TypeMismatch { .. } | Jpi5Error::ArityMismatch { .. }
            ) && diags.iter().any(|d| d.code == DiagCode::ETypAmbiguous);
            if !already_reported {
                err(
                    diags,
                    code,
                    format!(
                        "JPI_5 principal inference failed in `{}`: {jpi_err}",
                        sig.name
                    ),
                );
            }
        }
    }
}

fn register_module_nominal_modifiers(solver: &mut Jpi5Solver, module: &UpqModule) {
    for ty in &module.types {
        if ty.id.raw() > TY_STR.raw() || ty.is_linear || ty.is_secret {
            solver.register_nominal_modifiers(
                ty.name.clone(),
                TypeModifiers {
                    has_linear: ty.is_linear,
                    is_secret: ty.is_secret,
                    non_copy: !ty.is_copy,
                    ..TypeModifiers::default()
                },
            );
        }
    }
}

fn check_principal_multiplicities(
    sig: &IrFnSig,
    _module: &UpqModule,
    judgment: &PrincipalJudgment,
    linear_bindings: &BTreeMap<String, (Span, String)>,
    linear_params: &BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for (var_name, (span, type_name)) in linear_bindings {
        match judgment.var_multiplicities.get(var_name).copied() {
            Some(Multiplicity::Omega) => {
                push_err(
                    diags,
                    DiagCode::EMemLinearSplitState,
                    *span,
                    format!(
                        "linear value `{var_name}` of type `{type_name}` in `{}` used with multiplicity ω (>1)",
                        sig.name
                    ),
                );
            }
            Some(Multiplicity::Zero) | None if linear_params.contains(var_name) => {
                push_err(
                    diags,
                    DiagCode::EMemLinearEarlyExit,
                    *span,
                    format!(
                        "linear parameter `{var_name}` of type `{type_name}` in `{}` left unconsumed (multiplicity 0)",
                        sig.name
                    ),
                );
            }
            Some(Multiplicity::One) | Some(Multiplicity::Zero) | None => {}
        }
    }
}

fn lower_arena_to_jpi5_expr(
    arena: &UpqFunctionArena,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
    sig_by_id: &BTreeMap<u64, &IrFnSig>,
) -> Option<Expr> {
    let ret_idx = arena
        .nodes
        .iter()
        .rposition(|n| n.opcode() == Some(OpCode::Return))?;
    let ret_node = arena.nodes.get(ret_idx)?;

    let body = if ret_node.a == NodeId::NONE.raw() {
        Expr::LitUnit
    } else {
        lower_node_expr(arena, ret_node.a, type_by_id, sig_by_id, 0)?
    };

    // Wrap top-level non-Return nodes that define SSA bindings used later in a `Let` chain
    // so `infer_zero_tax_principal` computes `{0, 1, ω}` multiplicity grades for every binding.
    let mut wrapped = body;
    for idx in (0..ret_idx).rev() {
        let Some(node) = arena.nodes.get(idx) else {
            continue;
        };
        let Some(op) = node.opcode() else { continue };
        if matches!(
            op,
            OpCode::Param | OpCode::Return | OpCode::Jump | OpCode::Branch
        ) {
            continue;
        }
        let is_linear = arena
            .types
            .get(idx)
            .and_then(|tid| type_by_id.get(tid))
            .is_some_and(|info| info.is_linear);
        if !is_linear {
            continue;
        }
        if let Some(val_expr) = lower_node_expr(arena, idx as u32, type_by_id, sig_by_id, 0) {
            wrapped = Expr::Let {
                name: format!("n{idx}"),
                ann: None,
                when_preds: Vec::new(),
                value: Box::new(val_expr),
                body: Box::new(wrapped),
            };
        }
    }
    Some(wrapped)
}

fn lower_node_expr(
    arena: &UpqFunctionArena,
    raw_id: u32,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
    sig_by_id: &BTreeMap<u64, &IrFnSig>,
    depth: usize,
) -> Option<Expr> {
    if depth > 64 {
        return None;
    }
    let idx = usize::try_from(raw_id).ok()?;
    let node = arena.nodes.get(idx)?;
    let op = node.opcode()?;
    let ty_id = arena.types.get(idx).copied().unwrap_or(TY_UNIT);

    if type_by_id.get(&ty_id).is_some_and(|info| info.is_linear)
        && depth > 0
        && !matches!(op, OpCode::Param)
    {
        return Some(Expr::Var(format!("n{idx}")));
    }

    match op {
        OpCode::Param => Some(Expr::Var(format!("n{idx}"))),
        OpCode::ConstUnit => Some(Expr::LitUnit),
        OpCode::ConstBool => Some(Expr::LitBool(node.a != 0)),
        OpCode::ConstInt => {
            if ty_id == TY_U64 {
                Some(Expr::LitU64(0))
            } else {
                Some(Expr::LitI64(0))
            }
        }
        OpCode::ConstFloat => Some(Expr::LitF64(0)),
        OpCode::ConstSym => Some(Expr::LitStr(String::new())),
        OpCode::TupleNew => {
            let elems = match node.meta_decoded().operand_enc() {
                OperandEnc::ExtSlice => {
                    let raw = arena.ext_slice(node.b, node.c)?;
                    raw.iter()
                        .filter_map(|&id| {
                            lower_node_expr(arena, id, type_by_id, sig_by_id, depth + 1)
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            Some(Expr::Tuple(elems))
        }
        OpCode::Call | OpCode::TailCall => {
            let callee_id = u64::from(node.a);
            sig_by_id.get(&callee_id)?;
            let mut args = Vec::new();
            match node.meta_decoded().operand_enc() {
                OperandEnc::ExtSlice => {
                    let raw = arena.ext_slice(node.b, node.c)?;
                    for &arg_id in raw {
                        args.push(lower_node_expr(
                            arena,
                            arg_id,
                            type_by_id,
                            sig_by_id,
                            depth + 1,
                        )?);
                    }
                }
                OperandEnc::Inline3 => {
                    let none = NodeId::NONE.raw();
                    if node.b != none {
                        args.push(lower_node_expr(
                            arena,
                            node.b,
                            type_by_id,
                            sig_by_id,
                            depth + 1,
                        )?);
                    }
                    if node.c != none {
                        args.push(lower_node_expr(
                            arena,
                            node.c,
                            type_by_id,
                            sig_by_id,
                            depth + 1,
                        )?);
                    }
                }
                OperandEnc::Imm64 | OperandEnc::VecDesc => {}
            }
            Some(Expr::App {
                callee: Box::new(Expr::Var(format!("fn#{callee_id}"))),
                args,
            })
        }
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::INeg => {
            // Preserve operand references for multiplicity tracking while keeping scalar result type.
            let _lhs = lower_node_expr(arena, node.a, type_by_id, sig_by_id, depth + 1);
            if ty_id == TY_U64 {
                Some(Expr::LitU64(0))
            } else {
                Some(Expr::LitI64(0))
            }
        }
        OpCode::FAdd | OpCode::FSub | OpCode::FMul | OpCode::FDiv | OpCode::FRem | OpCode::FNeg => {
            Some(Expr::LitF64(0))
        }
        _ => match ty_id {
            TY_UNIT => Some(Expr::LitUnit),
            TY_BOOL => Some(Expr::LitBool(false)),
            TY_I64 => Some(Expr::LitI64(0)),
            TY_U64 => Some(Expr::LitU64(0)),
            TY_F64 => Some(Expr::LitF64(0)),
            TY_STR => Some(Expr::LitStr(String::new())),
            _ => None,
        },
    }
}

/// Checks `Decimal` scale invariants (`0 <= scale <= MAX_DECIMAL_SCALE`, and `scale <= precision`).
fn check_decimal_type_scale(name: &str) -> Option<Result<(), String>> {
    let rest = name
        .strip_prefix('_')
        .unwrap_or(name)
        .strip_prefix("Decimal")?;
    if rest.is_empty() {
        return None;
    }

    if let Some(inner) = rest
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .or_else(|| rest.strip_prefix('<').and_then(|s| s.strip_suffix('>')))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        return Some(match parts.as_slice() {
            [scale_str] => validate_decimal_scale_str(scale_str, None),
            [prec_str, scale_str] => match prec_str.parse::<u16>() {
                Ok(p) if p > 0 => validate_decimal_scale_str(scale_str, Some(p)),
                Ok(_) => Err(String::from("decimal precision must be >= 1")),
                Err(_) => Err(format!("malformed decimal precision `{prec_str}`")),
            },
            _ => Err(format!(
                "expected 1 or 2 parameters in `{name}`, found {}",
                parts.len()
            )),
        });
    }

    rest.strip_prefix(':')
        .or_else(|| rest.strip_prefix('_'))
        .map(|s| validate_decimal_scale_str(s.trim(), None))
}

fn validate_decimal_scale_str(scale_str: &str, precision: Option<u16>) -> Result<(), String> {
    let scale = scale_str.parse::<u8>().map_err(|_| {
        format!("malformed decimal scale `{scale_str}` (must be 0..={MAX_DECIMAL_SCALE})")
    })?;
    Decimal::zero(scale).map_err(|err| err.to_string())?;
    if let Some(prec) = precision
        && u16::from(scale) > prec
    {
        return Err(format!("decimal scale {scale} exceeds precision {prec}"));
    }
    Ok(())
}

/// Validates a [`crate::module_graph::ModuleGraph`] for acyclic dependencies and
/// missing module references, returning canonical [`Diagnostic`] errors on failure.
#[must_use]
pub fn check_module_graph(graph: &crate::module_graph::ModuleGraph) -> Vec<Diagnostic> {
    match graph.topological_sort() {
        Ok(_) => Vec::new(),
        Err(err) => vec![Diagnostic::error(
            err.diag_code(),
            Span::DUMMY,
            err.to_string(),
        )],
    }
}

#[cfg(test)]
#[path = "driver_p1_tests.rs"]
mod driver_p1_tests;
#[cfg(test)]
#[path = "driver_p2_tests.rs"]
mod driver_p2_tests;
#[cfg(test)]
#[path = "driver_p3_tests.rs"]
mod driver_p3_tests;
