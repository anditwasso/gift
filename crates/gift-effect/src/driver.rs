#![forbid(unsafe_code)]
//! Layer 2 UPQ-SSA effect-checking driver (`gift-effect::driver`).
//! Walks a [`UpqFunctionArena`] against its [`IrFnSig`], discharging `OpCode::EffHandle`
//! in strict sequential order (no retroactive discharge), checking interprocedural
//! `Call`/`TailCall` effect propagation across a [`UpqModule`], checking subeffecting
//! for `OpCode::EffPerform`, and enforcing `ZoneTag::ZoneA` purity and CPS boundaries
//! (`ZoneBridge`, `EffResume`, `EpochBarrier`).

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::module::{BuiltinIntrinsic, IrFnSig, UpqModule};
use gift_ir::span::Span;
use gift_ir::upq::{NodeFlags, NodeId, OpCode, UpqFunctionArena, ZoneTag};

use crate::row_effects::{
    E_EFF_CPS_IN_NONCPS, EffectRow, EffectRowError, ExecutionContext, check_cps_boundary,
    is_cps_effect, subeffect_check,
};

/// Result of running effect and Zone-A purity checks over a UPQ function or module.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EffectCheckReport {
    pub inferred_effects: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

impl EffectCheckReport {
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == DiagSeverity::Error)
    }
}

fn resolve_effect_name(effect_id: u32, effect_names: &[String]) -> String {
    effect_names
        .get(effect_id as usize)
        .cloned()
        .unwrap_or_else(|| format!("effect#{effect_id}"))
}

fn node_span(arena: &UpqFunctionArena, idx: usize) -> Span {
    u32::try_from(idx)
        .ok()
        .and_then(|raw| arena.node_span(NodeId(raw)))
        .map_or(Span::DUMMY, Span::from)
}

fn push_err(
    diags: &mut Vec<Diagnostic>,
    code: DiagCode,
    span: Span,
    msg: String,
    hint: impl Into<String>,
) {
    diags.push(Diagnostic::error(code, span, msg).with_fix_hint(hint));
}

fn check_zone_a_cps_effect(
    in_zone_a: bool,
    eff_name: &str,
    span: Span,
    reported: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
    msg: impl FnOnce(EffectRowError) -> String,
    hint: &str,
) {
    if in_zone_a
        && let Err(err) =
            check_cps_boundary(&EffectRow::closed([eff_name]), ExecutionContext::ZoneA)
    {
        reported.insert(eff_name.to_owned());
        push_err(diags, DiagCode::EZoneBoundary, span, msg(err), hint);
    }
}

/// Checks effect declarations, local handler discharge, `ZoneBridge` legality,
/// and `ZoneTag::ZoneA` purity/non-CPS invariants across all nodes in `arena`.
#[must_use]
pub fn check_upq_function_effects(
    arena: &UpqFunctionArena,
    sig: &IrFnSig,
    effect_names: &[String],
) -> EffectCheckReport {
    check_function_effects_inner(arena, sig, effect_names, None)
}

/// Module-aware effect checker that validates every function in `module`, including
/// interprocedural `Call`/`TailCall` effect propagation against caller `declared_effects`
/// and active `EffHandle` scopes.
#[must_use]
pub fn check_upq_module_effects(module: &UpqModule) -> EffectCheckReport {
    let sig_by_id: BTreeMap<u64, &IrFnSig> =
        module.fn_sigs.iter().map(|s| (s.fn_def_id, s)).collect();
    let (mut all_inferred, mut diagnostics) = (BTreeSet::new(), Vec::new());

    for arena in &module.functions {
        if let Some(&sig) = sig_by_id.get(&arena.fn_def_id) {
            let report =
                check_function_effects_inner(arena, sig, &module.effect_names, Some(&sig_by_id));
            all_inferred.extend(report.inferred_effects);
            diagnostics.extend(report.diagnostics);
        }
    }

    EffectCheckReport {
        inferred_effects: all_inferred.into_iter().collect(),
        diagnostics,
    }
}

fn check_function_effects_inner(
    arena: &UpqFunctionArena,
    sig: &IrFnSig,
    effect_names: &[String],
    sig_by_id: Option<&BTreeMap<u64, &IrFnSig>>,
) -> EffectCheckReport {
    let mut diagnostics = Vec::new();
    let mut unhandled_performed: BTreeMap<String, Span> = BTreeMap::new();
    let (mut active_handlers, mut reported_zone_a_cps) = (BTreeSet::new(), BTreeSet::new());

    let mut declared_row = EffectRow::pure();
    for &eff_idx in &sig.declared_effects {
        declared_row.insert(resolve_effect_name(eff_idx, effect_names));
    }

    for (idx, node) in arena.nodes.iter().enumerate() {
        let span = node_span(arena, idx);
        let node_zone = node.meta_decoded().zone();
        let in_zone_a = sig.zone == ZoneTag::ZoneA || node_zone == ZoneTag::ZoneA;

        if sig.zone == ZoneTag::ZoneA && matches!(node_zone, ZoneTag::ZoneB | ZoneTag::ZoneC) {
            push_err(
                &mut diagnostics,
                DiagCode::EZoneBoundary,
                span,
                format!(
                    "Zone A function `{}` contains disallowed {node_zone:?} node #{idx}",
                    sig.name
                ),
                "move Zone B/C operations out of Zone A or re-zone the function",
            );
        }

        match node.opcode() {
            Some(OpCode::EffHandle) => {
                let eff_name = resolve_effect_name(node.a, effect_names);
                if in_zone_a && is_cps_effect(&eff_name) {
                    reported_zone_a_cps.insert(eff_name.clone());
                    push_err(
                        &mut diagnostics,
                        DiagCode::EZoneBoundary,
                        span,
                        format!(
                            "[{E_EFF_CPS_IN_NONCPS}] CPS/suspending effect handler for `{eff_name}` is forbidden in Zone A function `{}`",
                            sig.name
                        ),
                        "handle CPS effects outside Zone A",
                    );
                }
                // Handler only discharges subsequent `EffPerform`/`Call` nodes (never retroactively).
                active_handlers.insert(eff_name);
            }
            Some(OpCode::EffPerform) => {
                let eff_name = resolve_effect_name(node.a, effect_names);
                if !active_handlers.contains(&eff_name) {
                    unhandled_performed.entry(eff_name.clone()).or_insert(span);
                }
                check_zone_a_cps_effect(
                    in_zone_a,
                    &eff_name,
                    span,
                    &mut reported_zone_a_cps,
                    &mut diagnostics,
                    |err| {
                        format!(
                            "[{E_EFF_CPS_IN_NONCPS}] suspending/CPS effect `{eff_name}` is forbidden in Zone A function `{}`: {err}",
                            sig.name
                        )
                    },
                    "move CPS/suspending effects into a Zone B/C function",
                );
                if (node.flags & NodeFlags::IS_CT_SECRET) != 0 && is_cps_effect(&eff_name) {
                    diagnostics.push(Diagnostic::error(DiagCode::ESecExposeCps, span, format!("secret-tainted CPS effect `{eff_name}` cannot suspend in function `{}`", sig.name)));
                }
            }
            Some(OpCode::Call | OpCode::TailCall) => {
                if let Some(sigs) = sig_by_id
                    && let Some(&callee_sig) = sigs.get(&u64::from(node.a))
                {
                    if matches!(
                        BuiltinIntrinsic::from_name(&callee_sig.name),
                        Some(BuiltinIntrinsic::PrintI64 | BuiltinIntrinsic::WriteStdout)
                    ) && callee_sig.declared_effects.is_empty()
                        && sig.zone == ZoneTag::ZoneA
                        && !declared_row.contains("Io")
                        && !active_handlers.contains("Io")
                    {
                        push_err(
                            &mut diagnostics,
                            DiagCode::EZoneBoundary,
                            span,
                            format!(
                                "Zone A function `{}` cannot invoke I/O builtin `{}` without Zone B or declared `Io` effect",
                                sig.name, callee_sig.name
                            ),
                            "move I/O calls to a Zone B function or declare/handle `Io`",
                        );
                    }
                    for &eff_idx in &callee_sig.declared_effects {
                        let eff_name = resolve_effect_name(eff_idx, effect_names);
                        check_zone_a_cps_effect(
                            in_zone_a,
                            &eff_name,
                            span,
                            &mut reported_zone_a_cps,
                            &mut diagnostics,
                            |err| {
                                format!(
                                    "[{E_EFF_CPS_IN_NONCPS}] Zone A function `{}` calls `{}` which requires CPS effect `{eff_name}`: {err}",
                                    sig.name, callee_sig.name
                                )
                            },
                            "move calls to CPS-effectful functions into Zone B/C",
                        );
                        if !active_handlers.contains(&eff_name) {
                            unhandled_performed.entry(eff_name).or_insert(span);
                        }
                    }
                }
            }
            Some(op @ (OpCode::EffResume | OpCode::EpochBarrier)) if in_zone_a => push_err(
                &mut diagnostics,
                DiagCode::EZoneBoundary,
                span,
                format!(
                    "[{E_EFF_CPS_IN_NONCPS}] CPS opcode `{}` is forbidden in Zone A function `{}`",
                    op.name(),
                    sig.name
                ),
                "move continuation resume / epoch barriers to Zone B/C",
            ),
            Some(OpCode::ZoneBridge) if sig.zone == ZoneTag::ZoneA => push_err(
                &mut diagnostics,
                DiagCode::EZoneBoundary,
                span,
                format!(
                    "`ZoneBridge` is forbidden inside pure Zone A function `{}` (node #{idx})",
                    sig.name
                ),
                "invoke Zone A from Zone B/C rather than bridging outward from Zone A",
            ),
            _ => {}
        }
    }

    if sig.zone == ZoneTag::ZoneA
        && let Err(EffectRowError::CpsInNonCps {
            offending_effects, ..
        }) = check_cps_boundary(&declared_row, ExecutionContext::ZoneA)
    {
        let fn_span = node_span(arena, 0);
        for eff_name in offending_effects {
            if !reported_zone_a_cps.contains(&eff_name) {
                push_err(
                    &mut diagnostics,
                    DiagCode::EZoneBoundary,
                    fn_span,
                    format!(
                        "[{E_EFF_CPS_IN_NONCPS}] Zone A function `{}` cannot declare CPS/suspending effect `{eff_name}`",
                        sig.name
                    ),
                    "remove the CPS effect or move the function to Zone B",
                );
            }
        }
    }

    let residual_row = EffectRow::closed(unhandled_performed.keys().cloned());
    if let Err(err) = subeffect_check(&residual_row, &declared_row) {
        let diag_code = err.diag_code();
        match err {
            EffectRowError::UnhandledEffects { missing } => {
                for eff_name in missing {
                    let span = unhandled_performed
                        .get(&eff_name)
                        .copied()
                        .unwrap_or(Span::DUMMY);
                    push_err(
                        &mut diagnostics,
                        diag_code,
                        span,
                        format!(
                            "undeclared/unhandled effect `{eff_name}` performed in function `{}`",
                            sig.name
                        ),
                        format!(
                            "declare `{eff_name}` on `{}` or discharge it with an `EffHandle`",
                            sig.name
                        ),
                    );
                }
            }
            other => diagnostics.push(Diagnostic::error(diag_code, Span::DUMMY, other.to_string())),
        }
    }

    EffectCheckReport {
        inferred_effects: residual_row.effects.into_iter().collect(),
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use gift_ir::module::{TY_I64, TY_UNIT};
    use gift_ir::span::{DebugSpan, FileId};
    use gift_ir::upq::{MultGrade, NodeMeta, OperandEnc, UnwindTier, UpqNode};

    use super::*;

    fn make_sig_with_id(
        fn_def_id: u64,
        name: &str,
        zone: ZoneTag,
        declared_effects: Vec<u32>,
    ) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: name.to_owned(),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone,
            forbid_cow_clone: zone == ZoneTag::ZoneA,
            declared_effects,
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn make_sig(name: &str, zone: ZoneTag, declared_effects: Vec<u32>) -> IrFnSig {
        make_sig_with_id(1, name, zone, declared_effects)
    }

    fn push_op(
        arena: &mut UpqFunctionArena,
        op: OpCode,
        zone: ZoneTag,
        flags: NodeFlags,
        a: u32,
        b: u32,
        ty: gift_ir::upq::TypeId,
        span: (u32, u32),
    ) -> NodeId {
        let meta = NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        arena.push_node(
            UpqNode::new(op, meta, flags, a, b, 0),
            ty,
            DebugSpan::new(span.0, span.1).expect("span"),
        )
    }

    fn push_const(arena: &mut UpqFunctionArena, val: i64, span: (u32, u32)) -> NodeId {
        arena.push_node(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                val as u64,
                0,
            ),
            TY_I64,
            DebugSpan::new(span.0, span.1).expect("span"),
        )
    }

    #[test]
    fn pure_zone_a_function_passes() {
        let mut arena = UpqFunctionArena::new(1, 1);
        let c1 = push_const(&mut arena, 10, (0, 2));
        let c2 = push_const(&mut arena, 32, (5, 7));
        let sum = push_op(
            &mut arena,
            OpCode::IAdd,
            ZoneTag::ZoneA,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            c1.raw(),
            c2.raw(),
            TY_I64,
            (0, 7),
        );
        push_op(
            &mut arena,
            OpCode::Return,
            ZoneTag::ZoneA,
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
            sum.raw(),
            0,
            TY_UNIT,
            (8, 14),
        );

        let report = check_upq_function_effects(
            &arena,
            &make_sig("pure_add", ZoneTag::ZoneA, Vec::new()),
            &[],
        );
        assert!(
            report.is_ok() && report.inferred_effects.is_empty() && report.diagnostics.is_empty()
        );
    }

    #[test]
    fn unhandled_effect_is_rejected_with_diagnostic() {
        let mut arena = UpqFunctionArena::new(2, 1);
        let eff_names = vec!["Log".to_owned(), "Db".to_owned()];
        push_op(
            &mut arena,
            OpCode::EffPerform,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (10, 20),
        );
        push_op(
            &mut arena,
            OpCode::EffPerform,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            1,
            0,
            TY_UNIT,
            (25, 40),
        );
        push_op(
            &mut arena,
            OpCode::Return,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
            0,
            0,
            TY_UNIT,
            (41, 47),
        );

        let report = check_upq_function_effects(
            &arena,
            &make_sig("service_step", ZoneTag::ZoneB, vec![0]),
            &eff_names,
        );
        assert!(!report.is_ok());
        assert_eq!(
            report.inferred_effects,
            vec!["Db".to_owned(), "Log".to_owned()]
        );
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, DiagCode::EEffLinearMultishot);
        assert_eq!(
            report.diagnostics[0].span,
            Span::new(FileId::DUMMY, 25, 40).expect("valid span")
        );
        assert!(report.diagnostics[0].message.contains("Db"));
    }

    #[test]
    fn zone_a_cps_effect_is_rejected() {
        let mut arena = UpqFunctionArena::new(3, 1);
        let eff_names = vec!["Suspend".to_owned()];
        push_op(
            &mut arena,
            OpCode::EffPerform,
            ZoneTag::ZoneA,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (12, 28),
        );
        push_op(
            &mut arena,
            OpCode::Return,
            ZoneTag::ZoneA,
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
            0,
            0,
            TY_UNIT,
            (29, 35),
        );

        let report = check_upq_function_effects(
            &arena,
            &make_sig("zone_a_bad_cps", ZoneTag::ZoneA, vec![0]),
            &eff_names,
        );
        assert!(!report.is_ok());
        assert_eq!(report.inferred_effects, vec!["Suspend".to_owned()]);
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, DiagCode::EZoneBoundary);
        assert!(report.diagnostics[0].message.contains(E_EFF_CPS_IN_NONCPS));
        assert!(report.diagnostics[0].message.contains("Suspend"));
    }

    /// Updated from the old order-insensitive test: `EffHandle` must be installed *before*
    /// `EffPerform` in straight-line code to discharge that effect.
    #[test]
    fn locally_handled_effect_is_discharged() {
        let mut arena = UpqFunctionArena::new(4, 1);
        let eff_names = vec!["Db".to_owned()];
        push_op(
            &mut arena,
            OpCode::EffHandle,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (0, 10),
        );
        push_op(
            &mut arena,
            OpCode::EffPerform,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (11, 20),
        );

        let report = check_upq_function_effects(
            &arena,
            &make_sig("handled_db", ZoneTag::ZoneB, Vec::new()),
            &eff_names,
        );
        assert!(
            report.is_ok() && report.inferred_effects.is_empty() && report.diagnostics.is_empty()
        );
    }

    #[test]
    fn eff_handle_after_perform_does_not_retroactively_discharge() {
        let mut arena = UpqFunctionArena::new(6, 1);
        let eff_names = vec!["Db".to_owned()];
        push_op(
            &mut arena,
            OpCode::EffPerform,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (0, 10),
        );
        push_op(
            &mut arena,
            OpCode::EffHandle,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (11, 20),
        );

        let report = check_upq_function_effects(
            &arena,
            &make_sig("late_handler", ZoneTag::ZoneB, Vec::new()),
            &eff_names,
        );
        assert!(
            !report.is_ok(),
            "late EffHandle must not retroactively discharge earlier EffPerform"
        );
        assert_eq!(report.inferred_effects, vec!["Db".to_owned()]);
        assert!(report.diagnostics.iter().any(|d| d.message.contains("Db")));
    }

    #[test]
    fn zone_bridge_in_zone_a_is_rejected() {
        let mut arena = UpqFunctionArena::new(5, 1);
        push_op(
            &mut arena,
            OpCode::ZoneBridge,
            ZoneTag::ZoneA,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (4, 18),
        );

        let report = check_upq_function_effects(
            &arena,
            &make_sig("zone_a_bridge", ZoneTag::ZoneA, Vec::new()),
            &[],
        );
        assert!(!report.is_ok());
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, DiagCode::EZoneBoundary);
        assert!(report.diagnostics[0].message.contains("ZoneBridge"));
    }

    #[test]
    fn module_effects_propagates_callee_effects_and_respects_handlers_and_zone_b_builtins() {
        let mut module = UpqModule::new("interproc_eff_mod");
        module.effect_names = vec!["Db".to_owned()];
        module
            .fn_sigs
            .push(make_sig_with_id(1, "db_write", ZoneTag::ZoneB, vec![0]));
        module.fn_sigs.push(make_sig_with_id(
            2,
            "bad_caller",
            ZoneTag::ZoneB,
            Vec::new(),
        ));
        module.fn_sigs.push(make_sig_with_id(
            3,
            "handled_caller",
            ZoneTag::ZoneB,
            Vec::new(),
        ));
        module
            .fn_sigs
            .push(make_sig_with_id(4, "print_i64", ZoneTag::ZoneB, Vec::new()));
        module.fn_sigs.push(make_sig_with_id(
            5,
            "zone_b_printer",
            ZoneTag::ZoneB,
            Vec::new(),
        ));

        let mut a1 = UpqFunctionArena::new(1, 1);
        push_op(
            &mut a1,
            OpCode::EffPerform,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (0, 5),
        );
        module.functions.push(a1);

        let mut a2 = UpqFunctionArena::new(2, 1);
        push_op(
            &mut a2,
            OpCode::Call,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            1,
            NodeId::NONE.raw(),
            TY_I64,
            (10, 20),
        );
        module.functions.push(a2);

        let mut a3 = UpqFunctionArena::new(3, 1);
        push_op(
            &mut a3,
            OpCode::EffHandle,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            0,
            0,
            TY_UNIT,
            (0, 5),
        );
        push_op(
            &mut a3,
            OpCode::Call,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            1,
            NodeId::NONE.raw(),
            TY_I64,
            (6, 15),
        );
        module.functions.push(a3);

        let mut a5 = UpqFunctionArena::new(5, 1);
        push_op(
            &mut a5,
            OpCode::Call,
            ZoneTag::ZoneB,
            NodeFlags::EMPTY,
            4,
            NodeId::NONE.raw(),
            TY_UNIT,
            (0, 8),
        );
        module.functions.push(a5);

        let report = check_upq_module_effects(&module);
        assert!(!report.is_ok());
        assert_eq!(
            report.diagnostics.len(),
            1,
            "only bad_caller should fail, got {:?}",
            report.diagnostics
        );
        assert!(report.diagnostics[0].message.contains("bad_caller"));
        assert!(report.diagnostics[0].message.contains("Db"));
    }
}
