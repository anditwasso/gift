// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M3)
#![forbid(unsafe_code)]

use super::PkgError;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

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
    pub(super) fn bound_range(&self) -> (std::ops::Bound<&SemVer>, std::ops::Bound<&SemVer>) {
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
