// SPDX-License-Identifier: MPL-2.0
//! Unified single-entry middle-end [`PassManager`] for Gift Core v1.0 GPQ-SSA IR.
//!
//! Orchestrates the deterministic eight-stage optimization pipeline over [`UpqModule`]
//! in canonical order:
//! 1. **IPO** ([`crate::ipo_inliner::inline_small_callees`]): Tarjan SCC call-graph
//!    analysis, 32 KiB L1i-budget inlining, and dead function elimination.
//! 2. **SCCP / GVN** ([`crate::sccp_gvn_licm::optimize_module_sccp_gvn`]): Wegman-Zadeck
//!    sparse conditional constant propagation and dominator-scoped global value numbering.
//! 3. **E-Graph** ([`crate::egraph::optimize_module_egraph`]): fuel-bounded equality
//!    saturation and latency-aware cost-model extraction.
//! 4. **LoopOpt** ([`crate::loop_opt`]): natural loop discovery, Wu-Larus static frequency
//!    estimation, SCEV/LSR analysis, bounded unroll planning, and TCO detection.
//! 5. **Alias / SROA** ([`crate::alias_escape_sroa`]): Steensgaard points-to alias
//!    analysis, intra-procedural escape analysis, and SROA scalarization planning.
//! 6. **GCM** ([`crate::sea_of_nodes_gcm::apply_gcm_to_module`]): Cliff Click's
//!    Schedule-Early / Schedule-Late / minimum-loop-depth global code motion.
//! 7. **SLP** ([`crate::polyhedral_vec::analyze_module_slp`]): deterministic
//!    superword-level parallelism auto-vectorization planning.
//! 8. **DCE**: isolated dead pure-node elimination rewriting unreachable pure nodes to
//!    [`OpCode::Nop`] (`IS_PURE | IS_DEAD_OR_ERASED`).
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic.

#![forbid(unsafe_code)]

use crate::alias_escape_sroa::{SteensgaardAnalyzer, plan_sroa};
use crate::dom::{CfgView, DomTree, compute_loops};
use crate::egraph::{EGraphConfig, optimize_module_egraph};
use crate::ipo_inliner::{IpoConfig, inline_small_callees};
use crate::loop_opt::{
    UnrollConfig, analyze_scev_and_lsr, detect_tco_candidates,
    estimate_wu_larus_frequencies_with_cfg, plan_bounded_unroll,
};
use crate::module::UpqModule;
use crate::polyhedral_vec::analyze_module_slp;
use crate::sccp_gvn_licm::optimize_module_sccp_gvn;
use crate::sea_of_nodes_gcm::apply_gcm_to_module;
use crate::unified_kernel::node_operand_ids;
use crate::upq::{
    BlockId, MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, UnwindTier,
    UpqFunctionArena, UpqNode,
};

/// Per-stage toggle configuration for [`run_unified_pipeline`] and [`PassManager`].
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct PassPipelineConfig {
    /// Enable interprocedural optimization (SCC call-graph inlining + DFE).
    pub enable_ipo: bool,
    /// Enable sparse conditional constant propagation and dominator-scoped GVN.
    pub enable_sccp_gvn: bool,
    /// Enable fuel-bounded E-Graph equality saturation and extraction.
    pub enable_egraph: bool,
    /// Enable loop detection, Wu-Larus frequencies, SCEV/LSR, unroll planning, and TCO.
    pub enable_loop_opt: bool,
    /// Enable Steensgaard alias analysis, escape analysis, and SROA planning.
    pub enable_alias_sroa: bool,
    /// Enable Cliff Click's Global Code Motion (hoisting/sinking).
    pub enable_gcm: bool,
    /// Enable SLP auto-vectorization pack analysis.
    pub enable_slp: bool,
    /// Enable dead pure-node elimination.
    pub enable_dce: bool,
}

impl Default for PassPipelineConfig {
    fn default() -> Self {
        Self::o3()
    }
}

impl PassPipelineConfig {
    /// Returns the full `-O3` pipeline configuration with every stage enabled.
    #[must_use]
    pub const fn o3() -> Self {
        Self {
            enable_ipo: true,
            enable_sccp_gvn: true,
            enable_egraph: true,
            enable_loop_opt: true,
            enable_alias_sroa: true,
            enable_gcm: true,
            enable_slp: true,
            enable_dce: true,
        }
    }

    /// Returns a no-op pipeline configuration with every stage disabled.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            enable_ipo: false,
            enable_sccp_gvn: false,
            enable_egraph: false,
            enable_loop_opt: false,
            enable_alias_sroa: false,
            enable_gcm: false,
            enable_slp: false,
            enable_dce: false,
        }
    }
}

/// Deterministic aggregated metrics across every stage of [`run_unified_pipeline`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct PassPipelineReport {
    /// Number of call sites inlined by IPO.
    pub ipo_inlined: usize,
    /// Number of constants and phis folded by SCCP.
    pub sccp_folded: usize,
    /// Number of redundant expressions eliminated by GVN.
    pub gvn_eliminated: usize,
    /// Number of IR nodes rewritten by E-Graph equality saturation.
    pub egraph_rewrites: usize,
    /// Number of natural loops detected during LoopOpt analysis.
    pub loops_detected: usize,
    /// Number of stack aggregate slots scheduled for SROA promotion.
    pub sroa_promoted: usize,
    /// Number of floating pure nodes hoisted out of loops by GCM.
    pub gcm_hoisted: usize,
    /// Number of profitable SIMD vector packs discovered by SLP analysis.
    pub slp_packs: usize,
    /// Number of unreachable pure nodes eliminated by DCE.
    pub dce_eliminated: usize,
}

impl PassPipelineReport {
    /// Returns the total number of IR-mutating transformations applied across the pipeline.
    #[must_use]
    pub const fn total_mutations(self) -> usize {
        self.ipo_inlined
            + self.sccp_folded
            + self.gvn_eliminated
            + self.egraph_rewrites
            + self.gcm_hoisted
            + self.dce_eliminated
    }
}

/// Single-entry middle-end pass manager wrapping [`PassPipelineConfig`].
#[derive(Debug, Copy, Clone, Eq, PartialEq, Default)]
pub struct PassManager {
    config: PassPipelineConfig,
}

impl PassManager {
    /// Creates a [`PassManager`] with an explicit [`PassPipelineConfig`].
    #[must_use]
    pub const fn new(config: PassPipelineConfig) -> Self {
        Self { config }
    }

    /// Creates a [`PassManager`] configured at `-O3` (all passes enabled).
    #[must_use]
    pub const fn o3() -> Self {
        Self {
            config: PassPipelineConfig::o3(),
        }
    }

    /// Returns the active [`PassPipelineConfig`].
    #[must_use]
    pub const fn config(&self) -> PassPipelineConfig {
        self.config
    }

    /// Executes the unified middle-end pass pipeline on `module`.
    pub fn run(&self, module: &mut UpqModule) -> PassPipelineReport {
        run_unified_pipeline(module, self.config)
    }
}

/// Executes Gift's unified deterministic middle-end optimization pipeline on `module`
/// in fixed canonical order:
/// `IPO -> SCCP/GVN -> E-Graph -> LoopOpt -> Alias/SROA -> GCM -> SLP -> DCE`.
pub fn run_unified_pipeline(module: &mut UpqModule, cfg: PassPipelineConfig) -> PassPipelineReport {
    let mut report = PassPipelineReport::default();

    // 1. IPO: Tarjan SCC call graph + L1i-budget inliner + DFE.
    if cfg.enable_ipo {
        let ipo = inline_small_callees(module, IpoConfig::default());
        report.ipo_inlined = ipo.inlined_calls;
    }

    // 2. SCCP / GVN: sparse conditional constant propagation + dominator-scoped GVN.
    if cfg.enable_sccp_gvn {
        let sg = optimize_module_sccp_gvn(module);
        report.sccp_folded = sg.sccp.folded_constants + sg.sccp.folded_phis;
        report.gvn_eliminated = sg.gvn.eliminated_expressions;
    }

    // 3. E-Graph: fuel-bounded algebraic equality saturation + cost-model extraction.
    if cfg.enable_egraph {
        let eg = optimize_module_egraph(module, EGraphConfig::default());
        report.egraph_rewrites = eg.nodes_rewritten;
    }

    // 4. LoopOpt: natural loop discovery, Wu-Larus frequencies, SCEV/LSR, unroll plan, TCO.
    if cfg.enable_loop_opt {
        for func in &module.functions {
            let cfg_view = build_cfg_view(func);
            let dom = DomTree::compute(&cfg_view);
            let loop_forest = compute_loops(&cfg_view, &dom);
            report.loops_detected += loop_forest.loops.len();

            let _profile = estimate_wu_larus_frequencies_with_cfg(func, &cfg_view, &dom);
            let _scev = analyze_scev_and_lsr(func);
            let _unroll_plans = plan_bounded_unroll(func, UnrollConfig::default());
            let _tco = detect_tco_candidates(func);
        }
    }

    // 5. Alias / SROA: Steensgaard points-to alias analysis + escape-checked SROA planning.
    if cfg.enable_alias_sroa {
        for func in &module.functions {
            let _aa = SteensgaardAnalyzer::from_arena(func);
            let sroa = plan_sroa(func);
            report.sroa_promoted += sroa.replacements.len();
        }
    }

    // 6. GCM: Schedule-Early / Schedule-Late / minimum-loop-depth global code motion.
    if cfg.enable_gcm {
        let gcm = apply_gcm_to_module(module);
        report.gcm_hoisted = gcm.hoisted_out_of_loops;
    }

    // 7. SLP: deterministic superword-level parallelism auto-vectorization analysis.
    if cfg.enable_slp {
        let slp = analyze_module_slp(module);
        report.slp_packs = slp.total_packs;
    }

    // 8. DCE: isolated dead pure-node elimination.
    if cfg.enable_dce {
        report.dce_eliminated = run_dce_module(module);
    }

    report
}

fn build_cfg_view(arena: &UpqFunctionArena) -> CfgView {
    let num_blocks = arena.block_spans.len();
    if num_blocks == 0 {
        return CfgView::new(0, BlockId::NONE);
    }
    let mut cfg = CfgView::new(num_blocks, BlockId(0));
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Ok(raw_id) = u32::try_from(b_idx) else {
            break;
        };
        let from = BlockId(raw_id);
        if span.succ_len > 0
            && let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len)
        {
            for &succ_raw in succs {
                cfg.add_edge(from, BlockId(succ_raw));
            }
        } else if let Some(term) = last_non_nop_node(arena, span.node_start, span.node_len) {
            match term.opcode() {
                Some(OpCode::Jump) => cfg.add_edge(from, BlockId(term.a)),
                Some(OpCode::Branch) => {
                    cfg.add_edge(from, BlockId(term.b));
                    cfg.add_edge(from, BlockId(term.c));
                }
                _ => {}
            }
        }
    }
    cfg
}

fn last_non_nop_node(arena: &UpqFunctionArena, node_start: u32, node_len: u32) -> Option<&UpqNode> {
    let start = (node_start as usize).min(arena.nodes.len());
    let end = start
        .saturating_add(node_len as usize)
        .min(arena.nodes.len());
    arena.nodes[start..end]
        .iter()
        .rev()
        .find(|n| n.opcode() != Some(OpCode::Nop))
}

fn run_dce_module(module: &mut UpqModule) -> usize {
    let mut eliminated = 0usize;
    for func in &mut module.functions {
        eliminated += run_dce_function(func);
    }
    eliminated
}

fn run_dce_function(arena: &mut UpqFunctionArena) -> usize {
    let n = arena.nodes.len();
    if n == 0 {
        return 0;
    }

    let mut live = vec![false; n];
    let mut worklist = Vec::new();
    for (i, node) in arena.nodes.iter().enumerate() {
        if is_dce_root(node) {
            live[i] = true;
            worklist.push(i);
        }
    }

    let mut ops_buf = Vec::new();
    while let Some(idx) = worklist.pop() {
        let node = arena.nodes[idx];
        node_operand_ids(arena, &node, &mut ops_buf);
        for &raw in &ops_buf {
            let target = raw as usize;
            if raw != NodeId::NONE.raw() && target < n && !live[target] {
                live[target] = true;
                worklist.push(target);
            }
        }
    }

    let mut eliminated = 0usize;
    for (i, is_live) in live.into_iter().enumerate() {
        if !is_live && arena.nodes[i].opcode() != Some(OpCode::Nop) {
            arena.nodes[i] = make_dead_nop(&arena.nodes[i]);
            eliminated += 1;
        }
    }
    if eliminated > 0 {
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    }
    eliminated
}

fn is_dce_root(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else {
        return true;
    };
    if op == OpCode::Nop {
        return false;
    }
    const PINNED_MASK: u16 = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    op.is_terminator()
        || !op.is_pure()
        || (node.flags & NodeFlags::IS_PURE) == 0
        || (node.flags & PINNED_MASK) != 0
        || matches!(
            op,
            OpCode::Param
                | OpCode::Call
                | OpCode::TailCall
                | OpCode::CallIndirect
                | OpCode::Store
                | OpCode::Assert
                | OpCode::Assume
                | OpCode::EffPerform
                | OpCode::EffHandle
        )
}

fn make_dead_nop(orig: &UpqNode) -> UpqNode {
    let meta = NodeMeta::pack(
        orig.meta_decoded().zone(),
        UnwindTier::NoUnwind,
        MultGrade::Zero,
        OperandEnc::Inline3,
    );
    let flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE | NodeFlags::IS_DEAD_OR_ERASED);
    UpqNode::new(OpCode::Nop, meta, flags, 0, 0, 0)
}

#[cfg(test)]
#[path = "pass_manager_p1_tests.rs"]
mod tests_p1;

#[cfg(test)]
#[path = "pass_manager_p2_tests.rs"]
mod tests_p2;

#[cfg(test)]
#[path = "pass_manager_p3_tests.rs"]
mod tests_p3;
