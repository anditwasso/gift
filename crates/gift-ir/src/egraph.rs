//! Deterministic Fuel-Bounded E-Graph Equality Saturation & Congruence Closure
//! Optimizer for GPQ-SSA (`UpqFunctionArena` / `UpqModule`).
//!
//! Eliminates classical compiler phase-ordering problems across pure integer,
//! bitwise, shift, and comparison expressions using:
//! - Deterministic path-compressed Union-Find (`EClassId(u32)`)
//! - Deterministic hashconsing (`BTreeMap<ENode, EClassId>`) and worklist
//!   congruence closure (`rebuild`)
//! - Explicit fail-closed fuel bounds (`EGraphConfig { max_enodes, max_iters }`)
//! - Sound algebraic rewrite rules (commutativity, associativity, identity and
//!   absorbing elements, distributivity/factoring, power-of-2 strength
//!   reduction, and checked constant folding)
//! - Deterministic fixed-point Bellman-Ford cost-model extraction with
//!   tie-breaking by [`ENode`] order
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; zero `HashMap`/`HashSet`.

use std::collections::{BTreeMap, BTreeSet};

use crate::module::{CmpPred, TY_BOOL, TY_I64, UpqModule};
use crate::span::DebugSpan;
use crate::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

/// Canonical equivalence-class identifier inside an [`EGraph`].
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct EClassId(pub u32);

impl EClassId {
    /// Returns the raw `u32` class identifier.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Returns the `usize` index into Union-Find arrays.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Pure arithmetic, bitwise, shift, and comparison E-node vocabulary for UPQ SSA.
///
/// Variant ordering defines deterministic tie-breaking during extraction when
/// two equivalent E-nodes have identical costs.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ENode {
    /// 64-bit signed integer constant.
    ConstInt(i64),
    /// Boolean constant.
    ConstBool(bool),
    /// Opaque SSA value identified by its original `NodeId` raw index.
    Var(u32),
    /// Two's-complement integer negation (`-x`).
    Neg(EClassId),
    /// Bitwise or boolean NOT (`!x`).
    Not(EClassId),
    /// Wrapping 64-bit integer addition (`a + b`).
    Add(EClassId, EClassId),
    /// Wrapping 64-bit integer subtraction (`a - b`).
    Sub(EClassId, EClassId),
    /// Bitwise/boolean AND (`a & b`).
    And(EClassId, EClassId),
    /// Bitwise/boolean OR (`a | b`).
    Or(EClassId, EClassId),
    /// Bitwise/boolean XOR (`a ^ b`).
    Xor(EClassId, EClassId),
    /// Logical left shift (`a << b`).
    Shl(EClassId, EClassId),
    /// Arithmetic right shift (`a >> b`, sign-extending).
    AShr(EClassId, EClassId),
    /// Logical right shift (`a >>> b`, zero-extending).
    LShr(EClassId, EClassId),
    /// Equality comparison (`a == b`).
    Eq(EClassId, EClassId),
    /// Inequality comparison (`a != b`).
    Ne(EClassId, EClassId),
    /// Signed less-than comparison (`a < b`).
    SLt(EClassId, EClassId),
    /// Signed less-than-or-equal comparison (`a <= b`).
    SLe(EClassId, EClassId),
    /// Wrapping 64-bit integer multiplication (`a * b`).
    Mul(EClassId, EClassId),
    /// Signed 64-bit integer division (`a / b`).
    SDiv(EClassId, EClassId),
    /// Signed 64-bit integer remainder (`a % b`).
    SRem(EClassId, EClassId),
}

impl ENode {
    /// Maps every child [`EClassId`] through `f`, returning the transformed node.
    #[must_use]
    pub fn map_children(self, mut f: impl FnMut(EClassId) -> EClassId) -> Self {
        match self {
            Self::ConstInt(v) => Self::ConstInt(v),
            Self::ConstBool(b) => Self::ConstBool(b),
            Self::Var(id) => Self::Var(id),
            Self::Neg(a) => Self::Neg(f(a)),
            Self::Not(a) => Self::Not(f(a)),
            Self::Add(a, b) => Self::Add(f(a), f(b)),
            Self::Sub(a, b) => Self::Sub(f(a), f(b)),
            Self::Mul(a, b) => Self::Mul(f(a), f(b)),
            Self::SDiv(a, b) => Self::SDiv(f(a), f(b)),
            Self::SRem(a, b) => Self::SRem(f(a), f(b)),
            Self::And(a, b) => Self::And(f(a), f(b)),
            Self::Or(a, b) => Self::Or(f(a), f(b)),
            Self::Xor(a, b) => Self::Xor(f(a), f(b)),
            Self::Shl(a, b) => Self::Shl(f(a), f(b)),
            Self::AShr(a, b) => Self::AShr(f(a), f(b)),
            Self::LShr(a, b) => Self::LShr(f(a), f(b)),
            Self::Eq(a, b) => Self::Eq(f(a), f(b)),
            Self::Ne(a, b) => Self::Ne(f(a), f(b)),
            Self::SLt(a, b) => Self::SLt(f(a), f(b)),
            Self::SLe(a, b) => Self::SLe(f(a), f(b)),
        }
    }

    /// Invokes `f` on every child [`EClassId`] of this E-node.
    pub fn for_each_child(self, mut f: impl FnMut(EClassId)) {
        match self {
            Self::ConstInt(_) | Self::ConstBool(_) | Self::Var(_) => {}
            Self::Neg(a) | Self::Not(a) => f(a),
            Self::Add(a, b)
            | Self::Sub(a, b)
            | Self::Mul(a, b)
            | Self::SDiv(a, b)
            | Self::SRem(a, b)
            | Self::And(a, b)
            | Self::Or(a, b)
            | Self::Xor(a, b)
            | Self::Shl(a, b)
            | Self::AShr(a, b)
            | Self::LShr(a, b)
            | Self::Eq(a, b)
            | Self::Ne(a, b)
            | Self::SLt(a, b)
            | Self::SLe(a, b) => {
                f(a);
                f(b);
            }
        }
    }
}

/// Explicit fuel bounds for deterministic, fail-closed equality saturation.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct EGraphConfig {
    /// Maximum number of canonical E-nodes permitted in the E-graph.
    pub max_enodes: usize,
    /// Maximum number of equality-saturation iterations.
    pub max_iters: usize,
}

impl Default for EGraphConfig {
    fn default() -> Self {
        Self {
            max_enodes: 4096,
            max_iters: 16,
        }
    }
}

/// Summary counters returned by [`EGraph::saturate`], [`optimize_function_egraph`],
/// and [`optimize_module_egraph`].
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub struct EGraphStats {
    /// Number of equality-saturation iterations executed.
    pub iterations: usize,
    /// Total canonical E-nodes created.
    pub enodes_created: usize,
    /// Total equivalence-class merges performed.
    pub eclasses_merged: usize,
    /// Total effective algebraic rewrites applied.
    pub rewrites_applied: usize,
    /// Number of UPQ SSA nodes simplified/rewritten during extraction.
    pub nodes_rewritten: usize,
    /// Whether an explicit fuel bound (`max_enodes` or `max_iters`) was hit.
    pub fuel_exhausted: bool,
}

impl EGraphStats {
    /// Accumulates counters from `other` into `self`.
    pub fn merge(&mut self, other: Self) {
        self.iterations += other.iterations;
        self.enodes_created += other.enodes_created;
        self.eclasses_merged += other.eclasses_merged;
        self.rewrites_applied += other.rewrites_applied;
        self.nodes_rewritten += other.nodes_rewritten;
        self.fuel_exhausted |= other.fuel_exhausted;
    }
}

/// Deterministic extraction cost model for [`ENode`] operators.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct CostModel {
    /// Cost of [`ENode::ConstInt`].
    pub const_int: u32,
    /// Cost of [`ENode::ConstBool`].
    pub const_bool: u32,
    /// Cost of [`ENode::Var`].
    pub var: u32,
    /// Cost of [`ENode::Add`].
    pub add: u32,
    /// Cost of [`ENode::Sub`].
    pub sub: u32,
    /// Cost of [`ENode::Mul`].
    pub mul: u32,
    /// Cost of [`ENode::SDiv`].
    pub sdiv: u32,
    /// Cost of [`ENode::SRem`].
    pub srem: u32,
    /// Cost of [`ENode::And`].
    pub bit_and: u32,
    /// Cost of [`ENode::Or`].
    pub bit_or: u32,
    /// Cost of [`ENode::Xor`].
    pub bit_xor: u32,
    /// Cost of [`ENode::Shl`].
    pub shl: u32,
    /// Cost of [`ENode::AShr`].
    pub ashr: u32,
    /// Cost of [`ENode::LShr`].
    pub lshr: u32,
    /// Cost of [`ENode::Neg`].
    pub neg: u32,
    /// Cost of [`ENode::Not`].
    pub not: u32,
    /// Cost of comparison operators (`Eq`, `Ne`, `SLt`, `SLe`).
    pub cmp: u32,
}

impl Default for CostModel {
    fn default() -> Self {
        Self {
            const_int: 1,
            const_bool: 1,
            var: 1,
            add: 2,
            sub: 2,
            mul: 4,
            sdiv: 12,
            srem: 12,
            bit_and: 2,
            bit_or: 2,
            bit_xor: 2,
            shl: 2,
            ashr: 2,
            lshr: 2,
            neg: 2,
            not: 2,
            cmp: 2,
        }
    }
}

impl CostModel {
    /// Returns the local operator cost of `enode` (excluding child subtrees).
    #[must_use]
    pub const fn node_cost(&self, enode: ENode) -> u32 {
        match enode {
            ENode::ConstInt(_) => self.const_int,
            ENode::ConstBool(_) => self.const_bool,
            ENode::Var(_) => self.var,
            ENode::Add(_, _) => self.add,
            ENode::Sub(_, _) => self.sub,
            ENode::Mul(_, _) => self.mul,
            ENode::SDiv(_, _) => self.sdiv,
            ENode::SRem(_, _) => self.srem,
            ENode::And(_, _) => self.bit_and,
            ENode::Or(_, _) => self.bit_or,
            ENode::Xor(_, _) => self.bit_xor,
            ENode::Shl(_, _) => self.shl,
            ENode::AShr(_, _) => self.ashr,
            ENode::LShr(_, _) => self.lshr,
            ENode::Neg(_) => self.neg,
            ENode::Not(_) => self.not,
            ENode::Eq(_, _) | ENode::Ne(_, _) | ENode::SLt(_, _) | ENode::SLe(_, _) => self.cmp,
        }
    }
}

/// Deterministic path-compressed Union-Find over [`EClassId`].
#[derive(Debug, Clone, Default)]
struct UnionFind {
    parents: Vec<EClassId>,
}

impl UnionFind {
    fn make_set(&mut self) -> EClassId {
        let id = EClassId(u32::try_from(self.parents.len()).expect("EClassId overflow"));
        self.parents.push(id);
        id
    }

    fn find(&mut self, mut id: EClassId) -> EClassId {
        let mut root = id;
        while let Some(&parent) = self.parents.get(root.index()) {
            if parent == root {
                break;
            }
            root = parent;
        }
        while let Some(&parent) = self.parents.get(id.index()) {
            if parent == root {
                break;
            }
            self.parents[id.index()] = root;
            id = parent;
        }
        root
    }

    fn find_const(&self, mut id: EClassId) -> EClassId {
        while let Some(&parent) = self.parents.get(id.index()) {
            if parent == id {
                break;
            }
            id = parent;
        }
        id
    }

    fn set_parent(&mut self, child: EClassId, root: EClassId) {
        if let Some(slot) = self.parents.get_mut(child.index()) {
            *slot = root;
        }
    }
}

/// Equivalence class containing equivalent canonical [`ENode`]s and upward
/// parent pointers for congruence closure.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct EClass {
    /// Canonical class identifier.
    pub id: EClassId,
    /// Deterministic set of E-nodes belonging to this equivalence class.
    pub nodes: BTreeSet<ENode>,
    parents: BTreeSet<(ENode, EClassId)>,
}

/// Deterministic, fuel-bounded E-Graph supporting hashconsing, congruence
/// closure, equality saturation, and cost-model extraction.
#[derive(Debug, Clone)]
pub struct EGraph {
    uf: UnionFind,
    classes: BTreeMap<EClassId, EClass>,
    hashcons: BTreeMap<ENode, EClassId>,
    worklist: Vec<EClassId>,
    config: EGraphConfig,
    enodes_created: usize,
    eclasses_merged: usize,
    fuel_exhausted: bool,
}

impl EGraph {
    /// Creates an empty [`EGraph`] with the given explicit fuel bounds.
    #[must_use]
    pub fn new(config: EGraphConfig) -> Self {
        Self {
            uf: UnionFind::default(),
            classes: BTreeMap::new(),
            hashcons: BTreeMap::new(),
            worklist: Vec::new(),
            config,
            enodes_created: 0,
            eclasses_merged: 0,
            fuel_exhausted: false,
        }
    }

    /// Returns the canonical representative for `id` with path compression.
    pub fn canonicalize(&mut self, id: EClassId) -> EClassId {
        self.uf.find(id)
    }

    /// Returns the canonical representative for `id` without path compression.
    #[must_use]
    pub fn find_const(&self, id: EClassId) -> EClassId {
        self.uf.find_const(id)
    }

    /// Returns `true` if `a` and `b` currently belong to the same equivalence class.
    pub fn equiv(&mut self, a: EClassId, b: EClassId) -> bool {
        self.canonicalize(a) == self.canonicalize(b)
    }

    /// Returns the current number of distinct equivalence classes.
    #[must_use]
    pub fn class_count(&self) -> usize {
        self.classes.len()
    }

    /// Returns the current number of canonical E-nodes in the hashcons table.
    #[must_use]
    pub fn enode_count(&self) -> usize {
        self.hashcons.len()
    }

    /// Returns `true` if any fuel bound has been exhausted.
    #[must_use]
    pub const fn is_fuel_exhausted(&self) -> bool {
        self.fuel_exhausted
    }

    /// Looks up a canonical equivalence class by ID.
    #[must_use]
    pub fn class(&self, id: EClassId) -> Option<&EClass> {
        let canon = self.uf.find_const(id);
        self.classes.get(&canon)
    }

    fn canonicalize_enode(&mut self, enode: ENode) -> ENode {
        enode.map_children(|c| self.uf.find(c))
    }

    /// Interns `enode` via deterministic hashconsing, returning `None` fail-closed
    /// when `config.max_enodes` is exhausted.
    pub fn add(&mut self, enode: ENode) -> Option<EClassId> {
        let canon = self.canonicalize_enode(enode);
        if let Some(&existing) = self.hashcons.get(&canon) {
            return Some(self.uf.find(existing));
        }
        if self.hashcons.len() >= self.config.max_enodes {
            self.fuel_exhausted = true;
            return None;
        }

        let id = self.uf.make_set();
        self.hashcons.insert(canon, id);
        self.enodes_created += 1;

        let mut nodes = BTreeSet::new();
        nodes.insert(canon);
        self.classes.insert(
            id,
            EClass {
                id,
                nodes,
                parents: BTreeSet::new(),
            },
        );

        let mut children = Vec::with_capacity(2);
        canon.for_each_child(|c| children.push(c));
        for child in children {
            let child_root = self.uf.find(child);
            if let Some(child_class) = self.classes.get_mut(&child_root) {
                child_class.parents.insert((canon, id));
            }
        }

        Some(id)
    }

    /// Merges the equivalence classes of `a` and `b`, scheduling congruence repair.
    ///
    /// Deterministic tie-breaking always keeps the smaller [`EClassId`] as root.
    pub fn union(&mut self, a: EClassId, b: EClassId) -> EClassId {
        let ra = self.uf.find(a);
        let rb = self.uf.find(b);
        if ra == rb {
            return ra;
        }

        let (root, child) = if ra < rb { (ra, rb) } else { (rb, ra) };
        self.uf.set_parent(child, root);
        self.eclasses_merged += 1;

        if let Some(child_class) = self.classes.remove(&child)
            && let Some(root_class) = self.classes.get_mut(&root)
        {
            root_class.nodes.extend(child_class.nodes);
            root_class.parents.extend(child_class.parents);
        }

        self.worklist.push(root);
        root
    }

    /// Restores the hashcons and congruence invariants across all merged classes.
    pub fn rebuild(&mut self) {
        while !self.worklist.is_empty() {
            let mut todo = BTreeSet::new();
            while let Some(id) = self.worklist.pop() {
                todo.insert(self.uf.find(id));
            }
            for id in todo {
                self.repair(id);
            }
        }
    }

    fn repair(&mut self, id: EClassId) {
        let root = self.uf.find(id);
        let Some(cls) = self.classes.get_mut(&root) else {
            return;
        };
        let parents = core::mem::take(&mut cls.parents);

        for &(p_node, _) in &parents {
            let canon_p = self.canonicalize_enode(p_node);
            if p_node != canon_p {
                self.hashcons.remove(&p_node);
            }
        }

        let mut new_parents: BTreeMap<ENode, EClassId> = BTreeMap::new();
        for (p_node, p_class) in parents {
            let canon_p = self.canonicalize_enode(p_node);
            let canon_class = self.uf.find(p_class);

            if p_node != canon_p
                && let Some(cls) = self.classes.get_mut(&canon_class)
            {
                cls.nodes.remove(&p_node);
                cls.nodes.insert(canon_p);
            }

            let mut target = canon_class;
            if let Some(&existing_hc) = self.hashcons.get(&canon_p) {
                let existing_canon = self.uf.find(existing_hc);
                if existing_canon != target {
                    target = self.union(target, existing_canon);
                }
            }
            if let Some(&existing_np) = new_parents.get(&canon_p) {
                let existing_canon = self.uf.find(existing_np);
                if existing_canon != target {
                    target = self.union(target, existing_canon);
                }
            }

            self.hashcons.insert(canon_p, target);
            new_parents.insert(canon_p, target);
        }

        let final_root = self.uf.find(root);
        if let Some(cls) = self.classes.get_mut(&final_root) {
            for (p_node, p_class) in new_parents {
                let canon_class = self.uf.find(p_class);
                cls.parents.insert((p_node, canon_class));
            }
        }
    }

    /// Runs fuel-bounded equality saturation using all sound algebraic rewrite
    /// rules until a fixed point is reached or fuel is exhausted.
    pub fn saturate(&mut self) -> EGraphStats {
        let mut stats = EGraphStats {
            enodes_created: self.enodes_created,
            eclasses_merged: self.eclasses_merged,
            fuel_exhausted: self.fuel_exhausted,
            ..EGraphStats::default()
        };

        if self.fuel_exhausted {
            return stats;
        }
        if self.config.max_iters == 0 {
            if !self.hashcons.is_empty() {
                self.fuel_exhausted = true;
                stats.fuel_exhausted = true;
            }
            return stats;
        }

        let mut reached_fixpoint = false;
        for _ in 0..self.config.max_iters {
            stats.iterations += 1;
            let prev_merges = self.eclasses_merged;
            let prev_enodes = self.enodes_created;

            let actions = self.collect_rewrites();
            let applied = self.apply_rewrites(actions);
            stats.rewrites_applied += applied;
            self.rebuild();

            if self.fuel_exhausted {
                break;
            }
            if self.eclasses_merged == prev_merges && self.enodes_created == prev_enodes {
                reached_fixpoint = true;
                break;
            }
        }

        if !reached_fixpoint && !self.fuel_exhausted {
            self.fuel_exhausted = true;
        }

        stats.enodes_created = self.enodes_created;
        stats.eclasses_merged = self.eclasses_merged;
        stats.fuel_exhausted = self.fuel_exhausted;
        stats
    }

    fn collect_rewrites(&self) -> Vec<RewriteAction> {
        let mut const_ints: BTreeMap<EClassId, i64> = BTreeMap::new();
        let mut const_bools: BTreeMap<EClassId, bool> = BTreeMap::new();

        for (&cid, cls) in &self.classes {
            for &enode in &cls.nodes {
                match enode {
                    ENode::ConstInt(v) => {
                        const_ints.entry(cid).or_insert(v);
                    }
                    ENode::ConstBool(b) => {
                        const_bools.entry(cid).or_insert(b);
                    }
                    _ => {}
                }
            }
        }

        let mut actions = Vec::new();
        for (&cid, cls) in &self.classes {
            for &enode in &cls.nodes {
                self.collect_enode_rewrites(
                    cid,
                    enode,
                    &const_ints,
                    &const_bools,
                    &mut actions,
                );
            }
        }
        actions
    }

    fn collect_enode_rewrites(
        &self,
        cid: EClassId,
        enode: ENode,
        const_ints: &BTreeMap<EClassId, i64>,
        const_bools: &BTreeMap<EClassId, bool>,
        actions: &mut Vec<RewriteAction>,
    ) {
        // 1. Constant folding inside E-classes.
        if let Some(folded) = try_fold_enode(enode, const_ints, const_bools) {
            actions.push(RewriteAction::AddAndUnion(cid, folded));
        }

        // 2. Commutativity.
        match enode {
            ENode::Add(a, b) if a != b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::Add(b, a)));
            }
            ENode::Mul(a, b) if a != b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::Mul(b, a)));
            }
            ENode::And(a, b) if a != b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::And(b, a)));
            }
            ENode::Or(a, b) if a != b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::Or(b, a)));
            }
            ENode::Xor(a, b) if a != b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::Xor(b, a)));
            }
            ENode::Eq(a, b) if a != b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::Eq(b, a)));
            }
            ENode::Ne(a, b) if a != b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::Ne(b, a)));
            }
            _ => {}
        }

        // 3. Associativity for Add, Mul, And, Or, Xor.
        if let Some((op, a, b)) = assoc_binop(enode) {
            if let Some(left_cls) = self.classes.get(&a) {
                for &inner in &left_cls.nodes {
                    if let Some((inner_op, x, y)) = assoc_binop(inner)
                        && inner_op == op
                    {
                        actions.push(RewriteAction::AddAssoc {
                            target: cid,
                            op,
                            inner_a: y,
                            inner_b: b,
                            outer_other: x,
                            inner_on_left: false,
                        });
                    }
                }
            }
            if let Some(right_cls) = self.classes.get(&b) {
                for &inner in &right_cls.nodes {
                    if let Some((inner_op, y, z)) = assoc_binop(inner)
                        && inner_op == op
                    {
                        actions.push(RewriteAction::AddAssoc {
                            target: cid,
                            op,
                            inner_a: a,
                            inner_b: y,
                            outer_other: z,
                            inner_on_left: true,
                        });
                    }
                }
            }
        }

        // 4. Identity, absorbing elements, factoring, strength reduction, and division cancellation.
        match enode {
            ENode::Add(a, b) => {
                if const_ints.get(&b) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
                if const_ints.get(&a) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, b));
                }
                if a == b {
                    actions.push(RewriteAction::AddConstAndBinOp {
                        target: cid,
                        const_val: 2,
                        lhs: a,
                        op: BinOpKind::Mul,
                    });
                }
                // Factoring: (x * c1) + (x * c2) -> x * (c1 + c2)
                if let (Some(cls_a), Some(cls_b)) = (self.classes.get(&a), self.classes.get(&b)) {
                    for &na in &cls_a.nodes {
                        if let ENode::Mul(x1, y1) = na
                            && let Some(&c1) = const_ints.get(&y1)
                        {
                            for &nb in &cls_b.nodes {
                                if let ENode::Mul(x2, y2) = nb
                                    && x1 == x2
                                    && let Some(&c2) = const_ints.get(&y2)
                                {
                                    actions.push(RewriteAction::AddConstAndBinOp {
                                        target: cid,
                                        const_val: c1.wrapping_add(c2),
                                        lhs: x1,
                                        op: BinOpKind::Mul,
                                    });
                                }
                            }
                        }
                    }
                }
            }
            ENode::Sub(a, b) => {
                if const_ints.get(&b) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
                if a == b {
                    actions.push(RewriteAction::AddAndUnion(cid, ENode::ConstInt(0)));
                }
                // Factoring: (x * c1) - (x * c2) -> x * (c1 - c2)
                if let (Some(cls_a), Some(cls_b)) = (self.classes.get(&a), self.classes.get(&b)) {
                    for &na in &cls_a.nodes {
                        if let ENode::Mul(x1, y1) = na
                            && let Some(&c1) = const_ints.get(&y1)
                        {
                            for &nb in &cls_b.nodes {
                                if let ENode::Mul(x2, y2) = nb
                                    && x1 == x2
                                    && let Some(&c2) = const_ints.get(&y2)
                                {
                                    actions.push(RewriteAction::AddConstAndBinOp {
                                        target: cid,
                                        const_val: c1.wrapping_sub(c2),
                                        lhs: x1,
                                        op: BinOpKind::Mul,
                                    });
                                }
                            }
                        }
                    }
                }
            }
            ENode::Mul(a, b) => {
                if const_ints.get(&b) == Some(&1) {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
                if const_ints.get(&a) == Some(&1) {
                    actions.push(RewriteAction::UnionExisting(cid, b));
                }
                if const_ints.get(&b) == Some(&0) || const_ints.get(&a) == Some(&0) {
                    actions.push(RewriteAction::AddAndUnion(cid, ENode::ConstInt(0)));
                }
                // Power-of-2 strength reduction: x * 2^k -> x << k for 1 <= k <= 62
                if let Some(&c) = const_ints.get(&b)
                    && let Some(shift) = power_of_two_shift(c)
                {
                    actions.push(RewriteAction::AddConstAndBinOp {
                        target: cid,
                        const_val: shift,
                        lhs: a,
                        op: BinOpKind::Shl,
                    });
                }
                if let Some(&c) = const_ints.get(&a)
                    && let Some(shift) = power_of_two_shift(c)
                {
                    actions.push(RewriteAction::AddConstAndBinOp {
                        target: cid,
                        const_val: shift,
                        lhs: b,
                        op: BinOpKind::Shl,
                    });
                }
            }
            ENode::SDiv(a, b) => {
                if let Some(&d) = const_ints.get(&b)
                    && d > 0
                {
                    if d == 1 {
                        actions.push(RewriteAction::UnionExisting(cid, a));
                    }
                    if let Some(cls_a) = self.classes.get(&a) {
                        for &na in &cls_a.nodes {
                            match na {
                                ENode::Mul(x, y) => {
                                    if let Some(&c) = const_ints.get(&y)
                                        && c > 0
                                        && c % d == 0
                                    {
                                        let q = c / d;
                                        if q == 1 {
                                            actions.push(RewriteAction::UnionExisting(cid, x));
                                        } else {
                                            actions.push(RewriteAction::AddConstAndBinOp {
                                                target: cid,
                                                const_val: q,
                                                lhs: x,
                                                op: BinOpKind::Mul,
                                            });
                                        }
                                    }
                                }
                                ENode::Shl(x, k_cls) => {
                                    if let Some(&k) = const_ints.get(&k_cls)
                                        && (1..=62).contains(&k)
                                    {
                                        let factor = 1i64 << (k as u32);
                                        if factor % d == 0 {
                                            let q = factor / d;
                                            if q == 1 {
                                                actions.push(RewriteAction::UnionExisting(cid, x));
                                            } else {
                                                actions.push(RewriteAction::AddConstAndBinOp {
                                                    target: cid,
                                                    const_val: q,
                                                    lhs: x,
                                                    op: BinOpKind::Mul,
                                                });
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            ENode::And(a, b) => {
                if const_ints.get(&b) == Some(&0) || const_ints.get(&a) == Some(&0) {
                    actions.push(RewriteAction::AddAndUnion(cid, ENode::ConstInt(0)));
                }
                if const_ints.get(&b) == Some(&-1) {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
                if const_ints.get(&a) == Some(&-1) {
                    actions.push(RewriteAction::UnionExisting(cid, b));
                }
                if a == b {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
            }
            ENode::Or(a, b) => {
                if const_ints.get(&b) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
                if const_ints.get(&a) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, b));
                }
                if a == b {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
            }
            ENode::Xor(a, b) => {
                if const_ints.get(&b) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
                if const_ints.get(&a) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, b));
                }
                if a == b {
                    actions.push(RewriteAction::AddAndUnion(cid, ENode::ConstInt(0)));
                }
            }
            ENode::Shl(a, b) | ENode::AShr(a, b) | ENode::LShr(a, b) => {
                if const_ints.get(&b) == Some(&0) {
                    actions.push(RewriteAction::UnionExisting(cid, a));
                }
            }
            ENode::Neg(a) => {
                if let Some(cls_a) = self.classes.get(&a) {
                    for &na in &cls_a.nodes {
                        if let ENode::Neg(x) = na {
                            actions.push(RewriteAction::UnionExisting(cid, x));
                        }
                    }
                }
            }
            ENode::Not(a) => {
                if let Some(cls_a) = self.classes.get(&a) {
                    for &na in &cls_a.nodes {
                        if let ENode::Not(x) = na {
                            actions.push(RewriteAction::UnionExisting(cid, x));
                        }
                    }
                }
            }
            ENode::Eq(a, b) | ENode::SLe(a, b) if a == b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::ConstBool(true)));
            }
            ENode::Ne(a, b) | ENode::SLt(a, b) if a == b => {
                actions.push(RewriteAction::AddAndUnion(cid, ENode::ConstBool(false)));
            }
            _ => {}
        }
    }

    fn apply_rewrites(&mut self, actions: Vec<RewriteAction>) -> usize {
        let mut applied = 0usize;
        for action in actions {
            if self.fuel_exhausted {
                break;
            }
            match action {
                RewriteAction::UnionExisting(target, other) => {
                    if self.canonicalize(target) != self.canonicalize(other) {
                        self.union(target, other);
                        applied += 1;
                    }
                }
                RewriteAction::AddAndUnion(target, enode) => {
                    let prev_enodes = self.enodes_created;
                    let Some(new_id) = self.add(enode) else {
                        break;
                    };
                    let merged = self.canonicalize(target) != self.canonicalize(new_id);
                    if merged {
                        self.union(target, new_id);
                    }
                    if merged || self.enodes_created > prev_enodes {
                        applied += 1;
                    }
                }
                RewriteAction::AddConstAndBinOp {
                    target,
                    const_val,
                    lhs,
                    op,
                } => {
                    let prev_enodes = self.enodes_created;
                    let Some(const_id) = self.add(ENode::ConstInt(const_val)) else {
                        break;
                    };
                    let bin_node = op.build(lhs, const_id);
                    let Some(new_id) = self.add(bin_node) else {
                        break;
                    };
                    let merged = self.canonicalize(target) != self.canonicalize(new_id);
                    if merged {
                        self.union(target, new_id);
                    }
                    if merged || self.enodes_created > prev_enodes {
                        applied += 1;
                    }
                }
                RewriteAction::AddAssoc {
                    target,
                    op,
                    inner_a,
                    inner_b,
                    outer_other,
                    inner_on_left,
                } => {
                    let prev_enodes = self.enodes_created;
                    let Some(inner_id) = self.add(op.build(inner_a, inner_b)) else {
                        break;
                    };
                    let outer = if inner_on_left {
                        op.build(inner_id, outer_other)
                    } else {
                        op.build(outer_other, inner_id)
                    };
                    let Some(new_id) = self.add(outer) else {
                        break;
                    };
                    let merged = self.canonicalize(target) != self.canonicalize(new_id);
                    if merged {
                        self.union(target, new_id);
                    }
                    if merged || self.enodes_created > prev_enodes {
                        applied += 1;
                    }
                }
            }
        }
        applied
    }

    /// Computes minimum-cost representative [`ENode`] per canonical [`EClassId`]
    /// using fixed-point Bellman-Ford relaxation with deterministic [`ENode`]
    /// tie-breaking.
    #[must_use]
    pub fn extract(&mut self, cost_model: &CostModel) -> BTreeMap<EClassId, (u64, ENode)> {
        self.rebuild();
        let mut best: BTreeMap<EClassId, (u64, ENode)> = BTreeMap::new();
        let max_passes = self.classes.len().saturating_add(1);

        for _ in 0..max_passes {
            let mut changed = false;
            for (&cid, cls) in &self.classes {
                for &enode in &cls.nodes {
                    let Some(cost) = eval_enode_cost(enode, cost_model, &self.uf, &best) else {
                        continue;
                    };
                    let should_update = best
                        .get(&cid)
                        .is_none_or(|&(cur_cost, cur_node)| (cost, enode) < (cur_cost, cur_node));
                    if should_update {
                        best.insert(cid, (cost, enode));
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        best
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum BinOpKind {
    Add,
    Mul,
    And,
    Or,
    Xor,
    Shl,
}

impl BinOpKind {
    const fn build(self, a: EClassId, b: EClassId) -> ENode {
        match self {
            Self::Add => ENode::Add(a, b),
            Self::Mul => ENode::Mul(a, b),
            Self::And => ENode::And(a, b),
            Self::Or => ENode::Or(a, b),
            Self::Xor => ENode::Xor(a, b),
            Self::Shl => ENode::Shl(a, b),
        }
    }
}

enum RewriteAction {
    UnionExisting(EClassId, EClassId),
    AddAndUnion(EClassId, ENode),
    AddConstAndBinOp {
        target: EClassId,
        const_val: i64,
        lhs: EClassId,
        op: BinOpKind,
    },
    AddAssoc {
        target: EClassId,
        op: BinOpKind,
        inner_a: EClassId,
        inner_b: EClassId,
        outer_other: EClassId,
        inner_on_left: bool,
    },
}

const fn assoc_binop(enode: ENode) -> Option<(BinOpKind, EClassId, EClassId)> {
    match enode {
        ENode::Add(a, b) => Some((BinOpKind::Add, a, b)),
        ENode::Mul(a, b) => Some((BinOpKind::Mul, a, b)),
        ENode::And(a, b) => Some((BinOpKind::And, a, b)),
        ENode::Or(a, b) => Some((BinOpKind::Or, a, b)),
        ENode::Xor(a, b) => Some((BinOpKind::Xor, a, b)),
        _ => None,
    }
}

fn power_of_two_shift(c: i64) -> Option<i64> {
    if c > 1 && (c as u64).is_power_of_two() {
        let k = c.trailing_zeros();
        if (1..=62).contains(&k) {
            return Some(i64::from(k));
        }
    }
    None
}

fn try_fold_enode(
    enode: ENode,
    const_ints: &BTreeMap<EClassId, i64>,
    const_bools: &BTreeMap<EClassId, bool>,
) -> Option<ENode> {
    match enode {
        ENode::Neg(a) => {
            let v = *const_ints.get(&a)?;
            Some(ENode::ConstInt(v.wrapping_neg()))
        }
        ENode::Not(a) => {
            if let Some(&v) = const_ints.get(&a) {
                Some(ENode::ConstInt(!v))
            } else {
                let b = *const_bools.get(&a)?;
                Some(ENode::ConstBool(!b))
            }
        }
        ENode::Add(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            Some(ENode::ConstInt(l.wrapping_add(r)))
        }
        ENode::Sub(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            Some(ENode::ConstInt(l.wrapping_sub(r)))
        }
        ENode::Mul(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            Some(ENode::ConstInt(l.wrapping_mul(r)))
        }
        ENode::SDiv(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            if r == 0 {
                return None;
            }
            l.checked_div(r).map(ENode::ConstInt)
        }
        ENode::SRem(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            if r == 0 {
                return None;
            }
            l.checked_rem(r).map(ENode::ConstInt)
        }
        ENode::And(a, b) => {
            if let (Some(&l), Some(&r)) = (const_ints.get(&a), const_ints.get(&b)) {
                Some(ENode::ConstInt(l & r))
            } else {
                let (l, r) = (*const_bools.get(&a)?, *const_bools.get(&b)?);
                Some(ENode::ConstBool(l & r))
            }
        }
        ENode::Or(a, b) => {
            if let (Some(&l), Some(&r)) = (const_ints.get(&a), const_ints.get(&b)) {
                Some(ENode::ConstInt(l | r))
            } else {
                let (l, r) = (*const_bools.get(&a)?, *const_bools.get(&b)?);
                Some(ENode::ConstBool(l | r))
            }
        }
        ENode::Xor(a, b) => {
            if let (Some(&l), Some(&r)) = (const_ints.get(&a), const_ints.get(&b)) {
                Some(ENode::ConstInt(l ^ r))
            } else {
                let (l, r) = (*const_bools.get(&a)?, *const_bools.get(&b)?);
                Some(ENode::ConstBool(l ^ r))
            }
        }
        ENode::Shl(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            if (0..64).contains(&r) {
                Some(ENode::ConstInt(l.wrapping_shl(r as u32)))
            } else {
                None
            }
        }
        ENode::AShr(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            if (0..64).contains(&r) {
                Some(ENode::ConstInt(l.wrapping_shr(r as u32)))
            } else {
                None
            }
        }
        ENode::LShr(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            if (0..64).contains(&r) {
                Some(ENode::ConstInt(((l as u64).wrapping_shr(r as u32)) as i64))
            } else {
                None
            }
        }
        ENode::Eq(a, b) => {
            if let (Some(&l), Some(&r)) = (const_ints.get(&a), const_ints.get(&b)) {
                Some(ENode::ConstBool(l == r))
            } else {
                let (l, r) = (*const_bools.get(&a)?, *const_bools.get(&b)?);
                Some(ENode::ConstBool(l == r))
            }
        }
        ENode::Ne(a, b) => {
            if let (Some(&l), Some(&r)) = (const_ints.get(&a), const_ints.get(&b)) {
                Some(ENode::ConstBool(l != r))
            } else {
                let (l, r) = (*const_bools.get(&a)?, *const_bools.get(&b)?);
                Some(ENode::ConstBool(l != r))
            }
        }
        ENode::SLt(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            Some(ENode::ConstBool(l < r))
        }
        ENode::SLe(a, b) => {
            let (l, r) = (*const_ints.get(&a)?, *const_ints.get(&b)?);
            Some(ENode::ConstBool(l <= r))
        }
        ENode::ConstInt(_) | ENode::ConstBool(_) | ENode::Var(_) => None,
    }
}

fn eval_enode_cost(
    enode: ENode,
    cost_model: &CostModel,
    uf: &UnionFind,
    best: &BTreeMap<EClassId, (u64, ENode)>,
) -> Option<u64> {
    let mut total = u64::from(cost_model.node_cost(enode));
    let mut missing = false;
    enode.for_each_child(|c| {
        let root = uf.find_const(c);
        if let Some(&(child_cost, _)) = best.get(&root) {
            total = total.saturating_add(child_cost);
        } else {
            missing = true;
        }
    });
    if missing { None } else { Some(total) }
}

// ============================================================================
// UPQ SSA Integration (UpqFunctionArena / UpqModule)
// ============================================================================

/// Runs deterministic, fuel-bounded E-Graph equality saturation and cost-model
/// extraction over a single [`UpqFunctionArena`].
///
/// Fails closed if the arena fails structural validation or if fuel is
/// exhausted before a block can be lifted, leaving the arena valid and intact.
pub fn optimize_function_egraph(
    arena: &mut UpqFunctionArena,
    cfg: EGraphConfig,
) -> EGraphStats {
    if arena.nodes.is_empty() || !arena.validate() {
        return EGraphStats::default();
    }
    if cfg.max_enodes == 0 {
        return EGraphStats {
            fuel_exhausted: true,
            ..EGraphStats::default()
        };
    }

    let cost_model = CostModel::default();
    let has_blocks = !arena.block_spans.is_empty();
    let block_ranges: Vec<(usize, usize)> = if has_blocks {
        arena
            .block_spans
            .iter()
            .map(|b| {
                let start = b.node_start as usize;
                (start, start + b.node_len as usize)
            })
            .collect()
    } else {
        vec![(0, arena.nodes.len())]
    };

    let n = arena.nodes.len();
    let mut node_block = vec![usize::MAX; n];
    for (b_idx, &(start, end)) in block_ranges.iter().enumerate() {
        for slot in &mut node_block[start..end] {
            if *slot != usize::MAX {
                return EGraphStats::default();
            }
            *slot = b_idx;
        }
    }
    if node_block.contains(&usize::MAX) {
        return EGraphStats::default();
    }

    // Detect cross-block uses so exported values remain materialized in their defining block.
    let mut exported = vec![false; n];
    for (i, node) in arena.nodes.iter().enumerate() {
        let use_blk = node_block[i];
        visit_node_operands(arena, node, |op_raw| {
            if let Some(&def_blk) = node_block.get(op_raw as usize)
                && def_blk != use_blk
            {
                exported[op_raw as usize] = true;
            }
        });
    }

    let mut total_stats = EGraphStats::default();
    let mut block_plans: Vec<Option<BlockPlan>> = Vec::with_capacity(block_ranges.len());
    let mut any_improved = false;

    for &(start, end) in &block_ranges {
        let (plan_opt, blk_stats) = build_block_plan(arena, start, end, cfg, &cost_model);
        total_stats.merge(blk_stats);
        if let Some(plan) = plan_opt {
            if plan.improved_nodes > 0 {
                any_improved = true;
                total_stats.nodes_rewritten += plan.improved_nodes;
                block_plans.push(Some(plan));
            } else {
                block_plans.push(None);
            }
        } else {
            block_plans.push(None);
        }
    }

    if !any_improved {
        return total_stats;
    }

    if let Some(rebuilt) = apply_block_plans(arena, &block_ranges, &exported, &mut block_plans)
        && rebuilt.validate()
    {
        *arena = rebuilt;
        arena.spine_epoch = arena.spine_epoch.saturating_add(1);
    } else {
        total_stats.nodes_rewritten = 0;
    }

    total_stats
}

/// Runs [`optimize_function_egraph`] on every function arena in `module` and
/// returns the aggregated [`EGraphStats`].
pub fn optimize_module_egraph(module: &mut UpqModule, cfg: EGraphConfig) -> EGraphStats {
    let mut total = EGraphStats::default();
    for func in &mut module.functions {
        total.merge(optimize_function_egraph(func, cfg));
    }
    total
}

#[derive(Debug, Copy, Clone)]
struct LiftMeta {
    ty: TypeId,
    span: DebugSpan,
    zone: ZoneTag,
    is_secret: bool,
}

struct LiftCtx<'a> {
    arena: &'a UpqFunctionArena,
    eg: EGraph,
    node_to_class: BTreeMap<u32, EClassId>,
    class_meta: BTreeMap<EClassId, LiftMeta>,
    orig_costs: BTreeMap<u32, u64>,
    cost_model: &'a CostModel,
}

impl<'a> LiftCtx<'a> {
    fn new(arena: &'a UpqFunctionArena, cfg: EGraphConfig, cost_model: &'a CostModel) -> Self {
        Self {
            arena,
            eg: EGraph::new(cfg),
            node_to_class: BTreeMap::new(),
            class_meta: BTreeMap::new(),
            orig_costs: BTreeMap::new(),
            cost_model,
        }
    }

    fn lift_operand(&mut self, op_raw: u32) -> Option<(EClassId, u64)> {
        if let Some(&cid) = self.node_to_class.get(&op_raw) {
            let cost = self
                .orig_costs
                .get(&op_raw)
                .copied()
                .unwrap_or_else(|| u64::from(self.cost_model.var));
            return Some((self.eg.canonicalize(cid), cost));
        }
        if let Some(op_node) = self.arena.nodes.get(op_raw as usize) {
            if let Some(v) = const_int_value(op_node) {
                let cid = self.eg.add(ENode::ConstInt(v))?;
                return Some((cid, u64::from(self.cost_model.const_int)));
            }
            if let Some(b) = const_bool_value(op_node) {
                let cid = self.eg.add(ENode::ConstBool(b))?;
                return Some((cid, u64::from(self.cost_model.const_bool)));
            }
        }
        let cid = self.eg.add(ENode::Var(op_raw))?;
        Some((cid, u64::from(self.cost_model.var)))
    }

    fn lift_node(&mut self, idx: usize, node: &UpqNode) -> Option<(ENode, u64)> {
        let op = node.opcode()?;
        match op {
            OpCode::ConstInt => {
                let v = const_int_value(node)?;
                Some((ENode::ConstInt(v), u64::from(self.cost_model.const_int)))
            }
            OpCode::ConstBool => {
                let b = const_bool_value(node)?;
                Some((ENode::ConstBool(b), u64::from(self.cost_model.const_bool)))
            }
            OpCode::INeg | OpCode::BitNot => {
                if node.a as usize >= idx {
                    return None;
                }
                let (a_cid, a_cost) = self.lift_operand(node.a)?;
                let enode = if op == OpCode::INeg {
                    ENode::Neg(a_cid)
                } else {
                    ENode::Not(a_cid)
                };
                let cost = u64::from(self.cost_model.node_cost(enode)).saturating_add(a_cost);
                Some((enode, cost))
            }
            OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IRemS
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::Shl
            | OpCode::ShrS
            | OpCode::ShrU
            | OpCode::ICmp => {
                if node.a as usize >= idx || node.b as usize >= idx {
                    return None;
                }
                let (a_cid, a_cost) = self.lift_operand(node.a)?;
                let (b_cid, b_cost) = self.lift_operand(node.b)?;
                let enode = match op {
                    OpCode::IAdd => ENode::Add(a_cid, b_cid),
                    OpCode::ISub => ENode::Sub(a_cid, b_cid),
                    OpCode::IMul => ENode::Mul(a_cid, b_cid),
                    OpCode::IDivS => ENode::SDiv(a_cid, b_cid),
                    OpCode::IRemS => ENode::SRem(a_cid, b_cid),
                    OpCode::BitAnd => ENode::And(a_cid, b_cid),
                    OpCode::BitOr => ENode::Or(a_cid, b_cid),
                    OpCode::BitXor => ENode::Xor(a_cid, b_cid),
                    OpCode::Shl => ENode::Shl(a_cid, b_cid),
                    OpCode::ShrS => ENode::AShr(a_cid, b_cid),
                    OpCode::ShrU => ENode::LShr(a_cid, b_cid),
                    OpCode::ICmp => match CmpPred::from_u32(node.c)? {
                        CmpPred::Eq => ENode::Eq(a_cid, b_cid),
                        CmpPred::Ne => ENode::Ne(a_cid, b_cid),
                        CmpPred::LtS => ENode::SLt(a_cid, b_cid),
                        CmpPred::LeS => ENode::SLe(a_cid, b_cid),
                        _ => return None,
                    },
                    _ => return None,
                };
                let cost = u64::from(self.cost_model.node_cost(enode))
                    .saturating_add(a_cost)
                    .saturating_add(b_cost);
                Some((enode, cost))
            }
            _ => None,
        }
    }
}

struct BlockPlan {
    eg: EGraph,
    node_to_class: BTreeMap<u32, EClassId>,
    class_meta: BTreeMap<EClassId, LiftMeta>,
    best: BTreeMap<EClassId, (u64, ENode)>,
    improved_nodes: usize,
}

fn build_block_plan(
    arena: &UpqFunctionArena,
    start: usize,
    end: usize,
    cfg: EGraphConfig,
    cost_model: &CostModel,
) -> (Option<BlockPlan>, EGraphStats) {
    let mut ctx = LiftCtx::new(arena, cfg, cost_model);

    for idx in start..end {
        let node = arena.nodes[idx];
        if !is_liftable_node(&node) {
            continue;
        }
        let Some((enode, orig_cost)) = ctx.lift_node(idx, &node) else {
            if ctx.eg.is_fuel_exhausted() {
                return (
                    None,
                    EGraphStats {
                        enodes_created: ctx.eg.enodes_created,
                        eclasses_merged: ctx.eg.eclasses_merged,
                        fuel_exhausted: true,
                        ..EGraphStats::default()
                    },
                );
            }
            continue;
        };

        let Some(cid) = ctx.eg.add(enode) else {
            return (
                None,
                EGraphStats {
                    enodes_created: ctx.eg.enodes_created,
                    eclasses_merged: ctx.eg.eclasses_merged,
                    fuel_exhausted: true,
                    ..EGraphStats::default()
                },
            );
        };

        ctx.node_to_class.insert(idx as u32, cid);
        ctx.orig_costs.insert(idx as u32, orig_cost);
        ctx.class_meta.entry(cid).or_insert(LiftMeta {
            ty: arena.types[idx],
            span: arena.debug_spans[idx],
            zone: node.meta_decoded().zone(),
            is_secret: (node.flags & NodeFlags::IS_CT_SECRET) != 0,
        });
    }

    if ctx.node_to_class.is_empty() {
        return (None, EGraphStats::default());
    }

    let sat_stats = ctx.eg.saturate();
    let best = ctx.eg.extract(cost_model);

    let mut canon_meta: BTreeMap<EClassId, LiftMeta> = BTreeMap::new();
    for (raw_cid, meta) in ctx.class_meta {
        let canon = ctx.eg.canonicalize(raw_cid);
        canon_meta.entry(canon).or_insert(meta);
    }

    let mut improved_nodes = 0usize;
    for (&node_idx, &raw_cid) in &ctx.node_to_class {
        let canon = ctx.eg.canonicalize(raw_cid);
        if let (Some(&(best_cost, _)), Some(&orig_cost)) =
            (best.get(&canon), ctx.orig_costs.get(&node_idx))
            && best_cost < orig_cost
        {
            improved_nodes += 1;
        }
    }

    (
        Some(BlockPlan {
            eg: ctx.eg,
            node_to_class: ctx.node_to_class,
            class_meta: canon_meta,
            best,
            improved_nodes,
        }),
        sat_stats,
    )
}

fn is_liftable_node(node: &UpqNode) -> bool {
    let pinned = NodeFlags::IS_CFG_PINNED
        | NodeFlags::HAS_PROOF_OBL
        | NodeFlags::HAS_UNWIND_EDGE
        | NodeFlags::HAS_COV_HOOK;
    if (node.flags & pinned) != 0 {
        return false;
    }
    let Some(op) = node.opcode() else {
        return false;
    };
    let enc = node.meta_decoded().operand_enc();
    match op {
        OpCode::ConstInt | OpCode::ConstBool => {
            matches!(enc, OperandEnc::Imm64 | OperandEnc::Inline3)
        }
        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IRemS
        | OpCode::INeg
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::BitNot
        | OpCode::Shl
        | OpCode::ShrS
        | OpCode::ShrU => enc == OperandEnc::Inline3,
        OpCode::ICmp => {
            enc == OperandEnc::Inline3
                && matches!(
                    CmpPred::from_u32(node.c),
                    Some(CmpPred::Eq | CmpPred::Ne | CmpPred::LtS | CmpPred::LeS)
                )
        }
        _ => false,
    }
}

struct RebuildState {
    arena: UpqFunctionArena,
    is_copied_orig: Vec<bool>,
    old_to_new: Vec<u32>,
}

impl RebuildState {
    fn new(orig: &UpqFunctionArena) -> Self {
        let mut arena = UpqFunctionArena::new(orig.fn_def_id, orig.spine_epoch);
        arena.ext_operands = orig.ext_operands.clone();
        Self {
            arena,
            is_copied_orig: Vec::with_capacity(orig.nodes.len()),
            old_to_new: vec![NodeId::NONE.raw(); orig.nodes.len()],
        }
    }

    fn emit_copied(&mut self, orig_idx: usize, orig: &UpqFunctionArena) -> u32 {
        let new_id = self
            .arena
            .push_node(
                orig.nodes[orig_idx],
                orig.types[orig_idx],
                orig.debug_spans[orig_idx],
            )
            .raw();
        self.is_copied_orig.push(true);
        self.old_to_new[orig_idx] = new_id;
        new_id
    }

    fn emit_fresh(&mut self, node: UpqNode, ty: TypeId, span: DebugSpan) -> u32 {
        let new_id = self.arena.push_node(node, ty, span).raw();
        self.is_copied_orig.push(false);
        new_id
    }
}

struct BlockMaterializer<'a> {
    orig: &'a UpqFunctionArena,
    plan: &'a mut BlockPlan,
    state: &'a mut RebuildState,
    mat_cache: BTreeMap<EClassId, u32>,
    visiting: BTreeSet<EClassId>,
    blk_start: usize,
    blk_end: usize,
}

impl<'a> BlockMaterializer<'a> {
    fn new(
        orig: &'a UpqFunctionArena,
        plan: &'a mut BlockPlan,
        state: &'a mut RebuildState,
        blk_start: usize,
        blk_end: usize,
    ) -> Self {
        Self {
            orig,
            plan,
            state,
            mat_cache: BTreeMap::new(),
            visiting: BTreeSet::new(),
            blk_start,
            blk_end,
        }
    }

    fn materialize_operands(&mut self, node: &UpqNode) -> Option<()> {
        let mut ops = Vec::new();
        visit_node_operands(self.orig, node, |op_raw| ops.push(op_raw));
        for op_raw in ops {
            let op_idx = op_raw as usize;
            if op_idx >= self.blk_start
                && op_idx < self.blk_end
                && self.state.old_to_new[op_idx] == NodeId::NONE.raw()
                && let Some(&raw_cid) = self.plan.node_to_class.get(&op_raw)
            {
                let new_id = self.materialize_class(raw_cid)?;
                self.state.old_to_new[op_idx] = new_id;
            }
        }
        Some(())
    }

    fn materialize_class(&mut self, raw_cid: EClassId) -> Option<u32> {
        let cid = self.plan.eg.canonicalize(raw_cid);
        if let Some(&cached) = self.mat_cache.get(&cid) {
            return Some(cached);
        }
        if !self.visiting.insert(cid) {
            return None;
        }

        let (_, enode) = *self.plan.best.get(&cid)?;
        let meta = self.plan.class_meta.get(&cid).copied().unwrap_or(LiftMeta {
            ty: TY_I64,
            span: DebugSpan::DUMMY,
            zone: ZoneTag::ZoneA,
            is_secret: false,
        });

        let new_id = match enode {
            ENode::Var(orig_raw) => {
                let mapped = *self.state.old_to_new.get(orig_raw as usize)?;
                if mapped != NodeId::NONE.raw() {
                    mapped
                } else if let Some(&dep_cid) = self.plan.node_to_class.get(&orig_raw) {
                    let dep_new = self.materialize_class(dep_cid)?;
                    self.state.old_to_new[orig_raw as usize] = dep_new;
                    dep_new
                } else {
                    self.visiting.remove(&cid);
                    return None;
                }
            }
            ENode::ConstInt(v) => {
                let ty = if meta.ty == TY_BOOL { TY_I64 } else { meta.ty };
                let node = make_const_int(meta.zone, meta.is_secret, v);
                self.state.emit_fresh(node, ty, meta.span)
            }
            ENode::ConstBool(b) => {
                let node = make_const_bool(meta.zone, meta.is_secret, b);
                self.state.emit_fresh(node, TY_BOOL, meta.span)
            }
            ENode::Neg(a) | ENode::Not(a) => {
                let new_a = self.materialize_class(a)?;
                let op = if matches!(enode, ENode::Neg(_)) {
                    OpCode::INeg
                } else {
                    OpCode::BitNot
                };
                let node = make_inline_op(op, meta.zone, meta.is_secret, true, new_a, 0, 0);
                self.state.emit_fresh(node, meta.ty, meta.span)
            }
            ENode::Add(a, b)
            | ENode::Sub(a, b)
            | ENode::Mul(a, b)
            | ENode::SDiv(a, b)
            | ENode::SRem(a, b)
            | ENode::And(a, b)
            | ENode::Or(a, b)
            | ENode::Xor(a, b)
            | ENode::Shl(a, b)
            | ENode::AShr(a, b)
            | ENode::LShr(a, b) => {
                let new_a = self.materialize_class(a)?;
                let new_b = self.materialize_class(b)?;
                let (op, pure) = match enode {
                    ENode::Add(_, _) => (OpCode::IAdd, true),
                    ENode::Sub(_, _) => (OpCode::ISub, true),
                    ENode::Mul(_, _) => (OpCode::IMul, true),
                    ENode::SDiv(_, _) => (OpCode::IDivS, false),
                    ENode::SRem(_, _) => (OpCode::IRemS, false),
                    ENode::And(_, _) => (OpCode::BitAnd, true),
                    ENode::Or(_, _) => (OpCode::BitOr, true),
                    ENode::Xor(_, _) => (OpCode::BitXor, true),
                    ENode::Shl(_, _) => (OpCode::Shl, true),
                    ENode::AShr(_, _) => (OpCode::ShrS, true),
                    ENode::LShr(_, _) => (OpCode::ShrU, true),
                    _ => return None,
                };
                let ty = if !matches!(
                    enode,
                    ENode::And(_, _) | ENode::Or(_, _) | ENode::Xor(_, _)
                ) && meta.ty == TY_BOOL
                {
                    TY_I64
                } else {
                    meta.ty
                };
                let node = make_inline_op(op, meta.zone, meta.is_secret, pure, new_a, new_b, 0);
                self.state.emit_fresh(node, ty, meta.span)
            }
            ENode::Eq(a, b) | ENode::Ne(a, b) | ENode::SLt(a, b) | ENode::SLe(a, b) => {
                let new_a = self.materialize_class(a)?;
                let new_b = self.materialize_class(b)?;
                let pred = match enode {
                    ENode::Eq(_, _) => CmpPred::Eq,
                    ENode::Ne(_, _) => CmpPred::Ne,
                    ENode::SLt(_, _) => CmpPred::LtS,
                    ENode::SLe(_, _) => CmpPred::LeS,
                    _ => return None,
                };
                let node = make_inline_op(
                    OpCode::ICmp,
                    meta.zone,
                    meta.is_secret,
                    true,
                    new_a,
                    new_b,
                    pred.as_u32(),
                );
                self.state.emit_fresh(node, TY_BOOL, meta.span)
            }
        };

        self.visiting.remove(&cid);
        self.mat_cache.insert(cid, new_id);
        Some(new_id)
    }
}

fn apply_block_plans(
    orig: &UpqFunctionArena,
    block_ranges: &[(usize, usize)],
    exported: &[bool],
    block_plans: &mut [Option<BlockPlan>],
) -> Option<UpqFunctionArena> {
    let mut state = RebuildState::new(orig);
    let has_blocks = !orig.block_spans.is_empty();

    for (b_idx, &(start, end)) in block_ranges.iter().enumerate() {
        let new_start = u32::try_from(state.arena.nodes.len()).ok()?;

        if let Some(plan) = block_plans[b_idx].as_mut() {
            let mut mat = BlockMaterializer::new(orig, plan, &mut state, start, end);
            let mut block_has_terminator = false;

            for idx in start..end {
                let node = orig.nodes[idx];
                let is_term = node.opcode().is_some_and(OpCode::is_terminator);

                if is_term {
                    block_has_terminator = true;
                    for exp_idx in start..idx {
                        if exported[exp_idx]
                            && mat.state.old_to_new[exp_idx] == NodeId::NONE.raw()
                            && let Some(&raw_cid) = mat.plan.node_to_class.get(&(exp_idx as u32))
                        {
                            let new_id = mat.materialize_class(raw_cid)?;
                            mat.state.old_to_new[exp_idx] = new_id;
                        }
                    }
                    mat.materialize_operands(&node)?;
                    mat.state.emit_copied(idx, orig);
                } else if !mat.plan.node_to_class.contains_key(&(idx as u32)) {
                    mat.materialize_operands(&node)?;
                    mat.state.emit_copied(idx, orig);
                } else if matches!(node.opcode(), Some(OpCode::IDivS | OpCode::IRemS)) {
                    let raw_cid = mat.plan.node_to_class[&(idx as u32)];
                    let canon = mat.plan.eg.canonicalize(raw_cid);
                    let still_trapping = matches!(
                        mat.plan.best.get(&canon).map(|&(_, e)| e),
                        Some(ENode::SDiv(_, _) | ENode::SRem(_, _))
                    );
                    if still_trapping {
                        let new_id = mat.materialize_class(raw_cid)?;
                        mat.state.old_to_new[idx] = new_id;
                    }
                }
            }

            if !block_has_terminator {
                for exp_idx in start..end {
                    if exported[exp_idx]
                        && mat.state.old_to_new[exp_idx] == NodeId::NONE.raw()
                        && let Some(&raw_cid) = mat.plan.node_to_class.get(&(exp_idx as u32))
                    {
                        let new_id = mat.materialize_class(raw_cid)?;
                        mat.state.old_to_new[exp_idx] = new_id;
                    }
                }
                if end > start {
                    let last = end - 1;
                    if mat.state.old_to_new[last] == NodeId::NONE.raw()
                        && let Some(&raw_cid) = mat.plan.node_to_class.get(&(last as u32))
                    {
                        let new_id = mat.materialize_class(raw_cid)?;
                        mat.state.old_to_new[last] = new_id;
                    }
                }
            }
        } else {
            for idx in start..end {
                state.emit_copied(idx, orig);
            }
        }

        if has_blocks {
            let new_end = u32::try_from(state.arena.nodes.len()).ok()?;
            let mut blk = orig.block_spans[b_idx];
            blk.node_start = new_start;
            blk.node_len = new_end - new_start;
            state.arena.push_block(blk);
        }
    }

    rewrite_copied_operands(&mut state.arena, &state.is_copied_orig, &state.old_to_new);
    remap_sparse_tables(orig, &mut state.arena, &state.old_to_new);

    Some(state.arena)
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

fn make_const_int(zone: ZoneTag, is_secret: bool, val: i64) -> UpqNode {
    let mut flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    if is_secret {
        flags = flags.with(NodeFlags::IS_CT_SECRET);
    }
    UpqNode::with_imm64(
        OpCode::ConstInt,
        zone,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        flags,
        val as u64,
        0,
    )
}

fn make_const_bool(zone: ZoneTag, is_secret: bool, val: bool) -> UpqNode {
    let mut flags = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
    if is_secret {
        flags = flags.with(NodeFlags::IS_CT_SECRET);
    }
    UpqNode::new(
        OpCode::ConstBool,
        NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        ),
        flags,
        u32::from(val),
        0,
        0,
    )
}

fn make_inline_op(
    op: OpCode,
    zone: ZoneTag,
    is_secret: bool,
    pure: bool,
    a: u32,
    b: u32,
    c: u32,
) -> UpqNode {
    let mut flags = NodeFlags::EMPTY;
    if pure {
        flags = flags.with(NodeFlags::IS_PURE);
    }
    if is_secret {
        flags = flags.with(NodeFlags::IS_CT_SECRET);
    }
    UpqNode::new(
        op,
        NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        ),
        flags,
        a,
        b,
        c,
    )
}

fn remap_raw(raw: u32, old_to_new: &[u32]) -> u32 {
    if raw == NodeId::NONE.raw() {
        return raw;
    }
    match old_to_new.get(raw as usize).copied() {
        Some(mapped) if mapped != NodeId::NONE.raw() => mapped,
        _ => raw,
    }
}

fn rewrite_copied_operands(
    arena: &mut UpqFunctionArena,
    is_copied_orig: &[bool],
    old_to_new: &[u32],
) {
    let mut ext_all_slots: Vec<(u32, u32)> = Vec::new();
    let mut ext_phi_slots: Vec<(u32, u32)> = Vec::new();

    for (idx, node) in arena.nodes.iter_mut().enumerate() {
        if !is_copied_orig[idx] {
            continue;
        }
        let Some(op) = node.opcode() else {
            continue;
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
                node.a = remap_raw(node.a, old_to_new);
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
                node.a = remap_raw(node.a, old_to_new);
                node.b = remap_raw(node.b, old_to_new);
            }

            OpCode::Select
            | OpCode::CtSelect
            | OpCode::MemCopy
            | OpCode::ReuseConstruct
            | OpCode::SliceSet => {
                node.a = remap_raw(node.a, old_to_new);
                node.b = remap_raw(node.b, old_to_new);
                node.c = remap_raw(node.c, old_to_new);
            }

            OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
                if enc == OperandEnc::ExtSlice {
                    if node.c > 0 {
                        ext_all_slots.push((node.b, node.c));
                    }
                } else {
                    node.b = remap_raw(node.b, old_to_new);
                    node.c = remap_raw(node.c, old_to_new);
                }
            }

            OpCode::CallIndirect => {
                node.a = remap_raw(node.a, old_to_new);
                if enc == OperandEnc::ExtSlice {
                    if node.c > 0 {
                        ext_all_slots.push((node.b, node.c));
                    }
                } else {
                    node.b = remap_raw(node.b, old_to_new);
                    node.c = remap_raw(node.c, old_to_new);
                }
            }

            OpCode::Phi => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_phi_slots.push((node.a, node.b));
                    }
                } else {
                    node.a = remap_raw(node.a, old_to_new);
                    node.b = remap_raw(node.b, old_to_new);
                    node.c = remap_raw(node.c, old_to_new);
                }
            }

            OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_all_slots.push((node.a, node.b));
                    }
                } else {
                    node.a = remap_raw(node.a, old_to_new);
                    node.b = remap_raw(node.b, old_to_new);
                    node.c = remap_raw(node.c, old_to_new);
                }
            }

            OpCode::EnumNew => {
                if enc == OperandEnc::ExtSlice {
                    if node.b > 0 {
                        ext_all_slots.push((node.a, node.b));
                    }
                } else {
                    node.b = remap_raw(node.b, old_to_new);
                }
            }
        }
    }

    for (off, len) in ext_all_slots {
        let start = off as usize;
        if let Some(end) = start.checked_add(len as usize)
            && let Some(slice) = arena.ext_operands.get_mut(start..end)
        {
            for slot in slice {
                *slot = remap_raw(*slot, old_to_new);
            }
        }
    }

    for (off, len) in ext_phi_slots {
        let start = off as usize;
        if let Some(end) = start.checked_add(len as usize)
            && let Some(slice) = arena.ext_operands.get_mut(start..end)
        {
            let mut idx = 1usize;
            while idx < slice.len() {
                slice[idx] = remap_raw(slice[idx], old_to_new);
                idx = idx.saturating_add(2);
            }
        }
    }
}

fn remap_sparse_tables(
    orig: &UpqFunctionArena,
    rebuilt: &mut UpqFunctionArena,
    old_to_new: &[u32],
) {
    for &(mut w) in &orig.quant_weights {
        let mapped = remap_raw(w.node.raw(), old_to_new);
        if mapped != NodeId::NONE.raw() {
            w.node = NodeId(mapped);
            rebuilt.quant_weights.push(w);
        }
    }
    for &(mut r) in &orig.res_cons {
        let mapped = remap_raw(r.node.raw(), old_to_new);
        if mapped != NodeId::NONE.raw() {
            r.node = NodeId(mapped);
            rebuilt.res_cons.push(r);
        }
    }
    for &(mut p) in &orig.proof_obls {
        let mapped = remap_raw(p.node.raw(), old_to_new);
        if mapped != NodeId::NONE.raw() {
            p.node = NodeId(mapped);
            rebuilt.proof_obls.push(p);
        }
    }
    for &(mut u) in &orig.unwind_edges {
        let mapped = remap_raw(u.node.raw(), old_to_new);
        if mapped != NodeId::NONE.raw() {
            u.node = NodeId(mapped);
            if u.handler_node.is_some() {
                u.handler_node = NodeId(remap_raw(u.handler_node.raw(), old_to_new));
            }
            rebuilt.unwind_edges.push(u);
        }
    }
    for &(mut c) in &orig.cov_hooks {
        let mapped = remap_raw(c.node.raw(), old_to_new);
        if mapped != NodeId::NONE.raw() {
            c.node = NodeId(mapped);
            rebuilt.cov_hooks.push(c);
        }
    }
}

fn visit_node_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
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
                    let mut idx = 1usize;
                    while idx < slice.len() {
                        visit(slice[idx]);
                        idx = idx.saturating_add(2);
                    }
                }
            } else {
                visit(node.a);
                visit(node.b);
                visit(node.c);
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
    use crate::module::{CfgBuilder, TY_UNIT};

    fn emit_param(builder: &mut CfgBuilder, index: u32) -> NodeId {
        builder.emit(
            UpqNode::new(
                OpCode::Param,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                index,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_const_int(builder: &mut CfgBuilder, val: i64) -> NodeId {
        builder.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                val as u64,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_binop(builder: &mut CfgBuilder, op: OpCode, a: NodeId, b: NodeId) -> NodeId {
        let flags = if op.is_pure() {
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
        } else {
            NodeFlags::EMPTY
        };
        builder.emit(
            UpqNode::new(
                op,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Unrestricted,
                    OperandEnc::Inline3,
                ),
                flags,
                a.raw(),
                b.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_return(builder: &mut CfgBuilder, val: NodeId) -> NodeId {
        builder.emit(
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
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        )
    }

    #[test]
    fn congruence_closure_merges_parent_enodes() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let a = eg.add(ENode::Var(0)).expect("add a");
        let b = eg.add(ENode::Var(1)).expect("add b");
        let c = eg.add(ENode::Var(2)).expect("add c");
        let add_ac = eg.add(ENode::Add(a, c)).expect("add a+c");
        let add_bc = eg.add(ENode::Add(b, c)).expect("add b+c");
        assert!(!eg.equiv(add_ac, add_bc));

        eg.union(a, b);
        eg.rebuild();

        assert!(eg.equiv(a, b));
        assert!(eg.equiv(add_ac, add_bc));
    }

    #[test]
    fn phase_ordering_factoring_strength_reduction_and_div_cancel() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let a = eg.add(ENode::Var(0)).expect("var a");
        let two = eg.add(ENode::ConstInt(2)).expect("const 2");
        let four = eg.add(ENode::ConstInt(4)).expect("const 4");
        let mul1 = eg.add(ENode::Mul(a, two)).expect("a * 2");
        let mul2 = eg.add(ENode::Mul(a, two)).expect("a * 2");
        let sum = eg.add(ENode::Add(mul1, mul2)).expect("a*2 + a*2");
        let div = eg.add(ENode::SDiv(sum, four)).expect("(a*2 + a*2) / 4");

        let stats = eg.saturate();
        assert!(!stats.fuel_exhausted);
        assert!(eg.equiv(div, a));

        let best = eg.extract(&CostModel::default());
        let sum_root = eg.canonicalize(sum);
        let div_root = eg.canonicalize(div);

        // (a * 2 + a * 2) extracts to (a << 2) with cost 4.
        let (sum_cost, sum_node) = best[&sum_root];
        assert_eq!(sum_cost, 4);
        assert!(matches!(sum_node, ENode::Shl(_, _)));

        // (a * 2 + a * 2) / 4 extracts directly to Var(0) with cost 1.
        assert_eq!(best[&div_root], (1, ENode::Var(0)));
    }

    #[test]
    fn identity_x_sub_x_equals_zero() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let x = eg.add(ENode::Var(7)).expect("var x");
        let sub = eg.add(ENode::Sub(x, x)).expect("x - x");

        let stats = eg.saturate();
        assert!(!stats.fuel_exhausted);

        let best = eg.extract(&CostModel::default());
        let root = eg.canonicalize(sub);
        assert_eq!(best[&root], (1, ENode::ConstInt(0)));
    }

    #[test]
    fn associativity_folds_adjacent_constants_and_strength_reduces_pow2() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let a = eg.add(ENode::Var(0)).expect("var a");
        let c1 = eg.add(ENode::ConstInt(1)).expect("const 1");
        let c2 = eg.add(ENode::ConstInt(2)).expect("const 2");
        let c8 = eg.add(ENode::ConstInt(8)).expect("const 8");
        let inner = eg.add(ENode::Add(a, c1)).expect("a + 1");
        let outer = eg.add(ENode::Add(inner, c2)).expect("(a + 1) + 2");
        let mul8 = eg.add(ENode::Mul(a, c8)).expect("a * 8");

        let stats = eg.saturate();
        assert!(!stats.fuel_exhausted);

        let best = eg.extract(&CostModel::default());
        let outer_root = eg.canonicalize(outer);
        let (outer_cost, _) = best[&outer_root];
        // (a + 1) + 2 (cost 6) folds to a + 3 (cost 4).
        assert_eq!(outer_cost, 4);

        let mul8_root = eg.canonicalize(mul8);
        let (mul8_cost, mul8_node) = best[&mul8_root];
        assert_eq!(mul8_cost, 4);
        assert!(matches!(mul8_node, ENode::Shl(_, _)));
    }

    #[test]
    fn fuel_exhaustion_is_fail_closed() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);
        let a = emit_param(&mut builder, 0);
        let c2 = emit_const_int(&mut builder, 2);
        let m1 = emit_binop(&mut builder, OpCode::IMul, a, c2);
        let m2 = emit_binop(&mut builder, OpCode::IMul, a, c2);
        let sum = emit_binop(&mut builder, OpCode::IAdd, m1, m2);
        emit_return(&mut builder, sum);

        let mut arena = builder.finish(10, 1);
        let snapshot = arena.clone();

        // Tight max_enodes cannot lift all nodes: must fail closed and leave arena untouched.
        let stats = optimize_function_egraph(
            &mut arena,
            EGraphConfig {
                max_enodes: 2,
                max_iters: 4,
            },
        );
        assert!(stats.fuel_exhausted);
        assert_eq!(stats.nodes_rewritten, 0);
        assert_eq!(arena, snapshot);
        assert!(arena.validate());
    }

    #[test]
    fn upq_function_arena_roundtrip_simplifies_factoring_and_div() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);
        let a = emit_param(&mut builder, 0);
        let c2 = emit_const_int(&mut builder, 2);
        let c4 = emit_const_int(&mut builder, 4);
        let m1 = emit_binop(&mut builder, OpCode::IMul, a, c2);
        let m2 = emit_binop(&mut builder, OpCode::IMul, a, c2);
        let sum = emit_binop(&mut builder, OpCode::IAdd, m1, m2);
        let div = emit_binop(&mut builder, OpCode::IDivS, sum, c4);
        emit_return(&mut builder, div);

        let mut arena = builder.finish(42, 1);
        assert!(arena.validate());

        let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
        assert!(arena.validate());
        assert!(!stats.fuel_exhausted);
        assert!(stats.nodes_rewritten > 0);
        assert_eq!(arena.spine_epoch, 2);

        // Return must directly reference Param(0).
        let ret = arena.nodes.last().expect("return node");
        assert_eq!(ret.opcode(), Some(OpCode::Return));
        let ret_target = arena.nodes[ret.a as usize];
        assert_eq!(ret_target.opcode(), Some(OpCode::Param));
    }

    #[test]
    fn upq_module_egraph_optimizes_all_functions() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);
        let x = emit_param(&mut builder, 0);
        let diff = emit_binop(&mut builder, OpCode::ISub, x, x);
        emit_return(&mut builder, diff);
        let arena = builder.finish(1, 1);

        let mut module = UpqModule::new("egraph_test");
        module.intern_default_types();
        module.functions.push(arena);

        let stats = optimize_module_egraph(&mut module, EGraphConfig::default());
        assert!(!stats.fuel_exhausted);
        assert!(stats.nodes_rewritten > 0);

        let func = &module.functions[0];
        assert!(func.validate());
        let ret = func.nodes.last().expect("return node");
        assert_eq!(ret.opcode(), Some(OpCode::Return));
        let ret_val = func.nodes[ret.a as usize];
        assert_eq!(const_int_value(&ret_val), Some(0));
    }
}
