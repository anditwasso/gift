// SPDX-License-Identifier: MPL-2.0
//! Wall 2 Proof-Driven `VerifiedRange` `i128` Interval Certificate Synthesizer & Checker.
//!
//! Performs deterministic, fail-closed `i128` closed-interval propagation (delegating scalar
//! interval arithmetic to [`gift_ir::unified_kernel::ClosedInterval`]) over each
//! [`UpqFunctionArena`] in an [`UpqModule`], with on-demand local CEGAR packed-octagon
//! (`±x ± y <= c`) domain lifting ([`OctagonZone`], [`lift_cegar_octagon_refinement`])
//! triggered strictly locally when scalar intervals cannot discharge a relational check.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly Layer 2 (`gift-ir` only).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use gift_ir::hash::{HashDomain, ct_eq_digest, domain_hash_fields};
use gift_ir::module::{CmpPred, TY_I64, UpqModule};
use gift_ir::unified_kernel::{ClosedInterval, Lattice};
use gift_ir::upq::{BlockId, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Signed 64-bit minimum lifted to `i128`.
pub const I64_MIN_I128: i128 = i64::MIN as i128;
/// Signed 64-bit maximum lifted to `i128`.
pub const I64_MAX_I128: i128 = i64::MAX as i128;
/// Default deterministic Floyd-Warshall relaxation fuel cap for local CEGAR octagon closure.
pub const DEFAULT_OCTAGON_FUEL: usize = 4_096;

const MAX_OCTAGON_VARS: usize = 24;
const RANGE_CERT_SUBDOMAIN: &[u8] = b"GFC3-RNG-V1\0";

/// Proof-driven `i128` closed-interval erasure certificate for a single arithmetic IR node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VerifiedRange {
    pub func_name: String,
    pub node_id: u32,
    pub min: i128,
    pub max: i128,
    pub cert_hash: [u8; 32],
    pub proof_cert_id: String,
}

/// Deterministic bundle of [`VerifiedRange`] certificates derived for an [`UpqModule`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RangeCertBundle {
    pub module_name: String,
    pub ranges: Vec<VerifiedRange>,
}

impl RangeCertBundle {
    /// Returns the number of range certificates in this bundle.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ranges.len()
    }
    /// Returns `true` if the bundle contains no range certificates.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }
    /// Looks up the range certificate for `(func_name, node_id)`, if present.
    #[must_use]
    pub fn find(&self, func_name: &str, node_id: u32) -> Option<&VerifiedRange> {
        self.ranges
            .iter()
            .find(|r| r.func_name == func_name && r.node_id == node_id)
    }
    /// Returns all range certificates belonging to `func_name`.
    #[must_use]
    pub fn ranges_for_fn(&self, func_name: &str) -> Vec<&VerifiedRange> {
        self.ranges
            .iter()
            .filter(|r| r.func_name == func_name)
            .collect()
    }
}

/// Soundness or integrity violation detected by [`verify_range_bundle_soundness`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeCertError {
    UnknownFunction {
        func_name: String,
    },
    NodeOutOfBounds {
        func_name: String,
        node_id: u32,
        node_count: usize,
    },
    InvertedInterval {
        func_name: String,
        node_id: u32,
        min: i128,
        max: i128,
    },
    ExceedsI64Range {
        func_name: String,
        node_id: u32,
        min: i128,
        max: i128,
    },
    UnsupportedOpcode {
        func_name: String,
        node_id: u32,
        opcode: u8,
    },
    CertHashMismatch {
        func_name: String,
        node_id: u32,
    },
    ProofCertIdMismatch {
        func_name: String,
        node_id: u32,
        expected: String,
        actual: String,
    },
    DuplicateCertificate {
        func_name: String,
        node_id: u32,
    },
    UnsafeDivision {
        func_name: String,
        node_id: u32,
    },
    UnsoundInterval {
        func_name: String,
        node_id: u32,
        claimed_min: i128,
        claimed_max: i128,
        derived_min: Option<i128>,
        derived_max: Option<i128>,
    },
}

impl fmt::Display for RangeCertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFunction { func_name } => write!(f, "unknown function `{func_name}`"),
            Self::NodeOutOfBounds {
                func_name,
                node_id,
                node_count,
            } => write!(
                f,
                "`{func_name}` node {node_id} out of bounds (len {node_count})"
            ),
            Self::InvertedInterval {
                func_name,
                node_id,
                min,
                max,
            } => write!(f, "`{func_name}` node {node_id} inverted [{min}, {max}]"),
            Self::ExceedsI64Range {
                func_name,
                node_id,
                min,
                max,
            } => write!(f, "`{func_name}` node {node_id} [{min}, {max}] exceeds i64"),
            Self::UnsupportedOpcode {
                func_name,
                node_id,
                opcode,
            } => write!(
                f,
                "`{func_name}` node {node_id} non-arith opcode 0x{opcode:02x}"
            ),
            Self::CertHashMismatch { func_name, node_id } => {
                write!(f, "`{func_name}` node {node_id} cert hash mismatch")
            }
            Self::ProofCertIdMismatch {
                func_name,
                node_id,
                expected,
                actual,
            } => write!(
                f,
                "`{func_name}` node {node_id} ID mismatch: expected `{expected}`, got `{actual}`"
            ),
            Self::DuplicateCertificate { func_name, node_id } => {
                write!(f, "duplicate cert for `{func_name}` node {node_id}")
            }
            Self::UnsafeDivision { func_name, node_id } => {
                write!(f, "`{func_name}` node {node_id} unsafe division")
            }
            Self::UnsoundInterval {
                func_name,
                node_id,
                claimed_min,
                claimed_max,
                derived_min,
                derived_max,
            } => write!(
                f,
                "`{func_name}` node {node_id} unsound: claimed [{claimed_min}, {claimed_max}], derived ({derived_min:?}, {derived_max:?})"
            ),
        }
    }
}

impl std::error::Error for RangeCertError {}

/// Packed-Octagon (`±x ± y <= c`) Difference-Bound Matrix (DBM) over exact lossless `i128`.
///
/// For `k` SSA variables `v_0..v_{k-1}`, stores `2k` signed forms (`2i` = `+v_i`, `2i+1` = `-v_i`)
/// in a flat row-major matrix where `dbm[p * dim + q] = Some(c)` encodes `x_q - x_p <= c` with
/// coherence `M[p][q] == M[q^1][p^1]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OctagonZone {
    vars: Vec<u32>,
    index: BTreeMap<u32, usize>,
    dim: usize,
    dbm: Vec<Option<i128>>,
    unsat: bool,
    fuel_used: usize,
}

impl OctagonZone {
    /// Creates an unconstrained packed-octagon zone over deduplicated, sorted `vars`.
    #[must_use]
    pub fn new(vars: &[u32]) -> Self {
        let mut unique = vars.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let index = unique.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let dim = unique.len() * 2;
        let mut dbm = vec![None; dim * dim];
        for i in 0..dim {
            dbm[i * dim + i] = Some(0);
        }
        Self {
            vars: unique,
            index,
            dim,
            dbm,
            unsat: false,
            fuel_used: 0,
        }
    }
    /// Returns the number of distinct SSA variables tracked by this octagon zone.
    #[must_use]
    pub fn var_count(&self) -> usize {
        self.vars.len()
    }
    /// Returns `true` if closure detected a negative self-loop (unsatisfiable constraints).
    #[must_use]
    pub const fn is_unsat(&self) -> bool {
        self.unsat
    }
    /// Returns the number of deterministic relaxation steps consumed during closure.
    #[must_use]
    pub const fn fuel_used(&self) -> usize {
        self.fuel_used
    }
    #[inline]
    fn cell(&self, p: usize, q: usize) -> Option<i128> {
        self.dbm[p * self.dim + q]
    }
    #[inline]
    fn idx_pair(&self, a: u32, b: u32) -> Option<(usize, usize)> {
        Some((*self.index.get(&a)?, *self.index.get(&b)?))
    }
    #[inline]
    fn tighten(&mut self, p: usize, q: usize, c: i128) {
        let slot = &mut self.dbm[p * self.dim + q];
        if slot.is_none_or(|cur| c < cur) {
            *slot = Some(c);
        }
    }
    #[inline]
    fn add_coherent(&mut self, p: usize, q: usize, c: i128) {
        self.tighten(p, q, c);
        self.tighten(q ^ 1, p ^ 1, c);
    }

    /// Adds unary interval bounds `lo <= var <= hi` (`±2 * var <= c`).
    pub fn add_interval(&mut self, var: u32, lo: Option<i128>, hi: Option<i128>) {
        let Some(&idx) = self.index.get(&var) else {
            return;
        };
        let (pos, neg) = (2 * idx, 2 * idx + 1);
        if let Some(c) = hi.and_then(|u| u.checked_mul(2)) {
            self.tighten(neg, pos, c);
        }
        if let Some(c) = lo
            .and_then(i128::checked_neg)
            .and_then(|v| v.checked_mul(2))
        {
            self.tighten(pos, neg, c);
        }
    }

    /// Adds difference constraint `lhs - rhs <= c`.
    pub fn add_diff_le(&mut self, lhs: u32, rhs: u32, c: i128) {
        if let Some((l, r)) = self.idx_pair(lhs, rhs) {
            self.add_coherent(2 * r, 2 * l, c);
        }
    }
    /// Adds sum constraint `lhs + rhs <= c`.
    pub fn add_sum_le(&mut self, lhs: u32, rhs: u32, c: i128) {
        if let Some((l, r)) = self.idx_pair(lhs, rhs) {
            self.add_coherent(2 * l + 1, 2 * r, c);
        }
    }
    /// Adds negated sum constraint `-lhs - rhs <= c` (i.e. `lhs + rhs >= -c`).
    pub fn add_neg_sum_le(&mut self, lhs: u32, rhs: u32, c: i128) {
        if let Some((l, r)) = self.idx_pair(lhs, rhs) {
            self.add_coherent(2 * l, 2 * r + 1, c);
        }
    }

    /// Encodes signed comparison `lhs <pred> rhs` into exact integer octagon constraints.
    pub fn add_cmp(&mut self, lhs: u32, rhs: u32, pred: CmpPred) {
        match pred {
            CmpPred::Eq => {
                self.add_diff_le(lhs, rhs, 0);
                self.add_diff_le(rhs, lhs, 0);
            }
            CmpPred::LtS => self.add_diff_le(lhs, rhs, -1),
            CmpPred::LeS => self.add_diff_le(lhs, rhs, 0),
            CmpPred::GtS => self.add_diff_le(rhs, lhs, -1),
            CmpPred::GeS => self.add_diff_le(rhs, lhs, 0),
            CmpPred::Ne | CmpPred::LtU | CmpPred::LeU | CmpPred::GtU | CmpPred::GeU => {}
        }
    }

    #[inline]
    fn tick(&mut self, cap: usize) -> bool {
        if self.fuel_used >= cap {
            return false;
        }
        self.fuel_used += 1;
        true
    }

    /// Runs exact lossless `i128` Floyd-Warshall + Miné strong integer closure under `fuel_cap`.
    /// Returns `true` if full closure completed within `fuel_cap`, or `false` if fuel-capped.
    pub fn close(&mut self, fuel_cap: usize) -> bool {
        let n = self.dim;
        for k in 0..n {
            for i in 0..n {
                let Some(d_ik) = self.cell(i, k) else {
                    continue;
                };
                for j in 0..n {
                    if !self.tick(fuel_cap) {
                        return false;
                    }
                    if let Some(cand) = self.cell(k, j).and_then(|d_kj| d_ik.checked_add(d_kj)) {
                        self.tighten(i, j, cand);
                    }
                }
            }
        }
        for i in 0..self.vars.len() {
            for (r, c_idx) in [(2 * i + 1, 2 * i), (2 * i, 2 * i + 1)] {
                if let Some(t) = self
                    .cell(r, c_idx)
                    .and_then(|c| c.div_euclid(2).checked_mul(2))
                {
                    self.tighten(r, c_idx, t);
                }
            }
        }
        for p in 0..n {
            let Some(half_a) = self.cell(p, p ^ 1).map(|a| a.div_euclid(2)) else {
                continue;
            };
            for q in 0..n {
                if !self.tick(fuel_cap) {
                    return false;
                }
                if let Some(cand) = self
                    .cell(q ^ 1, q)
                    .and_then(|b| half_a.checked_add(b.div_euclid(2)))
                {
                    self.tighten(p, q, cand);
                }
            }
        }
        self.unsat = (0..n).any(|i| self.cell(i, i).is_some_and(|v| v < 0));
        true
    }
    /// Queries the derived `(lower, upper)` integer bounds for `var`.
    #[must_use]
    pub fn query_interval(&self, var: u32) -> (Option<i128>, Option<i128>) {
        self.index.get(&var).map_or((None, None), |&i| {
            let (p, n) = (2 * i, 2 * i + 1);
            (
                self.cell(p, n).and_then(|c| c.div_euclid(2).checked_neg()),
                self.cell(n, p).map(|c| c.div_euclid(2)),
            )
        })
    }
    /// Queries the derived `(lower, upper)` bounds on the difference `lhs - rhs`.
    #[must_use]
    pub fn query_diff(&self, lhs: u32, rhs: u32) -> (Option<i128>, Option<i128>) {
        self.idx_pair(lhs, rhs).map_or((None, None), |(l, r)| {
            (
                self.cell(2 * l, 2 * r).and_then(i128::checked_neg),
                self.cell(2 * r, 2 * l),
            )
        })
    }
    /// Queries the derived `(lower, upper)` bounds on the sum `lhs + rhs`.
    #[must_use]
    pub fn query_sum(&self, lhs: u32, rhs: u32) -> (Option<i128>, Option<i128>) {
        self.idx_pair(lhs, rhs).map_or((None, None), |(l, r)| {
            (
                self.cell(2 * l, 2 * r + 1).and_then(i128::checked_neg),
                self.cell(2 * l + 1, 2 * r),
            )
        })
    }
}

/// On-demand local CEGAR packed-octagon (`±x ± y <= c`) refinement for a relational `ISub` or
/// `IAdd` check when scalar intervals alone cannot discharge the bound (e.g., `i < n => n - i >= 1`,
/// `x <= y => y - x >= 0`). Returns `None` if `op` is unsupported or the system is unsatisfiable.
#[must_use]
pub fn lift_cegar_octagon_refinement(
    lhs: u32,
    rhs: u32,
    op: OpCode,
    scalar_bounds: &[(u32, Option<i128>, Option<i128>)],
    relations: &[(u32, u32, CmpPred)],
    fuel_cap: usize,
) -> Option<(Option<i128>, Option<i128>)> {
    if !matches!(op, OpCode::ISub | OpCode::IAdd) {
        return None;
    }
    let mut active = BTreeSet::from([lhs, rhs]);
    loop {
        let before = active.len();
        for &(u, v, _) in relations {
            if active.len() >= MAX_OCTAGON_VARS {
                break;
            }
            if active.contains(&u) {
                active.insert(v);
            } else if active.contains(&v) {
                active.insert(u);
            }
        }
        if active.len() == before || active.len() >= MAX_OCTAGON_VARS {
            break;
        }
    }
    let vars: Vec<u32> = active.iter().copied().collect();
    let mut zone = OctagonZone::new(&vars);
    for &(v, lo, hi) in scalar_bounds {
        if active.contains(&v) {
            zone.add_interval(v, lo, hi);
        }
    }
    for &(u, v, pred) in relations {
        if active.contains(&u) && active.contains(&v) {
            zone.add_cmp(u, v, pred);
        }
    }
    let _ = zone.close(fuel_cap);
    if zone.is_unsat() {
        return None;
    }
    Some(if op == OpCode::ISub {
        zone.query_diff(lhs, rhs)
    } else {
        zone.query_sum(lhs, rhs)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct IntervalBounds {
    lo: Option<i128>,
    hi: Option<i128>,
}

impl IntervalBounds {
    const UNBOUNDED: Self = Self { lo: None, hi: None };
    const fn closed(lo: i128, hi: i128) -> Self {
        Self {
            lo: Some(lo),
            hi: Some(hi),
        }
    }
    const fn singleton(val: i128) -> Self {
        Self::closed(val, val)
    }
    const fn to_closed_interval(self) -> ClosedInterval {
        match (self.lo, self.hi) {
            (Some(lo), Some(hi)) => ClosedInterval::range(lo, hi),
            _ => ClosedInterval::Top,
        }
    }
    const fn as_closed(self) -> Option<(i128, i128)> {
        match self.to_closed_interval() {
            ClosedInterval::Range(lo, hi) => Some((lo, hi)),
            _ => None,
        }
    }
    const fn is_empty(self) -> bool {
        matches!(self.to_closed_interval(), ClosedInterval::Bottom)
    }
    fn join(self, other: Self) -> Self {
        if let (a @ ClosedInterval::Range(..), b @ ClosedInterval::Range(..)) =
            (self.to_closed_interval(), other.to_closed_interval())
            && let ClosedInterval::Range(lo, hi) = a.join(&b)
        {
            return Self::closed(lo, hi);
        }
        Self {
            lo: self.lo.zip(other.lo).map(|(a, b)| a.min(b)),
            hi: self.hi.zip(other.hi).map(|(a, b)| a.max(b)),
        }
    }
    fn meet(self, other: Self) -> Self {
        Self {
            lo: match (self.lo, other.lo) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            hi: match (self.hi, other.hi) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct IntervalEnv {
    bounds: BTreeMap<u32, IntervalBounds>,
    relations: Vec<(u32, u32, CmpPred)>,
    unreachable: bool,
}

impl IntervalEnv {
    fn get(&self, id: u32) -> IntervalBounds {
        self.bounds
            .get(&id)
            .copied()
            .unwrap_or(IntervalBounds::UNBOUNDED)
    }
    fn set(&mut self, id: u32, b: IntervalBounds) {
        if b == IntervalBounds::UNBOUNDED {
            self.bounds.remove(&id);
        } else {
            self.bounds.insert(id, b);
        }
    }
    fn refine(&mut self, id: u32, constraint: IntervalBounds) {
        let merged = self.get(id).meet(constraint);
        if merged.is_empty() {
            self.unreachable = true;
        }
        self.set(id, merged);
    }
    fn add_relation(&mut self, lhs: u32, rhs: u32, pred: CmpPred) {
        let rel = (lhs, rhs, pred);
        if !self.relations.contains(&rel) {
            self.relations.push(rel);
        }
    }
    fn has_relation_for(&self, a: u32, b: u32) -> bool {
        self.relations
            .iter()
            .any(|&(l, r, _)| l == a || r == a || l == b || r == b)
    }
    fn join_all(envs: &[Self]) -> Self {
        let reachable: Vec<&Self> = envs.iter().filter(|e| !e.unreachable).collect();
        let Some((&first, rest)) = reachable.split_first() else {
            return Self {
                unreachable: !envs.is_empty(),
                ..Self::default()
            };
        };
        let mut out = first.clone();
        for other in rest {
            let keys: Vec<u32> = out.bounds.keys().copied().collect();
            for key in keys {
                out.set(key, out.get(key).join(other.get(key)));
            }
            out.relations.retain(|rel| other.relations.contains(rel));
        }
        out
    }
}

/// Derives all sound `VerifiedRange` `i128` interval certificates for `module`.
#[must_use]
pub fn derive_verified_ranges(module: &UpqModule) -> RangeCertBundle {
    let mut ranges = Vec::new();
    for arena in &module.functions {
        let func_name = resolve_func_name(module, arena);
        for (node_id, (min, max)) in analyze_function_ranges(arena) {
            let Some(&node) = arena.node(NodeId(node_id)) else {
                continue;
            };
            let cert_hash = compute_range_cert_hash(
                &module.name,
                &func_name,
                arena.fn_def_id,
                node_id,
                node,
                min,
                max,
            );
            ranges.push(VerifiedRange {
                func_name: func_name.clone(),
                node_id,
                min,
                max,
                proof_cert_id: format_proof_cert_id(&cert_hash),
                cert_hash,
            });
        }
    }
    RangeCertBundle {
        module_name: module.name.clone(),
        ranges,
    }
}

/// Independent soundness and integrity checker for a [`RangeCertBundle`] against `module`.
///
/// # Errors
///
/// Returns a [`RangeCertError`] if any certificate is duplicated, inverted, exceeds `i64`
/// bounds, targets an unknown function/node or non-arithmetic opcode, fails its
/// digest/ID check, performs unsafe division, or claims an interval not implied by `module`.
pub fn verify_range_bundle_soundness(
    module: &UpqModule,
    bundle: &RangeCertBundle,
) -> Result<usize, RangeCertError> {
    let mut seen: BTreeSet<(&str, u32)> = BTreeSet::new();
    let mut cache: BTreeMap<u64, BTreeMap<u32, (i128, i128)>> = BTreeMap::new();

    for cert in &bundle.ranges {
        let (fn_name, nid) = (&cert.func_name, cert.node_id);
        if !seen.insert((fn_name.as_str(), nid)) {
            return Err(RangeCertError::DuplicateCertificate {
                func_name: fn_name.clone(),
                node_id: nid,
            });
        }
        if cert.min > cert.max {
            return Err(RangeCertError::InvertedInterval {
                func_name: fn_name.clone(),
                node_id: nid,
                min: cert.min,
                max: cert.max,
            });
        }
        if !fits_i64(cert.min, cert.max) {
            return Err(RangeCertError::ExceedsI64Range {
                func_name: fn_name.clone(),
                node_id: nid,
                min: cert.min,
                max: cert.max,
            });
        }
        let arena =
            find_arena_by_name(module, fn_name).ok_or_else(|| RangeCertError::UnknownFunction {
                func_name: fn_name.clone(),
            })?;
        let &node = arena
            .node(NodeId(nid))
            .ok_or_else(|| RangeCertError::NodeOutOfBounds {
                func_name: fn_name.clone(),
                node_id: nid,
                node_count: arena.nodes.len(),
            })?;
        let op = node
            .opcode()
            .filter(|&op| is_certifiable_arith(op))
            .ok_or_else(|| RangeCertError::UnsupportedOpcode {
                func_name: fn_name.clone(),
                node_id: nid,
                opcode: node.op,
            })?;

        let expected_hash = compute_range_cert_hash(
            &module.name,
            fn_name,
            arena.fn_def_id,
            nid,
            node,
            cert.min,
            cert.max,
        );
        if !ct_eq_digest(&cert.cert_hash, &expected_hash) {
            return Err(RangeCertError::CertHashMismatch {
                func_name: fn_name.clone(),
                node_id: nid,
            });
        }
        let expected_id = format_proof_cert_id(&expected_hash);
        if cert.proof_cert_id != expected_id {
            return Err(RangeCertError::ProofCertIdMismatch {
                func_name: fn_name.clone(),
                node_id: nid,
                expected: expected_id,
                actual: cert.proof_cert_id.clone(),
            });
        }

        let fn_derived = cache
            .entry(arena.fn_def_id)
            .or_insert_with(|| analyze_function_ranges(arena));
        let Some(&(pmin, pmax)) = fn_derived.get(&nid) else {
            return Err(if op == OpCode::IDivS {
                RangeCertError::UnsafeDivision {
                    func_name: fn_name.clone(),
                    node_id: nid,
                }
            } else {
                RangeCertError::UnsoundInterval {
                    func_name: fn_name.clone(),
                    node_id: nid,
                    claimed_min: cert.min,
                    claimed_max: cert.max,
                    derived_min: None,
                    derived_max: None,
                }
            });
        };
        if cert.min > pmin || pmax > cert.max {
            return Err(RangeCertError::UnsoundInterval {
                func_name: fn_name.clone(),
                node_id: nid,
                claimed_min: cert.min,
                claimed_max: cert.max,
                derived_min: Some(pmin),
                derived_max: Some(pmax),
            });
        }
    }
    Ok(bundle.ranges.len())
}

/// Computes the deterministic domain-separated `gift_ir::hash` digest for a range certificate.
#[must_use]
pub fn compute_range_cert_hash(
    module_name: &str,
    func_name: &str,
    fn_def_id: u64,
    node_id: u32,
    node: UpqNode,
    min: i128,
    max: i128,
) -> [u8; 32] {
    let mut node_bytes = [0u8; 16];
    node_bytes[0] = node.op;
    node_bytes[1] = node.meta;
    node_bytes[2..4].copy_from_slice(&node.flags.to_le_bytes());
    node_bytes[4..8].copy_from_slice(&node.a.to_le_bytes());
    node_bytes[8..12].copy_from_slice(&node.b.to_le_bytes());
    node_bytes[12..16].copy_from_slice(&node.c.to_le_bytes());
    domain_hash_fields(
        HashDomain::Gfc3V1,
        &[
            RANGE_CERT_SUBDOMAIN,
            module_name.as_bytes(),
            func_name.as_bytes(),
            &fn_def_id.to_le_bytes(),
            &node_id.to_le_bytes(),
            &node_bytes,
            &min.to_le_bytes(),
            &max.to_le_bytes(),
        ],
    )
}

/// Formats `"GFC3-RNG-<32 lowercase hex chars>"` from the first 16 bytes of `cert_hash`.
#[must_use]
pub fn format_proof_cert_id(cert_hash: &[u8; 32]) -> String {
    let mut out = String::with_capacity(41);
    out.push_str("GFC3-RNG-");
    for byte in &cert_hash[..16] {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

const fn is_certifiable_arith(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::IAdd | OpCode::ISub | OpCode::IMul | OpCode::IDivS
    )
}
const fn fits_i64(lo: i128, hi: i128) -> bool {
    lo <= hi && lo >= I64_MIN_I128 && hi <= I64_MAX_I128
}

fn resolve_func_name(module: &UpqModule, arena: &UpqFunctionArena) -> String {
    module
        .find_sig_by_id(arena.fn_def_id)
        .map_or_else(|| format!("fn_{}", arena.fn_def_id), |s| s.name.clone())
}

fn find_arena_by_name<'a>(module: &'a UpqModule, func_name: &str) -> Option<&'a UpqFunctionArena> {
    module.find_fn_by_name(func_name).or_else(|| {
        module
            .functions
            .iter()
            .find(|a| resolve_func_name(module, a) == func_name)
    })
}

fn analyze_function_ranges(arena: &UpqFunctionArena) -> BTreeMap<u32, (i128, i128)> {
    let mut proven = BTreeMap::new();
    if arena.block_spans.is_empty() {
        let mut env = IntervalEnv::default();
        for (idx, &node) in arena.nodes.iter().enumerate() {
            eval_node(arena, idx as u32, node, false, &mut env, &mut proven);
            if env.unreachable {
                break;
            }
        }
        return proven;
    }

    let n_blks = arena.block_spans.len();
    let (mut exit_envs, mut incoming) = (vec![None; n_blks], vec![Vec::new(); n_blks]);
    for blk_idx in 0..n_blks {
        let Some(span) = arena.block(BlockId(blk_idx as u32)) else {
            continue;
        };
        let preds = arena.ext_slice(span.pred_start, span.pred_len);
        let is_loop_hdr = span.loop_depth() > 0
            || preds.is_some_and(|ps| ps.iter().any(|&p| (p as usize) >= blk_idx));

        let mut env = if blk_idx == 0 {
            IntervalEnv::default()
        } else if !incoming[blk_idx].is_empty() {
            IntervalEnv::join_all(&incoming[blk_idx])
        } else {
            let p_envs: Vec<IntervalEnv> = preds
                .into_iter()
                .flatten()
                .filter_map(|&p| {
                    ((p as usize) < blk_idx)
                        .then(|| exit_envs[p as usize].clone())
                        .flatten()
                })
                .collect();
            if p_envs.is_empty() {
                IntervalEnv {
                    unreachable: true,
                    ..IntervalEnv::default()
                }
            } else {
                IntervalEnv::join_all(&p_envs)
            }
        };

        if env.unreachable {
            exit_envs[blk_idx] = Some(env);
            continue;
        }
        let start = span.node_start as usize;
        let Some(end) = start
            .checked_add(span.node_len as usize)
            .map(|e| e.min(arena.nodes.len()))
        else {
            continue;
        };
        let Some(nodes) = arena.nodes.get(start..end) else {
            continue;
        };
        for (off, &node) in nodes.iter().enumerate() {
            eval_node(
                arena,
                (start + off) as u32,
                node,
                is_loop_hdr,
                &mut env,
                &mut proven,
            );
            if env.unreachable {
                break;
            }
        }
        propagate_block_exit(arena, blk_idx, start, end, &env, &mut incoming);
        exit_envs[blk_idx] = Some(env);
    }
    proven
}

fn propagate_block_exit(
    arena: &UpqFunctionArena,
    blk_idx: usize,
    start: usize,
    end: usize,
    exit_env: &IntervalEnv,
    incoming: &mut [Vec<IntervalEnv>],
) {
    if start >= end {
        return;
    }
    let n_blks = incoming.len();
    let mut push = |target: usize, env: IntervalEnv| {
        if target > blk_idx && target < n_blks {
            incoming[target].push(env);
        }
    };
    let term = arena.nodes[end - 1];
    match term.opcode() {
        Some(OpCode::Branch) => {
            for (target, truth) in [(term.b as usize, true), (term.c as usize, false)] {
                if target > blk_idx && target < n_blks {
                    let mut edge_env = exit_env.clone();
                    refine_cond(arena, term.a, truth, &mut edge_env, 0);
                    push(target, edge_env);
                }
            }
        }
        Some(OpCode::Jump) => push(term.a as usize, exit_env.clone()),
        Some(_) => {
            if let Some(span) = arena.block(BlockId(blk_idx as u32))
                && let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len)
            {
                for &s in succs {
                    push(s as usize, exit_env.clone());
                }
            }
        }
        None => {}
    }
}

fn eval_node(
    arena: &UpqFunctionArena,
    node_id: u32,
    node: UpqNode,
    is_loop_hdr: bool,
    env: &mut IntervalEnv,
    proven: &mut BTreeMap<u32, (i128, i128)>,
) {
    let Some(op) = node.opcode() else {
        env.set(node_id, IntervalBounds::UNBOUNDED);
        return;
    };
    let enc = node.meta_decoded().operand_enc();
    let inline = enc == OperandEnc::Inline3;
    match op {
        OpCode::ConstInt => {
            let val = match enc {
                OperandEnc::Imm64 => node.imm64().map(|v| i128::from(v as i64)),
                OperandEnc::Inline3 => Some(i128::from(node.a as i32)),
                _ => None,
            };
            env.set(
                node_id,
                val.map_or(IntervalBounds::UNBOUNDED, IntervalBounds::singleton),
            );
        }
        OpCode::ZeroInit => env.set(node_id, IntervalBounds::singleton(0)),
        OpCode::ConstBool => {
            let val = const_bool_value(arena, node_id).map(|b| i128::from(u8::from(b)));
            env.set(
                node_id,
                val.map_or(IntervalBounds::UNBOUNDED, IntervalBounds::singleton),
            );
        }
        OpCode::Param | OpCode::Call | OpCode::Load => env.set(
            node_id,
            if arena.types.get(node_id as usize).copied() == Some(TY_I64) {
                IntervalBounds::closed(I64_MIN_I128, I64_MAX_I128)
            } else {
                IntervalBounds::UNBOUNDED
            },
        ),
        OpCode::Assume | OpCode::Assert => {
            // Only refine on `Assert` when explicitly marked as a proven precondition/guard (`node.b != 0`).
            if inline && (op == OpCode::Assume || node.b != 0) {
                refine_cond(arena, node.a, true, env, 0);
            }
            env.set(node_id, IntervalBounds::UNBOUNDED);
        }
        OpCode::IAdd | OpCode::ISub => {
            let res = eval_checked_add_sub(env, node, op);
            record_arith(node_id, res, env, proven);
        }
        OpCode::IMul => {
            let res = inline
                .then(|| {
                    match ClosedInterval::mul(
                        env.get(node.a).to_closed_interval(),
                        env.get(node.b).to_closed_interval(),
                    ) {
                        ClosedInterval::Range(lo, hi) => Some((lo, hi)),
                        ClosedInterval::Bottom | ClosedInterval::Top => None,
                    }
                })
                .flatten();
            record_arith(node_id, res, env, proven);
        }
        OpCode::IDivS => record_arith(node_id, eval_checked_idivs(env, node), env, proven),
        OpCode::INeg => {
            let b = inline
                .then(|| env.get(node.a).as_closed())
                .flatten()
                .and_then(|(lo, hi)| {
                    Some(IntervalBounds::closed(hi.checked_neg()?, lo.checked_neg()?))
                })
                .unwrap_or(IntervalBounds::UNBOUNDED);
            env.set(node_id, b);
        }
        OpCode::BitAnd | OpCode::BitOr | OpCode::BitXor => {
            env.set(node_id, eval_bitwise(env, node, op))
        }
        OpCode::ShrU | OpCode::ShrS | OpCode::Shl => env.set(node_id, eval_shift(env, node, op)),
        OpCode::Select => env.set(
            node_id,
            if inline {
                env.get(node.b).join(env.get(node.c))
            } else {
                IntervalBounds::UNBOUNDED
            },
        ),
        OpCode::Phi => env.set(
            node_id,
            if !is_loop_hdr && inline && node.a < node_id && node.b < node_id {
                env.get(node.a).join(env.get(node.b))
            } else {
                IntervalBounds::UNBOUNDED
            },
        ),
        _ => env.set(node_id, IntervalBounds::UNBOUNDED),
    }
}

fn record_arith(
    node_id: u32,
    result: Option<(i128, i128)>,
    env: &mut IntervalEnv,
    proven: &mut BTreeMap<u32, (i128, i128)>,
) {
    if let Some((lo, hi)) = result
        && fits_i64(lo, hi)
    {
        env.set(node_id, IntervalBounds::closed(lo, hi));
        proven.insert(node_id, (lo, hi));
    } else {
        env.set(node_id, IntervalBounds::UNBOUNDED);
    }
}

fn eval_checked_add_sub(env: &mut IntervalEnv, node: UpqNode, op: OpCode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return None;
    }
    let (a, b) = (
        env.get(node.a).to_closed_interval(),
        env.get(node.b).to_closed_interval(),
    );
    let mut bounds = match if op == OpCode::IAdd {
        a.add(b)
    } else {
        a.sub(b)
    } {
        ClosedInterval::Range(lo, hi) => IntervalBounds::closed(lo, hi),
        ClosedInterval::Bottom => {
            env.unreachable = true;
            return None;
        }
        ClosedInterval::Top => IntervalBounds::UNBOUNDED,
    };
    let needs_cegar = bounds
        .as_closed()
        .is_none_or(|(lo, hi)| !fits_i64(lo, hi) || ((lo..=hi).contains(&0) && lo < hi));
    if needs_cegar && env.has_relation_for(node.a, node.b) {
        let table: Vec<(u32, Option<i128>, Option<i128>)> = env
            .bounds
            .iter()
            .map(|(&id, ib)| (id, ib.lo, ib.hi))
            .collect();
        let Some((oct_lo, oct_hi)) = lift_cegar_octagon_refinement(
            node.a,
            node.b,
            op,
            &table,
            &env.relations,
            DEFAULT_OCTAGON_FUEL,
        ) else {
            env.unreachable = true;
            return None;
        };
        bounds = bounds.meet(IntervalBounds {
            lo: oct_lo,
            hi: oct_hi,
        });
        if bounds.is_empty() {
            env.unreachable = true;
            return None;
        }
    }
    bounds.as_closed()
}

fn eval_checked_idivs(env: &IntervalEnv, node: UpqNode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return None;
    }
    let ((a0, a1), (b0, b1)) = (env.get(node.a).as_closed()?, env.get(node.b).as_closed()?);
    if (b0..=b1).contains(&0) || (a0 <= I64_MIN_I128 && (b0..=b1).contains(&-1)) {
        return None;
    }
    let qs = [
        a0.checked_div(b0)?,
        a0.checked_div(b1)?,
        a1.checked_div(b0)?,
        a1.checked_div(b1)?,
    ];
    Some((*qs.iter().min()?, *qs.iter().max()?))
}

fn eval_bitwise(env: &IntervalEnv, node: UpqNode, op: OpCode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    match (env.get(node.a).as_closed(), env.get(node.b).as_closed()) {
        (Some((a0, a1)), Some((b0, b1)))
            if a0 == a1 && b0 == b1 && fits_i64(a0, a1) && fits_i64(b0, b1) =>
        {
            let (x, y) = (a0 as i64, b0 as i64);
            IntervalBounds::singleton(i128::from(match op {
                OpCode::BitAnd => x & y,
                OpCode::BitOr => x | y,
                _ => x ^ y,
            }))
        }
        (Some((a0, a1)), Some((b0, b1)))
            if a0 >= 0 && b0 >= 0 && a1 <= I64_MAX_I128 && b1 <= I64_MAX_I128 =>
        {
            if op == OpCode::BitAnd {
                IntervalBounds::closed(0, a1.min(b1))
            } else {
                let bits = (a1 as u64) | (b1 as u64);
                let max_v = if bits == 0 {
                    0
                } else {
                    u64::MAX >> bits.leading_zeros()
                };
                IntervalBounds::closed(
                    if op == OpCode::BitXor { 0 } else { a0.max(b0) },
                    i128::from(max_v),
                )
            }
        }
        (Some((lo, hi)), _) | (_, Some((lo, hi)))
            if op == OpCode::BitAnd && lo >= 0 && hi <= I64_MAX_I128 =>
        {
            IntervalBounds::closed(0, hi)
        }
        _ => IntervalBounds::UNBOUNDED,
    }
}

fn eval_shift(env: &IntervalEnv, node: UpqNode, op: OpCode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    let Some((s0, s1)) = env.get(node.b).as_closed() else {
        return IntervalBounds::UNBOUNDED;
    };
    let max_s = if op == OpCode::Shl { 62 } else { 63 };
    if s0 != s1 || !(0..=max_s).contains(&s0) {
        return IntervalBounds::UNBOUNDED;
    }
    let shift = s0 as u32;
    match (op, env.get(node.a).as_closed()) {
        (OpCode::ShrU, Some((a0, a1))) if a0 >= 0 && a1 <= I64_MAX_I128 => {
            IntervalBounds::closed(a0 >> shift, a1 >> shift)
        }
        (OpCode::ShrU, _) if shift >= 1 => IntervalBounds::closed(0, i128::from(u64::MAX >> shift)),
        (OpCode::ShrS, Some((a0, a1))) if fits_i64(a0, a1) => {
            IntervalBounds::closed(a0 >> shift, a1 >> shift)
        }
        (OpCode::Shl, Some((a0, a1))) => {
            let f = 1_i128 << shift;
            match (a0.checked_mul(f), a1.checked_mul(f)) {
                (Some(lo), Some(hi)) if fits_i64(lo, hi) => IntervalBounds::closed(lo, hi),
                _ => IntervalBounds::UNBOUNDED,
            }
        }
        _ => IntervalBounds::UNBOUNDED,
    }
}

fn const_bool_value(arena: &UpqFunctionArena, node_id: u32) -> Option<bool> {
    let node = arena.node(NodeId(node_id))?;
    if node.opcode() != Some(OpCode::ConstBool) {
        return None;
    }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Inline3 => Some(node.a != 0),
        OperandEnc::Imm64 => node.imm64().map(|v| v != 0),
        _ => None,
    }
}

fn refine_ne_const(env: &mut IntervalEnv, target_id: u32, other: IntervalBounds) {
    let Some((c0, c1)) = other.as_closed() else {
        return;
    };
    if c0 != c1 {
        return;
    }
    let cur = env.get(target_id);
    if cur.lo == Some(c0)
        && let Some(next_lo) = c0.checked_add(1)
    {
        env.refine(
            target_id,
            IntervalBounds {
                lo: Some(next_lo),
                hi: None,
            },
        );
    }
    if cur.hi == Some(c1)
        && let Some(next_hi) = c1.checked_sub(1)
    {
        env.refine(
            target_id,
            IntervalBounds {
                lo: None,
                hi: Some(next_hi),
            },
        );
    }
}

fn refine_order(env: &mut IntervalEnv, lo_id: u32, hi_id: u32, strict: bool) {
    let delta = i128::from(strict);
    let (lo_b, hi_b) = (env.get(lo_id), env.get(hi_id));
    if let Some(bound) = hi_b.hi.and_then(|r_hi| r_hi.checked_sub(delta)) {
        env.refine(
            lo_id,
            IntervalBounds {
                lo: None,
                hi: Some(bound),
            },
        );
    }
    if let Some(bound) = lo_b.lo.and_then(|l_lo| l_lo.checked_add(delta)) {
        env.refine(
            hi_id,
            IntervalBounds {
                lo: Some(bound),
                hi: None,
            },
        );
    }
}

fn refine_cond(
    arena: &UpqFunctionArena,
    cond_id: u32,
    truth: bool,
    env: &mut IntervalEnv,
    depth: u8,
) {
    if depth >= 8 {
        return;
    }
    let Some(cond) = arena.node(NodeId(cond_id)) else {
        return;
    };
    if let Some(const_truth) = const_bool_value(arena, cond_id) {
        if const_truth != truth {
            env.unreachable = true;
        }
        return;
    }
    if cond.opcode() != Some(OpCode::ICmp)
        || cond.meta_decoded().operand_enc() != OperandEnc::Inline3
    {
        return;
    }
    let Some(raw_pred) = CmpPred::from_u32(cond.c) else {
        return;
    };
    let pred = if truth {
        raw_pred
    } else {
        negate_cmp_pred(raw_pred)
    };
    let (lhs_id, rhs_id) = (cond.a, cond.b);

    if matches!(pred, CmpPred::Eq | CmpPred::Ne) {
        let eq_pol = pred == CmpPred::Eq;
        for (other_id, const_id) in [(lhs_id, rhs_id), (rhs_id, lhs_id)] {
            if let Some(cb) = const_bool_value(arena, const_id) {
                refine_cond(arena, other_id, eq_pol == cb, env, depth + 1);
                return;
            }
        }
    }

    match pred {
        CmpPred::Eq => {
            let (lhs, rhs) = (env.get(lhs_id), env.get(rhs_id));
            env.refine(lhs_id, rhs);
            env.refine(rhs_id, lhs);
            env.add_relation(lhs_id, rhs_id, CmpPred::Eq);
        }
        CmpPred::Ne => {
            let (lhs, rhs) = (env.get(lhs_id), env.get(rhs_id));
            refine_ne_const(env, lhs_id, rhs);
            refine_ne_const(env, rhs_id, lhs);
        }
        CmpPred::LtS | CmpPred::LeS => {
            refine_order(env, lhs_id, rhs_id, pred == CmpPred::LtS);
            env.add_relation(lhs_id, rhs_id, pred);
        }
        CmpPred::GtS | CmpPred::GeS => {
            refine_order(env, rhs_id, lhs_id, pred == CmpPred::GtS);
            env.add_relation(lhs_id, rhs_id, pred);
        }
        CmpPred::LtU | CmpPred::LeU | CmpPred::GtU | CmpPred::GeU => {}
    }
}

const fn negate_cmp_pred(pred: CmpPred) -> CmpPred {
    match pred {
        CmpPred::Eq => CmpPred::Ne,
        CmpPred::Ne => CmpPred::Eq,
        CmpPred::LtS => CmpPred::GeS,
        CmpPred::LeS => CmpPred::GtS,
        CmpPred::GtS => CmpPred::LeS,
        CmpPred::GeS => CmpPred::LtS,
        CmpPred::LtU => CmpPred::GeU,
        CmpPred::LeU => CmpPred::GtU,
        CmpPred::GtU => CmpPred::LeU,
        CmpPred::GeU => CmpPred::LtU,
    }
}

#[cfg(test)]
#[path = "range_cert_p1_tests.rs"]
mod range_cert_p1_tests;
#[cfg(test)]
#[path = "range_cert_p2_tests.rs"]
mod range_cert_p2_tests;
#[cfg(test)]
#[path = "range_cert_p3_tests.rs"]
mod range_cert_p3_tests;
#[cfg(test)]
#[path = "range_cert_p4_tests.rs"]
mod range_cert_p4_tests;
