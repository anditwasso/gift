// SPDX-License-Identifier: MPL-2.0
// @spec(OPT-EGRAPH-SATURATION)
#![forbid(unsafe_code)]

//! Deterministic E-Graph Equality Saturation Optimizer for Zone A Pure Expressions
//! (`p1_egraph_optimizer`).
//!
//! Eliminates compiler phase-ordering bugs by representing exponentially many
//! equivalent pure arithmetic and bitwise expressions simultaneously inside a
//! canonical E-Graph, applying sound algebraic, constant-folding, factoring,
//! and non-negative strength-reduction rewrites to saturation, restoring
//! congruence closure after every merge, and extracting the globally
//! minimum-cost expression under an exact integer [`CostModel`].
//!
//! Architectural guarantees:
//!
//!   100% deterministic ordered collections (`BTreeMap`, `BTreeSet`, `Vec`).
//!
//!   Memory-safe (`#![forbid(unsafe_code)]`), zero floating-point arithmetic, zero panicking arithmetic.
//!
//!   Soundness-preserving rewrites: division/remainder strength reductions are
//!   strictly gated on e-classes proven non-negative from `non_neg_vars` and
//!   monotone non-negative constructors.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

// ============================================================================
// Core Expression, E-Class, and E-Node Types
// ============================================================================

/// Canonical identifier for an equivalence class in an [`EGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EClassId(pub usize);

/// Pure Zone A integer expression tree (input to and extracted output from [`EGraph`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EExpr {
    Const(i128),
    Var(String),
    Add(Box<EExpr>, Box<EExpr>),
    Sub(Box<EExpr>, Box<EExpr>),
    Mul(Box<EExpr>, Box<EExpr>),
    Div(Box<EExpr>, Box<EExpr>),
    Rem(Box<EExpr>, Box<EExpr>),
    Shl(Box<EExpr>, u32),
    Shr(Box<EExpr>, u32),
    BitAnd(Box<EExpr>, i128),
    Neg(Box<EExpr>),
}

impl EExpr {
    /// Construct a constant expression.
    pub fn c(value: i128) -> Self {
        Self::Const(value)
    }

    /// Construct a variable reference expression.
    pub fn v(name: impl Into<String>) -> Self {
        Self::Var(name.into())
    }

    /// Construct an addition expression.
    pub fn add_expr(lhs: Self, rhs: Self) -> Self {
        Self::Add(Box::new(lhs), Box::new(rhs))
    }

    /// Construct a subtraction expression.
    pub fn sub_expr(lhs: Self, rhs: Self) -> Self {
        Self::Sub(Box::new(lhs), Box::new(rhs))
    }

    /// Construct a multiplication expression.
    pub fn mul_expr(lhs: Self, rhs: Self) -> Self {
        Self::Mul(Box::new(lhs), Box::new(rhs))
    }

    /// Construct a truncated integer division expression.
    pub fn div_expr(lhs: Self, rhs: Self) -> Self {
        Self::Div(Box::new(lhs), Box::new(rhs))
    }

    /// Construct a truncated integer remainder expression.
    pub fn rem_expr(lhs: Self, rhs: Self) -> Self {
        Self::Rem(Box::new(lhs), Box::new(rhs))
    }

    /// Construct a left-shift expression by a constant shift amount.
    pub fn shl_expr(lhs: Self, shift: u32) -> Self {
        Self::Shl(Box::new(lhs), shift)
    }

    /// Construct an arithmetic right-shift expression by a constant shift amount.
    pub fn shr_expr(lhs: Self, shift: u32) -> Self {
        Self::Shr(Box::new(lhs), shift)
    }

    /// Construct a bitwise-AND expression with a constant mask.
    pub fn bit_and(lhs: Self, mask: i128) -> Self {
        Self::BitAnd(Box::new(lhs), mask)
    }

    /// Construct a unary negation expression.
    pub fn neg_expr(operand: Self) -> Self {
        Self::Neg(Box::new(operand))
    }

    /// Compute the exact integer cost of this expression tree under `model`.
    pub fn cost(&self, model: &CostModel) -> u64 {
        match self {
            Self::Const(_) => model.const_cost,
            Self::Var(_) => model.var_cost,
            Self::Add(a, b) => model
                .add_cost
                .saturating_add(a.cost(model))
                .saturating_add(b.cost(model)),
            Self::Sub(a, b) => model
                .sub_cost
                .saturating_add(a.cost(model))
                .saturating_add(b.cost(model)),
            Self::Mul(a, b) => model
                .mul_cost
                .saturating_add(a.cost(model))
                .saturating_add(b.cost(model)),
            Self::Div(a, b) => model
                .div_cost
                .saturating_add(a.cost(model))
                .saturating_add(b.cost(model)),
            Self::Rem(a, b) => model
                .rem_cost
                .saturating_add(a.cost(model))
                .saturating_add(b.cost(model)),
            Self::Shl(a, _) => model.shl_cost.saturating_add(a.cost(model)),
            Self::Shr(a, _) => model.shr_cost.saturating_add(a.cost(model)),
            Self::BitAnd(a, _) => model.bit_and_cost.saturating_add(a.cost(model)),
            Self::Neg(a) => model.neg_cost.saturating_add(a.cost(model)),
        }
    }

    /// Checked pure evaluation under a variable environment (returns `None` on
    /// missing variable, division by zero, invalid shift, or signed overflow).
    pub fn eval(&self, env: &BTreeMap<String, i128>) -> Option<i128> {
        match self {
            Self::Const(v) => Some(*v),
            Self::Var(name) => env.get(name).copied(),
            Self::Add(a, b) => a.eval(env)?.checked_add(b.eval(env)?),
            Self::Sub(a, b) => a.eval(env)?.checked_sub(b.eval(env)?),
            Self::Mul(a, b) => a.eval(env)?.checked_mul(b.eval(env)?),
            Self::Div(a, b) => {
                let lhs = a.eval(env)?;
                let rhs = b.eval(env)?;
                if rhs == 0 { None } else { lhs.checked_div(rhs) }
            }
            Self::Rem(a, b) => {
                let lhs = a.eval(env)?;
                let rhs = b.eval(env)?;
                if rhs == 0 { None } else { lhs.checked_rem(rhs) }
            }
            Self::Shl(a, k) => checked_exact_shl(a.eval(env)?, *k),
            Self::Shr(a, k) => {
                if *k >= 128 {
                    None
                } else {
                    a.eval(env)?.checked_shr(*k)
                }
            }
            Self::BitAnd(a, mask) => Some(a.eval(env)? & *mask),
            Self::Neg(a) => a.eval(env)?.checked_neg(),
        }
    }
}

/// An E-Graph node whose operands are canonical [`EClassId`] references.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ENode {
    Const(i128),
    Var(String),
    Add(EClassId, EClassId),
    Sub(EClassId, EClassId),
    Mul(EClassId, EClassId),
    Div(EClassId, EClassId),
    Rem(EClassId, EClassId),
    Shl(EClassId, u32),
    Shr(EClassId, u32),
    BitAnd(EClassId, i128),
    Neg(EClassId),
}

impl ENode {
    /// Invoke `f` for every child [`EClassId`] referenced by this node.
    fn for_each_child(&self, mut f: impl FnMut(EClassId)) {
        match *self {
            Self::Const(_) | Self::Var(_) => {}
            Self::Add(a, b)
            | Self::Sub(a, b)
            | Self::Mul(a, b)
            | Self::Div(a, b)
            | Self::Rem(a, b) => {
                f(a);
                f(b);
            }
            Self::Shl(a, _) | Self::Shr(a, _) | Self::BitAnd(a, _) | Self::Neg(a) => {
                f(a);
            }
        }
    }

    /// Return a copy of this node with every child [`EClassId`] transformed by `f`.
    fn map_children(&self, mut f: impl FnMut(EClassId) -> EClassId) -> Self {
        match self {
            Self::Const(v) => Self::Const(*v),
            Self::Var(name) => Self::Var(name.clone()),
            Self::Add(a, b) => Self::Add(f(*a), f(*b)),
            Self::Sub(a, b) => Self::Sub(f(*a), f(*b)),
            Self::Mul(a, b) => Self::Mul(f(*a), f(*b)),
            Self::Div(a, b) => Self::Div(f(*a), f(*b)),
            Self::Rem(a, b) => Self::Rem(f(*a), f(*b)),
            Self::Shl(a, k) => Self::Shl(f(*a), *k),
            Self::Shr(a, k) => Self::Shr(f(*a), *k),
            Self::BitAnd(a, mask) => Self::BitAnd(f(*a), *mask),
            Self::Neg(a) => Self::Neg(f(*a)),
        }
    }
}

impl std::ops::Add for EExpr {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self::add_expr(self, rhs)
    }
}

impl std::ops::Sub for EExpr {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self::sub_expr(self, rhs)
    }
}

impl std::ops::Mul for EExpr {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self::Output {
        Self::mul_expr(self, rhs)
    }
}

impl std::ops::Div for EExpr {
    type Output = Self;
    fn div(self, rhs: Self) -> Self::Output {
        Self::div_expr(self, rhs)
    }
}

impl std::ops::Rem for EExpr {
    type Output = Self;
    fn rem(self, rhs: Self) -> Self::Output {
        Self::rem_expr(self, rhs)
    }
}

impl std::ops::Shl<u32> for EExpr {
    type Output = Self;
    fn shl(self, rhs: u32) -> Self::Output {
        Self::shl_expr(self, rhs)
    }
}

impl std::ops::Shr<u32> for EExpr {
    type Output = Self;
    fn shr(self, rhs: u32) -> Self::Output {
        Self::shr_expr(self, rhs)
    }
}

impl std::ops::Neg for EExpr {
    type Output = Self;
    fn neg(self) -> Self::Output {
        Self::neg_expr(self)
    }
}

// ============================================================================
// Cost Model & Reporting Types
// ============================================================================

/// Exact integer latency/size cost model for Zone A pure expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CostModel {
    pub const_cost: u64,
    pub var_cost: u64,
    pub add_cost: u64,
    pub sub_cost: u64,
    pub mul_cost: u64,
    pub div_cost: u64,
    pub rem_cost: u64,
    pub shl_cost: u64,
    pub shr_cost: u64,
    pub bit_and_cost: u64,
    pub neg_cost: u64,
}

impl Default for CostModel {
    fn default() -> Self {
        Self {
            const_cost: 1,
            var_cost: 1,
            add_cost: 2,
            sub_cost: 2,
            mul_cost: 6,
            div_cost: 20,
            rem_cost: 20,
            shl_cost: 2,
            shr_cost: 2,
            bit_and_cost: 2,
            neg_cost: 2,
        }
    }
}

impl CostModel {
    /// Local operator cost of a single [`ENode`] (excluding child subtree costs).
    pub fn node_op_cost(&self, node: &ENode) -> u64 {
        match node {
            ENode::Const(_) => self.const_cost,
            ENode::Var(_) => self.var_cost,
            ENode::Add(_, _) => self.add_cost,
            ENode::Sub(_, _) => self.sub_cost,
            ENode::Mul(_, _) => self.mul_cost,
            ENode::Div(_, _) => self.div_cost,
            ENode::Rem(_, _) => self.rem_cost,
            ENode::Shl(_, _) => self.shl_cost,
            ENode::Shr(_, _) => self.shr_cost,
            ENode::BitAnd(_, _) => self.bit_and_cost,
            ENode::Neg(_) => self.neg_cost,
        }
    }
}

/// Logical rule families that can be scheduled in any order during saturation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RuleGroup {
    ConstantFold,
    Algebraic,
    StrengthReduction,
    Factoring,
}

/// Default canonical order of rule groups (saturation result is invariant to order).
pub const DEFAULT_RULE_ORDER: [RuleGroup; 4] = [
    RuleGroup::ConstantFold,
    RuleGroup::Algebraic,
    RuleGroup::StrengthReduction,
    RuleGroup::Factoring,
];

/// Default iteration budget for [`optimize_expr_egraph`].
pub const DEFAULT_MAX_ITERS: usize = 32;

/// Default e-node budget for [`optimize_expr_egraph`].
pub const DEFAULT_MAX_NODES: usize = 4096;

/// Reason the equality saturation loop terminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SaturationStopReason {
    /// Fixed point reached: no rewrite added a new e-node or merged two e-classes.
    Saturated,
    /// Iteration cap `max_iters` was reached before reaching a fixed point.
    IterLimit,
    /// E-node cap `max_nodes` was reached before reaching a fixed point.
    NodeLimit,
}

/// Telemetry returned by [`EGraph::saturate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaturationStats {
    pub iterations: usize,
    pub rewrites_applied: usize,
    pub congruence_merges: usize,
    pub eclasses_count: usize,
    pub enodes_count: usize,
    pub stop_reason: SaturationStopReason,
}

/// Complete optimization report returned by [`optimize_expr_egraph`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EGraphOptReport {
    pub original: EExpr,
    pub optimized: EExpr,
    pub original_cost: u64,
    pub optimized_cost: u64,
    pub cost_saved: u64,
    pub stats: SaturationStats,
}

// ============================================================================
// Union-Find & E-Class Storage
// ============================================================================

/// Deterministic disjoint-set structure merging higher IDs into lower canonical IDs.
#[derive(Debug, Clone, Default)]
struct UnionFind {
    parents: Vec<EClassId>,
}

impl UnionFind {
    fn make_set(&mut self) -> EClassId {
        let id = EClassId(self.parents.len());
        self.parents.push(id);
        id
    }

    fn find(&self, mut id: EClassId) -> EClassId {
        while id.0 < self.parents.len() && self.parents[id.0] != id {
            id = self.parents[id.0];
        }
        id
    }

    fn find_mut(&mut self, id: EClassId) -> EClassId {
        let root = self.find(id);
        let mut cur = id;
        while cur.0 < self.parents.len() && self.parents[cur.0] != root {
            let next = self.parents[cur.0];
            self.parents[cur.0] = root;
            cur = next;
        }
        root
    }

    fn union(&mut self, a: EClassId, b: EClassId) -> EClassId {
        let ra = self.find_mut(a);
        let rb = self.find_mut(b);
        if ra == rb {
            return ra;
        }
        let (keep, drop) = if ra.0 <= rb.0 { (ra, rb) } else { (rb, ra) };
        self.parents[drop.0] = keep;
        keep
    }
}

/// An equivalence class storing its member e-nodes, parent back-references,
/// and monotone non-negativity analysis fact.
#[derive(Debug, Clone)]
pub struct EClass {
    pub id: EClassId,
    pub nodes: BTreeSet<ENode>,
    pub parents: BTreeSet<(ENode, EClassId)>,
    pub non_negative: bool,
}

/// Pending rewrite action collected during the read-only match phase.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum RewriteAction {
    UnionExisting {
        lhs: EClassId,
        rhs: EClassId,
    },
    AddAndUnion {
        target: EClassId,
        node: ENode,
    },
    FactorAdd {
        target: EClassId,
        factor: EClassId,
        left_coeff: EClassId,
        right_coeff: EClassId,
    },
    FactorSub {
        target: EClassId,
        factor: EClassId,
        left_coeff: EClassId,
        right_coeff: EClassId,
    },
    FactorAddOne {
        target: EClassId,
        factor: EClassId,
        coeff: EClassId,
    },
    FactorSubOne {
        target: EClassId,
        factor: EClassId,
        coeff: EClassId,
    },
    DoubleExpr {
        target: EClassId,
        operand: EClassId,
    },
    ShiftToMul {
        target: EClassId,
        operand: EClassId,
        factor_const: i128,
    },
    AssocConstMul {
        target: EClassId,
        operand: EClassId,
        combined: i128,
    },
    AssocConstAdd {
        target: EClassId,
        operand: EClassId,
        combined: i128,
    },
}

// ============================================================================
// E-Graph Implementation
// ============================================================================

/// Deterministic E-Graph supporting hashconsed insertion, union-find merging,
/// congruence closure (`rebuild`), equality saturation (`saturate`), and
/// minimum-cost extraction (`extract_best`).
#[derive(Debug, Clone, Default)]
pub struct EGraph {
    uf: UnionFind,
    classes: BTreeMap<EClassId, EClass>,
    hashcons: BTreeMap<ENode, EClassId>,
    worklist: Vec<EClassId>,
    non_neg_vars: BTreeSet<String>,
}

impl EGraph {
    /// Create a new empty E-Graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of active canonical e-classes.
    pub fn eclass_count(&self) -> usize {
        self.classes.len()
    }

    /// Total number of canonical e-nodes currently stored across all e-classes.
    pub fn total_enodes(&self) -> usize {
        self.hashcons.len()
    }

    /// Read-only access to the map of active canonical e-classes.
    pub fn classes(&self) -> &BTreeMap<EClassId, EClass> {
        &self.classes
    }

    /// Canonicalize an [`EClassId`] without mutating the Union-Find table.
    pub fn find(&self, id: EClassId) -> EClassId {
        self.uf.find(id)
    }

    /// Canonicalize an [`EClassId`] with path compression.
    pub fn find_mut(&mut self, id: EClassId) -> EClassId {
        self.uf.find_mut(id)
    }

    /// Return whether the e-class of `id` has been proven non-negative.
    pub fn is_non_negative(&self, id: EClassId) -> bool {
        let root = self.find(id);
        self.classes
            .get(&root)
            .map(|cls| cls.non_negative)
            .unwrap_or(false)
    }

    /// Canonicalize all child [`EClassId`]s of `node`.
    fn canonicalize_node(&self, node: &ENode) -> ENode {
        node.map_children(|c| self.find(c))
    }

    /// Insert an [`ENode`] with hashcons deduplication, returning its canonical [`EClassId`].
    pub fn add(&mut self, node: ENode) -> EClassId {
        let canon = self.canonicalize_node(&node);
        if let Some(&existing) = self.hashcons.get(&canon) {
            return self.uf.find_mut(existing);
        }

        let id = self.uf.make_set();
        let non_neg = self.node_implies_non_negative(&canon);

        let mut child_ids: BTreeSet<EClassId> = BTreeSet::new();
        canon.for_each_child(|c| {
            child_ids.insert(c);
        });
        for child_id in child_ids {
            if let Some(child_cls) = self.classes.get_mut(&child_id) {
                child_cls.parents.insert((canon.clone(), id));
            }
        }

        let mut nodes = BTreeSet::new();
        nodes.insert(canon.clone());
        self.classes.insert(
            id,
            EClass {
                id,
                nodes,
                parents: BTreeSet::new(),
                non_negative: non_neg,
            },
        );
        self.hashcons.insert(canon, id);
        id
    }

    /// Recursively insert an [`EExpr`] tree into the E-Graph, returning its root [`EClassId`].
    pub fn add_expr(&mut self, expr: &EExpr) -> EClassId {
        match expr {
            EExpr::Const(v) => self.add(ENode::Const(*v)),
            EExpr::Var(name) => self.add(ENode::Var(name.clone())),
            EExpr::Add(a, b) => {
                let ca = self.add_expr(a);
                let cb = self.add_expr(b);
                self.add(ENode::Add(ca, cb))
            }
            EExpr::Sub(a, b) => {
                let ca = self.add_expr(a);
                let cb = self.add_expr(b);
                self.add(ENode::Sub(ca, cb))
            }
            EExpr::Mul(a, b) => {
                let ca = self.add_expr(a);
                let cb = self.add_expr(b);
                self.add(ENode::Mul(ca, cb))
            }
            EExpr::Div(a, b) => {
                let ca = self.add_expr(a);
                let cb = self.add_expr(b);
                self.add(ENode::Div(ca, cb))
            }
            EExpr::Rem(a, b) => {
                let ca = self.add_expr(a);
                let cb = self.add_expr(b);
                self.add(ENode::Rem(ca, cb))
            }
            EExpr::Shl(a, k) => {
                let ca = self.add_expr(a);
                self.add(ENode::Shl(ca, *k))
            }
            EExpr::Shr(a, k) => {
                let ca = self.add_expr(a);
                self.add(ENode::Shr(ca, *k))
            }
            EExpr::BitAnd(a, mask) => {
                let ca = self.add_expr(a);
                self.add(ENode::BitAnd(ca, *mask))
            }
            EExpr::Neg(a) => {
                let ca = self.add_expr(a);
                self.add(ENode::Neg(ca))
            }
        }
    }

    /// Merge two e-classes and schedule the merged class for congruence repair.
    pub fn union(&mut self, a: EClassId, b: EClassId) -> EClassId {
        let ra = self.uf.find_mut(a);
        let rb = self.uf.find_mut(b);
        if ra == rb {
            return ra;
        }

        let keep = self.uf.union(ra, rb);
        let drop = if keep == ra { rb } else { ra };

        if let Some(drop_cls) = self.classes.remove(&drop)
            && let Some(keep_cls) = self.classes.get_mut(&keep)
        {
            keep_cls.non_negative = keep_cls.non_negative || drop_cls.non_negative;
            for node in drop_cls.nodes {
                self.hashcons.insert(node.clone(), keep);
                keep_cls.nodes.insert(node);
            }
            for parent in drop_cls.parents {
                keep_cls.parents.insert(parent);
            }
        }

        self.worklist.push(keep);
        keep
    }

    /// Restore E-Graph hashcons and congruence closure invariants after merges.
    ///
    /// Returns the number of congruence-induced e-class merges performed.
    pub fn rebuild(&mut self) -> usize {
        let mut congruence_merges = 0;
        while !self.worklist.is_empty() {
            let mut todo: BTreeSet<EClassId> = BTreeSet::new();
            for id in self.worklist.drain(..) {
                todo.insert(self.uf.find_mut(id));
            }
            for id in todo {
                congruence_merges += self.repair(id);
            }
        }
        self.canonicalize_all_tables();
        self.propagate_non_negative();
        congruence_merges
    }

    /// Repair all parent e-nodes referencing `eclass_id`, triggering upward
    /// congruence merges whenever two parent e-nodes become identical.
    fn repair(&mut self, eclass_id: EClassId) -> usize {
        let root = self.uf.find_mut(eclass_id);
        let parents = match self.classes.get_mut(&root) {
            Some(cls) => std::mem::take(&mut cls.parents),
            None => return 0,
        };

        let mut merges = 0;

        // Pass 1: re-canonicalize each parent e-node in both hashcons and its owning e-class.
        for (old_node, old_parent_class) in &parents {
            self.hashcons.remove(old_node);
            let canon_node = self.canonicalize_node(old_node);
            let canon_parent_class = self.uf.find_mut(*old_parent_class);

            if let Some(owner_cls) = self.classes.get_mut(&canon_parent_class) {
                owner_cls.nodes.remove(old_node);
                owner_cls.nodes.insert(canon_node.clone());
            }

            if let Some(prev_class) = self.hashcons.insert(canon_node.clone(), canon_parent_class) {
                let prev_canon = self.uf.find_mut(prev_class);
                if prev_canon != canon_parent_class {
                    let merged = self.union(canon_parent_class, prev_canon);
                    self.hashcons.insert(canon_node, merged);
                    merges += 1;
                }
            }
        }

        // Pass 2: deduplicate parent list and merge any colliding congruent parents.
        let mut dedup_parents: BTreeMap<ENode, EClassId> = BTreeMap::new();
        for (old_node, old_parent_class) in parents {
            let canon_node = self.canonicalize_node(&old_node);
            let canon_parent_class = self.uf.find_mut(old_parent_class);
            if let Some(&existing_class) = dedup_parents.get(&canon_node) {
                let existing_canon = self.uf.find_mut(existing_class);
                if existing_canon != canon_parent_class {
                    let merged = self.union(canon_parent_class, existing_canon);
                    dedup_parents.insert(canon_node, merged);
                    merges += 1;
                } else {
                    dedup_parents.insert(canon_node, existing_canon);
                }
            } else {
                dedup_parents.insert(canon_node, canon_parent_class);
            }
        }

        // Re-attach canonicalized parents to the (possibly newly merged) root class.
        let final_root = self.uf.find_mut(root);
        if let Some(cls) = self.classes.get_mut(&final_root) {
            for (node, p_class) in dedup_parents {
                let canon_p_class = self.uf.find(p_class);
                cls.parents.insert((node, canon_p_class));
            }
        }

        merges
    }

    /// Ensure every `hashcons` entry and `EClass::nodes` entry has canonical IDs.
    fn canonicalize_all_tables(&mut self) {
        let mut rebuilt_hashcons: BTreeMap<ENode, EClassId> = BTreeMap::new();
        let class_ids: Vec<EClassId> = self.classes.keys().copied().collect();
        for cid in class_ids {
            let canon_cid = self.uf.find_mut(cid);
            if let Some(cls) = self.classes.get_mut(&canon_cid) {
                let old_nodes = std::mem::take(&mut cls.nodes);
                for node in old_nodes {
                    let canon_node = node.map_children(|c| self.uf.find(c));
                    rebuilt_hashcons.insert(canon_node.clone(), canon_cid);
                    cls.nodes.insert(canon_node);
                }
            }
        }
        self.hashcons = rebuilt_hashcons;
    }

    /// Check whether a single canonical e-node proves its e-class is non-negative.
    fn node_implies_non_negative(&self, node: &ENode) -> bool {
        match node {
            ENode::Const(v) => *v >= 0,
            ENode::Var(name) => self.non_neg_vars.contains(name),
            ENode::Add(a, b) | ENode::Mul(a, b) => {
                self.is_non_negative(*a) && self.is_non_negative(*b)
            }
            ENode::Div(a, b) | ENode::Rem(a, b) => {
                self.is_non_negative(*a) && self.has_positive_const(*b)
            }
            ENode::Shr(a, _) => self.is_non_negative(*a),
            ENode::BitAnd(_, mask) => *mask >= 0,
            ENode::Shl(_, _) | ENode::Sub(_, _) | ENode::Neg(_) => false,
        }
    }

    /// Propagate monotone non-negativity facts across all e-classes to fixed point.
    fn propagate_non_negative(&mut self) {
        let mut changed = true;
        while changed {
            changed = false;
            let class_ids: Vec<EClassId> = self.classes.keys().copied().collect();
            for cid in class_ids {
                let already = self
                    .classes
                    .get(&cid)
                    .map(|c| c.non_negative)
                    .unwrap_or(false);
                if already {
                    continue;
                }
                let mut proven = false;
                if let Some(cls) = self.classes.get(&cid) {
                    for node in &cls.nodes {
                        if self.node_implies_non_negative(node) {
                            proven = true;
                            break;
                        }
                    }
                }
                if proven && let Some(cls) = self.classes.get_mut(&cid) {
                    cls.non_negative = true;
                    changed = true;
                }
            }
        }
    }

    /// Return the first constant value inside the e-class of `id`, if any.
    fn class_const(&self, id: EClassId) -> Option<i128> {
        let root = self.find(id);
        let cls = self.classes.get(&root)?;
        for node in &cls.nodes {
            if let ENode::Const(v) = node {
                return Some(*v);
            }
        }
        None
    }

    /// Return whether the e-class of `id` contains a strictly positive constant.
    fn has_positive_const(&self, id: EClassId) -> bool {
        match self.class_const(id) {
            Some(v) => v > 0,
            None => false,
        }
    }

    /// Run equality saturation using [`DEFAULT_RULE_ORDER`] until fixed point,
    /// `max_iters`, or `max_nodes` is reached.
    pub fn saturate(
        &mut self,
        non_neg_vars: &BTreeSet<String>,
        max_iters: usize,
        max_nodes: usize,
    ) -> SaturationStats {
        self.saturate_with_rule_order(non_neg_vars, max_iters, max_nodes, &DEFAULT_RULE_ORDER)
    }

    /// Run equality saturation using an explicit [`RuleGroup`] schedule.
    ///
    /// Useful both for deterministic verification and for proving phase-order
    /// independence across arbitrary rule permutations.
    pub fn saturate_with_rule_order(
        &mut self,
        non_neg_vars: &BTreeSet<String>,
        max_iters: usize,
        max_nodes: usize,
        rule_order: &[RuleGroup],
    ) -> SaturationStats {
        for var in non_neg_vars {
            self.non_neg_vars.insert(var.clone());
        }
        self.propagate_non_negative();

        let mut iterations = 0;
        let mut rewrites_applied = 0;
        let mut congruence_merges = 0;
        let mut stop_reason = SaturationStopReason::IterLimit;

        for _ in 0..max_iters {
            if self.total_enodes() >= max_nodes {
                stop_reason = SaturationStopReason::NodeLimit;
                break;
            }

            iterations += 1;

            // Phase 1: Read-only match across the current E-Graph snapshot.
            let mut actions: BTreeSet<RewriteAction> = BTreeSet::new();
            for &group in rule_order {
                match group {
                    RuleGroup::ConstantFold => self.match_constant_fold(&mut actions),
                    RuleGroup::Algebraic => self.match_algebraic(&mut actions),
                    RuleGroup::StrengthReduction => self.match_strength_reduction(&mut actions),
                    RuleGroup::Factoring => self.match_factoring(&mut actions),
                }
            }

            // Phase 2: Apply matched actions under the node budget.
            let mut changed = false;
            let mut hit_node_limit = false;
            for action in actions {
                if self.total_enodes() >= max_nodes {
                    hit_node_limit = true;
                    break;
                }
                if self.apply_action(action) {
                    rewrites_applied += 1;
                    changed = true;
                }
            }

            // Phase 3: Restore congruence closure and non-negativity invariants.
            let merges = self.rebuild();
            congruence_merges += merges;

            if hit_node_limit || self.total_enodes() >= max_nodes {
                stop_reason = SaturationStopReason::NodeLimit;
                break;
            }
            if !changed && merges == 0 {
                stop_reason = SaturationStopReason::Saturated;
                break;
            }
        }

        SaturationStats {
            iterations,
            rewrites_applied,
            congruence_merges,
            eclasses_count: self.eclass_count(),
            enodes_count: self.total_enodes(),
            stop_reason,
        }
    }

    // ------------------------------------------------------------------------
    // Rewrite Rule Matchers (Read-Only Snapshot Phase)
    // ------------------------------------------------------------------------

    fn match_constant_fold(&self, out: &mut BTreeSet<RewriteAction>) {
        for (&cid, cls) in &self.classes {
            for node in &cls.nodes {
                let folded = match *node {
                    ENode::Add(a, b) => match (self.class_const(a), self.class_const(b)) {
                        (Some(va), Some(vb)) => va.checked_add(vb),
                        _ => None,
                    },
                    ENode::Sub(a, b) => match (self.class_const(a), self.class_const(b)) {
                        (Some(va), Some(vb)) => va.checked_sub(vb),
                        _ => None,
                    },
                    ENode::Mul(a, b) => match (self.class_const(a), self.class_const(b)) {
                        (Some(va), Some(vb)) => va.checked_mul(vb),
                        _ => None,
                    },
                    ENode::Div(a, b) => match (self.class_const(a), self.class_const(b)) {
                        (Some(va), Some(vb)) if vb != 0 => va.checked_div(vb),
                        _ => None,
                    },
                    ENode::Rem(a, b) => match (self.class_const(a), self.class_const(b)) {
                        (Some(va), Some(vb)) if vb != 0 => va.checked_rem(vb),
                        _ => None,
                    },
                    ENode::Shl(a, k) => match self.class_const(a) {
                        Some(va) => checked_exact_shl(va, k),
                        None => None,
                    },
                    ENode::Shr(a, k) if k < 128 => match self.class_const(a) {
                        Some(va) => va.checked_shr(k),
                        None => None,
                    },
                    ENode::BitAnd(a, mask) => self.class_const(a).map(|va| va & mask),
                    ENode::Neg(a) => match self.class_const(a) {
                        Some(va) => va.checked_neg(),
                        None => None,
                    },
                    ENode::Const(_) | ENode::Var(_) | ENode::Shr(_, _) => None,
                };

                if let Some(val) = folded {
                    self.push_add_and_union(out, cid, ENode::Const(val));
                }
            }
        }
    }

    fn match_algebraic(&self, out: &mut BTreeSet<RewriteAction>) {
        for (&cid, cls) in &self.classes {
            for node in &cls.nodes {
                match *node {
                    ENode::Add(a, b) => {
                        let ca = self.find(a);
                        let cb = self.find(b);

                        // Commutativity: a + b = b + a
                        if ca != cb {
                            self.push_add_and_union(out, cid, ENode::Add(cb, ca));
                        }

                        // Identity: x + 0 = x, 0 + x = x
                        if self.class_const(cb) == Some(0) {
                            self.push_union(out, cid, ca);
                        }
                        if self.class_const(ca) == Some(0) {
                            self.push_union(out, cid, cb);
                        }

                        // x + (-x) = 0
                        if self.class_has_neg_of(cb, ca) || self.class_has_neg_of(ca, cb) {
                            self.push_add_and_union(out, cid, ENode::Const(0));
                        }

                        // x + x = x * 2 (enables x << 1 for non-negative x; cost model keeps x + x otherwise)
                        if ca == cb && ca != cid && self.class_const(cid).is_none() {
                            out.insert(RewriteAction::DoubleExpr {
                                target: cid,
                                operand: ca,
                            });
                        }

                        // Associative constant folding: (x + c1) + c2 = x + (c1 + c2)
                        if let Some(c2) = self.class_const(cb)
                            && let Some(lhs_cls) = self.classes.get(&ca)
                        {
                            for inner in &lhs_cls.nodes {
                                if let ENode::Add(x, c1_id) = *inner
                                    && let Some(c1) = self.class_const(c1_id)
                                    && let Some(combined) = c1.checked_add(c2)
                                {
                                    out.insert(RewriteAction::AssocConstAdd {
                                        target: cid,
                                        operand: self.find(x),
                                        combined,
                                    });
                                }
                            }
                        }
                    }

                    ENode::Sub(a, b) => {
                        let ca = self.find(a);
                        let cb = self.find(b);

                        // x - 0 = x
                        if self.class_const(cb) == Some(0) {
                            self.push_union(out, cid, ca);
                        }

                        // x - x = 0
                        if ca == cb {
                            self.push_add_and_union(out, cid, ENode::Const(0));
                        }

                        // 0 - x = -x
                        if self.class_const(ca) == Some(0) {
                            self.push_add_and_union(out, cid, ENode::Neg(cb));
                        }

                        // (x + y) - y = x and (y + x) - y = x
                        if let Some(lhs_cls) = self.classes.get(&ca) {
                            for inner in &lhs_cls.nodes {
                                if let ENode::Add(x, y) = *inner {
                                    let cx = self.find(x);
                                    let cy = self.find(y);
                                    if cy == cb {
                                        self.push_union(out, cid, cx);
                                    }
                                    if cx == cb {
                                        self.push_union(out, cid, cy);
                                    }
                                }
                            }
                        }

                        // x - (-y) = x + y
                        if let Some(rhs_cls) = self.classes.get(&cb) {
                            for inner in &rhs_cls.nodes {
                                if let ENode::Neg(y) = *inner {
                                    self.push_add_and_union(out, cid, ENode::Add(ca, self.find(y)));
                                }
                            }
                        }
                    }

                    ENode::Mul(a, b) => {
                        let ca = self.find(a);
                        let cb = self.find(b);

                        // Commutativity: a * b = b * a
                        if ca != cb {
                            self.push_add_and_union(out, cid, ENode::Mul(cb, ca));
                        }

                        // x * 1 = x, 1 * x = x
                        if self.class_const(cb) == Some(1) {
                            self.push_union(out, cid, ca);
                        }
                        if self.class_const(ca) == Some(1) {
                            self.push_union(out, cid, cb);
                        }

                        // x * 0 = 0, 0 * x = 0
                        if self.class_const(cb) == Some(0) || self.class_const(ca) == Some(0) {
                            self.push_add_and_union(out, cid, ENode::Const(0));
                        }

                        // Associative constant folding: (x * c1) * c2 = x * (c1 * c2)
                        if let Some(c2) = self.class_const(cb)
                            && let Some(lhs_cls) = self.classes.get(&ca)
                        {
                            for inner in &lhs_cls.nodes {
                                if let ENode::Mul(x, c1_id) = *inner
                                    && let Some(c1) = self.class_const(c1_id)
                                    && let Some(combined) = c1.checked_mul(c2)
                                {
                                    out.insert(RewriteAction::AssocConstMul {
                                        target: cid,
                                        operand: self.find(x),
                                        combined,
                                    });
                                }
                            }
                        }
                    }

                    ENode::Div(a, b) => {
                        let ca = self.find(a);
                        let cb = self.find(b);
                        // x / 1 = x
                        if self.class_const(cb) == Some(1) {
                            self.push_union(out, cid, ca);
                        }
                    }

                    ENode::Rem(_, b) => {
                        let cb = self.find(b);
                        // x % 1 = 0
                        if self.class_const(cb) == Some(1) {
                            self.push_add_and_union(out, cid, ENode::Const(0));
                        }
                    }

                    ENode::Shl(a, k) => {
                        let ca = self.find(a);
                        if k == 0 {
                            self.push_union(out, cid, ca);
                        } else if let Some(inner_cls) = self.classes.get(&ca) {
                            // (x << k1) << k2 = x << (k1 + k2) when k1 + k2 < 126
                            for inner in &inner_cls.nodes {
                                if let ENode::Shl(x, k1) = *inner
                                    && let Some(sum_k) = k1.checked_add(k)
                                    && sum_k < 126
                                {
                                    self.push_add_and_union(
                                        out,
                                        cid,
                                        ENode::Shl(self.find(x), sum_k),
                                    );
                                }
                            }
                        }
                    }

                    ENode::Shr(a, k) => {
                        let ca = self.find(a);
                        if k == 0 {
                            self.push_union(out, cid, ca);
                        } else if let Some(inner_cls) = self.classes.get(&ca) {
                            // (x >> k1) >> k2 = x >> (k1 + k2) when k1 + k2 < 126
                            for inner in &inner_cls.nodes {
                                if let ENode::Shr(x, k1) = *inner
                                    && let Some(sum_k) = k1.checked_add(k)
                                    && sum_k < 126
                                {
                                    self.push_add_and_union(
                                        out,
                                        cid,
                                        ENode::Shr(self.find(x), sum_k),
                                    );
                                }
                            }
                        }
                    }

                    ENode::BitAnd(_, mask) => {
                        if mask == 0 {
                            self.push_add_and_union(out, cid, ENode::Const(0));
                        }
                    }

                    ENode::Neg(a) => {
                        let ca = self.find(a);
                        // --x = x
                        if let Some(inner_cls) = self.classes.get(&ca) {
                            for inner in &inner_cls.nodes {
                                if let ENode::Neg(x) = *inner {
                                    self.push_union(out, cid, self.find(x));
                                }
                            }
                        }
                    }

                    ENode::Const(_) | ENode::Var(_) => {}
                }
            }
        }
    }

    fn match_strength_reduction(&self, out: &mut BTreeSet<RewriteAction>) {
        for (&cid, cls) in &self.classes {
            for node in &cls.nodes {
                match *node {
                    // x * 2^k = x << k for proven non-negative x
                    ENode::Mul(a, b) => {
                        let ca = self.find(a);
                        let cb = self.find(b);
                        if self.is_non_negative(ca)
                            && let Some(k) = self.class_const(cb).and_then(power_of_two_exponent)
                            && k > 0
                            && k < 126
                        {
                            self.push_add_and_union(out, cid, ENode::Shl(ca, k));
                        }
                    }

                    // Inverse bridge: x << k => x * 2^k (for non-negative x, k in 1..63)
                    // Enables factoring even when an input already contains pre-shifted terms
                    // such as `(x << 1) + (x * 6) => x << 3`.
                    ENode::Shl(a, k) if k > 0 && k < 63 => {
                        let ca = self.find(a);
                        if self.is_non_negative(ca) {
                            let factor_const = 1i128 << k;
                            out.insert(RewriteAction::ShiftToMul {
                                target: cid,
                                operand: ca,
                                factor_const,
                            });
                        }
                    }

                    // x / 2^k = x >> k for proven non-negative x
                    ENode::Div(a, b) => {
                        let ca = self.find(a);
                        let cb = self.find(b);
                        if self.is_non_negative(ca)
                            && let Some(k) = self.class_const(cb).and_then(power_of_two_exponent)
                            && k > 0
                            && k < 126
                        {
                            self.push_add_and_union(out, cid, ENode::Shr(ca, k));
                        }
                    }

                    // x % 2^k = x & (2^k - 1) for proven non-negative x
                    ENode::Rem(a, b) => {
                        let ca = self.find(a);
                        let cb = self.find(b);
                        if self.is_non_negative(ca)
                            && let Some(c) = self.class_const(cb)
                            && let Some(k) = power_of_two_exponent(c)
                            && k > 0
                            && k < 126
                        {
                            self.push_add_and_union(out, cid, ENode::BitAnd(ca, c - 1));
                        }
                    }

                    _ => {}
                }
            }
        }
    }

    fn match_factoring(&self, out: &mut BTreeSet<RewriteAction>) {
        for (&cid, cls) in &self.classes {
            // Skip factoring for e-classes already folded to a constant.
            if self.class_const(cid).is_some() {
                continue;
            }

            for node in &cls.nodes {
                match *node {
                    ENode::Add(l, r) => {
                        let cl = self.find(l);
                        let cr = self.find(r);
                        if cl == cid || cr == cid {
                            continue;
                        }

                        // Rule A: (x * c) + x = x * (c + 1)
                        if let Some(lhs_cls) = self.classes.get(&cl) {
                            for l_node in &lhs_cls.nodes {
                                if let ENode::Mul(x, c) = *l_node {
                                    let cx = self.find(x);
                                    let cc = self.find(c);
                                    if cx == cr && cx != cid {
                                        out.insert(RewriteAction::FactorAddOne {
                                            target: cid,
                                            factor: cx,
                                            coeff: cc,
                                        });
                                    }
                                }
                            }
                        }

                        // Rule B: (x * b) + (x * c) = x * (b + c)
                        if let (Some(lhs_cls), Some(rhs_cls)) =
                            (self.classes.get(&cl), self.classes.get(&cr))
                        {
                            for l_node in &lhs_cls.nodes {
                                if let ENode::Mul(x1, b) = *l_node {
                                    let cx1 = self.find(x1);
                                    let cb = self.find(b);
                                    for r_node in &rhs_cls.nodes {
                                        if let ENode::Mul(x2, c) = *r_node {
                                            let cx2 = self.find(x2);
                                            let cc = self.find(c);
                                            if cx1 == cx2 && cx1 != cid {
                                                out.insert(RewriteAction::FactorAdd {
                                                    target: cid,
                                                    factor: cx1,
                                                    left_coeff: cb,
                                                    right_coeff: cc,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    ENode::Sub(l, r) => {
                        let cl = self.find(l);
                        let cr = self.find(r);
                        if cl == cid || cr == cid {
                            continue;
                        }

                        // Rule C: (x * c) - x = x * (c - 1)
                        if let Some(lhs_cls) = self.classes.get(&cl) {
                            for l_node in &lhs_cls.nodes {
                                if let ENode::Mul(x, c) = *l_node {
                                    let cx = self.find(x);
                                    let cc = self.find(c);
                                    if cx == cr && cx != cid {
                                        out.insert(RewriteAction::FactorSubOne {
                                            target: cid,
                                            factor: cx,
                                            coeff: cc,
                                        });
                                    }
                                }
                            }
                        }

                        // Rule D: (x * b) - (x * c) = x * (b - c)
                        if let (Some(lhs_cls), Some(rhs_cls)) =
                            (self.classes.get(&cl), self.classes.get(&cr))
                        {
                            for l_node in &lhs_cls.nodes {
                                if let ENode::Mul(x1, b) = *l_node {
                                    let cx1 = self.find(x1);
                                    let cb = self.find(b);
                                    for r_node in &rhs_cls.nodes {
                                        if let ENode::Mul(x2, c) = *r_node {
                                            let cx2 = self.find(x2);
                                            let cc = self.find(c);
                                            if cx1 == cx2 && cx1 != cid {
                                                out.insert(RewriteAction::FactorSub {
                                                    target: cid,
                                                    factor: cx1,
                                                    left_coeff: cb,
                                                    right_coeff: cc,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    _ => {}
                }
            }
        }
    }

    fn class_has_neg_of(&self, container: EClassId, target: EClassId) -> bool {
        let root_c = self.find(container);
        let root_t = self.find(target);
        if let Some(cls) = self.classes.get(&root_c) {
            for node in &cls.nodes {
                if let ENode::Neg(inner) = *node
                    && self.find(inner) == root_t
                {
                    return true;
                }
            }
        }
        false
    }

    fn push_union(&self, out: &mut BTreeSet<RewriteAction>, lhs: EClassId, rhs: EClassId) {
        let a = self.find(lhs);
        let b = self.find(rhs);
        if a != b {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            out.insert(RewriteAction::UnionExisting { lhs: lo, rhs: hi });
        }
    }

    fn push_add_and_union(&self, out: &mut BTreeSet<RewriteAction>, target: EClassId, node: ENode) {
        let canon_target = self.find(target);
        let canon_node = self.canonicalize_node(&node);
        if let Some(&existing) = self.hashcons.get(&canon_node)
            && self.find(existing) == canon_target
        {
            return;
        }
        out.insert(RewriteAction::AddAndUnion {
            target: canon_target,
            node: canon_node,
        });
    }

    /// Apply a single [`RewriteAction`], returning `true` if the E-Graph changed.
    fn apply_action(&mut self, action: RewriteAction) -> bool {
        let before_nodes = self.total_enodes();
        match action {
            RewriteAction::UnionExisting { lhs, rhs } => {
                let a = self.uf.find_mut(lhs);
                let b = self.uf.find_mut(rhs);
                if a == b {
                    return false;
                }
                self.union(a, b);
                true
            }
            RewriteAction::AddAndUnion { target, node } => {
                let new_id = self.add(node);
                let t = self.uf.find_mut(target);
                let n = self.uf.find_mut(new_id);
                let merged = t != n;
                if merged {
                    self.union(t, n);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::FactorAdd {
                target,
                factor,
                left_coeff,
                right_coeff,
            } => {
                let sum = self.add(ENode::Add(left_coeff, right_coeff));
                let prod = self.add(ENode::Mul(factor, sum));
                let t = self.uf.find_mut(target);
                let p = self.uf.find_mut(prod);
                let merged = t != p;
                if merged {
                    self.union(t, p);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::FactorSub {
                target,
                factor,
                left_coeff,
                right_coeff,
            } => {
                let diff = self.add(ENode::Sub(left_coeff, right_coeff));
                let prod = self.add(ENode::Mul(factor, diff));
                let t = self.uf.find_mut(target);
                let p = self.uf.find_mut(prod);
                let merged = t != p;
                if merged {
                    self.union(t, p);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::FactorAddOne {
                target,
                factor,
                coeff,
            } => {
                let one = self.add(ENode::Const(1));
                let sum = self.add(ENode::Add(coeff, one));
                let prod = self.add(ENode::Mul(factor, sum));
                let t = self.uf.find_mut(target);
                let p = self.uf.find_mut(prod);
                let merged = t != p;
                if merged {
                    self.union(t, p);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::FactorSubOne {
                target,
                factor,
                coeff,
            } => {
                let one = self.add(ENode::Const(1));
                let diff = self.add(ENode::Sub(coeff, one));
                let prod = self.add(ENode::Mul(factor, diff));
                let t = self.uf.find_mut(target);
                let p = self.uf.find_mut(prod);
                let merged = t != p;
                if merged {
                    self.union(t, p);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::DoubleExpr { target, operand } => {
                let two = self.add(ENode::Const(2));
                let prod = self.add(ENode::Mul(operand, two));
                let t = self.uf.find_mut(target);
                let p = self.uf.find_mut(prod);
                let merged = t != p;
                if merged {
                    self.union(t, p);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::ShiftToMul {
                target,
                operand,
                factor_const,
            } => {
                let c = self.add(ENode::Const(factor_const));
                let prod = self.add(ENode::Mul(operand, c));
                let t = self.uf.find_mut(target);
                let p = self.uf.find_mut(prod);
                let merged = t != p;
                if merged {
                    self.union(t, p);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::AssocConstMul {
                target,
                operand,
                combined,
            } => {
                let c = self.add(ENode::Const(combined));
                let prod = self.add(ENode::Mul(operand, c));
                let t = self.uf.find_mut(target);
                let p = self.uf.find_mut(prod);
                let merged = t != p;
                if merged {
                    self.union(t, p);
                }
                merged || self.total_enodes() > before_nodes
            }
            RewriteAction::AssocConstAdd {
                target,
                operand,
                combined,
            } => {
                let c = self.add(ENode::Const(combined));
                let sum = self.add(ENode::Add(operand, c));
                let t = self.uf.find_mut(target);
                let s = self.uf.find_mut(sum);
                let merged = t != s;
                if merged {
                    self.union(t, s);
                }
                merged || self.total_enodes() > before_nodes
            }
        }
    }

    // ------------------------------------------------------------------------
    // Fixed-Point Minimum-Cost Extraction
    // ------------------------------------------------------------------------

    /// Extract the globally minimum-cost [`EExpr`] for `root` under [`CostModel::default`].
    pub fn extract_best(&self, root: EClassId) -> EExpr {
        let model = CostModel::default();
        self.extract_best_with_model(root, &model).0
    }

    /// Extract the globally minimum-cost [`EExpr`] and its exact integer cost under `model`.
    pub fn extract_best_with_model(&self, root: EClassId, model: &CostModel) -> (EExpr, u64) {
        let mut best: BTreeMap<EClassId, (u64, ENode)> = BTreeMap::new();

        let mut changed = true;
        while changed {
            changed = false;
            for (&cid, cls) in &self.classes {
                for node in &cls.nodes {
                    if let Some(cost) = self.compute_node_cost(node, model, &best) {
                        let should_update = match best.get(&cid) {
                            None => true,
                            Some((prev_cost, prev_node)) => {
                                cost < *prev_cost || (cost == *prev_cost && node < prev_node)
                            }
                        };
                        if should_update {
                            best.insert(cid, (cost, node.clone()));
                            changed = true;
                        }
                    }
                }
            }
        }

        let canon_root = self.find(root);
        let mut visiting = BTreeSet::new();
        let expr = self.reconstruct_expr(canon_root, &best, &mut visiting);
        let cost = best
            .get(&canon_root)
            .map(|(c, _)| *c)
            .unwrap_or_else(|| expr.cost(model));
        (expr, cost)
    }

    fn compute_node_cost(
        &self,
        node: &ENode,
        model: &CostModel,
        best: &BTreeMap<EClassId, (u64, ENode)>,
    ) -> Option<u64> {
        let mut total = model.node_op_cost(node);
        let mut missing_child = false;
        node.for_each_child(|child| {
            let canon = self.find(child);
            match best.get(&canon) {
                Some((child_cost, _)) => {
                    total = total.saturating_add(*child_cost);
                }
                None => {
                    missing_child = true;
                }
            }
        });
        if missing_child { None } else { Some(total) }
    }

    fn reconstruct_expr(
        &self,
        id: EClassId,
        best: &BTreeMap<EClassId, (u64, ENode)>,
        visiting: &mut BTreeSet<EClassId>,
    ) -> EExpr {
        let canon = self.find(id);
        if !visiting.insert(canon) {
            return EExpr::Const(0);
        }

        let expr = match best.get(&canon) {
            Some((_, node)) => match node {
                ENode::Const(v) => EExpr::Const(*v),
                ENode::Var(name) => EExpr::Var(name.clone()),
                ENode::Add(a, b) => EExpr::add_expr(
                    self.reconstruct_expr(*a, best, visiting),
                    self.reconstruct_expr(*b, best, visiting),
                ),
                ENode::Sub(a, b) => EExpr::sub_expr(
                    self.reconstruct_expr(*a, best, visiting),
                    self.reconstruct_expr(*b, best, visiting),
                ),
                ENode::Mul(a, b) => EExpr::mul_expr(
                    self.reconstruct_expr(*a, best, visiting),
                    self.reconstruct_expr(*b, best, visiting),
                ),
                ENode::Div(a, b) => EExpr::div_expr(
                    self.reconstruct_expr(*a, best, visiting),
                    self.reconstruct_expr(*b, best, visiting),
                ),
                ENode::Rem(a, b) => EExpr::rem_expr(
                    self.reconstruct_expr(*a, best, visiting),
                    self.reconstruct_expr(*b, best, visiting),
                ),
                ENode::Shl(a, k) => EExpr::shl_expr(self.reconstruct_expr(*a, best, visiting), *k),
                ENode::Shr(a, k) => EExpr::shr_expr(self.reconstruct_expr(*a, best, visiting), *k),
                ENode::BitAnd(a, mask) => {
                    EExpr::bit_and(self.reconstruct_expr(*a, best, visiting), *mask)
                }
                ENode::Neg(a) => EExpr::neg_expr(self.reconstruct_expr(*a, best, visiting)),
            },
            None => EExpr::Const(0),
        };

        visiting.remove(&canon);
        expr
    }

    /// Verify all structural E-Graph invariants (canonical IDs, hashcons bijection,
    /// and congruence closure).
    pub fn check_invariants(&self) -> Result<(), String> {
        if !self.worklist.is_empty() {
            return Err("worklist is non-empty; rebuild() was not called".to_string());
        }

        for (&cid, cls) in &self.classes {
            if self.find(cid) != cid {
                return Err(format!("non-canonical e-class key {:?}", cid));
            }
            for node in &cls.nodes {
                let canon = self.canonicalize_node(node);
                if canon != *node {
                    return Err(format!(
                        "non-canonical e-node {:?} inside e-class {:?}",
                        node, cid
                    ));
                }
                match self.hashcons.get(node) {
                    Some(&mapped) if self.find(mapped) == cid => {}
                    other => {
                        return Err(format!(
                            "hashcons mismatch for {:?}: expected {:?}, got {:?}",
                            node, cid, other
                        ));
                    }
                }
            }
        }

        for (node, &cid) in &self.hashcons {
            if self.find(cid) != cid {
                return Err(format!(
                    "hashcons value {:?} for {:?} is not canonical",
                    cid, node
                ));
            }
            match self.classes.get(&cid) {
                Some(cls) if cls.nodes.contains(node) => {}
                _ => {
                    return Err(format!(
                        "hashcons node {:?} missing from e-class {:?}",
                        node, cid
                    ));
                }
            }
        }

        Ok(())
    }
}

// ============================================================================
// Top-Level Optimizer Entrypoints
// ============================================================================

/// Optimize a Zone A pure [`EExpr`] using Equality Saturation under the default
/// [`CostModel`] and budgets (`DEFAULT_MAX_ITERS`, `DEFAULT_MAX_NODES`).
pub fn optimize_expr_egraph(expr: &EExpr, non_neg_vars: &BTreeSet<String>) -> EGraphOptReport {
    optimize_expr_egraph_with_config(
        expr,
        non_neg_vars,
        &CostModel::default(),
        DEFAULT_MAX_ITERS,
        DEFAULT_MAX_NODES,
    )
}

/// Optimize a Zone A pure [`EExpr`] with explicit [`CostModel`] and saturation budgets.
pub fn optimize_expr_egraph_with_config(
    expr: &EExpr,
    non_neg_vars: &BTreeSet<String>,
    cost_model: &CostModel,
    max_iters: usize,
    max_nodes: usize,
) -> EGraphOptReport {
    let original_cost = expr.cost(cost_model);
    let mut egraph = EGraph::new();
    let root = egraph.add_expr(expr);
    let stats = egraph.saturate(non_neg_vars, max_iters, max_nodes);
    let (optimized, optimized_cost) = egraph.extract_best_with_model(root, cost_model);
    let cost_saved = original_cost.saturating_sub(optimized_cost);

    EGraphOptReport {
        original: expr.clone(),
        optimized,
        original_cost,
        optimized_cost,
        cost_saved,
        stats,
    }
}

// ============================================================================
// Pure Exact Integer Helpers
// ============================================================================

/// If `value` is a strictly positive power of two (`2^k`), return `Some(k)`.
fn power_of_two_exponent(value: i128) -> Option<u32> {
    if value <= 0 {
        return None;
    }
    let unsigned = value as u128;
    if unsigned.is_power_of_two() {
        Some(unsigned.trailing_zeros())
    } else {
        None
    }
}

/// Exact non-overflowing signed left shift (`value * 2^k` if representable in `i128`).
fn checked_exact_shl(value: i128, shift: u32) -> Option<i128> {
    if shift >= 127 {
        return if value == 0 && shift < 128 {
            Some(0)
        } else {
            None
        };
    }
    let factor = 1i128.checked_shl(shift)?;
    value.checked_mul(factor)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn non_neg(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| (*s).to_string()).collect()
    }

    fn eval_eq_on_range(a: &EExpr, b: &EExpr, var: &str, range: std::ops::RangeInclusive<i128>) {
        for v in range {
            let mut env = BTreeMap::new();
            env.insert(var.to_string(), v);
            assert_eq!(
                a.eval(&env),
                b.eval(&env),
                "semantic mismatch at {} = {}: {:?} vs {:?}",
                var,
                v,
                a,
                b
            );
        }
    }

    #[test]
    fn test_phase_order_independence_factor_and_shift() {
        // (x * 2) + (x * 6) must saturate to (x << 3) regardless of rule application order.
        let expr = EExpr::add_expr(
            EExpr::mul_expr(EExpr::v("x"), EExpr::c(2)),
            EExpr::mul_expr(EExpr::v("x"), EExpr::c(6)),
        );
        let expected = EExpr::shl_expr(EExpr::v("x"), 3);
        let nn = non_neg(&["x"]);

        let orders: [[RuleGroup; 4]; 4] = [
            [
                RuleGroup::ConstantFold,
                RuleGroup::Algebraic,
                RuleGroup::StrengthReduction,
                RuleGroup::Factoring,
            ],
            [
                RuleGroup::StrengthReduction,
                RuleGroup::Factoring,
                RuleGroup::ConstantFold,
                RuleGroup::Algebraic,
            ],
            [
                RuleGroup::Factoring,
                RuleGroup::StrengthReduction,
                RuleGroup::Algebraic,
                RuleGroup::ConstantFold,
            ],
            [
                RuleGroup::Algebraic,
                RuleGroup::StrengthReduction,
                RuleGroup::ConstantFold,
                RuleGroup::Factoring,
            ],
        ];

        for order in &orders {
            let mut eg = EGraph::new();
            let root = eg.add_expr(&expr);
            let stats = eg.saturate_with_rule_order(&nn, 32, 4096, order);
            assert_eq!(eg.check_invariants(), Ok(()));
            assert_eq!(stats.stop_reason, SaturationStopReason::Saturated);
            let best = eg.extract_best(root);
            assert_eq!(best, expected, "failed for rule order {:?}", order);
        }

        let report = optimize_expr_egraph(&expr, &nn);
        assert_eq!(report.optimized, expected);
        assert_eq!(report.original_cost, 18);
        assert_eq!(report.optimized_cost, 3);
        assert_eq!(report.cost_saved, 15);
        eval_eq_on_range(&report.original, &report.optimized, "x", 0..=32);
    }

    #[test]
    fn test_factoring_x_mul_c_plus_x_to_shift() {
        // x * 3 + x -> x * 4 -> x << 2
        let expr1 = EExpr::add_expr(EExpr::mul_expr(EExpr::v("x"), EExpr::c(3)), EExpr::v("x"));
        let nn = non_neg(&["x"]);
        let r1 = optimize_expr_egraph(&expr1, &nn);
        assert_eq!(r1.optimized, EExpr::shl_expr(EExpr::v("x"), 2));
        assert_eq!(r1.optimized_cost, 3);
        assert!(r1.cost_saved > 0);
        eval_eq_on_range(&r1.original, &r1.optimized, "x", 0..=25);

        // Commuted form: x + (7 * x) -> x << 3
        let expr2 = EExpr::add_expr(EExpr::v("x"), EExpr::mul_expr(EExpr::c(7), EExpr::v("x")));
        let r2 = optimize_expr_egraph(&expr2, &nn);
        assert_eq!(r2.optimized, EExpr::shl_expr(EExpr::v("x"), 3));
        eval_eq_on_range(&r2.original, &r2.optimized, "x", 0..=25);
    }

    #[test]
    fn test_strength_reduction_div_and_rem_gated_on_non_negative() {
        let div_expr = EExpr::div_expr(EExpr::v("x"), EExpr::c(8));
        let rem_expr = EExpr::rem_expr(EExpr::v("x"), EExpr::c(16));

        // Proven non-negative: reduces to >> 3 and & 15.
        let nn = non_neg(&["x"]);
        let r_div_nn = optimize_expr_egraph(&div_expr, &nn);
        assert_eq!(r_div_nn.optimized, EExpr::shr_expr(EExpr::v("x"), 3));
        assert_eq!(r_div_nn.original_cost, 22);
        assert_eq!(r_div_nn.optimized_cost, 3);
        eval_eq_on_range(&div_expr, &r_div_nn.optimized, "x", 0..=64);

        let r_rem_nn = optimize_expr_egraph(&rem_expr, &nn);
        assert_eq!(r_rem_nn.optimized, EExpr::bit_and(EExpr::v("x"), 15));
        assert_eq!(r_rem_nn.original_cost, 22);
        assert_eq!(r_rem_nn.optimized_cost, 3);
        eval_eq_on_range(&rem_expr, &r_rem_nn.optimized, "x", 0..=64);

        // Potentially negative: MUST NOT strength-reduce (soundness guard).
        let empty = BTreeSet::new();
        let r_div_signed = optimize_expr_egraph(&div_expr, &empty);
        assert_eq!(r_div_signed.optimized, div_expr);
        let r_rem_signed = optimize_expr_egraph(&rem_expr, &empty);
        assert_eq!(r_rem_signed.optimized, rem_expr);

        // Verify negative semantics actually differ from bitwise shifts/masks.
        let mut neg_env = BTreeMap::new();
        neg_env.insert("x".to_string(), -5);
        assert_eq!(div_expr.eval(&neg_env), Some(0));
        assert_eq!(EExpr::shr_expr(EExpr::v("x"), 3).eval(&neg_env), Some(-1));
        assert_eq!(rem_expr.eval(&neg_env), Some(-5));
        assert_eq!(EExpr::bit_and(EExpr::v("x"), 15).eval(&neg_env), Some(11));
    }

    #[test]
    fn test_algebraic_identities_and_cancellation() {
        let empty = BTreeSet::new();

        // (x + y) - y -> x
        let e1 = EExpr::sub_expr(EExpr::add_expr(EExpr::v("x"), EExpr::v("y")), EExpr::v("y"));
        assert_eq!(optimize_expr_egraph(&e1, &empty).optimized, EExpr::v("x"));

        // (y + x) - y -> x (relies on commutativity of +)
        let e2 = EExpr::sub_expr(EExpr::add_expr(EExpr::v("y"), EExpr::v("x")), EExpr::v("y"));
        assert_eq!(optimize_expr_egraph(&e2, &empty).optimized, EExpr::v("x"));

        // ((x + 0) * 1) - 0 -> x
        let e3 = EExpr::sub_expr(
            EExpr::mul_expr(EExpr::add_expr(EExpr::v("x"), EExpr::c(0)), EExpr::c(1)),
            EExpr::c(0),
        );
        assert_eq!(optimize_expr_egraph(&e3, &empty).optimized, EExpr::v("x"));

        // (x * 0) + (y - y) -> 0
        let e4 = EExpr::add_expr(
            EExpr::mul_expr(EExpr::v("x"), EExpr::c(0)),
            EExpr::sub_expr(EExpr::v("y"), EExpr::v("y")),
        );
        assert_eq!(optimize_expr_egraph(&e4, &empty).optimized, EExpr::c(0));

        // --x -> x
        let e5 = EExpr::neg_expr(EExpr::neg_expr(EExpr::v("x")));
        assert_eq!(optimize_expr_egraph(&e5, &empty).optimized, EExpr::v("x"));
    }

    #[test]
    fn test_constant_folding_and_checked_overflow_safety() {
        let empty = BTreeSet::new();

        // (3 + 5) * (10 - 2) / 4 -> 16
        let expr = EExpr::div_expr(
            EExpr::mul_expr(
                EExpr::add_expr(EExpr::c(3), EExpr::c(5)),
                EExpr::sub_expr(EExpr::c(10), EExpr::c(2)),
            ),
            EExpr::c(4),
        );
        let rep = optimize_expr_egraph(&expr, &empty);
        assert_eq!(rep.optimized, EExpr::c(16));
        assert_eq!(rep.optimized_cost, 1);

        // Division by zero must not panic or fold to a bogus value.
        let div_zero = EExpr::div_expr(EExpr::c(10), EExpr::c(0));
        let rep_dz = optimize_expr_egraph(&div_zero, &empty);
        assert_eq!(rep_dz.optimized, div_zero);

        // Signed overflow must not panic or wrap.
        let overflow = EExpr::add_expr(EExpr::c(i128::MAX), EExpr::c(1));
        let rep_ov = optimize_expr_egraph(&overflow, &empty);
        assert_eq!(rep_ov.optimized.eval(&BTreeMap::new()), None);
    }

    #[test]
    fn test_congruence_closure_rebuild_invariant() {
        let mut eg = EGraph::new();
        let a = eg.add(ENode::Var("a".to_string()));
        let b = eg.add(ENode::Var("b".to_string()));
        let c = eg.add(ENode::Var("c".to_string()));
        let d = eg.add(ENode::Var("d".to_string()));

        let add_ac = eg.add(ENode::Add(a, c));
        let add_bc = eg.add(ENode::Add(b, c));
        let mul_1 = eg.add(ENode::Mul(add_ac, d));
        let mul_2 = eg.add(ENode::Mul(add_bc, d));

        assert_ne!(eg.find(add_ac), eg.find(add_bc));
        assert_ne!(eg.find(mul_1), eg.find(mul_2));

        eg.union(a, b);
        let merges = eg.rebuild();

        assert!(
            merges >= 2,
            "expected upward congruence merges, got {}",
            merges
        );
        assert_eq!(eg.find(a), eg.find(b));
        assert_eq!(eg.find(add_ac), eg.find(add_bc));
        assert_eq!(eg.find(mul_1), eg.find(mul_2));
        assert_eq!(eg.check_invariants(), Ok(()));
    }

    #[test]
    fn test_mixed_shift_and_mul_phase_ordering() {
        let nn = non_neg(&["x"]);

        // Even if (x * 2) was already lowered to (x << 1) upstream, the E-Graph
        // still recovers global optimality: (x << 1) + (x * 6) -> x << 3.
        let expr1 = EExpr::add_expr(
            EExpr::shl_expr(EExpr::v("x"), 1),
            EExpr::mul_expr(EExpr::v("x"), EExpr::c(6)),
        );
        let r1 = optimize_expr_egraph(&expr1, &nn);
        assert_eq!(r1.optimized, EExpr::shl_expr(EExpr::v("x"), 3));
        eval_eq_on_range(&expr1, &r1.optimized, "x", 0..=20);

        // (x * 2) * 4 -> x * 8 -> x << 3
        let expr2 = EExpr::mul_expr(EExpr::mul_expr(EExpr::v("x"), EExpr::c(2)), EExpr::c(4));
        let r2 = optimize_expr_egraph(&expr2, &nn);
        assert_eq!(r2.optimized, EExpr::shl_expr(EExpr::v("x"), 3));
        eval_eq_on_range(&expr2, &r2.optimized, "x", 0..=20);
    }

    #[test]
    fn test_cost_model_exact_integer_weights_and_double_var() {
        let model = CostModel::default();
        assert_eq!(model.const_cost, 1);
        assert_eq!(model.var_cost, 1);
        assert_eq!(model.add_cost, 2);
        assert_eq!(model.sub_cost, 2);
        assert_eq!(model.shl_cost, 2);
        assert_eq!(model.shr_cost, 2);
        assert_eq!(model.bit_and_cost, 2);
        assert_eq!(model.mul_cost, 6);
        assert_eq!(model.div_cost, 20);
        assert_eq!(model.rem_cost, 20);

        // x + x (cost 4) vs x * 2 (cost 8) vs x << 1 (cost 3):
        let expr = EExpr::add_expr(EExpr::v("x"), EExpr::v("x"));

        // Without non-negative proof, x + x (cost 4) beats x * 2 (cost 8).
        let r_signed = optimize_expr_egraph(&expr, &BTreeSet::new());
        assert_eq!(r_signed.optimized, expr);
        assert_eq!(r_signed.optimized_cost, 4);

        // With non-negative proof, x << 1 (cost 3) beats x + x (cost 4).
        let r_nn = optimize_expr_egraph(&expr, &non_neg(&["x"]));
        assert_eq!(r_nn.optimized, EExpr::shl_expr(EExpr::v("x"), 1));
        assert_eq!(r_nn.optimized_cost, 3);
    }

    #[test]
    fn test_determinism_and_budget_limits() {
        let expr = EExpr::add_expr(
            EExpr::mul_expr(EExpr::v("x"), EExpr::c(2)),
            EExpr::mul_expr(EExpr::v("x"), EExpr::c(6)),
        );
        let nn = non_neg(&["x"]);

        let r1 = optimize_expr_egraph(&expr, &nn);
        let r2 = optimize_expr_egraph(&expr, &nn);
        assert_eq!(r1, r2);

        // Tight node cap terminates cleanly without panicking and never regresses cost.
        let r_tight = optimize_expr_egraph_with_config(&expr, &nn, &CostModel::default(), 32, 6);
        assert_eq!(r_tight.stats.stop_reason, SaturationStopReason::NodeLimit);
        assert!(r_tight.optimized_cost <= r_tight.original_cost);

        // Zero iterations terminates cleanly with IterLimit.
        let r_zero = optimize_expr_egraph_with_config(&expr, &nn, &CostModel::default(), 0, 4096);
        assert_eq!(r_zero.stats.stop_reason, SaturationStopReason::IterLimit);
        assert_eq!(r_zero.optimized, expr);
    }

    #[test]
    fn test_nested_zone_a_expression_global_optimization() {
        // ((y * 5 + y * 3) - (y << 3)) + (z % 8) + ((x * 2 + x * 6) / 4)
        // With x, y, z non-negative:
        // - (y * 5 + y * 3) - (y << 3) -> (y << 3) - (y << 3) -> 0
        // - z % 8 -> z & 7
        // - (x * 2 + x * 6) / 4 -> (x << 3) >> 2
        let y_cancel = EExpr::sub_expr(
            EExpr::add_expr(
                EExpr::mul_expr(EExpr::v("y"), EExpr::c(5)),
                EExpr::mul_expr(EExpr::v("y"), EExpr::c(3)),
            ),
            EExpr::shl_expr(EExpr::v("y"), 3),
        );
        let z_rem = EExpr::rem_expr(EExpr::v("z"), EExpr::c(8));
        let x_part = EExpr::div_expr(
            EExpr::add_expr(
                EExpr::mul_expr(EExpr::v("x"), EExpr::c(2)),
                EExpr::mul_expr(EExpr::v("x"), EExpr::c(6)),
            ),
            EExpr::c(4),
        );
        let expr = EExpr::add_expr(EExpr::add_expr(y_cancel, z_rem), x_part);
        let nn = non_neg(&["x", "y", "z"]);

        let report = optimize_expr_egraph(&expr, &nn);
        assert!(
            report.optimized_cost < 15,
            "expected dramatic cost reduction, got cost {} for {:?}",
            report.optimized_cost,
            report.optimized
        );
        assert!(report.cost_saved >= 40);

        for x in 0..=10 {
            for y in 0..=10 {
                for z in 0..=15 {
                    let mut env = BTreeMap::new();
                    env.insert("x".to_string(), x);
                    env.insert("y".to_string(), y);
                    env.insert("z".to_string(), z);
                    assert_eq!(report.original.eval(&env), report.optimized.eval(&env));
                }
            }
        }
    }
}
