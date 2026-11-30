//! Steensgaard almost-linear points-to alias analysis, intra-procedural escape
//! analysis, and Scalar Replacement of Aggregates (SROA) over [`UpqFunctionArena`].
//!
//! Built on [`UnionFind`] and [`node_operand_ids`] from `crate::unified_kernel`.
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only).

use std::collections::{BTreeMap, BTreeSet};

use crate::unified_kernel::{UnionFind, node_operand_ids};
use crate::upq::{NodeId, OpCode, TypeId, UpqFunctionArena, UpqNode};

// ============================================================================
// 1. Steensgaard Almost-Linear Union-Find Points-To Engine
// ============================================================================

/// Result of a sound points-to alias query between two pointer identifiers.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum AliasResult {
    /// Provably disjoint memory locations.
    NoAlias,
    /// Conservative sound fallback when locations may overlap or are unknown.
    MayAlias,
    /// Provably identical single concrete memory location.
    MustAlias,
}

/// Elementary Steensgaard points-to constraint over `u32` pointer/location IDs.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum PointsToConstraint {
    /// `dst = &target` (address-of a concrete allocation or location).
    AddrOf { dst: u32, target: u32 },
    /// `dst = src` (pointer copy / alias).
    Copy { dst: u32, src: u32 },
    /// `dst = *src` (pointer dereference load).
    Load { dst: u32, src: u32 },
    /// `*dst = src` (pointer dereference store).
    Store { dst: u32, src: u32 },
}

#[derive(Debug, Clone, Eq, PartialEq, Default)]
struct EClass {
    points_to: Option<u32>,
    is_unknown: bool,
    alloc_origin: Option<u32>,
    multi_alloc: bool,
}

/// Almost-linear $O(N \alpha(N))$ Steensgaard points-to alias analyzer backed
/// by [`UnionFind`] path-compressed equivalence classes.
#[derive(Debug, Clone, Default)]
pub struct SteensgaardAnalyzer {
    uf: UnionFind,
    classes: Vec<EClass>,
    var_to_class: BTreeMap<u32, u32>,
    loc_to_class: BTreeMap<u32, u32>,
    subobject_vars: BTreeSet<u32>,
}

impl SteensgaardAnalyzer {
    /// Creates an empty [`SteensgaardAnalyzer`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a [`SteensgaardAnalyzer`] by extracting pointer/memory constraints from `arena`.
    #[must_use]
    pub fn from_arena(arena: &UpqFunctionArena) -> Self {
        let mut aa = Self::new();
        let n = arena.nodes.len();
        let mut ops = Vec::new();

        for (idx, node) in arena.nodes.iter().enumerate() {
            let nid = idx as u32;
            let Some(op) = node.opcode() else { continue };
            match op {
                OpCode::StackSlot | OpCode::Alloc | OpCode::ReuseConstruct => aa.add_addr_of(nid, nid),
                OpCode::FieldAddr
                | OpCode::IndexAddr
                | OpCode::BorrowShared
                | OpCode::BorrowMut
                | OpCode::BitCast
                | OpCode::Dup
                | OpCode::Load
                | OpCode::VecLoad => {
                    if !is_valid_node_ref(node.a, n) {
                        aa.mark_unknown(nid);
                    } else if matches!(op, OpCode::Load | OpCode::VecLoad) {
                        aa.add_load(nid, node.a);
                    } else {
                        aa.add_copy(nid, node.a);
                        if matches!(op, OpCode::FieldAddr | OpCode::IndexAddr) {
                            aa.subobject_vars.insert(nid);
                        }
                    }
                }
                OpCode::Store | OpCode::VecStore | OpCode::MemCopy
                    if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) =>
                {
                    if op == OpCode::MemCopy {
                        aa.add_memcopy(node.a, node.b);
                    } else {
                        aa.add_store(node.a, node.b);
                    }
                }
                OpCode::Phi | OpCode::Select | OpCode::CtSelect => {
                    if op == OpCode::Phi {
                        collect_valid_operands(arena, node, n, &mut ops);
                    } else {
                        ops.clear();
                        ops.extend([node.b, node.c].into_iter().filter(|&v| is_valid_node_ref(v, n)));
                    }
                    if ops.is_empty() {
                        aa.mark_unknown(nid);
                    } else {
                        for &val in &ops {
                            aa.add_copy(nid, val);
                        }
                    }
                }
                OpCode::Param | OpCode::ClosureEnv => aa.mark_unknown(nid),
                OpCode::Call
                | OpCode::TailCall
                | OpCode::CallIndirect
                | OpCode::EffPerform
                | OpCode::EffHandle => {
                    aa.mark_unknown(nid);
                    node_operand_ids(arena, node, &mut ops);
                    let skip = usize::from(op == OpCode::CallIndirect && node.a != NodeId::NONE.raw());
                    for &arg in &ops[skip..] {
                        if (arg as usize) < n {
                            aa.mark_pointee_unknown_if_present(arg);
                        }
                    }
                }
                _ => {}
            }
        }
        aa
    }

    /// Adds a [`PointsToConstraint`] to the equivalence-class system.
    pub fn add_constraint(&mut self, constraint: PointsToConstraint) {
        match constraint {
            PointsToConstraint::AddrOf { dst, target } => self.add_addr_of(dst, target),
            PointsToConstraint::Copy { dst, src } => self.add_copy(dst, src),
            PointsToConstraint::Load { dst, src } => self.add_load(dst, src),
            PointsToConstraint::Store { dst, src } => self.add_store(dst, src),
        }
    }

    /// Records `dst = &target` (`AddrOf` constraint).
    pub fn add_addr_of(&mut self, dst: u32, target: u32) {
        let (dst_cls, loc_cls) = (self.ensure_var(dst), self.ensure_loc(target));
        self.link_points_to(dst_cls, loc_cls);
    }

    /// Records `dst = src` (`Copy` constraint).
    pub fn add_copy(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_var(dst), self.ensure_var(src));
        let src_pt = self.ensure_points_to(src_cls);
        self.link_points_to(dst_cls, src_pt);
        self.propagate_unknown(src_cls, dst_cls);
    }

    /// Records `dst = *src` (`Load` constraint).
    pub fn add_load(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_var(dst), self.ensure_var(src));
        let src_pt = self.ensure_points_to(src_cls);
        let loaded_pt = self.ensure_points_to(src_pt);
        self.link_points_to(dst_cls, loaded_pt);
        self.propagate_unknown(src_cls, dst_cls);
    }

    /// Records `*dst = src` (`Store` constraint).
    pub fn add_store(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_var(dst), self.ensure_var(src));
        let (dst_pt, src_pt) = (self.ensure_points_to(dst_cls), self.ensure_points_to(src_cls));
        self.link_points_to(dst_pt, src_pt);
        self.propagate_unknown(dst_cls, src_pt);
    }

    /// Records a memory copy from `*src` into `*dst`.
    pub fn add_memcopy(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_var(dst), self.ensure_var(src));
        let (dst_pt, src_pt) = (self.ensure_points_to(dst_cls), self.ensure_points_to(src_cls));
        let (src_inner, dst_inner) = (self.ensure_points_to(src_pt), self.ensure_points_to(dst_pt));
        let _ = self.unify(dst_inner, src_inner);
    }

    /// Marks variable `var` as pointing to unknown/external memory (fail-closed).
    pub fn mark_unknown(&mut self, var: u32) {
        let cls = self.ensure_var(var);
        let rep = self.uf.find(cls) as usize;
        self.classes[rep].is_unknown = true;
        self.mark_pointee_unknown_at(rep);
    }

    /// Queries whether pointer `a` and pointer `b` alias (sound fail-closed).
    #[must_use]
    pub fn query_alias(&self, a: u32, b: u32) -> AliasResult {
        let (Some(&cls_a), Some(&cls_b)) = (self.var_to_class.get(&a), self.var_to_class.get(&b))
        else {
            return AliasResult::MayAlias;
        };
        let (rep_a, rep_b) = (self.uf.find_const(cls_a) as usize, self.uf.find_const(cls_b) as usize);
        if self.classes[rep_a].is_unknown || self.classes[rep_b].is_unknown {
            return AliasResult::MayAlias;
        }
        if a == b {
            return AliasResult::MustAlias;
        }
        let (Some(pt_a_raw), Some(pt_b_raw)) =
            (self.classes[rep_a].points_to, self.classes[rep_b].points_to)
        else {
            return AliasResult::MayAlias;
        };
        let (pt_a, pt_b) = (self.uf.find_const(pt_a_raw) as usize, self.uf.find_const(pt_b_raw) as usize);
        if self.classes[pt_a].is_unknown || self.classes[pt_b].is_unknown {
            return AliasResult::MayAlias;
        }
        if pt_a != pt_b {
            return AliasResult::NoAlias;
        }
        if self.classes[pt_a].alloc_origin.is_some()
            && !self.classes[pt_a].multi_alloc
            && !self.subobject_vars.contains(&a)
            && !self.subobject_vars.contains(&b)
        {
            AliasResult::MustAlias
        } else {
            AliasResult::MayAlias
        }
    }

    /// Returns the number of allocated equivalence classes in the forest.
    #[must_use]
    pub fn class_count(&self) -> usize {
        self.classes.len()
    }

    /// Returns the canonical representative class index for `var`, if registered.
    #[must_use]
    pub fn representative(&self, var: u32) -> Option<usize> {
        self.var_to_class.get(&var).map(|&cls| self.uf.find_const(cls) as usize)
    }

    /// Flattens all parent pointers in the union-find forest via full path compression.
    pub fn compress_all(&mut self) {
        for i in 0..self.uf.len() {
            let _ = self.uf.find(i as u32);
        }
    }

    fn alloc_class(&mut self, alloc_origin: Option<u32>) -> u32 {
        let id = self.uf.push();
        self.classes.push(EClass { alloc_origin, ..EClass::default() });
        id
    }

    fn ensure_var(&mut self, var: u32) -> u32 {
        ensure_mapped(&mut self.var_to_class, &mut self.uf, &mut self.classes, var, None)
    }

    fn ensure_loc(&mut self, loc: u32) -> u32 {
        ensure_mapped(&mut self.loc_to_class, &mut self.uf, &mut self.classes, loc, Some(loc))
    }

    fn ensure_points_to(&mut self, cls: u32) -> u32 {
        let rep = self.uf.find(cls);
        if let Some(pt) = self.classes[rep as usize].points_to {
            return self.uf.find(pt);
        }
        let fresh = self.alloc_class(None);
        let cur_rep = self.uf.find(rep) as usize;
        self.classes[cur_rep].points_to = Some(fresh);
        fresh
    }

    fn link_points_to(&mut self, owner_cls: u32, target_cls: u32) {
        let (owner_rep, target_rep) = (self.uf.find(owner_cls), self.uf.find(target_cls));
        if let Some(existing) = self.classes[owner_rep as usize].points_to {
            let merged = self.unify(existing, target_rep);
            let cur_owner = self.uf.find(owner_rep) as usize;
            self.classes[cur_owner].points_to = Some(merged);
        } else {
            self.classes[owner_rep as usize].points_to = Some(target_rep);
        }
    }

    fn propagate_unknown(&mut self, from_cls: u32, to_cls: u32) {
        let from_rep = self.uf.find(from_cls) as usize;
        if self.classes[from_rep].is_unknown {
            let to_rep = self.uf.find(to_cls) as usize;
            self.classes[to_rep].is_unknown = true;
        }
    }

    fn mark_pointee_unknown_at(&mut self, rep: usize) {
        if let Some(pt) = self.classes[rep].points_to {
            let pt_rep = self.uf.find(pt) as usize;
            self.classes[pt_rep].is_unknown = true;
        }
    }

    fn mark_pointee_unknown_if_present(&mut self, var: u32) {
        if let Some(&cls) = self.var_to_class.get(&var) {
            let rep = self.uf.find(cls) as usize;
            self.mark_pointee_unknown_at(rep);
        }
    }

    fn unify(&mut self, a: u32, b: u32) -> u32 {
        let (ra, rb) = (self.uf.find(a), self.uf.find(b));
        if ra == rb {
            return ra;
        }
        let (ca, cb) = (&self.classes[ra as usize], &self.classes[rb as usize]);
        let (pt_a, pt_b) = (ca.points_to, cb.points_to);
        let merged_unknown = ca.is_unknown || cb.is_unknown;
        let merged_multi = ca.multi_alloc
            || cb.multi_alloc
            || matches!((ca.alloc_origin, cb.alloc_origin), (Some(oa), Some(ob)) if oa != ob);
        let merged_origin = if merged_multi { None } else { ca.alloc_origin.or(cb.alloc_origin) };

        let root = self.uf.union(ra, rb);
        let slot = &mut self.classes[root as usize];
        slot.is_unknown = merged_unknown;
        slot.multi_alloc = merged_multi;
        slot.alloc_origin = merged_origin;
        slot.points_to = pt_a.or(pt_b);

        if let (Some(ta), Some(tb)) = (pt_a, pt_b) {
            let merged_target = self.unify(ta, tb);
            let cur_root = self.uf.find(root);
            self.classes[cur_root as usize].points_to = Some(merged_target);
            return cur_root;
        }
        root
    }
}

fn ensure_mapped(
    map: &mut BTreeMap<u32, u32>,
    uf: &mut UnionFind,
    classes: &mut Vec<EClass>,
    key: u32,
    alloc_origin: Option<u32>,
) -> u32 {
    *map.entry(key).or_insert_with(|| {
        let id = uf.push();
        classes.push(EClass { alloc_origin, ..EClass::default() });
        id
    })
}

// ============================================================================
// 2. Intra-Procedural Escape Analysis
// ============================================================================

/// Monotonic 3-point escape lattice (`NoEscape < ArgEscape < GlobalEscape`).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum EscapeState {
    /// Allocation never leaves the current function frame; eligible for SROA.
    NoEscape,
    /// Allocation pointer is passed to a callee without proven global escape.
    ArgEscape,
    /// Allocation escapes via `Return`, `TailCall`, or store into external memory.
    GlobalEscape,
}

impl EscapeState {
    /// Lattice join (`⊔`), returning the more conservative escape state.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::GlobalEscape, _) | (_, Self::GlobalEscape) => Self::GlobalEscape,
            (Self::ArgEscape, _) | (_, Self::ArgEscape) => Self::ArgEscape,
            (Self::NoEscape, Self::NoEscape) => Self::NoEscape,
        }
    }
}

/// Complete intra-procedural escape report for an [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EscapeReport {
    /// Escape state for every [`OpCode::StackSlot`] node in the function.
    pub slot_states: BTreeMap<u32, EscapeState>,
    /// Deterministic sorted [`OpCode::StackSlot`] IDs with [`EscapeState::NoEscape`].
    pub non_escaping_slots: Vec<u32>,
    /// Deterministic sorted [`OpCode::StackSlot`] IDs with [`EscapeState::ArgEscape`].
    pub arg_escaping_slots: Vec<u32>,
    /// Deterministic sorted [`OpCode::StackSlot`] IDs with [`EscapeState::GlobalEscape`].
    pub global_escaping_slots: Vec<u32>,
}

impl EscapeReport {
    /// Returns the computed [`EscapeState`] for `slot_node`, if it is a `StackSlot`.
    #[must_use]
    pub fn state_of(&self, slot_node: u32) -> Option<EscapeState> {
        self.slot_states.get(&slot_node).copied()
    }

    /// Returns `true` if `slot_node` is a proven `NoEscape` stack allocation.
    #[must_use]
    pub fn is_non_escaping(&self, slot_node: u32) -> bool {
        self.state_of(slot_node) == Some(EscapeState::NoEscape)
    }
}

/// Performs sound intra-procedural escape analysis over `arena`.
#[must_use]
pub fn analyze_escapes(arena: &UpqFunctionArena) -> EscapeReport {
    let n = arena.nodes.len();
    if n == 0 {
        return EscapeReport::default();
    }

    let alias = SteensgaardAnalyzer::from_arena(arena);
    let mut stack_slot_set: BTreeSet<u32> = BTreeSet::new();
    let mut derived_from: Vec<Vec<u32>> = vec![Vec::new(); n];
    let (mut stores, mut loads, mut memcopies) = (Vec::new(), Vec::new(), Vec::new());
    let mut node_escape: Vec<EscapeState> = vec![EscapeState::NoEscape; n];
    let mut ops = Vec::new();

    for (idx, node) in arena.nodes.iter().enumerate() {
        let nid = idx as u32;
        let Some(op) = node.opcode() else { continue };
        match op {
            OpCode::StackSlot => {
                stack_slot_set.insert(nid);
            }
            OpCode::Param | OpCode::ClosureEnv => node_escape[idx] = EscapeState::GlobalEscape,
            OpCode::IndexAddr if is_valid_node_ref(node.a, n) => derived_from[idx].push(node.a),
            OpCode::FieldAddr
            | OpCode::BorrowShared
            | OpCode::BorrowMut
            | OpCode::BitCast
            | OpCode::Dup
            | OpCode::Phi
            | OpCode::TupleNew
            | OpCode::StructNew
            | OpCode::ArrayNew
            | OpCode::ClosureNew
            | OpCode::SliceNew
            | OpCode::EnumNew => {
                collect_valid_operands(arena, node, n, &mut ops);
                derived_from[idx].extend(ops.iter().copied());
            }
            OpCode::Select | OpCode::CtSelect => {
                derived_from[idx]
                    .extend([node.b, node.c].into_iter().filter(|&v| is_valid_node_ref(v, n)));
            }
            OpCode::Load | OpCode::VecLoad if is_valid_node_ref(node.a, n) => {
                loads.push((nid, node.a));
            }
            OpCode::Store | OpCode::VecStore
                if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) =>
            {
                stores.push((node.a, node.b));
            }
            OpCode::MemCopy if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) => {
                memcopies.push((node.a, node.b));
            }
            OpCode::Return
            | OpCode::TailCall
            | OpCode::Call
            | OpCode::CallIndirect
            | OpCode::EffPerform
            | OpCode::EffHandle => {
                let esc = if matches!(op, OpCode::Return | OpCode::TailCall) {
                    EscapeState::GlobalEscape
                } else {
                    EscapeState::ArgEscape
                };
                collect_valid_operands(arena, node, n, &mut ops);
                for &v in &ops {
                    join_escape(&mut node_escape, v as usize, esc);
                }
            }
            _ => {}
        }
    }

    let local_origins = compute_local_slot_origins(n, &stack_slot_set, &derived_from);
    for _ in 0..n.saturating_mul(2).saturating_add(4) {
        let mut changed = false;
        for (idx, srcs) in derived_from.iter().enumerate() {
            let cur = node_escape[idx];
            if cur != EscapeState::NoEscape {
                for &src in srcs {
                    changed |= join_escape(&mut node_escape, src as usize, cur);
                }
            }
        }
        for &(dst_ptr, val) in &stores {
            let esc = effective_dst_escape(dst_ptr, &local_origins, &node_escape);
            changed |= join_escape(&mut node_escape, val as usize, esc);
        }
        for &(load_node, src_ptr) in &loads {
            let esc = node_escape[load_node as usize];
            changed |= propagate_to_aliased_stores(&alias, &stores, src_ptr, esc, &mut node_escape);
        }
        for &(dst_ptr, src_ptr) in &memcopies {
            let esc = effective_dst_escape(dst_ptr, &local_origins, &node_escape);
            changed |= propagate_to_aliased_stores(&alias, &stores, src_ptr, esc, &mut node_escape);
        }
        if !changed {
            break;
        }
    }

    let mut report = EscapeReport::default();
    for slot in stack_slot_set {
        let state = node_escape[slot as usize];
        report.slot_states.insert(slot, state);
        match state {
            EscapeState::NoEscape => report.non_escaping_slots.push(slot),
            EscapeState::ArgEscape => report.arg_escaping_slots.push(slot),
            EscapeState::GlobalEscape => report.global_escaping_slots.push(slot),
        }
    }
    report
}

fn join_escape(states: &mut [EscapeState], idx: usize, state: EscapeState) -> bool {
    if state == EscapeState::NoEscape {
        return false;
    }
    let joined = states[idx].join(state);
    if joined != states[idx] {
        states[idx] = joined;
        true
    } else {
        false
    }
}

fn propagate_to_aliased_stores(
    alias: &SteensgaardAnalyzer,
    stores: &[(u32, u32)],
    src_ptr: u32,
    esc: EscapeState,
    node_escape: &mut [EscapeState],
) -> bool {
    if esc == EscapeState::NoEscape {
        return false;
    }
    let mut changed = false;
    for &(store_dst, store_val) in stores {
        if alias.query_alias(src_ptr, store_dst) != AliasResult::NoAlias {
            changed |= join_escape(node_escape, store_val as usize, esc);
        }
    }
    changed
}

fn compute_local_slot_origins(
    n: usize,
    stack_slot_set: &BTreeSet<u32>,
    derived_from: &[Vec<u32>],
) -> Vec<Option<BTreeSet<u32>>> {
    let mut origins: Vec<Option<BTreeSet<u32>>> = vec![None; n];
    for &slot in stack_slot_set {
        origins[slot as usize] = Some(BTreeSet::from([slot]));
    }
    for _ in 0..n.saturating_add(2) {
        let mut changed = false;
        for (idx, srcs) in derived_from.iter().enumerate() {
            if stack_slot_set.contains(&(idx as u32)) || srcs.is_empty() {
                continue;
            }
            let mut combined = BTreeSet::new();
            let mut all_local = true;
            for &src in srcs {
                if let Some(ref src_set) = origins[src as usize] {
                    combined.extend(src_set.iter().copied());
                } else {
                    all_local = false;
                    break;
                }
            }
            let next = (all_local && !combined.is_empty()).then_some(combined);
            if origins[idx] != next {
                origins[idx] = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    origins
}

fn effective_dst_escape(
    dst_ptr: u32,
    local_origins: &[Option<BTreeSet<u32>>],
    node_escape: &[EscapeState],
) -> EscapeState {
    let idx = dst_ptr as usize;
    let Some(ref slots) = local_origins[idx] else {
        return EscapeState::GlobalEscape;
    };
    slots
        .iter()
        .fold(node_escape[idx], |acc, &s| acc.join(node_escape[s as usize]))
}

// ============================================================================
// 3. Scalar Replacement of Aggregates (SROA)
// ============================================================================

/// Reason why a [`OpCode::StackSlot`] was rejected by SROA.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SroaRejectReason {
    /// Allocation escaped the function or into an opaque call.
    Escaped(EscapeState),
    /// Allocation was indexed dynamically via [`OpCode::IndexAddr`].
    DynamicIndexAddr,
    /// Allocation (or derived field address) was copied, cast, borrowed, stored, or merged.
    AddressTakenOrAliased,
    /// Allocation was accessed directly via `Load`/`Store` without [`OpCode::FieldAddr`].
    DirectAggregateAccess,
    /// Allocation participated in [`OpCode::MemCopy`].
    MemCopyUsed,
    /// Allocation had no promotable [`OpCode::FieldAddr`] loads or stores.
    NoFieldAccesses,
}

/// Record of a [`OpCode::StackSlot`] that could not be scalarized by SROA.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SroaRejection {
    pub slot_node: u32,
    pub reason: SroaRejectReason,
}

/// Independent scalar slot planned for one constant-offset field of a promoted aggregate.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SroaFieldSlot {
    pub field_offset: u32,
    pub scalar_slot_id: u32,
    pub field_type: TypeId,
    pub loads_promoted: usize,
    pub stores_promoted: usize,
}

/// SROA scalarization plan for a single non-escaping aggregate [`OpCode::StackSlot`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SroaReplacement {
    pub slot_node: u32,
    pub scalar_fields: Vec<SroaFieldSlot>,
    pub loads_promoted: usize,
    pub stores_promoted: usize,
}

/// Complete Scalar Replacement of Aggregates (SROA) plan for an [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct SroaPlan {
    pub replacements: Vec<SroaReplacement>,
    pub rejected_slots: Vec<SroaRejection>,
    pub total_loads_promoted: usize,
    pub total_stores_promoted: usize,
}

impl SroaPlan {
    /// Returns `true` if `slot_node` is scheduled for SROA scalarization.
    #[must_use]
    pub fn is_promotable(&self, slot_node: u32) -> bool {
        self.replacements.iter().any(|r| r.slot_node == slot_node)
    }

    /// Looks up the [`SroaReplacement`] for `slot_node`, if promotable.
    #[must_use]
    pub fn replacement_for(&self, slot_node: u32) -> Option<&SroaReplacement> {
        self.replacements.iter().find(|r| r.slot_node == slot_node)
    }
}

struct FieldAcc {
    field_type: TypeId,
    loads: usize,
    stores: usize,
}

impl FieldAcc {
    fn record_type(&mut self, arena: &UpqFunctionArena, typed_node: u32) {
        if self.field_type.is_none()
            && let Some(ty) = arena.node_type(NodeId(typed_node))
            && ty.is_some()
        {
            self.field_type = ty;
        }
    }
}

/// Computes a sound Scalar Replacement of Aggregates (SROA) plan over `arena`.
#[must_use]
pub fn plan_sroa(arena: &UpqFunctionArena) -> SroaPlan {
    let escapes = analyze_escapes(arena);
    let n = arena.nodes.len();
    let mut plan = SroaPlan::default();
    if n == 0 {
        return plan;
    }

    let mut uses: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut ops = Vec::new();
    for (user_idx, node) in arena.nodes.iter().enumerate() {
        collect_valid_operands(arena, node, n, &mut ops);
        for &opnd in &ops {
            uses[opnd as usize].push(user_idx as u32);
        }
    }

    let mut next_scalar_id: u32 = 0;
    for (&slot_node, &escape_state) in &escapes.slot_states {
        if escape_state != EscapeState::NoEscape {
            plan.rejected_slots.push(SroaRejection {
                slot_node,
                reason: SroaRejectReason::Escaped(escape_state),
            });
            continue;
        }
        match evaluate_slot_for_sroa(arena, slot_node, &uses, &mut next_scalar_id) {
            Ok(rep) => {
                plan.total_loads_promoted += rep.loads_promoted;
                plan.total_stores_promoted += rep.stores_promoted;
                plan.replacements.push(rep);
            }
            Err(reason) => plan.rejected_slots.push(SroaRejection { slot_node, reason }),
        }
    }
    plan
}

fn evaluate_slot_for_sroa(
    arena: &UpqFunctionArena,
    slot_node: u32,
    uses: &[Vec<u32>],
    next_scalar_id: &mut u32,
) -> Result<SroaReplacement, SroaRejectReason> {
    let slot_users = &uses[slot_node as usize];
    if slot_users.is_empty() {
        return Err(SroaRejectReason::NoFieldAccesses);
    }

    let mut field_accs: BTreeMap<u32, FieldAcc> = BTreeMap::new();
    let (mut total_loads, mut total_stores) = (0usize, 0usize);

    for &user_id in slot_users {
        let user = &arena.nodes[user_id as usize];
        match user.opcode() {
            Some(OpCode::FieldAddr) if user.a == slot_node => {
                let acc = field_accs.entry(user.b).or_insert(FieldAcc {
                    field_type: TypeId::NONE,
                    loads: 0,
                    stores: 0,
                });
                let (loads, stores) =
                    collect_field_addr_uses(arena, user_id, &uses[user_id as usize], acc)?;
                total_loads += loads;
                total_stores += stores;
            }
            Some(OpCode::IndexAddr) => return Err(SroaRejectReason::DynamicIndexAddr),
            Some(OpCode::MemCopy) => return Err(SroaRejectReason::MemCopyUsed),
            Some(OpCode::Load | OpCode::VecLoad) => return Err(SroaRejectReason::DirectAggregateAccess),
            Some(OpCode::Store | OpCode::VecStore) if user.a == slot_node && user.b != slot_node => {
                return Err(SroaRejectReason::DirectAggregateAccess);
            }
            _ => return Err(SroaRejectReason::AddressTakenOrAliased),
        }
    }

    if field_accs.is_empty() || (total_loads == 0 && total_stores == 0) {
        return Err(SroaRejectReason::NoFieldAccesses);
    }

    let scalar_fields = field_accs
        .into_iter()
        .map(|(field_offset, acc)| {
            let scalar_slot_id = *next_scalar_id;
            *next_scalar_id = next_scalar_id.saturating_add(1);
            SroaFieldSlot {
                field_offset,
                scalar_slot_id,
                field_type: acc.field_type,
                loads_promoted: acc.loads,
                stores_promoted: acc.stores,
            }
        })
        .collect();

    Ok(SroaReplacement {
        slot_node,
        scalar_fields,
        loads_promoted: total_loads,
        stores_promoted: total_stores,
    })
}

fn collect_field_addr_uses(
    arena: &UpqFunctionArena,
    field_addr_id: u32,
    field_users: &[u32],
    acc: &mut FieldAcc,
) -> Result<(usize, usize), SroaRejectReason> {
    let (mut loads, mut stores) = (0usize, 0usize);
    for &fuser_id in field_users {
        let fuser = &arena.nodes[fuser_id as usize];
        match fuser.opcode() {
            Some(OpCode::Load) if fuser.a == field_addr_id => {
                acc.loads += 1;
                loads += 1;
                acc.record_type(arena, fuser_id);
            }
            Some(OpCode::Store) if fuser.a == field_addr_id && fuser.b != field_addr_id => {
                acc.stores += 1;
                stores += 1;
                acc.record_type(arena, fuser.b);
            }
            Some(OpCode::IndexAddr) => return Err(SroaRejectReason::DynamicIndexAddr),
            Some(OpCode::MemCopy) => return Err(SroaRejectReason::MemCopyUsed),
            _ => return Err(SroaRejectReason::AddressTakenOrAliased),
        }
    }
    Ok((loads, stores))
}

#[inline]
const fn is_valid_node_ref(raw: u32, node_count: usize) -> bool {
    raw != NodeId::NONE.raw() && (raw as usize) < node_count
}

fn collect_valid_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    node_count: usize,
    ops: &mut Vec<u32>,
) {
    node_operand_ids(arena, node, ops);
    ops.retain(|&v| (v as usize) < node_count);
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{TY_BOOL, TY_I64, TY_U64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeFlags, NodeMeta, OperandEnc, UnwindTier, ZoneTag};

    struct TestIr(UpqFunctionArena);

    impl TestIr {
        fn new(fn_id: u32, params: u16) -> Self { Self(UpqFunctionArena::new(u64::from(fn_id), u64::from(params))) }
        fn meta(enc: OperandEnc) -> NodeMeta {
            NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, enc)
        }
        fn op(&mut self, op: OpCode, a: u32, b: u32, c: u32, ty: TypeId) -> u32 {
            let flags = if op.is_pure() { NodeFlags::EMPTY.with(NodeFlags::IS_PURE) } else { NodeFlags::EMPTY };
            self.0.push_node(UpqNode::new(op, Self::meta(OperandEnc::Inline3), flags, a, b, c), ty, DebugSpan::DUMMY).raw()
        }
        fn param(&mut self, idx: u32, ty: TypeId) -> u32 { self.op(OpCode::Param, idx, 0, 0, ty) }
        fn slot(&mut self, size: u32, ty: TypeId) -> u32 { self.op(OpCode::StackSlot, size, 8, 0, ty) }
        fn field(&mut self, base: u32, offset: u32, ty: TypeId) -> u32 { self.op(OpCode::FieldAddr, base, offset, 0, ty) }
        fn load(&mut self, ptr: u32, ty: TypeId) -> u32 { self.op(OpCode::Load, ptr, 0, 0, ty) }
        fn store(&mut self, ptr: u32, val: u32) -> u32 { self.op(OpCode::Store, ptr, val, 0, TY_UNIT) }
        fn const_int(&mut self, val: i64, ty: TypeId) -> u32 {
            let node = UpqNode::with_imm64(
                OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind,
                MultGrade::Unrestricted, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), val as u64, 0,
            );
            self.0.push_node(node, ty, DebugSpan::DUMMY).raw()
        }
        fn call_ext(&mut self, callee: u32, args: &[u32]) -> u32 {
            let (off, len) = self.0.push_ext_operands(args);
            let node = UpqNode::new(OpCode::Call, Self::meta(OperandEnc::ExtSlice), NodeFlags::EMPTY, callee, off, len);
            self.0.push_node(node, TY_UNIT, DebugSpan::DUMMY).raw()
        }
    }

    #[test]
    fn steensgaard_no_alias_must_alias_and_may_alias() {
        let mut aa = SteensgaardAnalyzer::new();
        aa.add_constraint(PointsToConstraint::AddrOf { dst: 1, target: 100 });
        aa.add_constraint(PointsToConstraint::AddrOf { dst: 2, target: 200 });
        aa.add_constraint(PointsToConstraint::Copy { dst: 3, src: 1 });
        assert_eq!(aa.query_alias(1, 2), AliasResult::NoAlias);
        assert_eq!(aa.query_alias(3, 2), AliasResult::NoAlias);
        assert_eq!(aa.query_alias(1, 3), AliasResult::MustAlias);
        assert_eq!(aa.query_alias(1, 1), AliasResult::MustAlias);
        assert_eq!(aa.query_alias(1, 999), AliasResult::MayAlias);
        aa.add_addr_of(2, 100);
        assert_eq!(aa.query_alias(1, 2), AliasResult::MayAlias);
        assert_eq!(aa.query_alias(2, 3), AliasResult::MayAlias);
    }

    #[test]
    fn steensgaard_load_store_and_order_independence() {
        let mut aa = SteensgaardAnalyzer::new();
        aa.add_copy(11, 10);
        aa.add_addr_of(10, 500);
        aa.add_addr_of(12, 600);
        aa.add_addr_of(20, 700);
        aa.add_store(20, 11);
        aa.add_load(13, 20);
        assert_eq!(aa.query_alias(10, 11), AliasResult::MustAlias);
        assert_eq!(aa.query_alias(13, 10), AliasResult::MustAlias);
        assert_eq!(aa.query_alias(13, 12), AliasResult::NoAlias);
        aa.mark_unknown(30);
        assert_eq!(aa.query_alias(13, 30), AliasResult::MayAlias);
    }

    #[test]
    fn steensgaard_from_arena_disjoint_slots_and_param() {
        let mut ir = TestIr::new(1, 1);
        let (param, slot_a, slot_b) = (ir.param(0, TY_I64), ir.slot(24, TY_I64), ir.slot(24, TY_I64));
        let (field_a0, field_a1) = (ir.field(slot_a, 0, TY_I64), ir.field(slot_a, 1, TY_I64));
        let aa = SteensgaardAnalyzer::from_arena(&ir.0);
        assert_eq!(aa.query_alias(slot_a, slot_b), AliasResult::NoAlias);
        assert_eq!(aa.query_alias(field_a0, slot_b), AliasResult::NoAlias);
        assert_eq!(aa.query_alias(field_a0, field_a1), AliasResult::MayAlias);
        assert_eq!(aa.query_alias(slot_a, param), AliasResult::MayAlias);
    }

    #[test]
    fn escape_analysis_propagates_through_call_return_and_stores() {
        let mut ir = TestIr::new(2, 1);
        let (ext_param, c42) = (ir.param(0, TY_I64), ir.const_int(42, TY_I64));
        let slot_local = ir.slot(16, TY_I64);
        let f_local = ir.field(slot_local, 0, TY_I64);
        ir.store(f_local, c42);
        ir.load(f_local, TY_I64);
        let slot_call = ir.slot(16, TY_I64);
        let f_call = ir.field(slot_call, 0, TY_I64);
        ir.call_ext(99, &[f_call]);
        let slot_transitive = ir.slot(8, TY_I64);
        ir.store(slot_call, slot_transitive);
        let slot_ext_store = ir.slot(8, TY_I64);
        ir.store(ext_param, slot_ext_store);
        let slot_ret = ir.slot(8, TY_I64);
        ir.op(OpCode::Return, slot_ret, 0, 0, TY_UNIT);

        let report = analyze_escapes(&ir.0);
        assert!(report.is_non_escaping(slot_local));
        assert_eq!(report.non_escaping_slots, vec![slot_local]);
        for (slot, expected) in [
            (slot_local, EscapeState::NoEscape),
            (slot_call, EscapeState::ArgEscape),
            (slot_transitive, EscapeState::ArgEscape),
            (slot_ext_store, EscapeState::GlobalEscape),
            (slot_ret, EscapeState::GlobalEscape),
        ] {
            assert_eq!(report.state_of(slot), Some(expected));
        }
    }

    #[test]
    fn sroa_scalarizes_non_escaping_three_field_record() {
        let mut ir = TestIr::new(3, 1);
        let record = ir.slot(24, TY_I64);
        let (v0, v1_a, v1_b) = (ir.const_int(10, TY_I64), ir.const_int(20, TY_U64), ir.const_int(30, TY_U64));
        let v2 = ir.op(OpCode::ConstBool, 1, 0, 0, TY_BOOL);
        let f0 = ir.field(record, 0, TY_I64);
        ir.store(f0, v0);
        let (l0_a, l0_b) = (ir.load(f0, TY_I64), ir.load(f0, TY_I64));
        let f1 = ir.field(record, 1, TY_U64);
        ir.store(f1, v1_a);
        ir.store(f1, v1_b);
        ir.load(f1, TY_U64);
        let f2 = ir.field(record, 2, TY_BOOL);
        ir.store(f2, v2);
        ir.load(f2, TY_BOOL);
        let sum = ir.op(OpCode::IAdd, l0_a, l0_b, 0, TY_I64);
        ir.op(OpCode::Return, sum, 0, 0, TY_UNIT);

        let plan = plan_sroa(&ir.0);
        assert!(plan.rejected_slots.is_empty());
        assert_eq!(plan.replacements.len(), 1);
        assert!(plan.is_promotable(record));
        assert_eq!(plan.total_loads_promoted, 4);
        assert_eq!(plan.total_stores_promoted, 4);
        let rep = plan.replacement_for(record).expect("3-field record must be scalarized");
        assert_eq!(rep.slot_node, record);
        assert_eq!(rep.loads_promoted, 4);
        assert_eq!(rep.stores_promoted, 4);
        assert_eq!(rep.scalar_fields.len(), 3);
        for (field, (offset, ty, loads, stores)) in rep
            .scalar_fields
            .iter()
            .zip([(0, TY_I64, 2, 1), (1, TY_U64, 1, 2), (2, TY_BOOL, 1, 1)])
        {
            assert_eq!(field.field_offset, offset);
            assert_eq!(field.field_type, ty);
            assert_eq!(field.loads_promoted, loads);
            assert_eq!(field.stores_promoted, stores);
        }
    }

    #[test]
    fn sroa_rejects_dynamic_index_escape_memcopy_and_address_taken() {
        let mut ir = TestIr::new(4, 1);
        let (idx_param, c1, len) = (ir.param(0, TY_I64), ir.const_int(1, TY_I64), ir.const_int(16, TY_I64));
        let slot_dyn = ir.slot(32, TY_I64);
        let elem_ptr = ir.op(OpCode::IndexAddr, slot_dyn, idx_param, 0, TY_I64);
        ir.store(elem_ptr, c1);
        let slot_esc = ir.slot(16, TY_I64);
        ir.call_ext(5, &[slot_esc]);
        let (slot_mc_dst, slot_mc_src) = (ir.slot(16, TY_I64), ir.slot(16, TY_I64));
        ir.op(OpCode::MemCopy, slot_mc_dst, slot_mc_src, len, TY_UNIT);
        let slot_direct = ir.slot(8, TY_I64);
        ir.load(slot_direct, TY_I64);
        let (slot_addr, slot_holder) = (ir.slot(16, TY_I64), ir.slot(8, TY_I64));
        let f_addr = ir.field(slot_addr, 0, TY_I64);
        ir.store(slot_holder, f_addr);

        let plan = plan_sroa(&ir.0);
        assert!(plan.replacements.is_empty());
        let reasons: BTreeMap<u32, SroaRejectReason> =
            plan.rejected_slots.iter().map(|r| (r.slot_node, r.reason)).collect();
        for (slot, expected) in [
            (slot_dyn, SroaRejectReason::DynamicIndexAddr),
            (slot_esc, SroaRejectReason::Escaped(EscapeState::ArgEscape)),
            (slot_mc_dst, SroaRejectReason::MemCopyUsed),
            (slot_mc_src, SroaRejectReason::MemCopyUsed),
            (slot_direct, SroaRejectReason::DirectAggregateAccess),
            (slot_addr, SroaRejectReason::AddressTakenOrAliased),
            (slot_holder, SroaRejectReason::DirectAggregateAccess),
        ] {
            assert_eq!(reasons.get(&slot), Some(&expected));
        }
    }
}
