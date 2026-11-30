#![allow(clippy::collapsible_match)]
//! Layer 2 UPQ-SSA effect-checking driver (`gift-effect::driver`).
//!
//! Walks a lowered [`UpqFunctionArena`] against its [`IrFnSig`], discharging
//! locally handled effects (`OpCode::EffHandle`), checking covariant subeffecting
//! against declared effects (`OpCode::EffPerform`), and enforcing `ZoneTag::ZoneA`
//! purity and CPS/suspension boundaries (`OpCode::ZoneBridge`, `OpCode::EffResume`,
//! `OpCode::EpochBarrier`, and suspending effects).
//!
//! Zero external crates; `#![forbid(unsafe_code)]`; depends only on `gift-ir`.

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
    /// Deterministically sorted residual effects inferred for the function body
    /// (after discharging effects handled locally via `OpCode::EffHandle`).
    pub inferred_effects: Vec<String>,
    /// Diagnostics emitted for undeclared effects, CPS-in-Zone-A violations,
    /// or illegal cross-zone bridges.
    pub diagnostics: Vec<Diagnostic>,
}

impl EffectCheckReport {
    /// Returns `true` iff no error-severity diagnostics were recorded.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|diag| diag.severity == DiagSeverity::Error)
    }
}

/// Resolves an effect table index into its canonical effect name.
fn resolve_effect_name(effect_id: u32, effect_names: &[String]) -> String {
    effect_names
        .get(effect_id as usize)
        .cloned()
        .unwrap_or_else(|| format!("effect#{effect_id}"))
}

/// Looks up the source [`Span`] for node `idx`, falling back to [`Span::DUMMY`].
fn node_span(arena: &UpqFunctionArena, idx: usize) -> Span {
    u32::try_from(idx)
        .ok()
        .and_then(|raw| arena.node_span(NodeId(raw)))
        .map_or(Span::DUMMY, Span::from)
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

    // Build the closed declared effect row from the function signature.
    let mut declared_row = EffectRow::pure();
    for &eff_idx in &sig.declared_effects {
        declared_row.insert(resolve_effect_name(eff_idx, effect_names));
    }

    // Walk every node in the GPQ-SSA spine.
    for (idx, node) in arena.nodes.iter().enumerate() {
        let span = node_span(arena, idx);
        let node_zone = node.meta_decoded().zone();
        let in_zone_a = sig.zone == ZoneTag::ZoneA || node_zone == ZoneTag::ZoneA;

        // A Zone A function cannot embed Zone B or Zone C nodes directly.
        if sig.zone == ZoneTag::ZoneA && matches!(node_zone, ZoneTag::ZoneB | ZoneTag::ZoneC) {
            diagnostics.push(
                Diagnostic::error(
                    DiagCode::EZoneBoundary,
                    span,
                    format!(
                        "Zone A function `{}` contains disallowed {node_zone:?} node #{idx}",
                        sig.name
                    ),
                )
                .with_fix_hint("move Zone B/C operations out of Zone A or re-zone the function"),
            );
        }

        match node.opcode() {
            Some(OpCode::EffPerform) => {
                let eff_name = resolve_effect_name(node.a, effect_names);
                performed_effects.entry(eff_name.clone()).or_insert(span);

                // Reject CPS / suspending effects inside Zone A.
                if in_zone_a {
                    let single_row = EffectRow::closed([eff_name.as_str()]);
                    if let Err(err) = check_cps_boundary(&single_row, ExecutionContext::ZoneA) {
                        reported_zone_a_cps.insert(eff_name.clone());
                        diagnostics.push(
                            Diagnostic::error(
                                DiagCode::EZoneBoundary,
                                span,
                                format!(
                                    "[{E_EFF_CPS_IN_NONCPS}] suspending/CPS effect `{eff_name}` is forbidden in Zone A function `{}`: {err}",
                                    sig.name
                                ),
                            )
                            .with_fix_hint(
                                "move CPS/suspending effects into a Zone B/C function",
                            ),
                        );
                    }
                }

                // Reject CPS suspension when secret-tainted (`IS_CT_SECRET`).
                if (node.flags & NodeFlags::IS_CT_SECRET) != 0 && is_cps_effect(&eff_name) {
                    diagnostics.push(Diagnostic::error(
                        DiagCode::ESecExposeCps,
                        span,
                        format!(
                            "secret-tainted CPS effect `{eff_name}` cannot suspend in function `{}`",
                            sig.name
                        ),
                    ));
                }
            }
            Some(OpCode::EffHandle) => {
                let eff_name = resolve_effect_name(node.a, effect_names);
                if in_zone_a && is_cps_effect(&eff_name) {
                    reported_zone_a_cps.insert(eff_name.clone());
                    diagnostics.push(
                        Diagnostic::error(
                            DiagCode::EZoneBoundary,
                            span,
                            format!(
                                "[{E_EFF_CPS_IN_NONCPS}] CPS/suspending effect handler for `{eff_name}` is forbidden in Zone A function `{}`",
                                sig.name
                            ),
                        )
                        .with_fix_hint("handle CPS effects outside Zone A"),
                    );
                }
                handled_effects.insert(eff_name);
            }
            Some(OpCode::EffResume | OpCode::EpochBarrier) => {
                if in_zone_a {
                    let op_name = node.opcode().map_or("Unknown", OpCode::name);
                    diagnostics.push(
                        Diagnostic::error(
                            DiagCode::EZoneBoundary,
                            span,
                            format!(
                                "[{E_EFF_CPS_IN_NONCPS}] CPS opcode `{op_name}` is forbidden in Zone A function `{}`",
                                sig.name
                            ),
                        )
                        .with_fix_hint("move continuation resume / epoch barriers to Zone B/C"),
                    );
                }
            }
            Some(OpCode::ZoneBridge) => {
                if sig.zone == ZoneTag::ZoneA {
                    diagnostics.push(
                        Diagnostic::error(
                            DiagCode::EZoneBoundary,
                            span,
                            format!(
                                "`ZoneBridge` is forbidden inside pure Zone A function `{}` (node #{idx})",
                                sig.name
                            ),
                        )
                        .with_fix_hint(
                            "invoke Zone A from Zone B/C rather than bridging outward from Zone A",
                        ),
                    );
                }
            }
            _ => {}
        }
    }

    // Reject CPS effects declared directly on a Zone A signature even if unperformed.
    if sig.zone == ZoneTag::ZoneA
        && let Err(EffectRowError::CpsInNonCps {
            offending_effects, ..
        }) = check_cps_boundary(&declared_row, ExecutionContext::ZoneA)
    {
        let fn_span = node_span(arena, 0);
        for eff_name in offending_effects {
            if !reported_zone_a_cps.contains(&eff_name) {
                diagnostics.push(
                    Diagnostic::error(
                        DiagCode::EZoneBoundary,
                        fn_span,
                        format!(
                            "[{E_EFF_CPS_IN_NONCPS}] Zone A function `{}` cannot declare CPS/suspending effect `{eff_name}`",
                            sig.name
                        ),
                    )
                    .with_fix_hint("remove the CPS effect or move the function to Zone B"),
                );
            }
        }
    }

    // Discharge locally handled effects and check subeffecting against declared effects.
    let performed_row = EffectRow::closed(performed_effects.keys().cloned());
    let handler = EffectHandler::discharging(handled_effects);
    let residual_row = discharge_handler(&performed_row, &handler).unwrap_or(performed_row);

    if let Err(err) = subeffect_check(&residual_row, &declared_row) {
        let diag_code = err.diag_code();
        match err {
            EffectRowError::UnhandledEffects { missing } => {
                for eff_name in missing {
                    let span = performed_effects
                        .get(&eff_name)
                        .copied()
                        .unwrap_or(Span::DUMMY);
                    diagnostics.push(
                        Diagnostic::error(
                            diag_code,
                            span,
                            format!(
                                "undeclared/unhandled effect `{eff_name}` performed in function `{}`",
                                sig.name
                            ),
                        )
                        .with_fix_hint(format!(
                            "declare `{eff_name}` on `{}` or discharge it with an `EffHandle`",
                            sig.name
                        )),
                    );
                }
            }
            other => {
                diagnostics.push(Diagnostic::error(diag_code, Span::DUMMY, other.to_string()));
            }
        }
    }

    let inferred_effects = residual_row.effects.into_iter().collect();
    EffectCheckReport {
        inferred_effects,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use gift_ir::module::{TY_I64, TY_UNIT};
    use gift_ir::span::{DebugSpan, FileId};
    use gift_ir::upq::{MultGrade, NodeMeta, OperandEnc, UnwindTier, UpqNode};

    use super::*;

    fn make_sig(name: &str, zone: ZoneTag, declared_effects: Vec<u32>) -> IrFnSig {
        IrFnSig {
            fn_def_id: 1,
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

    fn meta(zone: ZoneTag) -> NodeMeta {
        NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    #[test]
    fn pure_zone_a_function_passes() {
        let mut arena = UpqFunctionArena::new(1, 1);
        let c1 = arena.push_node(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                10,
                0,
            ),
            TY_I64,
            DebugSpan::new(0, 2).expect("valid span"),
        );
        let c2 = arena.push_node(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                32,
                0,
            ),
            TY_I64,
            DebugSpan::new(5, 7).expect("valid span"),
        );
        let sum = arena.push_node(
            UpqNode::new(
                OpCode::IAdd,
                meta(ZoneTag::ZoneA),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                c1.raw(),
                c2.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::new(0, 7).expect("valid span"),
        );
        arena.push_node(
            UpqNode::new(
                OpCode::Return,
                meta(ZoneTag::ZoneA),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
                sum.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(8, 14).expect("valid span"),
        );

        let sig = make_sig("pure_add", ZoneTag::ZoneA, Vec::new());
        let report = check_upq_function_effects(&arena, &sig, &[]);

        assert!(report.is_ok());
        assert!(report.inferred_effects.is_empty());
        assert!(report.diagnostics.is_empty());
    }

    #[test]
    fn unhandled_effect_is_rejected_with_diagnostic() {
        let mut arena = UpqFunctionArena::new(2, 1);
        let eff_names = vec!["Log".to_owned(), "Db".to_owned()];

        // Perform declared "Log" (index 0) and undeclared "Db" (index 1).
        arena.push_node(
            UpqNode::new(
                OpCode::EffPerform,
                meta(ZoneTag::ZoneB),
                NodeFlags::EMPTY,
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(10, 20).expect("valid span"),
        );
        arena.push_node(
            UpqNode::new(
                OpCode::EffPerform,
                meta(ZoneTag::ZoneB),
                NodeFlags::EMPTY,
                1,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(25, 40).expect("valid span"),
        );
        arena.push_node(
            UpqNode::new(
                OpCode::Return,
                meta(ZoneTag::ZoneB),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(41, 47).expect("valid span"),
        );

        let sig = make_sig("service_step", ZoneTag::ZoneB, vec![0]);
        let report = check_upq_function_effects(&arena, &sig, &eff_names);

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

        arena.push_node(
            UpqNode::new(
                OpCode::EffPerform,
                meta(ZoneTag::ZoneA),
                NodeFlags::EMPTY,
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(12, 28).expect("valid span"),
        );
        arena.push_node(
            UpqNode::new(
                OpCode::Return,
                meta(ZoneTag::ZoneA),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR),
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(29, 35).expect("valid span"),
        );

        // Even if declared on the signature, Zone A strictly forbids CPS effects.
        let sig = make_sig("zone_a_bad_cps", ZoneTag::ZoneA, vec![0]);
        let report = check_upq_function_effects(&arena, &sig, &eff_names);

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

        arena.push_node(
            UpqNode::new(
                OpCode::EffPerform,
                meta(ZoneTag::ZoneB),
                NodeFlags::EMPTY,
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(0, 10).expect("valid span"),
        );
        arena.push_node(
            UpqNode::new(
                OpCode::EffHandle,
                meta(ZoneTag::ZoneB),
                NodeFlags::EMPTY,
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(11, 20).expect("valid span"),
        );

        let sig = make_sig("handled_db", ZoneTag::ZoneB, Vec::new());
        let report = check_upq_function_effects(&arena, &sig, &eff_names);

        assert!(report.is_ok());
        assert!(report.inferred_effects.is_empty());
        assert!(report.diagnostics.is_empty());
    }

    #[test]
    fn zone_bridge_in_zone_a_is_rejected() {
        let mut arena = UpqFunctionArena::new(5, 1);
        arena.push_node(
            UpqNode::new(
                OpCode::ZoneBridge,
                meta(ZoneTag::ZoneA),
                NodeFlags::EMPTY,
                0,
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::new(4, 18).expect("valid span"),
        );

        let sig = make_sig("zone_a_bridge", ZoneTag::ZoneA, Vec::new());
        let report = check_upq_function_effects(&arena, &sig, &[]);

        assert!(!report.is_ok());
        assert_eq!(report.diagnostics.len(), 1);
        assert_eq!(report.diagnostics[0].code, DiagCode::EZoneBoundary);
        assert!(report.diagnostics[0].message.contains("ZoneBridge"));
    }
}
