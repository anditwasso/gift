// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M3)
#![forbid(unsafe_code)]

//! Gift package manager: `SemVer` / `VersionReq`, deterministic PubGrub dependency solver,
//! canonical `gift.lock` v2 lockfiles, and a zero-RCE build-time static capability sandbox.
//!
//! ## Protocol-Aligned Bridge to `pubgrub` Under `sota-wheels`
//!
//! This module provides a deterministic pure-Rust solver with zero external solver dependencies
//! while preserving a 1:1 protocol-aligned bridge boundary with the `pubgrub` crate when the
//! `sota-wheels` feature is enabled:
//! - **`PackageRegistry` <-> `pubgrub::DependencyProvider`**:
//!   - Package type `P = String`, version type `V = SemVer`, version set `VS = pubgrub::Ranges<SemVer>`.
//!   - `PackageRegistry::get_manifest` and `PackageManifest::dependencies` map directly to
//!     `DependencyProvider::get_dependencies(package, version)`.
//!   - `SelectionStrategy` (`HighestCompatible` / `MinimalVersionSelection`) maps to
//!     `DependencyProvider::choose_version` and `prioritize`.
//! - **`VersionReq` / `VersionBound` <-> `pubgrub::Ranges<SemVer>`**:
//!   - `VersionBound::{Unbounded, Included, Excluded}` is isomorphic to `std::ops::Bound<SemVer>`.
//!   - `VersionReq::intersect` / `matches` / `is_empty` match `Ranges::intersection` /
//!     `contains` / `is_empty` and bridge directly via `bound_range()`.
//! - **`ConflictClause` <-> `pubgrub::Incompatibility` / Derivation Tree**:
//!   - Learned conflict clauses are canonically deduplicated by `BTreeMap<String, SemVer>`,
//!     corresponding to `pubgrub` incompatibilities and emitting stable diagnostic `E-PKG-CONFLICT`.
//! - **`PubGrubResolver::resolve` <-> `pubgrub::resolve` + Gift isolation invariants**:
//!   - Under `sota-wheels`, CDCL/PubGrub solving delegates to `pubgrub::resolve` while
//!     `ResolutionPolicy::allow_major_split` and `audit_diamond_isolation` continue to enforce
//!     major-version namespace isolation for diamond dependencies.

mod lockfile;
#[cfg(feature = "sota-wheels")]
mod pubgrub_bridge;
mod resolver;
mod sandbox;
mod semver;
#[cfg(test)]
mod tests;

pub use lockfile::{
    GiftLockV2, LockedPackage, PackageDigestSnapshot, compute_domain_blake3,
    compute_effect_budget_blake3, compute_source_tree_blake3,
};
#[cfg(feature = "sota-wheels")]
pub use pubgrub_bridge::{
    GiftOfflinePubGrubProvider, resolve_with_pubgrub, version_req_to_pubgrub_ranges,
};
pub use resolver::{
    ConflictClause, DiamondAuditReport, DiamondEntry, PackageManifest, PackageRegistry,
    PubGrubResolver, ResolutionPolicy, ResolvedGraph, ResolvedNode, SelectionStrategy,
    canonical_namespace_id,
};
pub use sandbox::{
    BuildCapabilityBudget, CapabilityZone, PackageBuildInput, RceViolation, RceViolationKind,
    SandboxAuditReport, ZeroRceBuildSandbox,
};
pub use semver::{SemVer, VersionBound, VersionReq};

use std::fmt;

/// Protocol version number for `gift.lock` v2.
pub const GIFT_LOCK_V2_VERSION: u32 = 2;

/// Domain-separated BLAKE3 prefix constants.
pub const LOCK_DIGEST_DOMAIN: &[u8] = b"gift.lock.v2.canonical\0";
pub const TREE_DIGEST_DOMAIN: &[u8] = b"gift.pkg.tree.v1\0";
pub const GFI1_DIGEST_DOMAIN: &[u8] = b"gift.pkg.gfi1.v1\0";
pub const BUDGET_DIGEST_DOMAIN: &[u8] = b"gift.pkg.budget.v1\0";

/// Unified diagnostic code constants.
pub const ERR_PKG_SEMVER: &str = "E-PKG-SEMVER";
pub const ERR_PKG_REQ: &str = "E-PKG-REQ";
pub const ERR_PKG_CONFLICT: &str = "E-PKG-CONFLICT";
pub const ERR_PKG_DIAMOND_ISOLATION: &str = "E-PKG-DIAMOND-ISOLATION";
pub const ERR_LOCK_PARSE: &str = "E-LOCK-PARSE";
pub const ERR_LOCK_VERSION: &str = "E-LOCK-VERSION";
pub const ERR_LOCK_DRIFT: &str = "E-LOCK-DRIFT";
pub const ERR_LOCK_BUDGET_DRIFT: &str = "E-LOCK-BUDGET-DRIFT";
pub const ERR_PKG_RCE_FORBIDDEN: &str = "E-PKG-RCE-FORBIDDEN";

/// Unified fail-closed error type for the package manager and build sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PkgError {
    InvalidSemVer {
        input: String,
        reason: String,
    },
    InvalidVersionReq {
        input: String,
        reason: String,
    },
    ResolutionConflict {
        code: String,
        explanation: String,
        conflict_clauses: Vec<ConflictClause>,
    },
    DiamondIsolationViolation {
        code: String,
        package: String,
        versions: Vec<SemVer>,
        reason: String,
    },
    LockfileParseError {
        line: usize,
        reason: String,
    },
    LockfileVersionUnsupported {
        expected: u32,
        actual: u32,
    },
    LockfileIntegrityMismatch {
        code: String,
        expected: String,
        actual: String,
    },
    LockfileDigestDrift {
        code: String,
        package: String,
        field: String,
        expected: String,
        actual: String,
    },
    RceForbidden {
        code: String,
        violations: Vec<RceViolation>,
    },
}

impl PkgError {
    /// Returns the stable diagnostic error code.
    pub fn code(&self) -> &str {
        match self {
            Self::InvalidSemVer { .. } => ERR_PKG_SEMVER,
            Self::InvalidVersionReq { .. } => ERR_PKG_REQ,
            Self::ResolutionConflict { code, .. } => code.as_str(),
            Self::DiamondIsolationViolation { code, .. } => code.as_str(),
            Self::LockfileParseError { .. } => ERR_LOCK_PARSE,
            Self::LockfileVersionUnsupported { .. } => ERR_LOCK_VERSION,
            Self::LockfileIntegrityMismatch { code, .. } => code.as_str(),
            Self::LockfileDigestDrift { code, .. } => code.as_str(),
            Self::RceForbidden { code, .. } => code.as_str(),
        }
    }
}

impl fmt::Display for PkgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSemVer { input, reason } => {
                write!(f, "{ERR_PKG_SEMVER}: invalid semver `{input}` ({reason})")
            }
            Self::InvalidVersionReq { input, reason } => {
                write!(
                    f,
                    "{ERR_PKG_REQ}: invalid version requirement `{input}` ({reason})"
                )
            }
            Self::ResolutionConflict {
                code, explanation, ..
            } => write!(f, "{code}: {explanation}"),
            Self::DiamondIsolationViolation {
                code,
                package,
                versions,
                reason,
            } => {
                write!(f, "{code}: diamond isolation violation for `{package}` [")?;
                for (idx, v) in versions.iter().enumerate() {
                    if idx > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{v}")?;
                }
                write!(f, "] ({reason})")
            }
            Self::LockfileParseError { line, reason } => {
                write!(f, "{ERR_LOCK_PARSE}: line {line}: {reason}")
            }
            Self::LockfileVersionUnsupported { expected, actual } => {
                write!(
                    f,
                    "{ERR_LOCK_VERSION}: expected gift.lock v{expected}, found v{actual}"
                )
            }
            Self::LockfileIntegrityMismatch {
                code,
                expected,
                actual,
            } => write!(
                f,
                "{code}: lockfile integrity mismatch (expected {expected}, actual {actual})"
            ),
            Self::LockfileDigestDrift {
                code,
                package,
                field,
                expected,
                actual,
            } => write!(
                f,
                "{code}: digest drift in `{package}`.{field} (expected {expected}, actual {actual})"
            ),
            Self::RceForbidden { code, violations } => {
                write!(f, "{code}: ")?;
                for (idx, v) in violations.iter().enumerate() {
                    if idx > 0 {
                        f.write_str("; ")?;
                    }
                    write!(f, "[{:?}] {}", v.rule, v.detail)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for PkgError {}
