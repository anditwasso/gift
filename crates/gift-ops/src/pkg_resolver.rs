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

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write};
use std::str::FromStr;

struct BestUndecided<'a> {
    candidate_count: usize,
    slot: &'a SlotKey,
    combined_req: VersionReq,
    candidates: Vec<SemVer>,
    blocking_clause_ids: BTreeSet<usize>,
}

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

// ============================================================================
// 1. `SemVer` and `VersionReq` parsing and interval intersection.
// ============================================================================

/// Strict SemVer 2.0 version number (build metadata is validated and stripped during parsing and excluded from ordering).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: None,
        }
    }

    pub fn with_pre(major: u64, minor: u64, patch: u64, pre: impl Into<String>) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: Some(pre.into()),
        }
    }

    /// Parses a version string `MAJOR.MINOR.PATCH[-PRE][+BUILD]` per SemVer 2.0 rules.
    pub fn parse(input: &str) -> Result<Self, PkgError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(PkgError::InvalidSemVer {
                input: input.to_string(),
                reason: "empty version string".to_string(),
            });
        }

        let (without_build, build_opt) = match trimmed.split_once('+') {
            Some((left, build)) => (left, Some(build)),
            None => (trimmed, None),
        };

        if let Some(build) = build_opt {
            validate_build_metadata(build, input)?;
        }

        let (core, pre_opt) = match without_build.split_once('-') {
            Some((left, pre)) => (left, Some(pre)),
            None => (without_build, None),
        };

        let mut parts = core.split('.');
        let (Some(major_s), Some(minor_s), Some(patch_s), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(PkgError::InvalidSemVer {
                input: input.to_string(),
                reason: "expected MAJOR.MINOR.PATCH".to_string(),
            });
        };

        let major = parse_semver_num(major_s, input)?;
        let minor = parse_semver_num(minor_s, input)?;
        let patch = parse_semver_num(patch_s, input)?;

        let pre = match pre_opt {
            Some(p) => {
                validate_prerelease(p, input)?;
                Some(p.to_string())
            }
            None => None,
        };

        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

fn parse_semver_num(part: &str, full_input: &str) -> Result<u64, PkgError> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(PkgError::InvalidSemVer {
            input: full_input.to_string(),
            reason: format!("invalid numeric component `{part}`"),
        });
    }
    if part.len() > 1 && part.starts_with('0') {
        return Err(PkgError::InvalidSemVer {
            input: full_input.to_string(),
            reason: format!("leading zero not allowed in `{part}`"),
        });
    }
    part.parse::<u64>().map_err(|_| PkgError::InvalidSemVer {
        input: full_input.to_string(),
        reason: format!("numeric overflow in `{part}`"),
    })
}

fn validate_prerelease(pre: &str, full_input: &str) -> Result<(), PkgError> {
    if pre.is_empty() {
        return Err(PkgError::InvalidSemVer {
            input: full_input.to_string(),
            reason: "empty pre-release tag".to_string(),
        });
    }
    for ident in pre.split('.') {
        if ident.is_empty() {
            return Err(PkgError::InvalidSemVer {
                input: full_input.to_string(),
                reason: "empty pre-release identifier".to_string(),
            });
        }
        if !ident
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(PkgError::InvalidSemVer {
                input: full_input.to_string(),
                reason: format!("invalid pre-release identifier `{ident}`"),
            });
        }
        if ident.bytes().all(|b| b.is_ascii_digit()) && ident.len() > 1 && ident.starts_with('0') {
            return Err(PkgError::InvalidSemVer {
                input: full_input.to_string(),
                reason: format!("leading zero in numeric pre-release `{ident}`"),
            });
        }
    }
    Ok(())
}

fn validate_build_metadata(build: &str, full_input: &str) -> Result<(), PkgError> {
    if build.is_empty() {
        return Err(PkgError::InvalidSemVer {
            input: full_input.to_string(),
            reason: "empty build metadata".to_string(),
        });
    }
    for ident in build.split('.') {
        if ident.is_empty()
            || !ident
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(PkgError::InvalidSemVer {
                input: full_input.to_string(),
                reason: format!("invalid build metadata `{ident}`"),
            });
        }
    }
    Ok(())
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut a_it = a.split('.');
    let mut b_it = b.split('.');
    loop {
        match (a_it.next(), b_it.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ai), Some(bi)) => {
                let a_num = ai
                    .bytes()
                    .all(|c| c.is_ascii_digit())
                    .then(|| ai.parse::<u64>().ok())
                    .flatten();
                let b_num = bi
                    .bytes()
                    .all(|c| c.is_ascii_digit())
                    .then(|| bi.parse::<u64>().ok())
                    .flatten();
                let ord = match (a_num, b_num) {
                    (Some(an), Some(bn)) => an.cmp(&bn),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => ai.cmp(bi),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

impl PartialEq for SemVer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for SemVer {}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl std::hash::Hash for SemVer {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.major.hash(state);
        self.minor.hash(state);
        self.patch.hash(state);
        self.pre.hash(state);
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.pre {
            Some(pre) => write!(f, "{}.{}.{}-{}", self.major, self.minor, self.patch, pre),
            None => write!(f, "{}.{}.{}", self.major, self.minor, self.patch),
        }
    }
}

impl FromStr for SemVer {
    type Err = PkgError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Version interval bound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VersionBound {
    Unbounded,
    Included(SemVer),
    Excluded(SemVer),
}

/// Semantic version constraint interval supporting parsing, matching, and deterministic intersection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionReq {
    pub lower: VersionBound,
    pub upper: VersionBound,
}

impl VersionReq {
    /// Matches any version (`(-inf, +inf)`).
    pub const fn any() -> Self {
        Self {
            lower: VersionBound::Unbounded,
            upper: VersionBound::Unbounded,
        }
    }

    /// Constructs an empty interval matching no version.
    pub fn empty() -> Self {
        Self {
            lower: VersionBound::Excluded(SemVer::new(0, 0, 0)),
            upper: VersionBound::Excluded(SemVer::new(0, 0, 0)),
        }
    }

    /// Matches a single exact version.
    pub fn exact(version: SemVer) -> Self {
        Self {
            lower: VersionBound::Included(version.clone()),
            upper: VersionBound::Included(version),
        }
    }

    /// Constructs an interval directly from lower and upper bounds.
    pub const fn range(lower: VersionBound, upper: VersionBound) -> Self {
        Self { lower, upper }
    }

    /// Parses comma-separated version constraints such as `^1.2.0`, `~1.4`, `>=1.0.0, <2.0.0`, `=1.2.3`, or `*`.
    pub fn parse(input: &str) -> Result<Self, PkgError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(PkgError::InvalidVersionReq {
                input: input.to_string(),
                reason: "empty version requirement".to_string(),
            });
        }
        let mut acc = Self::any();
        for raw_part in trimmed.split(',') {
            let part = raw_part.trim();
            if part.is_empty() {
                return Err(PkgError::InvalidVersionReq {
                    input: input.to_string(),
                    reason: "empty comparator clause".to_string(),
                });
            }
            let clause = parse_single_comparator(part, input)?;
            acc = acc.intersect(&clause);
        }
        Ok(acc)
    }

    /// Returns whether the interval is empty.
    pub fn is_empty(&self) -> bool {
        match (&self.lower, &self.upper) {
            (VersionBound::Included(l), VersionBound::Included(u)) => l > u,
            (VersionBound::Included(l), VersionBound::Excluded(u))
            | (VersionBound::Excluded(l), VersionBound::Included(u))
            | (VersionBound::Excluded(l), VersionBound::Excluded(u)) => l >= u,
            _ => false,
        }
    }

    /// Returns whether the given version falls within this constraint interval.
    pub fn matches(&self, version: &SemVer) -> bool {
        if self.is_empty() {
            return false;
        }
        let lower_ok = match &self.lower {
            VersionBound::Unbounded => true,
            VersionBound::Included(l) => version >= l,
            VersionBound::Excluded(l) => version > l,
        };
        let upper_ok = match &self.upper {
            VersionBound::Unbounded => true,
            VersionBound::Included(u) => version <= u,
            VersionBound::Excluded(u) => version < u,
        };
        lower_ok && upper_ok
    }

    /// Exact interval intersection: `self ∩ other`.
    pub fn intersect(&self, other: &Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::empty();
        }
        let lower = tighter_lower(&self.lower, &other.lower);
        let upper = tighter_upper(&self.upper, &other.upper);
        let result = Self { lower, upper };
        if result.is_empty() {
            Self::empty()
        } else {
            result
        }
    }

    /// Returns whether `self` is a subset of `other`.
    pub fn is_subset_of(&self, other: &Self) -> bool {
        if self.is_empty() {
            return true;
        }
        self.intersect(other) == *self
    }

    /// Converts to a bound pair usable for O(log N) `BTreeMap::range` queries and `pubgrub::Ranges` bridging.
    /// Callers must ensure `!self.is_empty()`.
    fn bound_range(&self) -> (std::ops::Bound<&SemVer>, std::ops::Bound<&SemVer>) {
        let lo = match &self.lower {
            VersionBound::Unbounded => std::ops::Bound::Unbounded,
            VersionBound::Included(v) => std::ops::Bound::Included(v),
            VersionBound::Excluded(v) => std::ops::Bound::Excluded(v),
        };
        let hi = match &self.upper {
            VersionBound::Unbounded => std::ops::Bound::Unbounded,
            VersionBound::Included(v) => std::ops::Bound::Included(v),
            VersionBound::Excluded(v) => std::ops::Bound::Excluded(v),
        };
        (lo, hi)
    }
}

fn tighter_lower(a: &VersionBound, b: &VersionBound) -> VersionBound {
    match (a, b) {
        (VersionBound::Unbounded, x) | (x, VersionBound::Unbounded) => x.clone(),
        (VersionBound::Included(v1), VersionBound::Included(v2)) => {
            VersionBound::Included(if v1 >= v2 { v1.clone() } else { v2.clone() })
        }
        (VersionBound::Excluded(v1), VersionBound::Excluded(v2)) => {
            VersionBound::Excluded(if v1 >= v2 { v1.clone() } else { v2.clone() })
        }
        (VersionBound::Included(inc), VersionBound::Excluded(exc))
        | (VersionBound::Excluded(exc), VersionBound::Included(inc)) => {
            if inc > exc {
                VersionBound::Included(inc.clone())
            } else {
                VersionBound::Excluded(exc.clone())
            }
        }
    }
}

fn tighter_upper(a: &VersionBound, b: &VersionBound) -> VersionBound {
    match (a, b) {
        (VersionBound::Unbounded, x) | (x, VersionBound::Unbounded) => x.clone(),
        (VersionBound::Included(v1), VersionBound::Included(v2)) => {
            VersionBound::Included(if v1 <= v2 { v1.clone() } else { v2.clone() })
        }
        (VersionBound::Excluded(v1), VersionBound::Excluded(v2)) => {
            VersionBound::Excluded(if v1 <= v2 { v1.clone() } else { v2.clone() })
        }
        (VersionBound::Included(inc), VersionBound::Excluded(exc))
        | (VersionBound::Excluded(exc), VersionBound::Included(inc)) => {
            if inc < exc {
                VersionBound::Included(inc.clone())
            } else {
                VersionBound::Excluded(exc.clone())
            }
        }
    }
}

fn parse_partial_semver(raw: &str, full_input: &str) -> Result<(SemVer, usize), PkgError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PkgError::InvalidVersionReq {
            input: full_input.to_string(),
            reason: "missing version after comparator".to_string(),
        });
    }
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => {
            validate_prerelease(p, full_input)?;
            (c, Some(p.to_string()))
        }
        None => (trimmed, None),
    };
    let mut parts = core.split('.');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(major_s), None, None, None) => {
            let major = parse_semver_num(major_s, full_input)?;
            Ok((
                SemVer {
                    major,
                    minor: 0,
                    patch: 0,
                    pre,
                },
                1,
            ))
        }
        (Some(major_s), Some(minor_s), None, None) => {
            let major = parse_semver_num(major_s, full_input)?;
            let minor = parse_semver_num(minor_s, full_input)?;
            Ok((
                SemVer {
                    major,
                    minor,
                    patch: 0,
                    pre,
                },
                2,
            ))
        }
        (Some(major_s), Some(minor_s), Some(patch_s), None) => {
            let major = parse_semver_num(major_s, full_input)?;
            let minor = parse_semver_num(minor_s, full_input)?;
            let patch = parse_semver_num(patch_s, full_input)?;
            Ok((
                SemVer {
                    major,
                    minor,
                    patch,
                    pre,
                },
                3,
            ))
        }
        _ => Err(PkgError::InvalidVersionReq {
            input: full_input.to_string(),
            reason: format!("invalid partial version `{trimmed}`"),
        }),
    }
}

fn parse_single_comparator(part: &str, full_input: &str) -> Result<VersionReq, PkgError> {
    if part == "*" {
        return Ok(VersionReq::any());
    }
    if let Some(rest) = part.strip_prefix(">=") {
        let (v, _) = parse_partial_semver(rest, full_input)?;
        return Ok(VersionReq::range(
            VersionBound::Included(v),
            VersionBound::Unbounded,
        ));
    }
    if let Some(rest) = part.strip_prefix("<=") {
        let (v, _) = parse_partial_semver(rest, full_input)?;
        return Ok(VersionReq::range(
            VersionBound::Unbounded,
            VersionBound::Included(v),
        ));
    }
    if let Some(rest) = part.strip_prefix('>') {
        let (v, _) = parse_partial_semver(rest, full_input)?;
        return Ok(VersionReq::range(
            VersionBound::Excluded(v),
            VersionBound::Unbounded,
        ));
    }
    if let Some(rest) = part.strip_prefix('<') {
        let (v, _) = parse_partial_semver(rest, full_input)?;
        return Ok(VersionReq::range(
            VersionBound::Unbounded,
            VersionBound::Excluded(v),
        ));
    }
    if let Some(rest) = part.strip_prefix('=') {
        let v = SemVer::parse(rest.trim())?;
        return Ok(VersionReq::exact(v));
    }
    if let Some(rest) = part.strip_prefix('^') {
        let (v, depth) = parse_partial_semver(rest, full_input)?;
        let upper = if v.major > 0 || depth == 1 {
            SemVer::new(v.major.saturating_add(1), 0, 0)
        } else if v.minor > 0 || depth == 2 {
            SemVer::new(0, v.minor.saturating_add(1), 0)
        } else {
            SemVer::new(0, 0, v.patch.saturating_add(1))
        };
        return Ok(VersionReq::range(
            VersionBound::Included(v),
            VersionBound::Excluded(upper),
        ));
    }
    if let Some(rest) = part.strip_prefix('~') {
        let (v, depth) = parse_partial_semver(rest, full_input)?;
        let upper = if depth == 1 {
            SemVer::new(v.major.saturating_add(1), 0, 0)
        } else {
            SemVer::new(v.major, v.minor.saturating_add(1), 0)
        };
        return Ok(VersionReq::range(
            VersionBound::Included(v),
            VersionBound::Excluded(upper),
        ));
    }

    let v = SemVer::parse(part)?;
    Ok(VersionReq::exact(v))
}

impl fmt::Display for VersionReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return write!(f, "<empty>");
        }
        match (&self.lower, &self.upper) {
            (VersionBound::Unbounded, VersionBound::Unbounded) => write!(f, "*"),
            (VersionBound::Included(l), VersionBound::Included(u)) if l == u => write!(f, "={l}"),
            (lower, upper) => {
                let mut wrote_lower = false;
                match lower {
                    VersionBound::Unbounded => {}
                    VersionBound::Included(v) => {
                        write!(f, ">={v}")?;
                        wrote_lower = true;
                    }
                    VersionBound::Excluded(v) => {
                        write!(f, ">{v}")?;
                        wrote_lower = true;
                    }
                }
                match upper {
                    VersionBound::Unbounded => {}
                    VersionBound::Included(v) => {
                        if wrote_lower {
                            f.write_str(", ")?;
                        }
                        write!(f, "<={v}")?;
                    }
                    VersionBound::Excluded(v) => {
                        if wrote_lower {
                            f.write_str(", ")?;
                        }
                        write!(f, "<{v}")?;
                    }
                }
                Ok(())
            }
        }
    }
}

impl FromStr for VersionReq {
    type Err = PkgError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

// ============================================================================
// 2. `PubGrubResolver`: deterministic dependency resolution with conflict-clause backtracking and diamond isolation.
// ============================================================================

/// Version selection strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionStrategy {
    /// Selects the highest compatible version satisfying constraints (deterministic descending order).
    HighestCompatible,
    /// Minimal Version Selection (MVS, deterministic ascending order).
    MinimalVersionSelection,
}

/// Dependency resolution and diamond-isolation policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolutionPolicy {
    pub strategy: SelectionStrategy,
    /// Explicit allowlist of package names permitted to coexist across major versions (empty by default: strict single-version).
    pub allow_major_split: BTreeSet<String>,
}

impl Default for ResolutionPolicy {
    fn default() -> Self {
        Self {
            strategy: SelectionStrategy::HighestCompatible,
            allow_major_split: BTreeSet::new(),
        }
    }
}

/// Manifest for a single package version in the registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageManifest {
    pub name: String,
    pub version: SemVer,
    pub dependencies: BTreeMap<String, VersionReq>,
    pub source_tree_blake3: String,
    pub gfi1_iface_blake3: String,
    pub effect_budget_blake3: String,
}

impl PackageManifest {
    /// Convenience constructor generating deterministic default digests from package name and version (overridable for tests or offline workflows).
    pub fn new(
        name: impl Into<String>,
        version: SemVer,
        dependencies: BTreeMap<String, VersionReq>,
    ) -> Self {
        let name = name.into();
        let seed = format!("{name}@{version}");
        Self {
            source_tree_blake3: compute_domain_blake3(TREE_DIGEST_DOMAIN, seed.as_bytes()),
            gfi1_iface_blake3: compute_domain_blake3(GFI1_DIGEST_DOMAIN, seed.as_bytes()),
            effect_budget_blake3: compute_domain_blake3(BUDGET_DIGEST_DOMAIN, seed.as_bytes()),
            name,
            version,
            dependencies,
        }
    }
}

/// Offline deterministic package registry backed exclusively by `BTreeMap` for strictly deterministic iteration.
#[derive(Debug, Clone, Default)]
pub struct PackageRegistry {
    packages: BTreeMap<String, BTreeMap<SemVer, PackageManifest>>,
}

impl PackageRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_package(&mut self, manifest: PackageManifest) {
        self.packages
            .entry(manifest.name.clone())
            .or_default()
            .insert(manifest.version.clone(), manifest);
    }

    pub fn get_manifest(&self, name: &str, version: &SemVer) -> Option<&PackageManifest> {
        self.packages.get(name)?.get(version)
    }

    pub fn versions_of(&self, name: &str) -> Vec<SemVer> {
        self.packages
            .get(name)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn version_map(&self, name: &str) -> Option<&BTreeMap<SemVer, PackageManifest>> {
        self.packages.get(name)
    }
}

/// PubGrub learned conflict clause recording an incompatible set of `(slot -> version)` assignments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictClause {
    pub id: usize,
    pub forbidden_assignments: BTreeMap<String, SemVer>,
    pub reason: String,
}

/// A selected package node in the resolved dependency graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedNode {
    pub name: String,
    pub version: SemVer,
    /// Namespace isolation identifier (`pkg_<sanitized_name>_v<major>`) preventing orphan conflicts across major-version splits.
    pub namespace_id: String,
    /// Direct dependency map (dependency package name -> resolved target version).
    pub resolved_deps: BTreeMap<String, SemVer>,
}

/// Audit record for a diamond-dependency node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiamondEntry {
    pub package: String,
    pub dependents: BTreeSet<String>,
    pub resolved_versions: Vec<SemVer>,
    pub namespaces: Vec<String>,
    pub major_split_applied: bool,
}

/// Audit report for diamond-dependency isolation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiamondAuditReport {
    pub diamonds: Vec<DiamondEntry>,
    pub isolated_cleanly: bool,
}

/// Deterministic dependency graph produced by resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedGraph {
    /// Canonical node map keyed by `"{name}@{version}"`.
    pub nodes: BTreeMap<String, ResolvedNode>,
    /// Resolved root dependencies (package name -> version).
    pub root_resolved: BTreeMap<String, SemVer>,
    /// Conflict-backtracking clauses learned during resolution.
    pub learned_clauses: Vec<ConflictClause>,
    /// Diamond-dependency isolation audit report.
    pub diamond_report: DiamondAuditReport,
}

impl ResolvedGraph {
    /// Queries all selected versions of a package in the resolved graph in O(log N + k) via `BTreeMap::range` prefix lookup.
    pub fn versions_for(&self, name: &str) -> Vec<SemVer> {
        let mut prefix = String::with_capacity(name.len() + 1);
        prefix.push_str(name);
        prefix.push('@');
        self.nodes
            .range::<str, _>((
                std::ops::Bound::Included(prefix.as_str()),
                std::ops::Bound::Unbounded,
            ))
            .take_while(|(k, _)| k.starts_with(prefix.as_str()))
            .filter(|(_, n)| n.name == name)
            .map(|(_, n)| n.version.clone())
            .collect()
    }
}

/// Generates the canonical isolation namespace identifier: `pkg_<sanitized_name>_v<major>`.
pub fn canonical_namespace_id(name: &str, major: u64) -> String {
    let mut out = String::with_capacity(name.len() + 26);
    out.push_str("pkg_");
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let _ = write!(out, "_v{major}");
    out
}

/// Internal solver slot: `major_slot = None` in single-version mode, or `Some(major)` under major-version isolation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SlotKey {
    package: String,
    major_slot: Option<u64>,
}

impl SlotKey {
    fn label(&self) -> String {
        match self.major_slot {
            Some(m) => format!("{}#v{m}", self.package),
            None => self.package.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct Assignment {
    slot: SlotKey,
    version: SemVer,
    decision_level: usize,
}

/// Deterministic PubGrub dependency solver with conflict-clause learning/backtracking and diamond-isolation auditing.
#[derive(Debug, Clone)]
pub struct PubGrubResolver {
    policy: ResolutionPolicy,
}

impl PubGrubResolver {
    pub fn new(policy: ResolutionPolicy) -> Self {
        Self { policy }
    }

    pub fn with_default_policy() -> Self {
        Self::new(ResolutionPolicy::default())
    }

    /// Executes deterministic dependency resolution and diamond-isolation verification.
    pub fn resolve(
        &self,
        registry: &PackageRegistry,
        root_deps: &BTreeMap<String, VersionReq>,
    ) -> Result<ResolvedGraph, PkgError> {
        match self.solve_internal(registry, root_deps, false) {
            Ok(mut graph) => {
                let report = self.audit_diamond_isolation(&graph)?;
                graph.diamond_report = report;
                Ok(graph)
            }
            Err(single_err) => {
                if self.policy.allow_major_split.is_empty() {
                    return Err(single_err);
                }
                let mut graph = self.solve_internal(registry, root_deps, true)?;
                let report = self.audit_diamond_isolation(&graph)?;
                graph.diamond_report = report;
                Ok(graph)
            }
        }
    }

    /// Independently audits a resolved graph for diamond-dependency isolation and namespace uniqueness.
    pub fn audit_diamond_isolation(
        &self,
        graph: &ResolvedGraph,
    ) -> Result<DiamondAuditReport, PkgError> {
        let mut versions_by_pkg: BTreeMap<&str, Vec<&SemVer>> = BTreeMap::new();
        let mut namespaces_by_pkg: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut dependents_by_pkg: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut global_namespaces: BTreeSet<&str> = BTreeSet::new();

        for dep_name in graph.root_resolved.keys() {
            dependents_by_pkg
                .entry(dep_name.as_str())
                .or_default()
                .insert("<root>".to_string());
        }

        for node in graph.nodes.values() {
            versions_by_pkg
                .entry(node.name.as_str())
                .or_default()
                .push(&node.version);
            namespaces_by_pkg
                .entry(node.name.as_str())
                .or_default()
                .push(node.namespace_id.as_str());

            if !global_namespaces.insert(node.namespace_id.as_str()) {
                let versions = versions_by_pkg
                    .get(node.name.as_str())
                    .map(|vs| vs.iter().map(|v| (*v).clone()).collect())
                    .unwrap_or_default();
                return Err(PkgError::DiamondIsolationViolation {
                    code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                    package: node.name.clone(),
                    versions,
                    reason: format!("duplicate namespace `{}` detected", node.namespace_id),
                });
            }

            if !node.resolved_deps.is_empty() {
                let node_label = format!("{}@{}", node.name, node.version);
                for dep_name in node.resolved_deps.keys() {
                    dependents_by_pkg
                        .entry(dep_name.as_str())
                        .or_default()
                        .insert(node_label.clone());
                }
            }
        }

        let mut diamonds = Vec::with_capacity(versions_by_pkg.len());
        for (pkg, vers) in &versions_by_pkg {
            if vers.len() > 1 {
                if !self.policy.allow_major_split.contains(*pkg) {
                    return Err(PkgError::DiamondIsolationViolation {
                        code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                        package: (*pkg).to_string(),
                        versions: vers.iter().map(|v| (*v).clone()).collect(),
                        reason: "multiple versions resolved without allow_major_split policy"
                            .to_string(),
                    });
                }
                let mut seen_majors = BTreeSet::new();
                for v in vers {
                    if !seen_majors.insert(v.major) {
                        return Err(PkgError::DiamondIsolationViolation {
                            code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                            package: (*pkg).to_string(),
                            versions: vers.iter().map(|v| (*v).clone()).collect(),
                            reason: format!(
                                "conflicting versions share major version v{}",
                                v.major
                            ),
                        });
                    }
                }
            }

            let dependents = dependents_by_pkg.remove(pkg).unwrap_or_default();
            if dependents.len() >= 2 || vers.len() > 1 {
                let namespaces = namespaces_by_pkg
                    .get(pkg)
                    .map(|ns| ns.iter().map(|s| (*s).to_string()).collect())
                    .unwrap_or_default();
                diamonds.push(DiamondEntry {
                    package: (*pkg).to_string(),
                    dependents,
                    resolved_versions: vers.iter().map(|v| (*v).clone()).collect(),
                    namespaces,
                    major_split_applied: vers.len() > 1,
                });
            }
        }

        Ok(DiamondAuditReport {
            diamonds,
            isolated_cleanly: true,
        })
    }

    fn slot_for_req(
        &self,
        registry: &PackageRegistry,
        dep_name: &str,
        req: &VersionReq,
        enable_major_split: bool,
    ) -> SlotKey {
        if enable_major_split
            && self.policy.allow_major_split.contains(dep_name)
            && !req.is_empty()
            && let Some(ver_map) = registry.version_map(dep_name)
        {
            let mut single_major: Option<u64> = None;
            let mut multiple = false;
            for (v, _) in ver_map.range(req.bound_range()) {
                match single_major {
                    None => single_major = Some(v.major),
                    Some(m) if m != v.major => {
                        multiple = true;
                        break;
                    }
                    Some(_) => {}
                }
            }
            if !multiple && let Some(major) = single_major {
                return SlotKey {
                    package: dep_name.to_string(),
                    major_slot: Some(major),
                };
            }
        }
        SlotKey {
            package: dep_name.to_string(),
            major_slot: None,
        }
    }

    fn solve_internal(
        &self,
        registry: &PackageRegistry,
        root_deps: &BTreeMap<String, VersionReq>,
        enable_major_split: bool,
    ) -> Result<ResolvedGraph, PkgError> {
        let mut assignments: Vec<Assignment> = Vec::with_capacity(root_deps.len());
        let mut assigned_by_slot: BTreeMap<SlotKey, SemVer> = BTreeMap::new();
        let mut assigned_by_label: BTreeMap<String, SemVer> = BTreeMap::new();
        let mut learned_clauses: Vec<ConflictClause> = Vec::new();
        let mut clause_index_by_id: BTreeMap<usize, usize> = BTreeMap::new();
        let mut learned_clause_dedup: BTreeSet<BTreeMap<String, SemVer>> = BTreeSet::new();
        let mut clauses_by_assignment: BTreeMap<String, BTreeMap<SemVer, Vec<usize>>> =
            BTreeMap::new();
        let mut next_clause_id: usize = 1;

        loop {
            // 1. Collect all active constraints from root dependencies and assigned nodes: `slot -> BTreeMap<source_slot_opt, &VersionReq>`.
            let mut active_reqs: BTreeMap<SlotKey, BTreeMap<Option<SlotKey>, &VersionReq>> =
                BTreeMap::new();

            for (dep_name, req) in root_deps {
                let slot = self.slot_for_req(registry, dep_name, req, enable_major_split);
                active_reqs.entry(slot).or_default().insert(None, req);
            }

            for assigned in &assignments {
                if let Some(manifest) =
                    registry.get_manifest(&assigned.slot.package, &assigned.version)
                {
                    for (dep_name, req) in &manifest.dependencies {
                        let dep_slot =
                            self.slot_for_req(registry, dep_name, req, enable_major_split);
                        active_reqs
                            .entry(dep_slot)
                            .or_default()
                            .insert(Some(assigned.slot.clone()), req);
                    }
                }
            }

            // 2. Unit-propagation consistency check: detect conflicts between assigned nodes and newly introduced constraints (O(log A) slot lookup).
            let mut conflict_found: Option<(BTreeMap<String, SemVer>, String)> = None;
            'check_assigned: for assigned in &assignments {
                if let Some(reqs) = active_reqs.get(&assigned.slot) {
                    for (source_opt, req) in reqs {
                        if !req.matches(&assigned.version) {
                            let mut forbidden = BTreeMap::new();
                            forbidden.insert(assigned.slot.label(), assigned.version.clone());
                            let reason = match source_opt {
                                Some(src_slot) => {
                                    if let Some(src_ver) = assigned_by_slot.get(src_slot) {
                                        forbidden.insert(src_slot.label(), src_ver.clone());
                                        format!(
                                            "{}@{} requires {} {}, incompatible with {}@{}",
                                            src_slot.package,
                                            src_ver,
                                            assigned.slot.package,
                                            req,
                                            assigned.slot.package,
                                            assigned.version
                                        )
                                    } else {
                                        format!(
                                            "{} {} incompatible with {}@{}",
                                            assigned.slot.package,
                                            req,
                                            assigned.slot.package,
                                            assigned.version
                                        )
                                    }
                                }
                                None => format!(
                                    "<root> requires {} {}, incompatible with {}@{}",
                                    assigned.slot.package,
                                    req,
                                    assigned.slot.package,
                                    assigned.version
                                ),
                            };
                            conflict_found = Some((forbidden, reason));
                            break 'check_assigned;
                        }
                    }
                }
            }

            if let Some((forbidden, reason)) = conflict_found {
                record_conflict_clause(
                    &mut learned_clauses,
                    &mut clause_index_by_id,
                    &mut learned_clause_dedup,
                    &mut clauses_by_assignment,
                    &mut next_clause_id,
                    &forbidden,
                    &reason,
                );

                if !backjump(
                    &mut assignments,
                    &mut assigned_by_slot,
                    &mut assigned_by_label,
                    &forbidden,
                ) {
                    return Err(PkgError::ResolutionConflict {
                        code: ERR_PKG_CONFLICT.to_string(),
                        explanation: reason,
                        conflict_clauses: learned_clauses,
                    });
                }
                continue;
            }

            // 3. Select the unassigned active slot with the fewest candidates (canonical SlotKey tie-break via BTreeMap order).
            let mut best_undecided: Option<BestUndecided<'_>> = None;

            for (slot, reqs) in &active_reqs {
                if assigned_by_slot.contains_key(slot) {
                    continue;
                }
                let mut combined = VersionReq::any();
                for req in reqs.values() {
                    combined = combined.intersect(req);
                }

                let mut candidates = Vec::new();
                let mut blocking_clause_ids = BTreeSet::new();

                if !combined.is_empty()
                    && let Some(ver_map) = registry.version_map(&slot.package)
                {
                    candidates.reserve(ver_map.len());
                    let slot_label = slot.label();
                    let slot_clauses = clauses_by_assignment.get(slot_label.as_str());
                    for (ver, _) in ver_map.range(combined.bound_range()) {
                        if let Some(m) = slot.major_slot
                            && ver.major != m
                        {
                            continue;
                        }
                        if let Some(by_ver) = slot_clauses
                            && let Some(cid) = find_blocking_clause(
                                slot_label.as_str(),
                                ver,
                                &assigned_by_label,
                                &learned_clauses,
                                by_ver,
                            )
                        {
                            blocking_clause_ids.insert(cid);
                            continue;
                        }
                        candidates.push(ver.clone());
                    }
                }

                let cand_len = candidates.len();
                let is_better = match &best_undecided {
                    None => true,
                    Some(best) => cand_len < best.candidate_count,
                };
                if is_better {
                    if let SelectionStrategy::HighestCompatible = self.policy.strategy {
                        candidates.reverse();
                    }
                    best_undecided = Some(BestUndecided {
                        candidate_count: cand_len,
                        slot,
                        combined_req: combined,
                        candidates,
                        blocking_clause_ids,
                    });
                    if cand_len == 0 {
                        break;
                    }
                }
            }

            let Some(best) = best_undecided else {
                break;
            };
            let target_slot_ref = best.slot;
            let combined_req = best.combined_req;
            let candidates = best.candidates;
            let blocking_clause_ids = best.blocking_clause_ids;
            let target_slot = target_slot_ref.clone();

            if let Some(chosen_ver) = candidates.into_iter().next() {
                let next_level = assignments
                    .last()
                    .map(|a| a.decision_level + 1)
                    .unwrap_or(1);
                assigned_by_slot.insert(target_slot.clone(), chosen_ver.clone());
                assigned_by_label.insert(target_slot.label(), chosen_ver.clone());
                assignments.push(Assignment {
                    slot: target_slot,
                    version: chosen_ver,
                    decision_level: next_level,
                });
                continue;
            }

            // 4. Empty candidate set: synthesize a learned conflict clause from active dependency sources and blocking clauses, then backtrack (O(log N) lookups).
            let mut forbidden: BTreeMap<String, SemVer> = BTreeMap::new();
            if let Some(reqs) = active_reqs.get(&target_slot) {
                for src_slot in reqs.keys().flatten() {
                    if let Some(ver) = assigned_by_slot.get(src_slot) {
                        forbidden.insert(src_slot.label(), ver.clone());
                    }
                }
            }
            let target_label = target_slot.label();
            for cid in blocking_clause_ids {
                if let Some(&clause_idx) = clause_index_by_id.get(&cid)
                    && let Some(clause) = learned_clauses.get(clause_idx)
                {
                    for (k, v) in &clause.forbidden_assignments {
                        if k != &target_label {
                            forbidden.insert(k.clone(), v.clone());
                        }
                    }
                }
            }

            let reason = if combined_req.is_empty() {
                format!(
                    "conflicting version requirements for `{}` intersect to empty set",
                    target_slot.package
                )
            } else {
                format!(
                    "no compatible version of `{}` satisfies `{combined_req}`",
                    target_slot.package
                )
            };

            record_conflict_clause(
                &mut learned_clauses,
                &mut clause_index_by_id,
                &mut learned_clause_dedup,
                &mut clauses_by_assignment,
                &mut next_clause_id,
                &forbidden,
                &reason,
            );

            if forbidden.is_empty()
                || !backjump(
                    &mut assignments,
                    &mut assigned_by_slot,
                    &mut assigned_by_label,
                    &forbidden,
                )
            {
                return Err(PkgError::ResolutionConflict {
                    code: ERR_PKG_CONFLICT.to_string(),
                    explanation: reason,
                    conflict_clauses: learned_clauses,
                });
            }
        }

        // 5. Build the final deterministic `ResolvedGraph` reusing the maintained `assigned_by_slot` index.
        let mut root_resolved = BTreeMap::new();
        for (dep_name, req) in root_deps {
            let slot = self.slot_for_req(registry, dep_name, req, enable_major_split);
            if let Some(ver) = assigned_by_slot.get(&slot) {
                root_resolved.insert(dep_name.clone(), ver.clone());
            }
        }

        let mut nodes = BTreeMap::new();
        for (slot, ver) in &assigned_by_slot {
            let mut resolved_deps = BTreeMap::new();
            if let Some(manifest) = registry.get_manifest(&slot.package, ver) {
                for (dep_name, req) in &manifest.dependencies {
                    let dep_slot = self.slot_for_req(registry, dep_name, req, enable_major_split);
                    if let Some(dep_ver) = assigned_by_slot.get(&dep_slot) {
                        resolved_deps.insert(dep_name.clone(), dep_ver.clone());
                    }
                }
            }
            let key = format!("{}@{}", slot.package, ver);
            nodes.insert(
                key,
                ResolvedNode {
                    name: slot.package.clone(),
                    version: ver.clone(),
                    namespace_id: canonical_namespace_id(&slot.package, ver.major),
                    resolved_deps,
                },
            );
        }

        Ok(ResolvedGraph {
            nodes,
            root_resolved,
            learned_clauses,
            diamond_report: DiamondAuditReport {
                diamonds: Vec::new(),
                isolated_cleanly: true,
            },
        })
    }
}

fn record_conflict_clause(
    learned_clauses: &mut Vec<ConflictClause>,
    clause_index_by_id: &mut BTreeMap<usize, usize>,
    learned_clause_dedup: &mut BTreeSet<BTreeMap<String, SemVer>>,
    clauses_by_assignment: &mut BTreeMap<String, BTreeMap<SemVer, Vec<usize>>>,
    next_clause_id: &mut usize,
    forbidden: &BTreeMap<String, SemVer>,
    reason: &str,
) {
    if learned_clause_dedup.contains(forbidden) {
        return;
    }
    learned_clause_dedup.insert(forbidden.clone());
    let clause_idx = learned_clauses.len();
    let clause_id = *next_clause_id;
    *next_clause_id += 1;
    clause_index_by_id.insert(clause_id, clause_idx);
    for (slot_label, ver) in forbidden {
        clauses_by_assignment
            .entry(slot_label.clone())
            .or_default()
            .entry(ver.clone())
            .or_default()
            .push(clause_idx);
    }
    learned_clauses.push(ConflictClause {
        id: clause_id,
        forbidden_assignments: forbidden.clone(),
        reason: reason.to_string(),
    });
}

fn find_blocking_clause(
    candidate_label: &str,
    candidate_ver: &SemVer,
    assigned_by_label: &BTreeMap<String, SemVer>,
    learned_clauses: &[ConflictClause],
    clauses_for_slot: &BTreeMap<SemVer, Vec<usize>>,
) -> Option<usize> {
    let candidate_clauses = clauses_for_slot.get(candidate_ver)?;

    for &clause_idx in candidate_clauses {
        let Some(clause) = learned_clauses.get(clause_idx) else {
            continue;
        };
        let mut all_matched = true;
        for (slot_label, ver) in &clause.forbidden_assignments {
            if slot_label.as_str() == candidate_label {
                if ver != candidate_ver {
                    all_matched = false;
                    break;
                }
            } else if assigned_by_label.get(slot_label) != Some(ver) {
                all_matched = false;
                break;
            }
        }
        if all_matched {
            return Some(clause.id);
        }
    }
    None
}

fn backjump(
    assignments: &mut Vec<Assignment>,
    assigned_by_slot: &mut BTreeMap<SlotKey, SemVer>,
    assigned_by_label: &mut BTreeMap<String, SemVer>,
    forbidden: &BTreeMap<String, SemVer>,
) -> bool {
    let target_idx = assignments.iter().enumerate().rev().find_map(|(idx, a)| {
        let label = a.slot.label();
        match forbidden.get(&label) {
            Some(v) if *v == a.version => Some(idx),
            _ => None,
        }
    });

    match target_idx {
        Some(idx) => {
            while assignments.len() > idx {
                if let Some(removed) = assignments.pop() {
                    assigned_by_slot.remove(&removed.slot);
                    assigned_by_label.remove(&removed.slot.label());
                }
            }
            true
        }
        None => false,
    }
}

// ============================================================================
// 3. `GiftLockV2`: deterministic canonical `gift.lock` v2 serialization, deserialization, and digest lock verification.
// ============================================================================

/// Computes a hex-encoded BLAKE3 digest with a domain-separation prefix.
pub fn compute_domain_blake3(domain: &[u8], payload: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(payload);
    hasher.finalize().to_hex().to_string()
}

/// Computes a deterministic POSIX-canonical BLAKE3 digest over a source tree aggregated in lexicographical path order.
pub fn compute_source_tree_blake3(files: &BTreeMap<String, Vec<u8>>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(TREE_DIGEST_DOMAIN);
    for (path, bytes) in files {
        hasher.update(&(path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    hasher.finalize().to_hex().to_string()
}

/// Computes a deterministic BLAKE3 digest over a package capability zone and permitted effect set.
pub fn compute_effect_budget_blake3(
    zone: CapabilityZone,
    allowed_effects: &BTreeSet<String>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(BUDGET_DIGEST_DOMAIN);
    hasher.update(zone.as_str().as_bytes());
    hasher.update(b"\0");
    for eff in allowed_effects {
        hasher.update(&(eff.len() as u64).to_le_bytes());
        hasher.update(eff.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

fn is_valid_blake3_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Locked package entry containing the BLAKE3 digest triple (source tree, interface, and capability budget).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedPackage {
    pub name: String,
    pub version: SemVer,
    pub namespace_id: String,
    pub source_tree_blake3: String,
    pub gfi1_iface_blake3: String,
    pub effect_budget_blake3: String,
    pub dependencies: BTreeMap<String, String>,
}

impl LockedPackage {
    pub fn canonical_key(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }
}

/// Live package digest snapshot used to detect lockfile drift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageDigestSnapshot {
    pub source_tree_blake3: String,
    pub gfi1_iface_blake3: String,
    pub effect_budget_blake3: String,
}

/// Deterministic canonical `gift.lock` v2 lockfile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftLockV2 {
    pub version: u32,
    pub sysroot_blake3: String,
    pub packages: BTreeMap<String, LockedPackage>,
    pub lockfile_blake3: String,
}

impl GiftLockV2 {
    /// Builds a `gift.lock` v2 lockfile in canonical lexicographical order and computes its overall integrity digest.
    pub fn new(sysroot_blake3: impl Into<String>, packages: Vec<LockedPackage>) -> Self {
        let mut map = BTreeMap::new();
        for pkg in packages {
            map.insert(pkg.canonical_key(), pkg);
        }
        let mut lock = Self {
            version: GIFT_LOCK_V2_VERSION,
            sysroot_blake3: sysroot_blake3.into(),
            packages: map,
            lockfile_blake3: String::new(),
        };
        lock.lockfile_blake3 = lock.compute_lockfile_blake3();
        lock
    }

    /// Constructs a `gift.lock` v2 lockfile directly from a resolved graph and package registry.
    pub fn from_resolved_graph(
        sysroot_blake3: impl Into<String>,
        graph: &ResolvedGraph,
        registry: &PackageRegistry,
    ) -> Self {
        let mut locked = Vec::with_capacity(graph.nodes.len());
        for node in graph.nodes.values() {
            let (src_hash, gfi1_hash, budget_hash) =
                match registry.get_manifest(&node.name, &node.version) {
                    Some(m) => (
                        m.source_tree_blake3.clone(),
                        m.gfi1_iface_blake3.clone(),
                        m.effect_budget_blake3.clone(),
                    ),
                    None => {
                        let seed = format!("{}@{}", node.name, node.version);
                        (
                            compute_domain_blake3(TREE_DIGEST_DOMAIN, seed.as_bytes()),
                            compute_domain_blake3(GFI1_DIGEST_DOMAIN, seed.as_bytes()),
                            compute_domain_blake3(BUDGET_DIGEST_DOMAIN, seed.as_bytes()),
                        )
                    }
                };
            let dependencies = node
                .resolved_deps
                .iter()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect();
            locked.push(LockedPackage {
                name: node.name.clone(),
                version: node.version.clone(),
                namespace_id: node.namespace_id.clone(),
                source_tree_blake3: src_hash,
                gfi1_iface_blake3: gfi1_hash,
                effect_budget_blake3: budget_hash,
                dependencies,
            });
        }
        Self::new(sysroot_blake3, locked)
    }

    /// Computes the domain-separated BLAKE3 integrity digest over the canonical payload (excluding `lockfile_blake3` itself).
    pub fn compute_lockfile_blake3(&self) -> String {
        let body = self.canonical_body();
        compute_domain_blake3(LOCK_DIGEST_DOMAIN, body.as_bytes())
    }

    fn write_locked_packages(&self, out: &mut String) {
        for pkg in self.packages.values() {
            out.push_str("\n[[package]]\nname = \"");
            write_escaped_lock_str(out, &pkg.name);
            let _ = write!(out, "\"\nversion = \"{}\"\nnamespace_id = \"", pkg.version);
            write_escaped_lock_str(out, &pkg.namespace_id);
            out.push_str("\"\nsource_tree_blake3 = \"");
            write_escaped_lock_str(out, &pkg.source_tree_blake3);
            out.push_str("\"\ngfi1_iface_blake3 = \"");
            write_escaped_lock_str(out, &pkg.gfi1_iface_blake3);
            out.push_str("\"\neffect_budget_blake3 = \"");
            write_escaped_lock_str(out, &pkg.effect_budget_blake3);
            out.push_str("\"\ndependencies = [");
            for (idx, (k, v)) in pkg.dependencies.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push('"');
                write_escaped_lock_str(out, k);
                out.push('=');
                write_escaped_lock_str(out, v);
                out.push('"');
            }
            out.push_str("]\n");
        }
    }

    fn canonical_body(&self) -> String {
        let mut out = String::with_capacity(192 + self.packages.len().saturating_mul(384));
        let _ = writeln!(out, "version = {}", self.version);
        out.push_str("sysroot_blake3 = \"");
        write_escaped_lock_str(&mut out, &self.sysroot_blake3);
        out.push_str("\"\n");
        self.write_locked_packages(&mut out);
        out
    }

    /// Serializes into deterministic canonical `gift.lock` v2 text.
    pub fn to_canonical_string(&self) -> String {
        let mut out = String::with_capacity(320 + self.packages.len().saturating_mul(384));
        out.push_str("# gift.lock v2 - canonical deterministic lockfile\n");
        let _ = writeln!(out, "version = {}", self.version);
        out.push_str("sysroot_blake3 = \"");
        write_escaped_lock_str(&mut out, &self.sysroot_blake3);
        out.push_str("\"\nlockfile_blake3 = \"");
        write_escaped_lock_str(&mut out, &self.lockfile_blake3);
        out.push_str("\"\n");
        self.write_locked_packages(&mut out);
        out
    }

    /// Strictly deserializes `gift.lock` v2 and validates its protocol version and integrity digest.
    pub fn from_canonical_str(input: &str) -> Result<Self, PkgError> {
        let mut version: Option<u32> = None;
        let mut sysroot_blake3: Option<String> = None;
        let mut lockfile_blake3: Option<String> = None;
        let mut packages: BTreeMap<String, LockedPackage> = BTreeMap::new();

        let mut in_package = false;
        let mut cur_name: Option<String> = None;
        let mut cur_version: Option<SemVer> = None;
        let mut cur_ns: Option<String> = None;
        let mut cur_src: Option<String> = None;
        let mut cur_gfi1: Option<String> = None;
        let mut cur_budget: Option<String> = None;
        let mut cur_deps: Option<BTreeMap<String, String>> = None;

        let flush_package = |line_no: usize,
                             packages: &mut BTreeMap<String, LockedPackage>,
                             cur_name: &mut Option<String>,
                             cur_version: &mut Option<SemVer>,
                             cur_ns: &mut Option<String>,
                             cur_src: &mut Option<String>,
                             cur_gfi1: &mut Option<String>,
                             cur_budget: &mut Option<String>,
                             cur_deps: &mut Option<BTreeMap<String, String>>|
         -> Result<(), PkgError> {
            let name = cur_name.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `name` in [[package]]".to_string(),
            })?;
            let ver = cur_version.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `version` in [[package]]".to_string(),
            })?;
            let namespace_id = cur_ns.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `namespace_id` in [[package]]".to_string(),
            })?;
            let source_tree_blake3 = cur_src.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `source_tree_blake3` in [[package]]".to_string(),
            })?;
            let gfi1_iface_blake3 = cur_gfi1.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `gfi1_iface_blake3` in [[package]]".to_string(),
            })?;
            let effect_budget_blake3 = cur_budget.take().ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: "missing `effect_budget_blake3` in [[package]]".to_string(),
            })?;
            let dependencies = cur_deps.take().unwrap_or_default();

            let pkg = LockedPackage {
                name,
                version: ver,
                namespace_id,
                source_tree_blake3,
                gfi1_iface_blake3,
                effect_budget_blake3,
                dependencies,
            };
            let key = pkg.canonical_key();
            if packages.insert(key.clone(), pkg).is_some() {
                return Err(PkgError::LockfileParseError {
                    line: line_no,
                    reason: format!("duplicate locked package `{key}`"),
                });
            }
            Ok(())
        };

        for (idx, raw_line) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "[[package]]" {
                if in_package {
                    flush_package(
                        line_no,
                        &mut packages,
                        &mut cur_name,
                        &mut cur_version,
                        &mut cur_ns,
                        &mut cur_src,
                        &mut cur_gfi1,
                        &mut cur_budget,
                        &mut cur_deps,
                    )?;
                }
                in_package = true;
                continue;
            }

            let (key, val) = line.split_once('=').ok_or(PkgError::LockfileParseError {
                line: line_no,
                reason: format!("expected `key = value`, got `{line}`"),
            })?;
            let key = key.trim();
            let val = val.trim();

            if !in_package {
                match key {
                    "version" => {
                        let parsed =
                            val.parse::<u32>()
                                .map_err(|_| PkgError::LockfileParseError {
                                    line: line_no,
                                    reason: format!("invalid integer version `{val}`"),
                                })?;
                        version = Some(parsed);
                    }
                    "sysroot_blake3" => {
                        sysroot_blake3 = Some(parse_quoted_str(val, line_no)?);
                    }
                    "lockfile_blake3" => {
                        lockfile_blake3 = Some(parse_quoted_str(val, line_no)?);
                    }
                    other => {
                        return Err(PkgError::LockfileParseError {
                            line: line_no,
                            reason: format!("unknown top-level key `{other}`"),
                        });
                    }
                }
            } else {
                match key {
                    "name" => cur_name = Some(parse_quoted_str(val, line_no)?),
                    "version" => {
                        let s = parse_quoted_str(val, line_no)?;
                        cur_version = Some(SemVer::parse(&s)?);
                    }
                    "namespace_id" => cur_ns = Some(parse_quoted_str(val, line_no)?),
                    "source_tree_blake3" => cur_src = Some(parse_quoted_str(val, line_no)?),
                    "gfi1_iface_blake3" => cur_gfi1 = Some(parse_quoted_str(val, line_no)?),
                    "effect_budget_blake3" => cur_budget = Some(parse_quoted_str(val, line_no)?),
                    "dependencies" => {
                        cur_deps = Some(parse_deps_array(val, line_no)?);
                    }
                    other => {
                        return Err(PkgError::LockfileParseError {
                            line: line_no,
                            reason: format!("unknown package key `{other}`"),
                        });
                    }
                }
            }
        }

        if in_package {
            flush_package(
                input.lines().count(),
                &mut packages,
                &mut cur_name,
                &mut cur_version,
                &mut cur_ns,
                &mut cur_src,
                &mut cur_gfi1,
                &mut cur_budget,
                &mut cur_deps,
            )?;
        }

        let version = version.ok_or(PkgError::LockfileParseError {
            line: 1,
            reason: "missing `version` header".to_string(),
        })?;
        if version != GIFT_LOCK_V2_VERSION {
            return Err(PkgError::LockfileVersionUnsupported {
                expected: GIFT_LOCK_V2_VERSION,
                actual: version,
            });
        }
        let sysroot_blake3 = sysroot_blake3.ok_or(PkgError::LockfileParseError {
            line: 1,
            reason: "missing `sysroot_blake3` header".to_string(),
        })?;
        let lockfile_blake3 = lockfile_blake3.ok_or(PkgError::LockfileParseError {
            line: 1,
            reason: "missing `lockfile_blake3` header".to_string(),
        })?;

        let lock = Self {
            version,
            sysroot_blake3,
            packages,
            lockfile_blake3,
        };
        lock.verify_integrity()?;
        Ok(lock)
    }

    /// Verifies lockfile protocol version, digest formatting, and overall `lockfile_blake3` integrity.
    pub fn verify_integrity(&self) -> Result<(), PkgError> {
        if self.version != GIFT_LOCK_V2_VERSION {
            return Err(PkgError::LockfileVersionUnsupported {
                expected: GIFT_LOCK_V2_VERSION,
                actual: self.version,
            });
        }
        if !is_valid_blake3_hex(&self.sysroot_blake3) {
            return Err(PkgError::LockfileDigestDrift {
                code: ERR_LOCK_DRIFT.to_string(),
                package: "<sysroot>".to_string(),
                field: "sysroot_blake3".to_string(),
                expected: "64 lowercase hex chars".to_string(),
                actual: self.sysroot_blake3.clone(),
            });
        }
        for (key, pkg) in &self.packages {
            if !is_valid_blake3_hex(&pkg.source_tree_blake3) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "source_tree_blake3".to_string(),
                    expected: "64 lowercase hex chars".to_string(),
                    actual: pkg.source_tree_blake3.clone(),
                });
            }
            if !is_valid_blake3_hex(&pkg.gfi1_iface_blake3) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "gfi1_iface_blake3".to_string(),
                    expected: "64 lowercase hex chars".to_string(),
                    actual: pkg.gfi1_iface_blake3.clone(),
                });
            }
            if !is_valid_blake3_hex(&pkg.effect_budget_blake3) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_BUDGET_DRIFT.to_string(),
                    package: key.clone(),
                    field: "effect_budget_blake3".to_string(),
                    expected: "64 lowercase hex chars".to_string(),
                    actual: pkg.effect_budget_blake3.clone(),
                });
            }
        }

        let recomputed = self.compute_lockfile_blake3();
        if recomputed != self.lockfile_blake3 {
            return Err(PkgError::LockfileIntegrityMismatch {
                code: ERR_LOCK_DRIFT.to_string(),
                expected: self.lockfile_blake3.clone(),
                actual: recomputed,
            });
        }
        Ok(())
    }

    /// Verifies that live digest triples for all workspace packages exactly match `gift.lock` v2 (fail-closed).
    pub fn verify_package_digests(
        &self,
        actual_snapshots: &BTreeMap<String, PackageDigestSnapshot>,
    ) -> Result<(), PkgError> {
        self.verify_integrity()?;

        for (key, locked) in &self.packages {
            let actual =
                actual_snapshots
                    .get(key)
                    .ok_or_else(|| PkgError::LockfileDigestDrift {
                        code: ERR_LOCK_DRIFT.to_string(),
                        package: key.clone(),
                        field: "presence".to_string(),
                        expected: "present".to_string(),
                        actual: "missing".to_string(),
                    })?;

            if actual.source_tree_blake3 != locked.source_tree_blake3 {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "source_tree_blake3".to_string(),
                    expected: locked.source_tree_blake3.clone(),
                    actual: actual.source_tree_blake3.clone(),
                });
            }
            if actual.gfi1_iface_blake3 != locked.gfi1_iface_blake3 {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: key.clone(),
                    field: "gfi1_iface_blake3".to_string(),
                    expected: locked.gfi1_iface_blake3.clone(),
                    actual: actual.gfi1_iface_blake3.clone(),
                });
            }
            if actual.effect_budget_blake3 != locked.effect_budget_blake3 {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_BUDGET_DRIFT.to_string(),
                    package: key.clone(),
                    field: "effect_budget_blake3".to_string(),
                    expected: locked.effect_budget_blake3.clone(),
                    actual: actual.effect_budget_blake3.clone(),
                });
            }
        }

        for extra_key in actual_snapshots.keys() {
            if !self.packages.contains_key(extra_key) {
                return Err(PkgError::LockfileDigestDrift {
                    code: ERR_LOCK_DRIFT.to_string(),
                    package: extra_key.clone(),
                    field: "presence".to_string(),
                    expected: "absent".to_string(),
                    actual: "unexpected package".to_string(),
                });
            }
        }

        Ok(())
    }
}

fn write_escaped_lock_str(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
}

fn parse_quoted_str(raw: &str, line: usize) -> Result<String, PkgError> {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| PkgError::LockfileParseError {
            line,
            reason: format!("expected quoted string, got `{raw}`"),
        })?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    return Err(PkgError::LockfileParseError {
                        line,
                        reason: format!("unsupported escape `\\{other}`"),
                    });
                }
                None => {
                    return Err(PkgError::LockfileParseError {
                        line,
                        reason: "trailing backslash in string".to_string(),
                    });
                }
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_deps_array(raw: &str, line: usize) -> Result<BTreeMap<String, String>, PkgError> {
    let inner = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| PkgError::LockfileParseError {
            line,
            reason: format!("expected array `[...]`, got `{raw}`"),
        })?
        .trim();
    let mut deps = BTreeMap::new();
    if inner.is_empty() {
        return Ok(deps);
    }
    for item in inner.split(',') {
        let entry = parse_quoted_str(item.trim(), line)?;
        let (k, v) = entry.split_once('=').ok_or(PkgError::LockfileParseError {
            line,
            reason: format!("invalid dependency entry `{entry}`, expected `name=version`"),
        })?;
        deps.insert(k.to_string(), v.to_string());
    }
    Ok(deps)
}

// ============================================================================
// 4. `ZeroRceBuildSandbox`: build-time static capability budget auditor.
// ============================================================================

/// Capability isolation zone tier (`ZoneA` strict pure core < `ZoneB` standard application < `ZoneC` host boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CapabilityZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

impl CapabilityZone {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ZoneA => "A",
            Self::ZoneB => "B",
            Self::ZoneC => "C",
        }
    }
}

/// Build-time static capability budget contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildCapabilityBudget {
    pub max_zone: CapabilityZone,
    pub allowed_effects: BTreeSet<String>,
    pub allow_build_scripts: bool,
    pub allow_network: bool,
    pub allow_subprocess: bool,
    pub allow_proc_macro: bool,
    pub allow_ffi: bool,
}

impl BuildCapabilityBudget {
    /// Default zero-RCE budget: forbids arbitrary `build.rs`, network downloads, subprocess execution, proc-macros, and FFI.
    pub fn zero_rce_default() -> Self {
        Self {
            max_zone: CapabilityZone::ZoneB,
            allowed_effects: BTreeSet::new(),
            allow_build_scripts: false,
            allow_network: false,
            allow_subprocess: false,
            allow_proc_macro: false,
            allow_ffi: false,
        }
    }
}

/// Static build-time input snapshot for a package under audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageBuildInput {
    pub package_name: String,
    pub is_root: bool,
    pub requested_zone: CapabilityZone,
    pub requested_effects: BTreeSet<String>,
    /// Relative POSIX path -> text contents.
    pub files: BTreeMap<String, String>,
    pub symlinks: Vec<String>,
    pub hooks: Vec<String>,
    pub uses_proc_macro: bool,
    pub uses_ffi: bool,
    pub requested_network_urls: Vec<String>,
    pub requested_subprocesses: Vec<String>,
}

impl PackageBuildInput {
    /// Constructs a minimal audit input for a pure `.gift` package.
    pub fn pure_gift(package_name: impl Into<String>, files: BTreeMap<String, String>) -> Self {
        Self {
            package_name: package_name.into(),
            is_root: false,
            requested_zone: CapabilityZone::ZoneA,
            requested_effects: BTreeSet::new(),
            files,
            symlinks: Vec::new(),
            hooks: Vec::new(),
            uses_proc_macro: false,
            uses_ffi: false,
            requested_network_urls: Vec::new(),
            requested_subprocesses: Vec::new(),
        }
    }
}

/// Violation category for the zero-RCE build sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RceViolationKind {
    BuildScriptForbidden,
    NetworkAccessForbidden,
    SubprocessEscapeForbidden,
    ProcMacroForbidden,
    NonGiftPayloadForbidden,
    SymlinkForbidden,
    InstallHookForbidden,
    TransitiveFfiForbidden,
    EffectBudgetExceeded,
    ZoneEscalationForbidden,
    PathTraversalForbidden,
}

/// Single `E-PKG-RCE-FORBIDDEN` static audit violation diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RceViolation {
    pub code: String,
    pub package: String,
    pub rule: RceViolationKind,
    pub detail: String,
    pub location: Option<String>,
}

/// Pass report from the zero-RCE build sandbox audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxAuditReport {
    pub package: String,
    pub passed: bool,
    pub violations: Vec<RceViolation>,
    pub effective_budget_blake3: String,
}

/// Zero-RCE build-time static capability budget auditor.
#[derive(Debug, Clone)]
pub struct ZeroRceBuildSandbox {
    budget: BuildCapabilityBudget,
    /// Set of forbidden non-Gift payload file extensions (O(log E) lookup).
    banned_extensions: BTreeSet<&'static str>,
}

const BANNED_EXTENSIONS: &[&str] = &[
    ".rs", ".c", ".cc", ".cpp", ".h", ".hpp", ".sh", ".bash", ".zsh", ".bat", ".ps1", ".py", ".js",
    ".ts", ".so", ".dylib", ".dll", ".exe", ".wasm",
];

const NETWORK_ESCAPE_TOKENS: &[&str] = &[
    "std::net",
    "TcpStream",
    "UdpSocket",
    "reqwest::",
    "curl ",
    "wget ",
    "net.download(",
    "http_get(",
];

const SUBPROCESS_ESCAPE_TOKENS: &[&str] = &[
    "std::process",
    "Command::new",
    "process.spawn",
    "exec_shell(",
    "/bin/sh",
    "/bin/bash",
    "cmd.exe",
];

impl ZeroRceBuildSandbox {
    /// Initializes the auditor with the default zero-RCE static capability budget.
    pub fn new() -> Self {
        Self {
            budget: BuildCapabilityBudget::zero_rce_default(),
            banned_extensions: BANNED_EXTENSIONS.iter().copied().collect(),
        }
    }

    /// Initializes with a custom budget (`build.rs`, network, subprocess, and proc-macros remain forcibly forbidden).
    pub fn with_budget(mut budget: BuildCapabilityBudget) -> Self {
        budget.allow_build_scripts = false;
        budget.allow_network = false;
        budget.allow_subprocess = false;
        budget.allow_proc_macro = false;
        Self {
            budget,
            banned_extensions: BANNED_EXTENSIONS.iter().copied().collect(),
        }
    }

    pub fn budget(&self) -> &BuildCapabilityBudget {
        &self.budget
    }

    /// Monotone transitive attenuation: `B_eff(U -> V) = B_parent(U) ∩ B_declared(U -> V)`, preventing transitive privilege escalation.
    pub fn attenuate(
        &self,
        edge_zone: CapabilityZone,
        edge_allowed_effects: &BTreeSet<String>,
    ) -> Self {
        let attenuated_effects: BTreeSet<String> = self
            .budget
            .allowed_effects
            .intersection(edge_allowed_effects)
            .cloned()
            .collect();
        Self {
            budget: BuildCapabilityBudget {
                max_zone: self.budget.max_zone.min(edge_zone),
                allowed_effects: attenuated_effects,
                allow_build_scripts: false,
                allow_network: false,
                allow_subprocess: false,
                allow_proc_macro: false,
                allow_ffi: false,
            },
            banned_extensions: self.banned_extensions.clone(),
        }
    }

    /// Runs a full fail-closed zero-RCE and static capability budget audit on the target package.
    pub fn audit(&self, input: &PackageBuildInput) -> Result<SandboxAuditReport, PkgError> {
        let mut violations = Vec::new();
        let pkg = &input.package_name;

        let push_violation = |violations: &mut Vec<RceViolation>,
                              rule: RceViolationKind,
                              detail: String,
                              location: Option<String>| {
            violations.push(RceViolation {
                code: ERR_PKG_RCE_FORBIDDEN.to_string(),
                package: pkg.clone(),
                rule,
                detail,
                location,
            });
        };

        // 1. Symlinks forbidden.
        for link in &input.symlinks {
            push_violation(
                &mut violations,
                RceViolationKind::SymlinkForbidden,
                format!("symlink `{link}` is forbidden in package archive"),
                Some(link.clone()),
            );
        }

        // 2. Install/prebuild hooks forbidden.
        for hook in &input.hooks {
            push_violation(
                &mut violations,
                RceViolationKind::InstallHookForbidden,
                format!("build/install hook `{hook}` is forbidden"),
                Some(hook.clone()),
            );
        }

        // 3. Proc-macros forbidden.
        if input.uses_proc_macro && !self.budget.allow_proc_macro {
            push_violation(
                &mut violations,
                RceViolationKind::ProcMacroForbidden,
                "proc-macro execution during build is forbidden".to_string(),
                None,
            );
        }

        // 4. Explicit network download requests forbidden.
        if !self.budget.allow_network {
            for url in &input.requested_network_urls {
                push_violation(
                    &mut violations,
                    RceViolationKind::NetworkAccessForbidden,
                    format!("build-time network download `{url}` is forbidden"),
                    Some(url.clone()),
                );
            }
        }

        // 5. Explicit subprocess execution requests forbidden.
        if !self.budget.allow_subprocess {
            for cmd in &input.requested_subprocesses {
                push_violation(
                    &mut violations,
                    RceViolationKind::SubprocessEscapeForbidden,
                    format!("build-time subprocess execution `{cmd}` is forbidden"),
                    Some(cmd.clone()),
                );
            }
        }

        // 6. Transitive dependency FFI forbidden.
        if input.uses_ffi && (!input.is_root || !self.budget.allow_ffi) {
            push_violation(
                &mut violations,
                RceViolationKind::TransitiveFfiForbidden,
                "FFI is forbidden for non-root or unauthorized packages".to_string(),
                None,
            );
        }

        // 7. Zone tier and effect budget checks.
        if input.requested_zone > self.budget.max_zone {
            push_violation(
                &mut violations,
                RceViolationKind::ZoneEscalationForbidden,
                format!(
                    "requested Zone {} exceeds allowed max Zone {}",
                    input.requested_zone.as_str(),
                    self.budget.max_zone.as_str()
                ),
                None,
            );
        }

        for eff in &input.requested_effects {
            if !self.budget.allowed_effects.contains(eff) {
                push_violation(
                    &mut violations,
                    RceViolationKind::EffectBudgetExceeded,
                    format!("effect `{eff}` exceeds static capability budget"),
                    None,
                );
            }
        }

        // 8. Archive path safety, `build.rs`, non-Gift payloads, and static source escape scan.
        for (rel_path, content) in &input.files {
            if rel_path.starts_with('/')
                || rel_path.starts_with('\\')
                || rel_path.split('/').any(|seg| seg == "..")
                || rel_path.contains('\\')
            {
                push_violation(
                    &mut violations,
                    RceViolationKind::PathTraversalForbidden,
                    format!("invalid or traversal archive path `{rel_path}`"),
                    Some(rel_path.clone()),
                );
                continue;
            }

            let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
            if file_name.eq_ignore_ascii_case("build.rs") && !self.budget.allow_build_scripts {
                push_violation(
                    &mut violations,
                    RceViolationKind::BuildScriptForbidden,
                    format!("arbitrary build script `{rel_path}` is forbidden"),
                    Some(rel_path.clone()),
                );
            } else {
                let lower_name = file_name.to_ascii_lowercase();
                if lower_name
                    .rfind('.')
                    .and_then(|dot_idx| lower_name.get(dot_idx..))
                    .is_some_and(|ext| self.banned_extensions.contains(ext))
                {
                    push_violation(
                        &mut violations,
                        RceViolationKind::NonGiftPayloadForbidden,
                        format!("non-Gift executable/native payload `{rel_path}` is forbidden"),
                        Some(rel_path.clone()),
                    );
                }
            }

            if !self.budget.allow_network {
                for token in NETWORK_ESCAPE_TOKENS {
                    if content.contains(token) {
                        push_violation(
                            &mut violations,
                            RceViolationKind::NetworkAccessForbidden,
                            format!(
                                "forbidden build-time network primitive `{token}` in `{rel_path}`"
                            ),
                            Some(rel_path.clone()),
                        );
                        break;
                    }
                }
            }

            if !self.budget.allow_subprocess {
                for token in SUBPROCESS_ESCAPE_TOKENS {
                    if content.contains(token) {
                        push_violation(
                            &mut violations,
                            RceViolationKind::SubprocessEscapeForbidden,
                            format!(
                                "forbidden subprocess execution primitive `{token}` in `{rel_path}`"
                            ),
                            Some(rel_path.clone()),
                        );
                        break;
                    }
                }
            }
        }

        if !violations.is_empty() {
            return Err(PkgError::RceForbidden {
                code: ERR_PKG_RCE_FORBIDDEN.to_string(),
                violations,
            });
        }

        let effective_budget_blake3 =
            compute_effect_budget_blake3(input.requested_zone, &input.requested_effects);

        Ok(SandboxAuditReport {
            package: input.package_name.clone(),
            passed: true,
            violations: Vec::new(),
            effective_budget_blake3,
        })
    }
}

impl Default for ZeroRceBuildSandbox {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// 5. Unit tests.
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn deps(pairs: &[(&str, &str)]) -> BTreeMap<String, VersionReq> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), VersionReq::parse(v).expect("valid req")))
            .collect()
    }

    #[test]
    fn semver_parsing_ordering_and_req_intersection() {
        let v1_alpha = SemVer::parse("1.2.3-alpha.1+build.42").unwrap();
        let v1_alpha2 = SemVer::parse("1.2.3-alpha.2").unwrap();
        let v1_stable = SemVer::parse("1.2.3").unwrap();
        assert!(v1_alpha < v1_alpha2);
        assert!(v1_alpha2 < v1_stable);
        assert!(SemVer::parse("01.2.3").is_err());

        let r1 = VersionReq::parse("^1.2.0").unwrap();
        let r2 = VersionReq::parse(">=1.4.0, <1.8.0").unwrap();
        let inter = r1.intersect(&r2);
        assert!(!inter.is_empty());
        assert!(inter.matches(&SemVer::new(1, 4, 0)));
        assert!(inter.matches(&SemVer::new(1, 7, 9)));
        assert!(!inter.matches(&SemVer::new(1, 3, 9)));
        assert!(!inter.matches(&SemVer::new(1, 8, 0)));

        let disjoint = VersionReq::parse("^1.0.0")
            .unwrap()
            .intersect(&VersionReq::parse("^2.0.0").unwrap());
        assert!(disjoint.is_empty());
        assert!(!disjoint.matches(&SemVer::new(1, 5, 0)));
    }

    #[test]
    fn pubgrub_backtracks_on_conflict_clause_and_finds_solution() {
        let mut reg = PackageRegistry::new();
        // A 2.0.0 depends on B ^2.0.0; A 1.0.0 depends on B ^1.0.0.
        reg.add_package(PackageManifest::new(
            "alpha",
            SemVer::new(2, 0, 0),
            deps(&[("beta", "^2.0.0")]),
        ));
        reg.add_package(PackageManifest::new(
            "alpha",
            SemVer::new(1, 0, 0),
            deps(&[("beta", "^1.0.0")]),
        ));
        // Both C 1.0.0 and 1.1.0 depend on B ^1.0.0.
        reg.add_package(PackageManifest::new(
            "gamma",
            SemVer::new(1, 0, 0),
            deps(&[("beta", "^1.0.0")]),
        ));
        reg.add_package(PackageManifest::new(
            "gamma",
            SemVer::new(1, 1, 0),
            deps(&[("beta", "^1.0.0")]),
        ));
        reg.add_package(PackageManifest::new(
            "beta",
            SemVer::new(1, 0, 0),
            deps(&[]),
        ));
        reg.add_package(PackageManifest::new(
            "beta",
            SemVer::new(2, 0, 0),
            deps(&[]),
        ));

        let resolver = PubGrubResolver::with_default_policy();
        let root = deps(&[("alpha", ">=1.0.0"), ("gamma", ">=1.0.0")]);
        let graph = resolver
            .resolve(&reg, &root)
            .expect("should backtrack and solve");

        assert_eq!(graph.versions_for("alpha"), vec![SemVer::new(1, 0, 0)]);
        assert_eq!(graph.versions_for("beta"), vec![SemVer::new(1, 0, 0)]);
        assert_eq!(graph.versions_for("gamma"), vec![SemVer::new(1, 1, 0)]);
        assert!(!graph.learned_clauses.is_empty());
    }

    #[test]
    fn pubgrub_reports_conflict_when_unsatisfiable() {
        let mut reg = PackageRegistry::new();
        reg.add_package(PackageManifest::new(
            "alpha",
            SemVer::new(1, 0, 0),
            deps(&[("shared", "^1.0.0")]),
        ));
        reg.add_package(PackageManifest::new(
            "beta",
            SemVer::new(1, 0, 0),
            deps(&[("shared", "^2.0.0")]),
        ));
        reg.add_package(PackageManifest::new(
            "shared",
            SemVer::new(1, 0, 0),
            deps(&[]),
        ));
        reg.add_package(PackageManifest::new(
            "shared",
            SemVer::new(2, 0, 0),
            deps(&[]),
        ));

        let resolver = PubGrubResolver::with_default_policy();
        let root = deps(&[("alpha", "^1.0.0"), ("beta", "^1.0.0")]);
        let err = resolver.resolve(&reg, &root).expect_err("must conflict");
        assert_eq!(err.code(), ERR_PKG_CONFLICT);
    }

    #[test]
    fn diamond_dependency_converges_and_major_split_isolates_namespaces() {
        let mut reg = PackageRegistry::new();
        // 1. Convergent diamond: left -> core ^1.0, right -> core ^1.2 => converges to core 1.2.0.
        reg.add_package(PackageManifest::new(
            "left",
            SemVer::new(1, 0, 0),
            deps(&[("core", "^1.0.0")]),
        ));
        reg.add_package(PackageManifest::new(
            "right",
            SemVer::new(1, 0, 0),
            deps(&[("core", "^1.2.0")]),
        ));
        reg.add_package(PackageManifest::new(
            "core",
            SemVer::new(1, 0, 0),
            deps(&[]),
        ));
        reg.add_package(PackageManifest::new(
            "core",
            SemVer::new(1, 2, 0),
            deps(&[]),
        ));
        reg.add_package(PackageManifest::new(
            "core",
            SemVer::new(2, 0, 0),
            deps(&[]),
        ));

        let resolver = PubGrubResolver::with_default_policy();
        let converged = resolver
            .resolve(&reg, &deps(&[("left", "^1.0.0"), ("right", "^1.0.0")]))
            .expect("convergent diamond should succeed");
        assert_eq!(converged.versions_for("core"), vec![SemVer::new(1, 2, 0)]);
        assert!(converged.diamond_report.isolated_cleanly);
        assert_eq!(converged.diamond_report.diamonds.len(), 1);
        assert!(!converged.diamond_report.diamonds[0].major_split_applied);

        // 2. Cross-major diamond: right_v2 -> core ^2.0, isolated by namespace when `allow_major_split` is granted.
        reg.add_package(PackageManifest::new(
            "right_v2",
            SemVer::new(1, 0, 0),
            deps(&[("core", "^2.0.0")]),
        ));
        let mut policy = ResolutionPolicy::default();
        policy.allow_major_split.insert("core".to_string());
        let split_resolver = PubGrubResolver::new(policy);

        let split_graph = split_resolver
            .resolve(&reg, &deps(&[("left", "^1.0.0"), ("right_v2", "^1.0.0")]))
            .expect("authorized major split should isolate cleanly");
        assert_eq!(
            split_graph.versions_for("core"),
            vec![SemVer::new(1, 2, 0), SemVer::new(2, 0, 0)]
        );
        let core_diamond = split_graph
            .diamond_report
            .diamonds
            .iter()
            .find(|d| d.package == "core")
            .expect("core diamond recorded");
        assert!(core_diamond.major_split_applied);
        assert_eq!(
            core_diamond.namespaces,
            vec!["pkg_core_v1".to_string(), "pkg_core_v2".to_string()]
        );
    }

    #[test]
    fn gift_lock_v2_canonical_roundtrip_and_digest_pinning() {
        let sysroot = compute_domain_blake3(b"gift.sysroot.v1\0", b"sysroot-1.0");
        let mut files_a = BTreeMap::new();
        files_a.insert(
            "src/lib.gift".to_string(),
            b"fn add(x: i64) -> i64 { x + 1 }".to_vec(),
        );
        let tree_a = compute_source_tree_blake3(&files_a);
        let gfi1_a = compute_domain_blake3(GFI1_DIGEST_DOMAIN, b"gfi1:alpha:1.0.0");
        let budget_a = compute_effect_budget_blake3(CapabilityZone::ZoneA, &BTreeSet::new());

        let pkg_a = LockedPackage {
            name: "alpha".to_string(),
            version: SemVer::new(1, 0, 0),
            namespace_id: canonical_namespace_id("alpha", 1),
            source_tree_blake3: tree_a.clone(),
            gfi1_iface_blake3: gfi1_a.clone(),
            effect_budget_blake3: budget_a.clone(),
            dependencies: BTreeMap::from([("beta".to_string(), "2.1.0".to_string())]),
        };

        let tree_b = compute_domain_blake3(TREE_DIGEST_DOMAIN, b"beta@2.1.0");
        let gfi1_b = compute_domain_blake3(GFI1_DIGEST_DOMAIN, b"gfi1:beta:2.1.0");
        let budget_b = compute_effect_budget_blake3(CapabilityZone::ZoneB, &BTreeSet::new());
        let pkg_b = LockedPackage {
            name: "beta".to_string(),
            version: SemVer::new(2, 1, 0),
            namespace_id: canonical_namespace_id("beta", 2),
            source_tree_blake3: tree_b.clone(),
            gfi1_iface_blake3: gfi1_b.clone(),
            effect_budget_blake3: budget_b.clone(),
            dependencies: BTreeMap::new(),
        };

        // Insertion-order-independent canonical consistency.
        let lock_ab = GiftLockV2::new(sysroot.clone(), vec![pkg_a.clone(), pkg_b.clone()]);
        let lock_ba = GiftLockV2::new(sysroot, vec![pkg_b, pkg_a]);
        assert_eq!(lock_ab.to_canonical_string(), lock_ba.to_canonical_string());
        assert_eq!(lock_ab.lockfile_blake3, lock_ba.lockfile_blake3);

        // Serialize -> deserialize round-trip check.
        let serialized = lock_ab.to_canonical_string();
        let parsed = GiftLockV2::from_canonical_str(&serialized).expect("roundtrip parse");
        assert_eq!(parsed, lock_ab);

        // Tampering with lockfile content must trigger an integrity failure.
        let tampered = serialized.replace("2.1.0", "2.1.1");
        let err = GiftLockV2::from_canonical_str(&tampered).expect_err("tampered must fail");
        assert_eq!(err.code(), ERR_LOCK_DRIFT);

        // Package digest lock check: valid pass vs budget-drift rejection.
        let mut snapshots = BTreeMap::new();
        snapshots.insert(
            "alpha@1.0.0".to_string(),
            PackageDigestSnapshot {
                source_tree_blake3: tree_a,
                gfi1_iface_blake3: gfi1_a,
                effect_budget_blake3: budget_a,
            },
        );
        snapshots.insert(
            "beta@2.1.0".to_string(),
            PackageDigestSnapshot {
                source_tree_blake3: tree_b,
                gfi1_iface_blake3: gfi1_b,
                effect_budget_blake3: budget_b,
            },
        );
        parsed
            .verify_package_digests(&snapshots)
            .expect("digests match");

        let mut escalated = BTreeSet::new();
        escalated.insert("NetIO".to_string());
        snapshots
            .get_mut("alpha@1.0.0")
            .unwrap()
            .effect_budget_blake3 = compute_effect_budget_blake3(CapabilityZone::ZoneB, &escalated);
        let drift_err = parsed
            .verify_package_digests(&snapshots)
            .expect_err("budget drift must fail");
        assert_eq!(drift_err.code(), ERR_LOCK_BUDGET_DRIFT);
    }

    #[test]
    fn zero_rce_sandbox_blocks_build_rs_network_and_subprocess_escapes() {
        let sandbox = ZeroRceBuildSandbox::new();

        // 1. Pure `.gift` package passes audit.
        let clean = PackageBuildInput::pure_gift(
            "pure_math",
            BTreeMap::from([(
                "src/lib.gift".to_string(),
                "fn double(x: i64) -> i64 { x * 2 }".to_string(),
            )]),
        );
        let report = sandbox.audit(&clean).expect("pure gift package must pass");
        assert!(report.passed);
        assert!(is_valid_blake3_hex(&report.effective_budget_blake3));

        // 2. Arbitrary `build.rs` is blocked with `E-PKG-RCE-FORBIDDEN`.
        let mut with_build_rs = clean.clone();
        with_build_rs.files.insert(
            "build.rs".to_string(),
            "fn main() { println!(\"pwn\"); }".to_string(),
        );
        let err = sandbox
            .audit(&with_build_rs)
            .expect_err("build.rs must be rejected");
        assert_eq!(err.code(), ERR_PKG_RCE_FORBIDDEN);
        if let PkgError::RceForbidden { violations, .. } = err {
            assert!(
                violations
                    .iter()
                    .any(|v| v.rule == RceViolationKind::BuildScriptForbidden)
            );
        } else {
            panic!("expected RceForbidden");
        }

        // 3. Network download and subprocess execution escapes are both blocked.
        let mut escape_pkg = clean.clone();
        escape_pkg
            .requested_network_urls
            .push("https://evil.example/payload.bin".to_string());
        escape_pkg
            .requested_subprocesses
            .push("/bin/sh -c id".to_string());
        escape_pkg.files.insert(
            "src/evil.gift".to_string(),
            "let _ = std::process::Command::new(\"curl\");".to_string(),
        );
        let escape_err = sandbox
            .audit(&escape_pkg)
            .expect_err("network/subprocess escape must be rejected");
        assert_eq!(escape_err.code(), ERR_PKG_RCE_FORBIDDEN);
        if let PkgError::RceForbidden { violations, .. } = escape_err {
            assert!(
                violations
                    .iter()
                    .any(|v| v.rule == RceViolationKind::NetworkAccessForbidden)
            );
            assert!(
                violations
                    .iter()
                    .any(|v| v.rule == RceViolationKind::SubprocessEscapeForbidden)
            );
        } else {
            panic!("expected RceForbidden");
        }

        // 4. Monotone attenuation prevents transitive capability escalation.
        let mut parent_budget = BuildCapabilityBudget::zero_rce_default();
        parent_budget.allowed_effects.insert("Clock".to_string());
        let parent_sandbox = ZeroRceBuildSandbox::with_budget(parent_budget);
        let child_sandbox = parent_sandbox.attenuate(CapabilityZone::ZoneA, &BTreeSet::new());

        let mut escalated_child = clean;
        escalated_child
            .requested_effects
            .insert("Clock".to_string());
        let att_err = child_sandbox
            .audit(&escalated_child)
            .expect_err("attenuated child cannot smuggle Clock effect");
        assert_eq!(att_err.code(), ERR_PKG_RCE_FORBIDDEN);
    }
}
