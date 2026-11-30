#![forbid(unsafe_code)]

//! Module-level GPQ-SSA type-checking driver (`gift-typeck::driver`).
//!
//! Validates [`UpqModule`] type tables (`IrTypeInfo`), function signatures
//! (`IrFnSig`), and SSA function arenas (`UpqFunctionArena`), emitting
//! canonical [`Diagnostic`] entries on type, visibility, `Decimal` scale,
//! call-arity, or structural IR invariant violations.

use std::collections::BTreeMap;

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::module::{BuiltinIntrinsic, IrFnSig, IrTypeInfo, UpqModule};
use gift_ir::span::{DebugSpan, FileId, Span};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena};

use crate::decimal_unit::{Decimal, MAX_DECIMAL_SCALE};
use crate::visibility::{IdentCase, Visibility, classify_ident_case};

/// Aggregate outcome of running [`check_upq_module`] over a [`UpqModule`].
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct TypeckReport {
    /// Number of [`UpqFunctionArena`] bodies checked.
    pub checked_functions: usize,
    /// Number of [`IrTypeInfo`] descriptors checked.
    pub checked_types: usize,
    /// Structured diagnostics emitted during validation.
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

/// Validates every [`IrTypeInfo`], [`IrFnSig`], and [`UpqFunctionArena`] in `module`.
///
/// Checks:
/// - Type ID uniqueness, `UpperIdent` naming/visibility conventions, alignment/layout,
///   linear-ZST & `Secret<T>` capability consistency, and `Decimal` scale invariants (`0..=18`).
/// - Function name and `fn_def_id` uniqueness, `LowerIdent` naming conventions, signature
///   visibility leak checks (`E-VIS-LEAK`), parameter count consistency, declared effect indices,
///   and entry-point resolution.
/// - Structural [`UpqFunctionArena::validate`] invariants, arena-to-signature linkage, and
///   direct `Call`/`TailCall` argument arity against `module.fn_sigs`.
#[must_use]
pub fn check_upq_module(module: &UpqModule) -> TypeckReport {
    let mut diagnostics = Vec::new();
    let mut type_by_id: BTreeMap<TypeId, &IrTypeInfo> = BTreeMap::new();

    // 1. Validate every IrTypeInfo entry.
    for ty in &module.types {
        validate_type_info(ty, &mut type_by_id, &mut diagnostics);
    }

    // 2. Validate every IrFnSig entry.
    let mut fn_by_name: BTreeMap<&str, u64> = BTreeMap::new();
    let mut sig_by_id: BTreeMap<u64, &IrFnSig> = BTreeMap::new();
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

    // Verify optional module entry point resolves to a known signature.
    if let Some(entry_id) = module.entry_fn_id
        && !sig_by_id.contains_key(&entry_id)
    {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!("module `{}` entry_fn_id {entry_id} has no matching IrFnSig", module.name),
        ));
    }

    // 3. Validate every UpqFunctionArena body and its call sites.
    for arena in &module.functions {
        validate_function_arena(arena, &sig_by_id, &mut diagnostics);
    }

    TypeckReport {
        checked_functions: module.functions.len(),
        checked_types: module.types.len(),
        diagnostics,
    }
}

/// Validates a single [`IrTypeInfo`] descriptor and inserts it into `type_by_id`.
fn validate_type_info<'a>(
    ty: &'a IrTypeInfo,
    type_by_id: &mut BTreeMap<TypeId, &'a IrTypeInfo>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if ty.id.is_none() {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!("type `{}` uses sentinel TypeId::NONE", ty.name),
        ));
    } else if let Some(prev) = type_by_id.insert(ty.id, ty) {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!(
                "duplicate TypeId({}) for type `{}` (already bound to `{}`)",
                ty.id.raw(),
                ty.name,
                prev.name
            ),
        ));
    }

    if ty.name.is_empty() {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!("TypeId({}) has an empty type name", ty.id.raw()),
        ));
    } else if ty.name.starts_with("__") {
        diagnostics.push(Diagnostic::error(
            DiagCode::ELexDoubleUnderscore,
            Span::DUMMY,
            format!("type name `{}` uses reserved `__` prefix", ty.name),
        ));
    } else if classify_ident_case(&ty.name) != IdentCase::UpperIdent {
        diagnostics.push(Diagnostic::error(
            DiagCode::EResModValCollision,
            Span::DUMMY,
            format!(
                "type `{}` violates TypeNs UpperIdent naming convention",
                ty.name
            ),
        ));
    }

    if !ty.align_bytes.is_power_of_two() {
        diagnostics.push(Diagnostic::error(
            DiagCode::ELayInfSize,
            Span::DUMMY,
            format!(
                "type `{}` has non-power-of-two alignment ({})",
                ty.name, ty.align_bytes
            ),
        ));
    }

    if ty.is_linear && ty.size_bytes == 0 {
        diagnostics.push(Diagnostic::error(
            DiagCode::EAbiLinearZstForbidden,
            Span::DUMMY,
            format!(
                "linear type `{}` has size_bytes == 0 (zero-sized linear type forbidden)",
                ty.name
            ),
        ));
    }

    if ty.is_linear && ty.is_copy {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!("type `{}` cannot be both linear and Copy", ty.name),
        ));
    }

    if ty.is_secret && ty.is_copy {
        diagnostics.push(Diagnostic::error(
            DiagCode::ESecForbiddenImpl,
            Span::DUMMY,
            format!("Secret type `{}` cannot satisfy Copy", ty.name),
        ));
    }

    if let Some(Err(reason)) = check_decimal_type_scale(&ty.name) {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!("invalid Decimal type `{}`: {reason}", ty.name),
        ));
    }
}

/// Validates a single [`IrFnSig`] descriptor against uniqueness, visibility, type, and effect rules.
fn validate_fn_sig<'a>(
    sig: &'a IrFnSig,
    module: &UpqModule,
    type_by_id: &BTreeMap<TypeId, &IrTypeInfo>,
    fn_by_name: &mut BTreeMap<&'a str, u64>,
    sig_by_id: &mut BTreeMap<u64, &'a IrFnSig>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some(&prev_id) = fn_by_name.get(sig.name.as_str()) {
        diagnostics.push(Diagnostic::error(
            DiagCode::EVisExportCollision,
            Span::DUMMY,
            format!(
                "duplicate function name `{}` (fn_def_id {} collides with {})",
                sig.name, sig.fn_def_id, prev_id
            ),
        ));
    } else {
        fn_by_name.insert(sig.name.as_str(), sig.fn_def_id);
    }

    if let Some(prev) = sig_by_id.insert(sig.fn_def_id, sig) {
        diagnostics.push(Diagnostic::error(
            DiagCode::EVisExportCollision,
            Span::DUMMY,
            format!(
                "duplicate fn_def_id {} for function `{}` (already bound to `{}`)",
                sig.fn_def_id, sig.name, prev.name
            ),
        ));
    }

    let is_intrinsic = BuiltinIntrinsic::from_name(&sig.name).is_some();
    if !is_intrinsic {
        if sig.name.is_empty() {
            diagnostics.push(Diagnostic::error(
                DiagCode::ETypAmbiguous,
                Span::DUMMY,
                format!("function fn_def_id={} has an empty name", sig.fn_def_id),
            ));
        } else if sig.name.starts_with("__") {
            diagnostics.push(Diagnostic::error(
                DiagCode::ELexDoubleUnderscore,
                Span::DUMMY,
                format!("function `{}` uses reserved `__` prefix", sig.name),
            ));
        } else if classify_ident_case(&sig.name) != IdentCase::LowerIdent {
            diagnostics.push(Diagnostic::error(
                DiagCode::EResModValCollision,
                Span::DUMMY,
                format!(
                    "function `{}` violates ValueNs LowerIdent naming convention",
                    sig.name
                ),
            ));
        }
    }

    if sig.param_count as usize != sig.param_types.len() {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!(
                "function `{}` declares param_count={} but lists {} param_types",
                sig.name,
                sig.param_count,
                sig.param_types.len()
            ),
        ));
    }

    let fn_vis = Visibility::from_ident(&sig.name);
    let check_types_present = !module.types.is_empty();
    let sig_types = sig
        .param_types
        .iter()
        .copied()
        .chain(std::iter::once(sig.ret_type));

    for ty_id in sig_types {
        if ty_id.is_none() {
            diagnostics.push(Diagnostic::error(
                DiagCode::ETypAmbiguous,
                Span::DUMMY,
                format!(
                    "function `{}` references unresolved TypeId::NONE in signature",
                    sig.name
                ),
            ));
            continue;
        }
        if let Some(ty_info) = type_by_id.get(&ty_id) {
            if !is_intrinsic {
                let ty_vis = Visibility::from_ident(&ty_info.name);
                if let Err(vis_err) =
                    fn_vis.check_signature_leak(&sig.name, &[(&ty_info.name, ty_vis)])
                {
                    diagnostics.push(Diagnostic::error(
                        vis_err.diag_code(),
                        Span::DUMMY,
                        vis_err.to_string(),
                    ));
                }
            }
        } else if check_types_present {
            diagnostics.push(Diagnostic::error(
                DiagCode::ETypAmbiguous,
                Span::DUMMY,
                format!(
                    "function `{}` references unknown TypeId({})",
                    sig.name,
                    ty_id.raw()
                ),
            ));
        }
    }

    for &eff_idx in &sig.declared_effects {
        if (eff_idx as usize) >= module.effect_names.len() {
            diagnostics.push(Diagnostic::error(
                DiagCode::EPkgEffectMismatch,
                Span::DUMMY,
                format!(
                    "function `{}` references out-of-bounds effect index {} (effect_names len = {})",
                    sig.name,
                    eff_idx,
                    module.effect_names.len()
                ),
            ));
        }
    }
}

/// Validates structural arena invariants and call-site arity against `sig_by_id`.
fn validate_function_arena(
    arena: &UpqFunctionArena,
    sig_by_id: &BTreeMap<u64, &IrFnSig>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !arena.validate() {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!(
                "UPQ function arena (fn_def_id={}) failed structural validation",
                arena.fn_def_id
            ),
        ));
    }

    if !sig_by_id.contains_key(&arena.fn_def_id) {
        diagnostics.push(Diagnostic::error(
            DiagCode::ETypAmbiguous,
            Span::DUMMY,
            format!(
                "UPQ function arena (fn_def_id={}) has no matching IrFnSig",
                arena.fn_def_id
            ),
        ));
    }

    for (idx, node) in arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else {
            continue;
        };
        if !matches!(op, OpCode::Call | OpCode::TailCall) {
            continue;
        }

        let debug_span = u32::try_from(idx)
            .ok()
            .and_then(|raw| arena.node_span(NodeId(raw)))
            .unwrap_or(DebugSpan::DUMMY);
        let span = Span::from_debug_span(FileId::DUMMY, debug_span);

        match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => {
                // Spec §4 (`04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`):
                // `ExtSlice`: `a = ext_operands offset`, `b = len (arg count)`, `c = DefId`.
                let callee_id = u64::from(node.a);
                let ext_offset = node.b;
                let arg_count = node.c;

                if arena.ext_slice(ext_offset, arg_count).is_none() {
                    diagnostics.push(Diagnostic::error(
                        DiagCode::ETypAmbiguous,
                        span,
                        format!(
                            "call in fn_def_id={} has out-of-bounds ExtSlice(offset={ext_offset}, len={arg_count})",
                            arena.fn_def_id
                        ),
                    ));
                    continue;
                }

                if let Some(callee_sig) = sig_by_id.get(&callee_id)
                    && arg_count != callee_sig.param_count
                {
                    diagnostics.push(Diagnostic::error(
                        DiagCode::ETypAmbiguous,
                        span,
                        format!(
                            "call to `{}` (fn_def_id={callee_id}) expects {} argument(s), got {arg_count}",
                            callee_sig.name, callee_sig.param_count
                        ),
                    ));
                }
            }
            OperandEnc::Inline3 => {
                let callee_id = u64::from(node.a);
                let Some(callee_sig) = sig_by_id.get(&callee_id) else {
                    continue;
                };
                if callee_sig.param_count > 2 {
                    diagnostics.push(Diagnostic::error(
                        DiagCode::ETypAmbiguous,
                        span,
                        format!(
                            "inline call to `{}` (fn_def_id={callee_id}) expects {} argument(s), but Inline3 carries at most 2",
                            callee_sig.name, callee_sig.param_count
                        ),
                    ));
                } else {
                    let none_raw = NodeId::NONE.raw();
                    let inferred_arity = if node.b == none_raw && node.c == none_raw {
                        Some(0u32)
                    } else if node.b != none_raw && node.c == none_raw {
                        Some(1u32)
                    } else {
                        None
                    };
                    if let Some(got) = inferred_arity
                        && got != callee_sig.param_count
                    {
                        diagnostics.push(Diagnostic::error(
                            DiagCode::ETypAmbiguous,
                            span,
                            format!(
                                "call to `{}` (fn_def_id={callee_id}) expects {} argument(s), got {got}",
                                callee_sig.name, callee_sig.param_count
                            ),
                        ));
                    }
                }
            }
            OperandEnc::Imm64 | OperandEnc::VecDesc => {}
        }
    }
}

/// Checks `Decimal` scale invariants (`0 <= scale <= MAX_DECIMAL_SCALE`, and `scale <= precision`
/// when both precision and scale are specified) for parameterized `Decimal` type names.
///
/// Supported forms:
/// - `Decimal` (unparameterized default -> `None`)
/// - `Decimal(scale)` / `Decimal<scale>`
/// - `Decimal(precision, scale)` / `Decimal<precision, scale>`
/// - `Decimal_scale` / `Decimal:scale`
fn check_decimal_type_scale(name: &str) -> Option<Result<(), String>> {
    let core = name.strip_prefix('_').unwrap_or(name);
    let rest = core.strip_prefix("Decimal")?;
    if rest.is_empty() {
        return None;
    }

    if let Some(inner) = rest
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .or_else(|| rest.strip_prefix('<').and_then(|s| s.strip_suffix('>')))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        return match parts.as_slice() {
            [scale_str] => Some(validate_decimal_scale_str(scale_str, None)),
            [prec_str, scale_str] => {
                let precision = match prec_str.parse::<u16>() {
                    Ok(p) if p > 0 => p,
                    Ok(_) => return Some(Err(String::from("decimal precision must be >= 1"))),
                    Err(_) => {
                        return Some(Err(format!(
                            "malformed decimal precision `{prec_str}`"
                        )));
                    }
                };
                Some(validate_decimal_scale_str(scale_str, Some(precision)))
            }
            _ => Some(Err(format!(
                "expected 1 or 2 parameters in `{name}`, found {}",
                parts.len()
            ))),
        };
    }

    if let Some(scale_str) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('_')) {
        return Some(validate_decimal_scale_str(scale_str.trim(), None));
    }

    None
}

fn validate_decimal_scale_str(scale_str: &str, precision: Option<u16>) -> Result<(), String> {
    let scale = scale_str
        .parse::<u8>()
        .map_err(|_| format!("malformed decimal scale `{scale_str}` (must be 0..={MAX_DECIMAL_SCALE})"))?;
    if let Err(err) = Decimal::zero(scale) {
        return Err(err.to_string());
    }
    if let Some(prec) = precision
        && u16::from(scale) > prec
    {
        return Err(format!(
            "decimal scale {scale} exceeds precision {prec}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT};
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

    fn make_add_sig(fn_def_id: u64, name: &str) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count: 2,
            param_types: vec![TY_I64, TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn make_const_return_arena(fn_def_id: u64, value: u64) -> UpqFunctionArena {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);
        let c0 = builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                value,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                c0.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.finish(fn_def_id, 1)
    }

    fn make_caller_arena(caller_id: u64, callee_id: u32, arg_count: usize) -> UpqFunctionArena {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);

        let mut arg_ids = Vec::with_capacity(arg_count);
        for i in 0..arg_count {
            let arg = builder.emit(
                UpqNode::with_imm64(
                    OpCode::ConstInt,
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                    i as u64 + 1,
                    0,
                ),
                TY_I64,
                DebugSpan::DUMMY,
            );
            arg_ids.push(arg.raw());
        }

        let (ext_off, ext_len) = builder.push_ext_operands(&arg_ids);
        let call_node = builder.emit(
            UpqNode::new(
                OpCode::Call,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::ExtSlice,
                ),
                NodeFlags::EMPTY,
                callee_id,
                ext_off,
                ext_len,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );

        builder.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                call_node.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        builder.finish(caller_id, 1)
    }

    #[test]
    fn valid_upq_module_passes_cleanly() {
        let mut module = UpqModule::new("ledger_demo");
        module.intern_default_types();
        module.types.push(IrTypeInfo {
            id: TypeId(6),
            name: String::from("Decimal(18, 2)"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 0,
            size_bytes: 16,
            align_bytes: 16,
        });

        module.fn_sigs.push(make_add_sig(1, "add"));
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });

        module.functions.push(make_const_return_arena(1, 3));
        module.functions.push(make_caller_arena(2, 1, 2));
        module.entry_fn_id = Some(2);

        let report = check_upq_module(&module);
        assert!(report.is_ok(), "unexpected diagnostics: {:?}", report.diagnostics);
        assert!(report.diagnostics.is_empty());
        assert_eq!(report.checked_types, 7);
        assert_eq!(report.checked_functions, 2);
    }

    #[test]
    fn duplicate_function_name_emits_diagnostic() {
        let mut module = UpqModule::new("dup_fn_mod");
        module.intern_default_types();

        module.fn_sigs.push(make_add_sig(1, "compute"));
        module.fn_sigs.push(make_add_sig(2, "compute"));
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

        module.fn_sigs.push(make_add_sig(1, "add"));
        module.fn_sigs.push(IrFnSig {
            fn_def_id: 2,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });

        module.functions.push(make_const_return_arena(1, 0));
        // `add` expects 2 arguments, but caller passes only 1.
        module.functions.push(make_caller_arena(2, 1, 1));
        module.entry_fn_id = Some(2);

        let report = check_upq_module(&module);
        assert!(!report.is_ok());
        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == DiagCode::ETypAmbiguous
                    && d.message.contains("expects 2 argument(s), got 1")
            }),
            "expected arity mismatch diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn decimal_scale_visibility_leak_and_invalid_arena_emit_diagnostics() {
        let mut module = UpqModule::new("invariants_mod");
        module.intern_default_types();

        // Invalid Decimal scale (> 18).
        module.types.push(IrTypeInfo {
            id: TypeId(6),
            name: String::from("Decimal(18, 19)"),
            is_copy: true,
            is_linear: false,
            is_secret: false,
            field_count: 0,
            size_bytes: 16,
            align_bytes: 16,
        });
        // File-private type leaked in package-internal function signature.
        module.types.push(IrTypeInfo {
            id: TypeId(7),
            name: String::from("_SecretState"),
            is_copy: false,
            is_linear: false,
            is_secret: false,
            field_count: 1,
            size_bytes: 8,
            align_bytes: 8,
        });

        module.fn_sigs.push(IrFnSig {
            fn_def_id: 1,
            name: String::from("expose"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TypeId(7),
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });

        // Break structural alignment between `nodes` and `types` so `arena.validate()` fails.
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
}
