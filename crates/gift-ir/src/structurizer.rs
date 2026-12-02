// SPDX-License-Identifier: MPL-2.0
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
use std::ops::Range;

use crate::dom::{CfgView, DomTree, LoopForest, NaturalLoop, compute_loops};
use crate::loop_opt::{
    block_range, build_cfg_view, build_node_to_block, const_int_value, invert_cmp_pred,
};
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
    Assign {
        target_id: u32,
        expr: StructuredExpr,
    },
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
    Unary {
        op: OpCode,
        val: Box<StructuredExpr>,
    },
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
    let dom = DomTree::compute(&cfg);
    if entry.is_none() || !dom.is_reachable(entry) {
        return StructuredResult::Structured(Vec::new());
    }
    let loop_forest = compute_loops(&cfg, &dom);
    if !loop_forest.is_reducible() {
        return StructuredResult::IrreducibleFallback;
    }

    let (postdom, virtual_exit) = compute_postdom(&cfg, &dom);
    let inlined = compute_inlined_nodes(arena, &cfg, &dom, &build_node_to_block(arena));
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

fn v_let(nid: NodeId, expr: StructuredExpr) -> StructuredStmt {
    StructuredStmt::Let {
        node_id: nid.raw(),
        name_hint: format!("v{}", nid.raw()),
        expr,
    }
}

impl Structurizer<'_> {
    fn immediate_merge(&self, block: BlockId) -> Option<BlockId> {
        let ipdom = self.postdom.idom(block);
        (!ipdom.is_none() && ipdom != self.virtual_exit).then_some(ipdom)
    }

    fn try_finish_edge(
        &mut self,
        from: BlockId,
        to: BlockId,
        stop: Option<BlockId>,
        direct_ret: Option<(BlockId, NodeId)>,
        pre_init: bool,
        out: &mut Vec<StructuredStmt>,
    ) -> Result<bool, Fallback> {
        if let Some((ret_blk, ret_phi)) = direct_ret
            && to == ret_blk
        {
            out.push(StructuredStmt::Return(
                self.lower_phi_incoming(ret_blk, ret_phi, from)?,
            ));
            return Ok(true);
        }
        if Some(to) == stop {
            if !pre_init {
                self.emit_edge_phi_assigns(from, to, out)?;
            }
            return Ok(true);
        }
        Ok(false)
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
                (prev_blk, cur) = (Some(cur), exit_block);
                continue;
            }

            let range = block_range(self.arena, cur).ok_or(Fallback)?;
            for idx in range.clone() {
                let nid = NodeId(idx as u32);
                let op = self.arena.nodes[idx].opcode().ok_or(Fallback)?;
                if op.is_terminator() || op == OpCode::Nop {
                    continue;
                }
                if op == OpCode::Phi {
                    self.declare_phi(cur, nid, prev_blk, out);
                } else if !self.inlined[idx] {
                    let expr = self.lower_node_expr_opt(nid, None, 0)?;
                    out.push(v_let(nid, expr));
                }
            }

            let Some(term) = block_terminator(self.arena, range) else {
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
                    if self.try_finish_edge(cur, target, stop, direct_ret, false, out)? {
                        break;
                    }
                    if self.active_loops.contains(&target) {
                        return Err(Fallback);
                    }
                    (prev_blk, cur) = (Some(cur), target);
                }
                OpCode::Branch => {
                    if let Some(merge) =
                        self.structurize_branch(cur, term, stop, direct_ret, out)?
                    {
                        (prev_blk, cur) = (Some(cur), merge);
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
                    self.declare_block_phis(m, (t_blk == m || f_blk == m).then_some(cur), out);
                    (Some(m), None, t_blk == m, f_blk == m, Some(m))
                }
            };
            for (arm_blk, pre_init, arm_out) in [
                (t_blk, pre_t, &mut then_body),
                (f_blk, pre_f, &mut else_body),
            ] {
                if !self.try_finish_edge(cur, arm_blk, arm_stop, arm_ret, pre_init, arm_out)? {
                    self.structurize_region(arm_blk, arm_stop, arm_ret, Some(cur), arm_out)?;
                }
            }
            next
        };
        out.push(StructuredStmt::IfElse {
            cond,
            then_body,
            else_body,
        });
        Ok(next)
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

        let range = block_range(self.arena, header).ok_or(Fallback)?;
        for idx in range.clone() {
            let node = &self.arena.nodes[idx];
            let op = node.opcode().ok_or(Fallback)?;
            if op != OpCode::Phi
                && op != OpCode::Nop
                && !op.is_terminator()
                && !self.inlined[idx]
                && !is_pure_expr_node(node)
            {
                return Err(Fallback);
            }
        }

        let term = block_terminator(self.arena, range).ok_or(Fallback)?;
        if term.opcode() != Some(OpCode::Branch) {
            return Err(Fallback);
        }
        let (cond_id, t_blk, f_blk) = (NodeId(term.a), BlockId(term.b), BlockId(term.c));
        let (body_entry, exit_block, loop_cond) =
            match (loop_blocks.contains(&t_blk), loop_blocks.contains(&f_blk)) {
                (true, false) => (t_blk, f_blk, self.lower_expr_opt(cond_id, Some(header), 0)?),
                (false, true) => (
                    f_blk,
                    t_blk,
                    invert_bool_expr(self.lower_expr_opt(cond_id, Some(header), 0)?),
                ),
                _ => return Err(Fallback),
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
        out.push(StructuredStmt::WhileLoop {
            cond: loop_cond,
            body,
        });
        Ok(exit_block)
    }

    fn direct_return_phi_merge(&self, merge: BlockId) -> Option<NodeId> {
        if self.loop_forest.loop_by_header(merge).is_some() {
            return None;
        }
        let (mut phi_id, mut ret_val) = (None, None);
        for idx in block_range(self.arena, merge)? {
            match self.arena.nodes[idx].opcode()? {
                OpCode::Nop => {}
                OpCode::Phi if phi_id.is_none() => phi_id = Some(NodeId(idx as u32)),
                OpCode::Return => ret_val = Some(self.arena.nodes[idx].a),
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
        out.push(v_let(phi_id, expr));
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
                out.push(StructuredStmt::Assign {
                    target_id,
                    expr: StructuredExpr::Var(tmp_id),
                });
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
            return if header.is_some() {
                Err(Fallback)
            } else {
                Ok(StructuredExpr::Var(nid.raw()))
            };
        };
        if let Some(leaf) = lower_leaf_expr(op, &node) {
            return Ok(leaf);
        }
        if op == OpCode::Phi {
            return Ok(StructuredExpr::Var(nid.raw()));
        }
        let in_header = header.is_some_and(|h| {
            block_range(self.arena, h).is_some_and(|r| r.contains(&nid.index()))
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
        let child = |raw: u32| {
            self.lower_expr_opt(NodeId(raw), header, depth)
                .map(Box::new)
        };
        match op {
            OpCode::ICmp | OpCode::FCmp => Ok(StructuredExpr::Cmp {
                pred: node.c,
                lhs: child(node.a)?,
                rhs: child(node.b)?,
            }),
            op if is_binary_op(op) => Ok(StructuredExpr::Binary {
                op,
                lhs: child(node.a)?,
                rhs: child(node.b)?,
            }),
            op if is_unary_op(op) => Ok(StructuredExpr::Unary {
                op,
                val: child(node.a)?,
            }),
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
                    .map(|r| self.lower_expr(NodeId(r), depth))
                    .collect();
                Ok(StructuredExpr::Call {
                    callee_id: u64::from(node.a),
                    args,
                })
            }
            _ => Ok(StructuredExpr::Var(nid.raw())),
        }
    }
}

// Post-Dominator, Inlining, and Expression Helpers

fn block_terminator(arena: &UpqFunctionArena, range: Range<usize>) -> Option<UpqNode> {
    arena.nodes[range]
        .iter()
        .rev()
        .copied()
        .find(|n| n.opcode().is_some_and(OpCode::is_terminator))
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

fn compute_inlined_nodes(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    dom: &DomTree,
    node_to_block: &[BlockId],
) -> Vec<bool> {
    let n = arena.nodes.len();
    let (mut use_count, mut single_user, mut operands) =
        (vec![0u32; n], vec![NodeId::NONE; n], Vec::new());
    for &blk in dom.rpo() {
        let Some(range) = block_range(arena, blk) else {
            continue;
        };
        for idx in range {
            let (user_id, node) = (NodeId(idx as u32), &arena.nodes[idx]);
            if node.opcode() == Some(OpCode::Phi)
                && node.meta_decoded().operand_enc() != OperandEnc::ExtSlice
            {
                let pred_count = cfg.preds(blk).len().min(3);
                operands.clear();
                operands.extend(
                    [node.a, node.b, node.c][..pred_count]
                        .iter()
                        .copied()
                        .filter(|&r| r != NodeId::NONE.raw()),
                );
            } else {
                node_operand_ids(arena, node, &mut operands);
            }
            for &raw in &operands {
                let def_idx = raw as usize;
                if def_idx < n {
                    use_count[def_idx] = use_count[def_idx].saturating_add(1);
                    single_user[def_idx] = if use_count[def_idx] == 1 {
                        user_id
                    } else {
                        NodeId::NONE
                    };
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
                    let phi_edge = def_blk.is_some()
                        && use_blk.is_some()
                        && arena.nodes[user.index()].opcode() == Some(OpCode::Phi)
                        && phi_incoming_value(
                            arena,
                            cfg,
                            use_blk,
                            &arena.nodes[user.index()],
                            def_blk,
                        ) == Some(NodeId(idx as u32));
                    inlined[idx] = same_block || phi_edge;
                }
            }
            _ => {}
        }
    }
    inlined
}

fn collect_block_phis(arena: &UpqFunctionArena, block: BlockId) -> Vec<NodeId> {
    block_range(arena, block).map_or_else(Vec::new, |range| {
        range
            .filter(|&idx| arena.nodes[idx].opcode() == Some(OpCode::Phi))
            .map(|idx| NodeId(idx as u32))
            .collect()
    })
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
        OpCode::ConstInt => Some(StructuredExpr::ConstInt(const_int_value(node).unwrap_or(0))),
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
        O::IAdd
            | O::ISub
            | O::IMul
            | O::IDivS
            | O::IDivU
            | O::IRemS
            | O::IRemU
            | O::FAdd
            | O::FSub
            | O::FMul
            | O::FDiv
            | O::FRem
            | O::BitAnd
            | O::BitOr
            | O::BitXor
            | O::Shl
            | O::ShrU
            | O::ShrS
    )
}

const fn is_unary_op(op: OpCode) -> bool {
    use OpCode as O;
    matches!(
        op,
        O::INeg
            | O::FNeg
            | O::BitNot
            | O::SExt
            | O::ZExt
            | O::Trunc
            | O::BitCast
            | O::IntToFloat
            | O::FloatToInt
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
            || matches!(
                op,
                OpCode::ICmp | OpCode::FCmp | OpCode::Select | OpCode::CtSelect
            ))
}

fn invert_bool_expr(expr: StructuredExpr) -> StructuredExpr {
    match expr {
        StructuredExpr::ConstBool(b) => StructuredExpr::ConstBool(!b),
        StructuredExpr::Cmp { pred, lhs, rhs } => match CmpPred::from_u32(pred) {
            Some(p) => StructuredExpr::Cmp {
                pred: invert_cmp_pred(p).as_u32(),
                lhs,
                rhs,
            },
            None => StructuredExpr::Unary {
                op: OpCode::BitNot,
                val: Box::new(StructuredExpr::Cmp { pred, lhs, rhs }),
            },
        },
        other => StructuredExpr::Unary {
            op: OpCode::BitNot,
            val: Box::new(other),
        },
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
#[path = "structurizer_p1_tests.rs"]
mod p1_tests;

#[cfg(test)]
#[path = "structurizer_p2_tests.rs"]
mod p2_tests;
