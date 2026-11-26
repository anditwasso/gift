// @spec(SPEC-M3)
#![forbid(unsafe_code)]

//! E-08 包管理器：`SemVer` / `VersionReq`、PubGrub 确定性依赖求解器、
//! `gift.lock` v2 规范化锁文件与零 RCE 构建期静态能力预算沙箱。
//!
//! ## `sota-wheels` 特性下与 `pubgrub` crate 的协议对齐桥接接口
//!
//! 本模块在零外部求解器依赖模式下提供确定性纯 Rust 求解核心，同时保持与
//! `sota-wheels` 特性启用时 `pubgrub` crate 的 1:1 协议对齐桥接边界：
//! - **`PackageRegistry` ↔ `pubgrub::DependencyProvider`**:
//!   - 包名类型 `P = String`，版本类型 `V = SemVer`，版本集合 `VS = pubgrub::Ranges<SemVer>`；
//!   - `PackageRegistry::get_manifest` 与 `PackageManifest::dependencies` 直接映射至
//!     `DependencyProvider::get_dependencies(package, version)`；
//!   - `SelectionStrategy`（`HighestCompatible` / `MinimalVersionSelection`）映射至
//!     `DependencyProvider::choose_version` 与 `prioritize` 策略。
//! - **`VersionReq` / `VersionBound` ↔ `pubgrub::Ranges<SemVer>`**:
//!   - `VersionBound::{Unbounded, Included, Excluded}` 与 `std::ops::Bound<SemVer>` 同构；
//!   - `VersionReq::intersect` / `matches` / `is_empty` 与 `Ranges::intersection` /
//!     `contains` / `is_empty` 语义一致，可通过 `bound_range()` 直接桥接区间构造。
//! - **`ConflictClause` ↔ `pubgrub::Incompatibility` / Derivation Tree**:
//!   - 冲突学习子句按 `BTreeMap<String, SemVer>` 规范去重，对应 `pubgrub` 冲突推导树中的
//!     不可兼容项（`Incompatibility`）并输出稳定诊断码 `E-PKG-CONFLICT`。
//! - **`PubGrubResolver::resolve` ↔ `pubgrub::resolve` + Gift 隔离不变量**:
//!   - 在 `sota-wheels` 桥接路径下委托 `pubgrub::resolve` 执行 CDCL/PubGrub 求解，
//!     并继续由 `ResolutionPolicy::allow_major_split` 与 `audit_diamond_isolation`
//!     强制执行 Gift 菱形依赖主版本命名空间隔离审计。

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

/// `gift.lock` v2 协议版本号。
pub const GIFT_LOCK_V2_VERSION: u32 = 2;

/// 域分离 BLAKE3 前缀常量。
pub const LOCK_DIGEST_DOMAIN: &[u8] = b"gift.lock.v2.canonical\0";
pub const TREE_DIGEST_DOMAIN: &[u8] = b"gift.pkg.tree.v1\0";
pub const GFI1_DIGEST_DOMAIN: &[u8] = b"gift.pkg.gfi1.v1\0";
pub const BUDGET_DIGEST_DOMAIN: &[u8] = b"gift.pkg.budget.v1\0";

/// 统一诊断码常量。
pub const ERR_PKG_SEMVER: &str = "E-PKG-SEMVER";
pub const ERR_PKG_REQ: &str = "E-PKG-REQ";
pub const ERR_PKG_CONFLICT: &str = "E-PKG-CONFLICT";
pub const ERR_PKG_DIAMOND_ISOLATION: &str = "E-PKG-DIAMOND-ISOLATION";
pub const ERR_LOCK_PARSE: &str = "E-LOCK-PARSE";
pub const ERR_LOCK_VERSION: &str = "E-LOCK-VERSION";
pub const ERR_LOCK_DRIFT: &str = "E-LOCK-DRIFT";
pub const ERR_LOCK_BUDGET_DRIFT: &str = "E-LOCK-BUDGET-DRIFT";
pub const ERR_PKG_RCE_FORBIDDEN: &str = "E-PKG-RCE-FORBIDDEN";

/// 包管理器与构建沙箱统一错误类型（fail-closed）。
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
    /// 返回稳定的诊断错误码。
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
                write!(f, "{ERR_PKG_REQ}: invalid version requirement `{input}` ({reason})")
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
                let vers: Vec<String> = versions.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "{code}: diamond isolation violation for `{package}` [{}] ({reason})",
                    vers.join(", ")
                )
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
                let details: Vec<String> = violations
                    .iter()
                    .map(|v| format!("[{:?}] {}", v.rule, v.detail))
                    .collect();
                write!(f, "{code}: {}", details.join("; "))
            }
        }
    }
}

impl std::error::Error for PkgError {}

// ============================================================================
// 1. SemVer 与 VersionReq 语义化版本解析与区间求交
// ============================================================================

/// 严格 SemVer 2.0 语义化版本号（构建元数据不参与比较，解析时校验并剥离）。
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

    /// 按 SemVer 2.0 规则解析版本字符串 `MAJOR.MINOR.PATCH[-PRE][+BUILD]`。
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

        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(PkgError::InvalidSemVer {
                input: input.to_string(),
                reason: "expected MAJOR.MINOR.PATCH".to_string(),
            });
        }

        let major = parse_semver_num(parts[0], input)?;
        let minor = parse_semver_num(parts[1], input)?;
        let patch = parse_semver_num(parts[2], input)?;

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
                let a_num = ai.bytes().all(|c| c.is_ascii_digit()).then(|| ai.parse::<u64>().ok()).flatten();
                let b_num = bi.bytes().all(|c| c.is_ascii_digit()).then(|| bi.parse::<u64>().ok()).flatten();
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

/// 版本区间边界。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VersionBound {
    Unbounded,
    Included(SemVer),
    Excluded(SemVer),
}

/// 语义化版本约束区间（支持解析、匹配与确定性区间求交）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionReq {
    pub lower: VersionBound,
    pub upper: VersionBound,
}

impl VersionReq {
    /// 匹配任意版本（`(-inf, +inf)`）。
    pub const fn any() -> Self {
        Self {
            lower: VersionBound::Unbounded,
            upper: VersionBound::Unbounded,
        }
    }

    /// 构造空区间（不匹配任何版本）。
    pub fn empty() -> Self {
        Self {
            lower: VersionBound::Excluded(SemVer::new(0, 0, 0)),
            upper: VersionBound::Excluded(SemVer::new(0, 0, 0)),
        }
    }

    /// 精确匹配单一版本。
    pub fn exact(version: SemVer) -> Self {
        Self {
            lower: VersionBound::Included(version.clone()),
            upper: VersionBound::Included(version),
        }
    }

    /// 直接通过上下界构造区间。
    pub const fn range(lower: VersionBound, upper: VersionBound) -> Self {
        Self { lower, upper }
    }

    /// 解析逗号分隔的复合版本约束，如 `^1.2.0`、`~1.4`、`>=1.0.0, <2.0.0`、`=1.2.3`、`*`。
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

    /// 判断区间是否为空。
    pub fn is_empty(&self) -> bool {
        match (&self.lower, &self.upper) {
            (VersionBound::Included(l), VersionBound::Included(u)) => l > u,
            (VersionBound::Included(l), VersionBound::Excluded(u))
            | (VersionBound::Excluded(l), VersionBound::Included(u))
            | (VersionBound::Excluded(l), VersionBound::Excluded(u)) => l >= u,
            _ => false,
        }
    }

    /// 判断给定版本是否落入当前约束区间。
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

    /// 精确区间求交：`self ∩ other`。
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

    /// 判断 `self` 是否为 `other` 的子集。
    pub fn is_subset_of(&self, other: &Self) -> bool {
        if self.is_empty() {
            return true;
        }
        self.intersect(other) == *self
    }

    /// 转换为可用于 `BTreeMap::range` O(log N) 区间检索与 `pubgrub::Ranges` 桥接的边界对。
    /// 调用方须保证 `!self.is_empty()`。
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
    let parts: Vec<&str> = core.split('.').collect();
    match parts.len() {
        1 => {
            let major = parse_semver_num(parts[0], full_input)?;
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
        2 => {
            let major = parse_semver_num(parts[0], full_input)?;
            let minor = parse_semver_num(parts[1], full_input)?;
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
        3 => {
            let major = parse_semver_num(parts[0], full_input)?;
            let minor = parse_semver_num(parts[1], full_input)?;
            let patch = parse_semver_num(parts[2], full_input)?;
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
                let mut parts = Vec::new();
                match lower {
                    VersionBound::Unbounded => {}
                    VersionBound::Included(v) => parts.push(format!(">={v}")),
                    VersionBound::Excluded(v) => parts.push(format!(">{v}")),
                }
                match upper {
                    VersionBound::Unbounded => {}
                    VersionBound::Included(v) => parts.push(format!("<={v}")),
                    VersionBound::Excluded(v) => parts.push(format!("<{v}")),
                }
                write!(f, "{}", parts.join(", "))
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
// 2. PubGrubResolver：带冲突子句回溯的确定性依赖求解与菱形依赖隔离检查
// ============================================================================

/// 版本选择策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionStrategy {
    /// 选择满足约束的最高兼容版本（确定性降序）。
    HighestCompatible,
    /// 最小版本选择（MVS，确定性升序）。
    MinimalVersionSelection,
}

/// 依赖求解与菱形隔离策略。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolutionPolicy {
    pub strategy: SelectionStrategy,
    /// 显式授权允许按主版本隔离共存的包名白名单（默认空：严格单版本）。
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

/// 注册表中的单个包版本清单。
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
    /// 便捷构造函数（基于包名与版本生成确定性默认摘要，测试或离线场景可覆写）。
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

/// 离线确定性包注册表（全部使用 `BTreeMap` 保证遍历顺序绝对确定）。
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

/// PubGrub 冲突学习子句（记录不可同时成立的 `(slot -> version)` 赋值集合）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictClause {
    pub id: usize,
    pub forbidden_assignments: BTreeMap<String, SemVer>,
    pub reason: String,
}

/// 求解图中的已选定包节点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedNode {
    pub name: String,
    pub version: SemVer,
    /// 命名空间隔离标识（`pkg_<sanitized_name>_v<major>`），保证主版本拆分零孤儿冲突。
    pub namespace_id: String,
    /// 直接依赖映射（依赖包名 -> 解析到的目标版本）。
    pub resolved_deps: BTreeMap<String, SemVer>,
}

/// 菱形依赖节点审计记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiamondEntry {
    pub package: String,
    pub dependents: BTreeSet<String>,
    pub resolved_versions: Vec<SemVer>,
    pub namespaces: Vec<String>,
    pub major_split_applied: bool,
}

/// 菱形依赖隔离检查报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiamondAuditReport {
    pub diamonds: Vec<DiamondEntry>,
    pub isolated_cleanly: bool,
}

/// 依赖求解完成后的确定性依赖图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedGraph {
    /// 规范节点表，键为 `"{name}@{version}"`。
    pub nodes: BTreeMap<String, ResolvedNode>,
    /// 根依赖解析结果（依赖包名 -> 版本）。
    pub root_resolved: BTreeMap<String, SemVer>,
    /// 求解过程中学习的冲突回溯子句记录。
    pub learned_clauses: Vec<ConflictClause>,
    /// 菱形依赖隔离审计报告。
    pub diamond_report: DiamondAuditReport,
}

impl ResolvedGraph {
    /// 查询某个包名在结果图中的所有已选版本（基于 `BTreeMap::range` 前缀 O(log N + k) 检索）。
    pub fn versions_for(&self, name: &str) -> Vec<SemVer> {
        let prefix = format!("{name}@");
        self.nodes
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(prefix.as_str()))
            .filter(|(_, n)| n.name == name)
            .map(|(_, n)| n.version.clone())
            .collect()
    }
}

/// 生成规范隔离命名空间标识：`pkg_<sanitized_name>_v<major>`。
pub fn canonical_namespace_id(name: &str, major: u64) -> String {
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("pkg_{sanitized}_v{major}")
}

/// 内部求解槽位：单版本模式下 `major_slot = None`；主版本隔离模式下为 `Some(major)`。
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

/// PubGrub 确定性依赖求解器（支持冲突子句学习回溯与菱形依赖隔离审计）。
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

    /// 执行确定性依赖求解与菱形依赖隔离检查。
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

    /// 独立审计已求解图的菱形依赖隔离性与命名空间唯一性。
    pub fn audit_diamond_isolation(
        &self,
        graph: &ResolvedGraph,
    ) -> Result<DiamondAuditReport, PkgError> {
        let mut versions_by_pkg: BTreeMap<String, Vec<SemVer>> = BTreeMap::new();
        let mut namespaces_by_pkg: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut dependents_by_pkg: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut global_namespaces: BTreeSet<String> = BTreeSet::new();

        for (dep_name, _) in &graph.root_resolved {
            dependents_by_pkg
                .entry(dep_name.clone())
                .or_default()
                .insert("<root>".to_string());
        }

        for node in graph.nodes.values() {
            versions_by_pkg
                .entry(node.name.clone())
                .or_default()
                .push(node.version.clone());
            namespaces_by_pkg
                .entry(node.name.clone())
                .or_default()
                .push(node.namespace_id.clone());

            if !global_namespaces.insert(node.namespace_id.clone()) {
                return Err(PkgError::DiamondIsolationViolation {
                    code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                    package: node.name.clone(),
                    versions: versions_by_pkg.get(&node.name).cloned().unwrap_or_default(),
                    reason: format!("duplicate namespace `{}` detected", node.namespace_id),
                });
            }

            for dep_name in node.resolved_deps.keys() {
                dependents_by_pkg
                    .entry(dep_name.clone())
                    .or_default()
                    .insert(format!("{}@{}", node.name, node.version));
            }
        }

        let mut diamonds = Vec::new();
        for (pkg, vers) in &versions_by_pkg {
            if vers.len() > 1 {
                if !self.policy.allow_major_split.contains(pkg) {
                    return Err(PkgError::DiamondIsolationViolation {
                        code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                        package: pkg.clone(),
                        versions: vers.clone(),
                        reason: "multiple versions resolved without allow_major_split policy"
                            .to_string(),
                    });
                }
                let mut seen_majors = BTreeSet::new();
                for v in vers {
                    if !seen_majors.insert(v.major) {
                        return Err(PkgError::DiamondIsolationViolation {
                            code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                            package: pkg.clone(),
                            versions: vers.clone(),
                            reason: format!(
                                "conflicting versions share major version v{}",
                                v.major
                            ),
                        });
                    }
                }
            }

            let dependents = dependents_by_pkg.get(pkg).cloned().unwrap_or_default();
            if dependents.len() >= 2 || vers.len() > 1 {
                diamonds.push(DiamondEntry {
                    package: pkg.clone(),
                    dependents,
                    resolved_versions: vers.clone(),
                    namespaces: namespaces_by_pkg.get(pkg).cloned().unwrap_or_default(),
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
            let matching_majors: BTreeSet<u64> = ver_map
                .range(req.bound_range())
                .map(|(v, _)| v.major)
                .collect();
            if matching_majors.len() == 1
                && let Some(&major) = matching_majors.iter().next()
            {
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
        let mut assignments: Vec<Assignment> = Vec::new();
        let mut assigned_by_slot: BTreeMap<SlotKey, SemVer> = BTreeMap::new();
        let mut assigned_by_label: BTreeMap<String, SemVer> = BTreeMap::new();
        let mut learned_clauses: Vec<ConflictClause> = Vec::new();
        let mut clause_index_by_id: BTreeMap<usize, usize> = BTreeMap::new();
        let mut learned_clause_dedup: BTreeSet<BTreeMap<String, SemVer>> = BTreeSet::new();
        let mut clauses_by_assignment: BTreeMap<String, BTreeMap<SemVer, Vec<usize>>> =
            BTreeMap::new();
        let mut next_clause_id: usize = 1;

        loop {
            // 1. 从根依赖与当前已赋值节点收集所有活跃约束：slot -> BTreeMap<source_slot_opt, req>
            let mut active_reqs: BTreeMap<SlotKey, BTreeMap<Option<SlotKey>, VersionReq>> =
                BTreeMap::new();

            for (dep_name, req) in root_deps {
                let slot = self.slot_for_req(registry, dep_name, req, enable_major_split);
                active_reqs.entry(slot).or_default().insert(None, req.clone());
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
                            .insert(Some(assigned.slot.clone()), req.clone());
                    }
                }
            }

            // 2. 单位传播一致性检查：检测已赋值节点是否与新引入约束冲突（O(log A) 槽位索引查询）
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
                    forbidden.clone(),
                    reason.clone(),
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

            // 3. 收集所有尚未赋值的活跃槽位并计算候选集（最少候选优先 + 字典序确定性破平）
            let mut undecided: Vec<(
                usize,
                SlotKey,
                VersionReq,
                Vec<SemVer>,
                BTreeSet<usize>,
            )> = Vec::new();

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
                    for (ver, _) in ver_map.range(combined.bound_range()) {
                        if let Some(m) = slot.major_slot
                            && ver.major != m
                        {
                            continue;
                        }
                        if let Some(cid) = find_blocking_clause(
                            slot,
                            ver,
                            &assigned_by_label,
                            &learned_clauses,
                            &clauses_by_assignment,
                        ) {
                            blocking_clause_ids.insert(cid);
                            continue;
                        }
                        candidates.push(ver.clone());
                    }
                }

                match self.policy.strategy {
                    SelectionStrategy::HighestCompatible => candidates.reverse(),
                    SelectionStrategy::MinimalVersionSelection => {}
                }

                undecided.push((
                    candidates.len(),
                    slot.clone(),
                    combined,
                    candidates,
                    blocking_clause_ids,
                ));
            }

            if undecided.is_empty() {
                break;
            }

            undecided.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let (_, target_slot, combined_req, candidates, blocking_clause_ids) =
                undecided.remove(0);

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

            // 4. 候选集为空：从活跃依赖来源与阻断子句构造学习子句并回溯（全部 O(log N) 索引查询）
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
                forbidden.clone(),
                reason.clone(),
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

        // 5. 构建最终确定性 ResolvedGraph（直接复用已维护的 assigned_by_slot 索引）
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

#[allow(clippy::too_many_arguments)]
fn record_conflict_clause(
    learned_clauses: &mut Vec<ConflictClause>,
    clause_index_by_id: &mut BTreeMap<usize, usize>,
    learned_clause_dedup: &mut BTreeSet<BTreeMap<String, SemVer>>,
    clauses_by_assignment: &mut BTreeMap<String, BTreeMap<SemVer, Vec<usize>>>,
    next_clause_id: &mut usize,
    forbidden: BTreeMap<String, SemVer>,
    reason: String,
) {
    if !learned_clause_dedup.insert(forbidden.clone()) {
        return;
    }
    let clause_idx = learned_clauses.len();
    let clause_id = *next_clause_id;
    *next_clause_id += 1;
    clause_index_by_id.insert(clause_id, clause_idx);
    for (slot_label, ver) in &forbidden {
        clauses_by_assignment
            .entry(slot_label.clone())
            .or_default()
            .entry(ver.clone())
            .or_default()
            .push(clause_idx);
    }
    learned_clauses.push(ConflictClause {
        id: clause_id,
        forbidden_assignments: forbidden,
        reason,
    });
}

fn find_blocking_clause(
    candidate_slot: &SlotKey,
    candidate_ver: &SemVer,
    assigned_by_label: &BTreeMap<String, SemVer>,
    learned_clauses: &[ConflictClause],
    clauses_by_assignment: &BTreeMap<String, BTreeMap<SemVer, Vec<usize>>>,
) -> Option<usize> {
    let candidate_label = candidate_slot.label();
    let candidate_clauses = clauses_by_assignment
        .get(&candidate_label)
        .and_then(|by_ver| by_ver.get(candidate_ver))?;

    for &clause_idx in candidate_clauses {
        let Some(clause) = learned_clauses.get(clause_idx) else {
            continue;
        };
        let mut all_matched = true;
        for (slot_label, ver) in &clause.forbidden_assignments {
            if slot_label == &candidate_label {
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
// 3. GiftLockV2：`gift.lock` v2 确定性规范化序列化/反序列化与摘要锁定校验
// ============================================================================

/// 计算带域分离前缀的 BLAKE3 十六进制摘要。
pub fn compute_domain_blake3(domain: &[u8], payload: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(payload);
    hasher.finalize().to_hex().to_string()
}

/// 计算源码树确定性 POSIX 规范 BLAKE3 摘要（按相对路径字典序聚合）。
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

/// 计算包能力区域与允许效应集合的确定性 BLAKE3 摘要。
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

/// 锁定的单个包条目（包含源码树、接口与能力预算三元组 BLAKE3 摘要）。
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

/// 用于验证锁文件漂移的实时包摘要快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageDigestSnapshot {
    pub source_tree_blake3: String,
    pub gfi1_iface_blake3: String,
    pub effect_budget_blake3: String,
}

/// `gift.lock` v2 确定性规范化锁文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftLockV2 {
    pub version: u32,
    pub sysroot_blake3: String,
    pub packages: BTreeMap<String, LockedPackage>,
    pub lockfile_blake3: String,
}

impl GiftLockV2 {
    /// 构建 `gift.lock` v2 并自动按字典序规范排列与计算整体完整性摘要。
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

    /// 从已求解依赖图与包注册表直接构建 `gift.lock` v2。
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

    /// 计算规范化载荷的域分离 BLAKE3 完整性摘要（不含 `lockfile_blake3` 字段自身）。
    pub fn compute_lockfile_blake3(&self) -> String {
        let body = self.canonical_body();
        compute_domain_blake3(LOCK_DIGEST_DOMAIN, body.as_bytes())
    }

    fn canonical_body(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("version = {}\n", self.version));
        out.push_str(&format!(
            "sysroot_blake3 = \"{}\"\n",
            escape_lock_str(&self.sysroot_blake3)
        ));
        for pkg in self.packages.values() {
            out.push_str("\n[[package]]\n");
            out.push_str(&format!("name = \"{}\"\n", escape_lock_str(&pkg.name)));
            out.push_str(&format!("version = \"{}\"\n", pkg.version));
            out.push_str(&format!(
                "namespace_id = \"{}\"\n",
                escape_lock_str(&pkg.namespace_id)
            ));
            out.push_str(&format!(
                "source_tree_blake3 = \"{}\"\n",
                escape_lock_str(&pkg.source_tree_blake3)
            ));
            out.push_str(&format!(
                "gfi1_iface_blake3 = \"{}\"\n",
                escape_lock_str(&pkg.gfi1_iface_blake3)
            ));
            out.push_str(&format!(
                "effect_budget_blake3 = \"{}\"\n",
                escape_lock_str(&pkg.effect_budget_blake3)
            ));
            let deps: Vec<String> = pkg
                .dependencies
                .iter()
                .map(|(k, v)| format!("\"{}={}\"", escape_lock_str(k), escape_lock_str(v)))
                .collect();
            out.push_str(&format!("dependencies = [{}]\n", deps.join(", ")));
        }
        out
    }

    /// 序列化为确定性规范化 `gift.lock` v2 文本。
    pub fn to_canonical_string(&self) -> String {
        let mut out = String::from("# gift.lock v2 - canonical deterministic lockfile\n");
        out.push_str(&format!("version = {}\n", self.version));
        out.push_str(&format!(
            "sysroot_blake3 = \"{}\"\n",
            escape_lock_str(&self.sysroot_blake3)
        ));
        out.push_str(&format!(
            "lockfile_blake3 = \"{}\"\n",
            escape_lock_str(&self.lockfile_blake3)
        ));
        for pkg in self.packages.values() {
            out.push_str("\n[[package]]\n");
            out.push_str(&format!("name = \"{}\"\n", escape_lock_str(&pkg.name)));
            out.push_str(&format!("version = \"{}\"\n", pkg.version));
            out.push_str(&format!(
                "namespace_id = \"{}\"\n",
                escape_lock_str(&pkg.namespace_id)
            ));
            out.push_str(&format!(
                "source_tree_blake3 = \"{}\"\n",
                escape_lock_str(&pkg.source_tree_blake3)
            ));
            out.push_str(&format!(
                "gfi1_iface_blake3 = \"{}\"\n",
                escape_lock_str(&pkg.gfi1_iface_blake3)
            ));
            out.push_str(&format!(
                "effect_budget_blake3 = \"{}\"\n",
                escape_lock_str(&pkg.effect_budget_blake3)
            ));
            let deps: Vec<String> = pkg
                .dependencies
                .iter()
                .map(|(k, v)| format!("\"{}={}\"", escape_lock_str(k), escape_lock_str(v)))
                .collect();
            out.push_str(&format!("dependencies = [{}]\n", deps.join(", ")));
        }
        out
    }

    /// 严格反序列化 `gift.lock` v2 并执行版本与完整性摘要校验。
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
                        let parsed = val.parse::<u32>().map_err(|_| PkgError::LockfileParseError {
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

    /// 校验锁文件协议版本、摘要格式合法性与整体 `lockfile_blake3` 完整性。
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

    /// 校验工作区中各包实时三元组摘要是否与 `gift.lock` v2 精确一致（fail-closed）。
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

fn escape_lock_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn parse_quoted_str(raw: &str, line: usize) -> Result<String, PkgError> {
    if raw.len() < 2 || !raw.starts_with('"') || !raw.ends_with('"') {
        return Err(PkgError::LockfileParseError {
            line,
            reason: format!("expected quoted string, got `{raw}`"),
        });
    }
    let inner = &raw[1..raw.len() - 1];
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
    if !raw.starts_with('[') || !raw.ends_with(']') {
        return Err(PkgError::LockfileParseError {
            line,
            reason: format!("expected array `[...]`, got `{raw}`"),
        });
    }
    let inner = raw[1..raw.len() - 1].trim();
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
// 4. ZeroRceBuildSandbox：构建期静态能力预算审计器
// ============================================================================

/// 能力隔离区域等级（`ZoneA` 最严格纯核 < `ZoneB` 标准业务 < `ZoneC` 宿主边界）。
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

/// 构建期静态能力预算契约。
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
    /// 默认零 RCE 预算：禁止任意 `build.rs`、网络下载、子进程执行、过程宏与 FFI。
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

/// 待审计包的构建期静态输入快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageBuildInput {
    pub package_name: String,
    pub is_root: bool,
    pub requested_zone: CapabilityZone,
    pub requested_effects: BTreeSet<String>,
    /// 相对 POSIX 路径 -> 文本内容。
    pub files: BTreeMap<String, String>,
    pub symlinks: Vec<String>,
    pub hooks: Vec<String>,
    pub uses_proc_macro: bool,
    pub uses_ffi: bool,
    pub requested_network_urls: Vec<String>,
    pub requested_subprocesses: Vec<String>,
}

impl PackageBuildInput {
    /// 构造纯净 `.gift` 包的最小审计输入。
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

/// 零 RCE 构建沙箱违规类别。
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

/// 单条 `E-PKG-RCE-FORBIDDEN` 静态审计违规诊断。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RceViolation {
    pub code: String,
    pub package: String,
    pub rule: RceViolationKind,
    pub detail: String,
    pub location: Option<String>,
}

/// 零 RCE 构建沙箱审计通过报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxAuditReport {
    pub package: String,
    pub passed: bool,
    pub violations: Vec<RceViolation>,
    pub effective_budget_blake3: String,
}

/// 零 RCE 构建期静态能力预算审计器。
#[derive(Debug, Clone)]
pub struct ZeroRceBuildSandbox {
    budget: BuildCapabilityBudget,
    /// 禁止的非 Gift 载荷扩展名集合（O(log E) 索引检索）。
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
    /// 使用默认零 RCE 静态能力预算初始化审计器。
    pub fn new() -> Self {
        Self {
            budget: BuildCapabilityBudget::zero_rce_default(),
            banned_extensions: BANNED_EXTENSIONS.iter().copied().collect(),
        }
    }

    /// 使用自定义预算初始化（构建期 `build.rs`/网络/子进程/过程宏仍强制收敛为禁止）。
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

    /// 单调传递衰减：`B_eff(U -> V) = B_parent(U) ∩ B_declared(U -> V)`，杜绝传递提权。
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

    /// 对目标包执行构建期零 RCE 与静态能力预算全量审计（fail-closed）。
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

        // 1. 符号链接禁止
        for link in &input.symlinks {
            push_violation(
                &mut violations,
                RceViolationKind::SymlinkForbidden,
                format!("symlink `{link}` is forbidden in package archive"),
                Some(link.clone()),
            );
        }

        // 2. 安装/预构建钩子禁止
        for hook in &input.hooks {
            push_violation(
                &mut violations,
                RceViolationKind::InstallHookForbidden,
                format!("build/install hook `{hook}` is forbidden"),
                Some(hook.clone()),
            );
        }

        // 3. 过程宏禁止
        if input.uses_proc_macro && !self.budget.allow_proc_macro {
            push_violation(
                &mut violations,
                RceViolationKind::ProcMacroForbidden,
                "proc-macro execution during build is forbidden".to_string(),
                None,
            );
        }

        // 4. 显式网络下载请求禁止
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

        // 5. 显式子进程执行请求禁止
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

        // 6. 传递依赖 FFI 禁止
        if input.uses_ffi && (!input.is_root || !self.budget.allow_ffi) {
            push_violation(
                &mut violations,
                RceViolationKind::TransitiveFfiForbidden,
                "FFI is forbidden for non-root or unauthorized packages".to_string(),
                None,
            );
        }

        // 7. 区域等级与效应预算检查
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

        // 8. 归档路径安全、build.rs、非 Gift 载荷与静态源码逃逸扫描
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
                    .is_some_and(|dot_idx| self.banned_extensions.contains(&lower_name[dot_idx..]))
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
// 5. 单元测试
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
        // A 2.0.0 依赖 B ^2.0.0；A 1.0.0 依赖 B ^1.0.0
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
        // C 1.0.0 与 1.1.0 均依赖 B ^1.0.0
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
        reg.add_package(PackageManifest::new("beta", SemVer::new(1, 0, 0), deps(&[])));
        reg.add_package(PackageManifest::new("beta", SemVer::new(2, 0, 0), deps(&[])));

        let resolver = PubGrubResolver::with_default_policy();
        let root = deps(&[("alpha", ">=1.0.0"), ("gamma", ">=1.0.0")]);
        let graph = resolver.resolve(&reg, &root).expect("should backtrack and solve");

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
        reg.add_package(PackageManifest::new("shared", SemVer::new(1, 0, 0), deps(&[])));
        reg.add_package(PackageManifest::new("shared", SemVer::new(2, 0, 0), deps(&[])));

        let resolver = PubGrubResolver::with_default_policy();
        let root = deps(&[("alpha", "^1.0.0"), ("beta", "^1.0.0")]);
        let err = resolver.resolve(&reg, &root).expect_err("must conflict");
        assert_eq!(err.code(), ERR_PKG_CONFLICT);
    }

    #[test]
    fn diamond_dependency_converges_and_major_split_isolates_namespaces() {
        let mut reg = PackageRegistry::new();
        // 1. 收敛菱形依赖：left -> core ^1.0, right -> core ^1.2 => 统一收敛到 core 1.2.0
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
        reg.add_package(PackageManifest::new("core", SemVer::new(1, 0, 0), deps(&[])));
        reg.add_package(PackageManifest::new("core", SemVer::new(1, 2, 0), deps(&[])));
        reg.add_package(PackageManifest::new("core", SemVer::new(2, 0, 0), deps(&[])));

        let resolver = PubGrubResolver::with_default_policy();
        let converged = resolver
            .resolve(&reg, &deps(&[("left", "^1.0.0"), ("right", "^1.0.0")]))
            .expect("convergent diamond should succeed");
        assert_eq!(converged.versions_for("core"), vec![SemVer::new(1, 2, 0)]);
        assert!(converged.diamond_report.isolated_cleanly);
        assert_eq!(converged.diamond_report.diamonds.len(), 1);
        assert!(!converged.diamond_report.diamonds[0].major_split_applied);

        // 2. 跨主版本菱形依赖：right_v2 -> core ^2.0，授权 allow_major_split 后按命名空间隔离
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
        files_a.insert("src/lib.gift".to_string(), b"fn add(x: i64) -> i64 { x + 1 }".to_vec());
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

        // 插入顺序无关的规范化一致性
        let lock_ab = GiftLockV2::new(sysroot.clone(), vec![pkg_a.clone(), pkg_b.clone()]);
        let lock_ba = GiftLockV2::new(sysroot, vec![pkg_b, pkg_a]);
        assert_eq!(lock_ab.to_canonical_string(), lock_ba.to_canonical_string());
        assert_eq!(lock_ab.lockfile_blake3, lock_ba.lockfile_blake3);

        // 序列化 -> 反序列化往返校验
        let serialized = lock_ab.to_canonical_string();
        let parsed = GiftLockV2::from_canonical_str(&serialized).expect("roundtrip parse");
        assert_eq!(parsed, lock_ab);

        // 篡改 lockfile 内容必须触发完整性失败
        let tampered = serialized.replace("2.1.0", "2.1.1");
        let err = GiftLockV2::from_canonical_str(&tampered).expect_err("tampered must fail");
        assert_eq!(err.code(), ERR_LOCK_DRIFT);

        // 包摘要锁定校验：正常通过 vs 预算漂移拦截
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
        parsed.verify_package_digests(&snapshots).expect("digests match");

        let mut escalated = BTreeSet::new();
        escalated.insert("NetIO".to_string());
        snapshots.get_mut("alpha@1.0.0").unwrap().effect_budget_blake3 =
            compute_effect_budget_blake3(CapabilityZone::ZoneB, &escalated);
        let drift_err = parsed
            .verify_package_digests(&snapshots)
            .expect_err("budget drift must fail");
        assert_eq!(drift_err.code(), ERR_LOCK_BUDGET_DRIFT);
    }

    #[test]
    fn zero_rce_sandbox_blocks_build_rs_network_and_subprocess_escapes() {
        let sandbox = ZeroRceBuildSandbox::new();

        // 1. 纯净 .gift 包通过审计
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

        // 2. 任意 build.rs 被拦截并输出 E-PKG-RCE-FORBIDDEN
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
            assert!(violations
                .iter()
                .any(|v| v.rule == RceViolationKind::BuildScriptForbidden));
        } else {
            panic!("expected RceForbidden");
        }

        // 3. 网络下载与子进程执行逃逸均被拦截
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
            assert!(violations
                .iter()
                .any(|v| v.rule == RceViolationKind::NetworkAccessForbidden));
            assert!(violations
                .iter()
                .any(|v| v.rule == RceViolationKind::SubprocessEscapeForbidden));
        } else {
            panic!("expected RceForbidden");
        }

        // 4. 单调衰减防止传递依赖能力提权
        let mut parent_budget = BuildCapabilityBudget::zero_rce_default();
        parent_budget.allowed_effects.insert("Clock".to_string());
        let parent_sandbox = ZeroRceBuildSandbox::with_budget(parent_budget);
        let child_sandbox = parent_sandbox.attenuate(CapabilityZone::ZoneA, &BTreeSet::new());

        let mut escalated_child = clean;
        escalated_child.requested_effects.insert("Clock".to_string());
        let att_err = child_sandbox
            .audit(&escalated_child)
            .expect_err("attenuated child cannot smuggle Clock effect");
        assert_eq!(att_err.code(), ERR_PKG_RCE_FORBIDDEN);
    }
}
