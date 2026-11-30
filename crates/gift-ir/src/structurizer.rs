//! CFG-to-Structured-AST reconstructor over [`UpqFunctionArena`].
//!
//! Recovers structured control flow (`IfElse`, `WhileLoop`) and clean expressions
//! from flat `GPQ-SSA` basic-block CFGs using [`DomTree`] dominance, immediate
//! post-dominator merge detection, natural-loop analysis ([`compute_loops`]),
//! and single-use pure expression inlining. Fails closed with
//! [`StructuredResult::IrreducibleFallback`] on irreducible or unsupported CFGs.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeSet`/`Vec` only).

use std::collections::BTreeSet;

use crate::dom::{CfgView, DomTree, LoopForest, NaturalLoop, compute_loops};
use crate::module::{CmpPred, TY_BOOL};
use crate::unified_kernel::node_operand_ids;
use crate::upq::{BlockId, NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Structured statement reconstructed from a `GPQ-SSA` control-flow graph.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum StructuredStmt {
    /// Immutable or mutable local binding introducing `node_id`.
    Let {
        node_id: u32,
        name_hint: String,
        expr: StructuredExpr,
    },
    /// Mutation of a previously declared `Phi` binding on a CFG edge.
    Assign { target_id: u32, expr: StructuredExpr },
    /// Structured two-way conditional branch.
    IfElse {
        cond: StructuredExpr,
        then_body: Vec<StructuredStmt>,
        else_body: Vec<StructuredStmt>,
    },
    /// Structured pre-tested natural loop.
    WhileLoop {
        cond: StructuredExpr,
        body: Vec<StructuredStmt>,
    },
    /// Function return with value expression.
    Return(StructuredExpr),
    /// Deterministic trap / unreachable abort terminator.
    Trap,
}

/// Structured expression reconstructed from `GPQ-SSA` value nodes.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum StructuredExpr {
    /// 64-bit signed integer literal.
    ConstInt(i64),
    /// Boolean literal.
    ConstBool(bool),
    /// Formal parameter reference by 0-based parameter index.
    Param(u32),
    /// Reference to a previously bound local variable (`node_id`).
    Var(u32),
    /// Binary arithmetic, bitwise, or shift operation.
    Binary {
        op: OpCode,
        lhs: Box<StructuredExpr>,
        rhs: Box<StructuredExpr>,
    },
    /// Integer or floating-point comparison with raw [`CmpPred`] discriminant.
    Cmp {
        pred: u32,
        lhs: Box<StructuredExpr>,
        rhs: Box<StructuredExpr>,
    },
    /// Unary arithmetic, bitwise, or scalar cast operation.
    Unary { op: OpCode, val: Box<StructuredExpr> },
    /// Direct function call expression.
    Call {
        callee_id: u64,
        args: Vec<StructuredExpr>,
    },
    /// Pure conditional selection (`if cond { t } else { f }`).
    Select {
        cond: Box<StructuredExpr>,
        t: Box<StructuredExpr>,
        f: Box<StructuredExpr>,
    },
}

/// Outcome of CFG-to-structured-AST reconstruction via [`structurize_function`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum StructuredResult {
    /// Reducible CFG cleanly reconstructed into structured statements.
    Structured(Vec<StructuredStmt>),
    /// Irreducible or unsupported unstructured CFG requiring fallback lowering.
    IrreducibleFallback,
}

const MAX_INLINE_DEPTH: usize = 256;

struct Fallback;

/// Reconstructs a structured AST from a `GPQ-SSA` [`UpqFunctionArena`].
#[must_use]
pub fn structurize_function(arena: &UpqFunctionArena) -> StructuredResult {
    if arena.block_spans.is_empty() || arena.nodes.is_empty() {
        return StructuredResult::Structured(Vec::new());
    }
    let cfg = build_cfg_view(arena);
    let entry = cfg.entry();
    if entry.is_none() {
        return StructuredResult::Structured(Vec::new());
    }
    let dom = DomTree::compute(&cfg);
    if !dom.is_reachable(entry) {
        return StructuredResult::Structured(Vec::new());
    }
    let loop_forest = compute_loops(&cfg, &dom);
    if !loop_forest.is_reducible() {
        return StructuredResult::IrreducibleFallback;
    }

    let (postdom, virtual_exit) = compute_postdom(&cfg, &dom);
    let node_to_block = build_node_to_block(arena);
    let inlined = compute_inlined_nodes(arena, &cfg, &dom, &node_to_block);
    let mut ctx = Structurizer {
        arena,
        cfg,
        dom,
        postdom,
        virtual_exit,
        loop_forest,
        inlined,
        declared_phis: BTreeSet::new(),
        active_loops: BTreeSet::new(),
        next_temp_id: u32::try_from(arena.nodes.len()).unwrap_or(u32::MAX),
    };

    let mut stmts = Vec::new();
    match ctx.structurize_region(entry, None, None, None, &mut stmts) {
        Ok(()) => StructuredResult::Structured(stmts),
        Err(Fallback) => StructuredResult::IrreducibleFallback,
    }
}

struct Structurizer<'a> {
    arena: &'a UpqFunctionArena,
    cfg: CfgView,
    dom: DomTree,
    postdom: DomTree,
    virtual_exit: BlockId,
    loop_forest: LoopForest,
    inlined: Vec<bool>,
    declared_phis: BTreeSet<NodeId>,
    active_loops: BTreeSet<BlockId>,
    next_temp_id: u32,
}

impl Structurizer<'_> {
    fn immediate_merge(&self, block: BlockId) -> Option<BlockId> {
        let ipdom = self.postdom.idom(block);
        (!ipdom.is_none() && ipdom != self.virtual_exit).then_some(ipdom)
    }

    fn structurize_region(
        &mut self,
        start: BlockId,
        stop: Option<BlockId>,
        direct_ret: Option<(BlockId, NodeId)>,
        initial_prev: Option<BlockId>,
        out: &mut Vec<StructuredStmt>,
    ) -> Result<(), Fallback> {
        let (mut cur, mut prev_blk) = (start, initial_prev);
        let mut visited_in_region = BTreeSet::new();

        while Some(cur) != stop {
            if cur.is_none() || !self.dom.is_reachable(cur) || !visited_in_region.insert(cur) {
                return Err(Fallback);
            }
            if !self.active_loops.contains(&cur)
                && let Some(nat_loop) = self.loop_forest.loop_by_header(cur).cloned()
            {
                let exit_block = self.structurize_while_loop(&nat_loop, prev_blk, out)?;
                prev_blk = Some(cur);
                cur = exit_block;
                continue;
            }

            let (start_idx, end_idx) = block_range(self.arena, cur).ok_or(Fallback)?;
            for (offset, &node) in self.arena.nodes[start_idx..end_idx].iter().enumerate() {
                let idx = start_idx + offset;
                let nid = NodeId(idx as u32);
                let op = node.opcode().ok_or(Fallback)?;
                if op.is_terminator() || op == OpCode::Nop {
                    continue;
                }
                if op == OpCode::Phi {
                    self.declare_phi(cur, nid, prev_blk, out);
                } else if !self.inlined[idx] {
                    let expr = self.lower_node_expr_opt(nid, None, 0)?;
                    out.push(StructuredStmt::Let {
                        node_id: nid.raw(),
                        name_hint: format!("v{}", nid.raw()),
                        expr,
                    });
                }
            }

            let Some(term) = block_terminator(self.arena, start_idx, end_idx) else {
                break;
            };
            match term.opcode().ok_or(Fallback)? {
                OpCode::Return => {
                    let val = if term.a == NodeId::NONE.raw() {
                        StructuredExpr::ConstInt(0)
                    } else {
                        self.lower_expr(NodeId(term.a), 0)
                    };
                    out.push(StructuredStmt::Return(val));
                    break;
                }
                OpCode::Trap | OpCode::Unreachable => {
                    out.push(StructuredStmt::Trap);
                    break;
                }
                OpCode::Jump => {
                    let target = BlockId(term.a);
                    if let Some((ret_blk, ret_phi)) = direct_ret
                        && target == ret_blk
                    {
                        out.push(StructuredStmt::Return(
                            self.lower_phi_incoming(ret_blk, ret_phi, cur)?,
                        ));
                        break;
                    }
                    if Some(target) == stop {
                        self.emit_edge_phi_assigns(cur, target, out)?;
                        break;
                    }
                    if self.active_loops.contains(&target) {
                        return Err(Fallback);
                    }
                    prev_blk = Some(cur);
                    cur = target;
                }
                OpCode::Branch => {
                    if let Some(merge) = self.structurize_branch(cur, term, stop, direct_ret, out)?
                    {
                        prev_blk = Some(cur);
                        cur = merge;
                    } else {
                        break;
                    }
                }
                _ => return Err(Fallback),
            }
        }
        Ok(())
    }

    fn structurize_branch(
        &mut self,
        cur: BlockId,
        term: UpqNode,
        stop: Option<BlockId>,
        direct_ret: Option<(BlockId, NodeId)>,
        out: &mut Vec<StructuredStmt>,
    ) -> Result<Option<BlockId>, Fallback> {
        let cond = self.lower_expr(NodeId(term.a), 0);
        let (t_blk, f_blk) = (BlockId(term.b), BlockId(term.c));
        let merge = self.immediate_merge(cur);
        let (mut then_body, mut else_body) = (Vec::new(), Vec::new());

        let next = if merge.is_none() && stop.is_some() {
            self.structurize_region(t_blk, None, direct_ret, Some(cur), &mut then_body)?;
            self.structurize_region(f_blk, None, direct_ret, Some(cur), &mut else_body)?;
            None
        } else {
            let (arm_stop, arm_ret, pre_t, pre_f, next) = if merge == stop {
                (stop, direct_ret, false, false, None)
            } else {
                let m = merge.ok_or(Fallback)?;
                if !self.dom.dominates(cur, m) {
                    return Err(Fallback);
                }
                if stop.is_none()
                    && let Some(ret_phi) = self.direct_return_phi_merge(m)
                {
                    (Some(m), Some((m, ret_phi)), false, false, None)
                } else {
                    let direct = t_blk == m || f_blk == m;
                    self.declare_block_phis(m, direct.then_some(cur), out);
                    (Some(m), None, t_blk == m, f_blk == m, Some(m))
                }
            };
            self.structurize_branch_arm(cur, t_blk, arm_stop, arm_ret, pre_t, &mut then_body)?;
            self.structurize_branch_arm(cur, f_blk, arm_stop, arm_ret, pre_f, &mut else_body)?;
            next
        };

        out.push(StructuredStmt::IfElse { cond, then_body, else_body });
        Ok(next)
    }

    fn structurize_branch_arm(
        &mut self,
        branch_blk: BlockId,
        arm_target: BlockId,
        merge_stop: Option<BlockId>,
        direct_ret: Option<(BlockId, NodeId)>,
        pre_initialized: bool,
        arm_out: &mut Vec<StructuredStmt>,
    ) -> Result<(), Fallback> {
        if let Some((ret_blk, ret_phi)) = direct_ret
            && arm_target == ret_blk
        {
            arm_out.push(StructuredStmt::Return(
                self.lower_phi_incoming(ret_blk, ret_phi, branch_blk)?,
            ));
            return Ok(());
        }
        if Some(arm_target) == merge_stop {
            if !pre_initialized {
                self.emit_edge_phi_assigns(branch_blk, arm_target, arm_out)?;
            }
            return Ok(());
        }
        self.structurize_region(arm_target, merge_stop, direct_ret, Some(branch_blk), arm_out)
    }

    fn structurize_while_loop(
        &mut self,
        nat_loop: &NaturalLoop,
        prev_blk: Option<BlockId>,
        out: &mut Vec<StructuredStmt>,
    ) -> Result<BlockId, Fallback> {
        let header = nat_loop.header;
        if nat_loop.back_edges.is_empty()
            || !nat_loop
                .back_edges
                .iter()
                .all(|&latch| self.dom.dominates(header, latch))
        {
            return Err(Fallback);
        }

        let loop_blocks: BTreeSet<BlockId> = nat_loop.blocks.iter().copied().collect();
        let external_pred = prev_blk.filter(|p| !loop_blocks.contains(p)).or_else(|| {
            self.cfg
                .preds(header)
                .iter()
                .copied()
                .find(|p| self.dom.is_reachable(*p) && !loop_blocks.contains(p))
        });
        self.declare_block_phis(header, external_pred, out);

        let (start_idx, end_idx) = block_range(self.arena, header).ok_or(Fallback)?;
        for (offset, &node) in self.arena.nodes[start_idx..end_idx].iter().enumerate() {
            let op = node.opcode().ok_or(Fallback)?;
            if op != OpCode::Phi
                && op != OpCode::Nop
                && !op.is_terminator()
                && !self.inlined[start_idx + offset]
                && !is_pure_expr_node(&node)
            {
                return Err(Fallback);
            }
        }

        let term = block_terminator(self.arena, start_idx, end_idx).ok_or(Fallback)?;
        if term.opcode() != Some(OpCode::Branch) {
            return Err(Fallback);
        }

        let (cond_id, t_blk, f_blk) = (NodeId(term.a), BlockId(term.b), BlockId(term.c));
        let (t_in, f_in) = (loop_blocks.contains(&t_blk), loop_blocks.contains(&f_blk));
        let (body_entry, exit_block, loop_cond) = if t_in && !f_in {
            (t_blk, f_blk, self.lower_expr_opt(cond_id, Some(header), 0)?)
        } else if f_in && !t_in {
            (f_blk, t_blk, invert_bool_expr(self.lower_expr_opt(cond_id, Some(header), 0)?))
        } else {
            return Err(Fallback);
        };

        self.active_loops.insert(header);
        let mut body = Vec::new();
        let body_res = if body_entry == header {
            self.emit_edge_phi_assigns(header, header, &mut body)
        } else {
            self.structurize_region(body_entry, Some(header), None, Some(header), &mut body)
        };
        self.active_loops.remove(&header);
        body_res?;

        out.push(StructuredStmt::WhileLoop { cond: loop_cond, body });
        Ok(exit_block)
    }

    fn direct_return_phi_merge(&self, merge: BlockId) -> Option<NodeId> {
        if self.loop_forest.loop_by_header(merge).is_some() {
            return None;
        }
        let (start_idx, end_idx) = block_range(self.arena, merge)?;
        let (mut phi_id, mut ret_val) = (None, None);
        for (offset, &node) in self.arena.nodes[start_idx..end_idx].iter().enumerate() {
            match node.opcode()? {
                OpCode::Nop => {}
                OpCode::Phi if phi_id.is_none() => phi_id = Some(NodeId((start_idx + offset) as u32)),
                OpCode::Return => ret_val = Some(node.a),
                _ => return None,
            }
        }
        let pid = phi_id?;
        (ret_val == Some(pid.raw())).then_some(pid)
    }

    fn declare_phi(
        &mut self,
        block: BlockId,
        phi_id: NodeId,
        init_pred: Option<BlockId>,
        out: &mut Vec<StructuredStmt>,
    ) {
        if !self.declared_phis.insert(phi_id) {
            return;
        }
        let expr = init_pred
            .and_then(|p| {
                phi_incoming_value(self.arena, &self.cfg, block, self.arena.node(phi_id)?, p)
            })
            .map_or_else(
                || {
                    if self.arena.node_type(phi_id) == Some(TY_BOOL) {
                        StructuredExpr::ConstBool(false)
                    } else {
                        StructuredExpr::ConstInt(0)
                    }
                },
                |val_id| self.lower_expr(val_id, 0),
            );
        out.push(StructuredStmt::Let {
            node_id: phi_id.raw(),
            name_hint: format!("v{}", phi_id.raw()),
            expr,
        });
    }

    fn declare_block_phis(
        &mut self,
        block: BlockId,
        init_pred: Option<BlockId>,
        out: &mut Vec<StructuredStmt>,
    ) {
        for phi_id in collect_block_phis(self.arena, block) {
            self.declare_phi(block, phi_id, init_pred, out);
        }
    }

    fn lower_phi_incoming(
        &self,
        phi_block: BlockId,
        phi_id: NodeId,
        from_pred: BlockId,
    ) -> Result<StructuredExpr, Fallback> {
        let phi_node = self.arena.node(phi_id).ok_or(Fallback)?;
        let val_id = phi_incoming_value(self.arena, &self.cfg, phi_block, phi_node, from_pred)
            .ok_or(Fallback)?;
        Ok(self.lower_expr(val_id, 0))
    }

    fn emit_edge_phi_assigns(
        &mut self,
        from_blk: BlockId,
        to_blk: BlockId,
        out: &mut Vec<StructuredStmt>,
    ) -> Result<(), Fallback> {
        let mut updates = Vec::new();
        for phi_id in collect_block_phis(self.arena, to_blk) {
            if self.declared_phis.contains(&phi_id) {
                let expr = self.lower_phi_incoming(to_blk, phi_id, from_blk)?;
                if expr != StructuredExpr::Var(phi_id.raw()) {
                    updates.push((phi_id.raw(), expr));
                }
            }
        }
        if updates.is_empty() {
            return Ok(());
        }

        // Detect read-after-write hazards among parallel Phi edge updates.
        let has_hazard = updates.iter().enumerate().any(|(i, (written_id, _))| {
            updates[i + 1..]
                .iter()
                .any(|(_, rhs)| expr_references_var(rhs, *written_id))
        });

        if has_hazard {
            let mut temps = Vec::with_capacity(updates.len());
            for (target_id, expr) in updates {
                let tmp_id = self.next_temp_id;
                self.next_temp_id = self.next_temp_id.saturating_add(1);
                out.push(StructuredStmt::Let {
                    node_id: tmp_id,
                    name_hint: format!("phi_tmp_{target_id}"),
                    expr,
                });
                temps.push((target_id, tmp_id));
            }
            for (target_id, tmp_id) in temps {
                out.push(StructuredStmt::Assign { target_id, expr: StructuredExpr::Var(tmp_id) });
            }
        } else {
            for (target_id, expr) in updates {
                out.push(StructuredStmt::Assign { target_id, expr });
            }
        }
        Ok(())
    }

    fn lower_expr(&self, nid: NodeId, depth: usize) -> StructuredExpr {
        self.lower_expr_opt(nid, None, depth)
            .unwrap_or(StructuredExpr::Var(nid.raw()))
    }

    fn lower_expr_opt(
        &self,
        nid: NodeId,
        header: Option<BlockId>,
        depth: usize,
    ) -> Result<StructuredExpr, Fallback> {
        if depth > MAX_INLINE_DEPTH || nid.is_none() {
            return Ok(StructuredExpr::Var(nid.raw()));
        }
        let Some(&node) = self.arena.node(nid) else {
            return Ok(StructuredExpr::Var(nid.raw()));
        };
        let Some(op) = node.opcode() else {
            return if header.is_some() { Err(Fallback) } else { Ok(StructuredExpr::Var(nid.raw())) };
        };
        if let Some(leaf) = lower_leaf_expr(op, &node) {
            return Ok(leaf);
        }
        if op == OpCode::Phi {
            return Ok(StructuredExpr::Var(nid.raw()));
        }
        let in_header = header.is_some_and(|h| {
            block_range(self.arena, h).is_some_and(|(s, e)| (s..e).contains(&nid.index()))
                && is_pure_expr_node(&node)
        });
        if self.inlined[nid.index()] || in_header {
            match self.lower_node_expr_opt(nid, header, depth + 1) {
                Ok(expr) => Ok(expr),
                Err(Fallback) if header.is_none() => Ok(StructuredExpr::Var(nid.raw())),
                Err(e) => Err(e),
            }
        } else {
            Ok(StructuredExpr::Var(nid.raw()))
        }
    }

    fn lower_node_expr_opt(
        &self,
        nid: NodeId,
        header: Option<BlockId>,
        depth: usize,
    ) -> Result<StructuredExpr, Fallback> {
        let (&node, op) = self
            .arena
            .node(nid)
            .and_then(|n| Some((n, n.opcode()?)))
            .ok_or(Fallback)?;
        if let Some(leaf) = lower_leaf_expr(op, &node) {
            return Ok(leaf);
        }
        let child = |raw: u32| self.lower_expr_opt(NodeId(raw), header, depth).map(Box::new);
        match op {
            OpCode::ICmp | OpCode::FCmp => {
                Ok(StructuredExpr::Cmp { pred: node.c, lhs: child(node.a)?, rhs: child(node.b)? })
            }
            op if is_binary_op(op) => {
                Ok(StructuredExpr::Binary { op, lhs: child(node.a)?, rhs: child(node.b)? })
            }
            op if is_unary_op(op) => Ok(StructuredExpr::Unary { op, val: child(node.a)? }),
            OpCode::Select | OpCode::CtSelect => Ok(StructuredExpr::Select {
                cond: child(node.a)?,
                t: child(node.b)?,
                f: child(node.c)?,
            }),
            OpCode::Call => {
                let mut raw_args = Vec::new();
                node_operand_ids(self.arena, &node, &mut raw_args);
                let args = raw_args
                    .into_iter()
                    .map(|raw| self.lower_expr(NodeId(raw), depth))
                    .collect();
                Ok(StructuredExpr::Call { callee_id: u64::from(node.a), args })
            }
            _ => Ok(StructuredExpr::Var(nid.raw())),
        }
    }
}

// ============================================================================
// CFG, Post-Dominator, Inlining, and Expression Helpers
// ============================================================================

fn block_range(arena: &UpqFunctionArena, block: BlockId) -> Option<(usize, usize)> {
    let span = arena.block(block)?;
    let start = span.node_start as usize;
    Some((start, start.saturating_add(span.node_len as usize).min(arena.nodes.len())))
}

fn block_terminator(arena: &UpqFunctionArena, start: usize, end: usize) -> Option<UpqNode> {
    arena.nodes[start..end]
        .iter()
        .rev()
        .copied()
        .find(|n| n.opcode().is_some_and(OpCode::is_terminator))
}

fn build_cfg_view(arena: &UpqFunctionArena) -> CfgView {
    let num_blocks = arena.block_spans.len();
    if num_blocks == 0 {
        return CfgView::new(0, BlockId::NONE);
    }
    let mut cfg = CfgView::new(num_blocks, BlockId(0));
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let from = BlockId(b_idx as u32);
        if span.succ_len > 0
            && let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len)
        {
            for &succ_raw in succs {
                cfg.add_edge(from, BlockId(succ_raw));
            }
        } else if let Some(nodes) = arena.block_nodes(from)
            && let Some(term) = nodes.last()
        {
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

fn compute_postdom(cfg: &CfgView, dom: &DomTree) -> (DomTree, BlockId) {
    let num_blocks = cfg.num_blocks();
    let virtual_exit = BlockId(num_blocks as u32);
    let mut rev_cfg = CfgView::new(num_blocks + 1, virtual_exit);
    for &blk in dom.rpo() {
        let succs = cfg.succs(blk);
        if succs.is_empty() {
            rev_cfg.add_edge(virtual_exit, blk);
        } else {
            for &succ in succs {
                if dom.is_reachable(succ) {
                    rev_cfg.add_edge(succ, blk);
                }
            }
        }
    }
    (DomTree::compute(&rev_cfg), virtual_exit)
}

fn build_node_to_block(arena: &UpqFunctionArena) -> Vec<BlockId> {
    let mut map = vec![BlockId::NONE; arena.nodes.len()];
    for b_idx in 0..arena.block_spans.len() {
        let bid = BlockId(b_idx as u32);
        if let Some((start, end)) = block_range(arena, bid) {
            map[start..end].fill(bid);
        }
    }
    map
}

fn compute_inlined_nodes(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    dom: &DomTree,
    node_to_block: &[BlockId],
) -> Vec<bool> {
    let n = arena.nodes.len();
    let mut use_count = vec![0u32; n];
    let mut single_user = vec![NodeId::NONE; n];
    let mut operands = Vec::new();

    for &blk in dom.rpo() {
        let Some((start, end)) = block_range(arena, blk) else {
            continue;
        };
        for (offset, node) in arena.nodes[start..end].iter().enumerate() {
            let user_id = NodeId((start + offset) as u32);
            if node.opcode() == Some(OpCode::Phi)
                && node.meta_decoded().operand_enc() != OperandEnc::ExtSlice
            {
                let pred_count = cfg.preds(blk).len().min(3);
                operands.clear();
                operands.extend(
                    [node.a, node.b, node.c][..pred_count]
                        .iter()
                        .copied()
                        .filter(|&raw| raw != NodeId::NONE.raw()),
                );
            } else {
                node_operand_ids(arena, node, &mut operands);
            }
            for &raw in &operands {
                let def_idx = raw as usize;
                if def_idx < n {
                    use_count[def_idx] = use_count[def_idx].saturating_add(1);
                    single_user[def_idx] =
                        if use_count[def_idx] == 1 { user_id } else { NodeId::NONE };
                }
            }
        }
    }

    let mut inlined = vec![false; n];
    for (idx, node) in arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else {
            continue;
        };
        match op {
            OpCode::ConstInt | OpCode::ConstBool | OpCode::Param => inlined[idx] = true,
            _ if is_pure_expr_node(node) => {
                if use_count[idx] == 0 {
                    inlined[idx] = true;
                } else if use_count[idx] == 1 && single_user[idx].is_some() {
                    let user = single_user[idx];
                    let (def_blk, use_blk) = (node_to_block[idx], node_to_block[user.index()]);
                    let same_block = def_blk.is_some() && def_blk == use_blk;
                    let phi_edge_from_def = def_blk.is_some()
                        && use_blk.is_some()
                        && arena.nodes[user.index()].opcode() == Some(OpCode::Phi)
                        && phi_incoming_value(
                            arena,
                            cfg,
                            use_blk,
                            &arena.nodes[user.index()],
                            def_blk,
                        ) == Some(NodeId(idx as u32));
                    inlined[idx] = same_block || phi_edge_from_def;
                }
            }
            _ => {}
        }
    }
    inlined
}

fn collect_block_phis(arena: &UpqFunctionArena, block: BlockId) -> Vec<NodeId> {
    let Some((start, end)) = block_range(arena, block) else {
        return Vec::new();
    };
    arena.nodes[start..end]
        .iter()
        .enumerate()
        .filter_map(|(offset, node)| {
            (node.opcode() == Some(OpCode::Phi)).then_some(NodeId((start + offset) as u32))
        })
        .collect()
}

fn phi_incoming_value(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    phi_block: BlockId,
    phi_node: &UpqNode,
    from_pred: BlockId,
) -> Option<NodeId> {
    if phi_node.opcode() != Some(OpCode::Phi) {
        return None;
    }
    if phi_node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
        arena
            .ext_slice(phi_node.a, phi_node.b)?
            .as_chunks::<2>()
            .0
            .iter()
            .find(|pair| BlockId(pair[0]) == from_pred && pair[1] != NodeId::NONE.raw())
            .map(|pair| NodeId(pair[1]))
    } else {
        cfg.preds(phi_block)
            .iter()
            .zip([phi_node.a, phi_node.b, phi_node.c])
            .find(|&(&pred, val_raw)| pred == from_pred && val_raw != NodeId::NONE.raw())
            .map(|(_, val_raw)| NodeId(val_raw))
    }
}

fn lower_leaf_expr(op: OpCode, node: &UpqNode) -> Option<StructuredExpr> {
    match op {
        OpCode::ConstInt => {
            let val = match node.meta_decoded().operand_enc() {
                OperandEnc::Imm64 => node.imm64().map(|v| v as i64),
                OperandEnc::Inline3 => Some(i64::from(node.a as i32)),
                _ => None,
            };
            Some(StructuredExpr::ConstInt(val.unwrap_or(0)))
        }
        OpCode::ConstBool => {
            let val = match node.meta_decoded().operand_enc() {
                OperandEnc::Inline3 => Some(node.a != 0),
                OperandEnc::Imm64 => node.imm64().map(|v| v != 0),
                _ => None,
            };
            Some(StructuredExpr::ConstBool(val.unwrap_or(false)))
        }
        OpCode::Param => Some(StructuredExpr::Param(node.a)),
        _ => None,
    }
}

const fn is_binary_op(op: OpCode) -> bool {
    use OpCode as O;
    matches!(
        op,
        O::IAdd | O::ISub | O::IMul | O::IDivS | O::IDivU | O::IRemS | O::IRemU
            | O::FAdd | O::FSub | O::FMul | O::FDiv | O::FRem
            | O::BitAnd | O::BitOr | O::BitXor | O::Shl | O::ShrU | O::ShrS
    )
}

const fn is_unary_op(op: OpCode) -> bool {
    use OpCode as O;
    matches!(
        op,
        O::INeg | O::FNeg | O::BitNot | O::SExt | O::ZExt | O::Trunc
            | O::BitCast | O::IntToFloat | O::FloatToInt
    )
}

fn is_pure_expr_node(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else {
        return false;
    };
    let forbidden = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    op.is_pure()
        && !op.is_terminator()
        && (node.flags & forbidden) == 0
        && (is_binary_op(op)
            || is_unary_op(op)
            || matches!(op, OpCode::ICmp | OpCode::FCmp | OpCode::Select | OpCode::CtSelect))
}

fn invert_bool_expr(expr: StructuredExpr) -> StructuredExpr {
    use CmpPred as C;
    match expr {
        StructuredExpr::ConstBool(b) => StructuredExpr::ConstBool(!b),
        StructuredExpr::Cmp { pred, lhs, rhs } => match C::from_u32(pred) {
            Some(p) => {
                let inv = match p {
                    C::Eq => C::Ne,   C::Ne => C::Eq,
                    C::LtS => C::GeS, C::LeS => C::GtS, C::GtS => C::LeS, C::GeS => C::LtS,
                    C::LtU => C::GeU, C::LeU => C::GtU, C::GtU => C::LeU, C::GeU => C::LtU,
                };
                StructuredExpr::Cmp { pred: inv.as_u32(), lhs, rhs }
            }
            None => StructuredExpr::Unary {
                op: OpCode::BitNot,
                val: Box::new(StructuredExpr::Cmp { pred, lhs, rhs }),
            },
        },
        other => StructuredExpr::Unary { op: OpCode::BitNot, val: Box::new(other) },
    }
}

fn expr_references_var(expr: &StructuredExpr, var_id: u32) -> bool {
    match expr {
        StructuredExpr::Var(id) => *id == var_id,
        StructuredExpr::ConstInt(_) | StructuredExpr::ConstBool(_) | StructuredExpr::Param(_) => {
            false
        }
        StructuredExpr::Binary { lhs, rhs, .. } | StructuredExpr::Cmp { lhs, rhs, .. } => {
            expr_references_var(lhs, var_id) || expr_references_var(rhs, var_id)
        }
        StructuredExpr::Unary { val, .. } => expr_references_var(val, var_id),
        StructuredExpr::Call { args, .. } => args.iter().any(|a| expr_references_var(a, var_id)),
        StructuredExpr::Select { cond, t, f } => {
            expr_references_var(cond, var_id)
                || expr_references_var(t, var_id)
                || expr_references_var(f, var_id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{StructuredExpr as E, StructuredResult as R, StructuredStmt as S, *};
    use crate::module::{CfgBuilder, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

    struct TestCfg(CfgBuilder);

    impl TestCfg {
        fn new() -> Self { Self(CfgBuilder::new()) }
        fn blk(&mut self) -> BlockId { self.0.new_block() }
        fn sw(&mut self, b: BlockId) { self.0.switch_to_block(b); }
        fn meta(mult: MultGrade, enc: OperandEnc) -> NodeMeta {
            NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, mult, enc)
        }
        fn pure(&mut self, op: OpCode, a: u32, b: u32, c: u32, ty: crate::upq::TypeId) -> NodeId {
            let n = UpqNode::new(
                op,
                Self::meta(MultGrade::Unrestricted, OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                a, b, c,
            );
            self.0.emit(n, ty, DebugSpan::DUMMY)
        }
        fn param(&mut self, idx: u32) -> NodeId { self.pure(OpCode::Param, idx, 0, 0, TY_I64) }
        fn int(&mut self, val: i64) -> NodeId {
            let n = UpqNode::with_imm64(
                OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind,
                MultGrade::Unrestricted, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), val as u64, 0,
            );
            self.0.emit(n, TY_I64, DebugSpan::DUMMY)
        }
        fn bool(&mut self, val: bool) -> NodeId {
            self.pure(OpCode::ConstBool, u32::from(val), 0, 0, TY_BOOL)
        }
        fn bin(&mut self, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
            self.pure(op, a.raw(), b.raw(), 0, TY_I64)
        }
        fn cmp(&mut self, pred: CmpPred, a: NodeId, b: NodeId) -> NodeId {
            self.pure(OpCode::ICmp, a.raw(), b.raw(), pred.as_u32(), TY_BOOL)
        }
        fn call1(&mut self, callee: u32, arg: NodeId) -> NodeId {
            let n = UpqNode::new(
                OpCode::Call, Self::meta(MultGrade::Unrestricted, OperandEnc::Inline3),
                NodeFlags::EMPTY, callee, arg.raw(), NodeId::NONE.raw(),
            );
            self.0.emit(n, TY_I64, DebugSpan::DUMMY)
        }
        fn phi(&mut self, pairs: &[(BlockId, NodeId)]) -> NodeId {
            let raw: Vec<u32> = pairs.iter().flat_map(|&(b, v)| [b.raw(), v.raw()]).collect();
            let (off, len) = self.0.push_ext_operands(&raw);
            let n = UpqNode::new(
                OpCode::Phi, Self::meta(MultGrade::Unrestricted, OperandEnc::ExtSlice),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE), off, len, 0,
            );
            self.0.emit(n, TY_I64, DebugSpan::DUMMY)
        }
        fn term(&mut self, op: OpCode, unwind: UnwindTier, a: u32, b: u32, c: u32) {
            let n = UpqNode::new(
                op, NodeMeta::pack(ZoneTag::ZoneA, unwind, MultGrade::Zero, OperandEnc::Inline3),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED), a, b, c,
            );
            self.0.emit(n, TY_UNIT, DebugSpan::DUMMY);
        }
        fn jmp(&mut self, from: BlockId, to: BlockId) {
            self.term(OpCode::Jump, UnwindTier::NoUnwind, to.raw(), 0, 0);
            self.0.add_edge(from, to);
        }
        fn br(&mut self, from: BlockId, cond: NodeId, t: BlockId, f: BlockId) {
            self.term(OpCode::Branch, UnwindTier::NoUnwind, cond.raw(), t.raw(), f.raw());
            self.0.add_edge(from, t);
            self.0.add_edge(from, f);
        }
        fn ret(&mut self, val: NodeId) {
            self.term(OpCode::Return, UnwindTier::NoUnwind, val.raw(), 0, 0);
        }
        fn trap(&mut self) { self.term(OpCode::Trap, UnwindTier::BoundedAbort, 0, 0, 0); }
        fn check(self, fn_id: u32, expected: R) {
            let arena = self.0.finish(u64::from(fn_id), 1);
            assert!(arena.validate());
            assert_eq!(structurize_function(&arena), expected);
        }
    }

    fn s_let(id: NodeId, expr: E) -> S {
        S::Let { node_id: id.raw(), name_hint: format!("v{}", id.raw()), expr }
    }
    fn s_assign(id: NodeId, expr: E) -> S { S::Assign { target_id: id.raw(), expr } }
    fn s_bin(op: OpCode, lhs: E, rhs: E) -> E {
        E::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) }
    }
    fn s_cmp(pred: CmpPred, lhs: E, rhs: E) -> E {
        E::Cmp { pred: pred.as_u32(), lhs: Box::new(lhs), rhs: Box::new(rhs) }
    }

    #[test]
    fn fib_base_case_if_else_and_single_use_inlining() {
        let mut g = TestCfg::new();
        let (entry, then_blk, else_blk) = (g.blk(), g.blk(), g.blk());
        g.sw(entry);
        let (n, c1) = (g.param(0), g.int(1));
        let cmp = g.cmp(CmpPred::LeS, n, c1);
        g.br(entry, cmp, then_blk, else_blk);
        g.sw(then_blk);
        g.ret(n);
        g.sw(else_blk);
        let c1e = g.int(1);
        let nm1 = g.bin(OpCode::ISub, n, c1e);
        let call1 = g.call1(7, nm1);
        let c2 = g.int(2);
        let nm2 = g.bin(OpCode::ISub, n, c2);
        let call2 = g.call1(7, nm2);
        let sum = g.bin(OpCode::IAdd, call1, call2);
        g.ret(sum);

        g.check(
            7,
            R::Structured(vec![S::IfElse {
                cond: s_cmp(CmpPred::LeS, E::Param(0), E::ConstInt(1)),
                then_body: vec![S::Return(E::Param(0))],
                else_body: vec![
                    s_let(call1, E::Call {
                        callee_id: 7,
                        args: vec![s_bin(OpCode::ISub, E::Param(0), E::ConstInt(1))],
                    }),
                    s_let(call2, E::Call {
                        callee_id: 7,
                        args: vec![s_bin(OpCode::ISub, E::Param(0), E::ConstInt(2))],
                    }),
                    S::Return(s_bin(OpCode::IAdd, E::Var(call1.raw()), E::Var(call2.raw()))),
                ],
            }]),
        );
    }

    #[test]
    fn diamond_if_else_direct_return_and_phi_lowering() {
        // Case A: merge block has only `p = phi(t, f); return p` -> direct if-else return.
        let mut g = TestCfg::new();
        let (entry, then_blk, else_blk, merge) = (g.blk(), g.blk(), g.blk(), g.blk());
        g.sw(entry);
        let (x, c0) = (g.param(0), g.int(0));
        let cond = g.cmp(CmpPred::GtS, x, c0);
        g.br(entry, cond, then_blk, else_blk);
        g.sw(then_blk);
        let c1t = g.int(1);
        let t_val = g.bin(OpCode::IAdd, x, c1t);
        g.jmp(then_blk, merge);
        g.sw(else_blk);
        let c1f = g.int(1);
        let f_val = g.bin(OpCode::ISub, x, c1f);
        g.jmp(else_blk, merge);
        g.sw(merge);
        let phi = g.phi(&[(then_blk, t_val), (else_blk, f_val)]);
        g.ret(phi);

        g.check(
            10,
            R::Structured(vec![S::IfElse {
                cond: s_cmp(CmpPred::GtS, E::Param(0), E::ConstInt(0)),
                then_body: vec![S::Return(s_bin(OpCode::IAdd, E::Param(0), E::ConstInt(1)))],
                else_body: vec![S::Return(s_bin(OpCode::ISub, E::Param(0), E::ConstInt(1)))],
            }]),
        );

        // Case B: merge block continues after Phi (`return p * 2`) -> Let + per-arm Assign.
        let mut g2 = TestCfg::new();
        let (entry2, then2, else2, merge2) = (g2.blk(), g2.blk(), g2.blk(), g2.blk());
        g2.sw(entry2);
        let (x2, flag) = (g2.param(0), g2.bool(true));
        g2.br(entry2, flag, then2, else2);
        g2.sw(then2);
        let ten = g2.int(10);
        let t2 = g2.bin(OpCode::IAdd, x2, ten);
        g2.jmp(then2, merge2);
        g2.sw(else2);
        let twenty = g2.int(20);
        let f2 = g2.bin(OpCode::ISub, x2, twenty);
        g2.jmp(else2, merge2);
        g2.sw(merge2);
        let phi2 = g2.phi(&[(then2, t2), (else2, f2)]);
        let two = g2.int(2);
        let doubled = g2.bin(OpCode::IMul, phi2, two);
        g2.ret(doubled);

        g2.check(
            11,
            R::Structured(vec![
                s_let(phi2, E::ConstInt(0)),
                S::IfElse {
                    cond: E::ConstBool(true),
                    then_body: vec![s_assign(phi2, s_bin(OpCode::IAdd, E::Param(0), E::ConstInt(10)))],
                    else_body: vec![s_assign(phi2, s_bin(OpCode::ISub, E::Param(0), E::ConstInt(20)))],
                },
                S::Return(s_bin(OpCode::IMul, E::Var(phi2.raw()), E::ConstInt(2))),
            ]),
        );
    }

    #[test]
    fn single_use_constant_inlining_preserves_multi_use_binding() {
        let mut g = TestCfg::new();
        let entry = g.blk();
        g.sw(entry);
        let (v0, c1) = (g.param(0), g.int(1));
        let diff = g.bin(OpCode::ISub, v0, c1);
        let sq = g.bin(OpCode::IMul, diff, diff);
        g.ret(sq);

        g.check(
            12,
            R::Structured(vec![
                s_let(diff, s_bin(OpCode::ISub, E::Param(0), E::ConstInt(1))),
                S::Return(s_bin(OpCode::IMul, E::Var(diff.raw()), E::Var(diff.raw()))),
            ]),
        );
    }

    #[test]
    fn natural_while_loop_reconstruction() {
        let mut g = TestCfg::new();
        let (preheader, header, body, exit) = (g.blk(), g.blk(), g.blk(), g.blk());
        g.sw(preheader);
        let (n, zero) = (g.param(0), g.int(0));
        g.jmp(preheader, header);
        g.sw(header);
        let (acc_next_id, i_next_id) = (NodeId(7), NodeId(9));
        let acc = g.phi(&[(preheader, zero), (body, acc_next_id)]);
        let i = g.phi(&[(preheader, zero), (body, i_next_id)]);
        let cond = g.cmp(CmpPred::LtS, i, n);
        g.br(header, cond, body, exit);
        g.sw(body);
        assert_eq!(g.bin(OpCode::IAdd, acc, i), acc_next_id);
        let one = g.int(1);
        assert_eq!(g.bin(OpCode::IAdd, i, one), i_next_id);
        g.jmp(body, header);
        g.sw(exit);
        g.ret(acc);

        g.check(
            13,
            R::Structured(vec![
                s_let(acc, E::ConstInt(0)),
                s_let(i, E::ConstInt(0)),
                S::WhileLoop {
                    cond: s_cmp(CmpPred::LtS, E::Var(i.raw()), E::Param(0)),
                    body: vec![
                        s_assign(acc, s_bin(OpCode::IAdd, E::Var(acc.raw()), E::Var(i.raw()))),
                        s_assign(i, s_bin(OpCode::IAdd, E::Var(i.raw()), E::ConstInt(1))),
                    ],
                },
                S::Return(E::Var(acc.raw())),
            ]),
        );
    }

    #[test]
    fn natural_while_loop_inverts_exit_on_true_branch() {
        let mut g = TestCfg::new();
        let (preheader, header, body, exit) = (g.blk(), g.blk(), g.blk(), g.blk());
        g.sw(preheader);
        let (n, zero) = (g.param(0), g.int(0));
        g.jmp(preheader, header);
        g.sw(header);
        let i_next_id = NodeId(7);
        let i = g.phi(&[(preheader, zero), (body, i_next_id)]);
        let done = g.cmp(CmpPred::GeS, i, n);
        g.br(header, done, exit, body);
        g.sw(body);
        let one = g.int(1);
        assert_eq!(g.bin(OpCode::IAdd, i, one), i_next_id);
        g.jmp(body, header);
        g.sw(exit);
        g.ret(i);

        g.check(
            14,
            R::Structured(vec![
                s_let(i, E::ConstInt(0)),
                S::WhileLoop {
                    cond: s_cmp(CmpPred::LtS, E::Var(i.raw()), E::Param(0)),
                    body: vec![s_assign(i, s_bin(OpCode::IAdd, E::Var(i.raw()), E::ConstInt(1)))],
                },
                S::Return(E::Var(i.raw())),
            ]),
        );
    }

    #[test]
    fn irreducible_two_entry_loop_returns_fallback() {
        let mut g = TestCfg::new();
        let (b0, b1, b2, b3) = (g.blk(), g.blk(), g.blk(), g.blk());
        g.sw(b0);
        let c = g.bool(true);
        g.br(b0, c, b1, b2);
        g.sw(b1);
        g.br(b1, c, b2, b3);
        g.sw(b2);
        g.br(b2, c, b1, b3);
        g.sw(b3);
        let z = g.int(0);
        g.ret(z);
        g.check(15, R::IrreducibleFallback);
    }

    #[test]
    fn unary_select_and_trap_lowering() {
        let mut g = TestCfg::new();
        let (entry, ok_blk, trap_blk) = (g.blk(), g.blk(), g.blk());
        g.sw(entry);
        let (x, zero) = (g.param(0), g.int(0));
        let cond = g.cmp(CmpPred::GeS, x, zero);
        g.br(entry, cond, ok_blk, trap_blk);
        g.sw(ok_blk);
        let neg_x = g.pure(OpCode::INeg, x.raw(), 0, 0, TY_I64);
        let is_pos = g.cmp(CmpPred::GtS, x, zero);
        let sel = g.pure(OpCode::Select, is_pos.raw(), x.raw(), neg_x.raw(), TY_I64);
        g.ret(sel);
        g.sw(trap_blk);
        g.trap();

        g.check(
            16,
            R::Structured(vec![S::IfElse {
                cond: s_cmp(CmpPred::GeS, E::Param(0), E::ConstInt(0)),
                then_body: vec![S::Return(E::Select {
                    cond: Box::new(s_cmp(CmpPred::GtS, E::Param(0), E::ConstInt(0))),
                    t: Box::new(E::Param(0)),
                    f: Box::new(E::Unary { op: OpCode::INeg, val: Box::new(E::Param(0)) }),
                })],
                else_body: vec![S::Trap],
            }]),
        );
    }
}
