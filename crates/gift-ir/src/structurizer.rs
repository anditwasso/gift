//! CFG-to-Structured-AST reconstructor over [`UpqFunctionArena`].
//!
//! Recovers structured control flow and clean expressions from flat `GPQ-SSA`
//! basic-block CFGs using [`DomTree`] dominance, immediate post-dominator merge
//! detection, natural-loop analysis ([`compute_loops`]), and single-use pure
//! expression inlining:
//!
//! 1. **Hammock `IfElse` Reconstruction**: detects two-way branches whose arms
//!    either diverge/return or reconverge at an immediate post-dominator merge
//!    block, lowering merge `Phi` nodes into either direct `if-else` returns or
//!    pre-declared mutable bindings with per-arm `Assign` updates.
//! 2. **Natural-Loop `WhileLoop` Structurization**: identifies reducible natural
//!    loops (`dom.dominates(header, latch)`) with header exit checks (including
//!    inverted exit conditions), lowering header `Phi` nodes into pre-loop
//!    initializations and hazard-free back-edge updates.
//! 3. **Single-Use Pure Expression Inlining**: inlines `ConstInt`, `ConstBool`,
//!    `Param`, and single-use pure arithmetic/comparison/unary/select expressions
//!    directly into their consumer.
//! 4. **Fail-Closed Irreducible Fallback**: returns
//!    [`StructuredResult::IrreducibleFallback`] cleanly for irreducible multi-entry
//!    loops or unsupported unstructured control flow.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeSet`/`Vec` only).

use std::collections::BTreeSet;

use crate::dom::{CfgView, DomTree, LoopForest, NaturalLoop, compute_loops};
use crate::module::{CmpPred, TY_BOOL};
use crate::upq::{BlockId, NodeFlags, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Structured statement reconstructed from a `GPQ-SSA` control-flow graph.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum StructuredStmt {
    /// Immutable or mutable local binding introducing `node_id`.
    Let {
        /// Originating SSA [`NodeId`] raw index (or synthetic temporary index).
        node_id: u32,
        /// Deterministic human-readable name hint (e.g., `"v3"`).
        name_hint: String,
        /// Initializer expression.
        expr: StructuredExpr,
    },
    /// Mutation of a previously declared `Phi` binding on a CFG edge.
    Assign {
        /// Target binding [`NodeId`] raw index.
        target_id: u32,
        /// Value assigned along the incoming edge.
        expr: StructuredExpr,
    },
    /// Structured two-way conditional branch.
    IfElse {
        /// Branch condition expression.
        cond: StructuredExpr,
        /// Statements executed when `cond` is true.
        then_body: Vec<StructuredStmt>,
        /// Statements executed when `cond` is false.
        else_body: Vec<StructuredStmt>,
    },
    /// Structured pre-tested natural loop.
    WhileLoop {
        /// Loop continuation condition evaluated at the header.
        cond: StructuredExpr,
        /// Loop body statements executed while `cond` holds.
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
        /// Underlying `GPQ-SSA` binary [`OpCode`].
        op: OpCode,
        /// Left-hand operand expression.
        lhs: Box<StructuredExpr>,
        /// Right-hand operand expression.
        rhs: Box<StructuredExpr>,
    },
    /// Integer or floating-point comparison with raw [`CmpPred`] discriminant.
    Cmp {
        /// Raw comparison predicate discriminant (`CmpPred::as_u32`).
        pred: u32,
        /// Left-hand operand expression.
        lhs: Box<StructuredExpr>,
        /// Right-hand operand expression.
        rhs: Box<StructuredExpr>,
    },
    /// Unary arithmetic, bitwise, or scalar cast operation.
    Unary {
        /// Underlying `GPQ-SSA` unary [`OpCode`].
        op: OpCode,
        /// Input operand expression.
        val: Box<StructuredExpr>,
    },
    /// Direct function call expression.
    Call {
        /// Callee function definition identifier.
        callee_id: u64,
        /// Evaluated argument expressions in call order.
        args: Vec<StructuredExpr>,
    },
    /// Pure conditional selection (`if cond { t } else { f }`).
    Select {
        /// Boolean selector condition.
        cond: Box<StructuredExpr>,
        /// Value chosen when `cond` is true.
        t: Box<StructuredExpr>,
        /// Value chosen when `cond` is false.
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

/// Maximum recursion depth when inlining nested pure expressions.
const MAX_INLINE_DEPTH: usize = 256;

/// Internal marker signalling fail-closed fallback to [`StructuredResult::IrreducibleFallback`].
struct Fallback;

/// Reconstructs a structured AST from a `GPQ-SSA` [`UpqFunctionArena`].
///
/// Uses [`DomTree`] dominance, reversed-CFG post-dominance for immediate merge
/// block detection, [`compute_loops`] natural-loop analysis, and single-use pure
/// expression inlining. Returns [`StructuredResult::IrreducibleFallback`] if the
/// CFG is irreducible or contains unstructured control flow that cannot be
/// cleanly represented with `IfElse` and `WhileLoop`.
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

    let next_temp_id = u32::try_from(arena.nodes.len()).unwrap_or(u32::MAX);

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
        next_temp_id,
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
    fn alloc_temp_id(&mut self) -> u32 {
        let id = self.next_temp_id;
        self.next_temp_id = self.next_temp_id.saturating_add(1);
        id
    }

    fn immediate_merge(&self, block: BlockId) -> Option<BlockId> {
        let ipdom = self.postdom.idom(block);
        if ipdom.is_none() || ipdom == self.virtual_exit {
            None
        } else {
            Some(ipdom)
        }
    }

    fn structurize_region(
        &mut self,
        start: BlockId,
        stop: Option<BlockId>,
        direct_ret: Option<(BlockId, NodeId)>,
        initial_prev: Option<BlockId>,
        out: &mut Vec<StructuredStmt>,
    ) -> Result<(), Fallback> {
        let mut cur = start;
        let mut prev_blk = initial_prev;
        let mut visited_in_region: BTreeSet<BlockId> = BTreeSet::new();

        while Some(cur) != stop {
            if cur.is_none() || !self.dom.is_reachable(cur) {
                return Err(Fallback);
            }
            if !visited_in_region.insert(cur) {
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

            let Some(span) = self.arena.block(cur).copied() else {
                return Err(Fallback);
            };
            let start_idx = span.node_start as usize;
            let end_idx = start_idx
                .saturating_add(span.node_len as usize)
                .min(self.arena.nodes.len());

            // Emit non-terminator statements in this block.
            for (offset, &node) in self.arena.nodes[start_idx..end_idx].iter().enumerate() {
                let idx = start_idx + offset;
                let nid = NodeId(idx as u32);
                let Some(op) = node.opcode() else {
                    return Err(Fallback);
                };
                if op.is_terminator() || op == OpCode::Nop {
                    continue;
                }
                if op == OpCode::Phi {
                    if !self.declared_phis.contains(&nid) {
                        let init_expr = prev_blk
                            .and_then(|p| phi_incoming_value(self.arena, &self.cfg, cur, &node, p))
                            .map_or_else(
                                || default_init_for_node(self.arena, nid),
                                |val_id| self.lower_expr(val_id, 0),
                            );
                        out.push(StructuredStmt::Let {
                            node_id: nid.raw(),
                            name_hint: format!("v{}", nid.raw()),
                            expr: init_expr,
                        });
                        self.declared_phis.insert(nid);
                    }
                    continue;
                }
                if self.inlined[idx] {
                    continue;
                }
                let expr = self.lower_node_expr(nid, 0)?;
                out.push(StructuredStmt::Let {
                    node_id: nid.raw(),
                    name_hint: format!("v{}", nid.raw()),
                    expr,
                });
            }

            // Inspect the block terminator.
            let Some(term) = self.arena.nodes[start_idx..end_idx]
                .iter()
                .rev()
                .copied()
                .find(|n| n.opcode().is_some_and(OpCode::is_terminator))
            else {
                break;
            };
            let Some(term_op) = term.opcode() else {
                return Err(Fallback);
            };

            match term_op {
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
                        let ret_expr = self.lower_phi_incoming(ret_blk, ret_phi, cur)?;
                        out.push(StructuredStmt::Return(ret_expr));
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
                    let cond = self.lower_expr(NodeId(term.a), 0);
                    let t_blk = BlockId(term.b);
                    let f_blk = BlockId(term.c);
                    let merge = self.immediate_merge(cur);

                    if merge == stop {
                        let mut then_body = Vec::new();
                        let mut else_body = Vec::new();
                        self.structurize_branch_arm(
                            cur,
                            t_blk,
                            stop,
                            direct_ret,
                            false,
                            &mut then_body,
                        )?;
                        self.structurize_branch_arm(
                            cur,
                            f_blk,
                            stop,
                            direct_ret,
                            false,
                            &mut else_body,
                        )?;
                        out.push(StructuredStmt::IfElse {
                            cond,
                            then_body,
                            else_body,
                        });
                        break;
                    }

                    if let Some(m) = merge {
                        if !self.dom.dominates(cur, m) {
                            return Err(Fallback);
                        }

                        if stop.is_none()
                            && let Some(ret_phi) = self.direct_return_phi_merge(m)
                        {
                            let child_ret = Some((m, ret_phi));
                            let mut then_body = Vec::new();
                            let mut else_body = Vec::new();
                            self.structurize_branch_arm(
                                cur,
                                t_blk,
                                Some(m),
                                child_ret,
                                false,
                                &mut then_body,
                            )?;
                            self.structurize_branch_arm(
                                cur,
                                f_blk,
                                Some(m),
                                child_ret,
                                false,
                                &mut else_body,
                            )?;
                            out.push(StructuredStmt::IfElse {
                                cond,
                                then_body,
                                else_body,
                            });
                            break;
                        }

                        let direct_from_cur = t_blk == m || f_blk == m;
                        self.declare_merge_phis(
                            m,
                            if direct_from_cur { Some(cur) } else { None },
                            out,
                        );

                        let mut then_body = Vec::new();
                        let mut else_body = Vec::new();
                        self.structurize_branch_arm(
                            cur,
                            t_blk,
                            Some(m),
                            None,
                            t_blk == m && direct_from_cur,
                            &mut then_body,
                        )?;
                        self.structurize_branch_arm(
                            cur,
                            f_blk,
                            Some(m),
                            None,
                            f_blk == m && direct_from_cur,
                            &mut else_body,
                        )?;
                        out.push(StructuredStmt::IfElse {
                            cond,
                            then_body,
                            else_body,
                        });
                        prev_blk = Some(cur);
                        cur = m;
                    } else {
                        let mut then_body = Vec::new();
                        let mut else_body = Vec::new();
                        self.structurize_region(
                            t_blk,
                            None,
                            direct_ret,
                            Some(cur),
                            &mut then_body,
                        )?;
                        self.structurize_region(
                            f_blk,
                            None,
                            direct_ret,
                            Some(cur),
                            &mut else_body,
                        )?;
                        out.push(StructuredStmt::IfElse {
                            cond,
                            then_body,
                            else_body,
                        });
                        break;
                    }
                }
                _ => return Err(Fallback),
            }
        }

        Ok(())
    }

    fn structurize_branch_arm(
        &mut self,
        branch_blk: BlockId,
        arm_target: BlockId,
        merge_stop: Option<BlockId>,
        direct_ret: Option<(BlockId, NodeId)>,
        pre_initialized_from_branch: bool,
        arm_out: &mut Vec<StructuredStmt>,
    ) -> Result<(), Fallback> {
        if let Some((ret_blk, ret_phi)) = direct_ret
            && arm_target == ret_blk
        {
            let ret_expr = self.lower_phi_incoming(ret_blk, ret_phi, branch_blk)?;
            arm_out.push(StructuredStmt::Return(ret_expr));
            return Ok(());
        }
        if Some(arm_target) == merge_stop {
            if !pre_initialized_from_branch {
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

        // Find the preheader / external entry predecessor for header Phi initialization.
        let external_pred = prev_blk.filter(|p| !loop_blocks.contains(p)).or_else(|| {
            self.cfg
                .preds(header)
                .iter()
                .copied()
                .find(|p| self.dom.is_reachable(*p) && !loop_blocks.contains(p))
        });

        let header_phis = collect_block_phis(self.arena, header);
        for &phi_id in &header_phis {
            if self.declared_phis.contains(&phi_id) {
                continue;
            }
            let init_expr = external_pred
                .and_then(|p| {
                    let phi_node = self.arena.node(phi_id)?;
                    phi_incoming_value(self.arena, &self.cfg, header, phi_node, p)
                })
                .map_or_else(
                    || default_init_for_node(self.arena, phi_id),
                    |val_id| self.lower_expr(val_id, 0),
                );
            out.push(StructuredStmt::Let {
                node_id: phi_id.raw(),
                name_hint: format!("v{}", phi_id.raw()),
                expr: init_expr,
            });
            self.declared_phis.insert(phi_id);
        }

        let Some(span) = self.arena.block(header).copied() else {
            return Err(Fallback);
        };
        let start_idx = span.node_start as usize;
        let end_idx = start_idx
            .saturating_add(span.node_len as usize)
            .min(self.arena.nodes.len());

        // Header must not contain non-inlined side-effectful instructions before Branch.
        for (offset, &node) in self.arena.nodes[start_idx..end_idx].iter().enumerate() {
            let idx = start_idx + offset;
            let Some(op) = node.opcode() else {
                return Err(Fallback);
            };
            if op == OpCode::Phi || op == OpCode::Nop || op.is_terminator() {
                continue;
            }
            if !self.inlined[idx] && !is_pure_expr_node(&node) {
                return Err(Fallback);
            }
        }

        let Some(term) = self.arena.nodes[start_idx..end_idx]
            .iter()
            .rev()
            .copied()
            .find(|n| n.opcode().is_some_and(OpCode::is_terminator))
        else {
            return Err(Fallback);
        };
        if term.opcode() != Some(OpCode::Branch) {
            return Err(Fallback);
        }

        let cond_id = NodeId(term.a);
        let t_blk = BlockId(term.b);
        let f_blk = BlockId(term.c);

        let t_in_loop = loop_blocks.contains(&t_blk);
        let f_in_loop = loop_blocks.contains(&f_blk);

        let (body_entry, exit_block, loop_cond) = if t_in_loop && !f_in_loop {
            (t_blk, f_blk, self.lower_header_cond(cond_id, header)?)
        } else if f_in_loop && !t_in_loop {
            let raw_cond = self.lower_header_cond(cond_id, header)?;
            (f_blk, t_blk, invert_bool_expr(raw_cond))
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

        out.push(StructuredStmt::WhileLoop {
            cond: loop_cond,
            body,
        });

        Ok(exit_block)
    }

    fn lower_header_cond(&self, cond_id: NodeId, header: BlockId) -> Result<StructuredExpr, Fallback> {
        self.lower_expr_in_header(cond_id, header, 0)
    }

    fn lower_expr_in_header(
        &self,
        nid: NodeId,
        header: BlockId,
        depth: usize,
    ) -> Result<StructuredExpr, Fallback> {
        if depth > MAX_INLINE_DEPTH || nid.is_none() {
            return Ok(StructuredExpr::Var(nid.raw()));
        }
        let Some(&node) = self.arena.node(nid) else {
            return Ok(StructuredExpr::Var(nid.raw()));
        };
        let Some(op) = node.opcode() else {
            return Err(Fallback);
        };
        match op {
            OpCode::ConstInt => Ok(StructuredExpr::ConstInt(const_int_value(&node).unwrap_or(0))),
            OpCode::ConstBool => Ok(StructuredExpr::ConstBool(
                const_bool_value(&node).unwrap_or(false),
            )),
            OpCode::Param => Ok(StructuredExpr::Param(node.a)),
            OpCode::Phi => Ok(StructuredExpr::Var(nid.raw())),
            _ => {
                let in_header = self.arena.block(header).is_some_and(|span| {
                    let s = span.node_start;
                    let e = s.saturating_add(span.node_len);
                    nid.raw() >= s && nid.raw() < e
                });
                if self.inlined[nid.index()] || (in_header && is_pure_expr_node(&node)) {
                    self.lower_node_expr_with_header(nid, header, depth + 1)
                } else {
                    Ok(StructuredExpr::Var(nid.raw()))
                }
            }
        }
    }

    fn lower_node_expr_with_header(
        &self,
        nid: NodeId,
        header: BlockId,
        depth: usize,
    ) -> Result<StructuredExpr, Fallback> {
        let Some(&node) = self.arena.node(nid) else {
            return Err(Fallback);
        };
        let Some(op) = node.opcode() else {
            return Err(Fallback);
        };
        match op {
            OpCode::ConstInt => Ok(StructuredExpr::ConstInt(const_int_value(&node).unwrap_or(0))),
            OpCode::ConstBool => Ok(StructuredExpr::ConstBool(
                const_bool_value(&node).unwrap_or(false),
            )),
            OpCode::Param => Ok(StructuredExpr::Param(node.a)),
            OpCode::ICmp | OpCode::FCmp => Ok(StructuredExpr::Cmp {
                pred: node.c,
                lhs: Box::new(self.lower_expr_in_header(NodeId(node.a), header, depth)?),
                rhs: Box::new(self.lower_expr_in_header(NodeId(node.b), header, depth)?),
            }),
            op if is_binary_op(op) => Ok(StructuredExpr::Binary {
                op,
                lhs: Box::new(self.lower_expr_in_header(NodeId(node.a), header, depth)?),
                rhs: Box::new(self.lower_expr_in_header(NodeId(node.b), header, depth)?),
            }),
            op if is_unary_op(op) => Ok(StructuredExpr::Unary {
                op,
                val: Box::new(self.lower_expr_in_header(NodeId(node.a), header, depth)?),
            }),
            OpCode::Select | OpCode::CtSelect => Ok(StructuredExpr::Select {
                cond: Box::new(self.lower_expr_in_header(NodeId(node.a), header, depth)?),
                t: Box::new(self.lower_expr_in_header(NodeId(node.b), header, depth)?),
                f: Box::new(self.lower_expr_in_header(NodeId(node.c), header, depth)?),
            }),
            _ => self.lower_node_expr(nid, depth),
        }
    }

    fn direct_return_phi_merge(&self, merge: BlockId) -> Option<NodeId> {
        if self.loop_forest.loop_by_header(merge).is_some() {
            return None;
        }
        let span = self.arena.block(merge)?;
        let start_idx = span.node_start as usize;
        let end_idx = start_idx
            .saturating_add(span.node_len as usize)
            .min(self.arena.nodes.len());

        let mut phi_id: Option<NodeId> = None;
        let mut ret_val: Option<u32> = None;

        for (offset, &node) in self.arena.nodes[start_idx..end_idx].iter().enumerate() {
            let idx = start_idx + offset;
            let op = node.opcode()?;
            match op {
                OpCode::Nop => {}
                OpCode::Phi => {
                    if phi_id.is_some() {
                        return None;
                    }
                    phi_id = Some(NodeId(idx as u32));
                }
                OpCode::Return => {
                    ret_val = Some(node.a);
                }
                _ => return None,
            }
        }

        let pid = phi_id?;
        if ret_val == Some(pid.raw()) {
            Some(pid)
        } else {
            None
        }
    }

    fn declare_merge_phis(
        &mut self,
        merge: BlockId,
        init_from_pred: Option<BlockId>,
        out: &mut Vec<StructuredStmt>,
    ) {
        let phis = collect_block_phis(self.arena, merge);
        for phi_id in phis {
            if self.declared_phis.contains(&phi_id) {
                continue;
            }
            let init_expr = init_from_pred
                .and_then(|p| {
                    let phi_node = self.arena.node(phi_id)?;
                    phi_incoming_value(self.arena, &self.cfg, merge, phi_node, p)
                })
                .map_or_else(
                    || default_init_for_node(self.arena, phi_id),
                    |val_id| self.lower_expr(val_id, 0),
                );
            out.push(StructuredStmt::Let {
                node_id: phi_id.raw(),
                name_hint: format!("v{}", phi_id.raw()),
                expr: init_expr,
            });
            self.declared_phis.insert(phi_id);
        }
    }

    fn lower_phi_incoming(
        &self,
        phi_block: BlockId,
        phi_id: NodeId,
        from_pred: BlockId,
    ) -> Result<StructuredExpr, Fallback> {
        let Some(phi_node) = self.arena.node(phi_id) else {
            return Err(Fallback);
        };
        let Some(val_id) = phi_incoming_value(self.arena, &self.cfg, phi_block, phi_node, from_pred)
        else {
            return Err(Fallback);
        };
        Ok(self.lower_expr(val_id, 0))
    }

    fn emit_edge_phi_assigns(
        &mut self,
        from_blk: BlockId,
        to_blk: BlockId,
        out: &mut Vec<StructuredStmt>,
    ) -> Result<(), Fallback> {
        let phis = collect_block_phis(self.arena, to_blk);
        let mut updates: Vec<(u32, StructuredExpr)> = Vec::new();
        for phi_id in phis {
            if !self.declared_phis.contains(&phi_id) {
                continue;
            }
            let expr = self.lower_phi_incoming(to_blk, phi_id, from_blk)?;
            if expr != StructuredExpr::Var(phi_id.raw()) {
                updates.push((phi_id.raw(), expr));
            }
        }

        if updates.is_empty() {
            return Ok(());
        }

        // Detect read-after-write hazards among parallel Phi edge updates
        // (e.g., `a = b; b = a + b` in iterative Fibonacci).
        let mut has_hazard = false;
        for (i, (written_id, _)) in updates.iter().enumerate() {
            if updates[i + 1..]
                .iter()
                .any(|(_, rhs)| expr_references_var(rhs, *written_id))
            {
                has_hazard = true;
                break;
            }
        }

        if has_hazard {
            let mut temps: Vec<(u32, u32)> = Vec::with_capacity(updates.len());
            for (target_id, expr) in updates {
                let tmp_id = self.alloc_temp_id();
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
        if depth > MAX_INLINE_DEPTH || nid.is_none() {
            return StructuredExpr::Var(nid.raw());
        }
        let Some(&node) = self.arena.node(nid) else {
            return StructuredExpr::Var(nid.raw());
        };
        match node.opcode() {
            Some(OpCode::ConstInt) => {
                StructuredExpr::ConstInt(const_int_value(&node).unwrap_or(0))
            }
            Some(OpCode::ConstBool) => {
                StructuredExpr::ConstBool(const_bool_value(&node).unwrap_or(false))
            }
            Some(OpCode::Param) => StructuredExpr::Param(node.a),
            Some(_) if self.inlined[nid.index()] => self
                .lower_node_expr(nid, depth + 1)
                .unwrap_or(StructuredExpr::Var(nid.raw())),
            _ => StructuredExpr::Var(nid.raw()),
        }
    }

    fn lower_node_expr(&self, nid: NodeId, depth: usize) -> Result<StructuredExpr, Fallback> {
        let Some(&node) = self.arena.node(nid) else {
            return Err(Fallback);
        };
        let Some(op) = node.opcode() else {
            return Err(Fallback);
        };
        match op {
            OpCode::ConstInt => Ok(StructuredExpr::ConstInt(const_int_value(&node).unwrap_or(0))),
            OpCode::ConstBool => Ok(StructuredExpr::ConstBool(
                const_bool_value(&node).unwrap_or(false),
            )),
            OpCode::Param => Ok(StructuredExpr::Param(node.a)),
            OpCode::ICmp | OpCode::FCmp => Ok(StructuredExpr::Cmp {
                pred: node.c,
                lhs: Box::new(self.lower_expr(NodeId(node.a), depth)),
                rhs: Box::new(self.lower_expr(NodeId(node.b), depth)),
            }),
            op if is_binary_op(op) => Ok(StructuredExpr::Binary {
                op,
                lhs: Box::new(self.lower_expr(NodeId(node.a), depth)),
                rhs: Box::new(self.lower_expr(NodeId(node.b), depth)),
            }),
            op if is_unary_op(op) => Ok(StructuredExpr::Unary {
                op,
                val: Box::new(self.lower_expr(NodeId(node.a), depth)),
            }),
            OpCode::Select | OpCode::CtSelect => Ok(StructuredExpr::Select {
                cond: Box::new(self.lower_expr(NodeId(node.a), depth)),
                t: Box::new(self.lower_expr(NodeId(node.b), depth)),
                f: Box::new(self.lower_expr(NodeId(node.c), depth)),
            }),
            OpCode::Call => {
                let callee_id = u64::from(node.a);
                let mut args = Vec::new();
                if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
                    if let Some(slice) = self.arena.ext_slice(node.b, node.c) {
                        for &raw in slice {
                            if raw != NodeId::NONE.raw() {
                                args.push(self.lower_expr(NodeId(raw), depth));
                            }
                        }
                    }
                } else {
                    if node.b != NodeId::NONE.raw() {
                        args.push(self.lower_expr(NodeId(node.b), depth));
                    }
                    if node.c != NodeId::NONE.raw() {
                        args.push(self.lower_expr(NodeId(node.c), depth));
                    }
                }
                Ok(StructuredExpr::Call { callee_id, args })
            }
            _ => Ok(StructuredExpr::Var(nid.raw())),
        }
    }
}

// ============================================================================
// CFG, Post-Dominator, Inlining, and Expression Helpers
// ============================================================================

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
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let bid = BlockId(b_idx as u32);
        let start = span.node_start as usize;
        let end = start.saturating_add(span.node_len as usize).min(map.len());
        for slot in &mut map[start..end] {
            *slot = bid;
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

    for &blk in dom.rpo() {
        let Some(span) = arena.block(blk) else {
            continue;
        };
        let start = span.node_start as usize;
        let end = start.saturating_add(span.node_len as usize).min(n);
        for (offset, node) in arena.nodes[start..end].iter().enumerate() {
            let user_id = NodeId((start + offset) as u32);
            visit_node_operands(arena, cfg, blk, node, |raw| {
                if raw != NodeId::NONE.raw() {
                    let def_idx = raw as usize;
                    if def_idx < n {
                        use_count[def_idx] = use_count[def_idx].saturating_add(1);
                        if use_count[def_idx] == 1 {
                            single_user[def_idx] = user_id;
                        } else {
                            single_user[def_idx] = NodeId::NONE;
                        }
                    }
                }
            });
        }
    }

    let mut inlined = vec![false; n];
    for (idx, node) in arena.nodes.iter().enumerate() {
        let Some(op) = node.opcode() else {
            continue;
        };
        match op {
            OpCode::ConstInt | OpCode::ConstBool | OpCode::Param => {
                inlined[idx] = true;
            }
            _ if is_pure_expr_node(node) => {
                if use_count[idx] == 0 {
                    // Dead pure expression: omit from structured output.
                    inlined[idx] = true;
                } else if use_count[idx] == 1 && single_user[idx].is_some() {
                    let user = single_user[idx];
                    let def_blk = node_to_block[idx];
                    let use_blk = node_to_block[user.index()];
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
                    if same_block || phi_edge_from_def {
                        inlined[idx] = true;
                    }
                }
            }
            _ => {}
        }
    }

    inlined
}

fn collect_block_phis(arena: &UpqFunctionArena, block: BlockId) -> Vec<NodeId> {
    let mut phis = Vec::new();
    let Some(span) = arena.block(block) else {
        return phis;
    };
    let start = span.node_start as usize;
    let end = start
        .saturating_add(span.node_len as usize)
        .min(arena.nodes.len());
    for (offset, node) in arena.nodes[start..end].iter().enumerate() {
        if node.opcode() == Some(OpCode::Phi) {
            phis.push(NodeId((start + offset) as u32));
        }
    }
    phis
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
        let slice = arena.ext_slice(phi_node.a, phi_node.b)?;
        for pair in slice.as_chunks::<2>().0 {
            if BlockId(pair[0]) == from_pred && pair[1] != NodeId::NONE.raw() {
                return Some(NodeId(pair[1]));
            }
        }
        None
    } else {
        let preds = cfg.preds(phi_block);
        let operands = [phi_node.a, phi_node.b, phi_node.c];
        for (&pred, &val_raw) in preds.iter().zip(operands.iter()) {
            if pred == from_pred && val_raw != NodeId::NONE.raw() {
                return Some(NodeId(val_raw));
            }
        }
        None
    }
}

fn default_init_for_node(arena: &UpqFunctionArena, nid: NodeId) -> StructuredExpr {
    if arena.node_type(nid) == Some(TY_BOOL) {
        StructuredExpr::ConstBool(false)
    } else {
        StructuredExpr::ConstInt(0)
    }
}

fn const_int_value(node: &UpqNode) -> Option<i64> {
    if node.opcode() != Some(OpCode::ConstInt) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Imm64 => node.imm64().map(|v| v as i64),
        OperandEnc::Inline3 => Some(i64::from(node.a as i32)),
        _ => None,
    }
}

fn const_bool_value(node: &UpqNode) -> Option<bool> {
    if node.opcode() != Some(OpCode::ConstBool) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Inline3 => Some(node.a != 0),
        OperandEnc::Imm64 => node.imm64().map(|v| v != 0),
        _ => None,
    }
}

const fn is_binary_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IDivU
            | OpCode::IRemS
            | OpCode::IRemU
            | OpCode::FAdd
            | OpCode::FSub
            | OpCode::FMul
            | OpCode::FDiv
            | OpCode::FRem
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::Shl
            | OpCode::ShrU
            | OpCode::ShrS
    )
}

const fn is_unary_op(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::INeg
            | OpCode::FNeg
            | OpCode::BitNot
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::IntToFloat
            | OpCode::FloatToInt
    )
}

fn is_pure_expr_node(node: &UpqNode) -> bool {
    let Some(op) = node.opcode() else {
        return false;
    };
    if !op.is_pure() || op.is_terminator() {
        return false;
    }
    let forbidden = NodeFlags::IS_TERMINATOR
        | NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    if (node.flags & forbidden) != 0 {
        return false;
    }
    is_binary_op(op)
        || is_unary_op(op)
        || matches!(
            op,
            OpCode::ICmp | OpCode::FCmp | OpCode::Select | OpCode::CtSelect
        )
}

fn invert_bool_expr(expr: StructuredExpr) -> StructuredExpr {
    match expr {
        StructuredExpr::ConstBool(b) => StructuredExpr::ConstBool(!b),
        StructuredExpr::Cmp { pred, lhs, rhs } => {
            if let Some(p) = CmpPred::from_u32(pred) {
                let inv = match p {
                    CmpPred::Eq => CmpPred::Ne,
                    CmpPred::Ne => CmpPred::Eq,
                    CmpPred::LtS => CmpPred::GeS,
                    CmpPred::LeS => CmpPred::GtS,
                    CmpPred::GtS => CmpPred::LeS,
                    CmpPred::GeS => CmpPred::LtS,
                    CmpPred::LtU => CmpPred::GeU,
                    CmpPred::LeU => CmpPred::GtU,
                    CmpPred::GtU => CmpPred::LeU,
                    CmpPred::GeU => CmpPred::LtU,
                };
                StructuredExpr::Cmp {
                    pred: inv.as_u32(),
                    lhs,
                    rhs,
                }
            } else {
                StructuredExpr::Unary {
                    op: OpCode::BitNot,
                    val: Box::new(StructuredExpr::Cmp { pred, lhs, rhs }),
                }
            }
        }
        other => StructuredExpr::Unary {
            op: OpCode::BitNot,
            val: Box::new(other),
        },
    }
}

fn expr_references_var(expr: &StructuredExpr, var_id: u32) -> bool {
    match expr {
        StructuredExpr::Var(id) => *id == var_id,
        StructuredExpr::ConstInt(_)
        | StructuredExpr::ConstBool(_)
        | StructuredExpr::Param(_) => false,
        StructuredExpr::Binary { lhs, rhs, .. } | StructuredExpr::Cmp { lhs, rhs, .. } => {
            expr_references_var(lhs, var_id) || expr_references_var(rhs, var_id)
        }
        StructuredExpr::Unary { val, .. } => expr_references_var(val, var_id),
        StructuredExpr::Call { args, .. } => {
            args.iter().any(|arg| expr_references_var(arg, var_id))
        }
        StructuredExpr::Select { cond, t, f } => {
            expr_references_var(cond, var_id)
                || expr_references_var(t, var_id)
                || expr_references_var(f, var_id)
        }
    }
}

fn visit_node_operands(
    arena: &UpqFunctionArena,
    cfg: &CfgView,
    blk: BlockId,
    node: &UpqNode,
    mut visit: impl FnMut(u32),
) {
    let Some(op) = node.opcode() else {
        return;
    };
    let enc = node.meta_decoded().operand_enc();
    match op {
        OpCode::Nop
        | OpCode::Param
        | OpCode::Jump
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::ConstInt
        | OpCode::ConstFloat
        | OpCode::ConstBool
        | OpCode::ConstSym
        | OpCode::ConstUnit
        | OpCode::ZeroInit
        | OpCode::StackSlot
        | OpCode::Fence
        | OpCode::EvidenceGet
        | OpCode::EvidencePop
        | OpCode::EpochBarrier
        | OpCode::CostTick
        | OpCode::PotentialShift => {}

        OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt
        | OpCode::INeg
        | OpCode::FNeg
        | OpCode::BitNot
        | OpCode::Load
        | OpCode::FieldAddr
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::EndLoan
        | OpCode::Alloc
        | OpCode::Dup
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::CowCheck
        | OpCode::TupleProj
        | OpCode::StructProj
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::EffResume
        | OpCode::EffAbort
        | OpCode::ClosureEnv
        | OpCode::Assert
        | OpCode::Assume
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CtDeclassify
        | OpCode::ZoneBridge
        | OpCode::VecSplat
        | OpCode::VecLoad
        | OpCode::VecReduce => {
            visit(node.a);
        }

        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::FAdd
        | OpCode::FSub
        | OpCode::FMul
        | OpCode::FDiv
        | OpCode::FRem
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrU
        | OpCode::ShrS
        | OpCode::ICmp
        | OpCode::FCmp
        | OpCode::Store
        | OpCode::IndexAddr
        | OpCode::SliceNew
        | OpCode::SliceGet
        | OpCode::EvidencePush
        | OpCode::VecStore
        | OpCode::VecBinOp
        | OpCode::VecShuffle => {
            visit(node.a);
            visit(node.b);
        }

        OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            visit(node.a);
            visit(node.b);
            visit(node.c);
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.b);
                visit(node.c);
            }
        }

        OpCode::CallIndirect => {
            visit(node.a);
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.b);
                visit(node.c);
            }
        }

        OpCode::Phi => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for pair in slice.as_chunks::<2>().0 {
                        visit(pair[1]);
                    }
                }
            } else {
                let pred_count = cfg.preds(blk).len().min(3);
                let operands = [node.a, node.b, node.c];
                for &slot in &operands[..pred_count] {
                    visit(slot);
                }
            }
        }

        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.a);
                visit(node.b);
                visit(node.c);
            }
        }

        OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        visit(slot);
                    }
                }
            } else {
                visit(node.b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, TY_I64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

    fn pure_const_int(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
    }

    fn pure_const_bool(val: bool) -> UpqNode {
        UpqNode::new(
            OpCode::ConstBool,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            u32::from(val),
            0,
            0,
        )
    }

    fn param_node(idx: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Param,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            0,
            0,
        )
    }

    fn pure_inline(op: OpCode, a: u32, b: u32, c: u32) -> UpqNode {
        UpqNode::new(
            op,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            a,
            b,
            c,
        )
    }

    fn call_1(callee_id: u32, arg0: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Call,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY,
            callee_id,
            arg0.raw(),
            NodeId::NONE.raw(),
        )
    }

    fn phi_ext(builder: &mut CfgBuilder, pairs: &[(BlockId, NodeId)]) -> UpqNode {
        let mut raw = Vec::with_capacity(pairs.len() * 2);
        for &(blk, val) in pairs {
            raw.push(blk.raw());
            raw.push(val.raw());
        }
        let (off, len) = builder.push_ext_operands(&raw);
        UpqNode::new(
            OpCode::Phi,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::ExtSlice,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            off,
            len,
            0,
        )
    }

    fn jump_node(target: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Jump,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            target.raw(),
            0,
            0,
        )
    }

    fn branch_node(cond: NodeId, t_blk: BlockId, f_blk: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Branch,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            t_blk.raw(),
            f_blk.raw(),
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Return,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
        )
    }

    fn trap_node() -> UpqNode {
        UpqNode::new(
            OpCode::Trap,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::BoundedAbort,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            0,
            0,
            0,
        )
    }

    #[test]
    fn fib_base_case_if_else_and_single_use_inlining() {
        // fn fib(n: i64) -> i64 {
        //     if n <= 1 { return n; } else { return fib(n - 1) + fib(n - 2); }
        // }
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let then_blk = b.new_block();
        let else_blk = b.new_block();

        b.switch_to_block(entry);
        let n = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let c1 = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let cmp = b.emit(
            pure_inline(OpCode::ICmp, n.raw(), c1.raw(), CmpPred::LeS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(
            branch_node(cmp, then_blk, else_blk),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.add_edge(entry, then_blk);
        b.add_edge(entry, else_blk);

        b.switch_to_block(then_blk);
        b.emit(ret_node(n), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(else_blk);
        let c1_else = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let n_minus_1 = b.emit(
            pure_inline(OpCode::ISub, n.raw(), c1_else.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let call1 = b.emit(call_1(7, n_minus_1), TY_I64, DebugSpan::DUMMY);
        let c2 = b.emit(pure_const_int(2), TY_I64, DebugSpan::DUMMY);
        let n_minus_2 = b.emit(
            pure_inline(OpCode::ISub, n.raw(), c2.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let call2 = b.emit(call_1(7, n_minus_2), TY_I64, DebugSpan::DUMMY);
        let sum = b.emit(
            pure_inline(OpCode::IAdd, call1.raw(), call2.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(7, 1);
        assert!(arena.validate());

        let result = structurize_function(&arena);
        let expected = StructuredResult::Structured(vec![StructuredStmt::IfElse {
            cond: StructuredExpr::Cmp {
                pred: CmpPred::LeS.as_u32(),
                lhs: Box::new(StructuredExpr::Param(0)),
                rhs: Box::new(StructuredExpr::ConstInt(1)),
            },
            then_body: vec![StructuredStmt::Return(StructuredExpr::Param(0))],
            else_body: vec![
                StructuredStmt::Let {
                    node_id: call1.raw(),
                    name_hint: format!("v{}", call1.raw()),
                    expr: StructuredExpr::Call {
                        callee_id: 7,
                        args: vec![StructuredExpr::Binary {
                            op: OpCode::ISub,
                            lhs: Box::new(StructuredExpr::Param(0)),
                            rhs: Box::new(StructuredExpr::ConstInt(1)),
                        }],
                    },
                },
                StructuredStmt::Let {
                    node_id: call2.raw(),
                    name_hint: format!("v{}", call2.raw()),
                    expr: StructuredExpr::Call {
                        callee_id: 7,
                        args: vec![StructuredExpr::Binary {
                            op: OpCode::ISub,
                            lhs: Box::new(StructuredExpr::Param(0)),
                            rhs: Box::new(StructuredExpr::ConstInt(2)),
                        }],
                    },
                },
                StructuredStmt::Return(StructuredExpr::Binary {
                    op: OpCode::IAdd,
                    lhs: Box::new(StructuredExpr::Var(call1.raw())),
                    rhs: Box::new(StructuredExpr::Var(call2.raw())),
                }),
            ],
        }]);

        assert_eq!(result, expected);
    }

    #[test]
    fn diamond_if_else_direct_return_and_phi_lowering() {
        // Case A: diamond merge block has only `p = phi(t, f); return p` -> direct if-else return.
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let then_blk = b.new_block();
        let else_blk = b.new_block();
        let merge = b.new_block();

        b.switch_to_block(entry);
        let x = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let c0 = b.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        let cond = b.emit(
            pure_inline(OpCode::ICmp, x.raw(), c0.raw(), CmpPred::GtS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(
            branch_node(cond, then_blk, else_blk),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.add_edge(entry, then_blk);
        b.add_edge(entry, else_blk);

        b.switch_to_block(then_blk);
        let c1_t = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let t_val = b.emit(
            pure_inline(OpCode::IAdd, x.raw(), c1_t.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(jump_node(merge), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(then_blk, merge);

        b.switch_to_block(else_blk);
        let c1_f = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let f_val = b.emit(
            pure_inline(OpCode::ISub, x.raw(), c1_f.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(jump_node(merge), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(else_blk, merge);

        b.switch_to_block(merge);
        let phi_node = phi_ext(&mut b, &[(then_blk, t_val), (else_blk, f_val)]);
        let phi = b.emit(phi_node, TY_I64, DebugSpan::DUMMY);
        b.emit(ret_node(phi), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(10, 1);
        assert!(arena.validate());

        assert_eq!(
            structurize_function(&arena),
            StructuredResult::Structured(vec![StructuredStmt::IfElse {
                cond: StructuredExpr::Cmp {
                    pred: CmpPred::GtS.as_u32(),
                    lhs: Box::new(StructuredExpr::Param(0)),
                    rhs: Box::new(StructuredExpr::ConstInt(0)),
                },
                then_body: vec![StructuredStmt::Return(StructuredExpr::Binary {
                    op: OpCode::IAdd,
                    lhs: Box::new(StructuredExpr::Param(0)),
                    rhs: Box::new(StructuredExpr::ConstInt(1)),
                })],
                else_body: vec![StructuredStmt::Return(StructuredExpr::Binary {
                    op: OpCode::ISub,
                    lhs: Box::new(StructuredExpr::Param(0)),
                    rhs: Box::new(StructuredExpr::ConstInt(1)),
                })],
            }])
        );

        // Case B: merge block continues after Phi (`return p * 2`) -> Let + per-arm Assign.
        let mut b2 = CfgBuilder::new();
        let entry2 = b2.new_block();
        let then2 = b2.new_block();
        let else2 = b2.new_block();
        let merge2 = b2.new_block();

        b2.switch_to_block(entry2);
        let x2 = b2.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let flag = b2.emit(pure_const_bool(true), TY_BOOL, DebugSpan::DUMMY);
        b2.emit(branch_node(flag, then2, else2), TY_UNIT, DebugSpan::DUMMY);
        b2.add_edge(entry2, then2);
        b2.add_edge(entry2, else2);

        b2.switch_to_block(then2);
        let ten = b2.emit(pure_const_int(10), TY_I64, DebugSpan::DUMMY);
        let t2 = b2.emit(
            pure_inline(OpCode::IAdd, x2.raw(), ten.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b2.emit(jump_node(merge2), TY_UNIT, DebugSpan::DUMMY);
        b2.add_edge(then2, merge2);

        b2.switch_to_block(else2);
        let twenty = b2.emit(pure_const_int(20), TY_I64, DebugSpan::DUMMY);
        let f2 = b2.emit(
            pure_inline(OpCode::ISub, x2.raw(), twenty.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b2.emit(jump_node(merge2), TY_UNIT, DebugSpan::DUMMY);
        b2.add_edge(else2, merge2);

        b2.switch_to_block(merge2);
        let phi2_node = phi_ext(&mut b2, &[(then2, t2), (else2, f2)]);
        let phi2 = b2.emit(phi2_node, TY_I64, DebugSpan::DUMMY);
        let two = b2.emit(pure_const_int(2), TY_I64, DebugSpan::DUMMY);
        let doubled = b2.emit(
            pure_inline(OpCode::IMul, phi2.raw(), two.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b2.emit(ret_node(doubled), TY_UNIT, DebugSpan::DUMMY);

        let arena2 = b2.finish(11, 1);
        assert!(arena2.validate());

        assert_eq!(
            structurize_function(&arena2),
            StructuredResult::Structured(vec![
                StructuredStmt::Let {
                    node_id: phi2.raw(),
                    name_hint: format!("v{}", phi2.raw()),
                    expr: StructuredExpr::ConstInt(0),
                },
                StructuredStmt::IfElse {
                    cond: StructuredExpr::ConstBool(true),
                    then_body: vec![StructuredStmt::Assign {
                        target_id: phi2.raw(),
                        expr: StructuredExpr::Binary {
                            op: OpCode::IAdd,
                            lhs: Box::new(StructuredExpr::Param(0)),
                            rhs: Box::new(StructuredExpr::ConstInt(10)),
                        },
                    }],
                    else_body: vec![StructuredStmt::Assign {
                        target_id: phi2.raw(),
                        expr: StructuredExpr::Binary {
                            op: OpCode::ISub,
                            lhs: Box::new(StructuredExpr::Param(0)),
                            rhs: Box::new(StructuredExpr::ConstInt(20)),
                        },
                    }],
                },
                StructuredStmt::Return(StructuredExpr::Binary {
                    op: OpCode::IMul,
                    lhs: Box::new(StructuredExpr::Var(phi2.raw())),
                    rhs: Box::new(StructuredExpr::ConstInt(2)),
                }),
            ])
        );
    }

    #[test]
    fn single_use_constant_inlining_preserves_multi_use_binding() {
        // let v2 = v0 - 1; return v2 * v2;
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let v0 = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let c1 = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let diff = b.emit(
            pure_inline(OpCode::ISub, v0.raw(), c1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sq = b.emit(
            pure_inline(OpCode::IMul, diff.raw(), diff.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(ret_node(sq), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(12, 1);
        assert!(arena.validate());

        assert_eq!(
            structurize_function(&arena),
            StructuredResult::Structured(vec![
                StructuredStmt::Let {
                    node_id: diff.raw(),
                    name_hint: format!("v{}", diff.raw()),
                    expr: StructuredExpr::Binary {
                        op: OpCode::ISub,
                        lhs: Box::new(StructuredExpr::Param(0)),
                        rhs: Box::new(StructuredExpr::ConstInt(1)),
                    },
                },
                StructuredStmt::Return(StructuredExpr::Binary {
                    op: OpCode::IMul,
                    lhs: Box::new(StructuredExpr::Var(diff.raw())),
                    rhs: Box::new(StructuredExpr::Var(diff.raw())),
                }),
            ])
        );
    }

    #[test]
    fn natural_while_loop_reconstruction() {
        // sum = 0; i = 0;
        // while i < n { sum = sum + i; i = i + 1; }
        // return sum;
        let mut b = CfgBuilder::new();
        let preheader = b.new_block();
        let header = b.new_block();
        let body = b.new_block();
        let exit = b.new_block();

        b.switch_to_block(preheader);
        let n = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let zero = b.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        b.emit(jump_node(header), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(preheader, header);

        b.switch_to_block(header);
        let acc_next_id = NodeId(7);
        let i_next_id = NodeId(9);
        let acc_phi_node = phi_ext(&mut b, &[(preheader, zero), (body, acc_next_id)]);
        let acc = b.emit(acc_phi_node, TY_I64, DebugSpan::DUMMY);
        let i_phi_node = phi_ext(&mut b, &[(preheader, zero), (body, i_next_id)]);
        let i = b.emit(i_phi_node, TY_I64, DebugSpan::DUMMY);
        let cond = b.emit(
            pure_inline(OpCode::ICmp, i.raw(), n.raw(), CmpPred::LtS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(branch_node(cond, body, exit), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(header, body);
        b.add_edge(header, exit);

        b.switch_to_block(body);
        let acc_next = b.emit(
            pure_inline(OpCode::IAdd, acc.raw(), i.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        assert_eq!(acc_next, acc_next_id);
        let one = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let i_next = b.emit(
            pure_inline(OpCode::IAdd, i.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        assert_eq!(i_next, i_next_id);
        b.emit(jump_node(header), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(body, header);

        b.switch_to_block(exit);
        b.emit(ret_node(acc), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(13, 1);
        assert!(arena.validate());

        assert_eq!(
            structurize_function(&arena),
            StructuredResult::Structured(vec![
                StructuredStmt::Let {
                    node_id: acc.raw(),
                    name_hint: format!("v{}", acc.raw()),
                    expr: StructuredExpr::ConstInt(0),
                },
                StructuredStmt::Let {
                    node_id: i.raw(),
                    name_hint: format!("v{}", i.raw()),
                    expr: StructuredExpr::ConstInt(0),
                },
                StructuredStmt::WhileLoop {
                    cond: StructuredExpr::Cmp {
                        pred: CmpPred::LtS.as_u32(),
                        lhs: Box::new(StructuredExpr::Var(i.raw())),
                        rhs: Box::new(StructuredExpr::Param(0)),
                    },
                    body: vec![
                        StructuredStmt::Assign {
                            target_id: acc.raw(),
                            expr: StructuredExpr::Binary {
                                op: OpCode::IAdd,
                                lhs: Box::new(StructuredExpr::Var(acc.raw())),
                                rhs: Box::new(StructuredExpr::Var(i.raw())),
                            },
                        },
                        StructuredStmt::Assign {
                            target_id: i.raw(),
                            expr: StructuredExpr::Binary {
                                op: OpCode::IAdd,
                                lhs: Box::new(StructuredExpr::Var(i.raw())),
                                rhs: Box::new(StructuredExpr::ConstInt(1)),
                            },
                        },
                    ],
                },
                StructuredStmt::Return(StructuredExpr::Var(acc.raw())),
            ])
        );
    }

    #[test]
    fn natural_while_loop_inverts_exit_on_true_branch() {
        // Header branches to exit when `i >= n`, else enters loop body.
        let mut b = CfgBuilder::new();
        let preheader = b.new_block();
        let header = b.new_block();
        let body = b.new_block();
        let exit = b.new_block();

        b.switch_to_block(preheader);
        let n = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let zero = b.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        b.emit(jump_node(header), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(preheader, header);

        b.switch_to_block(header);
        let i_next_id = NodeId(7);
        let i_phi_node = phi_ext(&mut b, &[(preheader, zero), (body, i_next_id)]);
        let i = b.emit(i_phi_node, TY_I64, DebugSpan::DUMMY);
        let done = b.emit(
            pure_inline(OpCode::ICmp, i.raw(), n.raw(), CmpPred::GeS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(branch_node(done, exit, body), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(header, exit);
        b.add_edge(header, body);

        b.switch_to_block(body);
        let one = b.emit(pure_const_int(1), TY_I64, DebugSpan::DUMMY);
        let i_next = b.emit(
            pure_inline(OpCode::IAdd, i.raw(), one.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        assert_eq!(i_next, i_next_id);
        b.emit(jump_node(header), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(body, header);

        b.switch_to_block(exit);
        b.emit(ret_node(i), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(14, 1);
        assert!(arena.validate());

        assert_eq!(
            structurize_function(&arena),
            StructuredResult::Structured(vec![
                StructuredStmt::Let {
                    node_id: i.raw(),
                    name_hint: format!("v{}", i.raw()),
                    expr: StructuredExpr::ConstInt(0),
                },
                StructuredStmt::WhileLoop {
                    cond: StructuredExpr::Cmp {
                        pred: CmpPred::LtS.as_u32(),
                        lhs: Box::new(StructuredExpr::Var(i.raw())),
                        rhs: Box::new(StructuredExpr::Param(0)),
                    },
                    body: vec![StructuredStmt::Assign {
                        target_id: i.raw(),
                        expr: StructuredExpr::Binary {
                            op: OpCode::IAdd,
                            lhs: Box::new(StructuredExpr::Var(i.raw())),
                            rhs: Box::new(StructuredExpr::ConstInt(1)),
                        },
                    }],
                },
                StructuredStmt::Return(StructuredExpr::Var(i.raw())),
            ])
        );
    }

    #[test]
    fn irreducible_two_entry_loop_returns_fallback() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        let b1 = b.new_block();
        let b2 = b.new_block();
        let b3 = b.new_block();

        b.switch_to_block(b0);
        let c = b.emit(pure_const_bool(true), TY_BOOL, DebugSpan::DUMMY);
        b.emit(branch_node(c, b1, b2), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b0, b1);
        b.add_edge(b0, b2);

        b.switch_to_block(b1);
        b.emit(branch_node(c, b2, b3), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b1, b2);
        b.add_edge(b1, b3);

        b.switch_to_block(b2);
        b.emit(branch_node(c, b1, b3), TY_UNIT, DebugSpan::DUMMY);
        b.add_edge(b2, b1);
        b.add_edge(b2, b3);

        b.switch_to_block(b3);
        let z = b.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        b.emit(ret_node(z), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(15, 1);
        assert!(arena.validate());
        assert_eq!(
            structurize_function(&arena),
            StructuredResult::IrreducibleFallback
        );
    }

    #[test]
    fn unary_select_and_trap_lowering() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        let ok_blk = b.new_block();
        let trap_blk = b.new_block();

        b.switch_to_block(entry);
        let x = b.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let zero = b.emit(pure_const_int(0), TY_I64, DebugSpan::DUMMY);
        let cond = b.emit(
            pure_inline(OpCode::ICmp, x.raw(), zero.raw(), CmpPred::GeS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        b.emit(
            branch_node(cond, ok_blk, trap_blk),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.add_edge(entry, ok_blk);
        b.add_edge(entry, trap_blk);

        b.switch_to_block(ok_blk);
        let neg_x = b.emit(
            pure_inline(OpCode::INeg, x.raw(), 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let is_pos = b.emit(
            pure_inline(OpCode::ICmp, x.raw(), zero.raw(), CmpPred::GtS.as_u32()),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let sel = b.emit(
            pure_inline(OpCode::Select, is_pos.raw(), x.raw(), neg_x.raw()),
            TY_I64,
            DebugSpan::DUMMY,
        );
        b.emit(ret_node(sel), TY_UNIT, DebugSpan::DUMMY);

        b.switch_to_block(trap_blk);
        b.emit(trap_node(), TY_UNIT, DebugSpan::DUMMY);

        let arena = b.finish(16, 1);
        assert!(arena.validate());

        assert_eq!(
            structurize_function(&arena),
            StructuredResult::Structured(vec![StructuredStmt::IfElse {
                cond: StructuredExpr::Cmp {
                    pred: CmpPred::GeS.as_u32(),
                    lhs: Box::new(StructuredExpr::Param(0)),
                    rhs: Box::new(StructuredExpr::ConstInt(0)),
                },
                then_body: vec![StructuredStmt::Return(StructuredExpr::Select {
                    cond: Box::new(StructuredExpr::Cmp {
                        pred: CmpPred::GtS.as_u32(),
                        lhs: Box::new(StructuredExpr::Param(0)),
                        rhs: Box::new(StructuredExpr::ConstInt(0)),
                    }),
                    t: Box::new(StructuredExpr::Param(0)),
                    f: Box::new(StructuredExpr::Unary {
                        op: OpCode::INeg,
                        val: Box::new(StructuredExpr::Param(0)),
                    }),
                })],
                else_body: vec![StructuredStmt::Trap],
            }])
        );
    }
}
