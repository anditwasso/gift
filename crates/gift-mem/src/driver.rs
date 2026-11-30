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
use gift_ir::upq::{MultGrade, NodeFlags, OpCode, TypeId, UpqFunctionArena, ZoneTag};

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
        !self.diagnostics.iter().any(|d| d.severity == DiagSeverity::Error)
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

/// Per-function driver coordinating `PlaceTrie`, NLL, Perceus, and LIFO drop checks.
struct MemDriver<'a> {
    arena: &'a UpqFunctionArena,
    sig: &'a IrFnSig,
    types: &'a [IrTypeInfo],
    fn_forbid_cow: bool,
    declared_slots: BTreeSet<u32>,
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
            let nodes = &self.arena.nodes[blk.node_start..blk.node_end];
            for (offset, &node) in nodes.iter().enumerate() {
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
                    OpCode::Param | OpCode::Alloc | OpCode::ReuseConstruct => {
                        self.uniqueness.insert(node_id, Uniqueness::Unique);
                    }
                    OpCode::FieldAddr | OpCode::IndexAddr => {
                        let base = self.resolve_place(node.a);
                        let p = if op == OpCode::FieldAddr { base.field(node.b) } else { base.index() };
                        self.slot_places.insert(node_id, p);
                    }
                    OpCode::BorrowShared | OpCode::BorrowMut => borrow_cfg.declare_local(node_id),
                    _ => {}
                }
            }
        }
        (init_trie, borrow_cfg)
    }

    fn solve_entry_tries(
        &self,
        blocks: &[BlockSlice],
        preds: &BTreeMap<u32, Vec<u32>>,
        init_trie: &PlaceTrie,
    ) -> BTreeMap<u32, PlaceTrie> {
        let mut block_in: BTreeMap<u32, PlaceTrie> = BTreeMap::new();
        let mut block_out: BTreeMap<u32, PlaceTrie> = BTreeMap::new();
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
        let nodes = &self.arena.nodes[blk.node_start..blk.node_end];

        for (offset, &node) in nodes.iter().enumerate() {
            checked += 1;
            let node_idx = blk.node_start + offset;
            let node_id = index_to_u32(node_idx);
            let span = self.span_for_node(node_idx);
            let Some(op) = node.opcode() else { continue };

            match op {
                OpCode::Store | OpCode::Drop | OpCode::DropReuse => {
                    let place = self.resolve_place(node.a);
                    if self.declared_slots.contains(&place.root) {
                        let is_store = op == OpCode::Store;
                        let act = if is_store { "cannot store to" } else { "cannot drop" };
                        self.check_conflicts(&active_loans, &place, false, (DiagCode::EMemMoveWhileBorrowed, span, act));
                        let stmt = if is_store {
                            let _ = trie.mark_init(&place);
                            Stmt::Assign { place }
                        } else {
                            let _ = trie.mark_moved(&place);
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
                        self.check_conflicts(&active_loans, &place, true, (DiagCode::EMemMoveWhileBorrowed, span, "cannot load from"));
                        let stmt = if self.load_moves_place(node.meta_decoded().mult_grade(), place.root) {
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
                    let kind = if is_mut { BorrowKind::Mut } else { BorrowKind::Shared };
                    let place = self.resolve_place(node.a);
                    if self.declared_slots.contains(&place.root) {
                        if let Err(err) = trie.check_readable(&place) {
                            self.emit_place_error(span, &err);
                        }
                        if active_loans.len() >= MAX_LOANS {
                            self.push_diag(
                                DiagCode::EMemLoanLimit,
                                span,
                                format!("active borrow count exceeded 64-loan limit ({MAX_LOANS}) at node {node_id}"),
                            );
                        }
                        let act = if is_mut { "conflicting Mut borrow of" } else { "conflicting Shared borrow of" };
                        self.check_conflicts(&active_loans, &place, !is_mut, (DiagCode::EMemDisjointFail, span, act));
                        active_loans.insert(node_id, ActiveLoan { place: place.clone(), kind });
                        self.record_stmt(blk.id, node_idx, &mut stmts, Stmt::Borrow { holder: node_id, place, kind });
                    }
                }
                OpCode::EndLoan => {
                    active_loans.remove(&node.a);
                    self.record_stmt(blk.id, node_idx, &mut stmts, Stmt::StorageDead { local: node.a });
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
                        self.uniqueness.get(&node.a).copied().unwrap_or(Uniqueness::Shared)
                    };
                    if let Err(err) = (CowClonePolicy { forbid_cow_clone }).check_static_mutation(target_u) {
                        let code = err.diag_code().unwrap_or(DiagCode::EMemPromoteForbidden);
                        self.push_diag(
                            code,
                            span,
                            format!("forbid_cow_clone violation in `{}` at node {node_id} on target {}: {err}", self.sig.name, node.a),
                        );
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
                BorrowError::MutWhileBorrowed { point, place, conflicting_loan } => (
                    DiagCode::EMemMoveWhileBorrowed,
                    self.span_for_point(*point),
                    format!("cannot mutate or move slot {} while loan {} is live", place.root, conflicting_loan.0),
                ),
                BorrowError::ReadWhileMutBorrowed { point, place, conflicting_loan } => (
                    DiagCode::EMemMoveWhileBorrowed,
                    self.span_for_point(*point),
                    format!("cannot read slot {} while mutable loan {} is live", place.root, conflicting_loan.0),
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
        let lifo_drops = exit_trie.compute_lifo_drops();
        for drop_ob in &lifo_drops {
            let root = drop_ob.place.root;
            if let Some(&ty) = self.slot_types.get(&root)
                && self.lookup_type(ty).is_some_and(|info| info.is_linear)
            {
                let span = self.span_for_node(root as usize);
                self.push_diag(
                    DiagCode::EMemLinearEarlyExit,
                    span,
                    format!("linear stack slot {root} left unconsumed on exit of `{}`", self.sig.name),
                );
            }
        }
        lifo_drops.len()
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
                    format!("{action} slot {} while borrow from node {loan_node} is active", place.root),
                );
            }
        }
    }

    fn record_stmt(&mut self, blk_id: u32, node_idx: usize, stmts: &mut Vec<Stmt>, stmt: Stmt) {
        self.point_to_node.insert(Point::new(blk_id, index_to_u32(stmts.len())), node_idx);
        stmts.push(stmt);
    }

    fn push_diag(&mut self, code: DiagCode, span: Span, message: String) {
        if self.emitted.insert((span.file.as_u32(), span.start, span.end, code)) {
            self.diagnostics.push(Diagnostic::error(code, span, message));
        }
    }

    fn emit_place_error(&mut self, span: Span, err: &PlaceError) {
        let msg = match err {
            PlaceError::UnknownLocal(id) => format!("access to undeclared stack slot {id}"),
            PlaceError::UseOfUninit(p) => format!("use before initialization of stack slot {}", p.root),
            PlaceError::UseAfterMove(p) => format!("use after move of stack slot {}", p.root),
            PlaceError::UseOfPartiallyMoved(p) => format!("use of partially moved stack slot {}", p.root),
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
        self.slot_places.get(&node_ref).cloned().unwrap_or_else(|| Place::local(node_ref))
    }

    fn span_for_node(&self, node_idx: usize) -> Span {
        self.arena.debug_spans.get(node_idx).copied().map(Span::from).unwrap_or(Span::DUMMY)
    }

    fn span_for_point(&self, point: Point) -> Span {
        self.point_to_node.get(&point).copied().map_or(Span::DUMMY, |idx| self.span_for_node(idx))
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
        let mut preds: BTreeMap<u32, Vec<u32>> = blocks.iter().map(|b| (b.id, Vec::new())).collect();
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
            block_in_tries.get(&blk.id).cloned().unwrap_or_else(|| init_trie.clone())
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

    MemCheckReport { checked_nodes, lifo_drop_slots, diagnostics: driver.diagnostics }
}

fn collect_block_slices(arena: &UpqFunctionArena) -> Vec<BlockSlice> {
    if arena.block_spans.is_empty() {
        return if arena.nodes.is_empty() {
            Vec::new()
        } else {
            vec![BlockSlice { id: 0, node_start: 0, node_end: arena.nodes.len(), successors: Vec::new() }]
        };
    }

    arena
        .block_spans
        .iter()
        .enumerate()
        .map(|(idx, blk)| {
            let start = (blk.node_start as usize).min(arena.nodes.len());
            let end = start.saturating_add(blk.node_len as usize).min(arena.nodes.len());
            let successors = arena
                .ext_slice(blk.succ_start, blk.succ_len)
                .map(<[u32]>::to_vec)
                .unwrap_or_default();
            BlockSlice { id: index_to_u32(idx), node_start: start, node_end: end, successors }
        })
        .collect()
}

fn index_to_u32(idx: usize) -> u32 {
    u32::try_from(idx).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use gift_ir::module::{TY_I64, TY_UNIT, UpqModule};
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
            let meta = NodeMeta::pack(self.zone, UnwindTier::NoUnwind, MultGrade::Unrestricted, OperandEnc::Inline3);
            let node = UpqNode::new(op, meta, NodeFlags::EMPTY, args.0, args.1, args.2);
            let span = DebugSpan::new(self.next_span * 5, self.next_span * 5 + 4).unwrap_or(DebugSpan::DUMMY);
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
        assert!(report.is_ok(), "unexpected diagnostics: {:?}", report.diagnostics);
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
            report.diagnostics.iter().any(|d| d.code == DiagCode::EMemLinearSplitState && d.message.contains("use before initialization")),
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
            report.diagnostics.iter().any(|d| d.code == DiagCode::EMemPromoteForbidden),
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
            report.diagnostics.iter().any(|d| d.code == DiagCode::EMemMoveWhileBorrowed),
            "expected E-MEM-MOVE-WHILE-BORROWED diagnostic, got {:?}",
            report.diagnostics
        );
    }
}
