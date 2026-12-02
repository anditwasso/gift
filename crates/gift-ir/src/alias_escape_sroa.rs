// SPDX-License-Identifier: MPL-2.0
//! Steensgaard almost-linear points-to alias analysis, intra-procedural escape
//! analysis, and Scalar Replacement of Aggregates (SROA) over [`UpqFunctionArena`].

use std::collections::{BTreeMap, BTreeSet};

use crate::unified_kernel::{UnionFind, node_operand_ids};
use crate::upq::{NodeId, OpCode, TypeId, UpqFunctionArena, UpqNode};

/// Result of a sound points-to alias query between two pointer identifiers.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum AliasResult {
    NoAlias,
    MayAlias,
    MustAlias,
}

/// Elementary Steensgaard points-to constraint over `u32` pointer/location IDs.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum PointsToConstraint {
    AddrOf { dst: u32, target: u32 },
    Copy { dst: u32, src: u32 },
    Load { dst: u32, src: u32 },
    Store { dst: u32, src: u32 },
}

#[derive(Debug, Clone, Eq, PartialEq, Default)]
struct EClass {
    points_to: Option<u32>,
    is_unknown: bool,
    alloc_origin: Option<u32>,
    multi_alloc: bool,
}

/// Almost-linear $O(N \alpha(N))$ Steensgaard points-to alias analyzer backed by [`UnionFind`].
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
        use OpCode as O;
        let (mut aa, n, mut ops) = (Self::new(), arena.nodes.len(), Vec::new());
        for (idx, node) in arena.nodes.iter().enumerate() {
            let nid = idx as u32;
            let Some(op) = node.opcode() else { continue };
            match op {
                O::StackSlot | O::Alloc | O::ReuseConstruct => aa.add_addr_of(nid, nid),
                O::FieldAddr
                | O::IndexAddr
                | O::BorrowShared
                | O::BorrowMut
                | O::BitCast
                | O::Dup
                | O::Load
                | O::VecLoad => {
                    if !is_valid_node_ref(node.a, n) {
                        aa.mark_unknown(nid);
                    } else if matches!(op, O::Load | O::VecLoad) {
                        aa.add_load(nid, node.a);
                    } else {
                        aa.add_copy(nid, node.a);
                        if matches!(op, O::FieldAddr | O::IndexAddr) {
                            aa.subobject_vars.insert(nid);
                        }
                    }
                }
                O::Store | O::VecStore | O::MemCopy
                    if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) =>
                {
                    if op == O::MemCopy {
                        aa.add_memcopy(node.a, node.b);
                    } else {
                        aa.add_store(node.a, node.b);
                    }
                }
                O::Phi | O::Select | O::CtSelect => {
                    collect_merge_operands(arena, node, op, n, &mut ops);
                    if ops.is_empty() {
                        aa.mark_unknown(nid);
                    } else {
                        for &v in &ops {
                            aa.add_copy(nid, v);
                        }
                    }
                }
                O::Param | O::ClosureEnv => aa.mark_unknown(nid),
                O::Call | O::TailCall | O::CallIndirect | O::EffPerform | O::EffHandle => {
                    aa.mark_unknown(nid);
                    node_operand_ids(arena, node, &mut ops);
                    let skip = usize::from(op == O::CallIndirect && node.a != NodeId::NONE.raw());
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

    /// Adds an address-of constraint `dst = &target`.
    pub fn add_addr_of(&mut self, dst: u32, target: u32) {
        let (dst_cls, loc_cls) = (
            self.ensure_class(dst, false),
            self.ensure_class(target, true),
        );
        self.link_points_to(dst_cls, loc_cls);
    }

    /// Adds a pointer copy constraint `dst = src`.
    pub fn add_copy(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_class(dst, false), self.ensure_class(src, false));
        let src_pt = self.ensure_points_to(src_cls);
        self.link_points_to(dst_cls, src_pt);
        self.propagate_unknown(src_cls, dst_cls);
    }

    /// Adds a pointer load constraint `dst = *src`.
    pub fn add_load(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_class(dst, false), self.ensure_class(src, false));
        let src_pt = self.ensure_points_to(src_cls);
        let loaded_pt = self.ensure_points_to(src_pt);
        self.link_points_to(dst_cls, loaded_pt);
        self.propagate_unknown(src_cls, dst_cls);
    }

    /// Adds a pointer store constraint `*dst = src`.
    pub fn add_store(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_class(dst, false), self.ensure_class(src, false));
        let (dst_pt, src_pt) = (
            self.ensure_points_to(dst_cls),
            self.ensure_points_to(src_cls),
        );
        self.link_points_to(dst_pt, src_pt);
        self.propagate_unknown(dst_cls, src_pt);
    }

    /// Adds a memory-copy constraint unifying pointees of `dst` and `src`.
    pub fn add_memcopy(&mut self, dst: u32, src: u32) {
        let (dst_cls, src_cls) = (self.ensure_class(dst, false), self.ensure_class(src, false));
        let (dst_pt, src_pt) = (
            self.ensure_points_to(dst_cls),
            self.ensure_points_to(src_cls),
        );
        let (src_inner, dst_inner) = (self.ensure_points_to(src_pt), self.ensure_points_to(dst_pt));
        let _ = self.unify(dst_inner, src_inner);
    }

    /// Marks variable `var` as pointing to unknown/external memory (fail-closed).
    pub fn mark_unknown(&mut self, var: u32) {
        let cls = self.ensure_class(var, false);
        let rep = self.uf.find(cls) as usize;
        self.classes[rep].is_unknown = true;
        self.mark_pointee_unknown_at(rep);
    }

    /// Queries whether pointer `a` and pointer `b` alias (sound fail-closed).
    #[must_use]
    pub fn query_alias(&self, a: u32, b: u32) -> AliasResult {
        let (Some(&ca), Some(&cb)) = (self.var_to_class.get(&a), self.var_to_class.get(&b)) else {
            return AliasResult::MayAlias;
        };
        let (ra, rb) = (
            self.uf.find_const(ca) as usize,
            self.uf.find_const(cb) as usize,
        );
        if self.classes[ra].is_unknown || self.classes[rb].is_unknown {
            return AliasResult::MayAlias;
        }
        if a == b {
            return AliasResult::MustAlias;
        }
        let (Some(pa), Some(pb)) = (self.classes[ra].points_to, self.classes[rb].points_to) else {
            return AliasResult::MayAlias;
        };
        let (pa, pb) = (
            self.uf.find_const(pa) as usize,
            self.uf.find_const(pb) as usize,
        );
        if self.classes[pa].is_unknown || self.classes[pb].is_unknown {
            return AliasResult::MayAlias;
        }
        if pa != pb {
            return AliasResult::NoAlias;
        }
        if self.classes[pa].alloc_origin.is_some()
            && !self.classes[pa].multi_alloc
            && !self.subobject_vars.contains(&a)
            && !self.subobject_vars.contains(&b)
        {
            AliasResult::MustAlias
        } else {
            AliasResult::MayAlias
        }
    }

    /// Returns the total number of equivalence classes allocated.
    #[must_use]
    pub fn class_count(&self) -> usize {
        self.classes.len()
    }
    /// Returns the canonical equivalence-class index for `var`, if present.
    #[must_use]
    pub fn representative(&self, var: u32) -> Option<usize> {
        self.var_to_class
            .get(&var)
            .map(|&c| self.uf.find_const(c) as usize)
    }
    /// Path-compresses all entries in the underlying [`UnionFind`] forest.
    pub fn compress_all(&mut self) {
        for i in 0..self.uf.len() {
            let _ = self.uf.find(i as u32);
        }
    }

    fn ensure_class(&mut self, key: u32, is_loc: bool) -> u32 {
        let map = if is_loc {
            &mut self.loc_to_class
        } else {
            &mut self.var_to_class
        };
        *map.entry(key).or_insert_with(|| {
            let id = self.uf.push();
            self.classes.push(EClass {
                alloc_origin: is_loc.then_some(key),
                ..EClass::default()
            });
            id
        })
    }

    fn ensure_points_to(&mut self, cls: u32) -> u32 {
        let rep = self.uf.find(cls);
        if let Some(pt) = self.classes[rep as usize].points_to {
            return self.uf.find(pt);
        }
        let fresh = self.uf.push();
        self.classes.push(EClass::default());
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
        let merged_origin = if merged_multi {
            None
        } else {
            ca.alloc_origin.or(cb.alloc_origin)
        };

        let root = self.uf.union(ra, rb);
        self.classes[root as usize] = EClass {
            points_to: pt_a.or(pt_b),
            is_unknown: merged_unknown,
            alloc_origin: merged_origin,
            multi_alloc: merged_multi,
        };
        if let (Some(ta), Some(tb)) = (pt_a, pt_b) {
            let merged_target = self.unify(ta, tb);
            let cur_root = self.uf.find(root);
            self.classes[cur_root as usize].points_to = Some(merged_target);
            return cur_root;
        }
        root
    }
}

/// Monotonic 3-point escape lattice (`NoEscape < ArgEscape < GlobalEscape`).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum EscapeState {
    NoEscape,
    ArgEscape,
    GlobalEscape,
}

impl EscapeState {
    /// Returns the lattice join (least upper bound) of `self` and `other`.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        if (self as u8) >= (other as u8) {
            self
        } else {
            other
        }
    }
}

/// Complete intra-procedural escape report for an [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct EscapeReport {
    pub slot_states: BTreeMap<u32, EscapeState>,
    pub non_escaping_slots: Vec<u32>,
    pub arg_escaping_slots: Vec<u32>,
    pub global_escaping_slots: Vec<u32>,
}

impl EscapeReport {
    /// Returns the computed [`EscapeState`] for `slot_node`, if tracked.
    #[must_use]
    pub fn state_of(&self, slot_node: u32) -> Option<EscapeState> {
        self.slot_states.get(&slot_node).copied()
    }
    /// Returns `true` if `slot_node` is proven [`EscapeState::NoEscape`].
    #[must_use]
    pub fn is_non_escaping(&self, slot_node: u32) -> bool {
        self.state_of(slot_node) == Some(EscapeState::NoEscape)
    }
}

/// Performs sound intra-procedural escape analysis over `arena`.
#[must_use]
pub fn analyze_escapes(arena: &UpqFunctionArena) -> EscapeReport {
    use OpCode as O;
    let n = arena.nodes.len();
    if n == 0 {
        return EscapeReport::default();
    }

    let alias = SteensgaardAnalyzer::from_arena(arena);
    let (mut stack_slot_set, mut derived_from) = (BTreeSet::new(), vec![Vec::new(); n]);
    let (mut stores, mut loads, mut memcopies) = (Vec::new(), Vec::new(), Vec::new());
    let (mut node_escape, mut ops) = (vec![EscapeState::NoEscape; n], Vec::new());

    for (idx, node) in arena.nodes.iter().enumerate() {
        let nid = idx as u32;
        let Some(op) = node.opcode() else { continue };
        match op {
            O::StackSlot => {
                stack_slot_set.insert(nid);
            }
            O::Param | O::ClosureEnv => node_escape[idx] = EscapeState::GlobalEscape,
            O::IndexAddr if is_valid_node_ref(node.a, n) => derived_from[idx].push(node.a),
            O::FieldAddr
            | O::BorrowShared
            | O::BorrowMut
            | O::BitCast
            | O::Dup
            | O::Phi
            | O::TupleNew
            | O::StructNew
            | O::ArrayNew
            | O::ClosureNew
            | O::SliceNew
            | O::EnumNew => {
                collect_valid_operands(arena, node, n, &mut ops);
                derived_from[idx].extend(ops.iter().copied());
            }
            O::Select | O::CtSelect => {
                collect_merge_operands(arena, node, op, n, &mut ops);
                derived_from[idx].extend(ops.iter().copied());
            }
            O::Load | O::VecLoad if is_valid_node_ref(node.a, n) => loads.push((nid, node.a)),
            O::Store | O::VecStore
                if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) =>
            {
                stores.push((node.a, node.b))
            }
            O::MemCopy if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) => {
                memcopies.push((node.a, node.b))
            }
            O::Return | O::TailCall | O::Call | O::CallIndirect | O::EffPerform | O::EffHandle => {
                let esc = if matches!(op, O::Return | O::TailCall) {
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
            changed |= propagate_to_aliased_stores(
                &alias,
                &stores,
                src_ptr,
                node_escape[load_node as usize],
                &mut node_escape,
            );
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
            let all_local = srcs.iter().all(|&s| {
                origins[s as usize].as_ref().is_some_and(|set| {
                    combined.extend(set.iter().copied());
                    true
                })
            });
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
    slots.iter().fold(node_escape[idx], |acc, &s| {
        acc.join(node_escape[s as usize])
    })
}

/// Reason why a [`OpCode::StackSlot`] was rejected by SROA.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SroaRejectReason {
    Escaped(EscapeState),
    DynamicIndexAddr,
    AddressTakenOrAliased,
    DirectAggregateAccess,
    MemCopyUsed,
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
    /// Returns `true` if `slot_node` is scheduled for scalar replacement.
    #[must_use]
    pub fn is_promotable(&self, slot_node: u32) -> bool {
        self.replacements.iter().any(|r| r.slot_node == slot_node)
    }
    /// Returns the [`SroaReplacement`] plan for `slot_node`, if promotable.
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
    let (n, mut plan) = (arena.nodes.len(), SroaPlan::default());
    if n == 0 {
        return plan;
    }

    let (mut uses, mut ops) = (vec![Vec::new(); n], Vec::new());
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
            Err(reason) => plan
                .rejected_slots
                .push(SroaRejection { slot_node, reason }),
        }
    }
    plan
}

const fn common_sroa_reject(op: Option<OpCode>) -> SroaRejectReason {
    match op {
        Some(OpCode::IndexAddr) => SroaRejectReason::DynamicIndexAddr,
        Some(OpCode::MemCopy) => SroaRejectReason::MemCopyUsed,
        _ => SroaRejectReason::AddressTakenOrAliased,
    }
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

    let (mut field_accs, mut total_loads, mut total_stores) = (BTreeMap::new(), 0usize, 0usize);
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
            Some(OpCode::Load | OpCode::VecLoad) => {
                return Err(SroaRejectReason::DirectAggregateAccess);
            }
            Some(OpCode::Store | OpCode::VecStore)
                if user.a == slot_node && user.b != slot_node =>
            {
                return Err(SroaRejectReason::DirectAggregateAccess);
            }
            op => return Err(common_sroa_reject(op)),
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
            op => return Err(common_sroa_reject(op)),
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

fn collect_merge_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    op: OpCode,
    node_count: usize,
    ops: &mut Vec<u32>,
) {
    if op == OpCode::Phi {
        collect_valid_operands(arena, node, node_count, ops);
    } else {
        ops.clear();
        ops.extend(
            [node.b, node.c]
                .into_iter()
                .filter(|&v| is_valid_node_ref(v, node_count)),
        );
    }
}

#[cfg(test)]
#[path = "alias_escape_sroa_p1_tests.rs"]
mod tests_p1;

#[cfg(test)]
#[path = "alias_escape_sroa_p2_tests.rs"]
mod tests_p2;
