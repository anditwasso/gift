//! Deterministic Fuel-Bounded E-Graph Equality Saturation & Congruence Closure
//! Optimizer for GPQ-SSA (`UpqFunctionArena` / `UpqModule`).
//!
//! Built on [`crate::unified_kernel::UnionFind`] and [`crate::unified_kernel::node_operand_ids`]
//! with deterministic `BTreeMap`/`BTreeSet` hashconsing, congruence closure,
//! explicit fuel bounds (`EGraphConfig`), sound algebraic rewrites, and
//! Bellman-Ford cost-model extraction.
//!
//! Under the default `industrial-wheels` feature, [`optimize_function_egraph`] lifts
//! eligible pure arithmetic/bitwise DAGs directly into `egg::EGraph<GiftMath, ()>`,
//! runs `egg::Runner` with sound rewrite rules only, and extracts lowest-cost expressions.
//! With `--no-default-features`, falls back to the built-in zero-dependency `EGraph`.
//! `#![forbid(unsafe_code)]`; zero `HashMap`/`HashSet`.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::module::{CmpPred, TY_BOOL, TY_I64, UpqModule};
use crate::span::DebugSpan;
use crate::unified_kernel::{UnionFind, node_operand_ids};
use crate::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

/// Canonical equivalence-class identifier inside an [`EGraph`].
#[repr(transparent)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct EClassId(pub u32);

impl EClassId {
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Pure arithmetic, bitwise, shift, and comparison E-node vocabulary for UPQ SSA.
/// Variant ordering defines deterministic tie-breaking during extraction.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ENode {
    ConstInt(i64),
    ConstBool(bool),
    Var(u32),
    Neg(EClassId),
    Not(EClassId),
    Shl(EClassId, EClassId),
    AShr(EClassId, EClassId),
    LShr(EClassId, EClassId),
    Add(EClassId, EClassId),
    Sub(EClassId, EClassId),
    And(EClassId, EClassId),
    Or(EClassId, EClassId),
    Xor(EClassId, EClassId),
    Eq(EClassId, EClassId),
    Ne(EClassId, EClassId),
    SLt(EClassId, EClassId),
    SLe(EClassId, EClassId),
    Mul(EClassId, EClassId),
    SDiv(EClassId, EClassId),
    SRem(EClassId, EClassId),
}

#[derive(Copy, Clone, Eq, PartialEq)]
enum SelfRule {
    None,
    Identity,
    Zero,
    True,
    False,
}

struct BinOpSpec {
    #[cfg_attr(not(feature = "industrial-wheels"), allow(dead_code))]
    name: &'static str,
    #[cfg_attr(not(feature = "industrial-wheels"), allow(dead_code))]
    sym: &'static str,
    op: OpCode,
    imm_c: u32,
    pure: bool,
    comm: bool,
    assoc: bool,
    right_id: Option<i64>,
    absorb: Option<i64>,
    self_rule: SelfRule,
    ctor: fn(EClassId, EClassId) -> ENode,
}

const fn binop(
    name: &'static str,
    sym: &'static str,
    op: OpCode,
    imm_c: u32,
    pure: bool,
    comm: bool,
    assoc: bool,
    right_id: Option<i64>,
    absorb: Option<i64>,
    self_rule: SelfRule,
    ctor: fn(EClassId, EClassId) -> ENode,
) -> BinOpSpec {
    BinOpSpec {
        name,
        sym,
        op,
        imm_c,
        pure,
        comm,
        assoc,
        right_id,
        absorb,
        self_rule,
        ctor,
    }
}

const BINOP_SPECS: [BinOpSpec; 15] = [
    binop(
        "add",
        "+",
        OpCode::IAdd,
        0,
        true,
        true,
        false,
        Some(0),
        None,
        SelfRule::None,
        ENode::Add,
    ),
    binop(
        "sub",
        "-",
        OpCode::ISub,
        0,
        true,
        false,
        false,
        Some(0),
        None,
        SelfRule::Zero,
        ENode::Sub,
    ),
    binop(
        "mul",
        "*",
        OpCode::IMul,
        0,
        true,
        true,
        false,
        Some(1),
        Some(0),
        SelfRule::None,
        ENode::Mul,
    ),
    binop(
        "sdiv",
        "/",
        OpCode::IDivS,
        0,
        false,
        false,
        false,
        Some(1),
        None,
        SelfRule::None,
        ENode::SDiv,
    ),
    binop(
        "srem",
        "%",
        OpCode::IRemS,
        0,
        false,
        false,
        false,
        None,
        None,
        SelfRule::None,
        ENode::SRem,
    ),
    binop(
        "and",
        "&",
        OpCode::BitAnd,
        0,
        true,
        true,
        true,
        Some(-1),
        Some(0),
        SelfRule::Identity,
        ENode::And,
    ),
    binop(
        "or",
        "|",
        OpCode::BitOr,
        0,
        true,
        true,
        true,
        Some(0),
        Some(-1),
        SelfRule::Identity,
        ENode::Or,
    ),
    binop(
        "xor",
        "^",
        OpCode::BitXor,
        0,
        true,
        true,
        true,
        Some(0),
        None,
        SelfRule::Zero,
        ENode::Xor,
    ),
    binop(
        "shl",
        "<<",
        OpCode::Shl,
        0,
        true,
        false,
        false,
        Some(0),
        None,
        SelfRule::None,
        ENode::Shl,
    ),
    binop(
        "ashr",
        ">>",
        OpCode::ShrS,
        0,
        true,
        false,
        false,
        Some(0),
        None,
        SelfRule::None,
        ENode::AShr,
    ),
    binop(
        "lshr",
        ">>>",
        OpCode::ShrU,
        0,
        true,
        false,
        false,
        Some(0),
        None,
        SelfRule::None,
        ENode::LShr,
    ),
    binop(
        "eq",
        "==",
        OpCode::ICmp,
        CmpPred::Eq.as_u32(),
        true,
        true,
        false,
        None,
        None,
        SelfRule::True,
        ENode::Eq,
    ),
    binop(
        "ne",
        "!=",
        OpCode::ICmp,
        CmpPred::Ne.as_u32(),
        true,
        true,
        false,
        None,
        None,
        SelfRule::False,
        ENode::Ne,
    ),
    binop(
        "slt",
        "<",
        OpCode::ICmp,
        CmpPred::LtS.as_u32(),
        true,
        false,
        false,
        None,
        None,
        SelfRule::False,
        ENode::SLt,
    ),
    binop(
        "sle",
        "<=",
        OpCode::ICmp,
        CmpPred::LeS.as_u32(),
        true,
        false,
        false,
        None,
        None,
        SelfRule::True,
        ENode::SLe,
    ),
];

fn upq_binop_index(op: OpCode, imm_c: u32) -> Option<usize> {
    BINOP_SPECS
        .iter()
        .position(|s| s.op == op && (op != OpCode::ICmp || s.imm_c == imm_c))
}

impl ENode {
    const fn binop_parts(self) -> Option<(usize, EClassId, EClassId)> {
        match self {
            Self::Add(a, b) => Some((0, a, b)),
            Self::Sub(a, b) => Some((1, a, b)),
            Self::Mul(a, b) => Some((2, a, b)),
            Self::SDiv(a, b) => Some((3, a, b)),
            Self::SRem(a, b) => Some((4, a, b)),
            Self::And(a, b) => Some((5, a, b)),
            Self::Or(a, b) => Some((6, a, b)),
            Self::Xor(a, b) => Some((7, a, b)),
            Self::Shl(a, b) => Some((8, a, b)),
            Self::AShr(a, b) => Some((9, a, b)),
            Self::LShr(a, b) => Some((10, a, b)),
            Self::Eq(a, b) => Some((11, a, b)),
            Self::Ne(a, b) => Some((12, a, b)),
            Self::SLt(a, b) => Some((13, a, b)),
            Self::SLe(a, b) => Some((14, a, b)),
            _ => None,
        }
    }

    /// Maps every child [`EClassId`] through `f`, returning the transformed node.
    #[must_use]
    pub fn map_children(self, mut f: impl FnMut(EClassId) -> EClassId) -> Self {
        if let Some((idx, a, b)) = self.binop_parts() {
            return (BINOP_SPECS[idx].ctor)(f(a), f(b));
        }
        match self {
            Self::Neg(a) => Self::Neg(f(a)),
            Self::Not(a) => Self::Not(f(a)),
            _ => self,
        }
    }

    /// Invokes `f` on every child [`EClassId`] of this E-node.
    pub fn for_each_child(self, mut f: impl FnMut(EClassId)) {
        let _ = self.map_children(|c| {
            f(c);
            c
        });
    }

    /// Maps binary E-nodes to `(OpCode, is_pure, imm_c, a, b)`.
    const fn to_upq_binop(self) -> Option<(OpCode, bool, u32, EClassId, EClassId)> {
        let Some((idx, a, b)) = self.binop_parts() else {
            return None;
        };
        let s = &BINOP_SPECS[idx];
        Some((s.op, s.pure, s.imm_c, a, b))
    }
}

/// Explicit fuel bounds for deterministic, fail-closed equality saturation.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct EGraphConfig {
    pub max_enodes: usize,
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
    pub iterations: usize,
    pub enodes_created: usize,
    pub eclasses_merged: usize,
    pub rewrites_applied: usize,
    pub nodes_rewritten: usize,
    pub fuel_exhausted: bool,
}

impl EGraphStats {
    pub fn merge(&mut self, other: Self) {
        self.iterations += other.iterations;
        self.enodes_created += other.enodes_created;
        self.eclasses_merged += other.eclasses_merged;
        self.rewrites_applied += other.rewrites_applied;
        self.nodes_rewritten += other.nodes_rewritten;
        self.fuel_exhausted |= other.fuel_exhausted;
    }
}

/// Latency-aware deterministic extraction cost model for [`ENode`] operators.
///
/// Weights reflect hardware execution latency tiers (scaled so leaves = 1):
/// leaves (`1`) < single-cycle ALU & shifts (`2`) < integer multiply (`6`)
/// < integer division / remainder (`20`), strictly preferring `Shl`/`Add`
/// over `Mul`/`SDiv`/`SRem`.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct CostModel {
    pub const_int: u32,
    pub const_bool: u32,
    pub var: u32,
    pub add: u32,
    pub sub: u32,
    pub mul: u32,
    pub sdiv: u32,
    pub srem: u32,
    pub bit_and: u32,
    pub bit_or: u32,
    pub bit_xor: u32,
    pub shl: u32,
    pub ashr: u32,
    pub lshr: u32,
    pub neg: u32,
    pub not: u32,
    pub cmp: u32,
}

impl Default for CostModel {
    fn default() -> Self {
        Self::latency_aware()
    }
}

impl CostModel {
    /// Returns the default latency-aware cost model that strictly prefers
    /// `Shl`/`Add` over `Mul`/`SDiv`/`SRem`.
    #[must_use]
    pub const fn latency_aware() -> Self {
        Self {
            const_int: 1,
            const_bool: 1,
            var: 1,
            add: 2,
            sub: 2,
            mul: 6,
            sdiv: 20,
            srem: 20,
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

/// Equivalence class containing equivalent canonical [`ENode`]s and upward
/// parent pointers for congruence closure.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct EClass {
    pub id: EClassId,
    pub nodes: BTreeSet<ENode>,
    pub is_secret: bool,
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

    pub fn canonicalize(&mut self, id: EClassId) -> EClassId {
        EClassId(self.uf.find(id.raw()))
    }
    #[must_use]
    pub fn find_const(&self, id: EClassId) -> EClassId {
        EClassId(self.uf.find_const(id.raw()))
    }
    pub fn equiv(&mut self, a: EClassId, b: EClassId) -> bool {
        self.uf.same_set(a.raw(), b.raw())
    }
    #[must_use]
    pub fn class_count(&self) -> usize {
        self.classes.len()
    }
    #[must_use]
    pub fn enode_count(&self) -> usize {
        self.hashcons.len()
    }
    #[must_use]
    pub const fn is_fuel_exhausted(&self) -> bool {
        self.fuel_exhausted
    }
    pub fn class(&self, id: EClassId) -> Option<&EClass> {
        self.classes.get(&self.find_const(id))
    }

    /// Marks the equivalence class of `id` as carrying constant-time secret taint (`IS_CT_SECRET`).
    pub fn mark_secret(&mut self, id: EClassId) {
        let root = self.canonicalize(id);
        if let Some(cls) = self.classes.get_mut(&root) {
            cls.is_secret = true;
        }
    }

    /// Returns `true` if the equivalence class of `id` carries `IS_CT_SECRET` taint.
    #[must_use]
    pub fn is_secret(&self, id: EClassId) -> bool {
        self.class(id).is_some_and(|c| c.is_secret)
    }

    fn canonicalize_enode(&mut self, enode: ENode) -> ENode {
        enode.map_children(|c| self.canonicalize(c))
    }

    fn snapshot_stats(&self, fuel_exhausted: bool) -> EGraphStats {
        EGraphStats {
            enodes_created: self.enodes_created,
            eclasses_merged: self.eclasses_merged,
            fuel_exhausted,
            ..EGraphStats::default()
        }
    }

    /// Interns `enode` via deterministic hashconsing, returning `None` fail-closed
    /// when `config.max_enodes` is exhausted.
    pub fn add(&mut self, enode: ENode) -> Option<EClassId> {
        let canon = self.canonicalize_enode(enode);
        if let Some(&existing) = self.hashcons.get(&canon) {
            return Some(self.canonicalize(existing));
        }
        if self.hashcons.len() >= self.config.max_enodes {
            self.fuel_exhausted = true;
            return None;
        }
        let id = EClassId(self.uf.push());
        self.hashcons.insert(canon, id);
        self.enodes_created += 1;
        self.classes.insert(
            id,
            EClass {
                id,
                nodes: BTreeSet::from([canon]),
                is_secret: false,
                parents: BTreeSet::new(),
            },
        );
        canon.for_each_child(|child_root| {
            if let Some(child_class) = self.classes.get_mut(&child_root) {
                child_class.parents.insert((canon, id));
            }
        });
        Some(id)
    }

    /// Merges the equivalence classes of `a` and `b`, scheduling congruence repair.
    pub fn union(&mut self, a: EClassId, b: EClassId) -> EClassId {
        let (ra, rb) = (self.canonicalize(a), self.canonicalize(b));
        if ra == rb {
            return ra;
        }
        let root = EClassId(self.uf.union(ra.raw(), rb.raw()));
        let child = if root == ra { rb } else { ra };
        self.eclasses_merged += 1;
        if let Some(child_class) = self.classes.remove(&child)
            && let Some(root_class) = self.classes.get_mut(&root)
        {
            root_class.nodes.extend(child_class.nodes);
            root_class.is_secret |= child_class.is_secret;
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
                todo.insert(self.canonicalize(id));
            }
            for id in todo {
                self.repair(id);
            }
        }
    }

    fn repair(&mut self, id: EClassId) {
        let root = self.canonicalize(id);
        let Some(cls) = self.classes.get_mut(&root) else {
            return;
        };
        let parents = core::mem::take(&mut cls.parents);
        for &(p_node, _) in &parents {
            if p_node != self.canonicalize_enode(p_node) {
                self.hashcons.remove(&p_node);
            }
        }
        let mut new_parents: BTreeMap<ENode, EClassId> = BTreeMap::new();
        for (p_node, p_class) in parents {
            let (canon_p, canon_class) =
                (self.canonicalize_enode(p_node), self.canonicalize(p_class));
            if p_node != canon_p
                && let Some(cls) = self.classes.get_mut(&canon_class)
            {
                cls.nodes.remove(&p_node);
                cls.nodes.insert(canon_p);
            }
            let mut target = canon_class;
            for existing in [
                self.hashcons.get(&canon_p).copied(),
                new_parents.get(&canon_p).copied(),
            ]
            .into_iter()
            .flatten()
            {
                let existing_canon = self.canonicalize(existing);
                if existing_canon != target {
                    target = self.union(target, existing_canon);
                }
            }
            self.hashcons.insert(canon_p, target);
            new_parents.insert(canon_p, target);
        }
        let final_root = self.canonicalize(root);
        let canon_parents: Vec<_> = new_parents
            .into_iter()
            .map(|(p_node, p_class)| (p_node, self.canonicalize(p_class)))
            .collect();
        if let Some(cls) = self.classes.get_mut(&final_root) {
            cls.parents.extend(canon_parents);
        }
    }

    /// Runs fuel-bounded equality saturation until fixpoint or fuel exhaustion.
    pub fn saturate(&mut self) -> EGraphStats {
        let mut stats = self.snapshot_stats(self.fuel_exhausted);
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
            let prev = (self.eclasses_merged, self.enodes_created);
            let actions = self.collect_rewrites();
            stats.rewrites_applied += self.apply_rewrites(actions);
            self.rebuild();
            if self.fuel_exhausted {
                break;
            }
            if (self.eclasses_merged, self.enodes_created) == prev {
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
        let (mut const_ints, mut const_bools) = (BTreeMap::new(), BTreeMap::new());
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
            if cls.is_secret {
                continue;
            }
            for &enode in &cls.nodes {
                self.collect_enode_rewrites(cid, enode, &const_ints, &const_bools, &mut actions);
            }
        }
        actions
    }

    fn collect_const_reassoc_add(
        &self,
        cid: EClassId,
        a: EClassId,
        b: EClassId,
        const_ints: &BTreeMap<EClassId, i64>,
        actions: &mut Vec<RewriteAction>,
    ) {
        // Only same-sign non-overflowing constant reassociation is overflow-preserving
        // for trapping signed integer addition: `(x + c1) + c2` traps iff `x + (c1 + c2)` traps.
        for (inner_cid, outer_const_cid) in [(a, b), (b, a)] {
            let Some(&c2) = const_ints.get(&outer_const_cid) else {
                continue;
            };
            let Some(inner_cls) = self.classes.get(&inner_cid) else {
                continue;
            };
            if c2 == 0 || inner_cls.is_secret {
                continue;
            }
            for &inner_node in &inner_cls.nodes {
                let ENode::Add(x, y) = inner_node else {
                    continue;
                };
                for (var_cid, inner_const_cid) in [(x, y), (y, x)] {
                    if let Some(&c1) = const_ints.get(&inner_const_cid)
                        && let Some(sum) = same_sign_checked_add(c1, c2)
                    {
                        actions.push(RewriteAction::AddConstAdd(cid, sum, var_cid));
                    }
                }
            }
        }
    }

    fn collect_enode_rewrites(
        &self,
        cid: EClassId,
        enode: ENode,
        const_ints: &BTreeMap<EClassId, i64>,
        const_bools: &BTreeMap<EClassId, bool>,
        actions: &mut Vec<RewriteAction>,
    ) {
        use RewriteAction as R;
        if let Some(folded) = try_fold_enode(enode, const_ints, const_bools) {
            actions.push(R::AddAndUnion(cid, folded));
        }
        let is_const = |id: EClassId, val: i64| const_ints.get(&id) == Some(&val);
        if let Some((idx, a, b)) = enode.binop_parts() {
            let s = &BINOP_SPECS[idx];
            if s.comm && a != b {
                actions.push(R::AddAndUnion(cid, (s.ctor)(b, a)));
            }
            if s.assoc {
                for (side, other, inner_on_left) in [(a, b, false), (b, a, true)] {
                    if let Some(side_cls) = self.classes.get(&side)
                        && !side_cls.is_secret
                    {
                        for &inner in &side_cls.nodes {
                            if let Some((inner_idx, x, y)) = inner.binop_parts()
                                && inner_idx == idx
                            {
                                let (ia, ib, oo) = if inner_on_left {
                                    (other, x, y)
                                } else {
                                    (y, other, x)
                                };
                                actions.push(R::AddAssoc(cid, idx, ia, ib, oo, inner_on_left));
                            }
                        }
                    }
                }
            }
            if let Some(id_val) = s.right_id {
                if is_const(b, id_val) {
                    actions.push(R::UnionExisting(cid, a));
                }
                if s.comm && is_const(a, id_val) {
                    actions.push(R::UnionExisting(cid, b));
                }
            }
            if let Some(abs_val) = s.absorb
                && (is_const(b, abs_val) || is_const(a, abs_val))
            {
                actions.push(R::AddAndUnion(cid, ENode::ConstInt(abs_val)));
            }
            if a == b {
                match s.self_rule {
                    SelfRule::None => {}
                    SelfRule::Identity => actions.push(R::UnionExisting(cid, a)),
                    SelfRule::Zero => actions.push(R::AddAndUnion(cid, ENode::ConstInt(0))),
                    SelfRule::True => actions.push(R::AddAndUnion(cid, ENode::ConstBool(true))),
                    SelfRule::False => actions.push(R::AddAndUnion(cid, ENode::ConstBool(false))),
                }
            }
            if matches!(enode, ENode::Add(_, _)) {
                self.collect_const_reassoc_add(cid, a, b, const_ints, actions);
            }
        } else if let ENode::Not(a) = enode
            && let Some(cls_a) = self.classes.get(&a)
            && !cls_a.is_secret
        {
            for &na in &cls_a.nodes {
                if let ENode::Not(x) = na {
                    actions.push(R::UnionExisting(cid, x));
                }
            }
        }
    }

    fn union_and_count(&mut self, target: EClassId, new_id: EClassId, prev_enodes: usize) -> usize {
        let merged = !self.equiv(target, new_id);
        if merged {
            self.union(target, new_id);
        }
        usize::from(merged || self.enodes_created > prev_enodes)
    }

    fn apply_rewrites(&mut self, actions: Vec<RewriteAction>) -> usize {
        let mut applied = 0usize;
        for action in actions {
            if self.fuel_exhausted {
                break;
            }
            let prev = self.enodes_created;
            match action {
                RewriteAction::UnionExisting(target, other) => {
                    if !self.equiv(target, other) {
                        self.union(target, other);
                        applied += 1;
                    }
                }
                RewriteAction::AddAndUnion(target, enode) => {
                    let Some(new_id) = self.add(enode) else { break };
                    applied += self.union_and_count(target, new_id, prev);
                }
                RewriteAction::AddConstAdd(target, const_val, lhs) => {
                    let Some(cid) = self.add(ENode::ConstInt(const_val)) else {
                        break;
                    };
                    let Some(new_id) = self.add(ENode::Add(lhs, cid)) else {
                        break;
                    };
                    applied += self.union_and_count(target, new_id, prev);
                }
                RewriteAction::AddAssoc(target, idx, ia, ib, oo, inner_on_left) => {
                    let ctor = BINOP_SPECS[idx].ctor;
                    let Some(inner_id) = self.add(ctor(ia, ib)) else {
                        break;
                    };
                    let outer = if inner_on_left {
                        ctor(inner_id, oo)
                    } else {
                        ctor(oo, inner_id)
                    };
                    let Some(new_id) = self.add(outer) else { break };
                    applied += self.union_and_count(target, new_id, prev);
                }
            }
        }
        applied
    }

    /// Computes minimum-cost representative [`ENode`] per canonical [`EClassId`]
    /// using fixed-point Bellman-Ford relaxation with deterministic [`ENode`] tie-breaking.
    #[must_use]
    pub fn extract(&mut self, cost_model: &CostModel) -> BTreeMap<EClassId, (u64, ENode)> {
        self.rebuild();
        let mut best: BTreeMap<EClassId, (u64, ENode)> = BTreeMap::new();
        for _ in 0..self.classes.len().saturating_add(1) {
            let mut changed = false;
            for (&cid, cls) in &self.classes {
                for &enode in &cls.nodes {
                    let Some(cost) = eval_enode_cost(enode, cost_model, &self.uf, &best) else {
                        continue;
                    };
                    if best
                        .get(&cid)
                        .is_none_or(|&(cur_cost, cur_node)| (cost, enode) < (cur_cost, cur_node))
                    {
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

enum RewriteAction {
    UnionExisting(EClassId, EClassId),
    AddAndUnion(EClassId, ENode),
    AddConstAdd(EClassId, i64, EClassId),
    AddAssoc(EClassId, usize, EClassId, EClassId, EClassId, bool),
}

const fn same_sign_checked_add(c1: i64, c2: i64) -> Option<i64> {
    if (c1 > 0 && c2 > 0) || (c1 < 0 && c2 < 0) {
        c1.checked_add(c2)
    } else {
        None
    }
}

fn try_fold_enode(
    enode: ENode,
    const_ints: &BTreeMap<EClassId, i64>,
    const_bools: &BTreeMap<EClassId, bool>,
) -> Option<ENode> {
    let ci = |id: EClassId| const_ints.get(&id).copied();
    let cb = |id: EClassId| const_bools.get(&id).copied();
    let ci2 = |a, b| Some((ci(a)?, ci(b)?));
    let cb2 = |a, b| Some((cb(a)?, cb(b)?));
    let bit = |a, b, fi: fn(i64, i64) -> i64, fb: fn(bool, bool) -> bool| {
        ci2(a, b)
            .map(|(l, r)| ENode::ConstInt(fi(l, r)))
            .or_else(|| cb2(a, b).map(|(l, r)| ENode::ConstBool(fb(l, r))))
    };
    let shift = |a, b, f: fn(i64, u32) -> i64| {
        ci2(a, b)
            .filter(|&(_, r)| (0..64).contains(&r))
            .map(|(l, r)| ENode::ConstInt(f(l, r as u32)))
    };
    let eq_ne = |a, b, fi: fn(i64, i64) -> bool, fb: fn(bool, bool) -> bool| {
        ci2(a, b)
            .map(|(l, r)| ENode::ConstBool(fi(l, r)))
            .or_else(|| cb2(a, b).map(|(l, r)| ENode::ConstBool(fb(l, r))))
    };

    match enode {
        ENode::Neg(a) => ci(a).and_then(i64::checked_neg).map(ENode::ConstInt),
        ENode::Not(a) => ci(a)
            .map(|v| ENode::ConstInt(!v))
            .or_else(|| cb(a).map(|b| ENode::ConstBool(!b))),
        ENode::Add(a, b) => ci2(a, b).and_then(|(l, r)| l.checked_add(r).map(ENode::ConstInt)),
        ENode::Sub(a, b) => ci2(a, b).and_then(|(l, r)| l.checked_sub(r).map(ENode::ConstInt)),
        ENode::Mul(a, b) => ci2(a, b).and_then(|(l, r)| l.checked_mul(r).map(ENode::ConstInt)),
        ENode::SDiv(a, b) => ci2(a, b).and_then(|(l, r)| l.checked_div(r).map(ENode::ConstInt)),
        ENode::SRem(a, b) => ci2(a, b).and_then(|(l, r)| l.checked_rem(r).map(ENode::ConstInt)),
        ENode::And(a, b) => bit(a, b, |l, r| l & r, |l, r| l & r),
        ENode::Or(a, b) => bit(a, b, |l, r| l | r, |l, r| l | r),
        ENode::Xor(a, b) => bit(a, b, |l, r| l ^ r, |l, r| l ^ r),
        ENode::Shl(a, b) => shift(a, b, i64::wrapping_shl),
        ENode::AShr(a, b) => shift(a, b, i64::wrapping_shr),
        ENode::LShr(a, b) => shift(a, b, |l, r| ((l as u64).wrapping_shr(r)) as i64),
        ENode::Eq(a, b) => eq_ne(a, b, |l, r| l == r, |l, r| l == r),
        ENode::Ne(a, b) => eq_ne(a, b, |l, r| l != r, |l, r| l != r),
        ENode::SLt(a, b) => ci2(a, b).map(|(l, r)| ENode::ConstBool(l < r)),
        ENode::SLe(a, b) => ci2(a, b).map(|(l, r)| ENode::ConstBool(l <= r)),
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
        if let Some(&(child_cost, _)) = best.get(&EClassId(uf.find_const(c.raw()))) {
            total = total.saturating_add(child_cost);
        } else {
            missing = true;
        }
    });
    (!missing).then_some(total)
}

// ============================================================================
// UPQ SSA Integration (UpqFunctionArena / UpqModule)
// ============================================================================

const PINNED_FLAGS: u16 = NodeFlags::IS_CFG_PINNED
    | NodeFlags::IS_CT_SECRET
    | NodeFlags::HAS_PROOF_OBL
    | NodeFlags::HAS_UNWIND_EDGE
    | NodeFlags::HAS_COV_HOOK;

/// Runs deterministic, fuel-bounded E-Graph equality saturation and cost-model
/// extraction over a single [`UpqFunctionArena`].
pub fn optimize_function_egraph(arena: &mut UpqFunctionArena, cfg: EGraphConfig) -> EGraphStats {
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
    let block_ranges: Vec<(usize, usize)> = if !arena.block_spans.is_empty() {
        arena
            .block_spans
            .iter()
            .map(|b| {
                (
                    b.node_start as usize,
                    b.node_start as usize + b.node_len as usize,
                )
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

    let mut exported = vec![false; n];
    let mut ops_buf = Vec::new();
    for (i, node) in arena.nodes.iter().enumerate() {
        let use_blk = node_block[i];
        node_operand_ids(arena, node, &mut ops_buf);
        for &op_raw in &ops_buf {
            if let Some(&def_blk) = node_block.get(op_raw as usize)
                && def_blk != use_blk
            {
                exported[op_raw as usize] = true;
            }
        }
    }

    let mut total_stats = EGraphStats::default();
    let mut block_plans = Vec::with_capacity(block_ranges.len());
    let mut any_improved = false;
    for &(start, end) in &block_ranges {
        let (plan_opt, blk_stats) = build_block_plan(arena, start, end, cfg, &cost_model);
        total_stats.merge(blk_stats);
        let kept = plan_opt.filter(|p| p.improved_nodes > 0);
        if let Some(ref plan) = kept {
            any_improved = true;
            total_stats.nodes_rewritten += plan.improved_nodes;
        }
        block_plans.push(kept);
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

/// Runs [`optimize_function_egraph`] on every function arena in `module`.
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

struct BlockPlan {
    node_to_class: BTreeMap<u32, EClassId>,
    class_meta: BTreeMap<EClassId, LiftMeta>,
    best: BTreeMap<EClassId, (u64, ENode)>,
    improved_nodes: usize,
}

trait LiftBackend {
    type Id: Copy + Ord;
    type Node;

    fn find(&mut self, id: Self::Id) -> Self::Id;
    fn add_node(&mut self, node: Self::Node) -> Option<Self::Id>;
    fn is_fuel_exhausted(&self) -> bool;
    fn make_const_int(&mut self, v: i64) -> Self::Node;
    fn make_const_bool(&mut self, b: bool) -> Self::Node;
    fn make_var(&mut self, raw: u32) -> Self::Node;
    fn make_unary(&self, is_neg: bool, a: Self::Id) -> Self::Node;
    fn make_binop(&self, binop_idx: usize, a: Self::Id, b: Self::Id) -> Self::Node;
    fn node_cost(&self, node: &Self::Node, cost_model: &CostModel) -> u64;
    fn mark_secret(&mut self, _id: Self::Id) {}
}

struct BlockLifter<'a, B: LiftBackend> {
    arena: &'a UpqFunctionArena,
    backend: B,
    node_to_id: BTreeMap<u32, B::Id>,
    id_meta: BTreeMap<B::Id, LiftMeta>,
    orig_costs: BTreeMap<u32, u64>,
    cost_model: &'a CostModel,
}

impl<'a, B: LiftBackend> BlockLifter<'a, B> {
    fn new(arena: &'a UpqFunctionArena, backend: B, cost_model: &'a CostModel) -> Self {
        Self {
            arena,
            backend,
            node_to_id: BTreeMap::new(),
            id_meta: BTreeMap::new(),
            orig_costs: BTreeMap::new(),
            cost_model,
        }
    }

    fn lift_operand(&mut self, op_raw: u32) -> Option<(B::Id, u64)> {
        if let Some(&id) = self.node_to_id.get(&op_raw) {
            let cost = self
                .orig_costs
                .get(&op_raw)
                .copied()
                .unwrap_or_else(|| u64::from(self.cost_model.var));
            return Some((self.backend.find(id), cost));
        }
        if let Some(op_node) = self.arena.nodes.get(op_raw as usize)
            && (op_node.flags & NodeFlags::IS_CT_SECRET) == 0
        {
            if let Some(v) = const_int_value(op_node) {
                let n = self.backend.make_const_int(v);
                return Some((
                    self.backend.add_node(n)?,
                    u64::from(self.cost_model.const_int),
                ));
            }
            if let Some(b) = const_bool_value(op_node) {
                let n = self.backend.make_const_bool(b);
                return Some((
                    self.backend.add_node(n)?,
                    u64::from(self.cost_model.const_bool),
                ));
            }
        }
        let n = self.backend.make_var(op_raw);
        Some((self.backend.add_node(n)?, u64::from(self.cost_model.var)))
    }

    fn lift_node(&mut self, idx: usize, node: &UpqNode) -> Option<(B::Node, u64)> {
        if (node.flags & PINNED_FLAGS) != 0 {
            return None;
        }
        let op = node.opcode()?;
        let enc = node.meta_decoded().operand_enc();
        match op {
            OpCode::ConstInt if matches!(enc, OperandEnc::Imm64 | OperandEnc::Inline3) => Some((
                self.backend.make_const_int(const_int_value(node)?),
                u64::from(self.cost_model.const_int),
            )),
            OpCode::ConstBool if matches!(enc, OperandEnc::Imm64 | OperandEnc::Inline3) => Some((
                self.backend.make_const_bool(const_bool_value(node)?),
                u64::from(self.cost_model.const_bool),
            )),
            OpCode::INeg | OpCode::BitNot
                if enc == OperandEnc::Inline3 && (node.a as usize) < idx =>
            {
                let (a_id, a_cost) = self.lift_operand(node.a)?;
                let n = self.backend.make_unary(op == OpCode::INeg, a_id);
                let cost = self
                    .backend
                    .node_cost(&n, self.cost_model)
                    .saturating_add(a_cost);
                Some((n, cost))
            }
            _ if enc == OperandEnc::Inline3
                && (node.a as usize) < idx
                && (node.b as usize) < idx =>
            {
                let binop_idx = upq_binop_index(op, node.c)?;
                let (a_id, a_cost) = self.lift_operand(node.a)?;
                let (b_id, b_cost) = self.lift_operand(node.b)?;
                let n = self.backend.make_binop(binop_idx, a_id, b_id);
                let cost = self
                    .backend
                    .node_cost(&n, self.cost_model)
                    .saturating_add(a_cost)
                    .saturating_add(b_cost);
                Some((n, cost))
            }
            _ => None,
        }
    }

    fn lift_block(&mut self, start: usize, end: usize) -> bool {
        for idx in start..end {
            let node = self.arena.nodes[idx];
            let Some((lifted, orig_cost)) = self.lift_node(idx, &node) else {
                if self.backend.is_fuel_exhausted() {
                    return false;
                }
                continue;
            };
            let Some(id) = self.backend.add_node(lifted) else {
                return false;
            };
            let is_secret = (node.flags & NodeFlags::IS_CT_SECRET) != 0;
            if is_secret {
                self.backend.mark_secret(id);
            }
            self.node_to_id.insert(idx as u32, id);
            self.orig_costs.insert(idx as u32, orig_cost);
            self.id_meta
                .entry(id)
                .and_modify(|existing| existing.is_secret |= is_secret)
                .or_insert(LiftMeta {
                    ty: self.arena.types[idx],
                    span: self.arena.debug_spans[idx],
                    zone: node.meta_decoded().zone(),
                    is_secret,
                });
        }
        true
    }
}

fn finalize_block_plan<Id: Copy>(
    node_to_id: BTreeMap<u32, Id>,
    id_meta: BTreeMap<Id, LiftMeta>,
    orig_costs: &BTreeMap<u32, u64>,
    best: BTreeMap<EClassId, (u64, ENode)>,
    mut to_canon: impl FnMut(Id) -> (EClassId, bool),
) -> BlockPlan {
    let mut class_meta: BTreeMap<EClassId, LiftMeta> = BTreeMap::new();
    for (raw_id, meta) in id_meta {
        let (canon, extra_secret) = to_canon(raw_id);
        let is_secret = meta.is_secret || extra_secret;
        class_meta
            .entry(canon)
            .and_modify(|existing| existing.is_secret |= is_secret)
            .or_insert(LiftMeta { is_secret, ..meta });
    }
    let node_to_class: BTreeMap<u32, EClassId> = node_to_id
        .into_iter()
        .map(|(node_idx, raw_id)| (node_idx, to_canon(raw_id).0))
        .collect();
    let improved_nodes = node_to_class
        .iter()
        .filter(|&(&node_idx, &canon)| {
            matches!(
                (best.get(&canon), orig_costs.get(&node_idx)),
                (Some(&(best_cost, _)), Some(&orig_cost)) if best_cost < orig_cost
            )
        })
        .count();
    BlockPlan {
        node_to_class,
        class_meta,
        best,
        improved_nodes,
    }
}

fn build_block_plan(
    arena: &UpqFunctionArena,
    start: usize,
    end: usize,
    cfg: EGraphConfig,
    cost_model: &CostModel,
) -> (Option<BlockPlan>, EGraphStats) {
    #[cfg(feature = "industrial-wheels")]
    {
        egg_bridge::build_block_plan_egg(arena, start, end, cfg, cost_model)
    }
    #[cfg(not(feature = "industrial-wheels"))]
    {
        build_block_plan_builtin(arena, start, end, cfg, cost_model)
    }
}

#[cfg(not(feature = "industrial-wheels"))]
impl LiftBackend for EGraph {
    type Id = EClassId;
    type Node = ENode;

    fn find(&mut self, id: EClassId) -> EClassId {
        self.canonicalize(id)
    }
    fn add_node(&mut self, node: ENode) -> Option<EClassId> {
        self.add(node)
    }
    fn is_fuel_exhausted(&self) -> bool {
        EGraph::is_fuel_exhausted(self)
    }
    fn make_const_int(&mut self, v: i64) -> ENode {
        ENode::ConstInt(v)
    }
    fn make_const_bool(&mut self, b: bool) -> ENode {
        ENode::ConstBool(b)
    }
    fn make_var(&mut self, raw: u32) -> ENode {
        ENode::Var(raw)
    }
    fn make_unary(&self, is_neg: bool, a: EClassId) -> ENode {
        if is_neg { ENode::Neg(a) } else { ENode::Not(a) }
    }
    fn make_binop(&self, idx: usize, a: EClassId, b: EClassId) -> ENode {
        (BINOP_SPECS[idx].ctor)(a, b)
    }
    fn node_cost(&self, node: &ENode, cost_model: &CostModel) -> u64 {
        u64::from(cost_model.node_cost(*node))
    }
    fn mark_secret(&mut self, id: EClassId) {
        EGraph::mark_secret(self, id);
    }
}

#[cfg(not(feature = "industrial-wheels"))]
fn build_block_plan_builtin(
    arena: &UpqFunctionArena,
    start: usize,
    end: usize,
    cfg: EGraphConfig,
    cost_model: &CostModel,
) -> (Option<BlockPlan>, EGraphStats) {
    let mut lifter = BlockLifter::new(arena, EGraph::new(cfg), cost_model);
    if !lifter.lift_block(start, end) {
        return (None, lifter.backend.snapshot_stats(true));
    }
    if lifter.node_to_id.is_empty() {
        return (None, EGraphStats::default());
    }

    let sat_stats = lifter.backend.saturate();
    let best = lifter
        .backend
        .extract(cost_model)
        .into_iter()
        .map(|(cid, (cost, enode))| {
            (
                lifter.backend.find_const(cid),
                (cost, enode.map_children(|c| lifter.backend.find_const(c))),
            )
        })
        .collect();
    let eg = &mut lifter.backend;
    let plan = finalize_block_plan(
        lifter.node_to_id,
        lifter.id_meta,
        &lifter.orig_costs,
        best,
        |raw_cid| {
            let canon = eg.canonicalize(raw_cid);
            (canon, eg.is_secret(canon))
        },
    );
    (Some(plan), sat_stats)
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
    blk_range: Range<usize>,
}

impl<'a> BlockMaterializer<'a> {
    fn materialize_node_if_needed(&mut self, idx: usize) -> Option<()> {
        if self.state.old_to_new[idx] == NodeId::NONE.raw()
            && let Some(&raw_cid) = self.plan.node_to_class.get(&(idx as u32))
        {
            let new_id = self.materialize_class(raw_cid)?;
            self.state.old_to_new[idx] = new_id;
        }
        Some(())
    }

    fn materialize_exported(&mut self, range: Range<usize>, exported: &[bool]) -> Option<()> {
        for exp_idx in range {
            if exported[exp_idx] {
                self.materialize_node_if_needed(exp_idx)?;
            }
        }
        Some(())
    }

    fn materialize_operands(&mut self, node: &UpqNode) -> Option<()> {
        let mut ops = Vec::new();
        node_operand_ids(self.orig, node, &mut ops);
        for op_raw in ops {
            if self.blk_range.contains(&(op_raw as usize)) {
                self.materialize_node_if_needed(op_raw as usize)?;
            }
        }
        Some(())
    }

    fn materialize_class(&mut self, cid: EClassId) -> Option<u32> {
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

        let new_id = if let Some((op, pure, imm_c, a, b)) = enode.to_upq_binop() {
            let (new_a, new_b) = (self.materialize_class(a)?, self.materialize_class(b)?);
            let ty = if op == OpCode::ICmp {
                TY_BOOL
            } else if !matches!(op, OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor)
                && meta.ty == TY_BOOL
            {
                TY_I64
            } else {
                meta.ty
            };
            self.state.emit_fresh(
                make_inline_op(op, meta.zone, meta.is_secret, pure, new_a, new_b, imm_c),
                ty,
                meta.span,
            )
        } else {
            match enode {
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
                    self.state.emit_fresh(
                        make_const_int(meta.zone, meta.is_secret, v),
                        ty,
                        meta.span,
                    )
                }
                ENode::ConstBool(b) => self.state.emit_fresh(
                    make_inline_op(
                        OpCode::ConstBool,
                        meta.zone,
                        meta.is_secret,
                        true,
                        u32::from(b),
                        0,
                        0,
                    ),
                    TY_BOOL,
                    meta.span,
                ),
                ENode::Neg(a) | ENode::Not(a) => {
                    let new_a = self.materialize_class(a)?;
                    let op = if matches!(enode, ENode::Neg(_)) {
                        OpCode::INeg
                    } else {
                        OpCode::BitNot
                    };
                    self.state.emit_fresh(
                        make_inline_op(op, meta.zone, meta.is_secret, true, new_a, 0, 0),
                        meta.ty,
                        meta.span,
                    )
                }
                _ => return None,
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
            let mut mat = BlockMaterializer {
                orig,
                plan,
                state: &mut state,
                mat_cache: BTreeMap::new(),
                visiting: BTreeSet::new(),
                blk_range: start..end,
            };
            let mut block_has_terminator = false;
            for idx in start..end {
                let node = orig.nodes[idx];
                if node.opcode().is_some_and(OpCode::is_terminator) {
                    block_has_terminator = true;
                    mat.materialize_exported(start..idx, exported)?;
                    mat.materialize_operands(&node)?;
                    mat.state.emit_copied(idx, orig);
                } else if !mat.plan.node_to_class.contains_key(&(idx as u32)) {
                    mat.materialize_operands(&node)?;
                    mat.state.emit_copied(idx, orig);
                } else if matches!(node.opcode(), Some(OpCode::IDivS | OpCode::IRemS)) {
                    let canon = mat.plan.node_to_class[&(idx as u32)];
                    if matches!(
                        mat.plan.best.get(&canon).map(|&(_, e)| e),
                        Some(ENode::SDiv(_, _) | ENode::SRem(_, _))
                    ) {
                        let new_id = mat.materialize_class(canon)?;
                        mat.state.old_to_new[idx] = new_id;
                    }
                }
            }
            if !block_has_terminator {
                mat.materialize_exported(start..end, exported)?;
                if end > start {
                    mat.materialize_node_if_needed(end - 1)?;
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

fn make_flags(pure: bool, is_secret: bool) -> NodeFlags {
    let mut flags = NodeFlags::EMPTY;
    if pure {
        flags = flags.with(NodeFlags::IS_PURE);
    }
    if is_secret {
        flags = flags.with(NodeFlags::IS_CT_SECRET);
    }
    flags
}

fn make_const_int(zone: ZoneTag, is_secret: bool, val: i64) -> UpqNode {
    UpqNode::with_imm64(
        OpCode::ConstInt,
        zone,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        make_flags(true, is_secret),
        val as u64,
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
    UpqNode::new(
        op,
        NodeMeta::pack(
            zone,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        ),
        make_flags(pure, is_secret),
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

fn ext_slice_mut(ext: &mut [u32], off: u32, len: u32) -> Option<&mut [u32]> {
    let start = off as usize;
    ext.get_mut(start..start.checked_add(len as usize)?)
}

fn rewrite_copied_operands(
    arena: &mut UpqFunctionArena,
    is_copied_orig: &[bool],
    old_to_new: &[u32],
) {
    use OpCode as O;
    let remap = |r: u32| remap_raw(r, old_to_new);
    let (mut ext_all, mut ext_phi) = (Vec::new(), Vec::new());

    for (idx, node) in arena.nodes.iter_mut().enumerate() {
        if !is_copied_orig[idx] {
            continue;
        }
        let Some(op) = node.opcode() else { continue };
        let is_ext = node.meta_decoded().operand_enc() == OperandEnc::ExtSlice;
        match op {
            O::Nop
            | O::Param
            | O::Jump
            | O::Trap
            | O::Unreachable
            | O::ConstInt
            | O::ConstFloat
            | O::ConstBool
            | O::ConstSym
            | O::ConstUnit
            | O::ZeroInit
            | O::StackSlot
            | O::Fence
            | O::EvidenceGet
            | O::EvidencePop
            | O::EpochBarrier
            | O::CostTick
            | O::PotentialShift => {}

            O::Branch
            | O::Switch
            | O::Return
            | O::SExt
            | O::ZExt
            | O::Trunc
            | O::BitCast
            | O::IntToFloat
            | O::FloatToInt
            | O::INeg
            | O::FNeg
            | O::BitNot
            | O::Load
            | O::FieldAddr
            | O::BorrowShared
            | O::BorrowMut
            | O::EndLoan
            | O::Alloc
            | O::Dup
            | O::Drop
            | O::DropReuse
            | O::CowCheck
            | O::TupleProj
            | O::StructProj
            | O::EnumTag
            | O::EnumPayload
            | O::SliceLen
            | O::EffResume
            | O::EffAbort
            | O::ClosureEnv
            | O::Assert
            | O::Assume
            | O::ProofWitness
            | O::GhostEval
            | O::CtDeclassify
            | O::ZoneBridge
            | O::VecSplat
            | O::VecLoad
            | O::VecReduce => node.a = remap(node.a),

            O::IAdd
            | O::ISub
            | O::IMul
            | O::IDivS
            | O::IDivU
            | O::IRemS
            | O::IRemU
            | O::FAdd
            | O::FSub
            | O::FMul
            | O::FDiv
            | O::FRem
            | O::BitAnd
            | O::BitOr
            | O::BitXor
            | O::Shl
            | O::ShrU
            | O::ShrS
            | O::ICmp
            | O::FCmp
            | O::Store
            | O::IndexAddr
            | O::SliceNew
            | O::SliceGet
            | O::EvidencePush
            | O::VecStore
            | O::VecBinOp
            | O::VecShuffle => {
                node.a = remap(node.a);
                node.b = remap(node.b);
            }

            O::Select | O::CtSelect | O::MemCopy | O::ReuseConstruct | O::SliceSet => {
                node.a = remap(node.a);
                node.b = remap(node.b);
                node.c = remap(node.c);
            }

            O::Call | O::TailCall | O::EffPerform | O::EffHandle | O::CallIndirect => {
                if op == O::CallIndirect {
                    node.a = remap(node.a);
                }
                if is_ext && node.c > 0 {
                    ext_all.push((node.b, node.c));
                } else if !is_ext {
                    node.b = remap(node.b);
                    node.c = remap(node.c);
                }
            }

            O::Phi => {
                if is_ext && node.b > 0 {
                    ext_phi.push((node.a, node.b));
                } else if !is_ext {
                    node.a = remap(node.a);
                    node.b = remap(node.b);
                    node.c = remap(node.c);
                }
            }

            O::TupleNew | O::StructNew | O::ArrayNew | O::ClosureNew | O::EnumNew => {
                if is_ext && node.b > 0 {
                    ext_all.push((node.a, node.b));
                } else if !is_ext {
                    if op != O::EnumNew {
                        node.a = remap(node.a);
                        node.c = remap(node.c);
                    }
                    node.b = remap(node.b);
                }
            }
        }
    }

    for (off, len) in ext_all {
        if let Some(slice) = ext_slice_mut(&mut arena.ext_operands, off, len) {
            for slot in slice {
                *slot = remap(*slot);
            }
        }
    }
    for (off, len) in ext_phi {
        if let Some(slice) = ext_slice_mut(&mut arena.ext_operands, off, len) {
            for pair in slice.as_chunks_mut::<2>().0 {
                pair[1] = remap(pair[1]);
            }
        }
    }
}

fn remap_sparse_table<T: Copy>(
    src: &[T],
    dst: &mut Vec<T>,
    old_to_new: &[u32],
    node_of: impl Fn(&mut T) -> &mut NodeId,
) {
    for &(mut item) in src {
        let slot = node_of(&mut item);
        let mapped = remap_raw(slot.raw(), old_to_new);
        if mapped != NodeId::NONE.raw() {
            *slot = NodeId(mapped);
            dst.push(item);
        }
    }
}

fn remap_sparse_tables(
    orig: &UpqFunctionArena,
    rebuilt: &mut UpqFunctionArena,
    old_to_new: &[u32],
) {
    remap_sparse_table(
        &orig.quant_weights,
        &mut rebuilt.quant_weights,
        old_to_new,
        |w| &mut w.node,
    );
    remap_sparse_table(&orig.res_cons, &mut rebuilt.res_cons, old_to_new, |r| {
        &mut r.node
    });
    remap_sparse_table(&orig.proof_obls, &mut rebuilt.proof_obls, old_to_new, |p| {
        &mut p.node
    });
    remap_sparse_table(&orig.cov_hooks, &mut rebuilt.cov_hooks, old_to_new, |c| {
        &mut c.node
    });
    remap_sparse_table(
        &orig.unwind_edges,
        &mut rebuilt.unwind_edges,
        old_to_new,
        |u| &mut u.node,
    );
    for u in &mut rebuilt.unwind_edges {
        if u.handler_node.is_some() {
            u.handler_node = NodeId(remap_raw(u.handler_node.raw(), old_to_new));
        }
    }
}

// ============================================================================
// Industrial `egg` Equality Saturation Bridge (`industrial-wheels`)
// ============================================================================

#[cfg(feature = "industrial-wheels")]
mod egg_bridge {
    use std::collections::BTreeMap;

    use egg::{
        AstSize, CostFunction, EGraph as EggEGraph, Extractor, FromOp, Id, Language, Pattern,
        RecExpr, Rewrite, Runner, StopReason, Symbol, define_language,
    };

    use super::{
        BINOP_SPECS, BlockLifter, BlockPlan, CostModel, EClassId, EGraphConfig, EGraphStats, ENode,
        LiftBackend, SelfRule, finalize_block_plan, same_sign_checked_add, try_fold_enode,
    };
    use crate::upq::UpqFunctionArena;

    define_language! {
        pub(super) enum GiftMath {
            Num(i64),
            Bool(bool),
            "neg" = Neg(Id),
            "not" = Not(Id),
            "+" = Add([Id; 2]),
            "-" = Sub([Id; 2]),
            "*" = Mul([Id; 2]),
            "/" = SDiv([Id; 2]),
            "%" = SRem([Id; 2]),
            "&" = And([Id; 2]),
            "|" = Or([Id; 2]),
            "^" = Xor([Id; 2]),
            "<<" = Shl([Id; 2]),
            ">>" = AShr([Id; 2]),
            ">>>" = LShr([Id; 2]),
            "==" = Eq([Id; 2]),
            "!=" = Ne([Id; 2]),
            "<" = SLt([Id; 2]),
            "<=" = SLe([Id; 2]),
            Var(Symbol),
        }
    }

    const EGG_BINOP_CTORS: [fn([Id; 2]) -> GiftMath; 15] = [
        GiftMath::Add,
        GiftMath::Sub,
        GiftMath::Mul,
        GiftMath::SDiv,
        GiftMath::SRem,
        GiftMath::And,
        GiftMath::Or,
        GiftMath::Xor,
        GiftMath::Shl,
        GiftMath::AShr,
        GiftMath::LShr,
        GiftMath::Eq,
        GiftMath::Ne,
        GiftMath::SLt,
        GiftMath::SLe,
    ];

    const ARITH_SHIFT_RULES: &[(&str, &str, &str)] = &[
        ("add-zero", "(+ ?a 0)", "?a"),
        ("mul-one", "(* ?a 1)", "?a"),
        ("mul-zero", "(* ?a 0)", "0"),
        ("sub-self", "(- ?a ?a)", "0"),
        ("mul-two", "(* ?a 2)", "(<< ?a 1)"),
        ("add-self", "(+ ?a ?a)", "(<< ?a 1)"),
    ];

    fn parse_rule<L: Language + FromOp + Send + Sync + 'static>(
        name: &str,
        lhs: &str,
        rhs: &str,
    ) -> Rewrite<L, ()> {
        let searcher: Pattern<L> = lhs.parse().expect("valid lhs egg pattern");
        let applier: Pattern<L> = rhs.parse().expect("valid rhs egg pattern");
        Rewrite::new(name, searcher, applier).expect("valid egg rewrite rule")
    }

    fn sound_gift_math_rules() -> Vec<Rewrite<GiftMath, ()>> {
        let mut rules = vec![parse_rule("not-not", "(not (not ?a))", "?a")];
        for s in &BINOP_SPECS {
            let (n, op) = (s.name, s.sym);
            if s.comm {
                rules.push(parse_rule(
                    &format!("{n}-comm"),
                    &format!("({op} ?a ?b)"),
                    &format!("({op} ?b ?a)"),
                ));
            }
            if s.assoc {
                let (l, r) = (
                    format!("({op} ({op} ?a ?b) ?c)"),
                    format!("({op} ?a ({op} ?b ?c))"),
                );
                rules.push(parse_rule(&format!("{n}-assoc"), &l, &r));
                rules.push(parse_rule(&format!("{n}-assoc-rev"), &r, &l));
            }
            if let Some(id_val) = s.right_id {
                rules.push(parse_rule(
                    &format!("{n}-id"),
                    &format!("({op} ?a {id_val})"),
                    "?a",
                ));
            }
            if let Some(abs_val) = s.absorb {
                rules.push(parse_rule(
                    &format!("{n}-absorb"),
                    &format!("({op} ?a {abs_val})"),
                    &abs_val.to_string(),
                ));
            }
            let self_rhs = match s.self_rule {
                SelfRule::None => None,
                SelfRule::Identity => Some("?a"),
                SelfRule::Zero => Some("0"),
                SelfRule::True => Some("true"),
                SelfRule::False => Some("false"),
            };
            if let Some(rhs) = self_rhs {
                rules.push(parse_rule(
                    &format!("{n}-self"),
                    &format!("({op} ?a ?a)"),
                    rhs,
                ));
            }
        }
        rules
    }

    fn id_to_eclass(id: Id) -> EClassId {
        EClassId(u32::try_from(usize::from(id)).expect("egg eclass id fits in u32"))
    }

    fn gift_math_to_enode_with(
        gnode: &GiftMath,
        mut map_id: impl FnMut(Id) -> EClassId,
        map_var: impl FnOnce(Symbol) -> Option<u32>,
    ) -> Option<ENode> {
        Some(match *gnode {
            GiftMath::Num(v) => ENode::ConstInt(v),
            GiftMath::Bool(b) => ENode::ConstBool(b),
            GiftMath::Var(sym) => ENode::Var(map_var(sym)?),
            GiftMath::Neg(a) => ENode::Neg(map_id(a)),
            GiftMath::Not(a) => ENode::Not(map_id(a)),
            GiftMath::Add([a, b]) => ENode::Add(map_id(a), map_id(b)),
            GiftMath::Sub([a, b]) => ENode::Sub(map_id(a), map_id(b)),
            GiftMath::Mul([a, b]) => ENode::Mul(map_id(a), map_id(b)),
            GiftMath::SDiv([a, b]) => ENode::SDiv(map_id(a), map_id(b)),
            GiftMath::SRem([a, b]) => ENode::SRem(map_id(a), map_id(b)),
            GiftMath::And([a, b]) => ENode::And(map_id(a), map_id(b)),
            GiftMath::Or([a, b]) => ENode::Or(map_id(a), map_id(b)),
            GiftMath::Xor([a, b]) => ENode::Xor(map_id(a), map_id(b)),
            GiftMath::Shl([a, b]) => ENode::Shl(map_id(a), map_id(b)),
            GiftMath::AShr([a, b]) => ENode::AShr(map_id(a), map_id(b)),
            GiftMath::LShr([a, b]) => ENode::LShr(map_id(a), map_id(b)),
            GiftMath::Eq([a, b]) => ENode::Eq(map_id(a), map_id(b)),
            GiftMath::Ne([a, b]) => ENode::Ne(map_id(a), map_id(b)),
            GiftMath::SLt([a, b]) => ENode::SLt(map_id(a), map_id(b)),
            GiftMath::SLe([a, b]) => ENode::SLe(map_id(a), map_id(b)),
        })
    }

    struct GiftMathCost<'a>(&'a CostModel);

    impl GiftMathCost<'_> {
        fn op_cost(&self, enode: &GiftMath) -> u64 {
            let dummy = gift_math_to_enode_with(enode, |_| EClassId(0), |_| Some(0))
                .unwrap_or(ENode::Var(0));
            u64::from(self.0.node_cost(dummy))
        }
    }

    impl CostFunction<GiftMath> for GiftMathCost<'_> {
        type Cost = u64;

        fn cost<C>(&mut self, enode: &GiftMath, mut costs: C) -> Self::Cost
        where
            C: FnMut(Id) -> Self::Cost,
        {
            enode.fold(self.op_cost(enode), |sum, id| sum.saturating_add(costs(id)))
        }
    }

    /// Performs overflow-checked constant folding and same-sign constant addition
    /// reassociation directly on `EggEGraph<GiftMath, ()>`, respecting `max_enodes`.
    fn fold_checked_constants(
        egraph: &mut EggEGraph<GiftMath, ()>,
        max_enodes: usize,
    ) -> (usize, bool) {
        let (mut const_ints, mut const_bools) = (BTreeMap::new(), BTreeMap::new());
        for class in egraph.classes() {
            let ec = id_to_eclass(egraph.find(class.id));
            for node in &class.nodes {
                match *node {
                    GiftMath::Num(v) => {
                        const_ints.entry(ec).or_insert(v);
                    }
                    GiftMath::Bool(b) => {
                        const_bools.entry(ec).or_insert(b);
                    }
                    _ => {}
                }
            }
        }
        let (mut to_union, mut reassoc_adds) = (Vec::new(), Vec::new());
        for class in egraph.classes() {
            let cid = egraph.find(class.id);
            for node in &class.nodes {
                if let Some(enode) =
                    gift_math_to_enode_with(node, |id| id_to_eclass(egraph.find(id)), |_| Some(0))
                    && let Some(folded) = try_fold_enode(enode, &const_ints, &const_bools)
                {
                    match folded {
                        ENode::ConstInt(v) => to_union.push((cid, GiftMath::Num(v))),
                        ENode::ConstBool(b) => to_union.push((cid, GiftMath::Bool(b))),
                        _ => {}
                    }
                }
                if let GiftMath::Add([a, b]) = *node {
                    for (inner_id, outer_c_id) in [(a, b), (b, a)] {
                        let Some(&c2) = const_ints.get(&id_to_eclass(egraph.find(outer_c_id)))
                        else {
                            continue;
                        };
                        if c2 == 0 {
                            continue;
                        }
                        for inner_node in &egraph[egraph.find(inner_id)].nodes {
                            let GiftMath::Add([x, y]) = *inner_node else {
                                continue;
                            };
                            for (var_id, inner_c_id) in [(x, y), (y, x)] {
                                if let Some(&c1) =
                                    const_ints.get(&id_to_eclass(egraph.find(inner_c_id)))
                                    && let Some(sum) = same_sign_checked_add(c1, c2)
                                {
                                    reassoc_adds.push((cid, egraph.find(var_id), sum));
                                }
                            }
                        }
                    }
                }
            }
        }
        let (mut applied, mut hit_limit) = (0usize, false);
        for (cid, folded) in to_union {
            if egraph.total_size() >= max_enodes {
                hit_limit = true;
                break;
            }
            let fid = egraph.add(folded);
            if egraph.find(cid) != egraph.find(fid) {
                egraph.union(cid, fid);
                applied += 1;
            }
        }
        for (cid, var_id, sum) in reassoc_adds {
            if egraph.total_size().saturating_add(2) > max_enodes {
                hit_limit = true;
                break;
            }
            let sum_id = egraph.add(GiftMath::Num(sum));
            let add_id = egraph.add(GiftMath::Add([var_id, sum_id]));
            if egraph.find(cid) != egraph.find(add_id) {
                egraph.union(cid, add_id);
                applied += 1;
            }
        }
        if applied > 0 {
            egraph.rebuild();
        }
        (applied, hit_limit)
    }

    struct EggBackend {
        egraph: EggEGraph<GiftMath, ()>,
        sym_to_var: BTreeMap<Symbol, u32>,
        max_enodes: usize,
        fuel_exhausted: bool,
    }

    impl LiftBackend for EggBackend {
        type Id = Id;
        type Node = GiftMath;

        fn find(&mut self, id: Id) -> Id {
            self.egraph.find(id)
        }
        fn add_node(&mut self, node: GiftMath) -> Option<Id> {
            if let Some(existing) = self.egraph.lookup(node.clone()) {
                return Some(self.egraph.find(existing));
            }
            if self.egraph.total_size() >= self.max_enodes {
                self.fuel_exhausted = true;
                return None;
            }
            Some(self.egraph.add(node))
        }
        fn is_fuel_exhausted(&self) -> bool {
            self.fuel_exhausted
        }
        fn make_const_int(&mut self, v: i64) -> GiftMath {
            GiftMath::Num(v)
        }
        fn make_const_bool(&mut self, b: bool) -> GiftMath {
            GiftMath::Bool(b)
        }
        fn make_var(&mut self, raw: u32) -> GiftMath {
            let sym = Symbol::from(format!("v{raw}"));
            self.sym_to_var.insert(sym, raw);
            GiftMath::Var(sym)
        }
        fn make_unary(&self, is_neg: bool, a: Id) -> GiftMath {
            if is_neg {
                GiftMath::Neg(a)
            } else {
                GiftMath::Not(a)
            }
        }
        fn make_binop(&self, idx: usize, a: Id, b: Id) -> GiftMath {
            (EGG_BINOP_CTORS[idx])([a, b])
        }
        fn node_cost(&self, node: &GiftMath, cost_model: &CostModel) -> u64 {
            GiftMathCost(cost_model).op_cost(node)
        }
    }

    fn exhausted_stats(enodes_created: usize) -> (Option<BlockPlan>, EGraphStats) {
        (
            None,
            EGraphStats {
                enodes_created,
                fuel_exhausted: true,
                ..EGraphStats::default()
            },
        )
    }

    fn run_egg_pass(
        egraph: EggEGraph<GiftMath, ()>,
        rules: &[Rewrite<GiftMath, ()>],
        iter_limit: usize,
        node_limit: usize,
    ) -> (EggEGraph<GiftMath, ()>, usize, usize, bool) {
        let runner = Runner::<GiftMath, ()>::default()
            .with_egraph(egraph)
            .with_iter_limit(iter_limit)
            .with_node_limit(node_limit)
            .run(rules);
        let iters = runner.iterations.len();
        let applied = runner
            .iterations
            .iter()
            .map(|it| it.applied.values().sum::<usize>())
            .sum();
        let hit_limit = matches!(
            runner.stop_reason,
            Some(
                StopReason::IterationLimit(_) | StopReason::NodeLimit(_) | StopReason::TimeLimit(_)
            )
        );
        (runner.egraph, iters, applied, hit_limit)
    }

    pub(super) fn build_block_plan_egg(
        arena: &UpqFunctionArena,
        start: usize,
        end: usize,
        cfg: EGraphConfig,
        cost_model: &CostModel,
    ) -> (Option<BlockPlan>, EGraphStats) {
        let backend = EggBackend {
            egraph: EggEGraph::default(),
            sym_to_var: BTreeMap::new(),
            max_enodes: cfg.max_enodes,
            fuel_exhausted: false,
        };
        let mut lifter = BlockLifter::new(arena, backend, cost_model);
        if !lifter.lift_block(start, end) {
            return exhausted_stats(lifter.backend.egraph.total_size());
        }
        if lifter.node_to_id.is_empty() {
            return (None, EGraphStats::default());
        }
        if cfg.max_iters == 0 {
            return exhausted_stats(lifter.backend.egraph.total_size());
        }

        let mut egraph = lifter.backend.egraph;
        let sym_to_var = lifter.backend.sym_to_var;
        egraph.rebuild();
        let initial_classes = egraph.number_of_classes();
        let (pre_folds, pre_limit) = fold_checked_constants(&mut egraph, cfg.max_enodes);

        let rules = sound_gift_math_rules();
        let (mut egraph, mut iterations, r1_applied, r1_limit) =
            run_egg_pass(egraph, &rules, cfg.max_iters, cfg.max_enodes);
        let mut rewrites_applied = pre_folds + r1_applied;
        let mut fuel_exhausted = pre_limit || r1_limit;

        if !fuel_exhausted {
            let (post_folds, post_limit) = fold_checked_constants(&mut egraph, cfg.max_enodes);
            rewrites_applied += post_folds;
            fuel_exhausted |= post_limit;
            if post_folds > 0 && !fuel_exhausted && iterations < cfg.max_iters {
                let (eg2, it2, r2_applied, r2_limit) =
                    run_egg_pass(egraph, &rules, cfg.max_iters - iterations, cfg.max_enodes);
                egraph = eg2;
                iterations += it2;
                rewrites_applied += r2_applied;
                fuel_exhausted |= r2_limit;
            }
        }
        egraph.rebuild();

        let extractor = Extractor::new(&egraph, GiftMathCost(cost_model));
        let mut best: BTreeMap<EClassId, (u64, ENode)> = BTreeMap::new();
        for class in egraph.classes() {
            let canon_id = egraph.find(class.id);
            let cost = extractor.find_best_cost(canon_id);
            if let Some(enode) = gift_math_to_enode_with(
                extractor.find_best_node(canon_id),
                |id| id_to_eclass(egraph.find(id)),
                |sym| sym_to_var.get(&sym).copied(),
            ) {
                best.insert(id_to_eclass(canon_id), (cost, enode));
            }
        }

        let plan = finalize_block_plan(
            lifter.node_to_id,
            lifter.id_meta,
            &lifter.orig_costs,
            best,
            |raw_id| (id_to_eclass(egraph.find(raw_id)), false),
        );
        let stats = EGraphStats {
            iterations,
            enodes_created: egraph.total_size(),
            eclasses_merged: initial_classes.saturating_sub(egraph.number_of_classes()),
            rewrites_applied,
            nodes_rewritten: 0,
            fuel_exhausted,
        };
        (Some(plan), stats)
    }

    define_language! {
        enum ArithShiftLang {
            Num(i64),
            "<<" = Shl([Id; 2]),
            "+" = Add([Id; 2]),
            "-" = Sub([Id; 2]),
            "*" = Mul([Id; 2]),
            Symbol(Symbol),
        }
    }

    pub(super) fn simplify_sexpr(expr: &str) -> Result<String, String> {
        let parsed: RecExpr<ArithShiftLang> = expr
            .parse()
            .map_err(|err| format!("invalid s-expression `{expr}`: {err}"))?;
        let rules: Vec<Rewrite<ArithShiftLang, ()>> = ARITH_SHIFT_RULES
            .iter()
            .map(|&(n, l, r)| parse_rule(n, l, r))
            .collect();
        let runner = Runner::default().with_expr(&parsed).run(&rules);
        let root = runner
            .roots
            .first()
            .copied()
            .ok_or_else(|| "egg runner produced no root e-class".to_string())?;
        let (_, best) = Extractor::new(&runner.egraph, AstSize).find_best(root);
        Ok(best.to_string())
    }
}

/// Simplifies an arithmetic/shift S-expression via `egg` equality saturation
/// (`egg::Runner` + `egg::Extractor` with `egg::AstSize`) when the
/// `industrial-wheels` feature is enabled.
///
/// # Errors
///
/// Returns `Err(String)` if `expr` is not a valid arithmetic/shift S-expression
/// or if the `industrial-wheels` feature is disabled.
#[cfg(feature = "industrial-wheels")]
pub fn simplify_sexpr_with_egg(expr: &str) -> Result<String, String> {
    egg_bridge::simplify_sexpr(expr)
}

/// Fallback when the `industrial-wheels` feature is disabled.
///
/// # Errors
///
/// Always returns `Err(String)` indicating that `industrial-wheels` is required.
#[cfg(not(feature = "industrial-wheels"))]
pub fn simplify_sexpr_with_egg(_expr: &str) -> Result<String, String> {
    Err("egg equality saturation requires the `industrial-wheels` feature".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::{CfgBuilder, TY_UNIT};

    fn add(eg: &mut EGraph, n: ENode) -> EClassId {
        eg.add(n).expect("add enode")
    }

    fn emit_param(b: &mut CfgBuilder, index: u32) -> NodeId {
        b.emit(
            make_inline_op(OpCode::Param, ZoneTag::ZoneA, false, true, index, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_const_int(b: &mut CfgBuilder, val: i64) -> NodeId {
        b.emit(
            make_const_int(ZoneTag::ZoneA, false, val),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn emit_binop(b: &mut CfgBuilder, op: OpCode, a: NodeId, rhs: NodeId) -> NodeId {
        b.emit(
            make_inline_op(
                op,
                ZoneTag::ZoneA,
                false,
                op.is_pure(),
                a.raw(),
                rhs.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        )
    }

    fn build_single_block(
        fn_id: u32,
        build_ret: impl FnOnce(&mut CfgBuilder) -> NodeId,
    ) -> UpqFunctionArena {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let ret_val = build_ret(&mut b);
        b.emit(
            UpqNode::new(
                OpCode::Return,
                NodeMeta::pack(
                    ZoneTag::ZoneA,
                    UnwindTier::NoUnwind,
                    MultGrade::Zero,
                    OperandEnc::Inline3,
                ),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                ret_val.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        b.finish(u64::from(fn_id), 1)
    }

    #[test]
    fn congruence_closure_merges_parent_enodes() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let (a, b, c) = (
            add(&mut eg, ENode::Var(0)),
            add(&mut eg, ENode::Var(1)),
            add(&mut eg, ENode::Var(2)),
        );
        let (add_ac, add_bc) = (
            add(&mut eg, ENode::Add(a, c)),
            add(&mut eg, ENode::Add(b, c)),
        );
        assert!(!eg.equiv(add_ac, add_bc));
        eg.union(a, b);
        eg.rebuild();
        assert!(eg.equiv(a, b));
        assert!(eg.equiv(add_ac, add_bc));
    }

    #[test]
    fn unsound_div_cancel_and_trapping_shift_strength_reduction_are_rejected() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let (a, four, one) = (
            add(&mut eg, ENode::Var(0)),
            add(&mut eg, ENode::ConstInt(4)),
            add(&mut eg, ENode::ConstInt(1)),
        );
        let mul4 = add(&mut eg, ENode::Mul(a, four));
        let div4 = add(&mut eg, ENode::SDiv(mul4, four));
        let dbl = add(&mut eg, ENode::Add(a, a));
        let div1 = add(&mut eg, ENode::SDiv(a, one));

        let _ = eg.saturate();
        // (a * 4) / 4 must NOT cancel to `a` (unsound on overflow).
        assert!(!eg.equiv(div4, a));
        // Trapping `a * 4` and `a + a` must NOT rewrite to `Shl`.
        let best = eg.extract(&CostModel::default());
        assert!(!matches!(best[&eg.canonicalize(mul4)].1, ENode::Shl(_, _)));
        assert!(!matches!(best[&eg.canonicalize(dbl)].1, ENode::Shl(_, _)));
        // Sound `a / 1 -> a` MUST still hold.
        assert!(eg.equiv(div1, a));
        assert_eq!(best[&eg.canonicalize(div1)], (1, ENode::Var(0)));
    }

    #[test]
    fn identity_x_sub_x_equals_zero() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let x = add(&mut eg, ENode::Var(7));
        let sub = add(&mut eg, ENode::Sub(x, x));
        assert!(!eg.saturate().fuel_exhausted);
        let best = eg.extract(&CostModel::default());
        assert_eq!(best[&eg.canonicalize(sub)], (1, ENode::ConstInt(0)));
    }

    #[test]
    fn overflow_constant_folding_skips_wrapping_for_trapping_ops() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let cmax = add(&mut eg, ENode::ConstInt(i64::MAX));
        let cmin = add(&mut eg, ENode::ConstInt(i64::MIN));
        let c1 = add(&mut eg, ENode::ConstInt(1));
        let c2 = add(&mut eg, ENode::ConstInt(2));
        let ovf_add = add(&mut eg, ENode::Add(cmax, c1));
        let ovf_sub = add(&mut eg, ENode::Sub(cmin, c1));
        let ovf_mul = add(&mut eg, ENode::Mul(cmax, c2));
        let ovf_neg = add(&mut eg, ENode::Neg(cmin));
        let safe_add = add(&mut eg, ENode::Add(c1, c2));

        assert!(!eg.saturate().fuel_exhausted);
        let best = eg.extract(&CostModel::default());
        assert!(!matches!(
            best[&eg.canonicalize(ovf_add)].1,
            ENode::ConstInt(_)
        ));
        assert!(!matches!(
            best[&eg.canonicalize(ovf_sub)].1,
            ENode::ConstInt(_)
        ));
        assert!(!matches!(
            best[&eg.canonicalize(ovf_mul)].1,
            ENode::ConstInt(_)
        ));
        assert!(!matches!(
            best[&eg.canonicalize(ovf_neg)].1,
            ENode::ConstInt(_)
        ));
        assert_eq!(best[&eg.canonicalize(safe_add)], (1, ENode::ConstInt(3)));
    }

    #[test]
    fn fuel_exhaustion_is_fail_closed() {
        let mut arena = build_single_block(10, |b| {
            let (a, c2) = (emit_param(b, 0), emit_const_int(b, 2));
            let (m1, m2) = (
                emit_binop(b, OpCode::IMul, a, c2),
                emit_binop(b, OpCode::IMul, a, c2),
            );
            emit_binop(b, OpCode::IAdd, m1, m2)
        });
        let snapshot = arena.clone();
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
    fn upq_function_arena_roundtrip_simplifies_sound_identities() {
        let mut arena = build_single_block(42, |b| {
            let (a, c0, c1) = (emit_param(b, 0), emit_const_int(b, 0), emit_const_int(b, 1));
            let add0 = emit_binop(b, OpCode::IAdd, a, c0);
            let mul1 = emit_binop(b, OpCode::IMul, add0, c1);
            emit_binop(b, OpCode::IDivS, mul1, c1)
        });
        assert!(arena.validate());
        let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
        assert!(arena.validate());
        assert!(!stats.fuel_exhausted);
        assert!(stats.nodes_rewritten > 0);
        assert_eq!(arena.spine_epoch, 2);
        let ret = arena.nodes.last().expect("return node");
        assert_eq!(ret.opcode(), Some(OpCode::Return));
        assert_eq!(arena.nodes[ret.a as usize].opcode(), Some(OpCode::Param));
    }

    #[test]
    fn upq_function_arena_preserves_overflow_traps_and_rejects_unsound_div_cancel() {
        let mut arena = build_single_block(43, |b| {
            let (a, c4) = (emit_param(b, 0), emit_const_int(b, 4));
            let m = emit_binop(b, OpCode::IMul, a, c4);
            emit_binop(b, OpCode::IDivS, m, c4)
        });
        let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
        assert!(arena.validate());
        assert_eq!(stats.nodes_rewritten, 0);
        assert!(arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::IMul)));
        assert!(
            arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(OpCode::IDivS))
        );
        assert!(!arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::Shl)));
    }

    #[test]
    fn upq_module_egraph_optimizes_all_functions() {
        let arena = build_single_block(1, |b| {
            let x = emit_param(b, 0);
            emit_binop(b, OpCode::ISub, x, x)
        });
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
        assert_eq!(const_int_value(&func.nodes[ret.a as usize]), Some(0));
    }

    #[test]
    fn algebraic_annihilation_rules_extract_identities() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let x = add(&mut eg, ENode::Var(3));
        let sub_self = add(&mut eg, ENode::Sub(x, x));
        let xor_self = add(&mut eg, ENode::Xor(x, x));
        let and_self = add(&mut eg, ENode::And(x, x));
        let or_self = add(&mut eg, ENode::Or(x, x));

        assert!(!eg.saturate().fuel_exhausted);
        let best = eg.extract(&CostModel::default());

        assert_eq!(best[&eg.canonicalize(sub_self)], (1, ENode::ConstInt(0)));
        assert_eq!(best[&eg.canonicalize(xor_self)], (1, ENode::ConstInt(0)));
        assert_eq!(best[&eg.canonicalize(and_self)], (1, ENode::Var(3)));
        assert_eq!(best[&eg.canonicalize(or_self)], (1, ENode::Var(3)));
    }

    #[test]
    fn constant_reassociation_extracts_same_sign_sum_and_guards_overflow() {
        let mut eg = EGraph::new(EGraphConfig::default());
        let x = add(&mut eg, ENode::Var(0));
        let c10 = add(&mut eg, ENode::ConstInt(10));
        let c25 = add(&mut eg, ENode::ConstInt(25));
        let c7 = add(&mut eg, ENode::ConstInt(7));
        let cm7 = add(&mut eg, ENode::ConstInt(-7));

        let inner = add(&mut eg, ENode::Add(x, c10));
        let outer = add(&mut eg, ENode::Add(inner, c25));
        // Opposite-sign `(7 + x) + (-7)` must NOT cancel to `x` because `7 + i64::MAX` traps.
        let cancel_inner = add(&mut eg, ENode::Add(c7, x));
        let cancel_outer = add(&mut eg, ENode::Add(cm7, cancel_inner));

        let _ = eg.saturate();
        let best = eg.extract(&CostModel::default());

        let (outer_cost, outer_node) = best[&eg.canonicalize(outer)];
        assert_eq!(outer_cost, 4);
        assert!(matches!(
            outer_node,
            ENode::Add(lhs, rhs)
                if (best[&eg.find_const(lhs)].1 == ENode::Var(0)
                    && best[&eg.find_const(rhs)].1 == ENode::ConstInt(35))
                    || (best[&eg.find_const(lhs)].1 == ENode::ConstInt(35)
                        && best[&eg.find_const(rhs)].1 == ENode::Var(0))
        ));
        assert!(!eg.equiv(cancel_outer, x));

        // Overflowing constant pair (i64::MAX + 1) must not reassociate and wrap to i64::MIN.
        let mut eg_ovf = EGraph::new(EGraphConfig::default());
        let y = add(&mut eg_ovf, ENode::Var(1));
        let cmax = add(&mut eg_ovf, ENode::ConstInt(i64::MAX));
        let c1 = add(&mut eg_ovf, ENode::ConstInt(1));
        let ovf_inner = add(&mut eg_ovf, ENode::Add(y, cmax));
        let ovf_outer = add(&mut eg_ovf, ENode::Add(ovf_inner, c1));

        assert!(!eg_ovf.saturate().fuel_exhausted);
        let best_ovf = eg_ovf.extract(&CostModel::default());
        assert_eq!(best_ovf[&eg_ovf.canonicalize(ovf_outer)].0, 7);
        assert!(
            !best_ovf
                .values()
                .any(|&(_, n)| n == ENode::ConstInt(i64::MIN))
        );
    }

    #[test]
    fn upq_function_arena_reassociates_same_sign_constants_without_unsound_shift() {
        let mut arena = build_single_block(77, |b| {
            let x = emit_param(b, 0);
            let c10 = emit_const_int(b, 10);
            let c25 = emit_const_int(b, 25);
            let c8 = emit_const_int(b, 8);
            let add1 = emit_binop(b, OpCode::IAdd, x, c10);
            let add2 = emit_binop(b, OpCode::IAdd, add1, c25);
            emit_binop(b, OpCode::IMul, add2, c8)
        });
        assert!(arena.validate());
        let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
        assert!(arena.validate());
        assert!(!stats.fuel_exhausted);
        assert!(stats.nodes_rewritten > 0);
        // Trapping IMul by 8 must remain IMul (not unsoundly rewritten to Shl).
        assert!(arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::IMul)));
        assert!(!arena.nodes.iter().any(|n| n.opcode() == Some(OpCode::Shl)));

        let ret = arena.nodes.last().expect("return node");
        assert_eq!(ret.opcode(), Some(OpCode::Return));
        let mul = arena.nodes[ret.a as usize];
        assert_eq!(mul.opcode(), Some(OpCode::IMul));
        let (a_node, b_node) = (arena.nodes[mul.a as usize], arena.nodes[mul.b as usize]);
        let sum = if a_node.opcode() == Some(OpCode::IAdd) {
            a_node
        } else {
            b_node
        };
        assert_eq!(sum.opcode(), Some(OpCode::IAdd));
        let (lhs, rhs) = (&arena.nodes[sum.a as usize], &arena.nodes[sum.b as usize]);
        let folded_ok = (lhs.opcode() == Some(OpCode::Param) && const_int_value(rhs) == Some(35))
            || (rhs.opcode() == Some(OpCode::Param) && const_int_value(lhs) == Some(35));
        assert!(folded_ok);
    }

    #[test]
    fn ct_secret_taint_is_ored_on_merge_and_never_algebraically_rewritten() {
        // 1. Built-in EGraph: OR is_secret across merged classes & skip rewriting secret classes.
        let mut eg = EGraph::new(EGraphConfig::default());
        let a = add(&mut eg, ENode::Var(0));
        let b = add(&mut eg, ENode::Var(1));
        eg.mark_secret(b);
        assert!(!eg.is_secret(a));
        assert!(eg.is_secret(b));
        let merged = eg.union(a, b);
        assert!(eg.is_secret(merged));
        assert!(eg.is_secret(a));

        let s_xor = add(&mut eg, ENode::Xor(a, a));
        eg.mark_secret(s_xor);
        let _ = eg.saturate();
        let best = eg.extract(&CostModel::default());
        assert!(matches!(best[&eg.canonicalize(s_xor)].1, ENode::Xor(_, _)));

        // 2. UPQ arena: IS_CT_SECRET node is never algebraically rewritten by optimize_function_egraph.
        let mut arena = build_single_block(88, |b| {
            let s = b.emit(
                make_inline_op(OpCode::Param, ZoneTag::ZoneA, true, true, 0, 0, 0),
                TY_I64,
                DebugSpan::DUMMY,
            );
            b.emit(
                make_inline_op(
                    OpCode::BitXor,
                    ZoneTag::ZoneA,
                    true,
                    true,
                    s.raw(),
                    s.raw(),
                    0,
                ),
                TY_I64,
                DebugSpan::DUMMY,
            )
        });
        let snapshot = arena.clone();
        let stats = optimize_function_egraph(&mut arena, EGraphConfig::default());
        assert!(arena.validate());
        assert_eq!(stats.nodes_rewritten, 0);
        assert_eq!(arena, snapshot);
        assert!(arena.nodes.iter().any(
            |n| n.opcode() == Some(OpCode::BitXor) && (n.flags & NodeFlags::IS_CT_SECRET) != 0
        ));
    }

    #[cfg(feature = "industrial-wheels")]
    #[test]
    fn egg_bridge_simplifies_arithmetic_and_shift_identities() {
        assert_eq!(
            simplify_sexpr_with_egg("(* (+ x 0) 2)"),
            Ok("(<< x 1)".to_string())
        );
        assert_eq!(simplify_sexpr_with_egg("(- y y)"), Ok("0".to_string()));
        assert_eq!(
            simplify_sexpr_with_egg("(+ z z)"),
            Ok("(<< z 1)".to_string())
        );
        assert_eq!(
            simplify_sexpr_with_egg("(* (+ a 0) 1)"),
            Ok("a".to_string())
        );
        assert_eq!(simplify_sexpr_with_egg("(* x 0)"), Ok("0".to_string()));
    }

    #[cfg(not(feature = "industrial-wheels"))]
    #[test]
    fn egg_bridge_fallback_reports_missing_feature() {
        assert!(simplify_sexpr_with_egg("(* (+ x 0) 2)").is_err());
    }
}
