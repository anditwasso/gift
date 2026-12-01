#![forbid(unsafe_code)]

//! Module-level GPQ-SSA type-checking driver (`gift-typeck::driver`).
//!
//! Validates [`UpqModule`] type tables (`IrTypeInfo`), function signatures
//! (`IrFnSig`), and SSA function arenas (`UpqFunctionArena`).

use std::collections::BTreeMap;

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::module::{
    BuiltinIntrinsic, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_U64, TY_UNIT, UpqModule,
};
use gift_ir::span::{DebugSpan, FileId, Span};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode};

use crate::decimal_unit::{Decimal, MAX_DECIMAL_SCALE};
use crate::visibility::{IdentCase, Visibility, classify_ident_case};

/// Aggregate outcome of running [`check_upq_module`] over a [`UpqModule`].
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct TypeckReport {
    pub checked_functions: usize,
    pub checked_types: usize,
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

/// Validates every [`IrTypeInfo`], [`IrFnSig`], and [`UpqFunctionArena`] in `module`.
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

    for arena in &module.functions {
        validate_function_arena(arena, &sig_by_id, &mut diagnostics);
    }

    TypeckReport {
        checked_functions: module.functions.len(),
        checked_types: module.types.len(),
        diagnostics,
    }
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

fn check_call_args(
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
            Some(actual_ty) if actual_ty != expected_ty => typ_err(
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
    arena: &UpqFunctionArena,
    idx: usize,
    node: &UpqNode,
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
            check_call_args(arena, callee_sig, callee_id, args, span, diags);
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
            check_call_args(arena, callee_sig, callee_id, inline_args, span, diags);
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
    span: Span,
    diags: &mut Vec<Diagnostic>,
) {
    let is_float = matches!(kind, ArithKind::FloatBin | ArithKind::FloatUn);
    let label = if is_float { "float" } else { "integer" };
    let valid_ty = |t: TypeId| {
        if is_float {
            t == TY_F64
        } else {
            is_int_type(t)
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
    sig_by_id: &BTreeMap<u64, &IrFnSig>,
    diags: &mut Vec<Diagnostic>,
) {
    if !arena.validate() {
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

        match op {
            OpCode::Call | OpCode::TailCall => {
                validate_call_node(arena, idx, node, sig_by_id, span, diags)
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
                            Some(got) if got != sig.ret_type => {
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
            _ => {
                if let Some(kind) = classify_arith(op) {
                    check_arith_op(arena, idx, node, op, kind, span, diags);
                }
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, TY_BOOL, TY_F64, TY_I64, TY_UNIT};
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

    fn make_sig(fn_def_id: u64, name: &str, param_types: Vec<TypeId>, ret_type: TypeId) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count: param_types.len() as u32,
            param_types,
            ret_type,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn make_type(
        id: u32,
        name: &str,
        is_copy: bool,
        field_count: u32,
        size_bytes: u32,
    ) -> IrTypeInfo {
        IrTypeInfo {
            id: TypeId(id),
            name: String::from(name),
            is_copy,
            is_linear: false,
            is_secret: false,
            field_count,
            size_bytes,
            align_bytes: size_bytes,
        }
    }

    fn emit_const(b: &mut CfgBuilder, val: u64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val,
            0,
        );
        b.emit(node, TY_I64, DebugSpan::DUMMY)
    }

    fn emit_const_bool(b: &mut CfgBuilder, val: bool) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        b.emit(
            UpqNode::new(
                OpCode::ConstBool,
                meta,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                u32::from(val),
                0,
                0,
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        )
    }

    fn emit_const_f64(b: &mut CfgBuilder, val: f64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstFloat,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val.to_bits(),
            0,
        );
        b.emit(node, TY_F64, DebugSpan::DUMMY)
    }

    fn emit_ret(b: &mut CfgBuilder, val: NodeId) {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        b.emit(
            UpqNode::new(OpCode::Return, meta, flags, val.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
    }

    fn make_const_return_arena(fn_def_id: u64, value: u64) -> UpqFunctionArena {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let c0 = emit_const(&mut b, value);
        emit_ret(&mut b, c0);
        b.finish(fn_def_id, 1)
    }

    fn make_caller_arena(caller_id: u64, callee_id: u32, arg_count: usize) -> UpqFunctionArena {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let arg_ids: Vec<u32> = (0..arg_count)
            .map(|i| emit_const(&mut b, i as u64 + 1).raw())
            .collect();
        let (ext_off, ext_len) = b.push_ext_operands(&arg_ids);
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        );
        let call = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta,
                NodeFlags::EMPTY,
                callee_id,
                ext_off,
                ext_len,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_ret(&mut b, call);
        b.finish(caller_id, 1)
    }

    #[test]
    fn valid_upq_module_passes_cleanly() {
        let mut module = UpqModule::new("ledger_demo");
        module.intern_default_types();
        module
            .types
            .push(make_type(6, "Decimal(18, 2)", true, 0, 16));
        module
            .fn_sigs
            .push(make_sig(1, "add", vec![TY_I64, TY_I64], TY_I64));
        module.fn_sigs.push(make_sig(2, "main", Vec::new(), TY_I64));
        module.functions.push(make_const_return_arena(1, 3));
        module.functions.push(make_caller_arena(2, 1, 2));
        module.entry_fn_id = Some(2);

        let report = check_upq_module(&module);
        assert!(
            report.is_ok(),
            "unexpected diagnostics: {:?}",
            report.diagnostics
        );
        assert!(report.diagnostics.is_empty());
        assert_eq!(report.checked_types, 7);
        assert_eq!(report.checked_functions, 2);
    }

    #[test]
    fn duplicate_function_name_emits_diagnostic() {
        let mut module = UpqModule::new("dup_fn_mod");
        module.intern_default_types();
        module
            .fn_sigs
            .push(make_sig(1, "compute", vec![TY_I64, TY_I64], TY_I64));
        module
            .fn_sigs
            .push(make_sig(2, "compute", vec![TY_I64, TY_I64], TY_I64));
        module.functions.push(make_const_return_arena(1, 10));
        module.functions.push(make_const_return_arena(2, 20));

        let report = check_upq_module(&module);
        assert!(!report.is_ok());
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EVisExportCollision
                    && d.message.contains("duplicate function name `compute`")),
            "expected duplicate function diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn bad_call_arity_emits_diagnostic() {
        let mut module = UpqModule::new("bad_arity_mod");
        module.intern_default_types();
        module
            .fn_sigs
            .push(make_sig(1, "add", vec![TY_I64, TY_I64], TY_I64));
        module.fn_sigs.push(make_sig(2, "main", Vec::new(), TY_I64));
        module.functions.push(make_const_return_arena(1, 0));
        module.functions.push(make_caller_arena(2, 1, 1));
        module.entry_fn_id = Some(2);

        let report = check_upq_module(&module);
        assert!(!report.is_ok());
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::ETypAmbiguous
                    && d.message.contains("expects 2 argument(s), got 1")),
            "expected arity mismatch diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn decimal_scale_visibility_leak_and_invalid_arena_emit_diagnostics() {
        let mut module = UpqModule::new("invariants_mod");
        module.intern_default_types();
        module
            .types
            .push(make_type(6, "Decimal(18, 19)", true, 0, 16));
        module.types.push(make_type(7, "_SecretState", false, 1, 8));
        module
            .fn_sigs
            .push(make_sig(1, "expose", Vec::new(), TypeId(7)));

        let mut bad_arena = make_const_return_arena(1, 7);
        bad_arena.types.pop();
        module.functions.push(bad_arena);

        let report = check_upq_module(&module);
        assert!(!report.is_ok());
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("Decimal(18, 19)")),
            "expected Decimal scale diagnostic, got {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EVisLeak),
            "expected E-VIS-LEAK diagnostic, got {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("failed structural validation")),
            "expected arena validation diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn body_typeck_rejects_call_arg_result_unknown_callee_and_inline3_bypass() {
        let mut module = UpqModule::new("body_call_typeck");
        module.intern_default_types();
        module
            .fn_sigs
            .push(make_sig(1, "takes_bool", vec![TY_BOOL], TY_I64));
        module
            .fn_sigs
            .push(make_sig(2, "zero_arg", Vec::new(), TY_I64));
        module.fn_sigs.push(make_sig(3, "main", Vec::new(), TY_I64));
        module.functions.push(make_const_return_arena(1, 1));
        module.functions.push(make_const_return_arena(2, 2));

        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let i_val = emit_const(&mut b, 42);
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let _bad_call = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta,
                NodeFlags::EMPTY,
                1,
                i_val.raw(),
                NodeId::NONE.raw(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let _bypass = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta,
                NodeFlags::EMPTY,
                2,
                i_val.raw(),
                i_val.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _unk = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta,
                NodeFlags::EMPTY,
                999,
                NodeId::NONE.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        emit_ret(&mut b, i_val);
        module.functions.push(b.finish(3, 1));

        let report = check_upq_module(&module);
        assert!(!report.is_ok());
        assert!(
            report.diagnostics.iter().any(|d| d
                .message
                .contains("argument 0 expects TypeId(1), got TypeId(2)")),
            "got {:?}",
            report.diagnostics
        );
        assert!(
            report.diagnostics.iter().any(|d| d
                .message
                .contains("returns TypeId(2), but call node has TypeId(1)")),
            "got {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("expects 0 argument(s), got 2")),
            "got {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("unknown callee fn_def_id=999")),
            "got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn body_typeck_rejects_bad_return_branch_and_arith_operands() {
        let mut module = UpqModule::new("body_ops_typeck");
        module.intern_default_types();
        module
            .fn_sigs
            .push(make_sig(1, "bad_ops", Vec::new(), TY_I64));

        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let then_b = b.new_block();
        let else_b = b.new_block();
        b.switch_to_block(entry);
        let i_val = emit_const(&mut b, 10);
        let f_val = emit_const_f64(&mut b, 2.5);
        let b_val = emit_const_bool(&mut b, true);
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let _bad_iadd = b.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta,
                NodeFlags::EMPTY,
                i_val.raw(),
                f_val.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _bad_fadd = b.emit(
            UpqNode::new(
                OpCode::FAdd,
                meta,
                NodeFlags::EMPTY,
                i_val.raw(),
                f_val.raw(),
                0,
            ),
            TY_F64,
            DebugSpan::DUMMY,
        );
        let term_meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        b.emit(
            UpqNode::new(
                OpCode::Branch,
                term_meta,
                term_flags,
                i_val.raw(),
                then_b.raw(),
                else_b.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.add_edge(entry, then_b);
        b.add_edge(entry, else_b);
        b.switch_to_block(then_b);
        emit_ret(&mut b, b_val);
        b.switch_to_block(else_b);
        emit_ret(&mut b, i_val);
        module.functions.push(b.finish(1, 1));

        let report = check_upq_module(&module);
        assert!(!report.is_ok());
        assert!(
            report.diagnostics.iter().any(|d| d
                .message
                .contains("integer op `IAdd` requires matching integer operands")),
            "got {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("float op `FAdd` requires F64 operands")),
            "got {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.message.contains("branch condition")
                    && d.message.contains("must be Bool")),
            "got {:?}",
            report.diagnostics
        );
        assert!(
            report.diagnostics.iter().any(|d| d
                .message
                .contains("return in `bad_ops` expects TypeId(2), got TypeId(1)")),
            "got {:?}",
            report.diagnostics
        );
    }
}
