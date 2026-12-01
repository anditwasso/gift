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
    #[must_use] pub fn len(&self) -> usize { self.ranges.len() }
    #[must_use] pub fn is_empty(&self) -> bool { self.ranges.is_empty() }
    #[must_use]
    pub fn find(&self, func_name: &str, node_id: u32) -> Option<&VerifiedRange> {
        self.ranges.iter().find(|r| r.func_name == func_name && r.node_id == node_id)
    }
    #[must_use]
    pub fn ranges_for_fn(&self, func_name: &str) -> Vec<&VerifiedRange> {
        self.ranges.iter().filter(|r| r.func_name == func_name).collect()
    }
}

/// Soundness or integrity violation detected by [`verify_range_bundle_soundness`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeCertError {
    UnknownFunction { func_name: String },
    NodeOutOfBounds { func_name: String, node_id: u32, node_count: usize },
    InvertedInterval { func_name: String, node_id: u32, min: i128, max: i128 },
    ExceedsI64Range { func_name: String, node_id: u32, min: i128, max: i128 },
    UnsupportedOpcode { func_name: String, node_id: u32, opcode: u8 },
    CertHashMismatch { func_name: String, node_id: u32 },
    ProofCertIdMismatch { func_name: String, node_id: u32, expected: String, actual: String },
    DuplicateCertificate { func_name: String, node_id: u32 },
    UnsafeDivision { func_name: String, node_id: u32 },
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
            Self::NodeOutOfBounds { func_name, node_id, node_count } => write!(f, "`{func_name}` node {node_id} out of bounds (len {node_count})"),
            Self::InvertedInterval { func_name, node_id, min, max } => write!(f, "`{func_name}` node {node_id} inverted [{min}, {max}]"),
            Self::ExceedsI64Range { func_name, node_id, min, max } => write!(f, "`{func_name}` node {node_id} [{min}, {max}] exceeds i64"),
            Self::UnsupportedOpcode { func_name, node_id, opcode } => write!(f, "`{func_name}` node {node_id} non-arith opcode 0x{opcode:02x}"),
            Self::CertHashMismatch { func_name, node_id } => write!(f, "`{func_name}` node {node_id} cert hash mismatch"),
            Self::ProofCertIdMismatch { func_name, node_id, expected, actual } => write!(f, "`{func_name}` node {node_id} ID mismatch: expected `{expected}`, got `{actual}`"),
            Self::DuplicateCertificate { func_name, node_id } => write!(f, "duplicate cert for `{func_name}` node {node_id}"),
            Self::UnsafeDivision { func_name, node_id } => write!(f, "`{func_name}` node {node_id} unsafe division"),
            Self::UnsoundInterval { func_name, node_id, claimed_min, claimed_max, derived_min, derived_max } => {
                write!(f, "`{func_name}` node {node_id} unsound: claimed [{claimed_min}, {claimed_max}], derived ({derived_min:?}, {derived_max:?})")
            }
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
        Self { vars: unique, index, dim, dbm, unsat: false, fuel_used: 0 }
    }
    #[must_use] pub fn var_count(&self) -> usize { self.vars.len() }
    #[must_use] pub const fn is_unsat(&self) -> bool { self.unsat }
    #[must_use] pub const fn fuel_used(&self) -> usize { self.fuel_used }
    #[inline] fn cell(&self, p: usize, q: usize) -> Option<i128> { self.dbm[p * self.dim + q] }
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
        let Some(&idx) = self.index.get(&var) else { return };
        let (pos, neg) = (2 * idx, 2 * idx + 1);
        if let Some(u) = hi && let Some(c) = u.checked_mul(2) {
            self.tighten(neg, pos, c);
        }
        if let Some(l) = lo && let Some(c) = l.checked_neg().and_then(|v| v.checked_mul(2)) {
            self.tighten(pos, neg, c);
        }
    }

    /// Adds difference constraint `lhs - rhs <= c`.
    pub fn add_diff_le(&mut self, lhs: u32, rhs: u32, c: i128) {
        if let (Some(&li), Some(&ri)) = (self.index.get(&lhs), self.index.get(&rhs)) {
            self.add_coherent(2 * ri, 2 * li, c);
        }
    }

    /// Adds sum constraint `lhs + rhs <= c`.
    pub fn add_sum_le(&mut self, lhs: u32, rhs: u32, c: i128) {
        if let (Some(&li), Some(&ri)) = (self.index.get(&lhs), self.index.get(&rhs)) {
            self.add_coherent(2 * li + 1, 2 * ri, c);
        }
    }

    /// Adds negated sum constraint `-lhs - rhs <= c` (i.e. `lhs + rhs >= -c`).
    pub fn add_neg_sum_le(&mut self, lhs: u32, rhs: u32, c: i128) {
        if let (Some(&li), Some(&ri)) = (self.index.get(&lhs), self.index.get(&rhs)) {
            self.add_coherent(2 * li, 2 * ri + 1, c);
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

    /// Runs exact lossless `i128` Floyd-Warshall + Miné strong integer closure under `fuel_cap`.
    /// Returns `true` if full closure completed within `fuel_cap`, or `false` if fuel-capped.
    pub fn close(&mut self, fuel_cap: usize) -> bool {
        let n = self.dim;
        for k in 0..n {
            for i in 0..n {
                let Some(d_ik) = self.cell(i, k) else { continue };
                for j in 0..n {
                    if self.fuel_used >= fuel_cap { return false; }
                    self.fuel_used += 1;
                    if let Some(d_kj) = self.cell(k, j) && let Some(cand) = d_ik.checked_add(d_kj) {
                        self.tighten(i, j, cand);
                    }
                }
            }
        }
        for i in 0..self.vars.len() {
            let (p, q) = (2 * i, 2 * i + 1);
            for (r, c_idx) in [(q, p), (p, q)] {
                if let Some(c) = self.cell(r, c_idx) && let Some(t) = c.div_euclid(2).checked_mul(2) {
                    self.tighten(r, c_idx, t);
                }
            }
        }
        for p in 0..n {
            let Some(a) = self.cell(p, p ^ 1) else { continue };
            let half_a = a.div_euclid(2);
            for q in 0..n {
                if self.fuel_used >= fuel_cap { return false; }
                self.fuel_used += 1;
                if let Some(b) = self.cell(q ^ 1, q) && let Some(cand) = half_a.checked_add(b.div_euclid(2)) {
                    self.tighten(p, q, cand);
                }
            }
        }
        self.unsat = (0..n).any(|i| self.cell(i, i).is_some_and(|v| v < 0));
        true
    }
    #[must_use]
    pub fn query_interval(&self, var: u32) -> (Option<i128>, Option<i128>) {
        let Some(&idx) = self.index.get(&var) else { return (None, None) };
        let (pos, neg) = (2 * idx, 2 * idx + 1);
        (self.cell(pos, neg).and_then(|c| c.div_euclid(2).checked_neg()), self.cell(neg, pos).map(|c| c.div_euclid(2)))
    }
    #[must_use]
    pub fn query_diff(&self, lhs: u32, rhs: u32) -> (Option<i128>, Option<i128>) {
        let (Some(&li), Some(&ri)) = (self.index.get(&lhs), self.index.get(&rhs)) else { return (None, None) };
        (self.cell(2 * li, 2 * ri).and_then(i128::checked_neg), self.cell(2 * ri, 2 * li))
    }
    #[must_use]
    pub fn query_sum(&self, lhs: u32, rhs: u32) -> (Option<i128>, Option<i128>) {
        let (Some(&li), Some(&ri)) = (self.index.get(&lhs), self.index.get(&rhs)) else { return (None, None) };
        (self.cell(2 * li, 2 * ri + 1).and_then(i128::checked_neg), self.cell(2 * li + 1, 2 * ri))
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
    if !matches!(op, OpCode::ISub | OpCode::IAdd) { return None; }
    let mut active = BTreeSet::from([lhs, rhs]);
    loop {
        let before = active.len();
        for &(u, v, _) in relations {
            if active.len() >= MAX_OCTAGON_VARS { break; }
            if active.contains(&u) {
                active.insert(v);
            } else if active.contains(&v) {
                active.insert(u);
            }
        }
        if active.len() == before || active.len() >= MAX_OCTAGON_VARS { break; }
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
    if zone.is_unsat() { return None; }
    Some(if op == OpCode::ISub { zone.query_diff(lhs, rhs) } else { zone.query_sum(lhs, rhs) })
}

/// Potentially half-bounded `i128` interval delegating closed arithmetic/joins to [`ClosedInterval`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct IntervalBounds {
    lo: Option<i128>,
    hi: Option<i128>,
}

impl IntervalBounds {
    const UNBOUNDED: Self = Self { lo: None, hi: None };

    #[must_use] const fn closed(lo: i128, hi: i128) -> Self { Self { lo: Some(lo), hi: Some(hi) } }
    #[must_use] const fn singleton(val: i128) -> Self { Self::closed(val, val) }
    #[must_use]
    const fn to_closed_interval(self) -> ClosedInterval {
        match (self.lo, self.hi) {
            (Some(lo), Some(hi)) => ClosedInterval::range(lo, hi),
            _ => ClosedInterval::Top,
        }
    }
    #[must_use]
    const fn as_closed(self) -> Option<(i128, i128)> {
        match self.to_closed_interval() {
            ClosedInterval::Range(lo, hi) => Some((lo, hi)),
            ClosedInterval::Bottom | ClosedInterval::Top => None,
        }
    }
    #[must_use] const fn is_empty(self) -> bool { matches!(self.to_closed_interval(), ClosedInterval::Bottom) }
    #[must_use]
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
    #[must_use]
    fn meet(self, other: Self) -> Self {
        Self {
            lo: match (self.lo, other.lo) { (Some(a), Some(b)) => Some(a.max(b)), (a, b) => a.or(b) },
            hi: match (self.hi, other.hi) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) },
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
    #[must_use]
    fn get(&self, id: u32) -> IntervalBounds {
        self.bounds.get(&id).copied().unwrap_or(IntervalBounds::UNBOUNDED)
    }
    fn set(&mut self, id: u32, b: IntervalBounds) {
        if b == IntervalBounds::UNBOUNDED { self.bounds.remove(&id); } else { self.bounds.insert(id, b); }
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
    #[must_use]
    fn has_relation_for(&self, a: u32, b: u32) -> bool {
        self.relations.iter().any(|&(l, r, _)| l == a || r == a || l == b || r == b)
    }
    #[must_use]
    fn join_all(envs: &[Self]) -> Self {
        let reachable: Vec<&Self> = envs.iter().filter(|e| !e.unreachable).collect();
        let Some((&first, rest)) = reachable.split_first() else {
            return Self { unreachable: !envs.is_empty(), ..Self::default() };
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProvenArith {
    min: i128,
    max: i128,
}

/// Derives all sound `VerifiedRange` `i128` interval certificates for `module`.
#[must_use]
pub fn derive_verified_ranges(module: &UpqModule) -> RangeCertBundle {
    let mut ranges = Vec::new();
    for arena in &module.functions {
        let func_name = resolve_func_name(module, arena);
        for (node_id, p) in analyze_function_ranges(arena) {
            let Some(&node) = arena.node(NodeId(node_id)) else { continue };
            let cert_hash = compute_range_cert_hash(&module.name, &func_name, arena.fn_def_id, node_id, node, p.min, p.max);
            ranges.push(VerifiedRange {
                func_name: func_name.clone(),
                node_id,
                min: p.min,
                max: p.max,
                proof_cert_id: format_proof_cert_id(&cert_hash),
                cert_hash,
            });
        }
    }
    RangeCertBundle { module_name: module.name.clone(), ranges }
}

/// Independent soundness and integrity checker for a [`RangeCertBundle`] against `module`.
pub fn verify_range_bundle_soundness(module: &UpqModule, bundle: &RangeCertBundle) -> Result<usize, RangeCertError> {
    let mut seen: BTreeSet<(&str, u32)> = BTreeSet::new();
    let mut cache: BTreeMap<u64, BTreeMap<u32, ProvenArith>> = BTreeMap::new();

    for cert in &bundle.ranges {
        let (fn_name, nid) = (&cert.func_name, cert.node_id);
        if !seen.insert((fn_name.as_str(), nid)) { return Err(RangeCertError::DuplicateCertificate { func_name: fn_name.clone(), node_id: nid }); }
        if cert.min > cert.max { return Err(RangeCertError::InvertedInterval { func_name: fn_name.clone(), node_id: nid, min: cert.min, max: cert.max }); }
        if !fits_i64(cert.min, cert.max) { return Err(RangeCertError::ExceedsI64Range { func_name: fn_name.clone(), node_id: nid, min: cert.min, max: cert.max }); }
        let Some(arena) = find_arena_by_name(module, fn_name) else {
            return Err(RangeCertError::UnknownFunction { func_name: fn_name.clone() });
        };
        let Some(&node) = arena.node(NodeId(nid)) else {
            return Err(RangeCertError::NodeOutOfBounds { func_name: fn_name.clone(), node_id: nid, node_count: arena.nodes.len() });
        };
        let Some(op) = node.opcode().filter(|&op| is_certifiable_arith(op)) else {
            return Err(RangeCertError::UnsupportedOpcode { func_name: fn_name.clone(), node_id: nid, opcode: node.op });
        };

        let expected_hash = compute_range_cert_hash(&module.name, fn_name, arena.fn_def_id, nid, node, cert.min, cert.max);
        if !ct_eq_digest(&cert.cert_hash, &expected_hash) { return Err(RangeCertError::CertHashMismatch { func_name: fn_name.clone(), node_id: nid }); }
        let expected_id = format_proof_cert_id(&expected_hash);
        if cert.proof_cert_id != expected_id {
            return Err(RangeCertError::ProofCertIdMismatch {
                func_name: fn_name.clone(), node_id: nid, expected: expected_id, actual: cert.proof_cert_id.clone(),
            });
        }

        let fn_derived = cache.entry(arena.fn_def_id).or_insert_with(|| analyze_function_ranges(arena));
        let Some(proven) = fn_derived.get(&nid) else {
            return Err(if op == OpCode::IDivS {
                RangeCertError::UnsafeDivision { func_name: fn_name.clone(), node_id: nid }
            } else {
                RangeCertError::UnsoundInterval {
                    func_name: fn_name.clone(), node_id: nid,
                    claimed_min: cert.min, claimed_max: cert.max, derived_min: None, derived_max: None,
                }
            });
        };
        if cert.min > proven.min || proven.max > cert.max {
            return Err(RangeCertError::UnsoundInterval {
                func_name: fn_name.clone(), node_id: nid,
                claimed_min: cert.min, claimed_max: cert.max,
                derived_min: Some(proven.min), derived_max: Some(proven.max),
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

#[must_use]
const fn is_certifiable_arith(op: OpCode) -> bool {
    matches!(op, OpCode::IAdd | OpCode::ISub | OpCode::IMul | OpCode::IDivS)
}

#[must_use]
const fn fits_i64(lo: i128, hi: i128) -> bool {
    lo <= hi && lo >= I64_MIN_I128 && hi <= I64_MAX_I128
}

#[must_use]
fn resolve_func_name(module: &UpqModule, arena: &UpqFunctionArena) -> String {
    module.find_sig_by_id(arena.fn_def_id).map_or_else(|| format!("fn_{}", arena.fn_def_id), |s| s.name.clone())
}

#[must_use]
fn find_arena_by_name<'a>(module: &'a UpqModule, func_name: &str) -> Option<&'a UpqFunctionArena> {
    module.find_fn_by_name(func_name).or_else(|| module.functions.iter().find(|a| resolve_func_name(module, a) == func_name))
}

#[must_use]
fn analyze_function_ranges(arena: &UpqFunctionArena) -> BTreeMap<u32, ProvenArith> {
    if arena.block_spans.is_empty() {
        let (mut env, mut proven) = (IntervalEnv::default(), BTreeMap::new());
        for (idx, &node) in arena.nodes.iter().enumerate() {
            eval_node(arena, idx as u32, node, false, &mut env, &mut proven);
            if env.unreachable { break; }
        }
        return proven;
    }

    let n_blks = arena.block_spans.len();
    let mut exit_envs: Vec<Option<IntervalEnv>> = vec![None; n_blks];
    let mut incoming: Vec<Vec<IntervalEnv>> = vec![Vec::new(); n_blks];
    let mut proven = BTreeMap::new();

    for blk_idx in 0..n_blks {
        let Some(span) = arena.block(BlockId(blk_idx as u32)) else { continue };
        let has_back = arena.ext_slice(span.pred_start, span.pred_len).is_some_and(|ps| ps.iter().any(|&p| (p as usize) >= blk_idx));
        let is_loop_hdr = span.loop_depth() > 0 || has_back;

        let mut env = if blk_idx == 0 {
            IntervalEnv::default()
        } else if !incoming[blk_idx].is_empty() {
            IntervalEnv::join_all(&incoming[blk_idx])
        } else {
            let preds: Vec<IntervalEnv> = arena
                .ext_slice(span.pred_start, span.pred_len)
                .into_iter()
                .flatten()
                .filter_map(|&p| ((p as usize) < blk_idx).then(|| exit_envs[p as usize].clone()).flatten())
                .collect();
            if preds.is_empty() {
                IntervalEnv { unreachable: true, ..IntervalEnv::default() }
            } else {
                IntervalEnv::join_all(&preds)
            }
        };

        if env.unreachable {
            exit_envs[blk_idx] = Some(env);
            continue;
        }
        let start = span.node_start as usize;
        let Some(end) = start.checked_add(span.node_len as usize).map(|e| e.min(arena.nodes.len())) else { continue };
        let Some(nodes) = arena.nodes.get(start..end) else { continue };
        for (off, &node) in nodes.iter().enumerate() {
            eval_node(arena, (start + off) as u32, node, is_loop_hdr, &mut env, &mut proven);
            if env.unreachable { break; }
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
    if start >= end { return; }
    let term = arena.nodes[end - 1];
    match term.opcode() {
        Some(OpCode::Branch) => {
            for (target, truth) in [(term.b as usize, true), (term.c as usize, false)] {
                if target > blk_idx && target < incoming.len() {
                    let mut edge_env = exit_env.clone();
                    refine_cond(arena, term.a, truth, &mut edge_env, 0);
                    incoming[target].push(edge_env);
                }
            }
        }
        Some(OpCode::Jump) => {
            let target = term.a as usize;
            if target > blk_idx && target < incoming.len() {
                incoming[target].push(exit_env.clone());
            }
        }
        Some(_) => {
            if let Some(span) = arena.block(BlockId(blk_idx as u32))
                && let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len)
            {
                for &s in succs {
                    let succ = s as usize;
                    if succ > blk_idx && succ < incoming.len() {
                        incoming[succ].push(exit_env.clone());
                    }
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
    proven: &mut BTreeMap<u32, ProvenArith>,
) {
    let Some(op) = node.opcode() else {
        env.set(node_id, IntervalBounds::UNBOUNDED);
        return;
    };
    let enc = node.meta_decoded().operand_enc();
    match op {
        OpCode::ConstInt => {
            let val = match enc {
                OperandEnc::Imm64 => node.imm64().map(|v| i128::from(v as i64)),
                OperandEnc::Inline3 => Some(i128::from(node.a as i32)),
                _ => None,
            };
            env.set(node_id, val.map_or(IntervalBounds::UNBOUNDED, IntervalBounds::singleton));
        }
        OpCode::ZeroInit => env.set(node_id, IntervalBounds::singleton(0)),
        OpCode::ConstBool => {
            let val = const_bool_value(arena, node_id).map(|b| i128::from(u8::from(b)));
            env.set(node_id, val.map_or(IntervalBounds::UNBOUNDED, IntervalBounds::singleton));
        }
        OpCode::Param | OpCode::Call | OpCode::Load => env.set(
            node_id,
            if arena.types.get(node_id as usize).copied() == Some(TY_I64) {
                IntervalBounds::closed(I64_MIN_I128, I64_MAX_I128)
            } else {
                IntervalBounds::UNBOUNDED
            },
        ),
        OpCode::Assume => {
            if enc == OperandEnc::Inline3 {
                refine_cond(arena, node.a, true, env, 0);
            }
            env.set(node_id, IntervalBounds::UNBOUNDED);
        }
        OpCode::Assert => {
            // Do not blindly treat unproved `Assert` as `Assume`; only refine when
            // explicitly marked as a proven precondition/guard (`node.b != 0`).
            if enc == OperandEnc::Inline3 && node.b != 0 {
                refine_cond(arena, node.a, true, env, 0);
            }
            env.set(node_id, IntervalBounds::UNBOUNDED);
        }
        OpCode::IAdd | OpCode::ISub => {
            let res = eval_checked_add_sub(env, node, op);
            record_arith(node_id, res, env, proven);
        }
        OpCode::IMul => record_arith(node_id, eval_closed_binop(env, node, ClosedInterval::mul), env, proven),
        OpCode::IDivS => record_arith(node_id, eval_checked_idivs(env, node), env, proven),
        OpCode::INeg => {
            let b = (enc == OperandEnc::Inline3)
                .then(|| env.get(node.a).as_closed())
                .flatten()
                .and_then(|(lo, hi)| Some(IntervalBounds::closed(hi.checked_neg()?, lo.checked_neg()?)))
                .unwrap_or(IntervalBounds::UNBOUNDED);
            env.set(node_id, b);
        }
        OpCode::BitAnd => env.set(node_id, eval_bitand(env, node)),
        OpCode::BitOr => env.set(node_id, eval_bitor_xor(env, node, false)),
        OpCode::BitXor => env.set(node_id, eval_bitor_xor(env, node, true)),
        OpCode::ShrU | OpCode::ShrS | OpCode::Shl => env.set(node_id, eval_shift(env, node, op)),
        OpCode::Select => env.set(
            node_id,
            if enc == OperandEnc::Inline3 { env.get(node.b).join(env.get(node.c)) } else { IntervalBounds::UNBOUNDED },
        ),
        OpCode::Phi => env.set(
            node_id,
            if !is_loop_hdr && enc == OperandEnc::Inline3 && node.a < node_id && node.b < node_id {
                env.get(node.a).join(env.get(node.b))
            } else {
                IntervalBounds::UNBOUNDED
            },
        ),
        _ => env.set(node_id, IntervalBounds::UNBOUNDED),
    }
}

fn record_arith(node_id: u32, result: Option<(i128, i128)>, env: &mut IntervalEnv, proven: &mut BTreeMap<u32, ProvenArith>) {
    if let Some((lo, hi)) = result && fits_i64(lo, hi) {
        env.set(node_id, IntervalBounds::closed(lo, hi));
        proven.insert(node_id, ProvenArith { min: lo, max: hi });
    } else {
        env.set(node_id, IntervalBounds::UNBOUNDED);
    }
}

#[must_use]
fn eval_closed_binop(env: &IntervalEnv, node: UpqNode, op: fn(ClosedInterval, ClosedInterval) -> ClosedInterval) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 { return None; }
    match op(env.get(node.a).to_closed_interval(), env.get(node.b).to_closed_interval()) {
        ClosedInterval::Range(lo, hi) => Some((lo, hi)),
        ClosedInterval::Bottom | ClosedInterval::Top => None,
    }
}

#[must_use]
fn eval_checked_add_sub(env: &mut IntervalEnv, node: UpqNode, op: OpCode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 { return None; }
    let (a, b) = (env.get(node.a).to_closed_interval(), env.get(node.b).to_closed_interval());
    let mut bounds = match if op == OpCode::IAdd { a.add(b) } else { a.sub(b) } {
        ClosedInterval::Range(lo, hi) => IntervalBounds::closed(lo, hi),
        ClosedInterval::Bottom => { env.unreachable = true; return None; }
        ClosedInterval::Top => IntervalBounds::UNBOUNDED,
    };
    let needs_cegar = match bounds.as_closed() {
        Some((lo, hi)) => !fits_i64(lo, hi) || ((lo..=hi).contains(&0) && lo < hi),
        None => true,
    };
    if needs_cegar && env.has_relation_for(node.a, node.b) {
        let table: Vec<(u32, Option<i128>, Option<i128>)> = env.bounds.iter().map(|(&id, ib)| (id, ib.lo, ib.hi)).collect();
        match lift_cegar_octagon_refinement(node.a, node.b, op, &table, &env.relations, DEFAULT_OCTAGON_FUEL) {
            Some((oct_lo, oct_hi)) => {
                bounds = bounds.meet(IntervalBounds { lo: oct_lo, hi: oct_hi });
                if bounds.is_empty() { env.unreachable = true; return None; }
            }
            None => { env.unreachable = true; return None; }
        }
    }
    bounds.as_closed()
}

#[must_use]
fn eval_checked_idivs(env: &IntervalEnv, node: UpqNode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 { return None; }
    let ((a0, a1), (b0, b1)) = (env.get(node.a).as_closed()?, env.get(node.b).as_closed()?);
    if (b0..=b1).contains(&0) || (a0 <= I64_MIN_I128 && (b0..=b1).contains(&-1)) { return None; }
    let qs = [a0.checked_div(b0)?, a0.checked_div(b1)?, a1.checked_div(b0)?, a1.checked_div(b1)?];
    Some((*qs.iter().min()?, *qs.iter().max()?))
}

#[must_use]
fn eval_bitand(env: &IntervalEnv, node: UpqNode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 { return IntervalBounds::UNBOUNDED; }
    match (env.get(node.a).as_closed(), env.get(node.b).as_closed()) {
        (Some((a0, a1)), Some((b0, b1))) if a0 == a1 && b0 == b1 && fits_i64(a0, a1) && fits_i64(b0, b1) => {
            IntervalBounds::singleton(i128::from((a0 as i64) & (b0 as i64)))
        }
        (Some((a0, a1)), Some((b0, b1))) if a0 >= 0 && b0 >= 0 && a1 <= I64_MAX_I128 && b1 <= I64_MAX_I128 => {
            IntervalBounds::closed(0, a1.min(b1))
        }
        (Some((lo, hi)), _) | (_, Some((lo, hi))) if lo >= 0 && hi <= I64_MAX_I128 => IntervalBounds::closed(0, hi),
        _ => IntervalBounds::UNBOUNDED,
    }
}

#[must_use]
fn eval_bitor_xor(env: &IntervalEnv, node: UpqNode, is_xor: bool) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 { return IntervalBounds::UNBOUNDED; }
    let (Some((a0, a1)), Some((b0, b1))) = (env.get(node.a).as_closed(), env.get(node.b).as_closed()) else {
        return IntervalBounds::UNBOUNDED;
    };
    if a0 == a1 && b0 == b1 && fits_i64(a0, a1) && fits_i64(b0, b1) {
        let exact = if is_xor { (a0 as i64) ^ (b0 as i64) } else { (a0 as i64) | (b0 as i64) };
        return IntervalBounds::singleton(i128::from(exact));
    }
    if a0 >= 0 && b0 >= 0 && a1 <= I64_MAX_I128 && b1 <= I64_MAX_I128 {
        let bits = (a1 as u64) | (b1 as u64);
        let max_v = if bits == 0 { 0 } else { u64::MAX >> bits.leading_zeros() };
        return IntervalBounds::closed(if is_xor { 0 } else { a0.max(b0) }, i128::from(max_v));
    }
    IntervalBounds::UNBOUNDED
}

#[must_use]
fn eval_shift(env: &IntervalEnv, node: UpqNode, op: OpCode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 { return IntervalBounds::UNBOUNDED; }
    let Some((s0, s1)) = env.get(node.b).as_closed() else { return IntervalBounds::UNBOUNDED };
    let max_s = if op == OpCode::Shl { 62 } else { 63 };
    if s0 != s1 || !(0..=max_s).contains(&s0) { return IntervalBounds::UNBOUNDED; }
    let shift = s0 as u32;
    match (op, env.get(node.a).as_closed()) {
        (OpCode::ShrU, Some((a0, a1))) if a0 >= 0 && a1 <= I64_MAX_I128 => IntervalBounds::closed(a0 >> shift, a1 >> shift),
        (OpCode::ShrU, _) if shift >= 1 => IntervalBounds::closed(0, i128::from(u64::MAX >> shift)),
        (OpCode::ShrS, Some((a0, a1))) if fits_i64(a0, a1) => IntervalBounds::closed(a0 >> shift, a1 >> shift),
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

#[must_use]
fn const_bool_value(arena: &UpqFunctionArena, node_id: u32) -> Option<bool> {
    let node = arena.node(NodeId(node_id))?;
    if node.opcode() != Some(OpCode::ConstBool) { return None; }
    match node.meta_decoded().operand_enc() {
        OperandEnc::Inline3 => Some(node.a != 0),
        OperandEnc::Imm64 => node.imm64().map(|v| v != 0),
        _ => None,
    }
}

fn refine_ne_const(env: &mut IntervalEnv, target_id: u32, other: IntervalBounds) {
    let Some((c0, c1)) = other.as_closed() else { return };
    if c0 != c1 { return; }
    let cur = env.get(target_id);
    if cur.lo == Some(c0) && let Some(next_lo) = c0.checked_add(1) {
        env.refine(target_id, IntervalBounds { lo: Some(next_lo), hi: None });
    }
    if cur.hi == Some(c1) && let Some(next_hi) = c1.checked_sub(1) {
        env.refine(target_id, IntervalBounds { lo: None, hi: Some(next_hi) });
    }
}

fn refine_order(env: &mut IntervalEnv, lo_id: u32, hi_id: u32, strict: bool) {
    let delta = i128::from(strict);
    let (lo_b, hi_b) = (env.get(lo_id), env.get(hi_id));
    if let Some(r_hi) = hi_b.hi && let Some(bound) = r_hi.checked_sub(delta) {
        env.refine(lo_id, IntervalBounds { lo: None, hi: Some(bound) });
    }
    if let Some(l_lo) = lo_b.lo && let Some(bound) = l_lo.checked_add(delta) {
        env.refine(hi_id, IntervalBounds { lo: Some(bound), hi: None });
    }
}

fn refine_cond(arena: &UpqFunctionArena, cond_id: u32, truth: bool, env: &mut IntervalEnv, depth: u8) {
    if depth >= 8 { return; }
    let Some(cond) = arena.node(NodeId(cond_id)) else { return };
    if let Some(const_truth) = const_bool_value(arena, cond_id) {
        if const_truth != truth { env.unreachable = true; }
        return;
    }
    if cond.opcode() != Some(OpCode::ICmp) || cond.meta_decoded().operand_enc() != OperandEnc::Inline3 { return; }
    let Some(raw_pred) = CmpPred::from_u32(cond.c) else { return };
    let pred = if truth { raw_pred } else { negate_cmp_pred(raw_pred) };
    let (lhs_id, rhs_id) = (cond.a, cond.b);

    if matches!(pred, CmpPred::Eq | CmpPred::Ne) {
        let eq_pol = pred == CmpPred::Eq;
        if let Some(rb) = const_bool_value(arena, rhs_id) {
            refine_cond(arena, lhs_id, eq_pol == rb, env, depth + 1);
            return;
        }
        if let Some(lb) = const_bool_value(arena, lhs_id) {
            refine_cond(arena, rhs_id, eq_pol == lb, env, depth + 1);
            return;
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

#[must_use]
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
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, ZoneTag};

    struct TestIr { b: CfgBuilder }

    impl TestIr {
        fn new() -> (Self, BlockId) {
            let mut b = CfgBuilder::new();
            let entry = b.new_block();
            b.switch_to_block(entry);
            (Self { b }, entry)
        }
        fn emit(&mut self, op: OpCode, a: u32, b: u32, c: u32, ty: gift_ir::upq::TypeId, is_term: bool) -> NodeId {
            let (mult, flags) = if is_term {
                (MultGrade::Zero, NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED))
            } else {
                (MultGrade::Unrestricted, NodeFlags::EMPTY.with(NodeFlags::IS_PURE))
            };
            let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, mult, OperandEnc::Inline3);
            self.b.emit(UpqNode::new(op, meta, flags, a, b, c), ty, DebugSpan::DUMMY)
        }
        fn param(&mut self, idx: u32) -> NodeId { self.emit(OpCode::Param, idx, 0, 0, TY_I64, false) }
        fn cbool(&mut self, v: bool) -> NodeId { self.emit(OpCode::ConstBool, u32::from(v), 0, 0, TY_BOOL, false) }
        fn bin(&mut self, op: OpCode, l: NodeId, r: NodeId) -> NodeId { self.emit(op, l.raw(), r.raw(), 0, TY_I64, false) }
        fn icmp(&mut self, l: NodeId, r: NodeId, p: CmpPred) -> NodeId { self.emit(OpCode::ICmp, l.raw(), r.raw(), p.as_u32(), TY_BOOL, false) }
        fn br(&mut self, c: NodeId, t: BlockId, e: BlockId) { self.emit(OpCode::Branch, c.raw(), t.raw(), e.raw(), TY_UNIT, true); }
        fn jmp(&mut self, t: BlockId) { self.emit(OpCode::Jump, t.raw(), 0, 0, TY_UNIT, true); }
        fn ret(&mut self, v: NodeId) { self.emit(OpCode::Return, v.raw(), 0, 0, TY_UNIT, true); }
        fn c64(&mut self, val: i64) -> NodeId {
            let n = UpqNode::with_imm64(
                OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE), val as u64, 0,
            );
            self.b.emit(n, TY_I64, DebugSpan::DUMMY)
        }
        fn assert(&mut self, cond: NodeId) {
            let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::BoundedAbort, MultGrade::Zero, OperandEnc::Inline3);
            let n = UpqNode::new(OpCode::Assert, meta, NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED), cond.raw(), 0, 0);
            self.b.emit(n, TY_UNIT, DebugSpan::DUMMY);
        }
        fn assume(&mut self, cond: NodeId) {
            let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Zero, OperandEnc::Inline3);
            let n = UpqNode::new(OpCode::Assume, meta, NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED), cond.raw(), 0, 0);
            self.b.emit(n, TY_UNIT, DebugSpan::DUMMY);
        }
        fn finish_mod(self, name: &str, fn_id: u64, params: u32) -> UpqModule {
            let mut m = UpqModule::new("range_cert_test_mod");
            m.intern_default_types();
            m.fn_sigs.push(IrFnSig {
                fn_def_id: fn_id, name: String::from(name), param_count: params,
                param_types: vec![TY_I64; params as usize], ret_type: TY_I64,
                zone: ZoneTag::ZoneA, forbid_cow_clone: true, declared_effects: Vec::new(), unwind_tier: UnwindTier::NoUnwind,
            });
            m.functions.push(self.b.finish(fn_id, 1));
            m
        }
    }
    fn forge_single(m: &UpqModule, func: &str, nid: NodeId, min: i128, max: i128) -> RangeCertBundle {
        let a = &m.functions[0];
        let hash = compute_range_cert_hash(&m.name, func, a.fn_def_id, nid.raw(), a.nodes[nid.index()], min, max);
        RangeCertBundle {
            module_name: m.name.clone(),
            ranges: vec![VerifiedRange {
                func_name: String::from(func), node_id: nid.raw(), min, max,
                proof_cert_id: format_proof_cert_id(&hash), cert_hash: hash,
            }],
        }
    }

    #[test]
    fn provable_constant_and_bitmask_arithmetic_erasure() {
        let (mut ir, _) = TestIr::new();
        let (p0, mask, ten) = (ir.param(0), ir.c64(0xFF), ir.c64(10));
        let masked = ir.bin(OpCode::BitAnd, p0, mask);
        let sum = ir.bin(OpCode::IAdd, masked, ten);
        let prod = ir.bin(OpCode::IMul, sum, ten);
        let diff = ir.bin(OpCode::ISub, prod, mask);
        let quot = ir.bin(OpCode::IDivS, diff, ten);
        ir.ret(quot);

        let m = ir.finish_mod("masked_math", 1, 1);
        let b = derive_verified_ranges(&m);
        assert_eq!(b.len(), 4);
        for (node, exp) in [(sum, (10, 265)), (prod, (100, 2650)), (diff, (-155, 2395)), (quot, (-15, 239))] {
            let c = b.find("masked_math", node.raw()).expect("certified");
            assert_eq!((c.min, c.max), exp);
            assert!(c.proof_cert_id.starts_with("GFC3-RNG-"));
        }
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(4));
    }

    #[test]
    fn branch_guard_refinement_certifies_bounded_param_and_nonzero_div() {
        let (mut ir, b0) = TestIr::new();
        let (b1, b2, b_exit) = (ir.b.new_block(), ir.b.new_block(), ir.b.new_block());
        let (x, zero) = (ir.param(0), ir.c64(0));
        let ge0 = ir.icmp(x, zero, CmpPred::GeS);
        ir.br(ge0, b1, b_exit);
        ir.b.switch_to_block(b1);
        let hi_lim = ir.c64(1000);
        let le_hi = ir.icmp(x, hi_lim, CmpPred::LeS);
        ir.br(le_hi, b2, b_exit);
        ir.b.switch_to_block(b2);
        let (one, numer) = (ir.c64(1), ir.c64(10_000));
        let denom = ir.bin(OpCode::IAdd, x, one);
        let quot = ir.bin(OpCode::IDivS, numer, denom);
        ir.ret(quot);
        ir.b.switch_to_block(b_exit);
        ir.ret(zero);
        for (u, v) in [(b0, b1), (b0, b_exit), (b1, b2), (b1, b_exit)] { ir.b.add_edge(u, v); }

        let m = ir.finish_mod("guarded_div", 2, 1);
        let b = derive_verified_ranges(&m);
        assert_eq!(b.len(), 2);
        let d = b.find("guarded_div", denom.raw()).expect("denom certified");
        let q = b.find("guarded_div", quot.raw()).expect("quot certified");
        assert_eq!((d.min, d.max), (1, 1001));
        assert_eq!((q.min, q.max), (9, 10_000));
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(2));
    }

    #[test]
    fn fail_closed_on_overflow_and_unbounded_param() {
        let (mut ir, _) = TestIr::new();
        let (max_v, one, p0) = (ir.c64(i64::MAX), ir.c64(1), ir.param(0));
        let ovf = ir.bin(OpCode::IAdd, max_v, one);
        let unk = ir.bin(OpCode::IAdd, p0, one);
        let sum = ir.bin(OpCode::IAdd, ovf, unk);
        ir.ret(sum);

        let m = ir.finish_mod("overflow_and_unknown", 3, 1);
        let b = derive_verified_ranges(&m);
        assert!(b.is_empty());
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(0));
        assert!(matches!(verify_range_bundle_soundness(&m, &forge_single(&m, "overflow_and_unknown", ovf, 0, 10)), Err(RangeCertError::UnsoundInterval { .. })));
    }

    #[test]
    fn fail_closed_on_division_by_zero_and_i64_min_div_neg_one() {
        let (mut ir, _) = TestIr::new();
        let (numer, p0, mask) = (ir.c64(100), ir.param(0), ir.c64(0x0F));
        let maybe_zero = ir.bin(OpCode::BitAnd, p0, mask);
        let div_zero = ir.bin(OpCode::IDivS, numer, maybe_zero);
        let (min_v, neg_one) = (ir.c64(i64::MIN), ir.c64(-1));
        let div_ovf = ir.bin(OpCode::IDivS, min_v, neg_one);
        ir.ret(div_ovf);

        let m = ir.finish_mod("unsafe_divs", 4, 1);
        assert!(derive_verified_ranges(&m).is_empty());
        assert_eq!(
            verify_range_bundle_soundness(&m, &forge_single(&m, "unsafe_divs", div_zero, 0, 100)),
            Err(RangeCertError::UnsafeDivision { func_name: String::from("unsafe_divs"), node_id: div_zero.raw() })
        );
    }

    #[test]
    fn fail_closed_on_loop_widened_phi() {
        let (mut ir, entry) = TestIr::new();
        let hdr = ir.b.new_block();
        let (zero, one) = (ir.c64(0), ir.c64(1));
        ir.jmp(hdr);
        ir.b.switch_to_block(hdr);
        let phi = ir.bin(OpCode::Phi, zero, zero);
        let next = ir.bin(OpCode::IAdd, phi, one);
        ir.ret(next);
        ir.b.add_edge(entry, hdr);
        ir.b.add_edge(hdr, hdr);
        ir.b.set_loop_depth_and_flags(hdr, 1);

        let m = ir.finish_mod("loop_widen", 6, 0);
        let b = derive_verified_ranges(&m);
        assert!(b.is_empty());
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(0));
    }

    #[test]
    fn tamper_detection_rejects_modified_cert_hash_and_bounds() {
        let (mut ir, _) = TestIr::new();
        let (a, b) = (ir.c64(20), ir.c64(22));
        let sum = ir.bin(OpCode::IAdd, a, b);
        ir.ret(sum);

        let m = ir.finish_mod("const_add", 5, 0);
        let bundle = derive_verified_ranges(&m);
        assert_eq!(verify_range_bundle_soundness(&m, &bundle), Ok(1));

        let mut bad_hash = bundle.clone();
        bad_hash.ranges[0].cert_hash[0] ^= 0x01;
        assert_eq!(verify_range_bundle_soundness(&m, &bad_hash), Err(RangeCertError::CertHashMismatch { func_name: String::from("const_add"), node_id: sum.raw() }));

        let mut bad_id = bundle;
        bad_id.ranges[0].proof_cert_id = String::from("GFC3-RNG-00000000000000000000000000000000");
        assert!(matches!(verify_range_bundle_soundness(&m, &bad_id), Err(RangeCertError::ProofCertIdMismatch { .. })));

        assert_eq!(
            verify_range_bundle_soundness(&m, &forge_single(&m, "const_add", sum, 0, 41)),
            Err(RangeCertError::UnsoundInterval { func_name: String::from("const_add"), node_id: sum.raw(), claimed_min: 0, claimed_max: 41, derived_min: Some(42), derived_max: Some(42) })
        );
    }

    #[test]
    fn fib_branch_guard_proves_n_ge_2_and_rejects_unproven_add() {
        let (mut ir, entry) = TestIr::new();
        let (base, rec) = (ir.b.new_block(), ir.b.new_block());
        let (n, one) = (ir.param(0), ir.c64(1));
        let le_one = ir.icmp(n, one, CmpPred::LeS);
        ir.br(le_one, base, rec);
        ir.b.switch_to_block(base);
        ir.ret(n);
        ir.b.switch_to_block(rec);
        let two = ir.c64(2);
        let (n_m1, n_m2, n_p1) = (ir.bin(OpCode::ISub, n, one), ir.bin(OpCode::ISub, n, two), ir.bin(OpCode::IAdd, n, one));
        ir.ret(n_p1);
        ir.b.add_edge(entry, base);
        ir.b.add_edge(entry, rec);

        let m = ir.finish_mod("fib", 7, 1);
        let b = derive_verified_ranges(&m);
        assert_eq!(b.len(), 2);
        let c1 = b.find("fib", n_m1.raw()).expect("n - 1 certified");
        let c2 = b.find("fib", n_m2.raw()).expect("n - 2 certified");
        assert_eq!((c1.min, c1.max), (1, I64_MAX_I128 - 1));
        assert_eq!((c2.min, c2.max), (0, I64_MAX_I128 - 2));
        assert!(b.find("fib", n_p1.raw()).is_none());
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(2));
    }

    #[test]
    fn assert_and_never_contracts_tighten_intervals_and_certify_arith() {
        let (mut ir, _) = TestIr::new();
        let (x, y) = (ir.param(0), ir.param(1));
        let (one, two, five, twenty, cf) = (ir.c64(1), ir.c64(2), ir.c64(5), ir.c64(20), ir.cbool(false));
        let (c1, c2, y_le_1) = (ir.icmp(x, five, CmpPred::GeS), ir.icmp(x, twenty, CmpPred::LtS), ir.icmp(y, one, CmpPred::LeS));
        let not_y = ir.icmp(y_le_1, cf, CmpPred::Eq);
        for c in [c1, c2, not_y] { ir.assume(c); }
        let (x_p1, y_m2, y_p1) = (ir.bin(OpCode::IAdd, x, one), ir.bin(OpCode::ISub, y, two), ir.bin(OpCode::IAdd, y, one));
        ir.ret(y_p1);

        let m = ir.finish_mod("contract_tighten", 8, 2);
        let b = derive_verified_ranges(&m);
        assert_eq!(b.len(), 2);
        let xc = b.find("contract_tighten", x_p1.raw()).expect("x + 1 certified");
        let yc = b.find("contract_tighten", y_m2.raw()).expect("y - 2 certified");
        assert_eq!((xc.min, xc.max), (6, 20));
        assert_eq!((yc.min, yc.max), (0, I64_MAX_I128 - 2));
        assert!(b.find("contract_tighten", y_p1.raw()).is_none());
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(2));
    }

    #[test]
    fn cegar_octagon_discharges_relational_diff_and_nonzero_div() {
        let (mut ir, _) = TestIr::new();
        let (i, n) = (ir.param(0), ir.param(1));
        let (zero, hi, numer) = (ir.c64(0), ir.c64(1000), ir.c64(10_000));
        for c in [ir.icmp(i, zero, CmpPred::GeS), ir.icmp(n, hi, CmpPred::LeS), ir.icmp(i, n, CmpPred::LtS)] {
            ir.assume(c);
        }
        let rem = ir.bin(OpCode::ISub, n, i);
        let quot = ir.bin(OpCode::IDivS, numer, rem);
        ir.ret(quot);

        let m = ir.finish_mod("cegar_rel_div", 9, 2);
        let b = derive_verified_ranges(&m);
        assert_eq!(b.len(), 2);
        let rc = b.find("cegar_rel_div", rem.raw()).expect("n - i certified via CEGAR");
        let qc = b.find("cegar_rel_div", quot.raw()).expect("div certified via CEGAR");
        assert_eq!((rc.min, rc.max), (1, 1000));
        assert_eq!((qc.min, qc.max), (10, 10_000));
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(2));
    }

    #[test]
    fn cegar_octagon_discharges_le_nonneg_transitive_chain_and_sum_bounds() {
        let (mut ir, _) = TestIr::new();
        let (x, y) = (ir.param(0), ir.param(1));
        let (zero, five_h) = (ir.c64(0), ir.c64(500));
        for c in [ir.icmp(x, zero, CmpPred::GeS), ir.icmp(y, five_h, CmpPred::LeS), ir.icmp(x, y, CmpPred::LeS)] {
            ir.assume(c);
        }
        let diff = ir.bin(OpCode::ISub, y, x);
        ir.ret(diff);
        let m = ir.finish_mod("cegar_le", 10, 2);
        let b = derive_verified_ranges(&m);
        let dc = b.find("cegar_le", diff.raw()).expect("y - x certified");
        assert_eq!((dc.min, dc.max), (0, 500));
        assert_eq!(verify_range_bundle_soundness(&m, &b), Ok(1));

        let bounds = [(0, Some(0), Some(100)), (1, Some(0), Some(100)), (2, Some(0), Some(100))];
        let rels = [(0, 1, CmpPred::LeS), (1, 2, CmpPred::LtS)];
        assert_eq!(
            lift_cegar_octagon_refinement(2, 0, OpCode::ISub, &bounds, &rels, DEFAULT_OCTAGON_FUEL),
            Some((Some(1), Some(100)))
        );

        let mut zone = OctagonZone::new(&[0, 1]);
        zone.add_interval(0, Some(0), Some(100));
        zone.add_interval(1, Some(0), Some(100));
        zone.add_sum_le(0, 1, 40);
        zone.add_neg_sum_le(0, 1, -10);
        assert_eq!(zone.var_count(), 2);
        assert!(zone.close(DEFAULT_OCTAGON_FUEL));
        assert!(!zone.is_unsat());
        assert_eq!(zone.query_sum(0, 1), (Some(10), Some(40)));
        assert_eq!(zone.query_interval(0), (Some(0), Some(40)));

        let mut unsat = OctagonZone::new(&[0]);
        unsat.add_cmp(0, 0, CmpPred::LtS);
        assert!(unsat.close(DEFAULT_OCTAGON_FUEL));
        assert!(unsat.is_unsat());
    }

    #[test]
    fn cegar_octagon_respects_fuel_cap_and_remains_sound() {
        let mut zone = OctagonZone::new(&[0, 1, 2]);
        zone.add_interval(0, Some(0), Some(50));
        zone.add_interval(2, Some(0), Some(50));
        zone.add_cmp(0, 1, CmpPred::LtS);
        zone.add_cmp(1, 2, CmpPred::LtS);
        assert!(!zone.close(4));
        assert_eq!(zone.fuel_used(), 4);
        assert!(!zone.is_unsat());
    }

    #[test]
    fn unproved_assert_does_not_refine_ranges() {
        let (mut ir, _) = TestIr::new();
        let (x, zero, hundred, one) = (ir.param(0), ir.c64(0), ir.c64(100), ir.c64(1));
        let ge0 = ir.icmp(x, zero, CmpPred::GeS);
        let le100 = ir.icmp(x, hundred, CmpPred::LeS);
        // Unproved runtime asserts (node.b == 0) must NOT be treated as proven assumptions.
        ir.assert(ge0);
        ir.assert(le100);
        let x_p1 = ir.bin(OpCode::IAdd, x, one);
        ir.ret(x_p1);

        let m = ir.finish_mod("unproved_assert_mod", 11, 1);
        let b = derive_verified_ranges(&m);
        assert!(b.find("unproved_assert_mod", x_p1.raw()).is_none(), "unproved Assert must not certify x + 1");
    }
}
