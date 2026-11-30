//! Steensgaard almost-linear points-to alias analysis, intra-procedural escape
//! analysis, and Scalar Replacement of Aggregates (SROA) over
//! [`UpqFunctionArena`].
//!
//! Provides three tightly integrated, strictly deterministic memory-analysis
//! passes:
//! 1. **Steensgaard Union-Find Points-To Engine** ([`SteensgaardAnalyzer`]):
//!    almost-linear $O(N \alpha(N))$ path-compressed union-by-rank equivalence
//!    classes over `AddrOf`, `Copy`, `Load`, and `Store` constraints with sound
//!    fail-closed [`AliasResult`] queries (`NoAlias`, `MayAlias`, `MustAlias`).
//! 2. **Intra-Procedural Escape Analysis** ([`analyze_escapes`]): tracks
//!    [`OpCode::StackSlot`] allocations and propagates [`EscapeState`]
//!    (`NoEscape < ArgEscape < GlobalEscape`) to a monotonic fixed point across
//!    `Store`, `Load`, `Call`, `TailCall`, `CallIndirect`, `Return`,
//!    `FieldAddr`, `IndexAddr`, and `MemCopy`.
//! 3. **Scalar Replacement of Aggregates (SROA)** ([`plan_sroa`]): identifies
//!    every `NoEscape` [`OpCode::StackSlot`] whose accesses are strictly
//!    constant-offset [`OpCode::FieldAddr`] loads and stores (zero dynamic
//!    [`OpCode::IndexAddr`], zero `MemCopy`, zero address-taken escapes) and
//!    produces an independent per-field scalarization plan ([`SroaPlan`]).
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly deterministic
//! (`BTreeMap`/`BTreeSet`/`Vec` only, zero randomized hash tables).

use std::collections::{BTreeMap, BTreeSet};

use crate::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode};

// ============================================================================
// 1. Steensgaard Almost-Linear Union-Find Points-To Engine
// ============================================================================

/// Result of a sound points-to alias query between two pointer identifiers.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum AliasResult {
    /// Provably disjoint memory locations.
    NoAlias,
    /// Conservative sound fallback when locations may overlap or either pointer
    /// is unknown / merged across multiple allocations.
    MayAlias,
    /// Provably identical single concrete memory location.
    MustAlias,
}

/// Elementary Steensgaard points-to constraint over `u32` pointer/location IDs.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum PointsToConstraint {
    /// `dst = &target` (address-of a concrete allocation or location).
    AddrOf {
        /// Pointer variable receiving the address.
        dst: u32,
        /// Target allocation/location identifier.
        target: u32,
    },
    /// `dst = src` (pointer copy / alias).
    Copy {
        /// Destination pointer variable.
        dst: u32,
        /// Source pointer variable.
        src: u32,
    },
    /// `dst = *src` (pointer dereference load).
    Load {
        /// Destination pointer variable receiving the loaded value.
        dst: u32,
        /// Source pointer whose pointee is loaded.
        src: u32,
    },
    /// `*dst = src` (pointer dereference store).
    Store {
        /// Destination pointer whose pointee is written.
        dst: u32,
        /// Source pointer value stored into `*dst`.
        src: u32,
    },
}

/// Internal equivalence-class record in the Steensgaard union-find forest.
#[derive(Debug, Clone, Eq, PartialEq)]
struct EClass {
    /// Parent class index (`parent == self_idx` for roots).
    parent: usize,
    /// Union-by-rank upper bound on subtree height.
    rank: u32,
    /// Equivalence class pointed to by members of this class (`None` = bottom).
    points_to: Option<usize>,
    /// True if this class is tainted by unknown/external memory (fail-closed).
    is_unknown: bool,
    /// Unique concrete allocation origin if this class represents exactly one
    /// concrete allocation site.
    alloc_origin: Option<u32>,
    /// True if two or more distinct concrete allocations were merged into this class.
    multi_alloc: bool,
}

/// Almost-linear $O(N \alpha(N))$ Steensgaard points-to alias analyzer using
/// path-compressed union-by-rank equivalence classes.
#[derive(Debug, Clone, Default)]
pub struct SteensgaardAnalyzer {
    /// Union-find equivalence classes.
    classes: Vec<EClass>,
    /// Deterministic map from program variable / SSA node ID to its class index.
    var_to_class: BTreeMap<u32, usize>,
    /// Deterministic map from concrete allocation location ID to its class index.
    loc_to_class: BTreeMap<u32, usize>,
    /// Nodes representing derived sub-object pointers (`FieldAddr` / `IndexAddr`),
    /// which may alias their aggregate base without being `MustAlias` with sibling fields.
    subobject_vars: BTreeSet<u32>,
}

impl SteensgaardAnalyzer {
    /// Creates an empty [`SteensgaardAnalyzer`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a [`SteensgaardAnalyzer`] by extracting all pointer/memory
    /// constraints from `arena`.
    #[must_use]
    pub fn from_arena(arena: &UpqFunctionArena) -> Self {
        let mut analyzer = Self::new();
        let node_count = arena.nodes.len();

        for (idx, node) in arena.nodes.iter().enumerate() {
            let nid = idx as u32;
            let Some(op) = node.opcode() else {
                continue;
            };
            let enc = node.meta_decoded().operand_enc();

            match op {
                OpCode::StackSlot | OpCode::Alloc | OpCode::ReuseConstruct => {
                    analyzer.add_addr_of(nid, nid);
                }
                OpCode::FieldAddr | OpCode::IndexAddr => {
                    if is_valid_node_ref(node.a, node_count) {
                        analyzer.add_copy(nid, node.a);
                        analyzer.subobject_vars.insert(nid);
                    } else {
                        analyzer.mark_unknown(nid);
                    }
                }
                OpCode::BorrowShared | OpCode::BorrowMut | OpCode::BitCast | OpCode::Dup => {
                    if is_valid_node_ref(node.a, node_count) {
                        analyzer.add_copy(nid, node.a);
                    } else {
                        analyzer.mark_unknown(nid);
                    }
                }
                OpCode::Load | OpCode::VecLoad => {
                    if is_valid_node_ref(node.a, node_count) {
                        analyzer.add_load(nid, node.a);
                    } else {
                        analyzer.mark_unknown(nid);
                    }
                }
                OpCode::Store | OpCode::VecStore => {
                    if is_valid_node_ref(node.a, node_count)
                        && is_valid_node_ref(node.b, node_count)
                    {
                        analyzer.add_store(node.a, node.b);
                    }
                }
                OpCode::MemCopy => {
                    if is_valid_node_ref(node.a, node_count)
                        && is_valid_node_ref(node.b, node_count)
                    {
                        analyzer.add_memcopy(node.a, node.b);
                    }
                }
                OpCode::Phi => {
                    let mut linked = false;
                    visit_phi_values(arena, node, node_count, |val| {
                        analyzer.add_copy(nid, val);
                        linked = true;
                    });
                    if !linked {
                        analyzer.mark_unknown(nid);
                    }
                }
                OpCode::Select | OpCode::CtSelect => {
                    let mut linked = false;
                    if is_valid_node_ref(node.b, node_count) {
                        analyzer.add_copy(nid, node.b);
                        linked = true;
                    }
                    if is_valid_node_ref(node.c, node_count) {
                        analyzer.add_copy(nid, node.c);
                        linked = true;
                    }
                    if !linked {
                        analyzer.mark_unknown(nid);
                    }
                }
                OpCode::Param | OpCode::ClosureEnv => {
                    analyzer.mark_unknown(nid);
                }
                OpCode::Call
                | OpCode::TailCall
                | OpCode::CallIndirect
                | OpCode::EffPerform
                | OpCode::EffHandle => {
                    analyzer.mark_unknown(nid);
                    // Sound fail-closed: pointers passed into opaque calls may be
                    // aliased with external memory by the callee.
                    visit_call_args(arena, node, enc, node_count, |arg| {
                        analyzer.mark_pointee_unknown_if_present(arg);
                    });
                }
                _ => {}
            }
        }

        analyzer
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
        let dst_cls = self.ensure_var(dst);
        let loc_cls = self.ensure_loc(target);
        let dst_rep = self.find_mut(dst_cls);
        let loc_rep = self.find_mut(loc_cls);
        if let Some(existing_pt) = self.classes[dst_rep].points_to {
            let merged = self.unify(existing_pt, loc_rep);
            let cur_dst = self.find_mut(dst_rep);
            self.classes[cur_dst].points_to = Some(merged);
        } else {
            self.classes[dst_rep].points_to = Some(loc_rep);
        }
    }

    /// Records `dst = src` (`Copy` constraint).
    pub fn add_copy(&mut self, dst: u32, src: u32) {
        let dst_cls = self.ensure_var(dst);
        let src_cls = self.ensure_var(src);
        let src_pt = self.ensure_points_to(src_cls);
        let dst_rep = self.find_mut(dst_cls);
        if let Some(dst_pt) = self.classes[dst_rep].points_to {
            let merged = self.unify(dst_pt, src_pt);
            let cur_dst = self.find_mut(dst_rep);
            self.classes[cur_dst].points_to = Some(merged);
        } else {
            self.classes[dst_rep].points_to = Some(src_pt);
        }
        // Propagate unknown taint from src to dst.
        let src_rep = self.find_mut(src_cls);
        let dst_rep_after = self.find_mut(dst_cls);
        if self.classes[src_rep].is_unknown {
            self.classes[dst_rep_after].is_unknown = true;
        }
    }

    /// Records `dst = *src` (`Load` constraint).
    pub fn add_load(&mut self, dst: u32, src: u32) {
        let dst_cls = self.ensure_var(dst);
        let src_cls = self.ensure_var(src);
        let src_pt = self.ensure_points_to(src_cls);
        let loaded_pt = self.ensure_points_to(src_pt);
        let dst_rep = self.find_mut(dst_cls);
        if let Some(dst_pt) = self.classes[dst_rep].points_to {
            let merged = self.unify(dst_pt, loaded_pt);
            let cur_dst = self.find_mut(dst_rep);
            self.classes[cur_dst].points_to = Some(merged);
        } else {
            self.classes[dst_rep].points_to = Some(loaded_pt);
        }
        let src_rep = self.find_mut(src_cls);
        if self.classes[src_rep].is_unknown {
            let dst_rep_after = self.find_mut(dst_cls);
            self.classes[dst_rep_after].is_unknown = true;
        }
    }

    /// Records `*dst = src` (`Store` constraint).
    pub fn add_store(&mut self, dst: u32, src: u32) {
        let dst_cls = self.ensure_var(dst);
        let src_cls = self.ensure_var(src);
        let dst_pt = self.ensure_points_to(dst_cls);
        let src_pt = self.ensure_points_to(src_cls);
        let dst_pt_rep = self.find_mut(dst_pt);
        if let Some(existing) = self.classes[dst_pt_rep].points_to {
            let merged = self.unify(existing, src_pt);
            let cur_dst_pt = self.find_mut(dst_pt_rep);
            self.classes[cur_dst_pt].points_to = Some(merged);
        } else {
            self.classes[dst_pt_rep].points_to = Some(src_pt);
        }
        let dst_rep = self.find_mut(dst_cls);
        if self.classes[dst_rep].is_unknown {
            let src_pt_rep = self.find_mut(src_pt);
            self.classes[src_pt_rep].is_unknown = true;
        }
    }

    /// Records a memory copy from `*src` into `*dst` (`*dst` may now contain any
    /// pointer previously reachable from `*src`).
    pub fn add_memcopy(&mut self, dst: u32, src: u32) {
        let dst_cls = self.ensure_var(dst);
        let src_cls = self.ensure_var(src);
        let dst_pt = self.ensure_points_to(dst_cls);
        let src_pt = self.ensure_points_to(src_cls);
        let src_inner = self.ensure_points_to(src_pt);
        let dst_inner = self.ensure_points_to(dst_pt);
        let _ = self.unify(dst_inner, src_inner);
    }

    /// Marks variable `var` as pointing to unknown/external memory (fail-closed).
    pub fn mark_unknown(&mut self, var: u32) {
        let cls = self.ensure_var(var);
        let rep = self.find_mut(cls);
        self.classes[rep].is_unknown = true;
        if let Some(pt) = self.classes[rep].points_to {
            let pt_rep = self.find_mut(pt);
            self.classes[pt_rep].is_unknown = true;
        }
    }

    /// Queries whether pointer `a` and pointer `b` alias.
    ///
    /// Sound fail-closed: unregistered variables, unknown/external pointers,
    /// pointers with unresolved targets, or merged multi-allocation equivalence
    /// classes always return [`AliasResult::MayAlias`].
    #[must_use]
    pub fn query_alias(&self, a: u32, b: u32) -> AliasResult {
        let (Some(&cls_a), Some(&cls_b)) = (self.var_to_class.get(&a), self.var_to_class.get(&b))
        else {
            return AliasResult::MayAlias;
        };

        let rep_a = self.find_const(cls_a);
        let rep_b = self.find_const(cls_b);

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

        let pt_a = self.find_const(pt_a_raw);
        let pt_b = self.find_const(pt_b_raw);

        if self.classes[pt_a].is_unknown || self.classes[pt_b].is_unknown {
            return AliasResult::MayAlias;
        }

        if pt_a != pt_b {
            return AliasResult::NoAlias;
        }

        // Same points-to equivalence class: MustAlias holds only when both
        // pointers are non-subobject direct references to a single concrete
        // allocation that has never been merged with another allocation.
        let single_concrete = self.classes[pt_a].alloc_origin.is_some()
            && !self.classes[pt_a].multi_alloc
            && !self.subobject_vars.contains(&a)
            && !self.subobject_vars.contains(&b);

        if single_concrete {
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
        let &cls = self.var_to_class.get(&var)?;
        Some(self.find_const(cls))
    }

    /// Flattens all parent pointers in the union-find forest via full path compression.
    pub fn compress_all(&mut self) {
        for i in 0..self.classes.len() {
            let root = self.find_mut(i);
            self.classes[i].parent = root;
        }
    }

    fn alloc_class(&mut self, alloc_origin: Option<u32>) -> usize {
        let idx = self.classes.len();
        self.classes.push(EClass {
            parent: idx,
            rank: 0,
            points_to: None,
            is_unknown: false,
            alloc_origin,
            multi_alloc: false,
        });
        idx
    }

    fn ensure_var(&mut self, var: u32) -> usize {
        if let Some(&cls) = self.var_to_class.get(&var) {
            return cls;
        }
        let cls = self.alloc_class(None);
        self.var_to_class.insert(var, cls);
        cls
    }

    fn ensure_loc(&mut self, loc: u32) -> usize {
        if let Some(&cls) = self.loc_to_class.get(&loc) {
            return cls;
        }
        let cls = self.alloc_class(Some(loc));
        self.loc_to_class.insert(loc, cls);
        cls
    }

    fn ensure_points_to(&mut self, cls: usize) -> usize {
        let rep = self.find_mut(cls);
        if let Some(pt) = self.classes[rep].points_to {
            return self.find_mut(pt);
        }
        let fresh = self.alloc_class(None);
        let cur_rep = self.find_mut(rep);
        self.classes[cur_rep].points_to = Some(fresh);
        fresh
    }

    fn mark_pointee_unknown_if_present(&mut self, var: u32) {
        let Some(&cls) = self.var_to_class.get(&var) else {
            return;
        };
        let rep = self.find_mut(cls);
        if let Some(pt) = self.classes[rep].points_to {
            let pt_rep = self.find_mut(pt);
            self.classes[pt_rep].is_unknown = true;
        }
    }

    /// Path-compressed `find` (path halving for iterative $O(\alpha(N))$ lookup).
    fn find_mut(&mut self, mut x: usize) -> usize {
        while self.classes[x].parent != x {
            let parent = self.classes[x].parent;
            let grandparent = self.classes[parent].parent;
            self.classes[x].parent = grandparent;
            x = grandparent;
        }
        x
    }

    /// Non-mutating `find` for read-only queries after path compression.
    fn find_const(&self, mut x: usize) -> usize {
        while self.classes[x].parent != x {
            x = self.classes[x].parent;
        }
        x
    }

    /// Steensgaard recursive equivalence-class unification with union-by-rank.
    ///
    /// Guaranteed to terminate because `ra != rb` is merged strictly before any
    /// recursive unification of target classes, reducing distinct roots by 1.
    fn unify(&mut self, a: usize, b: usize) -> usize {
        let ra = self.find_mut(a);
        let rb = self.find_mut(b);
        if ra == rb {
            return ra;
        }

        let pt_a = self.classes[ra].points_to;
        let pt_b = self.classes[rb].points_to;
        let merged_unknown = self.classes[ra].is_unknown || self.classes[rb].is_unknown;
        let merged_multi_alloc = self.classes[ra].multi_alloc
            || self.classes[rb].multi_alloc
            || matches!(
                (self.classes[ra].alloc_origin, self.classes[rb].alloc_origin),
                (Some(oa), Some(ob)) if oa != ob
            );
        let merged_origin = if merged_multi_alloc {
            None
        } else {
            self.classes[ra]
                .alloc_origin
                .or(self.classes[rb].alloc_origin)
        };

        let root = if self.classes[ra].rank < self.classes[rb].rank {
            self.classes[ra].parent = rb;
            rb
        } else if self.classes[ra].rank > self.classes[rb].rank {
            self.classes[rb].parent = ra;
            ra
        } else {
            self.classes[rb].parent = ra;
            self.classes[ra].rank = self.classes[ra].rank.saturating_add(1);
            ra
        };

        self.classes[root].is_unknown = merged_unknown;
        self.classes[root].multi_alloc = merged_multi_alloc;
        self.classes[root].alloc_origin = merged_origin;
        self.classes[root].points_to = pt_a.or(pt_b);

        if let (Some(ta), Some(tb)) = (pt_a, pt_b) {
            let merged_target = self.unify(ta, tb);
            let cur_root = self.find_mut(root);
            self.classes[cur_root].points_to = Some(merged_target);
            return cur_root;
        }

        root
    }
}

// ============================================================================
// 2. Intra-Procedural Escape Analysis
// ============================================================================

/// Monotonic 3-point escape lattice (`NoEscape < ArgEscape < GlobalEscape`).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum EscapeState {
    /// Allocation never leaves the current function frame; eligible for stack
    /// promotion / scalarization.
    NoEscape,
    /// Allocation pointer (or derived interior pointer) is passed to a callee
    /// without being proven to escape globally.
    ArgEscape,
    /// Allocation escapes the function frame via `Return`, `TailCall`, or a
    /// store into external / globally escaping memory.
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
    /// Deterministic sorted list of [`OpCode::StackSlot`] node IDs with
    /// [`EscapeState::NoEscape`], eligible for stack promotion / scalarization.
    pub non_escaping_slots: Vec<u32>,
    /// Deterministic sorted list of [`OpCode::StackSlot`] node IDs with
    /// [`EscapeState::ArgEscape`].
    pub arg_escaping_slots: Vec<u32>,
    /// Deterministic sorted list of [`OpCode::StackSlot`] node IDs with
    /// [`EscapeState::GlobalEscape`].
    pub global_escaping_slots: Vec<u32>,
}

impl EscapeReport {
    /// Returns the computed [`EscapeState`] for `slot_node`, or `None` if
    /// `slot_node` is not a [`OpCode::StackSlot`] in the analyzed function.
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
///
/// Tracks every [`OpCode::StackSlot`] and propagates [`EscapeState`] across
/// pointer derivations (`FieldAddr`, `IndexAddr`, borrows, casts, `Phi`,
/// `Select`), aggregate constructors, `Store`, `Load`, `MemCopy`, `Call`,
/// `TailCall`, `CallIndirect`, and `Return` to a monotonic fixed point.
#[must_use]
pub fn analyze_escapes(arena: &UpqFunctionArena) -> EscapeReport {
    let n = arena.nodes.len();
    if n == 0 {
        return EscapeReport::default();
    }

    let alias = SteensgaardAnalyzer::from_arena(arena);

    let mut stack_slots: Vec<u32> = Vec::new();
    let mut stack_slot_set: BTreeSet<u32> = BTreeSet::new();
    // Reverse derivation edges: if `u` escapes, every `v` in `derived_from[u]`
    // also escapes with at least the same EscapeState.
    let mut derived_from: Vec<Vec<u32>> = vec![Vec::new(); n];
    // Track all stores `(dst_ptr, val)` and loads `(load_node, src_ptr)` and memcopies `(dst, src)`.
    let mut stores: Vec<(u32, u32)> = Vec::new();
    let mut loads: Vec<(u32, u32)> = Vec::new();
    let mut memcopies: Vec<(u32, u32)> = Vec::new();

    let mut node_escape: Vec<EscapeState> = vec![EscapeState::NoEscape; n];

    for (idx, node) in arena.nodes.iter().enumerate() {
        let nid = idx as u32;
        let Some(op) = node.opcode() else {
            continue;
        };
        let enc = node.meta_decoded().operand_enc();

        match op {
            OpCode::StackSlot => {
                stack_slots.push(nid);
                stack_slot_set.insert(nid);
            }
            OpCode::Param | OpCode::ClosureEnv => {
                // External incoming pointers are conservatively globally visible.
                node_escape[idx] = EscapeState::GlobalEscape;
            }
            OpCode::FieldAddr
            | OpCode::IndexAddr
            | OpCode::BorrowShared
            | OpCode::BorrowMut
            | OpCode::BitCast
            | OpCode::Dup => {
                if is_valid_node_ref(node.a, n) {
                    derived_from[idx].push(node.a);
                }
            }
            OpCode::Phi => {
                visit_phi_values(arena, node, n, |val| {
                    derived_from[idx].push(val);
                });
            }
            OpCode::Select | OpCode::CtSelect => {
                if is_valid_node_ref(node.b, n) {
                    derived_from[idx].push(node.b);
                }
                if is_valid_node_ref(node.c, n) {
                    derived_from[idx].push(node.c);
                }
            }
            OpCode::TupleNew
            | OpCode::StructNew
            | OpCode::ArrayNew
            | OpCode::ClosureNew
            | OpCode::SliceNew
            | OpCode::EnumNew => {
                visit_aggregate_operands(arena, node, op, enc, n, |val| {
                    derived_from[idx].push(val);
                });
            }
            OpCode::Load | OpCode::VecLoad => {
                if is_valid_node_ref(node.a, n) {
                    loads.push((nid, node.a));
                }
            }
            OpCode::Store | OpCode::VecStore => {
                if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) {
                    stores.push((node.a, node.b));
                }
            }
            OpCode::MemCopy => {
                if is_valid_node_ref(node.a, n) && is_valid_node_ref(node.b, n) {
                    memcopies.push((node.a, node.b));
                }
            }
            OpCode::Return => {
                if is_valid_node_ref(node.a, n) {
                    node_escape[node.a as usize] =
                        node_escape[node.a as usize].join(EscapeState::GlobalEscape);
                }
            }
            OpCode::TailCall => {
                visit_call_args(arena, node, enc, n, |arg| {
                    node_escape[arg as usize] =
                        node_escape[arg as usize].join(EscapeState::GlobalEscape);
                });
            }
            OpCode::Call | OpCode::CallIndirect | OpCode::EffPerform | OpCode::EffHandle => {
                if op == OpCode::CallIndirect && is_valid_node_ref(node.a, n) {
                    node_escape[node.a as usize] =
                        node_escape[node.a as usize].join(EscapeState::ArgEscape);
                }
                visit_call_args(arena, node, enc, n, |arg| {
                    node_escape[arg as usize] =
                        node_escape[arg as usize].join(EscapeState::ArgEscape);
                });
            }
            _ => {}
        }
    }

    // Precompute which nodes trace strictly to local StackSlots (vs external/unknown).
    let local_origins = compute_local_slot_origins(n, &stack_slot_set, &derived_from);

    // Monotonic fixed-point propagation over the 3-point escape lattice.
    let max_iters = n.saturating_mul(2).saturating_add(4);
    for _ in 0..max_iters {
        let mut changed = false;

        // 1. Propagate backward through pointer/value derivations.
        for idx in 0..n {
            let cur = node_escape[idx];
            if cur == EscapeState::NoEscape {
                continue;
            }
            for &src in &derived_from[idx] {
                let s_idx = src as usize;
                let joined = node_escape[s_idx].join(cur);
                if joined != node_escape[s_idx] {
                    node_escape[s_idx] = joined;
                    changed = true;
                }
            }
        }

        // 2. Propagate across Store(dst_ptr, val):
        //    If dst_ptr points to external/unknown memory, val escapes globally.
        //    If dst_ptr points to local StackSlot(s), val inherits their max escape state.
        for &(dst_ptr, val) in &stores {
            let dst_esc = effective_dst_escape(dst_ptr, &local_origins, &node_escape);
            if dst_esc != EscapeState::NoEscape {
                let v_idx = val as usize;
                let joined = node_escape[v_idx].join(dst_esc);
                if joined != node_escape[v_idx] {
                    node_escape[v_idx] = joined;
                    changed = true;
                }
            }
        }

        // 3. Propagate across Load(src_ptr):
        //    If the loaded result escapes, any value stored into a pointer that
        //    may alias src_ptr inherits that escape state.
        for &(load_node, src_ptr) in &loads {
            let load_esc = node_escape[load_node as usize];
            if load_esc == EscapeState::NoEscape {
                continue;
            }
            for &(store_dst, store_val) in &stores {
                if alias.query_alias(src_ptr, store_dst) != AliasResult::NoAlias {
                    let v_idx = store_val as usize;
                    let joined = node_escape[v_idx].join(load_esc);
                    if joined != node_escape[v_idx] {
                        node_escape[v_idx] = joined;
                        changed = true;
                    }
                }
            }
        }

        // 4. Propagate across MemCopy(dst_ptr, src_ptr):
        //    Copying bytes from *src_ptr into an escaping *dst_ptr propagates
        //    dst's escape state to any values stored inside *src_ptr.
        for &(dst_ptr, src_ptr) in &memcopies {
            let dst_esc = effective_dst_escape(dst_ptr, &local_origins, &node_escape);
            if dst_esc == EscapeState::NoEscape {
                continue;
            }
            for &(store_dst, store_val) in &stores {
                if alias.query_alias(src_ptr, store_dst) != AliasResult::NoAlias {
                    let v_idx = store_val as usize;
                    let joined = node_escape[v_idx].join(dst_esc);
                    if joined != node_escape[v_idx] {
                        node_escape[v_idx] = joined;
                        changed = true;
                    }
                }
            }
        }

        if !changed {
            break;
        }
    }

    let mut report = EscapeReport::default();
    for slot in stack_slots {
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

/// Computes, for each node, whether it derives exclusively from local
/// [`OpCode::StackSlot`]s (returning `Some(slots)`) or may originate from
/// external/unknown memory (returning `None`).
fn compute_local_slot_origins(
    n: usize,
    stack_slot_set: &BTreeSet<u32>,
    derived_from: &[Vec<u32>],
) -> Vec<Option<BTreeSet<u32>>> {
    let mut origins: Vec<Option<BTreeSet<u32>>> = vec![None; n];
    for &slot in stack_slot_set {
        let mut set = BTreeSet::new();
        set.insert(slot);
        origins[slot as usize] = Some(set);
    }

    let max_iters = n.saturating_add(2);
    for _ in 0..max_iters {
        let mut changed = false;
        for idx in 0..n {
            if stack_slot_set.contains(&(idx as u32)) {
                continue;
            }
            if derived_from[idx].is_empty() {
                continue;
            }
            let mut all_local = true;
            let mut combined = BTreeSet::new();
            for &src in &derived_from[idx] {
                if let Some(ref src_set) = origins[src as usize] {
                    combined.extend(src_set.iter().copied());
                } else {
                    all_local = false;
                    break;
                }
            }
            let next = if all_local && !combined.is_empty() {
                Some(combined)
            } else {
                None
            };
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

/// Returns the effective escape state of storing through `dst_ptr`.
fn effective_dst_escape(
    dst_ptr: u32,
    local_origins: &[Option<BTreeSet<u32>>],
    node_escape: &[EscapeState],
) -> EscapeState {
    let idx = dst_ptr as usize;
    let direct = node_escape[idx];
    let Some(ref slots) = local_origins[idx] else {
        // Storing into a non-local / external / unknown pointer escapes globally.
        return EscapeState::GlobalEscape;
    };
    let mut acc = direct;
    for &slot in slots {
        acc = acc.join(node_escape[slot as usize]);
    }
    acc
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
    /// Allocation (or a derived field address) was copied, cast, borrowed,
    /// stored as a value, or merged across control flow.
    AddressTakenOrAliased,
    /// Allocation was accessed directly via `Load`/`Store` rather than
    /// constant-offset [`OpCode::FieldAddr`] projections.
    DirectAggregateAccess,
    /// Allocation participated in [`OpCode::MemCopy`].
    MemCopyUsed,
    /// Allocation had no promotable [`OpCode::FieldAddr`] loads or stores.
    NoFieldAccesses,
}

/// Record of a [`OpCode::StackSlot`] that could not be scalarized by SROA.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SroaRejection {
    /// Raw [`NodeId`] of the rejected [`OpCode::StackSlot`].
    pub slot_node: u32,
    /// First blocking reason preventing scalarization.
    pub reason: SroaRejectReason,
}

/// Independent scalar slot planned for one constant-offset field of a promoted
/// aggregate [`OpCode::StackSlot`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SroaFieldSlot {
    /// Constant field index / offset from `FieldAddr::b`.
    pub field_offset: u32,
    /// Deterministic synthetic scalar slot ID assigned within the SROA plan.
    pub scalar_slot_id: u32,
    /// Inferred field [`TypeId`] (from promoted loads/stores, or [`TypeId::NONE`]).
    pub field_type: TypeId,
    /// Number of [`OpCode::Load`] nodes promoted to this scalar field.
    pub loads_promoted: usize,
    /// Number of [`OpCode::Store`] nodes promoted to this scalar field.
    pub stores_promoted: usize,
}

/// SROA scalarization plan for a single non-escaping aggregate [`OpCode::StackSlot`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SroaReplacement {
    /// Raw [`NodeId`] of the original aggregate [`OpCode::StackSlot`].
    pub slot_node: u32,
    /// Independent scalar field slots sorted by ascending `field_offset`.
    pub scalar_fields: Vec<SroaFieldSlot>,
    /// Total [`OpCode::Load`] instructions promoted across all scalar fields.
    pub loads_promoted: usize,
    /// Total [`OpCode::Store`] instructions promoted across all scalar fields.
    pub stores_promoted: usize,
}

/// Complete Scalar Replacement of Aggregates (SROA) plan for an
/// [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct SroaPlan {
    /// Promotable aggregate replacements sorted by ascending `slot_node`.
    pub replacements: Vec<SroaReplacement>,
    /// Non-promotable [`OpCode::StackSlot`]s with their blocking reasons.
    pub rejected_slots: Vec<SroaRejection>,
    /// Aggregate count of promoted [`OpCode::Load`] nodes across all replacements.
    pub total_loads_promoted: usize,
    /// Aggregate count of promoted [`OpCode::Store`] nodes across all replacements.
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

/// Per-field accumulator used while validating a candidate [`OpCode::StackSlot`].
#[derive(Debug, Default)]
struct FieldAcc {
    field_type: TypeId,
    loads: usize,
    stores: usize,
}

/// Computes a sound Scalar Replacement of Aggregates (SROA) plan over `arena`.
///
/// Every [`OpCode::StackSlot`] proven [`EscapeState::NoEscape`] by
/// [`analyze_escapes`] is eligible if and only if:
/// - Every direct use of the `StackSlot` is a constant-offset
///   [`OpCode::FieldAddr`] (zero `IndexAddr`, zero `MemCopy`, zero direct
///   aggregate `Load`/`Store`, zero address-taken copies/casts/borrows/phis).
/// - Every use of each derived `FieldAddr` is strictly a [`OpCode::Load`] from
///   that field address or a [`OpCode::Store`] to that field address (never
///   storing the field address itself as a value, nor re-indexing/escaping it).
#[must_use]
pub fn plan_sroa(arena: &UpqFunctionArena) -> SroaPlan {
    let escapes = analyze_escapes(arena);
    let n = arena.nodes.len();
    let mut plan = SroaPlan::default();
    if n == 0 {
        return plan;
    }

    // Build deterministic use-lists: for each node `def`, collect every user
    // node index that references `def` as an operand.
    let mut uses: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (user_idx, node) in arena.nodes.iter().enumerate() {
        let user_id = user_idx as u32;
        visit_all_node_operands(arena, node, n, |opnd| {
            uses[opnd as usize].push(user_id);
        });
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
            Ok(replacement) => {
                plan.total_loads_promoted += replacement.loads_promoted;
                plan.total_stores_promoted += replacement.stores_promoted;
                plan.replacements.push(replacement);
            }
            Err(reason) => {
                plan.rejected_slots
                    .push(SroaRejection { slot_node, reason });
            }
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
    let mut field_accs: BTreeMap<u32, FieldAcc> = BTreeMap::new();
    let mut total_loads: usize = 0;
    let mut total_stores: usize = 0;

    let slot_users = &uses[slot_node as usize];
    if slot_users.is_empty() {
        return Err(SroaRejectReason::NoFieldAccesses);
    }

    for &user_id in slot_users {
        let user = &arena.nodes[user_id as usize];
        let Some(op) = user.opcode() else {
            return Err(SroaRejectReason::AddressTakenOrAliased);
        };

        match op {
            OpCode::FieldAddr if user.a == slot_node => {
                let field_offset = user.b;
                let acc = field_accs.entry(field_offset).or_insert_with(|| FieldAcc {
                    field_type: TypeId::NONE,
                    loads: 0,
                    stores: 0,
                });

                // Inspect every use of this FieldAddr node.
                for &fuser_id in &uses[user_id as usize] {
                    let fuser = &arena.nodes[fuser_id as usize];
                    let Some(fop) = fuser.opcode() else {
                        return Err(SroaRejectReason::AddressTakenOrAliased);
                    };

                    match fop {
                        OpCode::Load if fuser.a == user_id => {
                            acc.loads += 1;
                            total_loads += 1;
                            if acc.field_type.is_none()
                                && let Some(ty) = arena.node_type(NodeId(fuser_id))
                                && ty.is_some()
                            {
                                acc.field_type = ty;
                            }
                        }
                        OpCode::Store if fuser.a == user_id && fuser.b != user_id => {
                            acc.stores += 1;
                            total_stores += 1;
                            if acc.field_type.is_none()
                                && let Some(ty) = arena.node_type(NodeId(fuser.b))
                                && ty.is_some()
                            {
                                acc.field_type = ty;
                            }
                        }
                        OpCode::IndexAddr => return Err(SroaRejectReason::DynamicIndexAddr),
                        OpCode::MemCopy => return Err(SroaRejectReason::MemCopyUsed),
                        _ => return Err(SroaRejectReason::AddressTakenOrAliased),
                    }
                }
            }
            OpCode::IndexAddr => return Err(SroaRejectReason::DynamicIndexAddr),
            OpCode::MemCopy => return Err(SroaRejectReason::MemCopyUsed),
            OpCode::Load | OpCode::VecLoad => return Err(SroaRejectReason::DirectAggregateAccess),
            OpCode::Store | OpCode::VecStore => {
                if user.a == slot_node && user.b != slot_node {
                    return Err(SroaRejectReason::DirectAggregateAccess);
                }
                return Err(SroaRejectReason::AddressTakenOrAliased);
            }
            _ => return Err(SroaRejectReason::AddressTakenOrAliased),
        }
    }

    if field_accs.is_empty() || (total_loads == 0 && total_stores == 0) {
        return Err(SroaRejectReason::NoFieldAccesses);
    }

    let mut scalar_fields = Vec::with_capacity(field_accs.len());
    for (field_offset, acc) in field_accs {
        let scalar_slot_id = *next_scalar_id;
        *next_scalar_id = next_scalar_id.saturating_add(1);
        scalar_fields.push(SroaFieldSlot {
            field_offset,
            scalar_slot_id,
            field_type: acc.field_type,
            loads_promoted: acc.loads,
            stores_promoted: acc.stores,
        });
    }

    Ok(SroaReplacement {
        slot_node,
        scalar_fields,
        loads_promoted: total_loads,
        stores_promoted: total_stores,
    })
}

// ============================================================================
// Internal Operand-Traversal Helpers
// ============================================================================

#[inline]
const fn is_valid_node_ref(raw: u32, node_count: usize) -> bool {
    raw != NodeId::NONE.raw() && (raw as usize) < node_count
}

fn visit_phi_values(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    node_count: usize,
    mut visit: impl FnMut(u32),
) {
    if node.meta_decoded().operand_enc() == OperandEnc::ExtSlice {
        if let Some(slice) = arena.ext_slice(node.a, node.b) {
            let mut idx = 1usize;
            while idx < slice.len() {
                let val = slice[idx];
                if is_valid_node_ref(val, node_count) {
                    visit(val);
                }
                idx = idx.saturating_add(2);
            }
        }
    } else {
        for raw in [node.a, node.b, node.c] {
            if is_valid_node_ref(raw, node_count) {
                visit(raw);
            }
        }
    }
}

fn visit_call_args(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    enc: OperandEnc,
    node_count: usize,
    mut visit: impl FnMut(u32),
) {
    if enc == OperandEnc::ExtSlice {
        if let Some(slice) = arena.ext_slice(node.b, node.c) {
            for &arg in slice {
                if is_valid_node_ref(arg, node_count) {
                    visit(arg);
                }
            }
        }
    } else {
        for raw in [node.b, node.c] {
            if is_valid_node_ref(raw, node_count) {
                visit(raw);
            }
        }
    }
}

fn visit_aggregate_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    op: OpCode,
    enc: OperandEnc,
    node_count: usize,
    mut visit: impl FnMut(u32),
) {
    match op {
        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &elem in slice {
                        if is_valid_node_ref(elem, node_count) {
                            visit(elem);
                        }
                    }
                }
            } else {
                for raw in [node.a, node.b, node.c] {
                    if is_valid_node_ref(raw, node_count) {
                        visit(raw);
                    }
                }
            }
        }
        OpCode::SliceNew => {
            for raw in [node.a, node.b] {
                if is_valid_node_ref(raw, node_count) {
                    visit(raw);
                }
            }
        }
        OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &elem in slice {
                        if is_valid_node_ref(elem, node_count) {
                            visit(elem);
                        }
                    }
                }
            } else if is_valid_node_ref(node.b, node_count) {
                visit(node.b);
            }
        }
        _ => {}
    }
}

fn visit_all_node_operands(
    arena: &UpqFunctionArena,
    node: &UpqNode,
    node_count: usize,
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
            if is_valid_node_ref(node.a, node_count) {
                visit(node.a);
            }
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
            if is_valid_node_ref(node.a, node_count) {
                visit(node.a);
            }
            if is_valid_node_ref(node.b, node_count) {
                visit(node.b);
            }
        }

        OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            for raw in [node.a, node.b, node.c] {
                if is_valid_node_ref(raw, node_count) {
                    visit(raw);
                }
            }
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
            visit_call_args(arena, node, enc, node_count, visit);
        }

        OpCode::CallIndirect => {
            if is_valid_node_ref(node.a, node_count) {
                visit(node.a);
            }
            visit_call_args(arena, node, enc, node_count, visit);
        }

        OpCode::Phi => {
            visit_phi_values(arena, node, node_count, visit);
        }

        OpCode::TupleNew
        | OpCode::StructNew
        | OpCode::ArrayNew
        | OpCode::ClosureNew
        | OpCode::EnumNew => {
            visit_aggregate_operands(arena, node, op, enc, node_count, visit);
        }
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{TY_BOOL, TY_I64, TY_U64, TY_UNIT};
    use crate::span::DebugSpan;
    use crate::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

    fn meta_inline() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn meta_ext() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        )
    }

    fn push_inline(
        arena: &mut UpqFunctionArena,
        op: OpCode,
        a: u32,
        b: u32,
        c: u32,
        ty: TypeId,
    ) -> NodeId {
        let flags = if op.is_pure() {
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
        } else {
            NodeFlags::EMPTY
        };
        arena.push_node(
            UpqNode::new(op, meta_inline(), flags, a, b, c),
            ty,
            DebugSpan::DUMMY,
        )
    }

    fn push_const_int(arena: &mut UpqFunctionArena, val: i64, ty: TypeId) -> NodeId {
        arena.push_node(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                val as u64,
                0,
            ),
            ty,
            DebugSpan::DUMMY,
        )
    }

    #[test]
    fn steensgaard_no_alias_must_alias_and_may_alias() {
        let mut aa = SteensgaardAnalyzer::new();
        aa.add_constraint(PointsToConstraint::AddrOf {
            dst: 1,
            target: 100,
        });
        aa.add_constraint(PointsToConstraint::AddrOf {
            dst: 2,
            target: 200,
        });
        aa.add_constraint(PointsToConstraint::Copy { dst: 3, src: 1 });

        // Distinct concrete allocations never alias.
        assert_eq!(aa.query_alias(1, 2), AliasResult::NoAlias);
        assert_eq!(aa.query_alias(3, 2), AliasResult::NoAlias);

        // Exact copy of a single concrete allocation is MustAlias.
        assert_eq!(aa.query_alias(1, 3), AliasResult::MustAlias);
        assert_eq!(aa.query_alias(1, 1), AliasResult::MustAlias);

        // Unregistered pointer fails closed to MayAlias.
        assert_eq!(aa.query_alias(1, 999), AliasResult::MayAlias);

        // Merging two distinct allocations into pointer 2 collapses to MayAlias.
        aa.add_addr_of(2, 100);
        assert_eq!(aa.query_alias(1, 2), AliasResult::MayAlias);
        assert_eq!(aa.query_alias(2, 3), AliasResult::MayAlias);
    }

    #[test]
    fn steensgaard_load_store_and_order_independence() {
        let mut aa = SteensgaardAnalyzer::new();
        // Issue Copy before AddrOf to verify constraint order independence.
        aa.add_copy(11, 10);
        aa.add_addr_of(10, 500);
        aa.add_addr_of(12, 600);

        // Store pointer 11 into *cell, then load from *cell into 13.
        aa.add_addr_of(20, 700); // cell = &700
        aa.add_store(20, 11); // *cell = 11
        aa.add_load(13, 20); // 13 = *cell

        assert_eq!(aa.query_alias(10, 11), AliasResult::MustAlias);
        assert_eq!(aa.query_alias(13, 10), AliasResult::MustAlias);
        assert_eq!(aa.query_alias(13, 12), AliasResult::NoAlias);

        // Unknown taint forces fail-closed MayAlias.
        aa.mark_unknown(30);
        assert_eq!(aa.query_alias(13, 30), AliasResult::MayAlias);
    }

    #[test]
    fn steensgaard_from_arena_disjoint_slots_and_param() {
        let mut arena = UpqFunctionArena::new(1, 1);
        let param = push_inline(&mut arena, OpCode::Param, 0, 0, 0, TY_I64);
        let slot_a = push_inline(&mut arena, OpCode::StackSlot, 24, 8, 0, TY_I64);
        let slot_b = push_inline(&mut arena, OpCode::StackSlot, 24, 8, 0, TY_I64);
        let field_a0 = push_inline(&mut arena, OpCode::FieldAddr, slot_a.raw(), 0, 0, TY_I64);
        let field_a1 = push_inline(&mut arena, OpCode::FieldAddr, slot_a.raw(), 1, 0, TY_I64);

        let aa = SteensgaardAnalyzer::from_arena(&arena);
        assert_eq!(
            aa.query_alias(slot_a.raw(), slot_b.raw()),
            AliasResult::NoAlias
        );
        assert_eq!(
            aa.query_alias(field_a0.raw(), slot_b.raw()),
            AliasResult::NoAlias
        );
        // Sub-object pointers on the same aggregate conservatively MayAlias.
        assert_eq!(
            aa.query_alias(field_a0.raw(), field_a1.raw()),
            AliasResult::MayAlias
        );
        // External Param fails closed to MayAlias against local StackSlots.
        assert_eq!(
            aa.query_alias(slot_a.raw(), param.raw()),
            AliasResult::MayAlias
        );
    }

    #[test]
    fn escape_analysis_propagates_through_call_return_and_stores() {
        let mut arena = UpqFunctionArena::new(2, 1);
        let ext_param = push_inline(&mut arena, OpCode::Param, 0, 0, 0, TY_I64);
        let c42 = push_const_int(&mut arena, 42, TY_I64);

        // 1. Strictly local StackSlot: store/load scalar only -> NoEscape.
        let slot_local = push_inline(&mut arena, OpCode::StackSlot, 16, 8, 0, TY_I64);
        let f_local = push_inline(&mut arena, OpCode::FieldAddr, slot_local.raw(), 0, 0, TY_I64);
        let _st_local = push_inline(&mut arena, OpCode::Store, f_local.raw(), c42.raw(), 0, TY_UNIT);
        let _ld_local = push_inline(&mut arena, OpCode::Load, f_local.raw(), 0, 0, TY_I64);

        // 2. StackSlot whose FieldAddr is passed to Call -> ArgEscape.
        let slot_call = push_inline(&mut arena, OpCode::StackSlot, 16, 8, 0, TY_I64);
        let f_call = push_inline(&mut arena, OpCode::FieldAddr, slot_call.raw(), 0, 0, TY_I64);
        let (arg_off, arg_len) = arena.push_ext_operands(&[f_call.raw()]);
        let _call = arena.push_node(
            UpqNode::new(OpCode::Call, meta_ext(), NodeFlags::EMPTY, 99, arg_off, arg_len),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        // 3. StackSlot whose address is stored into slot_call -> transitive ArgEscape.
        let slot_transitive = push_inline(&mut arena, OpCode::StackSlot, 8, 8, 0, TY_I64);
        let _st_trans = push_inline(
            &mut arena,
            OpCode::Store,
            slot_call.raw(),
            slot_transitive.raw(),
            0,
            TY_UNIT,
        );

        // 4. StackSlot stored into external Param pointer -> GlobalEscape.
        let slot_ext_store = push_inline(&mut arena, OpCode::StackSlot, 8, 8, 0, TY_I64);
        let _st_ext = push_inline(
            &mut arena,
            OpCode::Store,
            ext_param.raw(),
            slot_ext_store.raw(),
            0,
            TY_UNIT,
        );

        // 5. StackSlot returned directly -> GlobalEscape.
        let slot_ret = push_inline(&mut arena, OpCode::StackSlot, 8, 8, 0, TY_I64);
        let _ret = push_inline(&mut arena, OpCode::Return, slot_ret.raw(), 0, 0, TY_UNIT);

        let report = analyze_escapes(&arena);
        assert_eq!(report.state_of(slot_local.raw()), Some(EscapeState::NoEscape));
        assert!(report.is_non_escaping(slot_local.raw()));
        assert_eq!(report.non_escaping_slots, vec![slot_local.raw()]);

        assert_eq!(report.state_of(slot_call.raw()), Some(EscapeState::ArgEscape));
        assert_eq!(
            report.state_of(slot_transitive.raw()),
            Some(EscapeState::ArgEscape)
        );
        assert_eq!(
            report.state_of(slot_ext_store.raw()),
            Some(EscapeState::GlobalEscape)
        );
        assert_eq!(
            report.state_of(slot_ret.raw()),
            Some(EscapeState::GlobalEscape)
        );
    }

    #[test]
    fn sroa_scalarizes_non_escaping_three_field_record() {
        let mut arena = UpqFunctionArena::new(3, 1);

        // Allocate a 3-field record: { f0: I64, f1: U64, f2: Bool }.
        let record = push_inline(&mut arena, OpCode::StackSlot, 24, 8, 0, TY_I64);
        let v0 = push_const_int(&mut arena, 10, TY_I64);
        let v1_a = push_const_int(&mut arena, 20, TY_U64);
        let v1_b = push_const_int(&mut arena, 30, TY_U64);
        let v2 = push_inline(&mut arena, OpCode::ConstBool, 1, 0, 0, TY_BOOL);

        // Field 0: 1 store, 2 loads.
        let f0 = push_inline(&mut arena, OpCode::FieldAddr, record.raw(), 0, 0, TY_I64);
        let _s0 = push_inline(&mut arena, OpCode::Store, f0.raw(), v0.raw(), 0, TY_UNIT);
        let l0_a = push_inline(&mut arena, OpCode::Load, f0.raw(), 0, 0, TY_I64);
        let l0_b = push_inline(&mut arena, OpCode::Load, f0.raw(), 0, 0, TY_I64);

        // Field 1: 2 stores, 1 load.
        let f1 = push_inline(&mut arena, OpCode::FieldAddr, record.raw(), 1, 0, TY_U64);
        let _s1_a = push_inline(&mut arena, OpCode::Store, f1.raw(), v1_a.raw(), 0, TY_UNIT);
        let _s1_b = push_inline(&mut arena, OpCode::Store, f1.raw(), v1_b.raw(), 0, TY_UNIT);
        let _l1 = push_inline(&mut arena, OpCode::Load, f1.raw(), 0, 0, TY_U64);

        // Field 2: 1 store, 1 load.
        let f2 = push_inline(&mut arena, OpCode::FieldAddr, record.raw(), 2, 0, TY_BOOL);
        let _s2 = push_inline(&mut arena, OpCode::Store, f2.raw(), v2.raw(), 0, TY_UNIT);
        let _l2 = push_inline(&mut arena, OpCode::Load, f2.raw(), 0, 0, TY_BOOL);

        // Return sum of scalar loads (the aggregate itself never escapes).
        let sum = push_inline(&mut arena, OpCode::IAdd, l0_a.raw(), l0_b.raw(), 0, TY_I64);
        let _ret = push_inline(&mut arena, OpCode::Return, sum.raw(), 0, 0, TY_UNIT);

        let plan = plan_sroa(&arena);
        assert!(plan.rejected_slots.is_empty());
        assert_eq!(plan.replacements.len(), 1);
        assert!(plan.is_promotable(record.raw()));
        assert_eq!(plan.total_loads_promoted, 4);
        assert_eq!(plan.total_stores_promoted, 4);

        let rep = plan
            .replacement_for(record.raw())
            .expect("3-field record must be scalarized");
        assert_eq!(rep.slot_node, record.raw());
        assert_eq!(rep.loads_promoted, 4);
        assert_eq!(rep.stores_promoted, 4);
        assert_eq!(rep.scalar_fields.len(), 3);

        assert_eq!(rep.scalar_fields[0].field_offset, 0);
        assert_eq!(rep.scalar_fields[0].field_type, TY_I64);
        assert_eq!(rep.scalar_fields[0].loads_promoted, 2);
        assert_eq!(rep.scalar_fields[0].stores_promoted, 1);

        assert_eq!(rep.scalar_fields[1].field_offset, 1);
        assert_eq!(rep.scalar_fields[1].field_type, TY_U64);
        assert_eq!(rep.scalar_fields[1].loads_promoted, 1);
        assert_eq!(rep.scalar_fields[1].stores_promoted, 2);

        assert_eq!(rep.scalar_fields[2].field_offset, 2);
        assert_eq!(rep.scalar_fields[2].field_type, TY_BOOL);
        assert_eq!(rep.scalar_fields[2].loads_promoted, 1);
        assert_eq!(rep.scalar_fields[2].stores_promoted, 1);
    }

    #[test]
    fn sroa_rejects_dynamic_index_escape_memcopy_and_address_taken() {
        let mut arena = UpqFunctionArena::new(4, 1);
        let idx_param = push_inline(&mut arena, OpCode::Param, 0, 0, 0, TY_I64);
        let c1 = push_const_int(&mut arena, 1, TY_I64);
        let len = push_const_int(&mut arena, 16, TY_I64);

        // Slot A: non-escaping, but uses dynamic IndexAddr.
        let slot_dyn = push_inline(&mut arena, OpCode::StackSlot, 32, 8, 0, TY_I64);
        let elem_ptr = push_inline(
            &mut arena,
            OpCode::IndexAddr,
            slot_dyn.raw(),
            idx_param.raw(),
            0,
            TY_I64,
        );
        let _st_dyn = push_inline(&mut arena, OpCode::Store, elem_ptr.raw(), c1.raw(), 0, TY_UNIT);

        // Slot B: escapes through Call argument.
        let slot_esc = push_inline(&mut arena, OpCode::StackSlot, 16, 8, 0, TY_I64);
        let (off, cnt) = arena.push_ext_operands(&[slot_esc.raw()]);
        let _call = arena.push_node(
            UpqNode::new(OpCode::Call, meta_ext(), NodeFlags::EMPTY, 5, off, cnt),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        // Slot C: used in MemCopy.
        let slot_mc_dst = push_inline(&mut arena, OpCode::StackSlot, 16, 8, 0, TY_I64);
        let slot_mc_src = push_inline(&mut arena, OpCode::StackSlot, 16, 8, 0, TY_I64);
        let _mc = push_inline(
            &mut arena,
            OpCode::MemCopy,
            slot_mc_dst.raw(),
            slot_mc_src.raw(),
            len.raw(),
            TY_UNIT,
        );

        // Slot D: direct aggregate Load without FieldAddr.
        let slot_direct = push_inline(&mut arena, OpCode::StackSlot, 8, 8, 0, TY_I64);
        let _ld_direct = push_inline(&mut arena, OpCode::Load, slot_direct.raw(), 0, 0, TY_I64);

        // Slot E: field address stored as a value (address-taken).
        let slot_addr = push_inline(&mut arena, OpCode::StackSlot, 16, 8, 0, TY_I64);
        let slot_holder = push_inline(&mut arena, OpCode::StackSlot, 8, 8, 0, TY_I64);
        let f_addr = push_inline(&mut arena, OpCode::FieldAddr, slot_addr.raw(), 0, 0, TY_I64);
        let _st_addr = push_inline(
            &mut arena,
            OpCode::Store,
            slot_holder.raw(),
            f_addr.raw(),
            0,
            TY_UNIT,
        );

        let plan = plan_sroa(&arena);
        assert!(plan.replacements.is_empty());

        let reasons: BTreeMap<u32, SroaRejectReason> = plan
            .rejected_slots
            .iter()
            .map(|r| (r.slot_node, r.reason))
            .collect();

        assert_eq!(
            reasons.get(&slot_dyn.raw()),
            Some(&SroaRejectReason::DynamicIndexAddr)
        );
        assert_eq!(
            reasons.get(&slot_esc.raw()),
            Some(&SroaRejectReason::Escaped(EscapeState::ArgEscape))
        );
        assert_eq!(
            reasons.get(&slot_mc_dst.raw()),
            Some(&SroaRejectReason::MemCopyUsed)
        );
        assert_eq!(
            reasons.get(&slot_mc_src.raw()),
            Some(&SroaRejectReason::MemCopyUsed)
        );
        assert_eq!(
            reasons.get(&slot_direct.raw()),
            Some(&SroaRejectReason::DirectAggregateAccess)
        );
        assert_eq!(
            reasons.get(&slot_addr.raw()),
            Some(&SroaRejectReason::AddressTakenOrAliased)
        );
        assert_eq!(
            reasons.get(&slot_holder.raw()),
            Some(&SroaRejectReason::DirectAggregateAccess)
        );
    }
}
