//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Supply-chain identifier parsers and Unicode safety validators in zero-dependency
//! pure safe Rust:
//! - SPDX License Expression parser and canonical formatter (ISO/IEC 5962).
//! - Package URL (PURL) parser and canonical formatter.
//! - RFC 9839 Assignable Unicode Scalars and UAX #9 Bidi Trojan-Source validator.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// Maximum allowed parenthesized nesting depth for SPDX license expressions.
pub const MAX_SPDX_DEPTH: usize = 64;

/// Errors returned while parsing SPDX expressions, PURLs, or validating RFC 9839 text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupplyChainIdError {
    /// Input string was empty or contained only whitespace.
    EmptyInput,
    /// Encountered an invalid SPDX identifier or lexer character.
    InvalidSpdxToken(String),
    /// Encountered an unexpected SPDX token at the current grammar position.
    UnexpectedSpdxToken(String),
    /// Missing closing `)` in an SPDX license expression.
    UnclosedParenthesis,
    /// SPDX expression exceeded `MAX_SPDX_DEPTH`.
    MaxNestingDepthExceeded(usize),
    /// PURL did not begin with the required `pkg:` scheme.
    InvalidPurlScheme,
    /// PURL package type failed charset validation.
    InvalidPurlType(String),
    /// PURL package name was missing or empty.
    MissingPurlName,
    /// PURL version component was present (`@`) but empty.
    EmptyPurlVersion,
    /// PURL contained malformed percent-encoding or invalid UTF-8 bytes.
    InvalidPurlPercentEncoding(String),
    /// PURL qualifier key/value pair was malformed or duplicated.
    InvalidPurlQualifier(String),
    /// PURL subpath contained forbidden traversal (`..`).
    InvalidPurlSubpath(String),
    /// Text contained a Unicode scalar outside the RFC 9839 Assignable set.
    NonAssignableUnicodeScalar { index: usize, codepoint: u32 },
    /// Text contained a UAX #9 Bidi control character (Trojan-Source vector).
    BidiTrojanSourceControl { index: usize, codepoint: u32 },
}

impl fmt::Display for SupplyChainIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "input must not be empty"),
            Self::InvalidSpdxToken(tok) => write!(f, "invalid SPDX token: {tok}"),
            Self::UnexpectedSpdxToken(tok) => write!(f, "unexpected SPDX token: {tok}"),
            Self::UnclosedParenthesis => write!(f, "unclosed parenthesis in SPDX expression"),
            Self::MaxNestingDepthExceeded(max) => {
                write!(f, "SPDX expression exceeded maximum nesting depth ({max})")
            }
            Self::InvalidPurlScheme => write!(f, "PURL must start with 'pkg:' scheme"),
            Self::InvalidPurlType(ty) => write!(f, "invalid PURL package type: {ty}"),
            Self::MissingPurlName => write!(f, "PURL must contain a non-empty package name"),
            Self::EmptyPurlVersion => write!(f, "PURL version after '@' must not be empty"),
            Self::InvalidPurlPercentEncoding(seg) => {
                write!(f, "invalid percent-encoding in PURL component: {seg}")
            }
            Self::InvalidPurlQualifier(q) => write!(f, "invalid PURL qualifier: {q}"),
            Self::InvalidPurlSubpath(p) => write!(f, "invalid PURL subpath: {p}"),
            Self::NonAssignableUnicodeScalar { index, codepoint } => write!(
                f,
                "non-assignable RFC 9839 Unicode scalar U+{codepoint:04X} at byte {index}"
            ),
            Self::BidiTrojanSourceControl { index, codepoint } => write!(
                f,
                "forbidden UAX #9 Bidi control U+{codepoint:04X} at byte {index}"
            ),
        }
    }
}

impl Error for SupplyChainIdError {}

// ============================================================================
// 1. SPDX License Expression Parser (ISO/IEC 5962)
// ============================================================================

/// Abstract syntax tree for an ISO/IEC 5962 SPDX License Expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpdxExpr {
    /// Simple license identifier (e.g. `MIT`, `Apache-2.0`, `GPL-2.0+`).
    License(String),
    /// License identifier modified by a `WITH` exception (e.g. `Apache-2.0 WITH LLVM-exception`).
    With { license: String, exception: String },
    /// Conjunction (`lhs AND rhs`).
    And(Box<SpdxExpr>, Box<SpdxExpr>),
    /// Disjunction (`lhs OR rhs`).
    Or(Box<SpdxExpr>, Box<SpdxExpr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SpdxToken {
    LParen,
    RParen,
    And,
    Or,
    With,
    Ident(String),
}

impl SpdxToken {
    fn describe(&self) -> String {
        match self {
            Self::LParen => "(".to_owned(),
            Self::RParen => ")".to_owned(),
            Self::And => "AND".to_owned(),
            Self::Or => "OR".to_owned(),
            Self::With => "WITH".to_owned(),
            Self::Ident(s) => s.clone(),
        }
    }
}

fn is_spdx_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':')
}

fn is_valid_spdx_license_id(s: &str) -> bool {
    if s.is_empty() || matches!(s, "AND" | "OR" | "WITH") {
        return false;
    }
    let stem = s.strip_suffix('+').unwrap_or(s);
    if stem.is_empty() {
        return false;
    }
    let mut chars = stem.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':'))
}

fn is_valid_spdx_exception_id(s: &str) -> bool {
    if s.is_empty() || matches!(s, "AND" | "OR" | "WITH") || s.contains('+') || s.contains(':') {
        return false;
    }
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
}

fn tokenize_spdx(input: &str) -> Result<Vec<SpdxToken>, SupplyChainIdError> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_whitespace() {
            chars.next();
            continue;
        }
        if ch == '(' {
            chars.next();
            tokens.push(SpdxToken::LParen);
            continue;
        }
        if ch == ')' {
            chars.next();
            tokens.push(SpdxToken::RParen);
            continue;
        }
        if is_spdx_id_char(ch) {
            let mut buf = String::new();
            while let Some(&c) = chars.peek() {
                if is_spdx_id_char(c) || c == '+' {
                    buf.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            let tok = match buf.as_str() {
                "AND" => SpdxToken::And,
                "OR" => SpdxToken::Or,
                "WITH" => SpdxToken::With,
                _ => SpdxToken::Ident(buf),
            };
            tokens.push(tok);
            continue;
        }
        return Err(SupplyChainIdError::InvalidSpdxToken(ch.to_string()));
    }

    if tokens.is_empty() {
        return Err(SupplyChainIdError::EmptyInput);
    }
    Ok(tokens)
}

struct SpdxParser {
    tokens: Vec<SpdxToken>,
    pos: usize,
    depth: usize,
}

impl SpdxParser {
    fn new(tokens: Vec<SpdxToken>) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
        }
    }

    fn peek(&self) -> Option<&SpdxToken> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<SpdxToken> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_or(&mut self) -> Result<SpdxExpr, SupplyChainIdError> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek(), Some(SpdxToken::Or)) {
            self.bump();
            let rhs = self.parse_and()?;
            lhs = SpdxExpr::Or(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<SpdxExpr, SupplyChainIdError> {
        let mut lhs = self.parse_primary()?;
        while matches!(self.peek(), Some(SpdxToken::And)) {
            self.bump();
            let rhs = self.parse_primary()?;
            lhs = SpdxExpr::And(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_primary(&mut self) -> Result<SpdxExpr, SupplyChainIdError> {
        match self.bump() {
            Some(SpdxToken::LParen) => {
                self.depth += 1;
                if self.depth > MAX_SPDX_DEPTH {
                    return Err(SupplyChainIdError::MaxNestingDepthExceeded(MAX_SPDX_DEPTH));
                }
                let inner = self.parse_or()?;
                match self.bump() {
                    Some(SpdxToken::RParen) => {
                        self.depth -= 1;
                        Ok(inner)
                    }
                    Some(other) => Err(SupplyChainIdError::UnexpectedSpdxToken(other.describe())),
                    None => Err(SupplyChainIdError::UnclosedParenthesis),
                }
            }
            Some(SpdxToken::Ident(license)) => {
                if !is_valid_spdx_license_id(&license) {
                    return Err(SupplyChainIdError::InvalidSpdxToken(license));
                }
                if matches!(self.peek(), Some(SpdxToken::With)) {
                    self.bump();
                    match self.bump() {
                        Some(SpdxToken::Ident(exception)) => {
                            if !is_valid_spdx_exception_id(&exception) {
                                return Err(SupplyChainIdError::InvalidSpdxToken(exception));
                            }
                            Ok(SpdxExpr::With { license, exception })
                        }
                        Some(other) => {
                            Err(SupplyChainIdError::UnexpectedSpdxToken(other.describe()))
                        }
                        None => Err(SupplyChainIdError::UnexpectedSpdxToken("EOF".to_owned())),
                    }
                } else {
                    Ok(SpdxExpr::License(license))
                }
            }
            Some(other) => Err(SupplyChainIdError::UnexpectedSpdxToken(other.describe())),
            None => Err(SupplyChainIdError::UnexpectedSpdxToken("EOF".to_owned())),
        }
    }
}

impl SpdxExpr {
    /// Parses an ISO/IEC 5962 SPDX License Expression using recursive descent
    /// with standard operator precedence (`WITH` > `AND` > `OR`).
    pub fn parse(input: &str) -> Result<Self, SupplyChainIdError> {
        let tokens = tokenize_spdx(input)?;
        let mut parser = SpdxParser::new(tokens);
        let expr = parser.parse_or()?;
        if let Some(trailing) = parser.peek() {
            return Err(SupplyChainIdError::UnexpectedSpdxToken(trailing.describe()));
        }
        Ok(expr)
    }
}

impl fmt::Display for SpdxExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::License(id) => f.write_str(id),
            Self::With { license, exception } => write!(f, "{license} WITH {exception}"),
            Self::And(lhs, rhs) => {
                if matches!(lhs.as_ref(), Self::Or(_, _)) {
                    write!(f, "({lhs})")?;
                } else {
                    write!(f, "{lhs}")?;
                }
                f.write_str(" AND ")?;
                if matches!(rhs.as_ref(), Self::Or(_, _) | Self::And(_, _)) {
                    write!(f, "({rhs})")
                } else {
                    write!(f, "{rhs}")
                }
            }
            Self::Or(lhs, rhs) => {
                write!(f, "{lhs} OR ")?;
                if matches!(rhs.as_ref(), Self::Or(_, _)) {
                    write!(f, "({rhs})")
                } else {
                    write!(f, "{rhs}")
                }
            }
        }
    }
}

// ============================================================================
// 2. Package URL (PURL) Parser & Canonical Formatter
// ============================================================================

/// Structured Package URL (`pkg:<type>/[<namespace>/]<name>[@<version>][?<qualifiers>][#<subpath>]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageUrl {
    /// Lowercase package ecosystem type (e.g. `cargo`, `npm`, `pypi`, `oci`).
    pub pkg_type: String,
    /// Optional slash-separated namespace (e.g. `@angular`, `org.apache.commons`).
    pub namespace: Option<String>,
    /// Required package name.
    pub name: String,
    /// Optional package version string.
    pub version: Option<String>,
    /// Deterministic sorted map of lowercase qualifier keys to decoded values.
    pub qualifiers: BTreeMap<String, String>,
    /// Optional normalized relative subpath inside the package.
    pub subpath: Option<String>,
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Result<String, SupplyChainIdError> {
    let mut out = Vec::with_capacity(input.len());
    let mut bytes = input.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let (Some(hi_b), Some(lo_b)) = (bytes.next(), bytes.next()) else {
                return Err(SupplyChainIdError::InvalidPurlPercentEncoding(
                    input.to_owned(),
                ));
            };
            let (Some(hi), Some(lo)) = (hex_nibble(hi_b), hex_nibble(lo_b)) else {
                return Err(SupplyChainIdError::InvalidPurlPercentEncoding(
                    input.to_owned(),
                ));
            };
            out.push((hi << 4) | lo);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out)
        .map_err(|_| SupplyChainIdError::InvalidPurlPercentEncoding(input.to_owned()))
}

fn percent_encode_component(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        let is_unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~');
        if is_unreserved {
            out.push(char::from(b));
        } else {
            out.push('%');
            let hi = usize::from((b >> 4) & 0x0F);
            let lo = usize::from(b & 0x0F);
            if let (Some(&h), Some(&l)) = (HEX.get(hi), HEX.get(lo)) {
                out.push(char::from(h));
                out.push(char::from(l));
            }
        }
    }
    out
}

fn percent_encode_slash_path(path: &str) -> String {
    let mut out = String::new();
    for (idx, seg) in path.split('/').enumerate() {
        if idx > 0 {
            out.push('/');
        }
        out.push_str(&percent_encode_component(seg));
    }
    out
}

fn is_valid_purl_type(ty: &str) -> bool {
    let mut chars = ty.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'))
}

fn is_valid_purl_qualifier_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn parse_purl_subpath(raw: &str) -> Result<Option<String>, SupplyChainIdError> {
    let trimmed = raw.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut segments = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        let decoded = percent_decode(seg)?;
        if decoded == ".." || decoded == "." || decoded.contains('/') {
            return Err(SupplyChainIdError::InvalidPurlSubpath(raw.to_owned()));
        }
        segments.push(decoded);
    }
    if segments.is_empty() {
        Ok(None)
    } else {
        Ok(Some(segments.join("/")))
    }
}

fn parse_purl_qualifiers(raw: &str) -> Result<BTreeMap<String, String>, SupplyChainIdError> {
    let mut qualifiers = BTreeMap::new();
    if raw.is_empty() {
        return Ok(qualifiers);
    }
    for pair in raw.split('&') {
        let Some((raw_key, raw_val)) = pair.split_once('=') else {
            return Err(SupplyChainIdError::InvalidPurlQualifier(pair.to_owned()));
        };
        let key = raw_key.to_ascii_lowercase();
        if !is_valid_purl_qualifier_key(&key) {
            return Err(SupplyChainIdError::InvalidPurlQualifier(raw_key.to_owned()));
        }
        let val = percent_decode(raw_val)?;
        if val.is_empty() {
            return Err(SupplyChainIdError::InvalidPurlQualifier(pair.to_owned()));
        }
        if qualifiers.contains_key(&key) {
            return Err(SupplyChainIdError::InvalidPurlQualifier(key));
        }
        qualifiers.insert(key, val);
    }
    Ok(qualifiers)
}

impl PackageUrl {
    /// Parses a Package URL string strictly according to the PURL specification.
    pub fn parse(input: &str) -> Result<Self, SupplyChainIdError> {
        if input.is_empty() {
            return Err(SupplyChainIdError::EmptyInput);
        }
        if input
            .chars()
            .any(|c| c.is_ascii_whitespace() || c.is_control())
        {
            return Err(SupplyChainIdError::InvalidPurlScheme);
        }

        // 1. Split off optional `#subpath`.
        let (before_subpath, subpath) = match input.split_once('#') {
            Some((head, raw_sub)) => (head, parse_purl_subpath(raw_sub)?),
            None => (input, None),
        };

        // 2. Split off optional `?qualifiers`.
        let (before_qual, qualifiers) = match before_subpath.split_once('?') {
            Some((head, raw_qual)) => (head, parse_purl_qualifiers(raw_qual)?),
            None => (before_subpath, BTreeMap::new()),
        };

        // 3. Validate and strip `pkg:` scheme prefix (case-insensitive).
        let Some(scheme) = before_qual.get(..4) else {
            return Err(SupplyChainIdError::InvalidPurlScheme);
        };
        if !scheme.eq_ignore_ascii_case("pkg:") {
            return Err(SupplyChainIdError::InvalidPurlScheme);
        }
        let Some(after_scheme) = before_qual.get(4..) else {
            return Err(SupplyChainIdError::InvalidPurlScheme);
        };
        let after_slashes = after_scheme.trim_start_matches('/');

        // 4. Split `<type>/<remainder>`.
        let Some((raw_type, remainder)) = after_slashes.split_once('/') else {
            return Err(SupplyChainIdError::MissingPurlName);
        };
        let pkg_type = raw_type.to_ascii_lowercase();
        if !is_valid_purl_type(&pkg_type) {
            return Err(SupplyChainIdError::InvalidPurlType(raw_type.to_owned()));
        }

        // 5. Split optional `@version` from the right (only when `@` appears after the last `/`).
        let (ns_and_name, version) = match remainder.rsplit_once('@') {
            Some((head, raw_ver)) if !raw_ver.contains('/') => {
                if raw_ver.is_empty() {
                    return Err(SupplyChainIdError::EmptyPurlVersion);
                }
                (head, Some(percent_decode(raw_ver)?))
            }
            _ => (remainder, None),
        };

        // 6. Split optional `<namespace>/<name>`.
        let trimmed_path = ns_and_name.trim_matches('/');
        if trimmed_path.is_empty() {
            return Err(SupplyChainIdError::MissingPurlName);
        }
        let (namespace, raw_name) = match trimmed_path.rsplit_once('/') {
            Some((raw_ns, raw_n)) => {
                let mut ns_segs = Vec::new();
                for seg in raw_ns.split('/') {
                    if seg.is_empty() {
                        continue;
                    }
                    ns_segs.push(percent_decode(seg)?);
                }
                let ns = if ns_segs.is_empty() {
                    None
                } else {
                    Some(ns_segs.join("/"))
                };
                (ns, raw_n)
            }
            None => (None, trimmed_path),
        };

        let name = percent_decode(raw_name)?;
        if name.is_empty() {
            return Err(SupplyChainIdError::MissingPurlName);
        }

        Ok(Self {
            pkg_type,
            namespace,
            name,
            version,
            qualifiers,
            subpath,
        })
    }
}

impl fmt::Display for PackageUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pkg:{}/", self.pkg_type.to_ascii_lowercase())?;
        if let Some(ns) = &self.namespace {
            write!(f, "{}/", percent_encode_slash_path(ns))?;
        }
        f.write_str(&percent_encode_component(&self.name))?;
        if let Some(ver) = &self.version {
            write!(f, "@{}", percent_encode_component(ver))?;
        }
        if !self.qualifiers.is_empty() {
            f.write_str("?")?;
            for (idx, (k, v)) in self.qualifiers.iter().enumerate() {
                if idx > 0 {
                    f.write_str("&")?;
                }
                write!(
                    f,
                    "{}={}",
                    k.to_ascii_lowercase(),
                    percent_encode_component(v)
                )?;
            }
        }
        if let Some(sub) = &self.subpath {
            write!(f, "#{}", percent_encode_slash_path(sub))?;
        }
        Ok(())
    }
}

// ============================================================================
// 3. RFC 9839 Assignable Unicode Scalars + UAX #9 Bidi Trojan-Source Validator
// ============================================================================

/// Returns `true` if `c` belongs to the RFC 9839 Assignable Unicode Scalar set.
///
/// Excludes C0 controls other than TAB (`U+0009`), LF (`U+000A`), and CR (`U+000D`),
/// excludes DEL (`U+007F`) and C1 controls (`U+0080..=U+009F`), and excludes all
/// Unicode noncharacters (`U+FDD0..=U+FDEF` and `0x..FFFE`/`0x..FFFF`).
/// (UTF-16 surrogates `U+D800..=U+DFFF` are already unrepresentable in Rust `char`.)
pub const fn is_rfc9839_assignable(c: char) -> bool {
    let cp = c as u32;
    if matches!(cp, 0x0000..=0x0008 | 0x000B..=0x000C | 0x000E..=0x001F) {
        return false;
    }
    if matches!(cp, 0x007F..=0x009F | 0xFDD0..=0xFDEF) {
        return false;
    }
    if (cp & 0xFFFF) == 0xFFFE || (cp & 0xFFFF) == 0xFFFF {
        return false;
    }
    true
}

/// Returns `true` if `c` is a UAX #9 Bidirectional formatting control character
/// associated with CVE-2021-42574 ("Trojan Source") visual spoofing attacks.
pub const fn is_bidi_control(c: char) -> bool {
    matches!(
        c as u32,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

/// Validates that every scalar in `s` is both an RFC 9839 Assignable Unicode scalar
/// and free of UAX #9 Bidi Trojan-Source control characters.
pub fn validate_rfc9839_safe_text(s: &str) -> Result<(), SupplyChainIdError> {
    for (index, ch) in s.char_indices() {
        if !is_rfc9839_assignable(ch) {
            return Err(SupplyChainIdError::NonAssignableUnicodeScalar {
                index,
                codepoint: ch as u32,
            });
        }
        if is_bidi_control(ch) {
            return Err(SupplyChainIdError::BidiTrojanSourceControl {
                index,
                codepoint: ch as u32,
            });
        }
    }
    Ok(())
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spdx_parses_precedence_and_with_exception() {
        let expr = SpdxExpr::parse("MIT OR Apache-2.0 WITH LLVM-exception AND MPL-2.0")
            .expect("valid SPDX expression");
        let expected = SpdxExpr::Or(
            Box::new(SpdxExpr::License("MIT".to_owned())),
            Box::new(SpdxExpr::And(
                Box::new(SpdxExpr::With {
                    license: "Apache-2.0".to_owned(),
                    exception: "LLVM-exception".to_owned(),
                }),
                Box::new(SpdxExpr::License("MPL-2.0".to_owned())),
            )),
        );
        assert_eq!(expr, expected);
        let formatted = expr.to_string();
        assert_eq!(
            formatted,
            "MIT OR Apache-2.0 WITH LLVM-exception AND MPL-2.0"
        );
        assert_eq!(SpdxExpr::parse(&formatted), Ok(expr));
    }

    #[test]
    fn spdx_parses_parentheses_and_plus_operator() {
        let expr = SpdxExpr::parse("(GPL-2.0+ OR BSD-3-Clause) AND Apache-2.0")
            .expect("valid parenthesized SPDX expression");
        assert_eq!(
            expr.to_string(),
            "(GPL-2.0+ OR BSD-3-Clause) AND Apache-2.0"
        );
        assert_eq!(SpdxExpr::parse(&expr.to_string()), Ok(expr));
    }

    #[test]
    fn spdx_rejects_malformed_inputs() {
        assert_eq!(SpdxExpr::parse(""), Err(SupplyChainIdError::EmptyInput));
        assert!(matches!(
            SpdxExpr::parse("(MIT OR Apache-2.0"),
            Err(SupplyChainIdError::UnclosedParenthesis)
        ));
        assert!(matches!(
            SpdxExpr::parse("MIT AND"),
            Err(SupplyChainIdError::UnexpectedSpdxToken(_))
        ));
        assert!(matches!(
            SpdxExpr::parse("MIT WITH"),
            Err(SupplyChainIdError::UnexpectedSpdxToken(_))
        ));
        assert!(matches!(
            SpdxExpr::parse("MIT WITH LLVM-exception+"),
            Err(SupplyChainIdError::InvalidSpdxToken(_))
        ));
        assert!(matches!(
            SpdxExpr::parse("MIT Apache-2.0"),
            Err(SupplyChainIdError::UnexpectedSpdxToken(_))
        ));
        assert!(matches!(
            SpdxExpr::parse("MIT$"),
            Err(SupplyChainIdError::InvalidSpdxToken(_))
        ));
    }

    #[test]
    fn purl_parses_full_canonical_roundtrip() {
        let raw = "pkg:CARGO/serde@1.0.210?checksum=sha256:abc123&arch=x86_64#src/lib.rs";
        let purl = PackageUrl::parse(raw).expect("valid cargo PURL");
        assert_eq!(purl.pkg_type, "cargo");
        assert_eq!(purl.namespace, None);
        assert_eq!(purl.name, "serde");
        assert_eq!(purl.version.as_deref(), Some("1.0.210"));
        assert_eq!(
            purl.qualifiers.get("arch").map(String::as_str),
            Some("x86_64")
        );
        assert_eq!(
            purl.qualifiers.get("checksum").map(String::as_str),
            Some("sha256:abc123")
        );
        assert_eq!(purl.subpath.as_deref(), Some("src/lib.rs"));

        let canonical = purl.to_string();
        assert_eq!(
            canonical,
            "pkg:cargo/serde@1.0.210?arch=x86_64&checksum=sha256%3Aabc123#src/lib.rs"
        );
        assert_eq!(PackageUrl::parse(&canonical), Ok(purl));
    }

    #[test]
    fn purl_parses_scoped_npm_with_and_without_version() {
        let with_ver =
            PackageUrl::parse("pkg:npm/%40angular/core@16.2.0").expect("valid scoped npm PURL");
        assert_eq!(with_ver.pkg_type, "npm");
        assert_eq!(with_ver.namespace.as_deref(), Some("@angular"));
        assert_eq!(with_ver.name, "core");
        assert_eq!(with_ver.version.as_deref(), Some("16.2.0"));
        assert_eq!(with_ver.to_string(), "pkg:npm/%40angular/core@16.2.0");

        let no_ver =
            PackageUrl::parse("pkg:npm/@angular/core").expect("valid unversioned scoped npm PURL");
        assert_eq!(no_ver.namespace.as_deref(), Some("@angular"));
        assert_eq!(no_ver.name, "core");
        assert_eq!(no_ver.version, None);
    }

    #[test]
    fn purl_rejects_invalid_inputs() {
        assert_eq!(PackageUrl::parse(""), Err(SupplyChainIdError::EmptyInput));
        assert_eq!(
            PackageUrl::parse("http://example.com/pkg"),
            Err(SupplyChainIdError::InvalidPurlScheme)
        );
        assert!(matches!(
            PackageUrl::parse("pkg:123bad/name"),
            Err(SupplyChainIdError::InvalidPurlType(_))
        ));
        assert_eq!(
            PackageUrl::parse("pkg:cargo/"),
            Err(SupplyChainIdError::MissingPurlName)
        );
        assert_eq!(
            PackageUrl::parse("pkg:cargo/serde@"),
            Err(SupplyChainIdError::EmptyPurlVersion)
        );
        assert!(matches!(
            PackageUrl::parse("pkg:cargo/serde#../etc/passwd"),
            Err(SupplyChainIdError::InvalidPurlSubpath(_))
        ));
        assert!(matches!(
            PackageUrl::parse("pkg:cargo/serde?a=1&A=2"),
            Err(SupplyChainIdError::InvalidPurlQualifier(_))
        ));
        assert!(matches!(
            PackageUrl::parse("pkg:cargo/ser%ZZde"),
            Err(SupplyChainIdError::InvalidPurlPercentEncoding(_))
        ));
    }

    #[test]
    fn rfc9839_assignable_and_bidi_checks() {
        // Allowed: TAB, LF, CR, ASCII printable, non-ASCII Unicode letters
        assert!(is_rfc9839_assignable('\t'));
        assert!(is_rfc9839_assignable('\n'));
        assert!(is_rfc9839_assignable('\r'));
        assert!(is_rfc9839_assignable('A'));
        assert!(is_rfc9839_assignable('\u{03BB}'));

        // Forbidden C0, DEL, C1, and noncharacters
        assert!(!is_rfc9839_assignable('\u{0000}'));
        assert!(!is_rfc9839_assignable('\u{000B}'));
        assert!(!is_rfc9839_assignable('\u{001F}'));
        assert!(!is_rfc9839_assignable('\u{007F}'));
        assert!(!is_rfc9839_assignable('\u{0085}'));
        assert!(!is_rfc9839_assignable('\u{009F}'));
        assert!(!is_rfc9839_assignable('\u{FDD0}'));
        assert!(!is_rfc9839_assignable('\u{FDEF}'));
        assert!(!is_rfc9839_assignable('\u{FFFE}'));
        assert!(!is_rfc9839_assignable('\u{FFFF}'));
        assert!(!is_rfc9839_assignable('\u{1FFFE}'));
        assert!(!is_rfc9839_assignable('\u{10FFFF}'));

        // Bidi Trojan-Source controls
        assert!(is_bidi_control('\u{061C}'));
        assert!(is_bidi_control('\u{200E}'));
        assert!(is_bidi_control('\u{200F}'));
        assert!(is_bidi_control('\u{202E}'));
        assert!(is_bidi_control('\u{2066}'));
        assert!(is_bidi_control('\u{2069}'));
        assert!(!is_bidi_control('a'));

        assert_eq!(validate_rfc9839_safe_text("hello\tworld\n"), Ok(()));
        assert_eq!(
            validate_rfc9839_safe_text("bad\u{0000}nul"),
            Err(SupplyChainIdError::NonAssignableUnicodeScalar {
                index: 3,
                codepoint: 0x0000
            })
        );
        assert_eq!(
            validate_rfc9839_safe_text("ok\u{202E}spoof"),
            Err(SupplyChainIdError::BidiTrojanSourceControl {
                index: 2,
                codepoint: 0x202E
            })
        );
    }
}
