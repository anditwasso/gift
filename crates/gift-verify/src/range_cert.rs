//! Wall 2 Proof-Driven `VerifiedRange` `i128` Interval Certificate Synthesizer & Checker.
//!
//! Performs deterministic, fail-closed `i128` closed-interval propagation over each
//! [`UpqFunctionArena`] in an [`UpqModule`], tracking constants, bounded arithmetic
//! (`IAdd`, `ISub`, `IMul`, `IDivS`, `INeg`), bitmasks/shifts (`BitAnd`, `BitOr`,
//! `BitXor`, `Shl`, `ShrU`, `ShrS`), `Select`, acyclic `Phi`, and branch-guard
//! (`Branch` / `ICmp` / `Assert` / `Assume`) refinements.
//!
//! For every checked-arithmetic node (`IAdd`, `ISub`, `IMul`, `IDivS`) whose proven
//! closed interval `[lo, hi]` lies within `[i64::MIN as i128, i64::MAX as i128]`
//! (and for `IDivS`, whose divisor interval strictly excludes `0` and cannot trigger
//! `i64::MIN / -1`), emits a [`VerifiedRange`] bound by a deterministic
//! `gift_ir::hash` content digest (`cert_hash`) and `GFC3-RNG-<hex>` identifier.
//!
//! Fail-closed: unknown parameters without closed guards, loop-widened values,
//! division by potentially-zero divisors, or potential `i64` overflows receive NO
//! erasure certificate.
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`; strictly Layer 2 (`gift-ir` only).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use gift_ir::hash::{HashDomain, ct_eq_digest, domain_hash_fields};
use gift_ir::module::{CmpPred, TY_I64, UpqModule};
use gift_ir::upq::{BlockId, NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// Signed 64-bit minimum lifted to `i128`.
pub const I64_MIN_I128: i128 = i64::MIN as i128;
/// Signed 64-bit maximum lifted to `i128`.
pub const I64_MAX_I128: i128 = i64::MAX as i128;

/// Sub-domain separator mixed into `HashDomain::Gfc3V1` for range certificates.
const RANGE_CERT_SUBDOMAIN: &[u8] = b"GFC3-RNG-V1\0";

/// Proof-driven `i128` closed-interval erasure certificate for a single arithmetic IR node.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VerifiedRange {
    /// Canonical function name in the owning [`UpqModule`].
    pub func_name: String,
    /// Dense [`NodeId`] index within the function's [`UpqFunctionArena`].
    pub node_id: u32,
    /// Proven inclusive lower bound in `i128` (`>= i64::MIN as i128`).
    pub min: i128,
    /// Proven inclusive upper bound in `i128` (`<= i64::MAX as i128`).
    pub max: i128,
    /// Deterministic `gift_ir::hash` commitment over module, function, node, and `[min, max]`.
    pub cert_hash: [u8; 32],
    /// Human-readable certificate identifier (`"GFC3-RNG-<32-hex>"`).
    pub proof_cert_id: String,
}

/// Deterministic bundle of [`VerifiedRange`] certificates derived for an [`UpqModule`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RangeCertBundle {
    /// Name of the certified [`UpqModule`].
    pub module_name: String,
    /// Ordered list of verified arithmetic range certificates.
    pub ranges: Vec<VerifiedRange>,
}

impl RangeCertBundle {
    /// Returns the number of certificates in the bundle.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    /// Returns `true` if the bundle contains no certificates.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Looks up a certificate by `(func_name, node_id)`.
    #[must_use]
    pub fn find(&self, func_name: &str, node_id: u32) -> Option<&VerifiedRange> {
        self.ranges
            .iter()
            .find(|r| r.func_name == func_name && r.node_id == node_id)
    }

    /// Returns all certificates belonging to `func_name`.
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
    /// Bundle referenced a function name not present in the [`UpqModule`].
    UnknownFunction { func_name: String },
    /// Bundle referenced a `node_id` outside `arena.nodes`.
    NodeOutOfBounds {
        func_name: String,
        node_id: u32,
        node_count: usize,
    },
    /// Claimed interval has `min > max`.
    InvertedInterval {
        func_name: String,
        node_id: u32,
        min: i128,
        max: i128,
    },
    /// Claimed interval falls outside `[i64::MIN, i64::MAX]`.
    ExceedsI64Range {
        func_name: String,
        node_id: u32,
        min: i128,
        max: i128,
    },
    /// Referenced node is not a certifiable arithmetic opcode (`IAdd`, `ISub`, `IMul`, `IDivS`).
    UnsupportedOpcode {
        func_name: String,
        node_id: u32,
        opcode: u8,
    },
    /// Recomputed `cert_hash` did not match the certificate's stored `cert_hash`.
    CertHashMismatch { func_name: String, node_id: u32 },
    /// `proof_cert_id` did not match `"GFC3-RNG-<hex>"` derived from `cert_hash`.
    ProofCertIdMismatch {
        func_name: String,
        node_id: u32,
        expected: String,
        actual: String,
    },
    /// Bundle contained more than one certificate for the same `(func_name, node_id)`.
    DuplicateCertificate { func_name: String, node_id: u32 },
    /// Signed division (`IDivS`) could divide by zero or trigger `i64::MIN / -1`.
    UnsafeDivision { func_name: String, node_id: u32 },
    /// Claimed `[claimed_min, claimed_max]` does not soundly contain the independently derived interval.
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
            Self::UnknownFunction { func_name } => {
                write!(
                    f,
                    "range certificate references unknown function `{func_name}`"
                )
            }
            Self::NodeOutOfBounds {
                func_name,
                node_id,
                node_count,
            } => write!(
                f,
                "range certificate node {node_id} out of bounds for `{func_name}` (len {node_count})"
            ),
            Self::InvertedInterval {
                func_name,
                node_id,
                min,
                max,
            } => write!(
                f,
                "range certificate for `{func_name}` node {node_id} has inverted interval [{min}, {max}]"
            ),
            Self::ExceedsI64Range {
                func_name,
                node_id,
                min,
                max,
            } => write!(
                f,
                "range certificate for `{func_name}` node {node_id} interval [{min}, {max}] exceeds i64 bounds"
            ),
            Self::UnsupportedOpcode {
                func_name,
                node_id,
                opcode,
            } => write!(
                f,
                "range certificate for `{func_name}` node {node_id} targets non-arithmetic opcode 0x{opcode:02x}"
            ),
            Self::CertHashMismatch { func_name, node_id } => write!(
                f,
                "range certificate hash mismatch (tamper detected) for `{func_name}` node {node_id}"
            ),
            Self::ProofCertIdMismatch {
                func_name,
                node_id,
                expected,
                actual,
            } => write!(
                f,
                "range certificate ID mismatch for `{func_name}` node {node_id}: expected `{expected}`, got `{actual}`"
            ),
            Self::DuplicateCertificate { func_name, node_id } => write!(
                f,
                "duplicate range certificate for `{func_name}` node {node_id}"
            ),
            Self::UnsafeDivision { func_name, node_id } => write!(
                f,
                "range certificate for `{func_name}` node {node_id} cannot rule out division by zero or i64::MIN / -1"
            ),
            Self::UnsoundInterval {
                func_name,
                node_id,
                claimed_min,
                claimed_max,
                derived_min,
                derived_max,
            } => write!(
                f,
                "unsound range certificate for `{func_name}` node {node_id}: claimed [{claimed_min}, {claimed_max}], derived ({derived_min:?}, {derived_max:?})"
            ),
        }
    }
}

impl std::error::Error for RangeCertError {}

/// Potentially half-bounded `i128` interval (`None` = unbounded on that side).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct IntervalBounds {
    lo: Option<i128>,
    hi: Option<i128>,
}

impl IntervalBounds {
    const UNBOUNDED: Self = Self { lo: None, hi: None };

    #[must_use]
    const fn closed(lo: i128, hi: i128) -> Self {
        Self {
            lo: Some(lo),
            hi: Some(hi),
        }
    }

    #[must_use]
    const fn singleton(val: i128) -> Self {
        Self::closed(val, val)
    }

    #[must_use]
    const fn as_closed(self) -> Option<(i128, i128)> {
        match (self.lo, self.hi) {
            (Some(lo), Some(hi)) if lo <= hi => Some((lo, hi)),
            _ => None,
        }
    }

    #[must_use]
    const fn is_empty(self) -> bool {
        match (self.lo, self.hi) {
            (Some(lo), Some(hi)) => lo > hi,
            _ => false,
        }
    }

    /// Interval hull (least upper bound in the abstract lattice).
    #[must_use]
    fn join(self, other: Self) -> Self {
        let lo = match (self.lo, other.lo) {
            (Some(a), Some(b)) => Some(a.min(b)),
            _ => None,
        };
        let hi = match (self.hi, other.hi) {
            (Some(a), Some(b)) => Some(a.max(b)),
            _ => None,
        };
        Self { lo, hi }
    }

    /// Interval intersection (meet / refinement from branch guards).
    #[must_use]
    fn meet(self, other: Self) -> Self {
        let lo = match (self.lo, other.lo) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        let hi = match (self.hi, other.hi) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        Self { lo, hi }
    }
}

/// Abstract environment mapping `node_id -> IntervalBounds` at a program point.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct IntervalEnv {
    bounds: BTreeMap<u32, IntervalBounds>,
    unreachable: bool,
}

impl IntervalEnv {
    #[must_use]
    fn get(&self, node_id: u32) -> IntervalBounds {
        self.bounds
            .get(&node_id)
            .copied()
            .unwrap_or(IntervalBounds::UNBOUNDED)
    }

    fn set(&mut self, node_id: u32, b: IntervalBounds) {
        if b == IntervalBounds::UNBOUNDED {
            self.bounds.remove(&node_id);
        } else {
            self.bounds.insert(node_id, b);
        }
    }

    fn refine(&mut self, node_id: u32, constraint: IntervalBounds) {
        let merged = self.get(node_id).meet(constraint);
        if merged.is_empty() {
            self.unreachable = true;
        }
        self.set(node_id, merged);
    }

    /// Sound point-wise join across multiple incoming predecessor environments.
    #[must_use]
    fn join_all(envs: &[Self]) -> Self {
        let reachable: Vec<&Self> = envs.iter().filter(|e| !e.unreachable).collect();
        let Some((&first, rest)) = reachable.split_first() else {
            return Self {
                bounds: BTreeMap::new(),
                unreachable: !envs.is_empty(),
            };
        };

        let mut out = first.clone();
        for other in rest {
            let keys: Vec<u32> = out.bounds.keys().copied().collect();
            for key in keys {
                let lhs = out.get(key);
                let rhs = other.get(key);
                out.set(key, lhs.join(rhs));
            }
        }
        out
    }
}

/// Independently derived arithmetic safety verdict for a single IR node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProvenArith {
    min: i128,
    max: i128,
}

/// Derives all sound `VerifiedRange` `i128` interval certificates for `module`.
///
/// Runs deterministic, fail-closed closed-interval propagation over every
/// [`UpqFunctionArena`] in `module`, issuing a [`VerifiedRange`] only for
/// `IAdd`, `ISub`, `IMul`, and `IDivS` nodes whose proven closed interval
/// fits within `[i64::MIN, i64::MAX]` (and for `IDivS`, excludes division by
/// zero and `i64::MIN / -1`).
#[must_use]
pub fn derive_verified_ranges(module: &UpqModule) -> RangeCertBundle {
    let mut ranges = Vec::new();

    for arena in &module.functions {
        let func_name = resolve_func_name(module, arena);
        let derived = analyze_function_ranges(arena);

        for (node_id, proven) in derived {
            let Some(node) = arena.node(NodeId(node_id)) else {
                continue;
            };
            let cert_hash = compute_range_cert_hash(
                &module.name,
                &func_name,
                arena.fn_def_id,
                node_id,
                *node,
                proven.min,
                proven.max,
            );
            let proof_cert_id = format_proof_cert_id(&cert_hash);
            ranges.push(VerifiedRange {
                func_name: func_name.clone(),
                node_id,
                min: proven.min,
                max: proven.max,
                cert_hash,
                proof_cert_id,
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
/// Re-validates every [`VerifiedRange`] in `bundle`:
/// - no duplicate `(func_name, node_id)` entries,
/// - `min <= max` and `[min, max] ⊆ [i64::MIN, i64::MAX]`,
/// - valid function and `node_id` targeting `IAdd`, `ISub`, `IMul`, or `IDivS`,
/// - constant-time match of recomputed `cert_hash` and `proof_cert_id`,
/// - independent closed-interval re-derivation confirming `[derived_min, derived_max] ⊆ [min, max]`
///   and division safety for `IDivS`.
///
/// Returns the verified certificate count on success.
pub fn verify_range_bundle_soundness(
    module: &UpqModule,
    bundle: &RangeCertBundle,
) -> Result<usize, RangeCertError> {
    let mut seen: BTreeSet<(&str, u32)> = BTreeSet::new();
    let mut derived_cache: BTreeMap<u64, BTreeMap<u32, ProvenArith>> = BTreeMap::new();

    for cert in &bundle.ranges {
        if !seen.insert((cert.func_name.as_str(), cert.node_id)) {
            return Err(RangeCertError::DuplicateCertificate {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
            });
        }

        if cert.min > cert.max {
            return Err(RangeCertError::InvertedInterval {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                min: cert.min,
                max: cert.max,
            });
        }

        if cert.min < I64_MIN_I128 || cert.max > I64_MAX_I128 {
            return Err(RangeCertError::ExceedsI64Range {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                min: cert.min,
                max: cert.max,
            });
        }

        let Some(arena) = find_arena_by_name(module, &cert.func_name) else {
            return Err(RangeCertError::UnknownFunction {
                func_name: cert.func_name.clone(),
            });
        };

        let Some(node) = arena.node(NodeId(cert.node_id)) else {
            return Err(RangeCertError::NodeOutOfBounds {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                node_count: arena.nodes.len(),
            });
        };

        let Some(op) = node.opcode() else {
            return Err(RangeCertError::UnsupportedOpcode {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                opcode: node.op,
            });
        };

        if !is_certifiable_arith(op) {
            return Err(RangeCertError::UnsupportedOpcode {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                opcode: node.op,
            });
        }

        let expected_hash = compute_range_cert_hash(
            &module.name,
            &cert.func_name,
            arena.fn_def_id,
            cert.node_id,
            *node,
            cert.min,
            cert.max,
        );
        if !ct_eq_digest(&cert.cert_hash, &expected_hash) {
            return Err(RangeCertError::CertHashMismatch {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
            });
        }

        let expected_id = format_proof_cert_id(&expected_hash);
        if cert.proof_cert_id != expected_id {
            return Err(RangeCertError::ProofCertIdMismatch {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                expected: expected_id,
                actual: cert.proof_cert_id.clone(),
            });
        }

        let fn_derived = derived_cache
            .entry(arena.fn_def_id)
            .or_insert_with(|| analyze_function_ranges(arena));

        let Some(proven) = fn_derived.get(&cert.node_id) else {
            if op == OpCode::IDivS {
                return Err(RangeCertError::UnsafeDivision {
                    func_name: cert.func_name.clone(),
                    node_id: cert.node_id,
                });
            }
            return Err(RangeCertError::UnsoundInterval {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                claimed_min: cert.min,
                claimed_max: cert.max,
                derived_min: None,
                derived_max: None,
            });
        };

        // Sound containment: every runtime value in [proven.min, proven.max]
        // must lie inside the certified [cert.min, cert.max].
        if cert.min > proven.min || proven.max > cert.max {
            return Err(RangeCertError::UnsoundInterval {
                func_name: cert.func_name.clone(),
                node_id: cert.node_id,
                claimed_min: cert.min,
                claimed_max: cert.max,
                derived_min: Some(proven.min),
                derived_max: Some(proven.max),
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
    let fn_def_bytes = fn_def_id.to_le_bytes();
    let node_id_bytes = node_id.to_le_bytes();
    let mut node_bytes = [0u8; 16];
    node_bytes[0] = node.op;
    node_bytes[1] = node.meta;
    node_bytes[2..4].copy_from_slice(&node.flags.to_le_bytes());
    node_bytes[4..8].copy_from_slice(&node.a.to_le_bytes());
    node_bytes[8..12].copy_from_slice(&node.b.to_le_bytes());
    node_bytes[12..16].copy_from_slice(&node.c.to_le_bytes());
    let min_bytes = min.to_le_bytes();
    let max_bytes = max.to_le_bytes();

    domain_hash_fields(
        HashDomain::Gfc3V1,
        &[
            RANGE_CERT_SUBDOMAIN,
            module_name.as_bytes(),
            func_name.as_bytes(),
            &fn_def_bytes,
            &node_id_bytes,
            &node_bytes,
            &min_bytes,
            &max_bytes,
        ],
    )
}

/// Formats `"GFC3-RNG-<32 lowercase hex chars>"` from the first 16 bytes of `cert_hash`.
#[must_use]
pub fn format_proof_cert_id(cert_hash: &[u8; 32]) -> String {
    let mut out = String::with_capacity(9 + 32);
    out.push_str("GFC3-RNG-");
    for byte in &cert_hash[..16] {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[must_use]
const fn is_certifiable_arith(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::IAdd | OpCode::ISub | OpCode::IMul | OpCode::IDivS
    )
}

#[must_use]
const fn fits_i64(lo: i128, hi: i128) -> bool {
    lo <= hi && lo >= I64_MIN_I128 && hi <= I64_MAX_I128
}

#[must_use]
fn resolve_func_name(module: &UpqModule, arena: &UpqFunctionArena) -> String {
    if let Some(sig) = module.find_sig_by_id(arena.fn_def_id) {
        sig.name.clone()
    } else {
        format!("fn_{}", arena.fn_def_id)
    }
}

#[must_use]
fn find_arena_by_name<'a>(module: &'a UpqModule, func_name: &str) -> Option<&'a UpqFunctionArena> {
    if let Some(arena) = module.find_fn_by_name(func_name) {
        return Some(arena);
    }
    module
        .functions
        .iter()
        .find(|arena| resolve_func_name(module, arena) == func_name)
}

/// Runs deterministic `i128` closed-interval propagation over a single [`UpqFunctionArena`]
/// and returns all provably safe arithmetic nodes (`IAdd`, `ISub`, `IMul`, `IDivS`).
#[must_use]
fn analyze_function_ranges(arena: &UpqFunctionArena) -> BTreeMap<u32, ProvenArith> {
    if arena.block_spans.is_empty() {
        return analyze_linear_arena(arena);
    }

    let block_count = arena.block_spans.len();
    let mut block_exit_envs: Vec<Option<IntervalEnv>> = vec![None; block_count];
    // Incoming edge environments keyed by target block index.
    let mut incoming_edge_envs: Vec<Vec<IntervalEnv>> = vec![Vec::new(); block_count];
    let mut proven: BTreeMap<u32, ProvenArith> = BTreeMap::new();

    for blk_idx in 0..block_count {
        let Some(span) = arena.block(BlockId(blk_idx as u32)) else {
            continue;
        };

        let has_back_edge = block_has_back_edge(arena, blk_idx, span.pred_start, span.pred_len);
        let is_loop_header = span.loop_depth() > 0 || has_back_edge;

        let mut env = if blk_idx == 0 {
            IntervalEnv::default()
        } else if !incoming_edge_envs[blk_idx].is_empty() {
            IntervalEnv::join_all(&incoming_edge_envs[blk_idx])
        } else {
            // Fallback to explicit predecessor exit envs if edges weren't populated via terminators.
            let mut pred_envs = Vec::new();
            if let Some(preds) = arena.ext_slice(span.pred_start, span.pred_len) {
                for &pred_raw in preds {
                    let p_idx = pred_raw as usize;
                    if p_idx < blk_idx
                        && let Some(p_env) = &block_exit_envs[p_idx]
                    {
                        pred_envs.push(p_env.clone());
                    }
                }
            }
            if pred_envs.is_empty() {
                // Unreachable block (not entry and no forward predecessors).
                IntervalEnv {
                    bounds: BTreeMap::new(),
                    unreachable: true,
                }
            } else {
                IntervalEnv::join_all(&pred_envs)
            }
        };

        if env.unreachable {
            block_exit_envs[blk_idx] = Some(env);
            continue;
        }

        let start = span.node_start as usize;
        let Some(end) = start.checked_add(span.node_len as usize) else {
            continue;
        };
        let clamped_end = end.min(arena.nodes.len());
        let Some(block_nodes) = arena.nodes.get(start..clamped_end) else {
            continue;
        };

        for (offset, &node) in block_nodes.iter().enumerate() {
            let node_id = (start + offset) as u32;
            eval_node(arena, node_id, node, is_loop_header, &mut env, &mut proven);
            if env.unreachable {
                break;
            }
        }

        // Propagate exit environment along outgoing CFG edges with branch-guard refinements.
        propagate_block_exit(
            arena,
            blk_idx,
            start,
            clamped_end,
            &env,
            &mut incoming_edge_envs,
        );
        block_exit_envs[blk_idx] = Some(env);
    }

    proven
}

/// Fallback linear-order analysis for arenas without `block_spans`.
#[must_use]
fn analyze_linear_arena(arena: &UpqFunctionArena) -> BTreeMap<u32, ProvenArith> {
    let mut env = IntervalEnv::default();
    let mut proven = BTreeMap::new();
    for (idx, &node) in arena.nodes.iter().enumerate() {
        eval_node(arena, idx as u32, node, false, &mut env, &mut proven);
        if env.unreachable {
            break;
        }
    }
    proven
}

#[must_use]
fn block_has_back_edge(
    arena: &UpqFunctionArena,
    blk_idx: usize,
    pred_start: u32,
    pred_len: u32,
) -> bool {
    let Some(preds) = arena.ext_slice(pred_start, pred_len) else {
        return false;
    };
    preds.iter().any(|&p| (p as usize) >= blk_idx)
}

fn propagate_block_exit(
    arena: &UpqFunctionArena,
    blk_idx: usize,
    start: usize,
    end: usize,
    exit_env: &IntervalEnv,
    incoming_edge_envs: &mut [Vec<IntervalEnv>],
) {
    if start >= end {
        return;
    }
    let term = arena.nodes[end - 1];
    let Some(op) = term.opcode() else {
        return;
    };

    match op {
        OpCode::Branch => {
            let cond_id = term.a;
            let then_blk = term.b as usize;
            let else_blk = term.c as usize;

            if then_blk > blk_idx && then_blk < incoming_edge_envs.len() {
                let mut then_env = exit_env.clone();
                refine_env_from_cond(arena, cond_id, true, &mut then_env);
                incoming_edge_envs[then_blk].push(then_env);
            }
            if else_blk > blk_idx && else_blk < incoming_edge_envs.len() {
                let mut else_env = exit_env.clone();
                refine_env_from_cond(arena, cond_id, false, &mut else_env);
                incoming_edge_envs[else_blk].push(else_env);
            }
        }
        OpCode::Jump => {
            let target = term.a as usize;
            if target > blk_idx && target < incoming_edge_envs.len() {
                incoming_edge_envs[target].push(exit_env.clone());
            }
        }
        _ => {
            if let Some(span) = arena.block(BlockId(blk_idx as u32))
                && let Some(succs) = arena.ext_slice(span.succ_start, span.succ_len)
            {
                for &succ_raw in succs {
                    let succ = succ_raw as usize;
                    if succ > blk_idx && succ < incoming_edge_envs.len() {
                        incoming_edge_envs[succ].push(exit_env.clone());
                    }
                }
            }
        }
    }
}

/// Evaluates a single SSA node in `env`, recording a [`ProvenArith`] entry when provably safe.
fn eval_node(
    arena: &UpqFunctionArena,
    node_id: u32,
    node: UpqNode,
    is_loop_header: bool,
    env: &mut IntervalEnv,
    proven: &mut BTreeMap<u32, ProvenArith>,
) {
    let Some(op) = node.opcode() else {
        env.set(node_id, IntervalBounds::UNBOUNDED);
        return;
    };

    match op {
        OpCode::ConstInt => {
            let val = match node.meta_decoded().operand_enc() {
                OperandEnc::Imm64 => node.imm64().map(|v| i128::from(v as i64)),
                OperandEnc::Inline3 => Some(i128::from(node.a as i32)),
                _ => None,
            };
            if let Some(v) = val {
                env.set(node_id, IntervalBounds::singleton(v));
            } else {
                env.set(node_id, IntervalBounds::UNBOUNDED);
            }
        }
        OpCode::ZeroInit => {
            env.set(node_id, IntervalBounds::singleton(0));
        }
        OpCode::ConstBool => {
            let val = match node.meta_decoded().operand_enc() {
                OperandEnc::Inline3 => Some(i128::from(u8::from(node.a != 0))),
                OperandEnc::Imm64 => node.imm64().map(|v| i128::from(u8::from(v != 0))),
                _ => None,
            };
            if let Some(v) = val {
                env.set(node_id, IntervalBounds::singleton(v));
            } else {
                env.set(node_id, IntervalBounds::UNBOUNDED);
            }
        }
        OpCode::Param | OpCode::Call | OpCode::Load => {
            let bounds = if arena.types.get(node_id as usize).copied() == Some(TY_I64) {
                IntervalBounds::closed(I64_MIN_I128, I64_MAX_I128)
            } else {
                IntervalBounds::UNBOUNDED
            };
            env.set(node_id, bounds);
        }
        OpCode::Assert | OpCode::Assume => {
            if node.meta_decoded().operand_enc() == OperandEnc::Inline3 {
                refine_env_from_cond(arena, node.a, true, env);
            }
            env.set(node_id, IntervalBounds::UNBOUNDED);
        }
        OpCode::IAdd => {
            let result = eval_checked_iadd(env, node);
            record_arith(node_id, result, env, proven);
        }
        OpCode::ISub => {
            let result = eval_checked_isub(env, node);
            record_arith(node_id, result, env, proven);
        }
        OpCode::IMul => {
            let result = eval_checked_imul(env, node);
            record_arith(node_id, result, env, proven);
        }
        OpCode::IDivS => {
            let result = eval_checked_idivs(env, node);
            record_arith(node_id, result, env, proven);
        }
        OpCode::INeg => {
            let bounds = if node.meta_decoded().operand_enc() == OperandEnc::Inline3 {
                env.get(node.a)
                    .as_closed()
                    .and_then(|(lo, hi)| {
                        Some(IntervalBounds::closed(hi.checked_neg()?, lo.checked_neg()?))
                    })
                    .unwrap_or(IntervalBounds::UNBOUNDED)
            } else {
                IntervalBounds::UNBOUNDED
            };
            env.set(node_id, bounds);
        }
        OpCode::BitAnd => {
            let bounds = eval_bitand(env, node);
            env.set(node_id, bounds);
        }
        OpCode::BitOr => {
            let bounds = eval_bitor(env, node);
            env.set(node_id, bounds);
        }
        OpCode::BitXor => {
            let bounds = eval_bitxor(env, node);
            env.set(node_id, bounds);
        }
        OpCode::ShrU => {
            let bounds = eval_shru(env, node);
            env.set(node_id, bounds);
        }
        OpCode::ShrS => {
            let bounds = eval_shrs(env, node);
            env.set(node_id, bounds);
        }
        OpCode::Shl => {
            let bounds = eval_shl(env, node);
            env.set(node_id, bounds);
        }
        OpCode::Select => {
            let bounds = if node.meta_decoded().operand_enc() == OperandEnc::Inline3 {
                env.get(node.b).join(env.get(node.c))
            } else {
                IntervalBounds::UNBOUNDED
            };
            env.set(node_id, bounds);
        }
        OpCode::Phi => {
            // Fail-closed: loop-header or back-edge phis widen to UNBOUNDED.
            let bounds = if is_loop_header
                || node.meta_decoded().operand_enc() != OperandEnc::Inline3
            {
                IntervalBounds::UNBOUNDED
            } else if node.a < node_id && node.b < node_id {
                env.get(node.a).join(env.get(node.b))
            } else {
                IntervalBounds::UNBOUNDED
            };
            env.set(node_id, bounds);
        }
        // Fail-closed: parameters, calls, loads, casts, and all other ops are unbounded.
        _ => {
            env.set(node_id, IntervalBounds::UNBOUNDED);
        }
    }
}

fn record_arith(
    node_id: u32,
    result: Option<(i128, i128)>,
    env: &mut IntervalEnv,
    proven: &mut BTreeMap<u32, ProvenArith>,
) {
    if let Some((lo, hi)) = result {
        if fits_i64(lo, hi) {
            env.set(node_id, IntervalBounds::closed(lo, hi));
            proven.insert(node_id, ProvenArith { min: lo, max: hi });
        } else {
            // Potential overflow: fail-closed, emit no certificate and widen downstream.
            env.set(node_id, IntervalBounds::UNBOUNDED);
        }
    } else {
        env.set(node_id, IntervalBounds::UNBOUNDED);
    }
}

#[must_use]
fn eval_checked_iadd(env: &IntervalEnv, node: UpqNode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return None;
    }
    let (a_lo, a_hi) = env.get(node.a).as_closed()?;
    let (b_lo, b_hi) = env.get(node.b).as_closed()?;
    let lo = a_lo.checked_add(b_lo)?;
    let hi = a_hi.checked_add(b_hi)?;
    Some((lo, hi))
}

#[must_use]
fn eval_checked_isub(env: &IntervalEnv, node: UpqNode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return None;
    }
    let (a_lo, a_hi) = env.get(node.a).as_closed()?;
    let (b_lo, b_hi) = env.get(node.b).as_closed()?;
    let lo = a_lo.checked_sub(b_hi)?;
    let hi = a_hi.checked_sub(b_lo)?;
    Some((lo, hi))
}

#[must_use]
fn eval_checked_imul(env: &IntervalEnv, node: UpqNode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return None;
    }
    let (a_lo, a_hi) = env.get(node.a).as_closed()?;
    let (b_lo, b_hi) = env.get(node.b).as_closed()?;
    let p1 = a_lo.checked_mul(b_lo)?;
    let p2 = a_lo.checked_mul(b_hi)?;
    let p3 = a_hi.checked_mul(b_lo)?;
    let p4 = a_hi.checked_mul(b_hi)?;
    let lo = p1.min(p2).min(p3).min(p4);
    let hi = p1.max(p2).max(p3).max(p4);
    Some((lo, hi))
}

#[must_use]
fn eval_checked_idivs(env: &IntervalEnv, node: UpqNode) -> Option<(i128, i128)> {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return None;
    }
    let (a_lo, a_hi) = env.get(node.a).as_closed()?;
    let (b_lo, b_hi) = env.get(node.b).as_closed()?;

    // Divisor interval must strictly exclude 0.
    if (b_lo..=b_hi).contains(&0) {
        return None;
    }
    // Explicitly guard against signed overflow `i64::MIN / -1`.
    if a_lo <= I64_MIN_I128 && (b_lo..=b_hi).contains(&-1) {
        return None;
    }

    let q1 = a_lo.checked_div(b_lo)?;
    let q2 = a_lo.checked_div(b_hi)?;
    let q3 = a_hi.checked_div(b_lo)?;
    let q4 = a_hi.checked_div(b_hi)?;
    let lo = q1.min(q2).min(q3).min(q4);
    let hi = q1.max(q2).max(q3).max(q4);
    Some((lo, hi))
}

#[must_use]
fn eval_bitand(env: &IntervalEnv, node: UpqNode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    let a = env.get(node.a).as_closed();
    let b = env.get(node.b).as_closed();

    match (a, b) {
        (Some((a_lo, a_hi)), Some((b_lo, b_hi))) => {
            if a_lo == a_hi && b_lo == b_hi && fits_i64(a_lo, a_hi) && fits_i64(b_lo, b_hi) {
                let exact = i128::from((a_lo as i64) & (b_lo as i64));
                return IntervalBounds::singleton(exact);
            }
            if a_lo >= 0 && b_lo >= 0 && a_hi <= I64_MAX_I128 && b_hi <= I64_MAX_I128 {
                return IntervalBounds::closed(0, a_hi.min(b_hi));
            }
            if a_lo >= 0 && a_hi <= I64_MAX_I128 {
                return IntervalBounds::closed(0, a_hi);
            }
            if b_lo >= 0 && b_hi <= I64_MAX_I128 {
                return IntervalBounds::closed(0, b_hi);
            }
            IntervalBounds::UNBOUNDED
        }
        // Sound bitmask rule: masking any 64-bit value with a non-negative `i64` mask
        // clears the sign bit and bounds the result to `[0, mask_hi]`.
        (Some((a_lo, a_hi)), None) if a_lo >= 0 && a_hi <= I64_MAX_I128 => {
            IntervalBounds::closed(0, a_hi)
        }
        (None, Some((b_lo, b_hi))) if b_lo >= 0 && b_hi <= I64_MAX_I128 => {
            IntervalBounds::closed(0, b_hi)
        }
        _ => IntervalBounds::UNBOUNDED,
    }
}

#[must_use]
fn eval_bitor(env: &IntervalEnv, node: UpqNode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    let (Some((a_lo, a_hi)), Some((b_lo, b_hi))) =
        (env.get(node.a).as_closed(), env.get(node.b).as_closed())
    else {
        return IntervalBounds::UNBOUNDED;
    };

    if a_lo == a_hi && b_lo == b_hi && fits_i64(a_lo, a_hi) && fits_i64(b_lo, b_hi) {
        return IntervalBounds::singleton(i128::from((a_lo as i64) | (b_lo as i64)));
    }
    if a_lo >= 0 && b_lo >= 0 && a_hi <= I64_MAX_I128 && b_hi <= I64_MAX_I128 {
        let union_bits = (a_hi as u64) | (b_hi as u64);
        let max_val = fill_lower_bits(union_bits);
        return IntervalBounds::closed(a_lo.max(b_lo), i128::from(max_val));
    }
    IntervalBounds::UNBOUNDED
}

#[must_use]
fn eval_bitxor(env: &IntervalEnv, node: UpqNode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    let (Some((a_lo, a_hi)), Some((b_lo, b_hi))) =
        (env.get(node.a).as_closed(), env.get(node.b).as_closed())
    else {
        return IntervalBounds::UNBOUNDED;
    };

    if a_lo == a_hi && b_lo == b_hi && fits_i64(a_lo, a_hi) && fits_i64(b_lo, b_hi) {
        return IntervalBounds::singleton(i128::from((a_lo as i64) ^ (b_lo as i64)));
    }
    if a_lo >= 0 && b_lo >= 0 && a_hi <= I64_MAX_I128 && b_hi <= I64_MAX_I128 {
        let union_bits = (a_hi as u64) | (b_hi as u64);
        let max_val = fill_lower_bits(union_bits);
        return IntervalBounds::closed(0, i128::from(max_val));
    }
    IntervalBounds::UNBOUNDED
}

#[must_use]
fn eval_shru(env: &IntervalEnv, node: UpqNode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    let Some((s_lo, s_hi)) = env.get(node.b).as_closed() else {
        return IntervalBounds::UNBOUNDED;
    };
    if s_lo != s_hi || !(0..=63).contains(&s_lo) {
        return IntervalBounds::UNBOUNDED;
    }
    let shift = s_lo as u32;
    if let Some((a_lo, a_hi)) = env.get(node.a).as_closed()
        && a_lo >= 0
        && a_hi <= I64_MAX_I128
    {
        return IntervalBounds::closed(a_lo >> shift, a_hi >> shift);
    }
    if shift >= 1 {
        return IntervalBounds::closed(0, i128::from(u64::MAX >> shift));
    }
    IntervalBounds::UNBOUNDED
}

#[must_use]
fn eval_shrs(env: &IntervalEnv, node: UpqNode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    let Some((a_lo, a_hi)) = env.get(node.a).as_closed() else {
        return IntervalBounds::UNBOUNDED;
    };
    let Some((s_lo, s_hi)) = env.get(node.b).as_closed() else {
        return IntervalBounds::UNBOUNDED;
    };
    if s_lo != s_hi || !(0..=63).contains(&s_lo) || !fits_i64(a_lo, a_hi) {
        return IntervalBounds::UNBOUNDED;
    }
    let shift = s_lo as u32;
    IntervalBounds::closed(a_lo >> shift, a_hi >> shift)
}

#[must_use]
fn eval_shl(env: &IntervalEnv, node: UpqNode) -> IntervalBounds {
    if node.meta_decoded().operand_enc() != OperandEnc::Inline3 {
        return IntervalBounds::UNBOUNDED;
    }
    let Some((a_lo, a_hi)) = env.get(node.a).as_closed() else {
        return IntervalBounds::UNBOUNDED;
    };
    let Some((s_lo, s_hi)) = env.get(node.b).as_closed() else {
        return IntervalBounds::UNBOUNDED;
    };
    if s_lo != s_hi || !(0..=62).contains(&s_lo) {
        return IntervalBounds::UNBOUNDED;
    }
    let factor = 1_i128 << (s_lo as u32);
    let (Some(lo), Some(hi)) = (a_lo.checked_mul(factor), a_hi.checked_mul(factor)) else {
        return IntervalBounds::UNBOUNDED;
    };
    if fits_i64(lo, hi) {
        IntervalBounds::closed(lo, hi)
    } else {
        IntervalBounds::UNBOUNDED
    }
}

/// Returns the smallest `2^k - 1 >= v` for non-negative `u64` bit patterns.
#[must_use]
const fn fill_lower_bits(v: u64) -> u64 {
    if v == 0 {
        0
    } else {
        u64::MAX >> v.leading_zeros()
    }
}

#[must_use]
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

/// Refines `env` along a branch edge or contract (`Assert` / `Assume`) where `cond_id` evaluates to `truth`.
fn refine_env_from_cond(
    arena: &UpqFunctionArena,
    cond_id: u32,
    truth: bool,
    env: &mut IntervalEnv,
) {
    refine_env_from_cond_inner(arena, cond_id, truth, env, 0);
}

fn refine_env_from_cond_inner(
    arena: &UpqFunctionArena,
    cond_id: u32,
    truth: bool,
    env: &mut IntervalEnv,
    depth: u8,
) {
    if depth >= 8 {
        return;
    }
    let Some(cond_node) = arena.node(NodeId(cond_id)) else {
        return;
    };
    if let Some(const_truth) = const_bool_value(arena, cond_id) {
        if const_truth != truth {
            env.unreachable = true;
        }
        return;
    }
    if cond_node.opcode() != Some(OpCode::ICmp)
        || cond_node.meta_decoded().operand_enc() != OperandEnc::Inline3
    {
        return;
    }
    let Some(raw_pred) = CmpPred::from_u32(cond_node.c) else {
        return;
    };
    let pred = if truth {
        raw_pred
    } else {
        negate_cmp_pred(raw_pred)
    };

    let lhs_id = cond_node.a;
    let rhs_id = cond_node.b;

    // Unwrap boolean negation / identity (e.g. `never` lowered as `ICmp(Eq, inner, ConstBool(false))`).
    if matches!(pred, CmpPred::Eq | CmpPred::Ne) {
        let eq_polarity = pred == CmpPred::Eq;
        if let Some(rhs_bool) = const_bool_value(arena, rhs_id) {
            refine_env_from_cond_inner(arena, lhs_id, eq_polarity == rhs_bool, env, depth + 1);
            return;
        }
        if let Some(lhs_bool) = const_bool_value(arena, lhs_id) {
            refine_env_from_cond_inner(arena, rhs_id, eq_polarity == lhs_bool, env, depth + 1);
            return;
        }
    }
    let lhs = env.get(lhs_id);
    let rhs = env.get(rhs_id);

    match pred {
        CmpPred::Eq => {
            env.refine(lhs_id, rhs);
            env.refine(rhs_id, lhs);
        }
        CmpPred::Ne => {
            if let Some((r_lo, r_hi)) = rhs.as_closed()
                && r_lo == r_hi
            {
                if lhs.lo == Some(r_lo)
                    && let Some(next_lo) = r_lo.checked_add(1)
                {
                    env.refine(
                        lhs_id,
                        IntervalBounds {
                            lo: Some(next_lo),
                            hi: None,
                        },
                    );
                }
                if lhs.hi == Some(r_hi)
                    && let Some(next_hi) = r_hi.checked_sub(1)
                {
                    env.refine(
                        lhs_id,
                        IntervalBounds {
                            lo: None,
                            hi: Some(next_hi),
                        },
                    );
                }
            }
            if let Some((l_lo, l_hi)) = lhs.as_closed()
                && l_lo == l_hi
            {
                if rhs.lo == Some(l_lo)
                    && let Some(next_lo) = l_lo.checked_add(1)
                {
                    env.refine(
                        rhs_id,
                        IntervalBounds {
                            lo: Some(next_lo),
                            hi: None,
                        },
                    );
                }
                if rhs.hi == Some(l_hi)
                    && let Some(next_hi) = l_hi.checked_sub(1)
                {
                    env.refine(
                        rhs_id,
                        IntervalBounds {
                            lo: None,
                            hi: Some(next_hi),
                        },
                    );
                }
            }
        }
        CmpPred::LtS => {
            if let Some(r_hi) = rhs.hi
                && let Some(bound) = r_hi.checked_sub(1)
            {
                env.refine(
                    lhs_id,
                    IntervalBounds {
                        lo: None,
                        hi: Some(bound),
                    },
                );
            }
            if let Some(l_lo) = lhs.lo
                && let Some(bound) = l_lo.checked_add(1)
            {
                env.refine(
                    rhs_id,
                    IntervalBounds {
                        lo: Some(bound),
                        hi: None,
                    },
                );
            }
        }
        CmpPred::LeS => {
            if let Some(r_hi) = rhs.hi {
                env.refine(
                    lhs_id,
                    IntervalBounds {
                        lo: None,
                        hi: Some(r_hi),
                    },
                );
            }
            if let Some(l_lo) = lhs.lo {
                env.refine(
                    rhs_id,
                    IntervalBounds {
                        lo: Some(l_lo),
                        hi: None,
                    },
                );
            }
        }
        CmpPred::GtS => {
            if let Some(r_lo) = rhs.lo
                && let Some(bound) = r_lo.checked_add(1)
            {
                env.refine(
                    lhs_id,
                    IntervalBounds {
                        lo: Some(bound),
                        hi: None,
                    },
                );
            }
            if let Some(l_hi) = lhs.hi
                && let Some(bound) = l_hi.checked_sub(1)
            {
                env.refine(
                    rhs_id,
                    IntervalBounds {
                        lo: None,
                        hi: Some(bound),
                    },
                );
            }
        }
        CmpPred::GeS => {
            if let Some(r_lo) = rhs.lo {
                env.refine(
                    lhs_id,
                    IntervalBounds {
                        lo: Some(r_lo),
                        hi: None,
                    },
                );
            }
            if let Some(l_hi) = lhs.hi {
                env.refine(
                    rhs_id,
                    IntervalBounds {
                        lo: None,
                        hi: Some(l_hi),
                    },
                );
            }
        }
        // Unsigned comparisons do not soundly narrow signed i64 ranges without sign knowledge.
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

    fn pure_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn term_meta() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Zero,
            OperandEnc::Inline3,
        )
    }

    fn const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
    }

    fn param_node(idx: u32) -> UpqNode {
        UpqNode::new(
            OpCode::Param,
            pure_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            idx,
            0,
            0,
        )
    }

    fn binop_node(op: OpCode, lhs: NodeId, rhs: NodeId) -> UpqNode {
        UpqNode::new(
            op,
            pure_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            0,
        )
    }

    fn icmp_node(lhs: NodeId, rhs: NodeId, pred: CmpPred) -> UpqNode {
        UpqNode::new(
            OpCode::ICmp,
            pure_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            lhs.raw(),
            rhs.raw(),
            pred.as_u32(),
        )
    }

    fn branch_node(cond: NodeId, then_blk: BlockId, else_blk: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Branch,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            then_blk.raw(),
            else_blk.raw(),
        )
    }

    fn jump_node(target: BlockId) -> UpqNode {
        UpqNode::new(
            OpCode::Jump,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            target.raw(),
            0,
            0,
        )
    }

    fn const_bool(val: bool) -> UpqNode {
        UpqNode::new(
            OpCode::ConstBool,
            pure_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            u32::from(val),
            0,
            0,
        )
    }

    fn assert_node(cond: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Assert,
            NodeMeta::pack(
                ZoneTag::ZoneA,
                UnwindTier::BoundedAbort,
                MultGrade::Zero,
                OperandEnc::Inline3,
            ),
            NodeFlags::EMPTY.with(NodeFlags::IS_CFG_PINNED),
            cond.raw(),
            0,
            0,
        )
    }

    fn ret_node(val: NodeId) -> UpqNode {
        UpqNode::new(
            OpCode::Return,
            term_meta(),
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            val.raw(),
            0,
            0,
        )
    }

    fn wrap_single_fn(name: &str, param_count: u32, arena: UpqFunctionArena) -> UpqModule {
        let mut module = UpqModule::new("range_cert_test_mod");
        module.intern_default_types();
        module.fn_sigs.push(IrFnSig {
            fn_def_id: arena.fn_def_id,
            name: String::from(name),
            param_count,
            param_types: vec![TY_I64; param_count as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.functions.push(arena);
        module
    }

    #[test]
    fn provable_constant_and_bitmask_arithmetic_erasure() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);

        let p0 = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let mask = builder.emit(const_i64(0xFF), TY_I64, DebugSpan::DUMMY);
        let masked = builder.emit(binop_node(OpCode::BitAnd, p0, mask), TY_I64, DebugSpan::DUMMY);
        let ten = builder.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let sum = builder.emit(binop_node(OpCode::IAdd, masked, ten), TY_I64, DebugSpan::DUMMY);
        let prod = builder.emit(binop_node(OpCode::IMul, sum, ten), TY_I64, DebugSpan::DUMMY);
        let diff = builder.emit(binop_node(OpCode::ISub, prod, mask), TY_I64, DebugSpan::DUMMY);
        let quot = builder.emit(binop_node(OpCode::IDivS, diff, ten), TY_I64, DebugSpan::DUMMY);
        builder.emit(ret_node(quot), TY_UNIT, DebugSpan::DUMMY);

        let module = wrap_single_fn("masked_math", 1, builder.finish(1, 1));
        let bundle = derive_verified_ranges(&module);

        assert_eq!(bundle.len(), 4);
        let sum_cert = bundle.find("masked_math", sum.raw()).expect("sum certified");
        assert_eq!((sum_cert.min, sum_cert.max), (10, 265));
        assert!(sum_cert.proof_cert_id.starts_with("GFC3-RNG-"));

        let prod_cert = bundle
            .find("masked_math", prod.raw())
            .expect("prod certified");
        assert_eq!((prod_cert.min, prod_cert.max), (100, 2650));

        let diff_cert = bundle
            .find("masked_math", diff.raw())
            .expect("diff certified");
        assert_eq!((diff_cert.min, diff_cert.max), (-155, 2395));

        let quot_cert = bundle
            .find("masked_math", quot.raw())
            .expect("quot certified");
        assert_eq!((quot_cert.min, quot_cert.max), (-15, 239));

        let verified = verify_range_bundle_soundness(&module, &bundle).expect("bundle sound");
        assert_eq!(verified, 4);
    }

    #[test]
    fn branch_guard_refinement_certifies_bounded_param_and_nonzero_div() {
        let mut builder = CfgBuilder::new();
        let b0 = builder.new_block();
        let b1 = builder.new_block();
        let b2 = builder.new_block();
        let b_exit = builder.new_block();

        // b0: check x >= 0
        builder.switch_to_block(b0);
        let x = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let zero = builder.emit(const_i64(0), TY_I64, DebugSpan::DUMMY);
        let ge0 = builder.emit(icmp_node(x, zero, CmpPred::GeS), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(branch_node(ge0, b1, b_exit), TY_UNIT, DebugSpan::DUMMY);

        // b1: check x <= 1000
        builder.switch_to_block(b1);
        let hi_lim = builder.emit(const_i64(1000), TY_I64, DebugSpan::DUMMY);
        let le_hi = builder.emit(icmp_node(x, hi_lim, CmpPred::LeS), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(branch_node(le_hi, b2, b_exit), TY_UNIT, DebugSpan::DUMMY);

        // b2: x in [0, 1000] => x + 1 in [1, 1001] (non-zero!), 10_000 / (x + 1) in [9, 10_000]
        builder.switch_to_block(b2);
        let one = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let denom = builder.emit(binop_node(OpCode::IAdd, x, one), TY_I64, DebugSpan::DUMMY);
        let numer = builder.emit(const_i64(10_000), TY_I64, DebugSpan::DUMMY);
        let quot = builder.emit(
            binop_node(OpCode::IDivS, numer, denom),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(ret_node(quot), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(b_exit);
        builder.emit(ret_node(zero), TY_UNIT, DebugSpan::DUMMY);

        builder.add_edge(b0, b1);
        builder.add_edge(b0, b_exit);
        builder.add_edge(b1, b2);
        builder.add_edge(b1, b_exit);

        let module = wrap_single_fn("guarded_div", 1, builder.finish(2, 1));
        let bundle = derive_verified_ranges(&module);

        assert_eq!(bundle.len(), 2);
        let denom_cert = bundle
            .find("guarded_div", denom.raw())
            .expect("denom certified");
        assert_eq!((denom_cert.min, denom_cert.max), (1, 1001));

        let quot_cert = bundle
            .find("guarded_div", quot.raw())
            .expect("quot certified");
        assert_eq!((quot_cert.min, quot_cert.max), (9, 10_000));

        assert_eq!(verify_range_bundle_soundness(&module, &bundle), Ok(2));
    }

    #[test]
    fn fail_closed_on_overflow_and_unbounded_param() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);

        let max_v = builder.emit(const_i64(i64::MAX), TY_I64, DebugSpan::DUMMY);
        let one = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let overflow_add = builder.emit(
            binop_node(OpCode::IAdd, max_v, one),
            TY_I64,
            DebugSpan::DUMMY,
        );

        let p0 = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let unknown_add = builder.emit(binop_node(OpCode::IAdd, p0, one), TY_I64, DebugSpan::DUMMY);
        let final_sum = builder.emit(
            binop_node(OpCode::IAdd, overflow_add, unknown_add),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(ret_node(final_sum), TY_UNIT, DebugSpan::DUMMY);

        let module = wrap_single_fn("overflow_and_unknown", 1, builder.finish(3, 1));
        let bundle = derive_verified_ranges(&module);

        // Fail-closed: zero certificates emitted for overflow or unknown param arithmetic.
        assert!(bundle.is_empty());
        assert_eq!(verify_range_bundle_soundness(&module, &bundle), Ok(0));

        // Forging a certificate for overflow_add must be rejected by the independent checker.
        let forged_node = module.functions[0].nodes[overflow_add.index()];
        let forged_hash = compute_range_cert_hash(
            &module.name,
            "overflow_and_unknown",
            3,
            overflow_add.raw(),
            forged_node,
            0,
            10,
        );
        let forged_bundle = RangeCertBundle {
            module_name: module.name.clone(),
            ranges: vec![VerifiedRange {
                func_name: String::from("overflow_and_unknown"),
                node_id: overflow_add.raw(),
                min: 0,
                max: 10,
                cert_hash: forged_hash,
                proof_cert_id: format_proof_cert_id(&forged_hash),
            }],
        };
        assert!(matches!(
            verify_range_bundle_soundness(&module, &forged_bundle),
            Err(RangeCertError::UnsoundInterval { .. })
        ));
    }

    #[test]
    fn fail_closed_on_division_by_zero_and_i64_min_div_neg_one() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);

        let numer = builder.emit(const_i64(100), TY_I64, DebugSpan::DUMMY);
        let p0 = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let mask = builder.emit(const_i64(0x0F), TY_I64, DebugSpan::DUMMY);
        // masked is in [0, 15], which includes 0 -> unsafe divisor!
        let maybe_zero =
            builder.emit(binop_node(OpCode::BitAnd, p0, mask), TY_I64, DebugSpan::DUMMY);
        let div_zero = builder.emit(
            binop_node(OpCode::IDivS, numer, maybe_zero),
            TY_I64,
            DebugSpan::DUMMY,
        );

        // i64::MIN / -1 -> signed division overflow!
        let min_v = builder.emit(const_i64(i64::MIN), TY_I64, DebugSpan::DUMMY);
        let neg_one = builder.emit(const_i64(-1), TY_I64, DebugSpan::DUMMY);
        let div_overflow = builder.emit(
            binop_node(OpCode::IDivS, min_v, neg_one),
            TY_I64,
            DebugSpan::DUMMY,
        );
        builder.emit(ret_node(div_overflow), TY_UNIT, DebugSpan::DUMMY);

        let module = wrap_single_fn("unsafe_divs", 1, builder.finish(4, 1));
        let bundle = derive_verified_ranges(&module);
        assert!(bundle.is_empty());

        // Forging a certificate for div_zero must fail with UnsafeDivision.
        let node = module.functions[0].nodes[div_zero.index()];
        let hash = compute_range_cert_hash(
            &module.name,
            "unsafe_divs",
            4,
            div_zero.raw(),
            node,
            0,
            100,
        );
        let forged = RangeCertBundle {
            module_name: module.name.clone(),
            ranges: vec![VerifiedRange {
                func_name: String::from("unsafe_divs"),
                node_id: div_zero.raw(),
                min: 0,
                max: 100,
                cert_hash: hash,
                proof_cert_id: format_proof_cert_id(&hash),
            }],
        };
        assert_eq!(
            verify_range_bundle_soundness(&module, &forged),
            Err(RangeCertError::UnsafeDivision {
                func_name: String::from("unsafe_divs"),
                node_id: div_zero.raw(),
            })
        );
    }

    #[test]
    fn fail_closed_on_loop_widened_phi() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        let loop_hdr = builder.new_block();

        builder.switch_to_block(entry);
        let zero = builder.emit(const_i64(0), TY_I64, DebugSpan::DUMMY);
        let one = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        builder.emit(jump_node(loop_hdr), TY_UNIT, DebugSpan::DUMMY);

        builder.switch_to_block(loop_hdr);
        let phi = builder.emit(
            binop_node(OpCode::Phi, zero, zero),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let next = builder.emit(binop_node(OpCode::IAdd, phi, one), TY_I64, DebugSpan::DUMMY);
        builder.emit(ret_node(next), TY_UNIT, DebugSpan::DUMMY);

        builder.add_edge(entry, loop_hdr);
        builder.add_edge(loop_hdr, loop_hdr);
        builder.set_loop_depth_and_flags(loop_hdr, 1);

        let module = wrap_single_fn("loop_widen", 0, builder.finish(6, 1));
        let bundle = derive_verified_ranges(&module);
        assert!(bundle.is_empty());
        assert_eq!(verify_range_bundle_soundness(&module, &bundle), Ok(0));
    }

    #[test]
    fn tamper_detection_rejects_modified_cert_hash_and_bounds() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);

        let a = builder.emit(const_i64(20), TY_I64, DebugSpan::DUMMY);
        let b = builder.emit(const_i64(22), TY_I64, DebugSpan::DUMMY);
        let sum = builder.emit(binop_node(OpCode::IAdd, a, b), TY_I64, DebugSpan::DUMMY);
        builder.emit(ret_node(sum), TY_UNIT, DebugSpan::DUMMY);

        let module = wrap_single_fn("const_add", 0, builder.finish(5, 1));
        let bundle = derive_verified_ranges(&module);
        assert_eq!(bundle.len(), 1);
        assert_eq!(verify_range_bundle_soundness(&module, &bundle), Ok(1));

        // 1. Flip a single bit in cert_hash -> CertHashMismatch.
        let mut tampered_hash = bundle.clone();
        tampered_hash.ranges[0].cert_hash[0] ^= 0x01;
        assert_eq!(
            verify_range_bundle_soundness(&module, &tampered_hash),
            Err(RangeCertError::CertHashMismatch {
                func_name: String::from("const_add"),
                node_id: sum.raw(),
            })
        );

        // 2. Alter proof_cert_id while keeping cert_hash intact -> ProofCertIdMismatch.
        let mut tampered_id = bundle.clone();
        tampered_id.ranges[0].proof_cert_id =
            String::from("GFC3-RNG-00000000000000000000000000000000");
        assert!(matches!(
            verify_range_bundle_soundness(&module, &tampered_id),
            Err(RangeCertError::ProofCertIdMismatch { .. })
        ));

        // 3. Narrow bounds with a freshly recomputed hash -> UnsoundInterval.
        let node = module.functions[0].nodes[sum.index()];
        let narrow_hash = compute_range_cert_hash(
            &module.name,
            "const_add",
            5,
            sum.raw(),
            node,
            0,
            41,
        );
        let narrowed = RangeCertBundle {
            module_name: module.name.clone(),
            ranges: vec![VerifiedRange {
                func_name: String::from("const_add"),
                node_id: sum.raw(),
                min: 0,
                max: 41,
                cert_hash: narrow_hash,
                proof_cert_id: format_proof_cert_id(&narrow_hash),
            }],
        };
        assert_eq!(
            verify_range_bundle_soundness(&module, &narrowed),
            Err(RangeCertError::UnsoundInterval {
                func_name: String::from("const_add"),
                node_id: sum.raw(),
                claimed_min: 0,
                claimed_max: 41,
                derived_min: Some(42),
                derived_max: Some(42),
            })
        );
    }

    #[test]
    fn fib_branch_guard_proves_n_ge_2_and_rejects_unproven_add() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        let base = builder.new_block();
        let rec = builder.new_block();

        // entry: branch (n <= 1) -> base else rec
        builder.switch_to_block(entry);
        let n = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let one = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let le_one = builder.emit(icmp_node(n, one, CmpPred::LeS), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(branch_node(le_one, base, rec), TY_UNIT, DebugSpan::DUMMY);

        // base: return n
        builder.switch_to_block(base);
        builder.emit(ret_node(n), TY_UNIT, DebugSpan::DUMMY);

        // rec: n >= 2 is proven -> n - 1 in [1, i64::MAX - 1], n - 2 in [0, i64::MAX - 2],
        // while n + 1 could overflow i64::MAX and must be rejected (fail-closed).
        builder.switch_to_block(rec);
        let two = builder.emit(const_i64(2), TY_I64, DebugSpan::DUMMY);
        let n_minus_1 = builder.emit(binop_node(OpCode::ISub, n, one), TY_I64, DebugSpan::DUMMY);
        let n_minus_2 = builder.emit(binop_node(OpCode::ISub, n, two), TY_I64, DebugSpan::DUMMY);
        let n_plus_1 = builder.emit(binop_node(OpCode::IAdd, n, one), TY_I64, DebugSpan::DUMMY);
        builder.emit(ret_node(n_plus_1), TY_UNIT, DebugSpan::DUMMY);

        builder.add_edge(entry, base);
        builder.add_edge(entry, rec);

        let module = wrap_single_fn("fib", 1, builder.finish(7, 1));
        let bundle = derive_verified_ranges(&module);

        assert_eq!(bundle.len(), 2);

        let sub1_cert = bundle
            .find("fib", n_minus_1.raw())
            .expect("n - 1 certified in rec branch");
        assert_eq!((sub1_cert.min, sub1_cert.max), (1, I64_MAX_I128 - 1));
        assert!(sub1_cert.proof_cert_id.starts_with("GFC3-RNG-"));

        let sub2_cert = bundle
            .find("fib", n_minus_2.raw())
            .expect("n - 2 certified in rec branch");
        assert_eq!((sub2_cert.min, sub2_cert.max), (0, I64_MAX_I128 - 2));
        assert!(sub2_cert.proof_cert_id.starts_with("GFC3-RNG-"));

        // Fail-closed: n + 1 can overflow i64::MAX when n == i64::MAX.
        assert!(bundle.find("fib", n_plus_1.raw()).is_none());

        assert_eq!(verify_range_bundle_soundness(&module, &bundle), Ok(2));
    }

    #[test]
    fn assert_and_never_contracts_tighten_intervals_and_certify_arith() {
        let mut builder = CfgBuilder::new();
        let entry = builder.new_block();
        builder.switch_to_block(entry);

        let x = builder.emit(param_node(0), TY_I64, DebugSpan::DUMMY);
        let y = builder.emit(param_node(1), TY_I64, DebugSpan::DUMMY);
        let one = builder.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        let two = builder.emit(const_i64(2), TY_I64, DebugSpan::DUMMY);
        let five = builder.emit(const_i64(5), TY_I64, DebugSpan::DUMMY);
        let twenty = builder.emit(const_i64(20), TY_I64, DebugSpan::DUMMY);
        let c_false = builder.emit(const_bool(false), TY_BOOL, DebugSpan::DUMMY);

        // `always x >= 5` and `always x < 20` -> x in [5, 19]
        let x_ge_5 = builder.emit(icmp_node(x, five, CmpPred::GeS), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(assert_node(x_ge_5), TY_UNIT, DebugSpan::DUMMY);
        let x_lt_20 = builder.emit(icmp_node(x, twenty, CmpPred::LtS), TY_BOOL, DebugSpan::DUMMY);
        builder.emit(assert_node(x_lt_20), TY_UNIT, DebugSpan::DUMMY);

        // `never y <= 1` lowers to `Assert(ICmp(Eq, ICmp(LeS, y, 1), ConstBool(false)))` -> y in [2, i64::MAX]
        let y_le_1 = builder.emit(icmp_node(y, one, CmpPred::LeS), TY_BOOL, DebugSpan::DUMMY);
        let not_y_le_1 = builder.emit(
            icmp_node(y_le_1, c_false, CmpPred::Eq),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        builder.emit(assert_node(not_y_le_1), TY_UNIT, DebugSpan::DUMMY);

        let x_plus_1 = builder.emit(binop_node(OpCode::IAdd, x, one), TY_I64, DebugSpan::DUMMY);
        let y_minus_2 = builder.emit(binop_node(OpCode::ISub, y, two), TY_I64, DebugSpan::DUMMY);
        let y_plus_1 = builder.emit(binop_node(OpCode::IAdd, y, one), TY_I64, DebugSpan::DUMMY);
        builder.emit(ret_node(y_plus_1), TY_UNIT, DebugSpan::DUMMY);

        let module = wrap_single_fn("contract_tighten", 2, builder.finish(8, 1));
        let bundle = derive_verified_ranges(&module);

        assert_eq!(bundle.len(), 2);

        let x_cert = bundle
            .find("contract_tighten", x_plus_1.raw())
            .expect("x + 1 certified by always contracts");
        assert_eq!((x_cert.min, x_cert.max), (6, 20));
        assert!(x_cert.proof_cert_id.starts_with("GFC3-RNG-"));

        let y_cert = bundle
            .find("contract_tighten", y_minus_2.raw())
            .expect("y - 2 certified by never contract");
        assert_eq!((y_cert.min, y_cert.max), (0, I64_MAX_I128 - 2));
        assert!(y_cert.proof_cert_id.starts_with("GFC3-RNG-"));

        // Fail-closed: y + 1 has no upper bound below i64::MAX.
        assert!(bundle.find("contract_tighten", y_plus_1.raw()).is_none());

        assert_eq!(verify_range_bundle_soundness(&module, &bundle), Ok(2));
    }
}
