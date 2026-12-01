#![forbid(unsafe_code)]
//! Function-level UPQ-SSA memory safety driver for `gift-mem` (Layer 2).
//!
//! Walks a function's [`UpqFunctionArena`] (`nodes` and `block_spans`), populates
//! [`PlaceTrie`] for stack-slot allocation, loads, stores, and borrows, runs
//! NLL borrow checking and Perceus `forbid_cow_clone` (`CowCheck`) verification,
//! computes the deterministic LIFO drop plan, and emits canonical
//! [`gift_ir::diag::Diagnostic`] values on memory safety violations.

use std::collections::{BTreeMap, BTreeSet};

use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::module::{IrFnSig, IrTypeInfo};
use gift_ir::span::Span;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode, ZoneTag,
};

use crate::nll::{
    BasicBlock, BorrowCfg, BorrowChecker, BorrowError, BorrowKind, MAX_LOANS, Point, Stmt,
    places_conflict,
};
use crate::perceus::{CowClonePolicy, Uniqueness};
use crate::place_trie::{Place, PlaceError, PlaceTrie};

/// Result of checking a single UPQ-SSA function for memory and ownership safety.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MemCheckReport {
    /// Total number of UPQ-SSA nodes inspected across all checked basic blocks.
    pub checked_nodes: usize,
    /// Number of live slots requiring deterministic LIFO drop obligations on exit.
    pub lifo_drop_slots: usize,
    /// Canonical `gift-ir` diagnostics emitted for detected memory safety violations.
    pub diagnostics: Vec<Diagnostic>,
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
        | OpCode::EpochBarrier => Inline3Shape::None,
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
    loan_holders: BTreeSet<u32>,
    slot_types: BTreeMap<u32, TypeId>,
    slot_places: BTreeMap<u32, Place>,
    uniqueness: BTreeMap<u32, Uniqueness>,
    point_to_node: BTreeMap<Point, usize>,
    diagnostics: Vec<Diagnostic>,
    emitted: BTreeSet<(u32, u32, u32, DiagCode)>,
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
            loan_holders: BTreeSet::new(),
            slot_types: BTreeMap::new(),
            slot_places: BTreeMap::new(),
            uniqueness: BTreeMap::new(),
            point_to_node: BTreeMap::new(),
            diagnostics: Vec::new(),
            emitted: BTreeSet::new(),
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
                        let fields = self
                            .arena
                            .types
                            .get(node_idx)
                            .copied()
                            .and_then(|ty| {
                                self.slot_types.insert(node_id, ty);
                                self.lookup_type(ty)
                            })
                            .map_or(0, |info| info.field_count);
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
                        let is_linear = node.meta_decoded().mult_grade() == MultGrade::Linear
                            || param_ty
                                .and_then(|ty| self.lookup_type(ty))
                                .is_some_and(|info| info.is_linear);
                        if is_linear {
                            self.linear_params.insert(node_id);
                            if let Some(ty) = param_ty {
                                self.slot_types.insert(node_id, ty);
                            }
                            init_trie.declare_local(node_id);
                            let _ = init_trie.mark_init(&Place::local(node_id));
                        }
                    }
                    OpCode::Alloc | OpCode::ReuseConstruct => {
                        self.uniqueness.insert(node_id, Uniqueness::Unique);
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
            if raw != none && !refs.contains(&raw) {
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
                        push(pair[1]);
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

    fn is_linear_slot(&self, root: u32) -> bool {
        self.slot_types
            .get(&root)
            .and_then(|&ty| self.lookup_type(ty))
            .is_some_and(|info| info.is_linear)
            || self.linear_params.contains(&root)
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
                for &node in &self.arena.nodes[blk.node_start..blk.node_end] {
                    let Some(op) = node.opcode() else { continue };
                    if Self::op_consumes_linear_param(op) {
                        for op_ref in self.operand_node_refs(op, &node) {
                            if self.linear_params.contains(&op_ref) {
                                let _ = out_state.mark_moved(&Place::local(op_ref));
                            }
                        }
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
                    && self.linear_params.contains(&op_ref)
                    && let Err(err) = trie.mark_moved(&Place::local(op_ref))
                {
                    self.emit_place_error(span, &err);
                }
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
                            Stmt::Assign { place }
                        } else {
                            if let Err(err) = trie.mark_moved(&place) {
                                self.emit_place_error(span, &err);
                            }
                            Stmt::Move { place }
                        };
                        self.record_stmt(blk.id, node_idx, &mut stmts, stmt);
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
                            Stmt::Move { place }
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
                    if let Err(err) =
                        (CowClonePolicy { forbid_cow_clone }).check_static_mutation(target_u)
                    {
                        let code = err.diag_code().unwrap_or(DiagCode::EMemPromoteForbidden);
                        self.push_diag(code, span, format!("forbid_cow_clone violation in `{}` at node {node_id} on target {}: {err}", self.sig.name, node.a));
                    }
                }
                _ => {}
            }
        }
        (stmts, checked)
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
            block_in_tries
                .get(&blk.id)
                .cloned()
                .unwrap_or_else(|| init_trie.clone())
        } else {
            linear_trie.clone()
        };

        let (stmts, blk_checked) = driver.check_block(blk, &mut trie);
        checked_nodes += blk_checked;
        borrow_cfg.add_block(BasicBlock::new(blk.id, stmts, blk.successors.clone()));

        if !has_cfg_edges {
            linear_trie = trie.clone();
        }
        if blk.successors.is_empty() {
            final_trie = Some(match final_trie {
                Some(ex) => PlaceTrie::join_branches(&ex, &trie),
                None => trie,
            });
        }
    }

    let nll_analysis = BorrowChecker::analyze(&borrow_cfg);
    driver.emit_nll_errors(&nll_analysis.errors);
    let lifo_drop_slots = driver.check_linear_exits(&final_trie.unwrap_or(linear_trie));

    MemCheckReport {
        checked_nodes,
        lifo_drop_slots,
        diagnostics: driver.diagnostics,
    }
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
mod tests {
    use gift_ir::module::{CfgBuilder, TY_I64, TY_UNIT, UpqModule};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{BlockSpan, NodeMeta, OperandEnc, UnwindTier, UpqNode};

    use super::*;

    struct TestFn {
        arena: UpqFunctionArena,
        sig: IrFnSig,
        zone: ZoneTag,
        next_span: u32,
    }

    impl TestFn {
        fn new(id: u64, name: &str, zone: ZoneTag, forbid_cow_clone: bool) -> Self {
            Self {
                arena: UpqFunctionArena::new(id, 1),
                sig: IrFnSig {
                    fn_def_id: id,
                    name: String::from(name),
                    param_count: 0,
                    param_types: Vec::new(),
                    ret_type: TY_UNIT,
                    zone,
                    forbid_cow_clone,
                    declared_effects: Vec::new(),
                    unwind_tier: UnwindTier::NoUnwind,
                },
                zone,
                next_span: 0,
            }
        }

        fn op(&mut self, op: OpCode, args: (u32, u32, u32), ty: TypeId) -> u32 {
            let meta = NodeMeta::pack(
                self.zone,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                OperandEnc::Inline3,
            );
            let node = UpqNode::new(op, meta, NodeFlags::EMPTY, args.0, args.1, args.2);
            let span = DebugSpan::new(self.next_span * 5, self.next_span * 5 + 4)
                .unwrap_or(DebugSpan::DUMMY);
            self.next_span += 1;
            self.arena.push_node(node, ty, span).raw()
        }

        fn check(mut self) -> MemCheckReport {
            let mut module = UpqModule::new("test_mod");
            module.intern_default_types();
            self.arena.push_block(BlockSpan::new(0, self.next_span));
            check_upq_function_mem(&self.arena, &self.sig, &module.types)
        }
    }

    fn linear_lease_type() -> IrTypeInfo {
        IrTypeInfo {
            id: TypeId(6),
            name: String::from("BufLease"),
            is_copy: false,
            is_linear: true,
            is_secret: false,
            field_count: 0,
            size_bytes: 8,
            align_bytes: 8,
        }
    }

    #[test]
    fn clean_function_passes_and_computes_lifo_drops() {
        let mut f = TestFn::new(1, "clean_fn", ZoneTag::ZoneA, true);
        let slot = f.op(OpCode::StackSlot, (0, 0, 0), TY_I64);
        let val = f.op(OpCode::ConstInt, (42, 0, 0), TY_I64);
        f.op(OpCode::Store, (slot, val, 0), TY_UNIT);
        let loan = f.op(OpCode::BorrowShared, (slot, 0, 0), TY_I64);
        f.op(OpCode::Load, (slot, 0, 0), TY_I64);
        f.op(OpCode::EndLoan, (loan, 0, 0), TY_UNIT);
        f.op(OpCode::CowCheck, (slot, 1, 0), TY_UNIT);

        let report = f.check();
        assert!(
            report.is_ok(),
            "unexpected diagnostics: {:?}",
            report.diagnostics
        );
        assert_eq!(report.checked_nodes, 7);
        assert_eq!(report.lifo_drop_slots, 1);
    }

    #[test]
    fn use_before_init_emits_diagnostic() {
        let mut f = TestFn::new(2, "uninit_fn", ZoneTag::ZoneA, true);
        let slot = f.op(OpCode::StackSlot, (0, 0, 0), TY_I64);
        f.op(OpCode::Load, (slot, 0, 0), TY_I64);

        let report = f.check();
        assert!(!report.is_ok());
        assert_eq!(report.checked_nodes, 2);
        assert_eq!(report.lifo_drop_slots, 0);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EMemLinearSplitState
                    && d.message.contains("use before initialization")),
            "expected use-before-init diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn forbid_cow_clone_rejects_shared_cow_check() {
        let mut f = TestFn::new(3, "forbid_cow_fn", ZoneTag::ZoneB, true);
        let buf = f.op(OpCode::Alloc, (0, 0, 0), TY_I64);
        f.op(OpCode::Dup, (buf, 0, 0), TY_I64);
        f.op(OpCode::CowCheck, (buf, 0, 0), TY_UNIT);

        let report = f.check();
        assert!(!report.is_ok());
        assert_eq!(report.checked_nodes, 3);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EMemPromoteForbidden),
            "expected E-MEM-PROMOTE-FORBIDDEN diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn borrow_conflict_and_store_while_borrowed_emit_diagnostics() {
        let mut f = TestFn::new(4, "borrow_conflict_fn", ZoneTag::ZoneB, false);
        let slot = f.op(OpCode::StackSlot, (0, 0, 0), TY_I64);
        let val = f.op(OpCode::ConstInt, (7, 0, 0), TY_I64);
        f.op(OpCode::Store, (slot, val, 0), TY_UNIT);
        f.op(OpCode::BorrowMut, (slot, 0, 0), TY_I64);
        f.op(OpCode::Store, (slot, val, 0), TY_UNIT);

        let report = f.check();
        assert!(!report.is_ok());
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EMemMoveWhileBorrowed),
            "expected E-MEM-MOVE-WHILE-BORROWED diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn cross_block_loan_holder_use_catches_mutation_while_borrowed() {
        let mut b = CfgBuilder::new();
        let b0 = b.new_block();
        let b1 = b.new_block();
        let meta = NodeMeta::pack(
            ZoneTag::ZoneB,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let term_meta = NodeMeta::pack(
            ZoneTag::ZoneB,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        );
        let term_flags = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);

        b.switch_to_block(b0);
        let slot = b.emit(
            UpqNode::new(OpCode::StackSlot, meta, NodeFlags::EMPTY, 0, 0, 0),
            TY_I64,
            DebugSpan::new(0, 4).unwrap(),
        );
        let val = b.emit(
            UpqNode::new(OpCode::ConstInt, meta, NodeFlags::EMPTY, 1, 0, 0),
            TY_I64,
            DebugSpan::new(5, 9).unwrap(),
        );
        b.emit(
            UpqNode::new(
                OpCode::Store,
                meta,
                NodeFlags::EMPTY,
                slot.raw(),
                val.raw(),
                0,
            ),
            TY_UNIT,
            DebugSpan::new(10, 14).unwrap(),
        );
        let loan = b.emit(
            UpqNode::new(OpCode::BorrowMut, meta, NodeFlags::EMPTY, slot.raw(), 0, 0),
            TY_I64,
            DebugSpan::new(15, 19).unwrap(),
        );
        b.emit(
            UpqNode::new(OpCode::Jump, term_meta, term_flags, b1.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::new(20, 24).unwrap(),
        );
        b.add_edge(b0, b1);

        b.switch_to_block(b1);
        b.emit(
            UpqNode::new(
                OpCode::Store,
                meta,
                NodeFlags::EMPTY,
                slot.raw(),
                val.raw(),
                0,
            ),
            TY_UNIT,
            DebugSpan::new(25, 29).unwrap(),
        );
        b.emit(
            UpqNode::new(OpCode::Load, meta, NodeFlags::EMPTY, loan.raw(), 0, 0),
            TY_I64,
            DebugSpan::new(30, 34).unwrap(),
        );

        let arena = b.finish(10, 1);
        let sig = IrFnSig {
            fn_def_id: 10,
            name: String::from("cross_block_borrow"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_UNIT,
            zone: ZoneTag::ZoneB,
            forbid_cow_clone: false,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        };
        let mut module = UpqModule::new("nll_mod");
        module.intern_default_types();
        let report = check_upq_function_mem(&arena, &sig, &module.types);
        assert!(!report.is_ok(), "expected cross-block NLL borrow error");
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EMemMoveWhileBorrowed
                    && d.message.contains("while loan")),
            "expected NLL cross-block MutWhileBorrowed diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn store_overwrite_on_live_linear_slot_and_double_drop_emit_diagnostics() {
        let mut module = UpqModule::new("linear_slot_mod");
        module.intern_default_types();
        let lease_ty = linear_lease_type();
        let lease_id = lease_ty.id;
        module.types.push(lease_ty);

        let mut f = TestFn::new(
            11,
            "linear_overwrite_and_double_drop",
            ZoneTag::ZoneB,
            false,
        );
        let slot = f.op(OpCode::StackSlot, (0, 0, 0), lease_id);
        let v1 = f.op(OpCode::Alloc, (0, 0, 0), lease_id);
        let v2 = f.op(OpCode::Alloc, (0, 0, 0), lease_id);
        f.op(OpCode::Store, (slot, v1, 0), TY_UNIT);
        f.op(OpCode::Store, (slot, v2, 0), TY_UNIT);
        f.op(OpCode::Drop, (slot, 0, 0), TY_UNIT);
        f.op(OpCode::Drop, (slot, 0, 0), TY_UNIT);

        f.arena.push_block(BlockSpan::new(0, f.next_span));
        let report = check_upq_function_mem(&f.arena, &f.sig, &module.types);
        assert!(!report.is_ok());
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EMemLinearEarlyExit
                    && d.message
                        .contains("cannot overwrite live unconsumed linear")),
            "expected linear overwrite diagnostic, got {:?}",
            report.diagnostics
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EMemLinearSplitState
                    && d.message.contains("use after move")),
            "expected double-drop use-after-move diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn linear_param_must_be_consumed_before_return() {
        let mut module = UpqModule::new("linear_param_mod");
        module.intern_default_types();
        let lease_ty = linear_lease_type();
        let lease_id = lease_ty.id;
        module.types.push(lease_ty);

        let mut f_bad = TestFn::new(12, "leak_param", ZoneTag::ZoneB, false);
        f_bad.sig.param_count = 1;
        f_bad.sig.param_types = vec![lease_id];
        let _p = f_bad.op(OpCode::Param, (0, 0, 0), lease_id);
        let c = f_bad.op(OpCode::ConstInt, (0, 0, 0), TY_I64);
        f_bad.op(OpCode::Return, (c, 0, 0), TY_UNIT);
        f_bad.arena.push_block(BlockSpan::new(0, f_bad.next_span));
        let bad_report = check_upq_function_mem(&f_bad.arena, &f_bad.sig, &module.types);
        assert!(!bad_report.is_ok());
        assert!(
            bad_report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::EMemLinearEarlyExit
                    && d.message.contains("linear parameter")),
            "expected unconsumed linear param diagnostic, got {:?}",
            bad_report.diagnostics
        );

        let mut f_ok = TestFn::new(13, "consume_param", ZoneTag::ZoneB, false);
        f_ok.sig.param_count = 1;
        f_ok.sig.param_types = vec![lease_id];
        f_ok.sig.ret_type = lease_id;
        let p = f_ok.op(OpCode::Param, (0, 0, 0), lease_id);
        f_ok.op(OpCode::Return, (p, 0, 0), TY_UNIT);
        f_ok.arena.push_block(BlockSpan::new(0, f_ok.next_span));
        let ok_report = check_upq_function_mem(&f_ok.arena, &f_ok.sig, &module.types);
        assert!(
            ok_report.is_ok(),
            "unexpected diagnostics: {:?}",
            ok_report.diagnostics
        );
    }
}
