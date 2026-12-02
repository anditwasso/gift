#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Function-level UPQ-SSA memory safety driver for `gift-mem` (Layer 2).
//!
//! Walks a function's [`UpqFunctionArena`] (`nodes` and `block_spans`), populates
//! [`PlaceTrie`] for stack-slot allocation, loads, stores, and borrows, runs
//! NLL borrow checking and Perceus `forbid_cow_clone` (`CowCheck`) verification,
//! computes the deterministic LIFO drop plan, and emits canonical
//! [`gift_ir::diag::Diagnostic`] values on memory safety violations.

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::module::{IrFnSig, IrTypeInfo, UpqModule};
use gift_ir::span::Span;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode, ZoneTag,
};

use crate::nll::{
    BasicBlock, BorrowCfg, BorrowChecker, BorrowError, BorrowKind, MAX_LOANS, NllAnalysis, Point,
    Stmt, places_conflict,
};
use crate::perceus::{CowClonePolicy, Uniqueness};
use crate::place_trie::{Place, PlaceError, PlaceTrie};

/// Maximum static stack frame footprint permitted in Zone A functions (16 KiB).
pub const ZONE_A_MAX_STACK_BYTES: u32 = 16_384;

/// Perceus mutation/reuse strategy selected at a source span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerceusReuseKind {
    /// Uniquely owned allocation reused in-place with zero heap allocation.
    InPlaceReuse,
    /// Shared or borrowed allocation requiring copy-on-write / allocation fallback.
    CowFallback,
}

impl PerceusReuseKind {
    /// Returns the canonical string label for this reuse decision.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InPlaceReuse => "InPlaceReuse",
            Self::CowFallback => "CowFallback",
        }
    }
}

/// Structured Perceus reuse decision record for symmetric LSP/CLI observability.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PerceusReuseDecision {
    pub node_id: u32,
    pub target_slot: u32,
    pub span: Span,
    pub kind: PerceusReuseKind,
    pub reason: String,
}

/// Stack-slot interval and allocation-bound record for a UPQ-SSA function.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StackIntervalBound {
    pub slot_id: u32,
    pub span: Span,
    pub byte_size_estimate: u32,
    pub zero_alloc: bool,
    pub zone: ZoneTag,
}

/// Symmetric compiler observability projection exported by `gift-mem` for LSP/CLI.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObservabilityProjection {
    pub fn_name: String,
    pub zone: ZoneTag,
    pub total_stack_bytes_estimate: u32,
    pub reuse_decisions: Vec<PerceusReuseDecision>,
    pub stack_bounds: Vec<StackIntervalBound>,
}

impl ObservabilityProjection {
    /// Formats a human-readable LSP/CLI summary line ("what the compiler hides, LSP/CLI projects").
    #[must_use]
    pub fn to_summary_line(&self) -> String {
        let in_place = self
            .reuse_decisions
            .iter()
            .filter(|d| d.kind == PerceusReuseKind::InPlaceReuse)
            .count();
        let cow = self
            .reuse_decisions
            .iter()
            .filter(|d| d.kind == PerceusReuseKind::CowFallback)
            .count();
        format!(
            "fn `{}` ({:?}): stack={}B ({} slots), perceus=[InPlaceReuse:{}, CowFallback:{}]",
            self.fn_name,
            self.zone,
            self.total_stack_bytes_estimate,
            self.stack_bounds.len(),
            in_place,
            cow
        )
    }

    /// Formats a deterministic compact JSON projection for MCP/CLI consumption.
    #[must_use]
    pub fn to_json_summary(&self) -> String {
        let mut decisions = String::from("[");
        for (i, d) in self.reuse_decisions.iter().enumerate() {
            if i > 0 {
                decisions.push(',');
            }
            decisions.push_str(&format!(
                "{{\"node_id\":{},\"target_slot\":{},\"span\":[{},{}],\"kind\":\"{}\",\"reason\":\"{}\"}}",
                d.node_id,
                d.target_slot,
                d.span.start,
                d.span.end,
                d.kind.as_str(),
                d.reason.replace('\\', "\\\\").replace('"', "\\\"")
            ));
        }
        decisions.push(']');
        let mut bounds = String::from("[");
        for (i, b) in self.stack_bounds.iter().enumerate() {
            if i > 0 {
                bounds.push(',');
            }
            bounds.push_str(&format!(
                "{{\"slot_id\":{},\"span\":[{},{}],\"size_bytes\":{},\"align_bytes\":{}}}",
                b.slot_id, b.span.start, b.span.end, b.byte_size_estimate, b.zero_alloc
            ));
        }
        bounds.push(']');
        format!(
            "{{\"fn_name\":\"{}\",\"zone\":\"{:?}\",\"total_stack_bytes_estimate\":{},\"zone_a_limit_bytes\":{ZONE_A_MAX_STACK_BYTES},\"slot_count\":{},\"stack_bounds\":{bounds},\"reuse_decisions\":{decisions}}}",
            self.fn_name.replace('\\', "\\\\").replace('"', "\\\""),
            self.zone,
            self.total_stack_bytes_estimate,
            self.stack_bounds.len()
        )
    }
}

/// Result of checking a single UPQ-SSA function for memory and ownership safety.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MemCheckReport {
    /// Total number of UPQ-SSA nodes inspected across all checked basic blocks.
    pub checked_nodes: usize,
    /// Number of live slots requiring deterministic LIFO drop obligations on exit.
    pub lifo_drop_slots: usize,
    /// Canonical `gift-ir` diagnostics emitted for detected memory safety violations.
    pub diagnostics: Vec<Diagnostic>,
    /// Symmetric Perceus reuse & stack-bound observability projection for LSP/CLI.
    pub observability: ObservabilityProjection,
}

impl MemCheckReport {
    /// Returns `true` iff no error-severity diagnostics were emitted.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == DiagSeverity::Error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiveLoan {
    place: Place,
    kind: BorrowKind,
}

#[derive(Debug, Clone)]
struct BlockSlice {
    id: u32,
    node_start: usize,
    node_end: usize,
    successors: Vec<u32>,
}

#[derive(Clone, Copy)]
enum Inline3Shape {
    None,
    A,
    Ab,
    Bc,
    Abc,
}

const fn inline3_shape(op: OpCode) -> Inline3Shape {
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
        | OpCode::Alloc
        | OpCode::EndLoan
        | OpCode::Fence
        | OpCode::EffPerform
        | OpCode::EffHandle
        | OpCode::EffAbort
        | OpCode::EvidenceGet
        | OpCode::EvidencePush
        | OpCode::EvidencePop
        | OpCode::EpochBarrier
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CostTick
        | OpCode::PotentialShift => Inline3Shape::None,
        OpCode::Call | OpCode::TailCall => Inline3Shape::Bc,
        OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::INeg
        | OpCode::FNeg
        | OpCode::BitNot
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt
        | OpCode::Load
        | OpCode::FieldAddr
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::Dup
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::CowCheck
        | OpCode::TupleProj
        | OpCode::StructProj
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::Assert
        | OpCode::Assume
        | OpCode::CtDeclassify => Inline3Shape::A,
        OpCode::Select | OpCode::CtSelect | OpCode::MemCopy | OpCode::SliceSet => Inline3Shape::Abc,
        _ => Inline3Shape::Ab,
    }
}

/// Per-function driver coordinating `PlaceTrie`, NLL, Perceus, and LIFO drop checks.
struct MemDriver<'a> {
    arena: &'a UpqFunctionArena,
    sig: &'a IrFnSig,
    types: &'a [IrTypeInfo],
    fn_forbid_cow: bool,
    declared_slots: BTreeSet<u32>,
    linear_params: BTreeSet<u32>,
    linear_values: BTreeSet<u32>,
    loan_holders: BTreeSet<u32>,
    slot_types: BTreeMap<u32, TypeId>,
    slot_places: BTreeMap<u32, Place>,
    uniqueness: BTreeMap<u32, Uniqueness>,
    point_to_node: BTreeMap<Point, usize>,
    drop_reuse_points: Vec<(usize, Point, Place)>,
    diagnostics: Vec<Diagnostic>,
    emitted: BTreeSet<(u32, u32, u32, DiagCode)>,
    observability: ObservabilityProjection,
}

impl<'a> MemDriver<'a> {
    fn new(arena: &'a UpqFunctionArena, sig: &'a IrFnSig, types: &'a [IrTypeInfo]) -> Self {
        Self {
            arena,
            sig,
            types,
            fn_forbid_cow: sig.forbid_cow_clone || sig.zone == ZoneTag::ZoneA,
            declared_slots: BTreeSet::new(),
            linear_params: BTreeSet::new(),
            linear_values: BTreeSet::new(),
            loan_holders: BTreeSet::new(),
            slot_types: BTreeMap::new(),
            slot_places: BTreeMap::new(),
            uniqueness: BTreeMap::new(),
            point_to_node: BTreeMap::new(),
            drop_reuse_points: Vec::new(),
            diagnostics: Vec::new(),
            emitted: BTreeSet::new(),
            observability: ObservabilityProjection {
                fn_name: sig.name.clone(),
                zone: sig.zone,
                total_stack_bytes_estimate: 0,
                reuse_decisions: Vec::new(),
                stack_bounds: Vec::new(),
            },
        }
    }

    fn prepass(&mut self, blocks: &[BlockSlice]) -> (PlaceTrie, BorrowCfg) {
        let mut init_trie = PlaceTrie::new();
        let mut borrow_cfg = BorrowCfg::new(blocks[0].id);

        for blk in blocks {
            for (offset, &node) in self.arena.nodes[blk.node_start..blk.node_end]
                .iter()
                .enumerate()
            {
                let node_idx = blk.node_start + offset;
                let node_id = index_to_u32(node_idx);
                let Some(op) = node.opcode() else { continue };
                match op {
                    OpCode::StackSlot => {
                        self.declared_slots.insert(node_id);
                        self.slot_places.insert(node_id, Place::local(node_id));
                        self.uniqueness.insert(node_id, Uniqueness::Unique);
                        let type_info = self.arena.types.get(node_idx).copied().and_then(|ty| {
                            self.slot_types.insert(node_id, ty);
                            self.lookup_type(ty)
                        });
                        let fields = type_info.map_or(0, |info| info.field_count);
                        let span = self.span_for_node(node_idx);
                        let byte_size_estimate = type_info
                            .map(|info| info.size_bytes)
                            .filter(|&sz| sz > 0)
                            .unwrap_or_else(|| fields.max(1).saturating_mul(8));
                        self.observability.total_stack_bytes_estimate = self
                            .observability
                            .total_stack_bytes_estimate
                            .saturating_add(byte_size_estimate);
                        self.observability.stack_bounds.push(StackIntervalBound {
                            slot_id: node_id,
                            span,
                            byte_size_estimate,
                            zero_alloc: (node.flags & NodeFlags::IS_ZERO_ALLOC) != 0
                                || node.meta_decoded().zone() == ZoneTag::ZoneA,
                            zone: node.meta_decoded().zone(),
                        });
                        if fields > 0 {
                            init_trie.declare_local_with_fields(node_id, fields);
                            borrow_cfg.declare_local_with_fields(node_id, fields);
                        } else {
                            init_trie.declare_local(node_id);
                            borrow_cfg.declare_local(node_id);
                        }
                    }
                    OpCode::Param => {
                        self.uniqueness.insert(node_id, Uniqueness::Unique);
                        let param_ty = self
                            .arena
                            .types
                            .get(node_idx)
                            .copied()
                            .filter(|ty| !ty.is_none())
                            .or_else(|| self.sig.param_types.get(node.a as usize).copied());
                        if self.is_type_or_mult_linear(param_ty, node.meta_decoded().mult_grade()) {
                            self.linear_params.insert(node_id);
                            if let Some(ty) = param_ty {
                                self.slot_types.insert(node_id, ty);
                            }
                            init_trie.declare_local(node_id);
                            let _ = init_trie.mark_init(&Place::local(node_id));
                        }
                    }
                    OpCode::Alloc
                    | OpCode::ReuseConstruct
                    | OpCode::Call
                    | OpCode::TailCall
                    | OpCode::StructNew
                    | OpCode::TupleNew
                    | OpCode::ArrayNew
                    | OpCode::EnumNew
                    | OpCode::SliceNew
                    | OpCode::ClosureNew
                    | OpCode::Phi => {
                        if matches!(op, OpCode::Alloc | OpCode::ReuseConstruct) {
                            self.uniqueness.insert(node_id, Uniqueness::Unique);
                        }
                        let val_ty = self
                            .arena
                            .types
                            .get(node_idx)
                            .copied()
                            .filter(|ty| !ty.is_none());
                        if self.is_type_or_mult_linear(val_ty, node.meta_decoded().mult_grade()) {
                            self.linear_values.insert(node_id);
                            if let Some(ty) = val_ty {
                                self.slot_types.insert(node_id, ty);
                            }
                            init_trie.declare_local(node_id);
                        }
                    }
                    OpCode::FieldAddr | OpCode::IndexAddr => {
                        let base = self.resolve_place(node.a);
                        let p = if op == OpCode::FieldAddr {
                            base.field(node.b)
                        } else {
                            base.index()
                        };
                        self.slot_places.insert(node_id, p);
                    }
                    OpCode::BorrowShared | OpCode::BorrowMut => {
                        self.loan_holders.insert(node_id);
                        borrow_cfg.declare_local(node_id);
                    }
                    _ => {}
                }
            }
        }
        (init_trie, borrow_cfg)
    }

    /// Collects SSA `NodeId` operands read/consumed by `node` (excluding `EndLoan` kill operand
    /// and non-node immediate/block-id/callee-id fields).
    fn operand_node_refs(&self, op: OpCode, node: &UpqNode) -> Vec<u32> {
        let none = NodeId::NONE.raw();
        let mut refs = Vec::new();
        let mut push = |raw: u32| {
            if raw != none {
                refs.push(raw);
            }
        };
        match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => match op {
                OpCode::Phi => {
                    for pair in self
                        .arena
                        .ext_slice(node.a, node.b)
                        .into_iter()
                        .flat_map(|s| s.as_chunks::<2>().0)
                    {
                        if pair[1] != none && !refs.contains(&pair[1]) {
                            refs.push(pair[1]);
                        }
                    }
                }
                OpCode::StructNew
                | OpCode::TupleNew
                | OpCode::ArrayNew
                | OpCode::EnumNew
                | OpCode::SliceNew
                | OpCode::ClosureNew => {
                    for &a in self.arena.ext_slice(node.a, node.b).into_iter().flatten() {
                        push(a);
                    }
                }
                _ => {
                    for &a in self.arena.ext_slice(node.b, node.c).into_iter().flatten() {
                        push(a);
                    }
                }
            },
            OperandEnc::Inline3 => {
                let raw: &[u32] = match inline3_shape(op) {
                    Inline3Shape::None => &[],
                    Inline3Shape::A => &[node.a],
                    Inline3Shape::Ab => &[node.a, node.b],
                    Inline3Shape::Bc => &[node.b, node.c],
                    Inline3Shape::Abc => &[node.a, node.b, node.c],
                };
                for &r in raw {
                    push(r);
                }
            }
            OperandEnc::Imm64 | OperandEnc::VecDesc => {}
        }
        refs
    }

    /// Returns `true` when `op` moves/consumes an SSA linear parameter passed as an operand
    /// (as opposed to merely borrowing or inspecting it).
    const fn op_consumes_linear_param(op: OpCode) -> bool {
        !matches!(
            op,
            OpCode::BorrowShared | OpCode::BorrowMut | OpCode::EndLoan | OpCode::CowCheck
        )
    }

    fn is_type_or_mult_linear(&self, ty: Option<TypeId>, mult: MultGrade) -> bool {
        if ty
            .and_then(|t| self.lookup_type(t))
            .is_some_and(|info| info.is_linear)
        {
            return true;
        }
        mult == MultGrade::Linear
    }

    fn is_linear_ssa(&self, node_id: u32) -> bool {
        self.linear_params.contains(&node_id) || self.linear_values.contains(&node_id)
    }

    fn is_linear_slot(&self, root: u32) -> bool {
        self.slot_types
            .get(&root)
            .and_then(|&ty| self.lookup_type(ty))
            .is_some_and(|info| info.is_linear)
            || self.is_linear_ssa(root)
    }

    fn solve_entry_tries(
        &self,
        blocks: &[BlockSlice],
        preds: &BTreeMap<u32, Vec<u32>>,
        init_trie: &PlaceTrie,
    ) -> BTreeMap<u32, PlaceTrie> {
        let (mut block_in, mut block_out) = (BTreeMap::new(), BTreeMap::<u32, PlaceTrie>::new());
        let entry_id = blocks[0].id;
        block_in.insert(entry_id, init_trie.clone());

        let mut changed = true;
        while changed {
            changed = false;
            for blk in blocks {
                let mut acc = (blk.id == entry_id).then(|| init_trie.clone());
                for &p in preds.get(&blk.id).into_iter().flatten() {
                    if let Some(pred_out) = block_out.get(&p) {
                        acc = Some(acc.map_or_else(
                            || pred_out.clone(),
                            |ex| PlaceTrie::join_branches(&ex, pred_out),
                        ));
                    }
                }
                let Some(in_state) = acc else { continue };
                if block_in.get(&blk.id) != Some(&in_state) {
                    block_in.insert(blk.id, in_state.clone());
                    changed = true;
                }

                let mut out_state = in_state;
                for (offset, &node) in self.arena.nodes[blk.node_start..blk.node_end]
                    .iter()
                    .enumerate()
                {
                    let node_id = index_to_u32(blk.node_start + offset);
                    let Some(op) = node.opcode() else { continue };
                    if Self::op_consumes_linear_param(op) {
                        for op_ref in self.operand_node_refs(op, &node) {
                            if self.is_linear_ssa(op_ref) {
                                let _ = out_state.mark_moved(&Place::local(op_ref));
                            }
                        }
                    }
                    if self.linear_values.contains(&node_id) {
                        let _ = out_state.mark_init(&Place::local(node_id));
                    }
                    match op {
                        OpCode::Store => {
                            let _ = out_state.mark_init(&self.resolve_place(node.a));
                        }
                        OpCode::Load => {
                            let p = self.resolve_place(node.a);
                            if self.load_moves_place(node.meta_decoded().mult_grade(), p.root) {
                                let _ = out_state.mark_moved(&p);
                            }
                        }
                        OpCode::Drop | OpCode::DropReuse => {
                            let _ = out_state.mark_moved(&self.resolve_place(node.a));
                        }
                        _ => {}
                    }
                }
                if block_out.get(&blk.id) != Some(&out_state) {
                    block_out.insert(blk.id, out_state);
                    changed = true;
                }
            }
        }
        block_in
    }

    fn check_block(&mut self, blk: &BlockSlice, trie: &mut PlaceTrie) -> (Vec<Stmt>, usize) {
        let mut active_loans: BTreeMap<u32, ActiveLoan> = BTreeMap::new();
        let mut stmts: Vec<Stmt> = Vec::new();
        let mut checked = 0usize;

        for (offset, &node) in self.arena.nodes[blk.node_start..blk.node_end]
            .iter()
            .enumerate()
        {
            checked += 1;
            let node_idx = blk.node_start + offset;
            let node_id = index_to_u32(node_idx);
            let span = self.span_for_node(node_idx);
            let Some(op) = node.opcode() else { continue };

            // Emit `Stmt::UseHolder` for any loan holder referenced by this node so
            // `BorrowChecker::analyze` populates `live_loans_before` across basic blocks,
            // and track consumption of linear `Param`s.
            for op_ref in self.operand_node_refs(op, &node) {
                if self.loan_holders.contains(&op_ref) {
                    self.record_stmt(
                        blk.id,
                        node_idx,
                        &mut stmts,
                        Stmt::UseHolder { holder: op_ref },
                    );
                }
                if Self::op_consumes_linear_param(op)
                    && self.is_linear_ssa(op_ref)
                    && let Err(err) = trie.mark_moved(&Place::local(op_ref))
                {
                    self.emit_place_error(span, &err);
                }
            }
            if self.linear_values.contains(&node_id) {
                let _ = trie.mark_init(&Place::local(node_id));
            }

            match op {
                OpCode::Store | OpCode::Drop | OpCode::DropReuse => {
                    let place = self.resolve_place(node.a);
                    if self.declared_slots.contains(&place.root) {
                        let is_store = op == OpCode::Store;
                        let act = if is_store {
                            "cannot store to"
                        } else {
                            "cannot drop"
                        };
                        self.check_conflicts(
                            &active_loans,
                            &place,
                            false,
                            (DiagCode::EMemMoveWhileBorrowed, span, act),
                        );
                        let stmt = if is_store {
                            if self.is_linear_slot(place.root)
                                && trie.check_readable(&place).is_ok()
                            {
                                self.push_diag(DiagCode::EMemLinearEarlyExit, span, format!("cannot overwrite live unconsumed linear stack slot {} in `{}`", place.root, self.sig.name));
                            }
                            if let Err(err) = trie.mark_init(&place) {
                                self.emit_place_error(span, &err);
                            }
                            Stmt::Assign {
                                place: place.clone(),
                            }
                        } else {
                            if let Err(err) = trie.mark_moved(&place) {
                                self.emit_place_error(span, &err);
                            }
                            Stmt::Move {
                                place: place.clone(),
                            }
                        };
                        self.record_stmt(blk.id, node_idx, &mut stmts, stmt);
                    }
                    if op == OpCode::DropReuse {
                        let drop_point =
                            Point::new(blk.id, index_to_u32(stmts.len().saturating_sub(1)));
                        let target_u = self
                            .uniqueness
                            .get(&place.root)
                            .copied()
                            .unwrap_or(Uniqueness::Unique);
                        let has_conflict = active_loans
                            .values()
                            .any(|loan| places_conflict(&loan.place, &place));
                        let (kind, reason) = if target_u == Uniqueness::Unique && !has_conflict {
                            (
                                PerceusReuseKind::InPlaceReuse,
                                "DropReuse confirmed unique owner with zero active conflicting loans"
                                    .to_string(),
                            )
                        } else {
                            (
                                PerceusReuseKind::CowFallback,
                                "DropReuse fell back to CowFallback due to shared ownership or active loan"
                                    .to_string(),
                            )
                        };
                        let decision_idx = self.observability.reuse_decisions.len();
                        self.observability
                            .reuse_decisions
                            .push(PerceusReuseDecision {
                                node_id,
                                target_slot: place.root,
                                span,
                                kind,
                                reason,
                            });
                        if self.declared_slots.contains(&place.root) {
                            self.drop_reuse_points
                                .push((decision_idx, drop_point, place));
                        }
                    }
                }
                OpCode::Load => {
                    let place = self.resolve_place(node.a);
                    if self.declared_slots.contains(&place.root) {
                        if let Err(err) = trie.check_readable(&place) {
                            self.emit_place_error(span, &err);
                        }
                        self.check_conflicts(
                            &active_loans,
                            &place,
                            true,
                            (DiagCode::EMemMoveWhileBorrowed, span, "cannot load from"),
                        );
                        let stmt = if self
                            .load_moves_place(node.meta_decoded().mult_grade(), place.root)
                        {
                            let _ = trie.mark_moved(&place);
                            Stmt::Move {
                                place: place.clone(),
                            }
                        } else {
                            Stmt::Read { place }
                        };
                        self.record_stmt(blk.id, node_idx, &mut stmts, stmt);
                    }
                    if let Some(&src_u) = self.uniqueness.get(&node.a) {
                        self.uniqueness.insert(node_id, src_u);
                    }
                }
                OpCode::BorrowShared | OpCode::BorrowMut => {
                    let is_mut = op == OpCode::BorrowMut;
                    let kind = if is_mut {
                        BorrowKind::Mut
                    } else {
                        BorrowKind::Shared
                    };
                    let place = self.resolve_place(node.a);
                    if self.declared_slots.contains(&place.root) {
                        if let Err(err) = trie.check_readable(&place) {
                            self.emit_place_error(span, &err);
                        }
                        if active_loans.len() >= MAX_LOANS {
                            self.push_diag(DiagCode::EMemLoanLimit, span, format!("active borrow count exceeded 64-loan limit ({MAX_LOANS}) at node {node_id}"));
                        }
                        let act = if is_mut {
                            "conflicting Mut borrow of"
                        } else {
                            "conflicting Shared borrow of"
                        };
                        self.check_conflicts(
                            &active_loans,
                            &place,
                            !is_mut,
                            (DiagCode::EMemDisjointFail, span, act),
                        );
                        active_loans.insert(
                            node_id,
                            ActiveLoan {
                                place: place.clone(),
                                kind,
                            },
                        );
                        self.record_stmt(
                            blk.id,
                            node_idx,
                            &mut stmts,
                            Stmt::Borrow {
                                holder: node_id,
                                place,
                                kind,
                            },
                        );
                    }
                }
                OpCode::EndLoan => {
                    active_loans.remove(&node.a);
                    self.record_stmt(
                        blk.id,
                        node_idx,
                        &mut stmts,
                        Stmt::StorageDead { local: node.a },
                    );
                }
                OpCode::Dup => {
                    self.uniqueness.insert(node.a, Uniqueness::Shared);
                    self.uniqueness.insert(node_id, Uniqueness::Shared);
                }
                OpCode::CowCheck => {
                    let forbid_cow_clone = self.fn_forbid_cow
                        || node.meta_decoded().zone() == ZoneTag::ZoneA
                        || (node.flags & NodeFlags::IS_ZERO_ALLOC) != 0
                        || node.b != 0;
                    let target_u = if node.c != 0 {
                        Uniqueness::Shared
                    } else {
                        self.uniqueness
                            .get(&node.a)
                            .copied()
                            .unwrap_or(Uniqueness::Shared)
                    };
                    let (kind, reason) = match (CowClonePolicy { forbid_cow_clone })
                        .check_static_mutation(target_u)
                    {
                        Ok(crate::perceus::MutationStrategy::InPlace) => (
                            PerceusReuseKind::InPlaceReuse,
                            "CowCheck confirmed Unique ownership for in-place mutation".to_string(),
                        ),
                        Ok(crate::perceus::MutationStrategy::CowClone) => (
                            PerceusReuseKind::CowFallback,
                            "CowCheck selected CowCloneFallback on shared value".to_string(),
                        ),
                        Err(err) => {
                            let code = err.diag_code().unwrap_or(DiagCode::EMemPromoteForbidden);
                            self.push_diag(code, span, format!("forbid_cow_clone violation in `{}` at node {node_id} on target {}: {err}", self.sig.name, node.a));
                            (
                                PerceusReuseKind::CowFallback,
                                format!(
                                    "CowCheck rejected shared mutation under forbid_cow_clone ({})",
                                    code.as_str()
                                ),
                            )
                        }
                    };
                    self.observability
                        .reuse_decisions
                        .push(PerceusReuseDecision {
                            node_id,
                            target_slot: node.a,
                            span,
                            kind,
                            reason,
                        });
                }
                OpCode::MemCopy => {
                    let dst_place = self.resolve_place(node.a);
                    let src_place = self.resolve_place(node.b);
                    if self.declared_slots.contains(&src_place.root) {
                        if let Err(err) = trie.check_readable(&src_place) {
                            self.emit_place_error(span, &err);
                        }
                        self.check_conflicts(
                            &active_loans,
                            &src_place,
                            true,
                            (DiagCode::EMemMoveWhileBorrowed, span, "cannot copy from"),
                        );
                        self.record_stmt(
                            blk.id,
                            node_idx,
                            &mut stmts,
                            Stmt::Read { place: src_place },
                        );
                    }
                    if self.declared_slots.contains(&dst_place.root) {
                        self.check_conflicts(
                            &active_loans,
                            &dst_place,
                            false,
                            (DiagCode::EMemMoveWhileBorrowed, span, "cannot copy into"),
                        );
                        if let Err(err) = trie.mark_init(&dst_place) {
                            self.emit_place_error(span, &err);
                        }
                        self.record_stmt(
                            blk.id,
                            node_idx,
                            &mut stmts,
                            Stmt::Assign { place: dst_place },
                        );
                    }
                }
                OpCode::VecLoad => {
                    let place = self.resolve_place(node.a);
                    if self.declared_slots.contains(&place.root) {
                        if let Err(err) = trie.check_readable(&place) {
                            self.emit_place_error(span, &err);
                        }
                        self.check_conflicts(
                            &active_loans,
                            &place,
                            true,
                            (
                                DiagCode::EMemMoveWhileBorrowed,
                                span,
                                "cannot vector-load from",
                            ),
                        );
                        self.record_stmt(blk.id, node_idx, &mut stmts, Stmt::Read { place });
                    }
                }
                OpCode::VecStore => {
                    let place = self.resolve_place(node.a);
                    if self.declared_slots.contains(&place.root) {
                        self.check_conflicts(
                            &active_loans,
                            &place,
                            false,
                            (
                                DiagCode::EMemMoveWhileBorrowed,
                                span,
                                "cannot vector-store to",
                            ),
                        );
                        if let Err(err) = trie.mark_init(&place) {
                            self.emit_place_error(span, &err);
                        }
                        self.record_stmt(blk.id, node_idx, &mut stmts, Stmt::Assign { place });
                    }
                }
                _ => {}
            }
        }
        (stmts, checked)
    }

    fn refine_drop_reuse_with_nll(&mut self, nll: &NllAnalysis) {
        for (decision_idx, point, place) in &self.drop_reuse_points {
            let live_set = nll.live_loans_at(*point);
            let has_nll_conflict = live_set.iter().any(|loan_id| {
                nll.loans
                    .get(loan_id.index())
                    .is_some_and(|loan| places_conflict(&loan.place, place))
            });
            if has_nll_conflict
                && let Some(dec) = self.observability.reuse_decisions.get_mut(*decision_idx)
            {
                dec.kind = PerceusReuseKind::CowFallback;
                dec.reason = "DropReuse fell back to CowFallback due to cross-block live NLL loan"
                    .to_string();
            }
        }
    }

    fn emit_nll_errors(&mut self, errors: &[BorrowError]) {
        for err in errors {
            let (code, span, msg) = match err {
                BorrowError::MutWhileBorrowed {
                    point,
                    place,
                    conflicting_loan,
                } => (
                    DiagCode::EMemMoveWhileBorrowed,
                    self.span_for_point(*point),
                    format!(
                        "cannot mutate or move slot {} while loan {} is live",
                        place.root, conflicting_loan.0
                    ),
                ),
                BorrowError::ReadWhileMutBorrowed {
                    point,
                    place,
                    conflicting_loan,
                } => (
                    DiagCode::EMemMoveWhileBorrowed,
                    self.span_for_point(*point),
                    format!(
                        "cannot read slot {} while mutable loan {} is live",
                        place.root, conflicting_loan.0
                    ),
                ),
                BorrowError::UseAfterMove { point, place } => (
                    DiagCode::EMemLinearSplitState,
                    self.span_for_point(*point),
                    format!("use of uninitialized or moved slot {}", place.root),
                ),
                BorrowError::LoanBudgetExceeded { attempted, limit } => (
                    DiagCode::EMemLoanLimit,
                    Span::DUMMY,
                    format!("loan budget exceeded: attempted {attempted} loans (limit {limit})"),
                ),
            };
            self.push_diag(code, span, msg);
        }
    }

    fn check_linear_exits(&mut self, exit_trie: &PlaceTrie) -> usize {
        let mut stack_drop_count = 0usize;
        for drop_ob in exit_trie.compute_lifo_drops() {
            let root = drop_ob.place.root;
            if self.linear_params.contains(&root) {
                let span = self.span_for_node(root as usize);
                self.push_diag(
                    DiagCode::EMemLinearEarlyExit,
                    span,
                    format!(
                        "linear parameter (node {root}) left unconsumed on exit of `{}`",
                        self.sig.name
                    ),
                );
                continue;
            }
            if self.linear_values.contains(&root) {
                let span = self.span_for_node(root as usize);
                self.push_diag(
                    DiagCode::EMemLinearEarlyExit,
                    span,
                    format!(
                        "linear value (node {root}) left unconsumed on exit of `{}`",
                        self.sig.name
                    ),
                );
                continue;
            }
            stack_drop_count += 1;
            if self.is_linear_slot(root) {
                let span = self.span_for_node(root as usize);
                self.push_diag(
                    DiagCode::EMemLinearEarlyExit,
                    span,
                    format!(
                        "linear stack slot {root} left unconsumed on exit of `{}`",
                        self.sig.name
                    ),
                );
            }
        }
        stack_drop_count
    }

    fn check_conflicts(
        &mut self,
        loans: &BTreeMap<u32, ActiveLoan>,
        place: &Place,
        mut_only: bool,
        (code, span, action): (DiagCode, Span, &str),
    ) {
        for (&loan_node, loan) in loans {
            if (!mut_only || loan.kind == BorrowKind::Mut) && places_conflict(place, &loan.place) {
                self.push_diag(
                    code,
                    span,
                    format!(
                        "{action} slot {} while borrow from node {loan_node} is active",
                        place.root
                    ),
                );
            }
        }
    }

    fn record_stmt(&mut self, blk_id: u32, node_idx: usize, stmts: &mut Vec<Stmt>, stmt: Stmt) {
        self.point_to_node
            .insert(Point::new(blk_id, index_to_u32(stmts.len())), node_idx);
        stmts.push(stmt);
    }

    fn push_diag(&mut self, code: DiagCode, span: Span, message: String) {
        if self
            .emitted
            .insert((span.file.as_u32(), span.start, span.end, code))
        {
            self.diagnostics
                .push(Diagnostic::error(code, span, message));
        }
    }

    fn emit_place_error(&mut self, span: Span, err: &PlaceError) {
        let msg = match err {
            PlaceError::UnknownLocal(id) => format!("access to undeclared stack slot {id}"),
            PlaceError::UseOfUninit(p) => {
                format!("use before initialization of stack slot {}", p.root)
            }
            PlaceError::UseAfterMove(p) => format!("use after move of stack slot {}", p.root),
            PlaceError::UseOfPartiallyMoved(p) => {
                format!("use of partially moved stack slot {}", p.root)
            }
        };
        self.push_diag(DiagCode::EMemLinearSplitState, span, msg);
    }

    fn lookup_type(&self, ty: TypeId) -> Option<&'a IrTypeInfo> {
        if ty.is_none() {
            return None;
        }
        if let Some(info) = self.types.get(ty.index())
            && info.id == ty
        {
            return Some(info);
        }
        self.types.iter().find(|info| info.id == ty)
    }

    fn load_moves_place(&self, mult: MultGrade, slot_root: u32) -> bool {
        matches!(mult, MultGrade::Linear | MultGrade::Affine)
            || self
                .slot_types
                .get(&slot_root)
                .and_then(|&ty| self.lookup_type(ty))
                .is_some_and(|info| info.is_linear || !info.is_copy)
    }

    fn resolve_place(&self, node_ref: u32) -> Place {
        self.slot_places
            .get(&node_ref)
            .cloned()
            .unwrap_or_else(|| Place::local(node_ref))
    }

    fn span_for_node(&self, node_idx: usize) -> Span {
        self.arena
            .debug_spans
            .get(node_idx)
            .copied()
            .map(Span::from)
            .unwrap_or(Span::DUMMY)
    }

    fn span_for_point(&self, point: Point) -> Span {
        self.point_to_node
            .get(&point)
            .copied()
            .map_or(Span::DUMMY, |idx| self.span_for_node(idx))
    }
}

/// Checks a lowered UPQ-SSA function arena for definite initialization, borrow
/// exclusivity, `forbid_cow_clone` (`CowCheck`), and LIFO drop-plan soundness.
#[must_use]
pub fn check_upq_function_mem(
    arena: &UpqFunctionArena,
    sig: &IrFnSig,
    types: &[IrTypeInfo],
) -> MemCheckReport {
    let blocks = collect_block_slices(arena);
    if blocks.is_empty() {
        return MemCheckReport::default();
    }

    let mut driver = MemDriver::new(arena, sig, types);
    let (init_trie, mut borrow_cfg) = driver.prepass(&blocks);

    let has_cfg_edges = blocks.iter().any(|b| !b.successors.is_empty());
    let block_in_tries = if has_cfg_edges {
        let mut preds: BTreeMap<u32, Vec<u32>> =
            blocks.iter().map(|b| (b.id, Vec::new())).collect();
        for blk in &blocks {
            for &succ in &blk.successors {
                if let Some(list) = preds.get_mut(&succ) {
                    list.push(blk.id);
                }
            }
        }
        driver.solve_entry_tries(&blocks, &preds, &init_trie)
    } else {
        BTreeMap::new()
    };

    let mut linear_trie = init_trie.clone();
    let mut final_trie: Option<PlaceTrie> = None;
    let mut checked_nodes = 0usize;

    for blk in &blocks {
        let mut trie = if has_cfg_edges {
            let Some(entry_trie) = block_in_tries.get(&blk.id).cloned() else {
                continue;
            };
            entry_trie
        } else {
            linear_trie.clone()
        };

        let (stmts, blk_checked) = driver.check_block(blk, &mut trie);
        checked_nodes += blk_checked;
        borrow_cfg.add_block(BasicBlock::new(blk.id, stmts, blk.successors.clone()));

        if !has_cfg_edges {
            linear_trie = trie.clone();
        }
        if blk.successors.is_empty() && !block_terminates_divergent(arena, blk) {
            final_trie = Some(match final_trie {
                Some(ex) => PlaceTrie::join_branches(&ex, &trie),
                None => trie,
            });
        }
    }

    let nll_analysis = BorrowChecker::analyze(&borrow_cfg);
    driver.refine_drop_reuse_with_nll(&nll_analysis);
    driver.emit_nll_errors(&nll_analysis.errors);
    let lifo_drop_slots = final_trie
        .as_ref()
        .map_or(0, |trie| driver.check_linear_exits(trie));

    if sig.zone == ZoneTag::ZoneA
        && driver.observability.total_stack_bytes_estimate > ZONE_A_MAX_STACK_BYTES
    {
        let span = driver
            .observability
            .stack_bounds
            .last()
            .map_or(Span::DUMMY, |b| b.span);
        driver.push_diag(
            DiagCode::EMemStackBound,
            span,
            format!(
                "Zone A function `{}` stack estimate {}B exceeds {ZONE_A_MAX_STACK_BYTES}B limit",
                sig.name, driver.observability.total_stack_bytes_estimate
            ),
        );
    }

    MemCheckReport {
        checked_nodes,
        lifo_drop_slots,
        diagnostics: driver.diagnostics,
        observability: driver.observability,
    }
}

/// Checks every function in `module` in deterministic ascending `fn_def_id` order.
#[must_use]
pub fn check_upq_module_mem(module: &UpqModule) -> Vec<MemCheckReport> {
    let ordered: BTreeMap<u64, &UpqFunctionArena> = module
        .functions
        .iter()
        .map(|arena| (arena.fn_def_id, arena))
        .collect();
    ordered
        .into_iter()
        .filter_map(|(fn_def_id, arena)| {
            let sig = module.find_sig_by_id(fn_def_id)?;
            Some(check_upq_function_mem(arena, sig, &module.types))
        })
        .collect()
}

/// Renders a deterministic module-level JSON observability array for all checked functions.
#[must_use]
pub fn module_mem_observability_json(reports: &[MemCheckReport]) -> String {
    let mut out = String::from("[");
    for (i, r) in reports.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&r.observability.to_json_summary());
    }
    out.push(']');
    out
}

fn block_terminates_divergent(arena: &UpqFunctionArena, blk: &BlockSlice) -> bool {
    blk.node_start < blk.node_end
        && arena
            .nodes
            .get(blk.node_end - 1)
            .and_then(|n| n.opcode())
            .is_some_and(|op| matches!(op, OpCode::Trap | OpCode::Unreachable))
}

fn collect_block_slices(arena: &UpqFunctionArena) -> Vec<BlockSlice> {
    if arena.block_spans.is_empty() {
        return if arena.nodes.is_empty() {
            Vec::new()
        } else {
            vec![BlockSlice {
                id: 0,
                node_start: 0,
                node_end: arena.nodes.len(),
                successors: Vec::new(),
            }]
        };
    }

    arena
        .block_spans
        .iter()
        .enumerate()
        .map(|(idx, blk)| {
            let start = (blk.node_start as usize).min(arena.nodes.len());
            let end = start
                .saturating_add(blk.node_len as usize)
                .min(arena.nodes.len());
            let successors = arena
                .ext_slice(blk.succ_start, blk.succ_len)
                .map(<[u32]>::to_vec)
                .unwrap_or_default();
            BlockSlice {
                id: index_to_u32(idx),
                node_start: start,
                node_end: end,
                successors,
            }
        })
        .collect()
}

fn index_to_u32(idx: usize) -> u32 {
    u32::try_from(idx).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "driver_p1_tests.rs"]
mod driver_p1_tests;
#[cfg(test)]
#[path = "driver_p2_tests.rs"]
mod driver_p2_tests;
