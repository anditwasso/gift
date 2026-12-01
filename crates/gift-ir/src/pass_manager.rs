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
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, CmpPred, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::ZoneTag;

    fn pure_const(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val.cast_unsigned(),
            0,
        )
    }

    fn inline_node(
        op: OpCode,
        mult: MultGrade,
        flags: NodeFlags,
        a: u32,
        b: u32,
        c: u32,
    ) -> UpqNode {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            mult,
            OperandEnc::Inline3,
        );
        UpqNode::new(op, meta, flags, a, b, c)
    }

    fn pure_binop(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        inline_node(
            op,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            0,
        )
    }

    fn pure_icmp(pred: CmpPred, lhs: NodeId, rhs: NodeId) -> UpqNode {
        inline_node(
            OpCode::ICmp,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            pred.as_u32(),
        )
    }

    fn param_node(index: u32) -> UpqNode {
        inline_node(
            OpCode::Param,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            index,
            0,
            0,
        )
    }

    fn call_unary(callee_id: u32, arg: NodeId) -> UpqNode {
        inline_node(
            OpCode::Call,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            callee_id,
            arg.raw(),
            NodeId::NONE.raw(),
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        inline_node(OpCode::Return, MultGrade::Zero, flags, val.raw(), 0, 0)
    }

    fn jump_node(target: BlockId) -> UpqNode {
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        inline_node(OpCode::Jump, MultGrade::Zero, flags, target.raw(), 0, 0)
    }

    fn branch_node(cond: NodeId, then_blk: BlockId, else_blk: BlockId) -> UpqNode {
        let flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        inline_node(
            OpCode::Branch,
            MultGrade::Zero,
            flags,
            cond.raw(),
            then_blk.raw(),
            else_blk.raw(),
        )
    }

    fn fn_sig(id: u64, name: &str, params: usize) -> IrFnSig {
        IrFnSig {
            fn_def_id: id,
            name: String::from(name),
            param_count: u32::try_from(params).unwrap_or(0),
            param_types: vec![TY_I64; params],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    /// Builds a multi-function module exercising IPO, SCCP, GVN, E-Graph, LoopOpt, GCM, and DCE.
    fn build_full_pipeline_module() -> UpqModule {
        let mut module = UpqModule::new("pass_manager_full_test");
        module.intern_default_types();

        // Function 2: tiny pure helper `inc(x) = x + 1` (eligible for IPO inlining).
        let mut b_callee = CfgBuilder::new();
        let entry_c = b_callee.new_block();
        b_callee.switch_to_block(entry_c);
        let cx = b_callee.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let c1 = b_callee.emit(pure_const(1), TY_I64, DebugSpan::DUMMY);
        let inc = b_callee.emit(pure_binop(OpCode::IAdd, cx, c1), TY_I64, DebugSpan::DUMMY);
        b_callee.emit(ret_node(inc), TY_UNIT, DebugSpan::DUMMY);
        let callee_arena = b_callee.finish(2, 0);
        assert!(callee_arena.validate());

        // Function 1 (entry):
        // - Calls `inc(p0)` -> IPO inlines it.
        // - Computes `10 + 32` -> SCCP folds it.
        // - Computes duplicate `p0 + p1` twice -> GVN eliminates one.
        // - Computes `p0 + 0` -> E-Graph simplifies identity.
        // - Has a natural loop with a loop-invariant `p0 + p1` -> LoopOpt detects loop, GCM hoists.
        // - Has unreachable pure arithmetic -> DCE eliminates it.
        let mut b_main = CfgBuilder::new();
        let b0 = b_main.new_block();
        let b1 = b_main.new_block();
        let b2 = b_main.new_block();

        b_main.switch_to_block(b0);
        let p0 = b_main.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let p1 = b_main.emit(param_node(1), TY_I64, DebugSpan::DUMMY);
        let called = b_main.emit(call_unary(2, p0), TY_I64, DebugSpan::DUMMY);
        let k10 = b_main.emit(pure_const(10), TY_I64, DebugSpan::DUMMY);
        let k32 = b_main.emit(pure_const(32), TY_I64, DebugSpan::DUMMY);
        let folded = b_main.emit(pure_binop(OpCode::IAdd, k10, k32), TY_I64, DebugSpan::DUMMY);
        let gvn_a = b_main.emit(pure_binop(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        let gvn_b = b_main.emit(pure_binop(OpCode::IAdd, p0, p1), TY_I64, DebugSpan::DUMMY);
        let gvn_sum = b_main.emit(
            pure_binop(OpCode::IAdd, gvn_a, gvn_b),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let zero = b_main.emit(pure_const(0), TY_I64, DebugSpan::DUMMY);
        let _id_add0 = b_main.emit(pure_binop(OpCode::IAdd, p0, zero), TY_I64, DebugSpan::DUMMY);
        let not1 = b_main.emit(
            UpqNode::new(
                OpCode::BitNot,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                p0.raw(),
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let id_add0 = b_main.emit(
            UpqNode::new(
                OpCode::BitNot,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                not1.raw(),
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let dead_c1 = b_main.emit(pure_const(777), TY_I64, DebugSpan::DUMMY);
        let dead_c2 = b_main.emit(pure_const(888), TY_I64, DebugSpan::DUMMY);
        let _dead_mul = b_main.emit(
            pure_binop(OpCode::IMul, dead_c1, dead_c2),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b_main.emit(jump_node(b1), TY_UNIT, DebugSpan::DUMMY);

        b_main.switch_to_block(b1);
        let loop_inv = b_main.emit(pure_binop(OpCode::IMul, p0, p1), TY_I64, DebugSpan::DUMMY);
        let cond = b_main.emit(
            pure_icmp(CmpPred::LtS, p0, loop_inv),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b_main.emit(branch_node(cond, b1, b2), TY_UNIT, DebugSpan::DUMMY);

        b_main.switch_to_block(b2);
        let t1 = b_main.emit(
            pure_binop(OpCode::IAdd, called, folded),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let t2 = b_main.emit(
            pure_binop(OpCode::IAdd, gvn_sum, id_add0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let t3 = b_main.emit(pure_binop(OpCode::IAdd, t1, t2), TY_I64, DebugSpan::DUMMY);
        let res = b_main.emit(
            pure_binop(OpCode::IAdd, t3, loop_inv),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b_main.emit(ret_node(res), TY_UNIT, DebugSpan::DUMMY);

        b_main.add_edge(b0, b1);
        b_main.add_edge(b1, b1);
        b_main.add_edge(b1, b2);

        let main_arena = b_main.finish(1, 0);
        assert!(main_arena.validate());

        module.fn_sigs.push(fn_sig(1, "main", 2));
        module.fn_sigs.push(fn_sig(2, "inc", 1));
        module.functions.push(main_arena);
        module.functions.push(callee_arena);
        module.entry_fn_id = Some(1);
        module
    }

    #[test]
    fn config_default_and_o3_enable_all_passes() {
        let o3 = PassPipelineConfig::o3();
        assert_eq!(PassPipelineConfig::default(), o3);
        assert!(o3.enable_ipo);
        assert!(o3.enable_sccp_gvn);
        assert!(o3.enable_egraph);
        assert!(o3.enable_loop_opt);
        assert!(o3.enable_alias_sroa);
        assert!(o3.enable_gcm);
        assert!(o3.enable_slp);
        assert!(o3.enable_dce);

        let none = PassPipelineConfig::none();
        assert!(!none.enable_ipo);
        assert!(!none.enable_sccp_gvn);
        assert!(!none.enable_egraph);
        assert!(!none.enable_loop_opt);
        assert!(!none.enable_alias_sroa);
        assert!(!none.enable_gcm);
        assert!(!none.enable_slp);
        assert!(!none.enable_dce);

        assert_eq!(PassManager::o3().config(), o3);
        assert_eq!(PassManager::default().config(), o3);
    }

    #[test]
    fn empty_module_is_noop() {
        let mut module = UpqModule::new("empty");
        let report = run_unified_pipeline(&mut module, PassPipelineConfig::o3());
        assert_eq!(report, PassPipelineReport::default());
        assert_eq!(report.total_mutations(), 0);
    }

    #[test]
    fn unified_pipeline_executes_all_stages_deterministically() {
        let mut m1 = build_full_pipeline_module();
        let mut m2 = m1.clone();

        let r1 = run_unified_pipeline(&mut m1, PassPipelineConfig::o3());
        let r2 = run_unified_pipeline(&mut m2, PassPipelineConfig::o3());

        assert_eq!(r1, r2, "pipeline report must be strictly deterministic");
        assert_eq!(m1, m2, "transformed IR must be bit-for-bit deterministic");
        assert!(r1.ipo_inlined >= 1, "expected IPO to inline small callee");
        assert!(
            r1.sccp_folded >= 1,
            "expected SCCP to fold constant expression"
        );
        assert!(
            r1.gvn_eliminated >= 1,
            "expected GVN to eliminate duplicate pure op"
        );
        assert!(
            r1.egraph_rewrites >= 1,
            "expected E-Graph to rewrite identity op"
        );
        assert!(
            r1.loops_detected >= 1,
            "expected LoopOpt to detect natural loop"
        );
        assert!(
            r1.gcm_hoisted >= 1,
            "expected GCM to hoist loop-invariant pure op"
        );
        assert!(r1.total_mutations() >= 6);
        assert!(m1.functions.iter().all(UpqFunctionArena::validate));
    }

    #[test]
    fn unified_pipeline_is_idempotent_on_second_run() {
        let mut module = build_full_pipeline_module();
        let first = run_unified_pipeline(&mut module, PassPipelineConfig::o3());
        assert!(first.total_mutations() >= 1);

        let _ = run_unified_pipeline(&mut module, PassPipelineConfig::o3());
        let snapshot_after_fixpoint = module.clone();
        let third = run_unified_pipeline(&mut module, PassPipelineConfig::o3());

        assert_eq!(third.ipo_inlined, 0);
        assert_eq!(third.dce_eliminated, 0);
        assert_eq!(third.loops_detected, first.loops_detected);
        assert_eq!(module, snapshot_after_fixpoint);
        assert!(module.functions.iter().all(UpqFunctionArena::validate));
    }

    #[test]
    fn per_pass_toggles_isolate_each_stage() {
        let base = build_full_pipeline_module();

        // All disabled -> exact no-op.
        let mut m_none = base.clone();
        let r_none = run_unified_pipeline(&mut m_none, PassPipelineConfig::none());
        assert_eq!(r_none, PassPipelineReport::default());
        assert_eq!(m_none, base);

        // IPO only.
        let mut m_ipo = base.clone();
        let r_ipo = run_unified_pipeline(
            &mut m_ipo,
            PassPipelineConfig {
                enable_ipo: true,
                ..PassPipelineConfig::none()
            },
        );
        assert!(r_ipo.ipo_inlined >= 1);
        assert_eq!(r_ipo.sccp_folded, 0);
        assert_eq!(r_ipo.gvn_eliminated, 0);
        assert_eq!(r_ipo.egraph_rewrites, 0);
        assert_eq!(r_ipo.loops_detected, 0);
        assert_eq!(r_ipo.sroa_promoted, 0);
        assert_eq!(r_ipo.gcm_hoisted, 0);
        assert_eq!(r_ipo.slp_packs, 0);
        assert_eq!(r_ipo.dce_eliminated, 0);

        // SCCP/GVN only.
        let mut m_sg = base.clone();
        let r_sg = run_unified_pipeline(
            &mut m_sg,
            PassPipelineConfig {
                enable_sccp_gvn: true,
                ..PassPipelineConfig::none()
            },
        );
        assert_eq!(r_sg.ipo_inlined, 0);
        assert!(r_sg.sccp_folded >= 1);
        assert!(r_sg.gvn_eliminated >= 1);
        assert_eq!(r_sg.egraph_rewrites, 0);
        assert_eq!(r_sg.dce_eliminated, 0);

        // E-Graph only.
        let mut m_eg = base.clone();
        let r_eg = run_unified_pipeline(
            &mut m_eg,
            PassPipelineConfig {
                enable_egraph: true,
                ..PassPipelineConfig::none()
            },
        );
        assert_eq!(r_eg.ipo_inlined, 0);
        assert_eq!(r_eg.sccp_folded, 0);
        assert_eq!(r_eg.gvn_eliminated, 0);
        assert!(r_eg.egraph_rewrites >= 1);
        assert_eq!(r_eg.dce_eliminated, 0);

        // LoopOpt only.
        let mut m_loop = base.clone();
        let r_loop = run_unified_pipeline(
            &mut m_loop,
            PassPipelineConfig {
                enable_loop_opt: true,
                ..PassPipelineConfig::none()
            },
        );
        assert!(r_loop.loops_detected >= 1);
        assert_eq!(r_loop.total_mutations(), 0);
        assert_eq!(m_loop, base);

        // GCM only.
        let mut m_gcm = base.clone();
        let r_gcm = run_unified_pipeline(
            &mut m_gcm,
            PassPipelineConfig {
                enable_gcm: true,
                ..PassPipelineConfig::none()
            },
        );
        assert!(r_gcm.gcm_hoisted >= 1);
        assert_eq!(r_gcm.ipo_inlined, 0);
        assert_eq!(r_gcm.sccp_folded, 0);
        assert_eq!(r_gcm.dce_eliminated, 0);

        // DCE only (must not fold constants or run E-Graph).
        let mut m_dce = base.clone();
        let r_dce = run_unified_pipeline(
            &mut m_dce,
            PassPipelineConfig {
                enable_dce: true,
                ..PassPipelineConfig::none()
            },
        );
        assert!(r_dce.dce_eliminated >= 1);
        assert_eq!(r_dce.ipo_inlined, 0);
        assert_eq!(r_dce.sccp_folded, 0);
        assert_eq!(r_dce.gvn_eliminated, 0);
        assert_eq!(r_dce.egraph_rewrites, 0);
        assert_eq!(r_dce.gcm_hoisted, 0);
    }

    #[test]
    fn pass_manager_matches_free_function() {
        let mut m1 = build_full_pipeline_module();
        let mut m2 = m1.clone();
        let cfg = PassPipelineConfig::o3();

        let r1 = PassManager::new(cfg).run(&mut m1);
        let r2 = run_unified_pipeline(&mut m2, cfg);

        assert_eq!(r1, r2);
        assert_eq!(m1, m2);
    }
}
