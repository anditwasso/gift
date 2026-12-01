#![forbid(unsafe_code)]
//! Maximal-Munch DAG Instruction Selector (`LEA` / Shift-Add / `MADD` fusion)
//! and Critical-Path Latency-Aware List Scheduler for `GPQ-SSA` (`UpqFunctionArena`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use gift_ir::unified_kernel::node_operand_ids;
use gift_ir::upq::{BlockId, NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Selected machine-level operation lowered from one or more `GPQ-SSA` nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineOp {
    /// Fused scaled-index add: `base + index * scale` (`scale` in `{2, 4, 8}`, 1 cycle).
    LeaScaled {
        base: NodeId,
        index: NodeId,
        scale: u8,
    },
    /// Fused multiply-add: `a * b + c` (3 cycles, AArch64 `MADD`).
    Madd {
        a: NodeId,
        b: NodeId,
        c: NodeId,
    },
    ConstInt {
        imm: u64,
    },
    ConstFloat {
        bits: u64,
    },
    ConstBool {
        value: bool,
    },
    Param {
        index: u32,
    },
    /// SSA `Phi` merge pinned at block entry.
    Phi {
        srcs: Vec<NodeId>,
    },
    Add {
        lhs: NodeId,
        rhs: NodeId,
    },
    Sub {
        lhs: NodeId,
        rhs: NodeId,
    },
    Mul {
        lhs: NodeId,
        rhs: NodeId,
    },
    /// Integer division (`signed == true` for `IDivS`, `false` for `IDivU`).
    Div {
        lhs: NodeId,
        rhs: NodeId,
        signed: bool,
    },
    /// Integer remainder (`signed == true` for `IRemS`, `false` for `IRemU`).
    Rem {
        lhs: NodeId,
        rhs: NodeId,
        signed: bool,
    },
    Neg {
        src: NodeId,
    },
    FAdd {
        lhs: NodeId,
        rhs: NodeId,
    },
    FSub {
        lhs: NodeId,
        rhs: NodeId,
    },
    FMul {
        lhs: NodeId,
        rhs: NodeId,
    },
    FDiv {
        lhs: NodeId,
        rhs: NodeId,
    },
    BitAnd {
        lhs: NodeId,
        rhs: NodeId,
    },
    BitOr {
        lhs: NodeId,
        rhs: NodeId,
    },
    BitXor {
        lhs: NodeId,
        rhs: NodeId,
    },
    BitNot {
        src: NodeId,
    },
    Shl {
        lhs: NodeId,
        rhs: NodeId,
    },
    /// Right shift (`arithmetic == true` for `ShrS`, `false` for `ShrU`).
    Shr {
        lhs: NodeId,
        rhs: NodeId,
        arithmetic: bool,
    },
    Cmp {
        lhs: NodeId,
        rhs: NodeId,
        cond: u32,
        is_float: bool,
    },
    Select {
        cond: NodeId,
        on_true: NodeId,
        on_false: NodeId,
    },
    Cast {
        op: OpCode,
        src: NodeId,
    },
    Load {
        addr: NodeId,
        offset: u32,
    },
    Store {
        addr: NodeId,
        val: NodeId,
        offset: u32,
    },
    Fence,
    Call {
        callee: u32,
        args: Vec<NodeId>,
        indirect: bool,
    },
    Branch {
        cond: NodeId,
        true_block: u32,
        false_block: u32,
    },
    Jump {
        target_block: u32,
    },
    Return {
        value: Option<NodeId>,
    },
    Trap {
        code: u32,
    },
    Nop,
    /// Fallback 1-to-1 lowering for remaining `GPQ-SSA` opcodes (ADT, effect, proof, vector).
    Generic {
        op: OpCode,
        operands: Vec<NodeId>,
    },
}

/// Target microarchitecture latency profile for critical-path scheduling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetProfile {
    /// `x86_64` (1c `LEA`, 3c `IMUL`, 4c `Madd`, 4c L1 load, 14c `IDIV`).
    X86_64,
    /// `aarch64` (1c shifted-add, 3c `MUL`/`MADD`, 2c `FADD`, 4c L1 load, 10c `SDIV`).
    AArch64,
    /// `riscv64` (`RV64GC+Zba`: 1c `SH1/2/3ADD`, 4c `MUL`, 5c `Madd`/load/FP, 20c `DIV`).
    RiscV64,
}

impl TargetProfile {
    /// Resolves a canonical architecture identifier (`"x86_64"`, `"aarch64"`, `"riscv64"`).
    #[must_use]
    pub fn from_arch_name(arch: &str) -> Option<Self> {
        match arch {
            "x86_64" | "amd64" => Some(Self::X86_64),
            "aarch64" | "arm64" => Some(Self::AArch64),
            "riscv64" | "rv64" => Some(Self::RiscV64),
            _ => None,
        }
    }
}

/// Latency matrix `[default, x86_64, aarch64, riscv64]` (in cycles) per `MachineOp` class.
const fn op_latency_row(op: &MachineOp) -> [u32; 4] {
    use MachineOp as M;
    match op {
        M::Mul { .. } => [3, 3, 3, 4],
        M::Madd { .. } => [3, 4, 3, 5],
        M::FAdd { .. } | M::FSub { .. } => [3, 3, 2, 5],
        M::FMul { .. } => [4, 4, 3, 5],
        M::Load { .. }
        | M::Generic {
            op: OpCode::VecLoad | OpCode::SliceGet,
            ..
        } => [4, 4, 4, 5],
        M::Fence => [4, 4, 5, 6],
        M::Call { .. } => [5, 5, 4, 5],
        M::Div { .. } | M::Rem { .. } => [14, 14, 10, 20],
        M::FDiv { .. }
        | M::Generic {
            op: OpCode::FRem, ..
        } => [14, 14, 10, 22],
        _ => [1, 1, 1, 1],
    }
}

/// Deterministic default hardware execution latency table (in cycles).
#[must_use]
pub const fn op_latency(op: &MachineOp) -> u32 {
    op_latency_row(op)[0]
}

/// Target-specific hardware execution latency table (in cycles) for
/// `x86_64`, `aarch64`, and `riscv64`.
#[must_use]
pub const fn op_latency_for_target(op: &MachineOp, target: TargetProfile) -> u32 {
    let col = match target {
        TargetProfile::X86_64 => 1,
        TargetProfile::AArch64 => 2,
        TargetProfile::RiscV64 => 3,
    };
    op_latency_row(op)[col]
}

/// Recognized two-node target fusion patterns in `GPQ-SSA` (`UpqFunctionArena`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FusionPattern {
    /// Macro-op fusion of `ICmp` feeding `Branch`.
    CompareBranch,
    /// Immediate displacement folding (`IAdd`/`ISub` with a `ConstInt` operand).
    LeaAddImm,
    /// Scaled shift-add fusion (`Shl` with constant shift feeding `IAdd`).
    ShiftAdd,
    /// Multiply-accumulate fusion (`IMul` feeding `IAdd`).
    MulAdd,
}

/// A selected machine instruction emitted for a basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineInst {
    pub origin: NodeId,
    pub dst: Option<NodeId>,
    pub op: MachineOp,
    pub latency: u32,
}

impl MachineInst {
    /// Constructs a [`MachineInst`] with latency populated from [`op_latency`].
    #[must_use]
    pub const fn new(origin: NodeId, dst: Option<NodeId>, op: MachineOp) -> Self {
        let latency = op_latency(&op);
        Self {
            origin,
            dst,
            op,
            latency,
        }
    }

    /// Constructs a [`MachineInst`] with latency populated from [`op_latency_for_target`].
    #[must_use]
    pub const fn new_for_target(
        origin: NodeId,
        dst: Option<NodeId>,
        op: MachineOp,
        target: TargetProfile,
    ) -> Self {
        let latency = op_latency_for_target(&op, target);
        Self {
            origin,
            dst,
            op,
            latency,
        }
    }

    /// Returns all concrete source virtual registers (`NodeId::is_some`) read by this instruction.
    #[must_use]
    pub fn reads(&self) -> Vec<NodeId> {
        use MachineOp as M;
        let mut out = Vec::new();
        let mut push = |ids: &[NodeId]| out.extend(ids.iter().copied().filter(|id| id.is_some()));
        match &self.op {
            M::Neg { src }
            | M::BitNot { src }
            | M::Cast { src, .. }
            | M::Load { addr: src, .. }
            | M::Branch { cond: src, .. } => push(&[*src]),
            M::LeaScaled {
                base: a, index: b, ..
            }
            | M::Add { lhs: a, rhs: b }
            | M::Sub { lhs: a, rhs: b }
            | M::Mul { lhs: a, rhs: b }
            | M::Div { lhs: a, rhs: b, .. }
            | M::Rem { lhs: a, rhs: b, .. }
            | M::FAdd { lhs: a, rhs: b }
            | M::FSub { lhs: a, rhs: b }
            | M::FMul { lhs: a, rhs: b }
            | M::FDiv { lhs: a, rhs: b }
            | M::BitAnd { lhs: a, rhs: b }
            | M::BitOr { lhs: a, rhs: b }
            | M::BitXor { lhs: a, rhs: b }
            | M::Shl { lhs: a, rhs: b }
            | M::Shr { lhs: a, rhs: b, .. }
            | M::Cmp { lhs: a, rhs: b, .. }
            | M::Store {
                addr: a, val: b, ..
            } => push(&[*a, *b]),
            M::Madd { a, b, c }
            | M::Select {
                cond: a,
                on_true: b,
                on_false: c,
            } => {
                push(&[*a, *b, *c]);
            }
            M::Return { value: Some(v) } => push(&[*v]),
            M::Phi { srcs: xs } | M::Generic { operands: xs, .. } => push(xs),
            M::Call {
                callee,
                args,
                indirect,
            } => {
                if *indirect {
                    push(&[NodeId(*callee)]);
                }
                push(args);
            }
            M::ConstInt { .. }
            | M::ConstFloat { .. }
            | M::ConstBool { .. }
            | M::Param { .. }
            | M::Fence
            | M::Jump { .. }
            | M::Return { value: None }
            | M::Trap { .. }
            | M::Nop => {}
        }
        out
    }

    /// Returns the concrete destination virtual register written by this instruction, if any.
    #[must_use]
    pub const fn writes(&self) -> Option<NodeId> {
        match self.dst {
            Some(id) if id.is_some() => Some(id),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_memory_load(&self) -> bool {
        matches!(
            self.op,
            MachineOp::Load { .. }
                | MachineOp::Generic {
                    op: OpCode::VecLoad | OpCode::SliceGet,
                    ..
                }
        )
    }

    #[must_use]
    pub const fn is_memory_store(&self) -> bool {
        matches!(
            self.op,
            MachineOp::Store { .. }
                | MachineOp::Generic {
                    op: OpCode::VecStore | OpCode::SliceSet | OpCode::MemCopy,
                    ..
                }
        )
    }

    #[must_use]
    pub const fn is_memory_barrier(&self) -> bool {
        match &self.op {
            MachineOp::Fence | MachineOp::Call { .. } => true,
            MachineOp::Generic { op, .. } => {
                !op.is_pure()
                    && !op.is_terminator()
                    && !self.is_memory_load()
                    && !self.is_memory_store()
            }
            _ => false,
        }
    }

    #[must_use]
    pub const fn is_terminator(&self) -> bool {
        match &self.op {
            MachineOp::Branch { .. }
            | MachineOp::Jump { .. }
            | MachineOp::Return { .. }
            | MachineOp::Trap { .. } => true,
            MachineOp::Generic { op, .. } => op.is_terminator(),
            _ => false,
        }
    }

    #[must_use]
    pub const fn is_head_pinned(&self) -> bool {
        matches!(self.op, MachineOp::Param { .. } | MachineOp::Phi { .. })
    }
}

/// Selected machine instructions for a single basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedBlock {
    pub block_id: BlockId,
    pub insts: Vec<MachineInst>,
    pub fused_patterns: usize,
}

/// Complete instruction-selection plan across an [`UpqFunctionArena`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IselPlan {
    pub blocks: Vec<SelectedBlock>,
    pub fused_patterns: usize,
    pub lea_fusions: usize,
    pub madd_fusions: usize,
    pub total_insts: usize,
}

/// Priority-ordered `LeaScaled` fusion tiles rooted at `OpCode::IAdd`:
/// `(mid_op, commutative, &[(imm_val, scale)])`.
const LEA_TILES: &[(OpCode, bool, &[(u64, u8)])] = &[
    (OpCode::IMul, true, &[(2, 2), (4, 4), (8, 8)]),
    (OpCode::Shl, false, &[(1, 2), (2, 4), (3, 8)]),
];

struct TileMatch(MachineOp, usize, Option<usize>, bool);

#[derive(Copy, Clone)]
struct BlockCtx<'a> {
    arena: &'a UpqFunctionArena,
    start: usize,
    end: usize,
    use_counts: &'a [u32],
}

impl BlockCtx<'_> {
    fn live_single_use(
        self,
        id: NodeId,
        consumed: Option<&[bool]>,
        expected_op: Option<OpCode>,
    ) -> Option<usize> {
        if id.is_none() {
            return None;
        }
        let idx = id.index();
        if !(self.start..self.end).contains(&idx)
            || self.use_counts.get(idx).copied().unwrap_or(0) != 1
            || consumed.is_some_and(|c| c[idx - self.start])
        {
            return None;
        }
        let node = self.arena.nodes.get(idx)?;
        let op_ok = expected_op.is_none_or(|op| node.opcode() == Some(op));
        (is_live(node) && op_ok).then_some(idx)
    }

    fn detect_fusions(self, out: &mut Vec<(NodeId, NodeId, FusionPattern)>) {
        let single = |id, op| self.live_single_use(id, None, Some(op)).is_some();
        for idx in self.start..self.end {
            let node = &self.arena.nodes[idx];
            if !is_live(node) {
                continue;
            }
            let (Some(op), Ok(raw_id)) = (node.opcode(), u32::try_from(idx)) else {
                continue;
            };
            let (consumer, lhs, rhs) = (NodeId(raw_id), NodeId(node.a), NodeId(node.b));
            let found = match op {
                OpCode::Branch if single(lhs, OpCode::ICmp) => {
                    Some((lhs, FusionPattern::CompareBranch))
                }
                OpCode::IAdd => [lhs, rhs]
                    .into_iter()
                    .find(|&c| {
                        single(c, OpCode::Shl)
                            && self
                                .arena
                                .node(c)
                                .is_some_and(|s| is_live_const_int(self.arena, NodeId(s.b)))
                    })
                    .map(|c| (c, FusionPattern::ShiftAdd))
                    .or_else(|| {
                        [lhs, rhs]
                            .into_iter()
                            .find(|&c| single(c, OpCode::IMul))
                            .map(|c| (c, FusionPattern::MulAdd))
                    })
                    .or_else(|| {
                        [rhs, lhs]
                            .into_iter()
                            .find(|&c| is_live_const_int(self.arena, c))
                            .map(|c| (c, FusionPattern::LeaAddImm))
                    }),
                OpCode::ISub if is_live_const_int(self.arena, rhs) => {
                    Some((rhs, FusionPattern::LeaAddImm))
                }
                _ => None,
            };
            if let Some((prod, pat)) = found {
                out.push((prod, consumer, pat));
            }
        }
    }

    fn try_match_iadd_tile(self, add_node: &UpqNode, consumed: &[bool]) -> Option<TileMatch> {
        let (lhs, rhs) = (NodeId(add_node.a), NodeId(add_node.b));
        let add_pairs = [(lhs, rhs), (rhs, lhs)];
        for &(mid_op, commutative, scale_map) in LEA_TILES {
            for (cand, other) in add_pairs {
                let Some(mid_idx) = self.live_single_use(cand, Some(consumed), Some(mid_op)) else {
                    continue;
                };
                let mid = &self.arena.nodes[mid_idx];
                let mid_pairs = [
                    (NodeId(mid.a), NodeId(mid.b)),
                    (NodeId(mid.b), NodeId(mid.a)),
                ];
                let active = if commutative {
                    &mid_pairs[..]
                } else {
                    &mid_pairs[..1]
                };
                for &(index, const_id) in active {
                    if let Some(&(_, scale)) = self
                        .arena
                        .node(const_id)
                        .and_then(const_int_value)
                        .and_then(|v| scale_map.iter().find(|&&(k, _)| k == v))
                    {
                        let abs_c = self.live_single_use(const_id, Some(consumed), None);
                        return Some(TileMatch(
                            MachineOp::LeaScaled {
                                base: other,
                                index,
                                scale,
                            },
                            mid_idx,
                            abs_c,
                            true,
                        ));
                    }
                }
            }
        }
        for (cand, other) in add_pairs {
            if let Some(mid_idx) = self.live_single_use(cand, Some(consumed), Some(OpCode::IMul)) {
                let mid = &self.arena.nodes[mid_idx];
                return Some(TileMatch(
                    MachineOp::Madd {
                        a: NodeId(mid.a),
                        b: NodeId(mid.b),
                        c: other,
                    },
                    mid_idx,
                    None,
                    false,
                ));
            }
        }
        None
    }

    fn select_block(self, block_id: BlockId) -> (SelectedBlock, usize, usize) {
        let len = self.end.saturating_sub(self.start);
        let mut consumed = vec![false; len];
        let mut rev_insts = Vec::with_capacity(len);
        let (mut lea_fusions, mut madd_fusions) = (0usize, 0usize);

        for idx in (self.start..self.end).rev() {
            if consumed[idx - self.start] {
                continue;
            }
            let node = &self.arena.nodes[idx];
            if !is_live(node) {
                continue;
            }
            let (Some(op), Ok(raw_id)) = (node.opcode(), u32::try_from(idx)) else {
                continue;
            };
            let origin = NodeId(raw_id);
            if op == OpCode::IAdd
                && let Some(TileMatch(mach_op, mid_idx, abs_c, is_lea)) =
                    self.try_match_iadd_tile(node, &consumed)
            {
                consumed[mid_idx - self.start] = true;
                if let Some(c_idx) = abs_c {
                    consumed[c_idx - self.start] = true;
                }
                if is_lea {
                    lea_fusions += 1;
                } else {
                    madd_fusions += 1;
                }
                rev_insts.push(MachineInst::new(origin, Some(origin), mach_op));
                continue;
            }
            let dst = produces_value(op).then_some(origin);
            rev_insts.push(MachineInst::new(
                origin,
                dst,
                lower_single_node(self.arena, node, op),
            ));
        }
        rev_insts.reverse();
        let block = SelectedBlock {
            block_id,
            insts: rev_insts,
            fused_patterns: lea_fusions + madd_fusions,
        };
        (block, lea_fusions, madd_fusions)
    }
}

fn for_each_block_span(arena: &UpqFunctionArena, mut f: impl FnMut(BlockId, BlockCtx<'_>)) {
    let num_nodes = arena.nodes.len();
    if num_nodes == 0 {
        return;
    }
    let use_counts = compute_global_use_counts(arena);
    if arena.block_spans.is_empty() {
        f(
            BlockId(0),
            BlockCtx {
                arena,
                start: 0,
                end: num_nodes,
                use_counts: &use_counts,
            },
        );
        return;
    }
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let start = span.node_start as usize;
        if let (Ok(raw_id), Some(end)) = (
            u32::try_from(b_idx),
            start.checked_add(span.node_len as usize),
        ) && end <= num_nodes
        {
            f(
                BlockId(raw_id),
                BlockCtx {
                    arena,
                    start,
                    end,
                    use_counts: &use_counts,
                },
            );
        }
    }
}

/// Recognizes two-node target fusion patterns across `arena` in deterministic
/// block-and-node order: `(producer, consumer, pattern)`.
#[must_use]
pub fn detect_fusion_patterns(arena: &UpqFunctionArena) -> Vec<(NodeId, NodeId, FusionPattern)> {
    let mut out = Vec::new();
    for_each_block_span(arena, |_, ctx| ctx.detect_fusions(&mut out));
    out
}

/// Runs Maximal-Munch pattern-fusing instruction selection over `arena`.
#[must_use]
pub fn select_instructions(arena: &UpqFunctionArena) -> IselPlan {
    let mut plan = IselPlan::default();
    for_each_block_span(arena, |block_id, ctx| {
        let (block, lea, madd) = ctx.select_block(block_id);
        plan.fused_patterns += block.fused_patterns;
        plan.lea_fusions += lea;
        plan.madd_fusions += madd;
        plan.total_insts += block.insts.len();
        plan.blocks.push(block);
    });
    plan
}

const fn is_live(node: &UpqNode) -> bool {
    (node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0
}

fn is_live_const_int(arena: &UpqFunctionArena, id: NodeId) -> bool {
    arena
        .node(id)
        .is_some_and(|n| is_live(n) && const_int_value(n).is_some())
}

const fn const_int_value(node: &UpqNode) -> Option<u64> {
    if !matches!(node.opcode(), Some(OpCode::ConstInt)) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Imm64 => node.imm64(),
        OperandEnc::Inline3 => Some(node.a as u64),
        OperandEnc::ExtSlice | OperandEnc::VecDesc => None,
    }
}

fn lower_single_node(arena: &UpqFunctionArena, node: &UpqNode, op: OpCode) -> MachineOp {
    use {MachineOp as M, OpCode as O};
    let (a, b, c) = (NodeId(node.a), NodeId(node.b), NodeId(node.c));
    match op {
        O::ConstInt => M::ConstInt {
            imm: const_int_value(node).unwrap_or(u64::from(node.a)),
        },
        O::ConstFloat => M::ConstFloat {
            bits: node.imm64().unwrap_or(u64::from(node.a)),
        },
        O::ConstBool => M::ConstBool { value: node.a != 0 },
        O::Param => M::Param { index: node.a },
        O::Phi => M::Phi {
            srcs: extract_phi_srcs(arena, node),
        },
        O::IAdd => M::Add { lhs: a, rhs: b },
        O::ISub => M::Sub { lhs: a, rhs: b },
        O::IMul => M::Mul { lhs: a, rhs: b },
        O::IDivS | O::IDivU => M::Div {
            lhs: a,
            rhs: b,
            signed: op == O::IDivS,
        },
        O::IRemS | O::IRemU => M::Rem {
            lhs: a,
            rhs: b,
            signed: op == O::IRemS,
        },
        O::INeg | O::FNeg => M::Neg { src: a },
        O::FAdd => M::FAdd { lhs: a, rhs: b },
        O::FSub => M::FSub { lhs: a, rhs: b },
        O::FMul => M::FMul { lhs: a, rhs: b },
        O::FDiv => M::FDiv { lhs: a, rhs: b },
        O::BitAnd => M::BitAnd { lhs: a, rhs: b },
        O::BitOr => M::BitOr { lhs: a, rhs: b },
        O::BitXor => M::BitXor { lhs: a, rhs: b },
        O::BitNot => M::BitNot { src: a },
        O::Shl => M::Shl { lhs: a, rhs: b },
        O::ShrU | O::ShrS => M::Shr {
            lhs: a,
            rhs: b,
            arithmetic: op == O::ShrS,
        },
        O::ICmp | O::FCmp => M::Cmp {
            lhs: a,
            rhs: b,
            cond: node.c,
            is_float: op == O::FCmp,
        },
        O::Select | O::CtSelect => M::Select {
            cond: a,
            on_true: b,
            on_false: c,
        },
        O::SExt | O::ZExt | O::Trunc | O::BitCast | O::IntToFloat | O::FloatToInt => {
            M::Cast { op, src: a }
        }
        O::Load => M::Load {
            addr: a,
            offset: node.b,
        },
        O::Store => M::Store {
            addr: a,
            val: b,
            offset: node.c,
        },
        O::Fence => M::Fence,
        O::Call | O::TailCall | O::CallIndirect => {
            let indirect = op == O::CallIndirect;
            let (callee, args) = extract_call_operands(arena, node, indirect);
            M::Call {
                callee,
                args,
                indirect,
            }
        }
        O::Branch => M::Branch {
            cond: a,
            true_block: node.b,
            false_block: node.c,
        },
        O::Jump => M::Jump {
            target_block: node.a,
        },
        O::Return => M::Return {
            value: a.is_some().then_some(a),
        },
        O::Trap | O::Unreachable => M::Trap { code: node.a },
        O::Nop => M::Nop,
        _ => M::Generic {
            op,
            operands: extract_generic_operands(arena, node),
        },
    }
}

const fn produces_value(op: OpCode) -> bool {
    use OpCode as O;
    !matches!(
        op,
        O::Nop
            | O::Jump
            | O::Branch
            | O::Switch
            | O::Return
            | O::TailCall
            | O::Trap
            | O::Unreachable
            | O::Store
            | O::EndLoan
            | O::Drop
            | O::MemCopy
            | O::Fence
            | O::SliceSet
            | O::EffAbort
            | O::EvidencePush
            | O::EvidencePop
            | O::EpochBarrier
            | O::Assert
            | O::Assume
            | O::CostTick
            | O::PotentialShift
            | O::VecStore
    )
}

fn collect_valid_nodes(raw: &[u32]) -> Vec<NodeId> {
    raw.iter()
        .copied()
        .map(NodeId)
        .filter(|id| id.is_some())
        .collect()
}

fn extract_phi_srcs(arena: &UpqFunctionArena, node: &UpqNode) -> Vec<NodeId> {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => arena
            .ext_slice(node.a, node.b)
            .map(|slice| {
                slice
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| NodeId(pair[1]))
                    .filter(|id| id.is_some())
                    .collect()
            })
            .unwrap_or_default(),
        OperandEnc::Inline3 => collect_valid_nodes(&[node.a, node.b, node.c]),
        OperandEnc::Imm64 | OperandEnc::VecDesc => Vec::new(),
    }
}

fn extract_call_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    indirect: bool,
) -> (u32, Vec<NodeId>) {
    match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => match arena.ext_slice(node.a, node.b) {
            Some(slice) if indirect => slice
                .split_first()
                .map_or((node.c, Vec::new()), |(&first, rest)| {
                    (first, collect_valid_nodes(rest))
                }),
            Some(slice) => (node.c, collect_valid_nodes(slice)),
            None => (node.c, Vec::new()),
        },
        OperandEnc::Inline3 => (node.a, collect_valid_nodes(&[node.b, node.c])),
        OperandEnc::Imm64 | OperandEnc::VecDesc => (node.a, Vec::new()),
    }
}

fn extract_generic_operands(arena: &UpqFunctionArena, node: &UpqNode) -> Vec<NodeId> {
    let mut raw = Vec::new();
    node_operand_ids(arena, node, &mut raw);
    raw.into_iter()
        .map(NodeId)
        .filter(|id| id.is_some() && id.index() < arena.nodes.len())
        .collect()
}

fn compute_global_use_counts(arena: &UpqFunctionArena) -> Vec<u32> {
    let n = arena.nodes.len();
    let mut counts = vec![0u32; n];
    let mut scratch = Vec::with_capacity(8);
    for node in &arena.nodes {
        if !is_live(node) {
            continue;
        }
        node_operand_ids(arena, node, &mut scratch);
        for &raw in &scratch {
            let id = NodeId(raw);
            if id.is_some() && id.index() < n {
                counts[id.index()] = counts[id.index()].saturating_add(1);
            }
        }
    }
    counts
}

/// Intra-block dependency DAG (`u -> v` means instruction `u` must precede `v`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencyDag {
    pub succs: Vec<Vec<usize>>,
    pub preds: Vec<Vec<usize>>,
    pub edge_count: usize,
}

/// Builds the intra-block RAW / WAR / WAW + memory-ordering + control-pinning DAG.
#[must_use]
pub fn build_dependency_dag(insts: &[MachineInst]) -> DependencyDag {
    let n = insts.len();
    let mut succ_sets = vec![BTreeSet::new(); n];
    let mut add_edge = |u: usize, v: usize| {
        if u < v && v < n {
            succ_sets[u].insert(v);
        }
    };

    let mut last_writer: BTreeMap<NodeId, usize> = BTreeMap::new();
    let mut readers_since_write: BTreeMap<NodeId, Vec<usize>> = BTreeMap::new();
    let (mut last_store, mut last_barrier, mut last_head_pinned) = (None, None, None);
    let mut loads_since_store: Vec<usize> = Vec::new();

    for (idx, inst) in insts.iter().enumerate() {
        if inst.is_head_pinned() {
            if let Some(prev) = last_head_pinned {
                add_edge(prev, idx);
            }
            last_head_pinned = Some(idx);
        } else if let Some(head) = last_head_pinned {
            add_edge(head, idx);
        }
        if inst.is_terminator() {
            for prev in 0..idx {
                add_edge(prev, idx);
            }
        }

        for r in inst.reads() {
            if let Some(&w) = last_writer.get(&r) {
                add_edge(w, idx);
            }
            readers_since_write.entry(r).or_default().push(idx);
        }
        if let Some(w_reg) = inst.writes() {
            if let Some(prev_w) = last_writer.insert(w_reg, idx) {
                add_edge(prev_w, idx);
            }
            if let Some(readers) = readers_since_write.remove(&w_reg) {
                for r_idx in readers {
                    add_edge(r_idx, idx);
                }
            }
        }

        let (is_bar, is_st, is_ld) = (
            inst.is_memory_barrier(),
            inst.is_memory_store(),
            inst.is_memory_load(),
        );
        if is_bar || is_st || is_ld {
            if let Some(b) = last_barrier {
                add_edge(b, idx);
            }
            if let Some(s) = last_store {
                add_edge(s, idx);
            }
            if is_bar || is_st {
                for l in loads_since_store.drain(..) {
                    add_edge(l, idx);
                }
                if is_bar {
                    last_barrier = Some(idx);
                    last_store = None;
                } else {
                    last_store = Some(idx);
                }
            } else {
                loads_since_store.push(idx);
            }
        }
    }

    let (mut succs, mut preds, mut edge_count) = (Vec::with_capacity(n), vec![Vec::new(); n], 0);
    for (u, set) in succ_sets.into_iter().enumerate() {
        edge_count += set.len();
        for &v in &set {
            preds[v].push(u);
        }
        succs.push(set.into_iter().collect());
    }
    DependencyDag {
        succs,
        preds,
        edge_count,
    }
}

fn compute_heights_with(
    insts: &[MachineInst],
    dag: &DependencyDag,
    lat: impl Fn(&MachineInst) -> u32,
) -> Vec<u32> {
    let n = insts.len();
    let mut heights = vec![0u32; n];
    for u in (0..n).rev() {
        let max_succ = dag.succs[u].iter().map(|&v| heights[v]).max().unwrap_or(0);
        heights[u] = lat(&insts[u]).saturating_add(max_succ);
    }
    heights
}

/// Computes bottom-up critical-path heights using `inst.latency`.
#[must_use]
pub fn compute_critical_path_heights(insts: &[MachineInst], dag: &DependencyDag) -> Vec<u32> {
    compute_heights_with(insts, dag, |i| i.latency)
}

/// Computes bottom-up critical-path heights using [`op_latency_for_target`].
#[must_use]
pub fn compute_critical_path_heights_for_target(
    insts: &[MachineInst],
    dag: &DependencyDag,
    target: TargetProfile,
) -> Vec<u32> {
    compute_heights_with(insts, dag, |i| op_latency_for_target(&i.op, target))
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
struct ReadyEntry {
    height: u32,
    orig_idx: usize,
}

impl Ord for ReadyEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.height
            .cmp(&other.height)
            .then_with(|| other.orig_idx.cmp(&self.orig_idx))
    }
}

impl PartialOrd for ReadyEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Result of critical-path latency-aware list scheduling on a single basic block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleResult {
    pub scheduled: Vec<MachineInst>,
    pub order: Vec<usize>,
    pub heights: Vec<u32>,
    pub critical_path_cycles: u32,
    pub original_cycles: u32,
    pub scheduled_cycles: u32,
    pub dependency_edges: usize,
    pub soundness_verified: bool,
}

/// Runs deterministic Critical-Path Latency-Aware List Scheduling on `insts`,
/// picking ready instructions by maximum `(height, -orig_idx)` and verifying soundness.
#[must_use]
pub fn schedule_block_list(insts: &[MachineInst]) -> ScheduleResult {
    let n = insts.len();
    if n == 0 {
        return ScheduleResult {
            scheduled: Vec::new(),
            order: Vec::new(),
            heights: Vec::new(),
            critical_path_cycles: 0,
            original_cycles: 0,
            scheduled_cycles: 0,
            dependency_edges: 0,
            soundness_verified: true,
        };
    }

    let dag = build_dependency_dag(insts);
    let heights = compute_critical_path_heights(insts, &dag);
    let critical_path_cycles = heights.iter().copied().max().unwrap_or(0);
    let mut remaining_preds: Vec<usize> = dag.preds.iter().map(Vec::len).collect();
    let mut ready: BinaryHeap<ReadyEntry> = remaining_preds
        .iter()
        .enumerate()
        .filter(|&(_, &deg)| deg == 0)
        .map(|(u, _)| ReadyEntry {
            height: heights[u],
            orig_idx: u,
        })
        .collect();

    let (mut order, mut scheduled) = (Vec::with_capacity(n), Vec::with_capacity(n));
    while let Some(ReadyEntry { orig_idx: u, .. }) = ready.pop() {
        order.push(u);
        scheduled.push(insts[u].clone());
        for &v in &dag.succs[u] {
            remaining_preds[v] -= 1;
            if remaining_preds[v] == 0 {
                ready.push(ReadyEntry {
                    height: heights[v],
                    orig_idx: v,
                });
            }
        }
    }

    let identity_order: Vec<usize> = (0..n).collect();
    ScheduleResult {
        scheduled,
        original_cycles: estimate_makespan(insts, &dag, &identity_order),
        scheduled_cycles: estimate_makespan(insts, &dag, &order),
        soundness_verified: verify_schedule_soundness_with_dag(n, &dag, &order),
        order,
        heights,
        critical_path_cycles,
        dependency_edges: dag.edge_count,
    }
}

/// Runs deterministic Critical-Path Latency-Aware List Scheduling on `insts`
/// using target-specific latencies from [`op_latency_for_target`].
#[must_use]
pub fn schedule_block_list_for_target(
    insts: &[MachineInst],
    target: TargetProfile,
) -> ScheduleResult {
    let tuned: Vec<MachineInst> = insts
        .iter()
        .cloned()
        .map(|mut inst| {
            inst.latency = op_latency_for_target(&inst.op, target);
            inst
        })
        .collect();
    schedule_block_list(&tuned)
}

/// Verifies that `order` is an exact permutation of `0..insts.len()` and respects
/// every RAW, WAR, WAW, memory-ordering, and control-pinning dependency edge.
#[must_use]
pub fn verify_schedule_soundness(insts: &[MachineInst], order: &[usize]) -> bool {
    let dag = build_dependency_dag(insts);
    verify_schedule_soundness_with_dag(insts.len(), &dag, order)
}

fn verify_schedule_soundness_with_dag(n: usize, dag: &DependencyDag, order: &[usize]) -> bool {
    if order.len() != n {
        return false;
    }
    let mut pos = vec![usize::MAX; n];
    for (slot, &u) in order.iter().enumerate() {
        if u >= n || pos[u] != usize::MAX {
            return false;
        }
        pos[u] = slot;
    }
    dag.succs
        .iter()
        .enumerate()
        .all(|(u, succs)| succs.iter().all(|&v| pos[u] < pos[v]))
}

fn estimate_makespan(insts: &[MachineInst], dag: &DependencyDag, order: &[usize]) -> u32 {
    let n = insts.len();
    if n == 0 {
        return 0;
    }
    let (mut issue_cycle, mut current_cycle, mut max_finish) = (vec![0u32; n], 0u32, 0u32);
    for (slot, &u) in order.iter().enumerate() {
        let min_issue = if slot == 0 {
            0
        } else {
            current_cycle.saturating_add(1)
        };
        let earliest = dag.preds[u]
            .iter()
            .map(|&p| issue_cycle[p].saturating_add(insts[p].latency))
            .fold(min_issue, u32::max);
        issue_cycle[u] = earliest;
        current_cycle = earliest;
        max_finish = max_finish.max(earliest.saturating_add(insts[u].latency));
    }
    max_finish
}

/// Runs Maximal-Munch instruction selection followed by Critical-Path list scheduling.
#[must_use]
pub fn select_and_schedule(arena: &UpqFunctionArena) -> (IselPlan, Vec<ScheduleResult>) {
    let plan = select_instructions(arena);
    let schedules = plan
        .blocks
        .iter()
        .map(|b| schedule_block_list(&b.insts))
        .collect();
    (plan, schedules)
}

/// Runs Maximal-Munch instruction selection followed by target-tuned Critical-Path list scheduling.
#[must_use]
pub fn select_and_schedule_for_target(
    arena: &UpqFunctionArena,
    target: TargetProfile,
) -> (IselPlan, Vec<ScheduleResult>) {
    let plan = select_instructions(arena);
    let schedules = plan
        .blocks
        .iter()
        .map(|b| schedule_block_list_for_target(&b.insts, target))
        .collect();
    (plan, schedules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{BlockSpan, MultGrade, NodeMeta, TypeId, UnwindTier, ZoneTag};

    fn push_op(arena: &mut UpqFunctionArena, op: OpCode, a: u32, b: u32, c: u32) -> NodeId {
        let meta = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        arena.push_node(
            UpqNode::new(op, meta, NodeFlags::EMPTY, a, b, c),
            TypeId::UNIT,
            DebugSpan::default(),
        )
    }

    fn push_bin(arena: &mut UpqFunctionArena, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
        push_op(arena, op, a.raw(), b.raw(), 0)
    }

    fn push_params<const N: usize>(arena: &mut UpqFunctionArena) -> [NodeId; N] {
        std::array::from_fn(|i| push_op(arena, OpCode::Param, i as u32, 0, 0))
    }

    fn push_const_int(arena: &mut UpqFunctionArena, imm: u64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            imm,
            0,
        );
        arena.push_node(node, TypeId::UNIT, DebugSpan::default())
    }

    fn seal_block(arena: &mut UpqFunctionArena) {
        arena.push_block(BlockSpan::new(0, arena.nodes.len() as u32));
    }

    fn mi(origin: u32, writes: bool, op: MachineOp) -> MachineInst {
        let id = NodeId(origin);
        MachineInst::new(id, writes.then_some(id), op)
    }

    fn pos_of(order: &[usize], idx: usize) -> usize {
        order.iter().position(|&x| x == idx).unwrap()
    }

    fn assert_lea_fusion(fn_id: u32, mid_op: OpCode, swap_add: bool, cases: &[(u64, u8)]) {
        for &(imm, scale) in cases {
            let mut arena = UpqFunctionArena::new(u64::from(fn_id), 1);
            let [x, y] = push_params(&mut arena);
            let k = push_const_int(&mut arena, imm);
            let mid = push_bin(&mut arena, mid_op, x, k);
            let add = if swap_add {
                push_bin(&mut arena, OpCode::IAdd, y, mid)
            } else {
                push_bin(&mut arena, OpCode::IAdd, mid, y)
            };
            push_op(&mut arena, OpCode::Return, add.raw(), 0, 0);
            seal_block(&mut arena);

            let plan = select_instructions(&arena);
            assert_eq!(
                (
                    plan.fused_patterns,
                    plan.lea_fusions,
                    plan.madd_fusions,
                    plan.blocks.len()
                ),
                (1, 1, 0, 1)
            );
            let insts = &plan.blocks[0].insts;
            let lea = insts
                .iter()
                .find(|i| matches!(i.op, MachineOp::LeaScaled { .. }))
                .expect("LeaScaled");
            assert_eq!((lea.origin, lea.latency), (add, 1));
            assert_eq!(
                lea.op,
                MachineOp::LeaScaled {
                    base: y,
                    index: x,
                    scale
                }
            );
            assert!(!insts.iter().any(|i| matches!(
                i.op,
                MachineOp::Mul { .. } | MachineOp::Shl { .. } | MachineOp::ConstInt { .. }
            )));
        }
    }

    #[test]
    fn fuses_imul_scale_2_4_8_into_lea_scaled() {
        assert_lea_fusion(1, OpCode::IMul, false, &[(2, 2), (4, 4), (8, 8)]);
    }

    #[test]
    fn fuses_shl_1_2_3_into_lea_scaled() {
        assert_lea_fusion(2, OpCode::Shl, true, &[(1, 2), (2, 4), (3, 8)]);
    }

    #[test]
    fn fuses_imul_add_into_madd_and_respects_single_use() {
        let mut arena = UpqFunctionArena::new(3, 1);
        let [a, b, c] = push_params(&mut arena);
        let mul = push_bin(&mut arena, OpCode::IMul, a, b);
        let add = push_bin(&mut arena, OpCode::IAdd, mul, c);
        push_op(&mut arena, OpCode::Return, add.raw(), 0, 0);
        seal_block(&mut arena);

        let plan = select_instructions(&arena);
        assert_eq!(
            (plan.fused_patterns, plan.madd_fusions, plan.lea_fusions),
            (1, 1, 0)
        );
        let insts = &plan.blocks[0].insts;
        let madd = insts
            .iter()
            .find(|i| matches!(i.op, MachineOp::Madd { .. }))
            .expect("Madd");
        assert_eq!((madd.latency, &madd.op), (3, &MachineOp::Madd { a, b, c }));
        assert!(!insts.iter().any(|i| matches!(i.op, MachineOp::Mul { .. })));

        let mut multi = UpqFunctionArena::new(4, 1);
        let [a2, b2, c2] = push_params(&mut multi);
        let mul2 = push_bin(&mut multi, OpCode::IMul, a2, b2);
        let add1 = push_bin(&mut multi, OpCode::IAdd, mul2, c2);
        let add2 = push_bin(&mut multi, OpCode::IAdd, add1, mul2);
        push_op(&mut multi, OpCode::Return, add2.raw(), 0, 0);
        seal_block(&mut multi);

        let multi_plan = select_instructions(&multi);
        assert_eq!(multi_plan.fused_patterns, 0);
        assert!(
            multi_plan.blocks[0]
                .insts
                .iter()
                .any(|i| matches!(i.op, MachineOp::Mul { .. }))
        );
    }

    #[test]
    fn critical_path_scheduler_hoists_high_latency_load_and_mul() {
        let (r0, r1, r2, r3) = (NodeId(0), NodeId(1), NodeId(2), NodeId(3));
        let (r10, r11, r12, r13) = (NodeId(10), NodeId(11), NodeId(12), NodeId(13));
        let insts = vec![
            mi(10, true, MachineOp::Add { lhs: r0, rhs: r1 }),
            mi(
                11,
                true,
                MachineOp::Load {
                    addr: r2,
                    offset: 0,
                },
            ),
            mi(12, true, MachineOp::Mul { lhs: r11, rhs: r3 }),
            mi(13, true, MachineOp::Add { lhs: r10, rhs: r12 }),
            mi(14, false, MachineOp::Return { value: Some(r13) }),
        ];

        let res = schedule_block_list(&insts);
        assert!(res.soundness_verified && verify_schedule_soundness(&insts, &res.order));
        assert_eq!(
            (res.heights, res.critical_path_cycles),
            (vec![3, 9, 5, 2, 1], 9)
        );
        assert_eq!((res.order[0], pos_of(&res.order, 4)), (1, 4));
        assert!(
            pos_of(&res.order, 1) < pos_of(&res.order, 2)
                && pos_of(&res.order, 2) < pos_of(&res.order, 3)
        );
        assert!(res.scheduled_cycles < res.original_cycles);
    }

    #[test]
    fn scheduler_preserves_memory_raw_war_waw_and_detects_violations() {
        let (addr, v1, v2) = (NodeId(0), NodeId(1), NodeId(2));
        let insts = vec![
            mi(
                20,
                false,
                MachineOp::Store {
                    addr,
                    val: v1,
                    offset: 0,
                },
            ),
            mi(10, true, MachineOp::Load { addr, offset: 0 }),
            mi(
                21,
                false,
                MachineOp::Store {
                    addr,
                    val: v2,
                    offset: 0,
                },
            ),
            mi(12, true, MachineOp::Load { addr, offset: 0 }),
            mi(
                11,
                true,
                MachineOp::Div {
                    lhs: v1,
                    rhs: v2,
                    signed: true,
                },
            ),
        ];

        let res = schedule_block_list(&insts);
        assert!(res.soundness_verified && verify_schedule_soundness(&insts, &res.order));
        assert_eq!(res.order[0], 4);
        assert!(pos_of(&res.order, 0) < pos_of(&res.order, 1));
        assert!(pos_of(&res.order, 1) < pos_of(&res.order, 2));
        assert!(pos_of(&res.order, 2) < pos_of(&res.order, 3));
        assert!(!verify_schedule_soundness(&insts, &[4, 1, 0, 2, 3]));
    }

    #[test]
    fn end_to_end_select_and_schedule_deterministic() {
        let mut arena = UpqFunctionArena::new(42, 1);
        let [p0, p1, p2] = push_params(&mut arena);
        let c8 = push_const_int(&mut arena, 8);
        let scaled = push_bin(&mut arena, OpCode::IMul, p1, c8);
        let addr = push_bin(&mut arena, OpCode::IAdd, scaled, p0);
        let loaded = push_op(&mut arena, OpCode::Load, addr.raw(), 0, 0);
        let prod = push_bin(&mut arena, OpCode::IMul, loaded, p2);
        let res_val = push_bin(&mut arena, OpCode::IAdd, prod, p1);
        push_op(&mut arena, OpCode::Return, res_val.raw(), 0, 0);
        seal_block(&mut arena);

        let (plan_a, sched_a) = select_and_schedule(&arena);
        let (plan_b, sched_b) = select_and_schedule(&arena);
        assert_eq!((&plan_a, &sched_a), (&plan_b, &sched_b));
        assert_eq!(
            (
                plan_a.lea_fusions,
                plan_a.madd_fusions,
                plan_a.fused_patterns
            ),
            (1, 1, 2)
        );
        assert_eq!(sched_a.len(), 1);
        assert!(sched_a[0].soundness_verified);
    }

    #[test]
    fn detects_compare_branch_fusion_deterministically() {
        let mut arena = UpqFunctionArena::new(100, 1);
        let [x, y] = push_params(&mut arena);
        let cmp = push_bin(&mut arena, OpCode::ICmp, x, y);
        let br = push_op(&mut arena, OpCode::Branch, cmp.raw(), 1, 2);
        seal_block(&mut arena);

        let first = detect_fusion_patterns(&arena);
        assert_eq!(first, detect_fusion_patterns(&arena));
        assert_eq!(first, vec![(cmp, br, FusionPattern::CompareBranch)]);

        let mut shared = UpqFunctionArena::new(101, 1);
        let [sx, sy] = push_params(&mut shared);
        let scmp = push_bin(&mut shared, OpCode::ICmp, sx, sy);
        let _sel = push_op(&mut shared, OpCode::Select, scmp.raw(), sx.raw(), sy.raw());
        let _sbr = push_op(&mut shared, OpCode::Branch, scmp.raw(), 1, 2);
        seal_block(&mut shared);
        assert!(detect_fusion_patterns(&shared).is_empty());
    }

    #[test]
    fn detects_lea_add_imm_shift_add_and_mul_add_deterministically() {
        let mut arena = UpqFunctionArena::new(102, 1);
        let [x, y] = push_params(&mut arena);
        let c16 = push_const_int(&mut arena, 16);
        let c2 = push_const_int(&mut arena, 2);
        let add_imm = push_bin(&mut arena, OpCode::IAdd, x, c16);
        let sub_imm = push_bin(&mut arena, OpCode::ISub, add_imm, c16);
        let shl = push_bin(&mut arena, OpCode::Shl, y, c2);
        let shift_add = push_bin(&mut arena, OpCode::IAdd, sub_imm, shl);
        let mul = push_bin(&mut arena, OpCode::IMul, x, y);
        let mul_add = push_bin(&mut arena, OpCode::IAdd, mul, shift_add);
        push_op(&mut arena, OpCode::Return, mul_add.raw(), 0, 0);
        seal_block(&mut arena);

        let first = detect_fusion_patterns(&arena);
        assert_eq!(first, detect_fusion_patterns(&arena));
        assert_eq!(
            first,
            vec![
                (c16, add_imm, FusionPattern::LeaAddImm),
                (c16, sub_imm, FusionPattern::LeaAddImm),
                (shl, shift_add, FusionPattern::ShiftAdd),
                (mul, mul_add, FusionPattern::MulAdd),
            ]
        );
    }

    #[test]
    fn target_latency_profiles_tune_critical_path_scheduler() {
        assert_eq!(
            TargetProfile::from_arch_name("x86_64"),
            Some(TargetProfile::X86_64)
        );
        assert_eq!(
            TargetProfile::from_arch_name("aarch64"),
            Some(TargetProfile::AArch64)
        );
        assert_eq!(
            TargetProfile::from_arch_name("riscv64"),
            Some(TargetProfile::RiscV64)
        );
        assert_eq!(TargetProfile::from_arch_name("unknown"), None);

        let (r0, r1, r2, r10, r11) = (NodeId(0), NodeId(1), NodeId(2), NodeId(10), NodeId(11));
        let insts = vec![
            mi(
                10,
                true,
                MachineOp::Madd {
                    a: r0,
                    b: r1,
                    c: r2,
                },
            ),
            mi(
                11,
                true,
                MachineOp::Div {
                    lhs: r10,
                    rhs: r1,
                    signed: true,
                },
            ),
            mi(
                12,
                true,
                MachineOp::Load {
                    addr: r2,
                    offset: 0,
                },
            ),
            mi(13, false, MachineOp::Return { value: Some(r11) }),
        ];

        let dag = build_dependency_dag(&insts);
        for (target, expected_h, expected_cp) in [
            (TargetProfile::AArch64, vec![14, 11, 5, 1], 14),
            (TargetProfile::X86_64, vec![19, 15, 5, 1], 19),
            (TargetProfile::RiscV64, vec![26, 21, 6, 1], 26),
        ] {
            assert_eq!(
                compute_critical_path_heights_for_target(&insts, &dag, target),
                expected_h
            );
            let res = schedule_block_list_for_target(&insts, target);
            assert!(res.soundness_verified && verify_schedule_soundness(&insts, &res.order));
            assert_eq!(res.critical_path_cycles, expected_cp);
        }

        let mut arena = UpqFunctionArena::new(103, 1);
        let [p0, p1] = push_params(&mut arena);
        let div = push_bin(&mut arena, OpCode::IDivS, p0, p1);
        push_op(&mut arena, OpCode::Return, div.raw(), 0, 0);
        seal_block(&mut arena);
        let (_plan, rv_sched) = select_and_schedule_for_target(&arena, TargetProfile::RiscV64);
        assert_eq!(rv_sched.len(), 1);
        assert!(rv_sched[0].soundness_verified);
        assert_eq!(rv_sched[0].critical_path_cycles, 23);
    }
}
