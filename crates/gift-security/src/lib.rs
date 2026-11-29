// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
#![deny(missing_debug_implementations)]
//! @spec(SPEC-M4)

//! Gift Security Core (`gift-security`)
//!
//! Aligned 1:1 with Vol. 3 and Lean 4 proofs (`Gift07`, `Gift09`, `Gift19`, `Gift21`, `Gift35`):
//! - Mode 3 Information-Flow Control / Termination-Insensitive Non-Interference (IFC/TINI),
//!   `SecretBuf` constant-time equality + zeroization, and observation-safe emission (`obs_safe_emit`).
//! - `RelPlan` mandatory multi-tenant Row-Level Security (RLS) predicate injection & evaluation.
//! - Zero-RCE supply-chain capability sandbox (`Cap`, `PkgManifest`, `verify_supply_chain_budgets`).
//! - AI `Untrusted<AgentProposal>` taint isolation and mandatory HITL policy gate (`VerifiedAction`).

pub mod capability_policy;
pub mod hkdf_hmac_rfc5869;
pub mod http_sig_rfc9421;
pub mod merkle_slsa;
pub mod standards_rfc;
pub mod unicode_standards;
#[cfg(feature = "sota-wheels")]
pub mod wheel_bridges;

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::sync::atomic::{Ordering, compiler_fence};

const ERR_CAP_BUDGET_EXCEEDED: &str = "E-CAP-BUDGET-EXCEEDED";
const ERR_SEC_SECRET_LEAKAGE: &str = "E-SEC-SECRET-LEAKAGE";

/// Unified deterministic error type for all `gift-security` verification gates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityError {
    /// Referenced variable is not bound in the IFC typing environment.
    UnknownVariable { var: String },
    /// Explicit flow from `High` expression into a `Low` sink/variable.
    ExplicitIfcLeak { var: String },
    /// Implicit flow from a `High` program counter (branch condition) into a `Low` sink/variable.
    ImplicitIfcLeak { var: String },
    /// Constant-time select attempted to write `High` information into a `Low` target.
    CtSelectLeak,
    /// Declared package dependency is missing from the supply-chain graph.
    MissingDependency { pkg: String, dep: String },
    /// Dependency cycle detected in the supply-chain graph.
    CyclicDependency { pkg: String },
    /// Package directly or transitively requires a capability outside its declared budget.
    CapabilityBudgetExceeded {
        pkg: String,
        source_pkg: String,
        cap: Cap,
    },
    /// AI proposal attempted to act on a different tenant than the authenticated session tenant.
    TenantMismatch { expected: u64, actual: u64 },
    /// AI proposal amount is negative or exceeds the hard policy maximum.
    AmountOutOfBounds { amount: i128, max_limit: i128 },
    /// AI proposal exceeds the HITL threshold without explicit human approval.
    HitlApprovalRequired { amount: i128, threshold: i128 },
}

impl SecurityError {
    /// Returns the canonical Gift diagnostic code for this security error, if registered.
    #[must_use]
    pub const fn diagnostic_code(&self) -> Option<&'static str> {
        match self {
            Self::ExplicitIfcLeak { .. } | Self::ImplicitIfcLeak { .. } | Self::CtSelectLeak => {
                Some(ERR_SEC_SECRET_LEAKAGE)
            }
            Self::CapabilityBudgetExceeded { .. } => Some(ERR_CAP_BUDGET_EXCEEDED),
            Self::UnknownVariable { .. }
            | Self::MissingDependency { .. }
            | Self::CyclicDependency { .. }
            | Self::TenantMismatch { .. }
            | Self::AmountOutOfBounds { .. }
            | Self::HitlApprovalRequired { .. } => None,
        }
    }
}

impl fmt::Display for SecurityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownVariable { var } => write!(f, "unknown IFC variable: {var}"),
            Self::ExplicitIfcLeak { var } => {
                write!(
                    f,
                    "[{ERR_SEC_SECRET_LEAKAGE}] explicit IFC leak: High expression assigned to Low variable '{var}'"
                )
            }
            Self::ImplicitIfcLeak { var } => {
                write!(
                    f,
                    "[{ERR_SEC_SECRET_LEAKAGE}] implicit IFC leak: write to Low variable '{var}' under High pc"
                )
            }
            Self::CtSelectLeak => {
                write!(
                    f,
                    "[{ERR_SEC_SECRET_LEAKAGE}] constant-time select leak: High condition or pc targeting Low sink"
                )
            }
            Self::MissingDependency { pkg, dep } => {
                write!(f, "package '{pkg}' declares missing dependency '{dep}'")
            }
            Self::CyclicDependency { pkg } => {
                write!(f, "cyclic dependency detected involving package '{pkg}'")
            }
            Self::CapabilityBudgetExceeded {
                pkg,
                source_pkg,
                cap,
            } => write!(
                f,
                "[{ERR_CAP_BUDGET_EXCEEDED}] package '{pkg}' exceeds capability budget: '{cap:?}' required by '{source_pkg}'"
            ),
            Self::TenantMismatch { expected, actual } => {
                write!(f, "tenant mismatch: expected {expected}, got {actual}")
            }
            Self::AmountOutOfBounds { amount, max_limit } => {
                write!(
                    f,
                    "proposal amount {amount} is outside allowed range [0, {max_limit}]"
                )
            }
            Self::HitlApprovalRequired { amount, threshold } => {
                write!(
                    f,
                    "human approval required for amount {amount} exceeding HITL threshold {threshold}"
                )
            }
        }
    }
}

impl Error for SecurityError {}

// ============================================================================
// 1. Mode 3 IFC / TINI, SecretBuf Zeroization, and Observation-Safe Emission
// ============================================================================

/// Two-point security lattice (`Low < High`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SecLevel {
    Low,
    High,
}

impl SecLevel {
    /// Least upper bound (join) in the `{Low, High}` lattice.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Low, Self::Low) => Self::Low,
            _ => Self::High,
        }
    }
}

/// Core imperative command AST checked for Termination-Insensitive Non-Interference (TINI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfcCmd {
    /// No-op command.
    Skip,
    /// Assignment of an expression with security level `expr_level` into `var`.
    Assign { var: String, expr_level: SecLevel },
    /// Conditional branch elevating the program counter by `cond_level`.
    If {
        cond_level: SecLevel,
        then_branch: Box<IfcCmd>,
        else_branch: Box<IfcCmd>,
    },
    /// Constant-time select writing into a target of level `target_level` using `cond_level`.
    CtSelect {
        target_level: SecLevel,
        cond_level: SecLevel,
    },
    /// Sequential composition of commands.
    Seq(Vec<IfcCmd>),
}

/// Type-checks `cmd` under typing environment `env` and program-counter level `pc`
/// to enforce Mode 3 IFC/TINI:
/// - Rejects explicit `High -> Low` assignments.
/// - Rejects implicit flows where a `High` `pc` (or `High` branch condition) writes to a `Low` variable.
/// - Rejects `CtSelect` writing `High` condition/pc into a `Low` target.
pub fn check_ifc_tini(
    env: &BTreeMap<String, SecLevel>,
    pc: SecLevel,
    cmd: &IfcCmd,
) -> Result<(), SecurityError> {
    match cmd {
        IfcCmd::Skip => Ok(()),
        IfcCmd::Assign { var, expr_level } => {
            let Some(&var_level) = env.get(var) else {
                return Err(SecurityError::UnknownVariable { var: var.clone() });
            };
            if pc == SecLevel::High && var_level == SecLevel::Low {
                return Err(SecurityError::ImplicitIfcLeak { var: var.clone() });
            }
            if *expr_level == SecLevel::High && var_level == SecLevel::Low {
                return Err(SecurityError::ExplicitIfcLeak { var: var.clone() });
            }
            Ok(())
        }
        IfcCmd::If {
            cond_level,
            then_branch,
            else_branch,
        } => {
            let branch_pc = pc.join(*cond_level);
            check_ifc_tini(env, branch_pc, then_branch)?;
            check_ifc_tini(env, branch_pc, else_branch)?;
            Ok(())
        }
        IfcCmd::CtSelect {
            target_level,
            cond_level,
        } => {
            if pc.join(*cond_level) > *target_level {
                return Err(SecurityError::CtSelectLeak);
            }
            Ok(())
        }
        IfcCmd::Seq(cmds) => {
            for c in cmds {
                check_ifc_tini(env, pc, c)?;
            }
            Ok(())
        }
    }
}

/// Constant-time equality over byte slices without unsafe code.
///
/// Equal-length slices always traverse every byte via XOR accumulation guarded
/// by `core::hint::black_box` so differing prefixes never short-circuit.
#[must_use]
pub fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= core::hint::black_box(x ^ y);
    }
    core::hint::black_box(diff) == 0
}

/// Branchless constant-time byte selection using an arithmetic mask.
///
/// Returns `on_true` when `cond` is `true`, and `on_false` when `cond` is `false`,
/// without data-dependent control flow on `cond`.
#[must_use]
pub fn ct_select_u8(cond: bool, on_true: u8, on_false: u8) -> u8 {
    let mask = core::hint::black_box(0_u8.wrapping_sub(u8::from(cond)));
    let selected = (mask & on_true) | (!mask & on_false);
    core::hint::black_box(selected)
}

/// Overwrites every byte in `buf` with `0_u8` using per-byte
/// `core::hint::black_box` and `compiler_fence(Ordering::SeqCst)` as the
/// safe `#![forbid(unsafe_code)]` barrier against dead-store elimination.
pub fn zeroize_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        *b = core::hint::black_box(0_u8);
        let _ = core::hint::black_box(*b);
        compiler_fence(Ordering::SeqCst);
    }
    let _ = core::hint::black_box(buf);
    compiler_fence(Ordering::SeqCst);
}

/// Sensitive byte buffer that overwrites every byte to `0` on explicit `zeroize()` and on `Drop`,
/// compares equal in constant time over buffer contents, and redacts its contents in `Debug` output.
#[derive(Clone)]
pub struct SecretBuf {
    bytes: Vec<u8>,
}

impl SecretBuf {
    /// Wraps raw secret bytes in a zeroizing buffer.
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    /// Returns a read-only view of the underlying bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Returns the number of bytes stored in this buffer.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Returns `true` if the buffer has length 0.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Overwrites every byte in the buffer (including spare capacity) with `0u8`
    /// using per-byte `core::hint::black_box` and `compiler_fence(Ordering::SeqCst)`
    /// to prevent dead-store elimination.
    pub fn zeroize(&mut self) {
        let orig_len = self.bytes.len();
        let cap = self.bytes.capacity();
        if cap > orig_len {
            self.bytes.resize(cap, 0_u8);
        }
        zeroize_bytes(&mut self.bytes);
        self.bytes.truncate(orig_len);
        compiler_fence(Ordering::SeqCst);
    }
}

impl PartialEq for SecretBuf {
    /// Constant-time equality over secret byte contents using `core::hint::black_box`
    /// so equal-length buffers never short-circuit on differing bytes.
    fn eq(&self, other: &Self) -> bool {
        ct_eq_bytes(&self.bytes, &other.bytes)
    }
}

impl Eq for SecretBuf {}

impl Drop for SecretBuf {
    fn drop(&mut self) {
        self.zeroize();
        self.bytes.clear();
        compiler_fence(Ordering::SeqCst);
    }
}

impl fmt::Debug for SecretBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretBuf([REDACTED])")
    }
}

/// Observation-safe telemetry/log emitter: `SecLevel::High` always returns `None`.
#[must_use]
pub fn obs_safe_emit(level: SecLevel, payload: &str) -> Option<String> {
    match level {
        SecLevel::Low => Some(payload.to_owned()),
        SecLevel::High => None,
    }
}

// ============================================================================
// 2. RelPlan Mandatory Multi-Tenant Row-Level Security (RLS)
// ============================================================================

/// Multi-tenant relational row with deterministic integer payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub tenant_id: u64,
    pub payload: i128,
}

/// Relational algebra plan supporting mandatory RLS predicate injection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelPlan {
    /// Leaf table scan.
    Scan(Vec<Row>),
    /// Payload threshold filter (`row.payload >= min_payload`).
    Filter {
        min_payload: i128,
        inner: Box<RelPlan>,
    },
    /// Bag union of two plans.
    Union(Box<RelPlan>, Box<RelPlan>),
    /// Injected mandatory tenant isolation predicate (`row.tenant_id == tenant_id`).
    TenantFilter { tenant_id: u64, inner: Box<RelPlan> },
}

/// Structurally rewrites `plan` to inject mandatory `TenantFilter` predicates for `tenant`
/// at every `Scan` leaf (predicate pushdown) as well as preserving plan composition.
#[must_use]
pub fn inject_rls(tenant: u64, plan: RelPlan) -> RelPlan {
    match plan {
        RelPlan::Scan(rows) => RelPlan::TenantFilter {
            tenant_id: tenant,
            inner: Box::new(RelPlan::Scan(rows)),
        },
        RelPlan::Filter { min_payload, inner } => RelPlan::Filter {
            min_payload,
            inner: Box::new(inject_rls(tenant, *inner)),
        },
        RelPlan::Union(left, right) => RelPlan::Union(
            Box::new(inject_rls(tenant, *left)),
            Box::new(inject_rls(tenant, *right)),
        ),
        RelPlan::TenantFilter {
            tenant_id: existing,
            inner,
        } => {
            // Re-enforce the authoritative session tenant even if a plan already had another TenantFilter.
            let rewritten_inner = inject_rls(tenant, *inner);
            RelPlan::TenantFilter {
                tenant_id: tenant,
                inner: Box::new(RelPlan::TenantFilter {
                    tenant_id: existing,
                    inner: Box::new(rewritten_inner),
                }),
            }
        }
    }
}

/// Evaluates a `RelPlan` directly without injecting a new tenant predicate.
#[must_use]
pub fn eval_plan(plan: &RelPlan) -> Vec<Row> {
    match plan {
        RelPlan::Scan(rows) => rows.clone(),
        RelPlan::Filter { min_payload, inner } => eval_plan(inner)
            .into_iter()
            .filter(|r| r.payload >= *min_payload)
            .collect(),
        RelPlan::Union(left, right) => {
            let mut out = eval_plan(left);
            out.extend(eval_plan(right));
            out
        }
        RelPlan::TenantFilter { tenant_id, inner } => eval_plan(inner)
            .into_iter()
            .filter(|r| r.tenant_id == *tenant_id)
            .collect(),
    }
}

/// Injects mandatory RLS for `tenant` and evaluates the resulting plan,
/// guaranteeing that every returned `Row` satisfies `row.tenant_id == tenant`.
#[must_use]
pub fn eval_rls_plan(tenant: u64, plan: RelPlan) -> Vec<Row> {
    let secured = inject_rls(tenant, plan);
    eval_plan(&secured)
}

// ============================================================================
// 3. Zero-RCE Supply-Chain Capability Sandbox
// ============================================================================

/// Static capability atoms for supply-chain effect-budget enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cap {
    Pure,
    Clock,
    FsRead,
    FsWrite,
    Net,
    Ffi,
}

/// Package capability manifest in the dependency graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkgManifest {
    pub name: String,
    pub budget: BTreeSet<Cap>,
    pub own_caps: BTreeSet<Cap>,
    pub deps: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

/// Verifies that every package in `graph` stays within its declared capability `budget`
/// across both its `own_caps` and the transitive closure of all `deps`.
///
/// `Cap::Pure` represents zero ambient authority and never violates a budget; any non-`Pure`
/// capability (`Clock`, `FsRead`, `FsWrite`, `Net`, `Ffi`) used directly or transitively
/// MUST appear in the package's `budget`.
pub fn verify_supply_chain_budgets(
    graph: &BTreeMap<String, PkgManifest>,
) -> Result<(), SecurityError> {
    let mut state: BTreeMap<String, VisitState> = BTreeMap::new();
    // Maps pkg_name -> (cap -> originating_pkg_name) for deterministic error reporting.
    let mut effective: BTreeMap<String, BTreeMap<Cap, String>> = BTreeMap::new();

    for pkg_name in graph.keys() {
        if !state.contains_key(pkg_name) {
            resolve_pkg_caps(pkg_name, graph, &mut state, &mut effective)?;
        }
    }

    for (pkg_name, manifest) in graph {
        if let Some(pkg_caps) = effective.get(pkg_name) {
            for (&cap, source_pkg) in pkg_caps {
                if cap != Cap::Pure && !manifest.budget.contains(&cap) {
                    return Err(SecurityError::CapabilityBudgetExceeded {
                        pkg: pkg_name.clone(),
                        source_pkg: source_pkg.clone(),
                        cap,
                    });
                }
            }
        }
    }

    Ok(())
}

fn resolve_pkg_caps(
    pkg_name: &str,
    graph: &BTreeMap<String, PkgManifest>,
    state: &mut BTreeMap<String, VisitState>,
    effective: &mut BTreeMap<String, BTreeMap<Cap, String>>,
) -> Result<(), SecurityError> {
    state.insert(pkg_name.to_owned(), VisitState::Visiting);

    let manifest = graph
        .get(pkg_name)
        .ok_or_else(|| SecurityError::MissingDependency {
            pkg: pkg_name.to_owned(),
            dep: pkg_name.to_owned(),
        })?;

    let mut caps: BTreeMap<Cap, String> = BTreeMap::new();
    for &cap in &manifest.own_caps {
        caps.insert(cap, pkg_name.to_owned());
    }

    for dep in &manifest.deps {
        if !graph.contains_key(dep) {
            return Err(SecurityError::MissingDependency {
                pkg: pkg_name.to_owned(),
                dep: dep.clone(),
            });
        }
        match state.get(dep).copied() {
            Some(VisitState::Visiting) => {
                return Err(SecurityError::CyclicDependency { pkg: dep.clone() });
            }
            Some(VisitState::Visited) => {}
            None => {
                resolve_pkg_caps(dep, graph, state, effective)?;
            }
        }
        if let Some(dep_caps) = effective.get(dep) {
            for (&cap, source_pkg) in dep_caps {
                caps.entry(cap).or_insert_with(|| source_pkg.clone());
            }
        }
    }

    state.insert(pkg_name.to_owned(), VisitState::Visited);
    effective.insert(pkg_name.to_owned(), caps);
    Ok(())
}

// ============================================================================
// 4. AI Untrusted<AgentProposal> + Mandatory HITL Policy Gate
// ============================================================================

/// Taint wrapper isolating untrusted AI/LLM outputs.
///
/// The inner value is strictly private so callers cannot extract or act upon it
/// without passing through an explicit policy verification gate.
#[derive(Clone, PartialEq, Eq)]
pub struct Untrusted<T> {
    inner: T,
}

impl<T> fmt::Debug for Untrusted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Untrusted([REDACTED])")
    }
}

impl<T> Untrusted<T> {
    /// Wraps an untrusted value produced by an AI agent or external source.
    #[must_use]
    pub const fn new(inner: T) -> Self {
        Self { inner }
    }
}

/// Raw action proposal emitted by an AI agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProposal {
    pub tenant_id: u64,
    pub amount: i128,
}

/// Explicit Human-in-the-Loop (HITL) approval decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HumanApproval {
    pub approved: bool,
}

/// Policy-verified action token.
///
/// Private fields guarantee that a `VerifiedAction` can ONLY be constructed
/// by passing through [`verify_ai_proposal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAction {
    tenant_id: u64,
    amount: i128,
    hitl_approved: bool,
}

impl VerifiedAction {
    /// Verified tenant identifier.
    #[must_use]
    pub const fn tenant_id(&self) -> u64 {
        self.tenant_id
    }

    /// Verified integer amount within `[0, max_limit]`.
    #[must_use]
    pub const fn amount(&self) -> i128 {
        self.amount
    }

    /// Whether human approval was granted for this action.
    #[must_use]
    pub const fn hitl_approved(&self) -> bool {
        self.hitl_approved
    }
}

/// Mandatory policy gate for AI agent proposals:
/// 1. Enforces exact tenant match (`proposal.tenant_id == expected_tenant`).
/// 2. Enforces deterministic bounds (`0 <= proposal.amount <= max_limit`).
/// 3. Enforces mandatory HITL approval (`approval.approved == true`) whenever
///    `proposal.amount > hitl_threshold`.
pub fn verify_ai_proposal(
    expected_tenant: u64,
    max_limit: i128,
    hitl_threshold: i128,
    proposal: Untrusted<AgentProposal>,
    approval: HumanApproval,
) -> Result<VerifiedAction, SecurityError> {
    let raw = proposal.inner;

    if raw.tenant_id != expected_tenant {
        return Err(SecurityError::TenantMismatch {
            expected: expected_tenant,
            actual: raw.tenant_id,
        });
    }

    if raw.amount < 0 || raw.amount > max_limit {
        return Err(SecurityError::AmountOutOfBounds {
            amount: raw.amount,
            max_limit,
        });
    }

    if raw.amount > hitl_threshold && !approval.approved {
        return Err(SecurityError::HitlApprovalRequired {
            amount: raw.amount,
            threshold: hitl_threshold,
        });
    }

    Ok(VerifiedAction {
        tenant_id: raw.tenant_id,
        amount: raw.amount,
        hitl_approved: approval.approved,
    })
}

// Zone C firewall and static IFC/CT guard modules.
pub mod ifc_ct_guard;
pub mod zone_c_firewall;

#[cfg(test)]
mod secret_buf_unit_tests {
    use super::*;
    use crate::ifc_ct_guard::{
        CODE_SECRET_LEAK, CODE_TIMING_BRANCH, IfcCtAnalyzer, IfcCtViolationKind, IfcExpr, IfcStmt,
        SecurityLabel, SourceSpan,
    };

    #[test]
    fn secret_buf_constant_time_eq_and_zeroize() {
        let a = SecretBuf::new(vec![0x11, 0x22, 0x33, 0x44]);
        let b = SecretBuf::new(vec![0x11, 0x22, 0x33, 0x44]);
        let c = SecretBuf::new(vec![0x11, 0x22, 0x33, 0x45]);
        let d = SecretBuf::new(vec![0x11, 0x22]);

        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);

        let mut z = a;
        z.zeroize();
        assert_eq!(z.as_bytes(), &[0, 0, 0, 0]);
    }

    #[test]
    fn rt08_secret_buf_redacts_plaintext_and_length_and_zeroizes_full_capacity() {
        let mut raw = Vec::with_capacity(64);
        raw.extend_from_slice(b"SUPER_SECRET_KEY_MATERIAL_WITH_SPARE_TAIL_1234567890");
        // Truncate so sensitive tail bytes remain in spare capacity beyond `len()`.
        raw.truncate(16);
        assert!(raw.capacity() >= 64);

        let mut secret = SecretBuf::new(raw);
        let dbg_repr = format!("{secret:?}");
        assert_eq!(dbg_repr, "SecretBuf([REDACTED])");
        assert!(!dbg_repr.contains("SUPER_SECRET"));
        assert!(!dbg_repr.contains("16"));
        assert!(!dbg_repr.contains("64"));

        // Verify full-capacity zeroization wipes in-place without reallocating the backing buffer.
        let cap_before = secret.bytes.capacity();
        let ptr_before = secret.bytes.as_ptr();
        secret.zeroize();
        assert_eq!(secret.len(), 16);
        assert_eq!(secret.bytes.capacity(), cap_before);
        assert_eq!(secret.bytes.as_ptr(), ptr_before);
        assert!(secret.as_bytes().iter().all(|&b| b == 0));

        // Verify Untrusted<T> Debug redacts payload and length.
        let proposal = Untrusted::new(AgentProposal {
            tenant_id: 7,
            amount: 999_999,
        });
        let untrusted_dbg = format!("{proposal:?}");
        assert_eq!(untrusted_dbg, "Untrusted([REDACTED])");
        assert!(!untrusted_dbg.contains("999999"));
    }

    #[test]
    fn ct_eq_bytes_exhaustive_single_bit_flips_and_length_edges() {
        assert!(ct_eq_bytes(b"", b""));
        assert!(!ct_eq_bytes(b"", b"\x00"));
        assert!(!ct_eq_bytes(b"\x00", b""));

        let key = [0xA5_u8; 32];
        assert!(ct_eq_bytes(&key, &key));
        assert_eq!(SecretBuf::new(key.to_vec()), SecretBuf::new(key.to_vec()));

        // Every single bit flip across all 32 bytes must be rejected symmetrically.
        for byte_idx in 0..key.len() {
            for bit in 0..8_u8 {
                let mut mutated = key;
                mutated[byte_idx] ^= 1_u8 << bit;
                assert!(!ct_eq_bytes(&key, &mutated));
                assert!(!ct_eq_bytes(&mutated, &key));
                assert_ne!(
                    SecretBuf::new(key.to_vec()),
                    SecretBuf::new(mutated.to_vec())
                );
            }
        }

        // Prefix and suffix length mismatches must never match.
        assert!(!ct_eq_bytes(&key, &key[..31]));
        assert!(!ct_eq_bytes(&key[..31], &key));
        let mut extended = key.to_vec();
        extended.push(0x00);
        assert!(!ct_eq_bytes(&key, &extended));
    }

    #[test]
    fn ct_select_u8_branchless_truth_table() {
        let pairs: [(u8, u8); 6] = [
            (0x00, 0xFF),
            (0xFF, 0x00),
            (0xAA, 0x55),
            (0x55, 0xAA),
            (0x42, 0x42),
            (0x01, 0x80),
        ];
        for (a, b) in pairs {
            assert_eq!(ct_select_u8(true, a, b), a);
            assert_eq!(ct_select_u8(false, a, b), b);
        }
    }

    #[test]
    fn zeroize_bytes_and_secret_buf_wipe_all_patterns_and_clones_independently() {
        let mut empty: [u8; 0] = [];
        zeroize_bytes(&mut empty);

        let mut buf = [0xFF_u8; 48];
        for (idx, slot) in buf.iter_mut().enumerate() {
            *slot = (idx as u8).wrapping_mul(37).wrapping_add(1);
        }
        assert!(buf.iter().any(|&b| b != 0));
        zeroize_bytes(&mut buf);
        assert!(buf.iter().all(|&b| b == 0));

        let mut original = SecretBuf::new(vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x23]);
        let mut cloned = original.clone();
        cloned.zeroize();
        assert!(cloned.as_bytes().iter().all(|&b| b == 0));
        assert_eq!(original.as_bytes(), &[0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x23]);

        original.zeroize();
        assert!(original.as_bytes().iter().all(|&b| b == 0));
        assert_eq!(original, cloned);
    }

    #[test]
    fn ifc_tini_and_ct_guard_reject_nested_branch_and_ct_compare_branch_leakage() {
        // 1. Nested IfcCmd::If (Low outer + High inner writing to Low sink) must fail closed.
        let mut env = BTreeMap::new();
        env.insert("pub_out".to_owned(), SecLevel::Low);
        env.insert("sec_out".to_owned(), SecLevel::High);

        let nested_implicit = IfcCmd::If {
            cond_level: SecLevel::Low,
            then_branch: Box::new(IfcCmd::If {
                cond_level: SecLevel::High,
                then_branch: Box::new(IfcCmd::Assign {
                    var: "pub_out".to_owned(),
                    expr_level: SecLevel::Low,
                }),
                else_branch: Box::new(IfcCmd::Skip),
            }),
            else_branch: Box::new(IfcCmd::Skip),
        };
        let err = check_ifc_tini(&env, SecLevel::Low, &nested_implicit).unwrap_err();
        assert_eq!(err, SecurityError::ImplicitIfcLeak { var: "pub_out".to_owned() });

        // CtSelect under High pc targeting Low sink must be rejected even with Low cond_level.
        let high_pc_ct_err = check_ifc_tini(
            &env,
            SecLevel::High,
            &IfcCmd::CtSelect {
                target_level: SecLevel::Low,
                cond_level: SecLevel::Low,
            },
        )
        .unwrap_err();
        assert_eq!(high_pc_ct_err, SecurityError::CtSelectLeak);

        // CtSelect targeting High sink is permitted under High pc or High condition.
        assert!(
            check_ifc_tini(
                &env,
                SecLevel::High,
                &IfcCmd::CtSelect {
                    target_level: SecLevel::High,
                    cond_level: SecLevel::High,
                },
            )
            .is_ok()
        );

        // 2. IfcCtAnalyzer: branching on the result of `CtCompare` of secrets must still be rejected.
        let mut analyzer = IfcCtAnalyzer::new();
        analyzer.bind("mac_a", SecurityLabel::SECRET);
        analyzer.bind("mac_b", SecurityLabel::SECRET);
        let res = analyzer.analyze_block(&[
            IfcStmt::Let {
                name: "eq_flag".to_owned(),
                declared: Some(SecurityLabel::SECRET),
                value: IfcExpr::CtCompare {
                    left: Box::new(IfcExpr::Var("mac_a".to_owned())),
                    right: Box::new(IfcExpr::Var("mac_b".to_owned())),
                },
                span: SourceSpan::new(10, 1),
            },
            IfcStmt::When {
                cond: IfcExpr::Var("eq_flag".to_owned()),
                then_body: vec![],
                else_body: vec![],
                span: SourceSpan::new(11, 1),
            },
        ]);
        assert!(res.is_err());
        assert!(analyzer.has_violation(IfcCtViolationKind::TimingBranch));
        assert!(analyzer.has_code(CODE_TIMING_BRANCH));

        // 3. IfcCtAnalyzer: secret as the right-hand divisor of `/` and `%` triggers timing violation.
        for op in ["/", "%"] {
            let mut a_div = IfcCtAnalyzer::new();
            a_div.bind("pub_num", SecurityLabel::PUBLIC);
            a_div.bind("secret_div", SecurityLabel::SECRET);
            let div_res = a_div.analyze_block(&[IfcStmt::ExprStmt {
                expr: IfcExpr::Binary {
                    op: op.to_owned(),
                    left: Box::new(IfcExpr::Var("pub_num".to_owned())),
                    right: Box::new(IfcExpr::Var("secret_div".to_owned())),
                    span: SourceSpan::new(20, 1),
                },
                span: SourceSpan::new(20, 1),
            }]);
            assert!(div_res.is_err());
            assert!(a_div.has_violation(IfcCtViolationKind::TimingBranch));
            assert!(a_div.has_code(CODE_TIMING_BRANCH));
        }

        // 4. IfcCtAnalyzer: CtSelect with SECRET cond and PUBLIC operands still produces SECRET.
        let mut a_sel = IfcCtAnalyzer::new();
        a_sel.bind("secret_cond", SecurityLabel::SECRET);
        a_sel.bind("pub_a", SecurityLabel::PUBLIC);
        a_sel.bind("pub_b", SecurityLabel::PUBLIC);
        let sel_res = a_sel.analyze_block(&[
            IfcStmt::Let {
                name: "chosen".to_owned(),
                declared: None,
                value: IfcExpr::CtSelect {
                    cond: Box::new(IfcExpr::Var("secret_cond".to_owned())),
                    on_true: Box::new(IfcExpr::Var("pub_a".to_owned())),
                    on_false: Box::new(IfcExpr::Var("pub_b".to_owned())),
                },
                span: SourceSpan::new(30, 1),
            },
            IfcStmt::Return {
                expr: IfcExpr::Var("chosen".to_owned()),
                declared_return: SecurityLabel::PUBLIC,
                span: SourceSpan::new(31, 1),
            },
        ]);
        assert!(sel_res.is_err());
        assert_eq!(a_sel.label_of("chosen"), Some(SecurityLabel::SECRET));
        assert!(a_sel.has_code(CODE_SECRET_LEAK));
    }

    #[test]
    fn diagnostic_codes_emitted_for_capability_budget_and_ifc_secret_leakage() {
        // 1. E-CAP-BUDGET-EXCEEDED via verify_supply_chain_budgets
        let mut graph = BTreeMap::new();
        graph.insert(
            "root".to_owned(),
            PkgManifest {
                name: "root".to_owned(),
                budget: BTreeSet::from([Cap::Pure]),
                own_caps: BTreeSet::from([Cap::Pure]),
                deps: vec!["net_leaf".to_owned()],
            },
        );
        graph.insert(
            "net_leaf".to_owned(),
            PkgManifest {
                name: "net_leaf".to_owned(),
                budget: BTreeSet::from([Cap::Net]),
                own_caps: BTreeSet::from([Cap::Net]),
                deps: vec![],
            },
        );
        let cap_err = verify_supply_chain_budgets(&graph).unwrap_err();
        assert_eq!(cap_err.diagnostic_code(), Some(ERR_CAP_BUDGET_EXCEEDED));
        assert!(cap_err.to_string().contains(ERR_CAP_BUDGET_EXCEEDED));

        // 2. E-SEC-SECRET-LEAKAGE via check_ifc_tini (explicit, implicit, ct_select)
        let mut env = BTreeMap::new();
        env.insert("pub_sink".to_owned(), SecLevel::Low);

        let explicit_err = check_ifc_tini(
            &env,
            SecLevel::Low,
            &IfcCmd::Assign {
                var: "pub_sink".to_owned(),
                expr_level: SecLevel::High,
            },
        )
        .unwrap_err();
        assert_eq!(explicit_err.diagnostic_code(), Some(ERR_SEC_SECRET_LEAKAGE));
        assert!(explicit_err.to_string().contains(ERR_SEC_SECRET_LEAKAGE));

        let implicit_err = check_ifc_tini(
            &env,
            SecLevel::High,
            &IfcCmd::Assign {
                var: "pub_sink".to_owned(),
                expr_level: SecLevel::Low,
            },
        )
        .unwrap_err();
        assert_eq!(implicit_err.diagnostic_code(), Some(ERR_SEC_SECRET_LEAKAGE));
        assert!(implicit_err.to_string().contains(ERR_SEC_SECRET_LEAKAGE));

        let ct_err = check_ifc_tini(
            &env,
            SecLevel::Low,
            &IfcCmd::CtSelect {
                target_level: SecLevel::Low,
                cond_level: SecLevel::High,
            },
        )
        .unwrap_err();
        assert_eq!(ct_err.diagnostic_code(), Some(ERR_SEC_SECRET_LEAKAGE));
        assert!(ct_err.to_string().contains(ERR_SEC_SECRET_LEAKAGE));
    }
}
