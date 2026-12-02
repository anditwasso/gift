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

use crate::persisted_cps::{IdempotencyKey, IdempotencyKeySchema};
use crate::recovery::{
    CompensateSpec, ERR_IDEMPOTENCY_KEY_EPOCH, RecoveryCombinator, RetrySpec, TimeoutSpec,
    validate_compensate, validate_nesting, validate_retry, validate_timeout,
};
use crate::row_effects::{
    E_EFF_CPS_IN_NONCPS, EffectRow, EffectRowError, ExecutionContext, check_cps_boundary,
    is_cps_effect, subeffect_check,
};

/// Symmetric per-function inferred effect-row summary for LSP/CLI projection.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FunctionEffectSummary {
    pub fn_def_id: u64,
    pub fn_name: String,
    pub zone: ZoneTag,
    pub declared_effects: Vec<String>,
    pub inferred_effects: Vec<String>,
    pub discharged_effects: Vec<String>,
    pub has_open_tail: bool,
    pub observability_summary: String,
}

impl FunctionEffectSummary {
    /// Formats a symmetric LSP hover / CLI signature line for the inferred effect row.
    #[must_use]
    pub fn to_lsp_hover(&self) -> String {
        self.observability_summary.clone()
    }

    /// Formats a compact JSON representation for MCP/CLI tooling.
    #[must_use]
    pub fn to_json_summary(&self) -> String {
        let fmt_list = |items: &[String]| -> String {
            let inner: Vec<String> = items
                .iter()
                .map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
                .collect();
            format!("[{}]", inner.join(","))
        };
        format!(
            "{{\"fn_def_id\":{},\"fn_name\":\"{}\",\"zone\":\"{:?}\",\"declared_effects\":{},\"inferred_effects\":{},\"discharged_effects\":{},\"has_open_tail\":{},\"observability_summary\":\"{}\"}}",
            self.fn_def_id,
            self.fn_name.replace('\\', "\\\\").replace('"', "\\\""),
            self.zone,
            fmt_list(&self.declared_effects),
            fmt_list(&self.inferred_effects),
            fmt_list(&self.discharged_effects),
            self.has_open_tail,
            self.observability_summary
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
        )
    }
}

/// Result of running effect and Zone-A purity checks over a UPQ function or module.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EffectCheckReport {
    pub inferred_effects: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub function_summaries: Vec<FunctionEffectSummary>,
}

impl EffectCheckReport {
    /// Returns `true` if the report contains no error-severity diagnostics.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == DiagSeverity::Error)
    }

    /// Serializes this report's inferred effects and per-function summaries into
    /// deterministic JSON (`BTreeMap`/`BTreeSet` order) for symmetric CLI/LSP projection.
    #[must_use]
    pub fn to_observability_json(&self) -> String {
        let sorted_effects: BTreeSet<&str> =
            self.inferred_effects.iter().map(String::as_str).collect();
        let effects_json: Vec<String> = sorted_effects
            .into_iter()
            .map(|e| format!("\"{}\"", e.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect();
        let sorted_summaries: BTreeMap<(u64, &str), &FunctionEffectSummary> = self
            .function_summaries
            .iter()
            .map(|s| ((s.fn_def_id, s.fn_name.as_str()), s))
            .collect();
        let summaries_json: Vec<String> = sorted_summaries
            .into_values()
            .map(FunctionEffectSummary::to_json_summary)
            .collect();
        format!(
            "{{\"ok\":{},\"inferred_effects\":[{}],\"diagnostic_count\":{},\"function_summaries\":[{}]}}",
            self.is_ok(),
            effects_json.join(","),
            self.diagnostics.len(),
            summaries_json.join(",")
        )
    }
}

/// Static recovery combinator and idempotency-key policy bound to a function in an [`UpqModule`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecoveryPolicySpec {
    /// Target function name in the checked module.
    pub fn_name: String,
    /// Optional `Retry` specification checked against laws `R1`, `R3`, `R7`, and `R8`.
    pub retry: Option<RetrySpec>,
    /// Optional `Compensate` specification checked against laws `R2` and `R8`.
    pub compensate: Option<CompensateSpec>,
    /// Optional `Timeout` specification checked against law `R4`.
    pub timeout: Option<TimeoutSpec>,
    /// Ordered `(outer, inner)` combinator nestings checked against [`crate::recovery::NESTING_MATRIX`] (`R5`/`R6`).
    pub nestings: Vec<(RecoveryCombinator, RecoveryCombinator)>,
    /// Optional [`IdempotencyKeySchema`] checked for `code_epoch` / build-version hygiene (`R8`).
    pub idempotency_key: Option<IdempotencyKeySchema>,
}

/// Validates static Recovery Algebra laws (`R1`–`R8`), the 6x6 combinator nesting matrix,
/// and `IdempotencyKey` epoch-token hygiene across `policies` attached to `module`.
#[must_use]
pub fn check_recovery_and_idempotency(
    module: &UpqModule,
    policies: &[RecoveryPolicySpec],
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let fn_span_by_name: BTreeMap<&str, Span> = module
        .fn_sigs
        .iter()
        .filter_map(|sig| {
            let arena = module.find_fn_by_id(sig.fn_def_id)?;
            Some((sig.name.as_str(), node_span(arena, 0)))
        })
        .collect();

    for policy in policies {
        let span = fn_span_by_name
            .get(policy.fn_name.as_str())
            .copied()
            .unwrap_or(Span::DUMMY);

        if let Some(retry) = policy.retry
            && let Err(err) = validate_retry(retry)
        {
            let code = if err.code == ERR_IDEMPOTENCY_KEY_EPOCH {
                DiagCode::EUpgIdempotencyEpoch
            } else {
                DiagCode::EEffRowMismatch
            };
            push_err(
                &mut diagnostics,
                code,
                span,
                format!(
                    "[{}] function `{}`: {}",
                    err.code, policy.fn_name, err.message
                ),
                "use an idempotent operation or supply a pure domain IdempotencyKey",
            );
        }

        if let Some(comp) = policy.compensate
            && let Err(err) = validate_compensate(comp)
        {
            let code = if err.code == ERR_IDEMPOTENCY_KEY_EPOCH {
                DiagCode::EUpgIdempotencyEpoch
            } else {
                DiagCode::EEffRowMismatch
            };
            push_err(
                &mut diagnostics,
                code,
                span,
                format!(
                    "[{}] function `{}`: {}",
                    err.code, policy.fn_name, err.message
                ),
                "ensure forward actions are compensatable and compensators are retry-safe",
            );
        }

        if let Some(timeout) = policy.timeout
            && let Err(err) = validate_timeout(timeout)
        {
            push_err(
                &mut diagnostics,
                DiagCode::EEffRowMismatch,
                span,
                format!(
                    "[{}] function `{}`: {}",
                    err.code, policy.fn_name, err.message
                ),
                "use a positive monotonic deadline bounded by any enclosing timeout",
            );
        }

        for &(outer, inner) in &policy.nestings {
            if let Err(err) = validate_nesting(outer, inner) {
                push_err(
                    &mut diagnostics,
                    DiagCode::EEffRowMismatch,
                    span,
                    format!(
                        "[{}] function `{}` forbids {:?}({:?}): {}",
                        err.code, policy.fn_name, outer, inner, err.message
                    ),
                    "reorder recovery combinators to satisfy the canonical 6x6 NESTING_MATRIX",
                );
            }
        }

        if let Some(schema) = &policy.idempotency_key
            && let Err(err) = IdempotencyKey::validate_schema(schema)
        {
            let code = err.diag_code().unwrap_or(DiagCode::EUpgIdempotencyEpoch);
            push_err(
                &mut diagnostics,
                code,
                span,
                format!("function `{}`: {err}", policy.fn_name),
                "derive IdempotencyKey strictly from stable domain identifiers, never code_epoch",
            );
        }
    }

    diagnostics
}

fn is_io_builtin(name: &str) -> bool {
    matches!(
        BuiltinIntrinsic::from_name(name),
        Some(BuiltinIntrinsic::PrintI64 | BuiltinIntrinsic::WriteStdout)
    ) || matches!(name, "print" | "println" | "__gift_print")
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
    let (mut all_inferred, mut diagnostics, mut function_summaries) =
        (BTreeSet::new(), Vec::new(), Vec::new());

    for arena in &module.functions {
        if let Some(&sig) = sig_by_id.get(&arena.fn_def_id) {
            let report =
                check_function_effects_inner(arena, sig, &module.effect_names, Some(&sig_by_id));
            all_inferred.extend(report.inferred_effects);
            diagnostics.extend(report.diagnostics);
            function_summaries.extend(report.function_summaries);
        }
    }

    EffectCheckReport {
        inferred_effects: all_inferred.into_iter().collect(),
        diagnostics,
        function_summaries,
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
    let mut inferred_builtin_io = false;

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
                    if is_io_builtin(&callee_sig.name) {
                        if !active_handlers.contains("Io") {
                            inferred_builtin_io = true;
                        }
                        if callee_sig.declared_effects.is_empty()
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

    let mut inferred_row = residual_row;
    if inferred_builtin_io && !active_handlers.contains("Io") {
        inferred_row.insert("Io");
    }
    let inferred_effects: Vec<String> = inferred_row.effects.into_iter().collect();
    let discharged_effects: Vec<String> = active_handlers.into_iter().collect();
    let declared_effects: Vec<String> = declared_row.effects.into_iter().collect();
    let has_open_tail = declared_row.tail.is_some();
    let row_display = if inferred_effects.is_empty() {
        "Pure".to_string()
    } else {
        inferred_effects.join(" + ")
    };
    let observability_summary = format!(
        "fn `{}` ({:?}) ! {row_display} [declared: {}, discharged: {}]",
        sig.name,
        sig.zone,
        if declared_effects.is_empty() {
            "Pure".to_string()
        } else {
            declared_effects.join(" + ")
        },
        if discharged_effects.is_empty() {
            "none".to_string()
        } else {
            discharged_effects.join(" + ")
        }
    );
    let summary = FunctionEffectSummary {
        fn_def_id: sig.fn_def_id,
        fn_name: sig.name.clone(),
        zone: sig.zone,
        declared_effects,
        inferred_effects: inferred_effects.clone(),
        discharged_effects,
        has_open_tail,
        observability_summary,
    };

    EffectCheckReport {
        inferred_effects,
        diagnostics,
        function_summaries: vec![summary],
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
