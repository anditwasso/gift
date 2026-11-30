//! Layer 2 UPQ-SSA effect-checking driver (`gift-effect::driver`).
//! Walks a [`UpqFunctionArena`] against its [`IrFnSig`], discharging `OpCode::EffHandle`,
//! checking subeffecting for `OpCode::EffPerform`, and enforcing `ZoneTag::ZoneA` purity
//! and CPS boundaries (`ZoneBridge`, `EffResume`, `EpochBarrier`).

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::module::IrFnSig;
use gift_ir::span::Span;
use gift_ir::upq::{NodeFlags, NodeId, OpCode, UpqFunctionArena, ZoneTag};

use crate::row_effects::{
    E_EFF_CPS_IN_NONCPS, EffectHandler, EffectRow, EffectRowError, ExecutionContext,
    check_cps_boundary, discharge_handler, is_cps_effect, subeffect_check,
};

/// Result of running effect and Zone-A purity checks over a single UPQ function.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EffectCheckReport {
    pub inferred_effects: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

impl EffectCheckReport {
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self.diagnostics.iter().any(|d| d.severity == DiagSeverity::Error)
    }
}

fn resolve_effect_name(effect_id: u32, effect_names: &[String]) -> String {
    effect_names.get(effect_id as usize).cloned().unwrap_or_else(|| format!("effect#{effect_id}"))
}

fn node_span(arena: &UpqFunctionArena, idx: usize) -> Span {
    u32::try_from(idx).ok().and_then(|raw| arena.node_span(NodeId(raw))).map_or(Span::DUMMY, Span::from)
}

fn push_err(diags: &mut Vec<Diagnostic>, code: DiagCode, span: Span, msg: String, hint: impl Into<String>) {
    diags.push(Diagnostic::error(code, span, msg).with_fix_hint(hint));
}

/// Checks effect declarations, local handler discharge, `ZoneBridge` legality,
/// and `ZoneTag::ZoneA` purity/non-CPS invariants across all nodes in `arena`.
#[must_use]
pub fn check_upq_function_effects(
    arena: &UpqFunctionArena,
    sig: &IrFnSig,
    effect_names: &[String],
) -> EffectCheckReport {
    let mut diagnostics = Vec::new();
    let mut performed_effects: BTreeMap<String, Span> = BTreeMap::new();
    let mut handled_effects: BTreeSet<String> = BTreeSet::new();
    let mut reported_zone_a_cps: BTreeSet<String> = BTreeSet::new();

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
                &mut diagnostics, DiagCode::EZoneBoundary, span,
                format!("Zone A function `{}` contains disallowed {node_zone:?} node #{idx}", sig.name),
                "move Zone B/C operations out of Zone A or re-zone the function",
            );
        }

        match node.opcode() {
            Some(OpCode::EffPerform) => {
                let eff_name = resolve_effect_name(node.a, effect_names);
                performed_effects.entry(eff_name.clone()).or_insert(span);

                if in_zone_a
                    && let Err(err) = check_cps_boundary(&EffectRow::closed([eff_name.as_str()]), ExecutionContext::ZoneA)
                {
                    reported_zone_a_cps.insert(eff_name.clone());
                    push_err(
                        &mut diagnostics, DiagCode::EZoneBoundary, span,
                        format!("[{E_EFF_CPS_IN_NONCPS}] suspending/CPS effect `{eff_name}` is forbidden in Zone A function `{}`: {err}", sig.name),
                        "move CPS/suspending effects into a Zone B/C function",
                    );
                }
                if (node.flags & NodeFlags::IS_CT_SECRET) != 0 && is_cps_effect(&eff_name) {
                    diagnostics.push(Diagnostic::error(
                        DiagCode::ESecExposeCps, span,
                        format!("secret-tainted CPS effect `{eff_name}` cannot suspend in function `{}`", sig.name),
                    ));
                }
            }
            Some(OpCode::EffHandle) => {
                let eff_name = resolve_effect_name(node.a, effect_names);
                if in_zone_a && is_cps_effect(&eff_name) {
                    reported_zone_a_cps.insert(eff_name.clone());
                    push_err(
                        &mut diagnostics, DiagCode::EZoneBoundary, span,
                        format!("[{E_EFF_CPS_IN_NONCPS}] CPS/suspending effect handler for `{eff_name}` is forbidden in Zone A function `{}`", sig.name),
                        "handle CPS effects outside Zone A",
                    );
                }
                handled_effects.insert(eff_name);
            }
            Some(op @ (OpCode::EffResume | OpCode::EpochBarrier)) if in_zone_a => push_err(
                &mut diagnostics, DiagCode::EZoneBoundary, span,
                format!("[{E_EFF_CPS_IN_NONCPS}] CPS opcode `{}` is forbidden in Zone A function `{}`", op.name(), sig.name),
                "move continuation resume / epoch barriers to Zone B/C",
            ),
            Some(OpCode::ZoneBridge) if sig.zone == ZoneTag::ZoneA => push_err(
                &mut diagnostics, DiagCode::EZoneBoundary, span,
                format!("`ZoneBridge` is forbidden inside pure Zone A function `{}` (node #{idx})", sig.name),
                "invoke Zone A from Zone B/C rather than bridging outward from Zone A",
            ),
            _ => {}
        }
    }

    if sig.zone == ZoneTag::ZoneA
        && let Err(EffectRowError::CpsInNonCps { offending_effects, .. }) =
            check_cps_boundary(&declared_row, ExecutionContext::ZoneA)
    {
        let fn_span = node_span(arena, 0);
        for eff_name in offending_effects {
            if !reported_zone_a_cps.contains(&eff_name) {
                push_err(
                    &mut diagnostics, DiagCode::EZoneBoundary, fn_span,
                    format!("[{E_EFF_CPS_IN_NONCPS}] Zone A function `{}` cannot declare CPS/suspending effect `{eff_name}`", sig.name),
                    "remove the CPS effect or move the function to Zone B",
                );
            }
        }
    }

    let performed_row = EffectRow::closed(performed_effects.keys().cloned());
    let residual_row = discharge_handler(&performed_row, &EffectHandler::discharging(handled_effects))
        .unwrap_or(performed_row);

    if let Err(err) = subeffect_check(&residual_row, &declared_row) {
        let diag_code = err.diag_code();
        match err {
            EffectRowError::UnhandledEffects { missing } => {
                for eff_name in missing {
                    let span = performed_effects.get(&eff_name).copied().unwrap_or(Span::DUMMY);
                    push_err(
                        &mut diagnostics, diag_code, span,
                        format!("undeclared/unhandled effect `{eff_name}` performed in function `{}`", sig.name),
                        format!("declare `{eff_name}` on `{}` or discharge it with an `EffHandle`", sig.name),
                    );
                }
            }
            other => diagnostics.push(Diagnostic::error(diag_code, Span::DUMMY, other.to_string())),
        }
    }

    EffectCheckReport { inferred_effects: residual_row.effects.into_iter().collect(), diagnostics }
}

#[cfg(test)]
mod tests {
    use gift_ir::module::{TY_I64, TY_UNIT};
    use gift_ir::span::{DebugSpan, FileId};
    use gift_ir::upq::{MultGrade, NodeMeta, OperandEnc, UnwindTier, UpqNode};

    use super::*;

    fn make_sig(name: &str, zone: ZoneTag, declared_effects: Vec<u32>) -> IrFnSig {
        IrFnSig {
            fn_def_id: 1, name: name.to_owned(), param_count: 0, param_types: Vec::new(),
            ret_type: TY_I64, zone, forbid_cow_clone: zone == ZoneTag::ZoneA,
            declared_effects, unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn push_op(arena: &mut UpqFunctionArena, op: OpCode, zone: ZoneTag, flags: NodeFlags, a: u32, b: u32, ty: gift_ir::upq::TypeId, span: (u32, u32)) -> NodeId {
        let meta = NodeMeta::pack(zone, UnwindTier::NoUnwind, MultGrade::Unrestricted, OperandEnc::Inline3);
        arena.push_node(UpqNode::new(op, meta, flags, a, b, 0), ty, DebugSpan::new(span.0, span.1).expect("span"))
    }

    fn push_const(arena: &mut UpqFunctionArena, val: i64, span: (u32, u32)) -> NodeId {
        arena.push_node(
            UpqNode::with_imm64(OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), val as u64, 0),
            TY_I64,
            DebugSpan::new(span.0, span.1).expect("span"),
        )
    }

    #[test]
    fn pure_zone_a_function_passes() {
        let mut arena = UpqFunctionArena::new(1, 1);
        let c1 = push_const(&mut arena, 10, (0, 2));
        let c2 = push_const(&mut arena, 32, (5, 7));
        let sum = push_op(&mut arena, OpCode::IAdd, ZoneTag::ZoneA, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), c1.raw(), c2.raw(), TY_I64, (0, 7));
        push_op(&mut arena, OpCode::Return, ZoneTag::ZoneA, NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR), sum.raw(), 0, TY_UNIT, (8, 14));

        let report = check_upq_function_effects(&arena, &make_sig("pure_add", ZoneTag::ZoneA, Vec::new()), &[]);
        assert!(report.is_ok() && report.inferred_effects.is_empty() && report.diagnostics.is_empty());
    }

    #[test]
    fn unhandled_effect_is_rejected_with_diagnostic() {
        let mut arena = UpqFunctionArena::new(2, 1);
        let eff_names = vec!["Log".to_owned(), "Db".to_owned()];
        push_op(&mut arena, OpCode::EffPerform, ZoneTag::ZoneB, NodeFlags::EMPTY, 0, 0, TY_UNIT, (10, 20));
        push_op(&mut arena, OpCode::EffPerform, ZoneTag::ZoneB, NodeFlags::EMPTY, 1, 0, TY_UNIT, (25, 40));
        push_op(&mut arena, OpCode::Return, ZoneTag::ZoneB, NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR), 0, 0, TY_UNIT, (41, 47));

        let report = check_upq_function_effects(&arena, &make_sig("service_step", ZoneTag::ZoneB, vec![0]), &eff_names);
        assert!(!report.is_ok());
        assert_eq!(report.inferred_effects, vec!["Db".to_owned(), "Log".to_owned()]);
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, DiagCode::EEffLinearMultishot);
        assert_eq!(report.diagnostics[0].span, Span::new(FileId::DUMMY, 25, 40).expect("valid span"));
        assert!(report.diagnostics[0].message.contains("Db"));
    }

    #[test]
    fn zone_a_cps_effect_is_rejected() {
        let mut arena = UpqFunctionArena::new(3, 1);
        let eff_names = vec!["Suspend".to_owned()];
        push_op(&mut arena, OpCode::EffPerform, ZoneTag::ZoneA, NodeFlags::EMPTY, 0, 0, TY_UNIT, (12, 28));
        push_op(&mut arena, OpCode::Return, ZoneTag::ZoneA, NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR), 0, 0, TY_UNIT, (29, 35));

        let report = check_upq_function_effects(&arena, &make_sig("zone_a_bad_cps", ZoneTag::ZoneA, vec![0]), &eff_names);
        assert!(!report.is_ok());
        assert_eq!(report.inferred_effects, vec!["Suspend".to_owned()]);
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, DiagCode::EZoneBoundary);
        assert!(report.diagnostics[0].message.contains(E_EFF_CPS_IN_NONCPS));
        assert!(report.diagnostics[0].message.contains("Suspend"));
    }

    #[test]
    fn locally_handled_effect_is_discharged() {
        let mut arena = UpqFunctionArena::new(4, 1);
        let eff_names = vec!["Db".to_owned()];
        push_op(&mut arena, OpCode::EffPerform, ZoneTag::ZoneB, NodeFlags::EMPTY, 0, 0, TY_UNIT, (0, 10));
        push_op(&mut arena, OpCode::EffHandle, ZoneTag::ZoneB, NodeFlags::EMPTY, 0, 0, TY_UNIT, (11, 20));

        let report = check_upq_function_effects(&arena, &make_sig("handled_db", ZoneTag::ZoneB, Vec::new()), &eff_names);
        assert!(report.is_ok() && report.inferred_effects.is_empty() && report.diagnostics.is_empty());
    }

    #[test]
    fn zone_bridge_in_zone_a_is_rejected() {
        let mut arena = UpqFunctionArena::new(5, 1);
        push_op(&mut arena, OpCode::ZoneBridge, ZoneTag::ZoneA, NodeFlags::EMPTY, 0, 0, TY_UNIT, (4, 18));

        let report = check_upq_function_effects(&arena, &make_sig("zone_a_bridge", ZoneTag::ZoneA, Vec::new()), &[]);
        assert!(!report.is_ok());
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, DiagCode::EZoneBoundary);
        assert!(report.diagnostics[0].message.contains("ZoneBridge"));
    }
}
