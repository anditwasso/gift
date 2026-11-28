//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 18: Architectural Static-vs-Dynamic Dispatch Synthesizer.
//!
//! Selects zero-heap dispatch strategies across closed workspaces, static-evidence
//! port boundaries, and open plugin boundaries without ever synthesizing `Box<dyn ...>`.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`, zero panics, zero `Box<dyn ...>` synthesis
//! - Deterministic `BTreeSet` tracking only
//! - Respects `crate::workspace_manifest::Rust0ArchitectureLimits::monomorph_max_port_combos`

use crate::workspace_manifest::Rust0ArchitectureLimits;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Architectural visibility and extensibility scope for a dispatch site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DispatchScope {
    /// All concrete implementors are known inside the closed workspace.
    ClosedWorkspace,
    /// Effect/port boundary resolved via static evidence passing.
    PortStaticEvidence,
    /// Open runtime plugin or cross-ABI extension boundary.
    OpenPluginBoundary,
}

/// Concrete Rust-0 dispatch strategy selected for a given [`DispatchScope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DispatchStrategy {
    /// Closed enum with zero-vtable `match self` static dispatch.
    ClosedEnumStatic,
    /// Monomorphized generic/impl-trait static dispatch (`&mut impl Trait` / `P: Trait`).
    GenericMonomorphized,
    /// Zero-heap stack-borrowed trait object (`&mut dyn Trait`), never `Box<dyn>`.
    StackBorrowedDynRef,
    /// Explicit versioned ABI handle across an open plugin boundary.
    VersionedAbiHandle,
}

/// Call-graph node used by [`compute_monomorph_code_size_pareto`] to model
/// transitive monomorphization code-size cost (`sum_f body_bytes(f) * live_instantiations(f)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallGraphMonomorphNode {
    pub fn_name: String,
    pub body_bytes: usize,
    pub port_instantiations: usize,
    pub callees: Vec<String>,
}

/// Runs monotone fixed-point reachability over `nodes` to compute transitive live
/// instantiations and total monomorphized code bytes (`sum_f body_bytes * live_instantiations`).
///
/// Returns [`DispatchStrategy::GenericMonomorphized`] iff `total_code_bytes <= max_code_bytes`
/// and `max_live_instantiations <= limits.monomorph_max_port_combos`; otherwise returns
/// [`DispatchStrategy::StackBorrowedDynRef`] (strictly zero `Box<dyn ...>`).
#[must_use]
pub fn compute_monomorph_code_size_pareto(
    nodes: &[CallGraphMonomorphNode],
    max_code_bytes: usize,
    limits: &Rust0ArchitectureLimits,
) -> DispatchStrategy {
    if nodes.is_empty() {
        return DispatchStrategy::GenericMonomorphized;
    }

    let mut body_by_fn: BTreeMap<&str, usize> = BTreeMap::new();
    let mut callees_by_fn: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut live_insts: BTreeMap<&str, usize> = BTreeMap::new();

    for node in nodes {
        let name = node.fn_name.as_str();
        body_by_fn
            .entry(name)
            .and_modify(|b| *b = (*b).max(node.body_bytes))
            .or_insert(node.body_bytes);
        live_insts
            .entry(name)
            .and_modify(|c| *c = (*c).max(node.port_instantiations))
            .or_insert(node.port_instantiations);
        let entry = callees_by_fn.entry(name).or_default();
        for callee in &node.callees {
            entry.push(callee.as_str());
        }
    }

    // Monotone fixed-point propagation over call-graph edges (bounded for cycles).
    let max_iters = live_insts.len().max(1);
    for _ in 0..max_iters {
        let mut changed = false;
        let snapshot: Vec<(&str, usize)> = live_insts.iter().map(|(&k, &v)| (k, v)).collect();
        for (caller, caller_insts) in snapshot {
            if caller_insts == 0 {
                continue;
            }
            if let Some(callees) = callees_by_fn.get(caller) {
                for &callee in callees {
                    if let Some(cur) = live_insts.get_mut(callee)
                        && caller_insts > *cur
                    {
                        *cur = caller_insts;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut total_code_bytes: usize = 0;
    let mut max_live_insts: usize = 0;
    for (&fn_name, &insts) in &live_insts {
        max_live_insts = max_live_insts.max(insts);
        let body = body_by_fn.get(fn_name).copied().unwrap_or(0);
        total_code_bytes = total_code_bytes.saturating_add(body.saturating_mul(insts));
    }

    if total_code_bytes <= max_code_bytes && max_live_insts <= limits.monomorph_max_port_combos {
        DispatchStrategy::GenericMonomorphized
    } else {
        DispatchStrategy::StackBorrowedDynRef
    }
}

/// Selects the optimal zero-heap [`DispatchStrategy`] for `scope` under `limits`.
///
/// - [`DispatchScope::ClosedWorkspace`] -> [`DispatchStrategy::ClosedEnumStatic`]
/// - [`DispatchScope::PortStaticEvidence`] -> [`DispatchStrategy::GenericMonomorphized`] when
///   `port_combo_count <= limits.monomorph_max_port_combos`, otherwise
///   [`DispatchStrategy::StackBorrowedDynRef`] (strictly zero `Box<dyn>`)
/// - [`DispatchScope::OpenPluginBoundary`] -> [`DispatchStrategy::VersionedAbiHandle`]
#[must_use]
pub fn select_dispatch_strategy(
    scope: DispatchScope,
    port_combo_count: usize,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> DispatchStrategy {
    match scope {
        DispatchScope::ClosedWorkspace => DispatchStrategy::ClosedEnumStatic,
        DispatchScope::PortStaticEvidence => {
            if port_combo_count <= limits.monomorph_max_port_combos {
                DispatchStrategy::GenericMonomorphized
            } else {
                DispatchStrategy::StackBorrowedDynRef
            }
        }
        DispatchScope::OpenPluginBoundary => DispatchStrategy::VersionedAbiHandle,
    }
}

/// Emits a closed Rust enum and a zero-vtable `match self` dispatch method.
///
/// Each `(variant_name, payload_type)` pair becomes a tuple variant `Variant(PayloadType)`
/// (or a unit variant if `payload_type` is empty), dispatched statically via `match self`.
#[must_use]
pub fn emit_closed_enum_dispatch(
    enum_name: &str,
    variants: &[(&str, &str)],
    method_sig: &str,
    method_call: &str,
) -> String {
    let trimmed_enum = enum_name.trim();
    let trimmed_sig = method_sig
        .trim()
        .strip_prefix("pub fn ")
        .or_else(|| method_sig.trim().strip_prefix("fn "))
        .unwrap_or_else(|| method_sig.trim())
        .trim();
    let trimmed_call = method_call.trim();

    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut normalized: Vec<(&str, &str)> = Vec::with_capacity(variants.len());
    for &(v_name, payload_ty) in variants {
        let vn = v_name.trim();
        let pt = payload_ty.trim();
        if !vn.is_empty() && seen.insert(vn) {
            normalized.push((vn, pt));
        }
    }

    let mut out = String::with_capacity(256 + normalized.len() * 64);
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {trimmed_enum} {{");
    for &(vn, pt) in &normalized {
        if pt.is_empty() {
            let _ = writeln!(out, "    {vn},");
        } else {
            let _ = writeln!(out, "    {vn}({pt}),");
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {trimmed_enum} {{");
    let _ = writeln!(out, "    pub fn {trimmed_sig} {{");
    if normalized.is_empty() {
        let _ = writeln!(out, "        match *self {{}}");
    } else {
        let _ = writeln!(out, "        match self {{");
        for &(vn, pt) in &normalized {
            if pt.is_empty() {
                let _ = writeln!(out, "            Self::{vn} => {trimmed_call},");
            } else {
                let _ = writeln!(
                    out,
                    "            Self::{vn}(inner) => inner.{trimmed_call},"
                );
            }
        }
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

/// Emits a zero-heap port parameter signature for `strategy` (never `Box<dyn ...>`).
#[must_use]
pub fn emit_port_param_signature(
    param_name: &str,
    trait_name: &str,
    strategy: DispatchStrategy,
) -> String {
    let p = param_name.trim();
    let t = trait_name.trim();
    match strategy {
        DispatchStrategy::ClosedEnumStatic => format!("{p}: &mut {t}"),
        DispatchStrategy::GenericMonomorphized => format!("{p}: &mut impl {t}"),
        DispatchStrategy::StackBorrowedDynRef => format!("{p}: &mut dyn {t}"),
        DispatchStrategy::VersionedAbiHandle => format!("{p}: &mut {t}AbiHandle"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_manifest::Rust0ArchitectureLimits;

    #[test]
    fn selects_dispatch_strategy_across_all_scopes_and_combo_boundary() {
        let limits = Rust0ArchitectureLimits::default();
        assert_eq!(limits.monomorph_max_port_combos, 16);

        assert_eq!(
            select_dispatch_strategy(DispatchScope::ClosedWorkspace, 128, &limits),
            DispatchStrategy::ClosedEnumStatic
        );
        assert_eq!(
            select_dispatch_strategy(DispatchScope::PortStaticEvidence, 16, &limits),
            DispatchStrategy::GenericMonomorphized
        );
        assert_eq!(
            select_dispatch_strategy(DispatchScope::PortStaticEvidence, 17, &limits),
            DispatchStrategy::StackBorrowedDynRef
        );
        assert_eq!(
            select_dispatch_strategy(DispatchScope::OpenPluginBoundary, 1, &limits),
            DispatchStrategy::VersionedAbiHandle
        );
    }

    #[test]
    fn emits_closed_enum_dispatch_without_vtable_or_box() {
        let code = emit_closed_enum_dispatch(
            "LedgerSink",
            &[("Mem", "InMemorySink"), ("Disk", "WalSink")],
            "write(&mut self, bytes: &[u8]) -> usize",
            "write(bytes)",
        );
        assert!(code.contains("pub enum LedgerSink {"));
        assert!(code.contains("Mem(InMemorySink),"));
        assert!(code.contains("Disk(WalSink),"));
        assert!(code.contains("match self {"));
        assert!(code.contains("Self::Mem(inner) => inner.write(bytes),"));
        assert!(code.contains("Self::Disk(inner) => inner.write(bytes),"));
        assert!(!code.contains("dyn "));
        assert!(!code.contains("Box<"));
    }

    #[test]
    fn emits_port_param_signatures_with_zero_box_dyn() {
        for strategy in [
            DispatchStrategy::ClosedEnumStatic,
            DispatchStrategy::GenericMonomorphized,
            DispatchStrategy::StackBorrowedDynRef,
            DispatchStrategy::VersionedAbiHandle,
        ] {
            let sig = emit_port_param_signature("clock", "Clock", strategy);
            assert!(!sig.contains("Box<"));
        }
        assert_eq!(
            emit_port_param_signature("clock", "Clock", DispatchStrategy::GenericMonomorphized),
            "clock: &mut impl Clock"
        );
        assert_eq!(
            emit_port_param_signature("clock", "Clock", DispatchStrategy::StackBorrowedDynRef),
            "clock: &mut dyn Clock"
        );
    }

    #[test]
    fn monomorph_code_size_pareto_propagates_call_graph_fixed_point_and_cycles() {
        let limits = Rust0ArchitectureLimits::default();
        let nodes = vec![
            CallGraphMonomorphNode {
                fn_name: "entry".to_owned(),
                body_bytes: 100,
                port_instantiations: 4,
                callees: vec!["helper".to_owned()],
            },
            CallGraphMonomorphNode {
                fn_name: "helper".to_owned(),
                body_bytes: 200,
                port_instantiations: 0,
                callees: vec!["leaf".to_owned(), "entry".to_owned()],
            },
            CallGraphMonomorphNode {
                fn_name: "leaf".to_owned(),
                body_bytes: 300,
                port_instantiations: 0,
                callees: Vec::new(),
            },
        ];
        // Transitive live instantiations = 4 for all 3 functions -> (100+200+300)*4 = 2400 bytes.
        assert_eq!(
            compute_monomorph_code_size_pareto(&nodes, 2_400, &limits),
            DispatchStrategy::GenericMonomorphized
        );
        assert_eq!(
            compute_monomorph_code_size_pareto(&nodes, 2_399, &limits),
            DispatchStrategy::StackBorrowedDynRef
        );

        let over_combo_nodes = vec![CallGraphMonomorphNode {
            fn_name: "tiny".to_owned(),
            body_bytes: 16,
            port_instantiations: limits.monomorph_max_port_combos + 1,
            callees: Vec::new(),
        }];
        assert_eq!(
            compute_monomorph_code_size_pareto(&over_combo_nodes, 1_000_000, &limits),
            DispatchStrategy::StackBorrowedDynRef
        );
    }
}
