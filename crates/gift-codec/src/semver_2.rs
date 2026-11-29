//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Strict SemVer 2.0.0 parser, precedence comparator (Section 11), and caret
//! compatibility evaluator in zero-dependency pure safe Rust.

use std::cmp::Ordering;
use std::error::Error;
use std::fmt;

/// Pre-release dot-separated identifier per SemVer 2.0.0 Section 9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreIdent {
    /// Numeric pre-release identifier (no leading zeros unless `"0"`).
    Numeric(u64),
    /// Alphanumeric pre-release identifier containing at least one ASCII letter or `-`.
    AlphaNumeric(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
            // SemVer 2.0.0 Section 11.4.3: numeric identifiers always have lower precedence.
            (Self::Numeric(_), Self::AlphaNumeric(_)) => Ordering::Less,
            (Self::AlphaNumeric(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNumeric(a), Self::AlphaNumeric(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for PreIdent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Numeric(n) => write!(f, "{n}"),
            Self::AlphaNumeric(s) => f.write_str(s),
        }
    }
}

/// Deterministic error returned when parsing an invalid SemVer 2.0.0 string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemVerError {
    /// Input string is empty.
    EmptyInput,
    /// Core version does not have exactly three dot-separated components.
    InvalidCoreComponentCount,
    /// Numeric component is empty, non-digit, or overflows `u64`.
    InvalidNumericComponent(String),
    /// Numeric core or pre-release identifier contains a forbidden leading zero.
    LeadingZero(String),
    /// Pre-release or build metadata contains an empty identifier or illegal character.
    InvalidIdentifier(String),
}

impl fmt::Display for SemVerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => f.write_str("semver string must not be empty"),
            Self::InvalidCoreComponentCount => {
                f.write_str("semver core version must have exactly MAJOR.MINOR.PATCH components")
            }
            Self::InvalidNumericComponent(raw) => {
                write!(f, "invalid numeric semver component `{raw}`")
            }
            Self::LeadingZero(raw) => {
                write!(
                    f,
                    "numeric semver component `{raw}` must not have leading zeros"
                )
            }
            Self::InvalidIdentifier(raw) => {
                write!(f, "invalid semver pre-release or build identifier `{raw}`")
            }
        }
    }
}

impl Error for SemVerError {}

/// Canonical SemVer 2.0.0 version structure.
///
/// `PartialEq`, `Eq`, `PartialOrd`, and `Ord` strictly follow SemVer 2.0.0
/// Section 11 precedence rules (build metadata is ignored in precedence).
#[derive(Debug, Clone)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<PreIdent>,
    pub build: Option<String>,
}

impl SemVer {
    /// Parses a strict SemVer 2.0.0 version string.
    ///
    /// # Errors
    /// Returns [`SemVerError`] if the version violates SemVer 2.0.0 syntax,
    /// including leading zeros on numeric components or pre-release identifiers.
    pub fn parse(input: &str) -> Result<Self, SemVerError> {
        if input.is_empty() {
            return Err(SemVerError::EmptyInput);
        }

        let (without_build, build) = match input.split_once('+') {
            Some((lhs, rhs)) => {
                validate_build_metadata(rhs)?;
                (lhs, Some(rhs.to_owned()))
            }
            None => (input, None),
        };

        let (core_part, pre) = match without_build.split_once('-') {
            Some((lhs, rhs)) => (lhs, parse_pre_release(rhs)?),
            None => (without_build, Vec::new()),
        };

        let mut core_iter = core_part.split('.');
        let major_raw = core_iter
            .next()
            .ok_or(SemVerError::InvalidCoreComponentCount)?;
        let minor_raw = core_iter
            .next()
            .ok_or(SemVerError::InvalidCoreComponentCount)?;
        let patch_raw = core_iter
            .next()
            .ok_or(SemVerError::InvalidCoreComponentCount)?;
        if core_iter.next().is_some() {
            return Err(SemVerError::InvalidCoreComponentCount);
        }

        let major = parse_strict_u64(major_raw)?;
        let minor = parse_strict_u64(minor_raw)?;
        let patch = parse_strict_u64(patch_raw)?;

        Ok(Self {
            major,
            minor,
            patch,
            pre,
            build,
        })
    }

    /// Evaluates SemVer caret requirement compatibility (`^req`).
    ///
    /// - `^M.m.p` (`M > 0`): `>= M.m.p, < (M+1).0.0`
    /// - `^0.m.p` (`m > 0`): `>= 0.m.p, < 0.(m+1).0`
    /// - `^0.0.p`: `>= 0.0.p, < 0.0.(p+1)`
    /// - Pre-release candidates only satisfy `^req` on the exact `(major, minor, patch)` tuple.
    #[must_use]
    pub fn satisfies_caret(&self, req: &Self) -> bool {
        if self < req {
            return false;
        }
        if !self.pre.is_empty()
            && (self.major, self.minor, self.patch) != (req.major, req.minor, req.patch)
        {
            return false;
        }
        if req.major > 0 {
            self.major == req.major
        } else if req.minor > 0 {
            self.major == 0 && self.minor == req.minor
        } else {
            self.major == 0 && self.minor == 0 && self.patch == req.patch
        }
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // SemVer 2.0.0 Section 11.3: pre-release has lower precedence than normal release.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for SemVer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for SemVer {}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            f.write_str("-")?;
            for (idx, ident) in self.pre.iter().enumerate() {
                if idx > 0 {
                    f.write_str(".")?;
                }
                write!(f, "{ident}")?;
            }
        }
        if let Some(ref build) = self.build {
            write!(f, "+{build}")?;
        }
        Ok(())
    }
}

fn is_valid_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-'
}

fn parse_strict_u64(raw: &str) -> Result<u64, SemVerError> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SemVerError::InvalidNumericComponent(raw.to_owned()));
    }
    if raw.len() > 1 && raw.starts_with('0') {
        return Err(SemVerError::LeadingZero(raw.to_owned()));
    }
    raw.parse::<u64>()
        .map_err(|_| SemVerError::InvalidNumericComponent(raw.to_owned()))
}

fn parse_pre_release(raw: &str) -> Result<Vec<PreIdent>, SemVerError> {
    if raw.is_empty() {
        return Err(SemVerError::InvalidIdentifier(String::new()));
    }
    let mut idents = Vec::new();
    for seg in raw.split('.') {
        if seg.is_empty() || !seg.bytes().all(is_valid_ident_char) {
            return Err(SemVerError::InvalidIdentifier(seg.to_owned()));
        }
        if seg.bytes().all(|b| b.is_ascii_digit()) {
            let num = parse_strict_u64(seg)?;
            idents.push(PreIdent::Numeric(num));
        } else {
            idents.push(PreIdent::AlphaNumeric(seg.to_owned()));
        }
    }
    Ok(idents)
}

fn validate_build_metadata(raw: &str) -> Result<(), SemVerError> {
    if raw.is_empty() {
        return Err(SemVerError::InvalidIdentifier(String::new()));
    }
    for seg in raw.split('.') {
        if seg.is_empty() || !seg.bytes().all(is_valid_ident_char) {
            return Err(SemVerError::InvalidIdentifier(seg.to_owned()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver2_section_11_official_precedence_chain() {
        let raw_chain = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        let parsed: Vec<SemVer> = raw_chain
            .iter()
            .map(|s| SemVer::parse(s).expect("valid official semver"))
            .collect();

        for pair in parsed.windows(2) {
            let [lhs, rhs] = pair else {
                continue;
            };
            assert!(lhs < rhs, "expected {lhs} < {rhs}");
            assert_eq!(lhs.cmp(rhs), Ordering::Less);
            assert_eq!(rhs.cmp(lhs), Ordering::Greater);
        }
    }

    #[test]
    fn semver2_ignores_build_metadata_in_precedence() {
        let a = SemVer::parse("1.0.0+20130313144700").expect("valid build metadata");
        let b = SemVer::parse("1.0.0+exp.sha.5114f85").expect("valid build metadata");
        assert_eq!(a, b);
        assert_eq!(a.cmp(&b), Ordering::Equal);
        assert_eq!(a.build.as_deref(), Some("20130313144700"));
        assert_eq!(b.build.as_deref(), Some("exp.sha.5114f85"));
    }

    #[test]
    fn semver2_rejects_leading_zeros_and_malformed_inputs() {
        assert_eq!(
            SemVer::parse("01.0.0"),
            Err(SemVerError::LeadingZero("01".to_owned()))
        );
        assert_eq!(
            SemVer::parse("1.02.0"),
            Err(SemVerError::LeadingZero("02".to_owned()))
        );
        assert_eq!(
            SemVer::parse("1.0.03"),
            Err(SemVerError::LeadingZero("03".to_owned()))
        );
        assert_eq!(
            SemVer::parse("1.0.0-01"),
            Err(SemVerError::LeadingZero("01".to_owned()))
        );
        assert!(SemVer::parse("").is_err());
        assert!(SemVer::parse("1.2").is_err());
        assert!(SemVer::parse("1.2.3.4").is_err());
        assert!(SemVer::parse("1.0.0-").is_err());
        assert!(SemVer::parse("1.0.0+").is_err());
        assert!(SemVer::parse("1.0.0-alpha..1").is_err());
    }

    #[test]
    fn semver2_caret_compatibility_rules() {
        let req_major = SemVer::parse("1.2.3").expect("1.2.3");
        assert!(
            SemVer::parse("1.2.3")
                .expect("1.2.3")
                .satisfies_caret(&req_major)
        );
        assert!(
            SemVer::parse("1.9.0")
                .expect("1.9.0")
                .satisfies_caret(&req_major)
        );
        assert!(
            !SemVer::parse("1.2.2")
                .expect("1.2.2")
                .satisfies_caret(&req_major)
        );
        assert!(
            !SemVer::parse("2.0.0")
                .expect("2.0.0")
                .satisfies_caret(&req_major)
        );
        assert!(
            !SemVer::parse("1.3.0-alpha.1")
                .expect("1.3.0-alpha.1")
                .satisfies_caret(&req_major)
        );

        let req_zero_minor = SemVer::parse("0.2.3").expect("0.2.3");
        assert!(
            SemVer::parse("0.2.9")
                .expect("0.2.9")
                .satisfies_caret(&req_zero_minor)
        );
        assert!(
            !SemVer::parse("0.3.0")
                .expect("0.3.0")
                .satisfies_caret(&req_zero_minor)
        );

        let req_zero_patch = SemVer::parse("0.0.3").expect("0.0.3");
        assert!(
            SemVer::parse("0.0.3")
                .expect("0.0.3")
                .satisfies_caret(&req_zero_patch)
        );
        assert!(
            !SemVer::parse("0.0.4")
                .expect("0.0.4")
                .satisfies_caret(&req_zero_patch)
        );
    }
}
