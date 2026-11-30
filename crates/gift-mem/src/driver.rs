#![allow(clippy::needless_range_loop)]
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
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == DiagSeverity::Error)
    }
}

/// Active lexical/NLL loan tracked during the forward UPQ-SSA walk.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiveLoan {
    place: Place,
    kind: BorrowKind,
}

/// Resolved basic-block slice over `arena.nodes` with CFG successor block IDs.
#[derive(Debug, Clone)]
struct BlockSlice {
    id: u32,
    node_start: usize,
    node_end: usize,
    successors: Vec<u32>,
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

    let fn_forbid_cow = sig.forbid_cow_clone || sig.zone == ZoneTag::ZoneA;
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut emitted_keys: BTreeSet<(u32, u32, u32, DiagCode)> = BTreeSet::new();
    let mut checked_nodes = 0usize;

    // Pre-pass: register stack slots, derived field/index places, and initial uniqueness.
    let mut declared_slots: BTreeSet<u32> = BTreeSet::new();
    let mut slot_types: BTreeMap<u32, TypeId> = BTreeMap::new();
    let mut slot_places: BTreeMap<u32, Place> = BTreeMap::new();
    let mut uniqueness: BTreeMap<u32, Uniqueness> = BTreeMap::new();
    let mut init_trie = PlaceTrie::new();
    let mut borrow_cfg = BorrowCfg::new(blocks[0].id);

    for blk in &blocks {
        for node_idx in blk.node_start..blk.node_end {
            let node = arena.nodes[node_idx];
            let node_id = index_to_u32(node_idx);
            let Some(op) = node.opcode() else {
                continue;
            };
            match op {
                OpCode::StackSlot => {
                    declared_slots.insert(node_id);
                    slot_places.insert(node_id, Place::local(node_id));
                    uniqueness.insert(node_id, Uniqueness::Unique);
                    let field_count = arena
                        .types
                        .get(node_idx)
                        .copied()
                        .and_then(|ty| {
                            slot_types.insert(node_id, ty);
                            lookup_type(types, ty)
                        })
                        .map_or(0, |info| info.field_count);
                    if field_count > 0 {
                        init_trie.declare_local_with_fields(node_id, field_count);
                        borrow_cfg.declare_local_with_fields(node_id, field_count);
                    } else {
                        init_trie.declare_local(node_id);
                        borrow_cfg.declare_local(node_id);
                    }
                }
                OpCode::Param | OpCode::Alloc | OpCode::ReuseConstruct => {
                    uniqueness.insert(node_id, Uniqueness::Unique);
                }
                OpCode::FieldAddr => {
                    let base = slot_places
                        .get(&node.a)
                        .cloned()
                        .unwrap_or_else(|| Place::local(node.a));
                    slot_places.insert(node_id, base.field(node.b));
                }
                OpCode::IndexAddr => {
                    let base = slot_places
                        .get(&node.a)
                        .cloned()
                        .unwrap_or_else(|| Place::local(node.a));
                    slot_places.insert(node_id, base.index());
                }
                OpCode::BorrowShared | OpCode::BorrowMut => {
                    borrow_cfg.declare_local(node_id);
                }
                _ => {}
            }
        }
    }

    // Build CFG predecessors when successor lists are populated.
    let has_cfg_edges = blocks.iter().any(|b| !b.successors.is_empty());
    let mut preds: BTreeMap<u32, Vec<u32>> = blocks.iter().map(|b| (b.id, Vec::new())).collect();
    if has_cfg_edges {
        for blk in &blocks {
            for &succ in &blk.successors {
                if let Some(list) = preds.get_mut(&succ) {
                    list.push(blk.id);
                }
            }
        }
    }

    // Fixed-point forward PlaceTrie join across blocks when CFG edges exist.
    let block_in_tries = if has_cfg_edges {
        solve_block_entry_tries(
            arena,
            &blocks,
            &preds,
            &init_trie,
            &slot_places,
            &slot_types,
            types,
        )
    } else {
        BTreeMap::new()
    };

    let mut linear_trie = init_trie.clone();
    let mut final_trie: Option<PlaceTrie> = None;
    let mut point_to_node: BTreeMap<Point, usize> = BTreeMap::new();

    for blk in &blocks {
        let mut trie = if has_cfg_edges {
            block_in_tries
                .get(&blk.id)
                .cloned()
                .unwrap_or_else(|| init_trie.clone())
        } else {
            linear_trie.clone()
        };

        let mut active_loans: BTreeMap<u32, ActiveLoan> = BTreeMap::new();
        let mut stmts: Vec<Stmt> = Vec::new();

        for node_idx in blk.node_start..blk.node_end {
            checked_nodes += 1;
            let node = arena.nodes[node_idx];
            let node_id = index_to_u32(node_idx);
            let span = span_for_node(arena, node_idx);
            let Some(op) = node.opcode() else {
                continue;
            };

            match op {
                OpCode::StackSlot => {
                    // Already declared in `init_trie` and `borrow_cfg`; starts `Uninit`.
                }
                OpCode::Store => {
                    let place = resolve_place(node.a, &slot_places);
                    if declared_slots.contains(&place.root) {
                        for (&loan_node, loan) in &active_loans {
                            if places_conflict(&place, &loan.place) {
                                push_diag(
                                    &mut diagnostics,
                                    &mut emitted_keys,
                                    DiagCode::EMemMoveWhileBorrowed,
                                    span,
                                    format!(
                                        "cannot store to slot {} while active borrow from node {} overlaps it",
                                        place.root, loan_node
                                    ),
                                );
                            }
                        }
                        let _ = trie.mark_init(&place);
                        let pt = Point::new(blk.id, index_to_u32(stmts.len()));
                        point_to_node.insert(pt, node_idx);
                        stmts.push(Stmt::Assign { place });
                    }
                }
                OpCode::Load => {
                    let place = resolve_place(node.a, &slot_places);
                    if declared_slots.contains(&place.root) {
                        if let Err(err) = trie.check_readable(&place) {
                            emit_place_error(&mut diagnostics, &mut emitted_keys, span, &err);
                        }
                        for (&loan_node, loan) in &active_loans {
                            if loan.kind == BorrowKind::Mut && places_conflict(&place, &loan.place)
                            {
                                push_diag(
                                    &mut diagnostics,
                                    &mut emitted_keys,
                                    DiagCode::EMemMoveWhileBorrowed,
                                    span,
                                    format!(
                                        "cannot load from slot {} while mutable borrow from node {} is active",
                                        place.root, loan_node
                                    ),
                                );
                            }
                        }
                        let is_move = load_moves_place(
                            node.meta_decoded().mult_grade(),
                            place.root,
                            &slot_types,
                            types,
                        );
                        let pt = Point::new(blk.id, index_to_u32(stmts.len()));
                        point_to_node.insert(pt, node_idx);
                        if is_move {
                            let _ = trie.mark_moved(&place);
                            stmts.push(Stmt::Move { place });
                        } else {
                            stmts.push(Stmt::Read { place });
                        }
                    }
                    // Preserve uniqueness propagation from loaded source if tracked.
                    if let Some(&src_u) = uniqueness.get(&node.a) {
                        uniqueness.insert(node_id, src_u);
                    }
                }
                OpCode::BorrowShared | OpCode::BorrowMut => {
                    let kind = if op == OpCode::BorrowMut {
                        BorrowKind::Mut
                    } else {
                        BorrowKind::Shared
                    };
                    let place = resolve_place(node.a, &slot_places);
                    if declared_slots.contains(&place.root) {
                        if let Err(err) = trie.check_readable(&place) {
                            emit_place_error(&mut diagnostics, &mut emitted_keys, span, &err);
                        }
                        if active_loans.len() >= MAX_LOANS {
                            push_diag(
                                &mut diagnostics,
                                &mut emitted_keys,
                                DiagCode::EMemLoanLimit,
                                span,
                                format!(
                                    "active borrow count exceeded 64-loan limit ({MAX_LOANS}) at node {node_id}"
                                ),
                            );
                        }
                        for (&loan_node, loan) in &active_loans {
                            let conflicts = match kind {
                                BorrowKind::Shared => {
                                    loan.kind == BorrowKind::Mut
                                        && places_conflict(&place, &loan.place)
                                }
                                BorrowKind::Mut => places_conflict(&place, &loan.place),
                            };
                            if conflicts {
                                push_diag(
                                    &mut diagnostics,
                                    &mut emitted_keys,
                                    DiagCode::EMemDisjointFail,
                                    span,
                                    format!(
                                        "conflicting {:?} borrow of slot {} while borrow from node {} is active",
                                        kind, place.root, loan_node
                                    ),
                                );
                            }
                        }
                        active_loans.insert(
                            node_id,
                            ActiveLoan {
                                place: place.clone(),
                                kind,
                            },
                        );
                        let pt = Point::new(blk.id, index_to_u32(stmts.len()));
                        point_to_node.insert(pt, node_idx);
                        stmts.push(Stmt::Borrow {
                            holder: node_id,
                            place,
                            kind,
                        });
                    }
                }
                OpCode::EndLoan => {
                    active_loans.remove(&node.a);
                    let pt = Point::new(blk.id, index_to_u32(stmts.len()));
                    point_to_node.insert(pt, node_idx);
                    stmts.push(Stmt::StorageDead { local: node.a });
                }
                OpCode::Dup => {
                    uniqueness.insert(node.a, Uniqueness::Shared);
                    uniqueness.insert(node_id, Uniqueness::Shared);
                }
                OpCode::Drop | OpCode::DropReuse => {
                    let place = resolve_place(node.a, &slot_places);
                    if declared_slots.contains(&place.root) {
                        for (&loan_node, loan) in &active_loans {
                            if places_conflict(&place, &loan.place) {
                                push_diag(
                                    &mut diagnostics,
                                    &mut emitted_keys,
                                    DiagCode::EMemMoveWhileBorrowed,
                                    span,
                                    format!(
                                        "cannot drop slot {} while borrow from node {} is active",
                                        place.root, loan_node
                                    ),
                                );
                            }
                        }
                        let _ = trie.mark_moved(&place);
                        let pt = Point::new(blk.id, index_to_u32(stmts.len()));
                        point_to_node.insert(pt, node_idx);
                        stmts.push(Stmt::Move { place });
                    }
                }
                OpCode::CowCheck => {
                    let forbid_cow_clone = fn_forbid_cow
                        || node.meta_decoded().zone() == ZoneTag::ZoneA
                        || (node.flags & NodeFlags::IS_ZERO_ALLOC) != 0
                        || node.b != 0;
                    let target_uniqueness = if node.c != 0 {
                        Uniqueness::Shared
                    } else {
                        uniqueness
                            .get(&node.a)
                            .copied()
                            .unwrap_or(Uniqueness::Shared)
                    };
                    let policy = CowClonePolicy { forbid_cow_clone };
                    if let Err(err) = policy.check_static_mutation(target_uniqueness) {
                        let code = err.diag_code().unwrap_or(DiagCode::EMemPromoteForbidden);
                        push_diag(
                            &mut diagnostics,
                            &mut emitted_keys,
                            code,
                            span,
                            format!(
                                "forbid_cow_clone violation in `{}` at node {node_id} on target {}: {err}",
                                sig.name, node.a
                            ),
                        );
                    }
                }
                _ => {}
            }
        }

        borrow_cfg.add_block(BasicBlock::new(blk.id, stmts, blk.successors.clone()));

        if !has_cfg_edges {
            linear_trie = trie.clone();
        }
        if blk.successors.is_empty() {
            final_trie = Some(match final_trie {
                Some(existing) => PlaceTrie::join_branches(&existing, &trie),
                None => trie,
            });
        }
    }

    // Run Brandner-style 64-loan NLL borrow checker for cross-block / loop soundness.
    let nll_analysis = BorrowChecker::analyze(&borrow_cfg);
    for err in &nll_analysis.errors {
        match err {
            BorrowError::MutWhileBorrowed {
                point,
                place,
                conflicting_loan,
            } => {
                let span = span_for_point(arena, &point_to_node, *point);
                push_diag(
                    &mut diagnostics,
                    &mut emitted_keys,
                    DiagCode::EMemMoveWhileBorrowed,
                    span,
                    format!(
                        "cannot mutate or move slot {} while loan {} is live",
                        place.root, conflicting_loan.0
                    ),
                );
            }
            BorrowError::ReadWhileMutBorrowed {
                point,
                place,
                conflicting_loan,
            } => {
                let span = span_for_point(arena, &point_to_node, *point);
                push_diag(
                    &mut diagnostics,
                    &mut emitted_keys,
                    DiagCode::EMemMoveWhileBorrowed,
                    span,
                    format!(
                        "cannot read slot {} while mutable loan {} is live",
                        place.root, conflicting_loan.0
                    ),
                );
            }
            BorrowError::UseAfterMove { point, place } => {
                let span = span_for_point(arena, &point_to_node, *point);
                push_diag(
                    &mut diagnostics,
                    &mut emitted_keys,
                    DiagCode::EMemLinearSplitState,
                    span,
                    format!("use of uninitialized or moved slot {}", place.root),
                );
            }
            BorrowError::LoanBudgetExceeded { attempted, limit } => {
                push_diag(
                    &mut diagnostics,
                    &mut emitted_keys,
                    DiagCode::EMemLoanLimit,
                    Span::DUMMY,
                    format!("loan budget exceeded: attempted {attempted} loans (limit {limit})"),
                );
            }
        }
    }

    let exit_trie = final_trie.unwrap_or(linear_trie);
    let lifo_drops = exit_trie.compute_lifo_drops();

    // Verify no linear stack slot remains unconsumed on function exit.
    for drop_ob in &lifo_drops {
        let root = drop_ob.place.root;
        if let Some(&ty) = slot_types.get(&root)
            && lookup_type(types, ty).is_some_and(|info| info.is_linear)
        {
            let span = span_for_node(arena, root as usize);
            push_diag(
                &mut diagnostics,
                &mut emitted_keys,
                DiagCode::EMemLinearEarlyExit,
                span,
                format!("linear stack slot {root} left unconsumed on exit of `{}`", sig.name),
            );
        }
    }

    MemCheckReport {
        checked_nodes,
        lifo_drop_slots: lifo_drops.len(),
        diagnostics,
    }
}

fn lookup_type(types: &[IrTypeInfo], ty: TypeId) -> Option<&IrTypeInfo> {
    if ty.is_none() {
        return None;
    }
    if let Some(info) = types.get(ty.index())
        && info.id == ty
    {
        return Some(info);
    }
    types.iter().find(|info| info.id == ty)
}

fn load_moves_place(
    mult: MultGrade,
    slot_root: u32,
    slot_types: &BTreeMap<u32, TypeId>,
    types: &[IrTypeInfo],
) -> bool {
    if matches!(mult, MultGrade::Linear | MultGrade::Affine) {
        return true;
    }
    slot_types
        .get(&slot_root)
        .and_then(|&ty| lookup_type(types, ty))
        .is_some_and(|info| info.is_linear || !info.is_copy)
}

fn collect_block_slices(arena: &UpqFunctionArena) -> Vec<BlockSlice> {
    if arena.block_spans.is_empty() {
        if arena.nodes.is_empty() {
            return Vec::new();
        }
        return vec![BlockSlice {
            id: 0,
            node_start: 0,
            node_end: arena.nodes.len(),
            successors: Vec::new(),
        }];
    }

    let mut slices = Vec::with_capacity(arena.block_spans.len());
    for (idx, blk) in arena.block_spans.iter().enumerate() {
        let start = (blk.node_start as usize).min(arena.nodes.len());
        let end = start
            .saturating_add(blk.node_len as usize)
            .min(arena.nodes.len());
        let successors = arena
            .ext_slice(blk.succ_start, blk.succ_len)
            .map(<[u32]>::to_vec)
            .unwrap_or_default();
        slices.push(BlockSlice {
            id: index_to_u32(idx),
            node_start: start,
            node_end: end,
            successors,
        });
    }
    slices
}

fn solve_block_entry_tries(
    arena: &UpqFunctionArena,
    blocks: &[BlockSlice],
    preds: &BTreeMap<u32, Vec<u32>>,
    init_trie: &PlaceTrie,
    slot_places: &BTreeMap<u32, Place>,
    slot_types: &BTreeMap<u32, TypeId>,
    types: &[IrTypeInfo],
) -> BTreeMap<u32, PlaceTrie> {
    let mut block_in: BTreeMap<u32, PlaceTrie> = BTreeMap::new();
    let mut block_out: BTreeMap<u32, PlaceTrie> = BTreeMap::new();
    let entry_id = blocks[0].id;
    block_in.insert(entry_id, init_trie.clone());

    let mut changed = true;
    while changed {
        changed = false;
        for blk in blocks {
            let in_state = if blk.id == entry_id {
                let mut acc = init_trie.clone();
                if let Some(pred_list) = preds.get(&blk.id) {
                    for &p in pred_list {
                        if let Some(pred_out) = block_out.get(&p) {
                            acc = PlaceTrie::join_branches(&acc, pred_out);
                        }
                    }
                }
                acc
            } else {
                let mut acc: Option<PlaceTrie> = None;
                if let Some(pred_list) = preds.get(&blk.id) {
                    for &p in pred_list {
                        if let Some(pred_out) = block_out.get(&p) {
                            acc = Some(match acc {
                                Some(existing) => PlaceTrie::join_branches(&existing, pred_out),
                                None => pred_out.clone(),
                            });
                        }
                    }
                }
                let Some(state) = acc else {
                    continue;
                };
                state
            };

            if block_in.get(&blk.id) != Some(&in_state) {
                block_in.insert(blk.id, in_state.clone());
                changed = true;
            }

            let mut out_state = in_state;
            for node_idx in blk.node_start..blk.node_end {
                let node = arena.nodes[node_idx];
                let Some(op) = node.opcode() else {
                    continue;
                };
                match op {
                    OpCode::Store => {
                        let place = resolve_place(node.a, slot_places);
                        let _ = out_state.mark_init(&place);
                    }
                    OpCode::Load => {
                        let place = resolve_place(node.a, slot_places);
                        if load_moves_place(
                            node.meta_decoded().mult_grade(),
                            place.root,
                            slot_types,
                            types,
                        ) {
                            let _ = out_state.mark_moved(&place);
                        }
                    }
                    OpCode::Drop | OpCode::DropReuse => {
                        let place = resolve_place(node.a, slot_places);
                        let _ = out_state.mark_moved(&place);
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

fn resolve_place(node_ref: u32, slot_places: &BTreeMap<u32, Place>) -> Place {
    slot_places
        .get(&node_ref)
        .cloned()
        .unwrap_or_else(|| Place::local(node_ref))
}

fn span_for_node(arena: &UpqFunctionArena, node_idx: usize) -> Span {
    arena
        .debug_spans
        .get(node_idx)
        .copied()
        .map(Span::from)
        .unwrap_or(Span::DUMMY)
}

fn span_for_point(
    arena: &UpqFunctionArena,
    point_to_node: &BTreeMap<Point, usize>,
    point: Point,
) -> Span {
    point_to_node
        .get(&point)
        .copied()
        .map_or(Span::DUMMY, |idx| span_for_node(arena, idx))
}

fn index_to_u32(idx: usize) -> u32 {
    u32::try_from(idx).unwrap_or(u32::MAX)
}

fn push_diag(
    diagnostics: &mut Vec<Diagnostic>,
    emitted_keys: &mut BTreeSet<(u32, u32, u32, DiagCode)>,
    code: DiagCode,
    span: Span,
    message: String,
) {
    let key = (span.file.as_u32(), span.start, span.end, code);
    if emitted_keys.insert(key) {
        diagnostics.push(Diagnostic::error(code, span, message));
    }
}

fn emit_place_error(
    diagnostics: &mut Vec<Diagnostic>,
    emitted_keys: &mut BTreeSet<(u32, u32, u32, DiagCode)>,
    span: Span,
    err: &PlaceError,
) {
    let message = match err {
        PlaceError::UnknownLocal(id) => format!("access to undeclared stack slot {id}"),
        PlaceError::UseOfUninit(place) => {
            format!("use before initialization of stack slot {}", place.root)
        }
        PlaceError::UseAfterMove(place) => {
            format!("use after move of stack slot {}", place.root)
        }
        PlaceError::UseOfPartiallyMoved(place) => {
            format!("use of partially moved stack slot {}", place.root)
        }
    };
    push_diag(
        diagnostics,
        emitted_keys,
        DiagCode::EMemLinearSplitState,
        span,
        message,
    );
}

#[cfg(test)]
mod tests {
    use gift_ir::module::{TY_I64, TY_UNIT, UpqModule};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{BlockSpan, NodeMeta, OperandEnc, UnwindTier, UpqNode};

    use super::*;

    fn default_types() -> Vec<IrTypeInfo> {
        let mut module = UpqModule::new("test_mod");
        module.intern_default_types();
        module.types
    }

    fn mk_sig(id: u64, name: &str, zone: ZoneTag, forbid_cow_clone: bool) -> IrFnSig {
        IrFnSig {
            fn_def_id: id,
            name: String::from(name),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_UNIT,
            zone,
            forbid_cow_clone,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    fn mk_node(op: OpCode, zone: ZoneTag, mult: MultGrade, a: u32, b: u32, c: u32) -> UpqNode {
        let meta = NodeMeta::pack(zone, UnwindTier::NoUnwind, mult, OperandEnc::Inline3);
        UpqNode::new(op, meta, NodeFlags::EMPTY, a, b, c)
    }

    #[test]
    fn clean_function_passes_and_computes_lifo_drops() {
        let types = default_types();
        let sig = mk_sig(1, "clean_fn", ZoneTag::ZoneA, true);
        let mut arena = UpqFunctionArena::new(1, 1);

        let s0 = DebugSpan::new(0, 4).unwrap_or(DebugSpan::DUMMY);
        let s1 = DebugSpan::new(5, 9).unwrap_or(DebugSpan::DUMMY);
        let s2 = DebugSpan::new(10, 14).unwrap_or(DebugSpan::DUMMY);
        let s3 = DebugSpan::new(15, 19).unwrap_or(DebugSpan::DUMMY);
        let s4 = DebugSpan::new(20, 24).unwrap_or(DebugSpan::DUMMY);
        let s5 = DebugSpan::new(25, 29).unwrap_or(DebugSpan::DUMMY);
        let s6 = DebugSpan::new(30, 34).unwrap_or(DebugSpan::DUMMY);

        let slot = arena.push_node(
            mk_node(
                OpCode::StackSlot,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                0,
                0,
                0,
            ),
            TY_I64,
            s0,
        );
        let val = arena.push_node(
            mk_node(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                42,
                0,
                0,
            ),
            TY_I64,
            s1,
        );
        let _store = arena.push_node(
            mk_node(
                OpCode::Store,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                slot.raw(),
                val.raw(),
                0,
            ),
            TY_UNIT,
            s2,
        );
        let loan = arena.push_node(
            mk_node(
                OpCode::BorrowShared,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                slot.raw(),
                0,
                0,
            ),
            TY_I64,
            s3,
        );
        let _load = arena.push_node(
            mk_node(
                OpCode::Load,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                slot.raw(),
                0,
                0,
            ),
            TY_I64,
            s4,
        );
        let _end = arena.push_node(
            mk_node(
                OpCode::EndLoan,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                loan.raw(),
                0,
                0,
            ),
            TY_UNIT,
            s5,
        );
        let _cow = arena.push_node(
            mk_node(
                OpCode::CowCheck,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                slot.raw(),
                1,
                0,
            ),
            TY_UNIT,
            s6,
        );

        arena.push_block(BlockSpan::new(0, 7));

        let report = check_upq_function_mem(&arena, &sig, &types);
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
        let types = default_types();
        let sig = mk_sig(2, "uninit_fn", ZoneTag::ZoneA, true);
        let mut arena = UpqFunctionArena::new(2, 1);

        let s0 = DebugSpan::new(0, 8).unwrap_or(DebugSpan::DUMMY);
        let s1 = DebugSpan::new(9, 17).unwrap_or(DebugSpan::DUMMY);

        let slot = arena.push_node(
            mk_node(
                OpCode::StackSlot,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                0,
                0,
                0,
            ),
            TY_I64,
            s0,
        );
        let _load = arena.push_node(
            mk_node(
                OpCode::Load,
                ZoneTag::ZoneA,
                MultGrade::Unrestricted,
                slot.raw(),
                0,
                0,
            ),
            TY_I64,
            s1,
        );

        arena.push_block(BlockSpan::new(0, 2));

        let report = check_upq_function_mem(&arena, &sig, &types);
        assert!(!report.is_ok());
        assert_eq!(report.checked_nodes, 2);
        assert_eq!(report.lifo_drop_slots, 0);
        assert!(
            report.diagnostics.iter().any(|d| {
                d.code == DiagCode::EMemLinearSplitState
                    && d.message.contains("use before initialization")
            }),
            "expected use-before-init diagnostic, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn forbid_cow_clone_rejects_shared_cow_check() {
        let types = default_types();
        let sig = mk_sig(3, "forbid_cow_fn", ZoneTag::ZoneB, true);
        let mut arena = UpqFunctionArena::new(3, 1);

        let s0 = DebugSpan::new(0, 6).unwrap_or(DebugSpan::DUMMY);
        let s1 = DebugSpan::new(7, 13).unwrap_or(DebugSpan::DUMMY);
        let s2 = DebugSpan::new(14, 20).unwrap_or(DebugSpan::DUMMY);

        let buf = arena.push_node(
            mk_node(
                OpCode::Alloc,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                0,
                0,
                0,
            ),
            TY_I64,
            s0,
        );
        let _dup = arena.push_node(
            mk_node(
                OpCode::Dup,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                buf.raw(),
                0,
                0,
            ),
            TY_I64,
            s1,
        );
        let _cow = arena.push_node(
            mk_node(
                OpCode::CowCheck,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                buf.raw(),
                0,
                0,
            ),
            TY_UNIT,
            s2,
        );

        arena.push_block(BlockSpan::new(0, 3));

        let report = check_upq_function_mem(&arena, &sig, &types);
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
        let types = default_types();
        let sig = mk_sig(4, "borrow_conflict_fn", ZoneTag::ZoneB, false);
        let mut arena = UpqFunctionArena::new(4, 1);

        let s0 = DebugSpan::new(0, 4).unwrap_or(DebugSpan::DUMMY);
        let s1 = DebugSpan::new(5, 9).unwrap_or(DebugSpan::DUMMY);
        let s2 = DebugSpan::new(10, 14).unwrap_or(DebugSpan::DUMMY);
        let s3 = DebugSpan::new(15, 19).unwrap_or(DebugSpan::DUMMY);
        let s4 = DebugSpan::new(20, 24).unwrap_or(DebugSpan::DUMMY);

        let slot = arena.push_node(
            mk_node(
                OpCode::StackSlot,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                0,
                0,
                0,
            ),
            TY_I64,
            s0,
        );
        let val = arena.push_node(
            mk_node(
                OpCode::ConstInt,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                7,
                0,
                0,
            ),
            TY_I64,
            s1,
        );
        let _store = arena.push_node(
            mk_node(
                OpCode::Store,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                slot.raw(),
                val.raw(),
                0,
            ),
            TY_UNIT,
            s2,
        );
        let _mut_loan = arena.push_node(
            mk_node(
                OpCode::BorrowMut,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                slot.raw(),
                0,
                0,
            ),
            TY_I64,
            s3,
        );
        let _bad_store = arena.push_node(
            mk_node(
                OpCode::Store,
                ZoneTag::ZoneB,
                MultGrade::Unrestricted,
                slot.raw(),
                val.raw(),
                0,
            ),
            TY_UNIT,
            s4,
        );

        arena.push_block(BlockSpan::new(0, 5));

        let report = check_upq_function_mem(&arena, &sig, &types);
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
}
