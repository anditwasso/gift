//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0

//! RFC 3986 Strict URI parser and normalizer (`StrictUri`).
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`, zero panicking unwraps, expects, or slice indexing.
//! - Deterministic pure `std` implementation with zero nondeterministic hashing.
//! - Enforces RFC 3986 section 3.1 scheme grammar, strict `%XX` hex percent-encoding,
//!   control-character/whitespace/NUL rejection, and `..` path-traversal rejection.

use std::error::Error;
use std::fmt;

/// Canonical error variants returned by [`StrictUri::parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UriError {
    /// Input URI string is empty.
    EmptyInput,
    /// Input contains ASCII control characters, whitespace, NUL, or non-ASCII bytes.
    ForbiddenControlOrWhitespace,
    /// Input does not contain a `:` scheme delimiter.
    MissingScheme,
    /// Scheme violates RFC 3986 section 3.1 (`ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )`).
    InvalidScheme,
    /// Authority section is empty, contains forbidden userinfo, or has a malformed host.
    InvalidAuthority,
    /// Port component is empty, non-numeric, or outside `0..=65535`.
    InvalidPort,
    /// Percent-encoding sequence is truncated or contains non-hexadecimal digits.
    InvalidPercentEncoding,
    /// Path contains a forbidden `..` parent-directory traversal segment.
    PathTraversalForbidden,
}

impl fmt::Display for UriError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => f.write_str("URI input must be non-empty"),
            Self::ForbiddenControlOrWhitespace => {
                f.write_str("URI contains forbidden control, whitespace, NUL, or non-ASCII byte")
            }
            Self::MissingScheme => f.write_str("URI is missing a scheme delimiter `:`"),
            Self::InvalidScheme => f.write_str("URI scheme violates RFC 3986 section 3.1 syntax"),
            Self::InvalidAuthority => f.write_str("URI authority or host is invalid"),
            Self::InvalidPort => f.write_str("URI port must be a valid decimal u16"),
            Self::InvalidPercentEncoding => {
                f.write_str("URI contains malformed `%XX` percent-encoding")
            }
            Self::PathTraversalForbidden => {
                f.write_str("URI path contains forbidden `..` traversal segment")
            }
        }
    }
}

impl Error for UriError {}

/// Parsed RFC 3986 strict URI components.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StrictUri {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

impl StrictUri {
    /// Parses and validates `input` under strict RFC 3986 rules.
    ///
    /// # Errors
    /// Returns [`UriError`] if `input` is empty, contains control/whitespace/NUL/non-ASCII bytes,
    /// has an invalid RFC 3986 section 3.1 scheme, has malformed `%XX` percent-encoding, has an
    /// invalid authority or port, or contains a `..` path-traversal segment.
    pub fn parse(input: &str) -> Result<Self, UriError> {
        if input.is_empty() {
            return Err(UriError::EmptyInput);
        }

        for b in input.bytes() {
            if !b.is_ascii() || b <= 0x1F || b == 0x7F || b.is_ascii_whitespace() {
                return Err(UriError::ForbiddenControlOrWhitespace);
            }
        }

        validate_percent_encoding(input)?;

        let (before_frag, fragment) = match input.split_once('#') {
            Some((head, frag)) => (head, Some(frag.to_owned())),
            None => (input, None),
        };

        let (before_query, query) = match before_frag.split_once('?') {
            Some((head, q)) => (head, Some(q.to_owned())),
            None => (before_frag, None),
        };

        let (scheme_raw, after_colon) = before_query
            .split_once(':')
            .ok_or(UriError::MissingScheme)?;

        validate_scheme_rfc3986(scheme_raw)?;

        let (host, port, path) = if let Some(rest) = after_colon.strip_prefix("//") {
            let (authority, path) = match rest.split_once('/') {
                Some((auth, p)) => (auth, format!("/{p}")),
                None => (rest, String::new()),
            };
            let (h, p_opt) = parse_authority(authority)?;
            (h, p_opt, path)
        } else {
            (String::new(), None, after_colon.to_owned())
        };

        reject_path_traversal(&path)?;

        Ok(Self {
            scheme: scheme_raw.to_owned(),
            host,
            port,
            path,
            query,
            fragment,
        })
    }

    /// Returns the scheme normalized to ASCII lowercase per RFC 3986 section 6.2.2.1.
    #[must_use]
    pub fn normalized_scheme(&self) -> String {
        self.scheme.to_ascii_lowercase()
    }

    /// Returns the host normalized to ASCII lowercase per RFC 3986 section 6.2.2.1.
    #[must_use]
    pub fn normalized_host(&self) -> String {
        self.host.to_ascii_lowercase()
    }
}

/// Enforces RFC 3986 section 3.1: `scheme = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )`.
fn validate_scheme_rfc3986(scheme: &str) -> Result<(), UriError> {
    let mut bytes = scheme.bytes();
    let Some(first) = bytes.next() else {
        return Err(UriError::InvalidScheme);
    };
    if !first.is_ascii_alphabetic() {
        return Err(UriError::InvalidScheme);
    }
    for b in bytes {
        if !(b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')) {
            return Err(UriError::InvalidScheme);
        }
    }
    Ok(())
}

/// Validates that every `%` in `input` is followed by exactly two ASCII hexadecimal digits.
fn validate_percent_encoding(input: &str) -> Result<(), UriError> {
    let mut bytes = input.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let Some(h1) = bytes.next() else {
                return Err(UriError::InvalidPercentEncoding);
            };
            let Some(h2) = bytes.next() else {
                return Err(UriError::InvalidPercentEncoding);
            };
            if !h1.is_ascii_hexdigit() || !h2.is_ascii_hexdigit() {
                return Err(UriError::InvalidPercentEncoding);
            }
        }
    }
    Ok(())
}

/// Parses `host[:port]` (supporting bracketed IPv6 literals) and rejects empty hosts or userinfo.
fn parse_authority(authority: &str) -> Result<(String, Option<u16>), UriError> {
    if authority.is_empty() || authority.contains('@') {
        return Err(UriError::InvalidAuthority);
    }

    if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6_host, after_close)) = after_open.split_once(']') else {
            return Err(UriError::InvalidAuthority);
        };
        if ipv6_host.is_empty() {
            return Err(UriError::InvalidAuthority);
        }
        let host = format!("[{ipv6_host}]");
        if after_close.is_empty() {
            return Ok((host, None));
        }
        let Some(port_str) = after_close.strip_prefix(':') else {
            return Err(UriError::InvalidAuthority);
        };
        let port = parse_port(port_str)?;
        return Ok((host, Some(port)));
    }

    if let Some((host_part, port_str)) = authority.rsplit_once(':') {
        if host_part.is_empty() || host_part.contains(':') {
            return Err(UriError::InvalidAuthority);
        }
        let port = parse_port(port_str)?;
        Ok((host_part.to_owned(), Some(port)))
    } else {
        Ok((authority.to_owned(), None))
    }
}

fn parse_port(port_str: &str) -> Result<u16, UriError> {
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(UriError::InvalidPort);
    }
    port_str.parse::<u16>().map_err(|_| UriError::InvalidPort)
}

/// Rejects any `..` path-traversal segment (both literal and `%2e`/`%2E` percent-encoded forms).
fn reject_path_traversal(path: &str) -> Result<(), UriError> {
    for raw_seg in path.split(['/', '\\']) {
        if raw_seg == ".." {
            return Err(UriError::PathTraversalForbidden);
        }
        if decode_dot_segment(raw_seg) == ".." {
            return Err(UriError::PathTraversalForbidden);
        }
    }
    Ok(())
}

fn decode_dot_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    let mut bytes = seg.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%'
            && let (Some(h1), Some(h2)) = (bytes.next(), bytes.next())
            && let (Some(n1), Some(n2)) = (hex_nibble(h1), hex_nibble(h2))
        {
            let decoded = (n1 << 4) | n2;
            out.push(char::from(decoded));
            continue;
        }
        out.push(char::from(b));
    }
    out
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_https_uri_with_port_path_query_and_fragment() {
        let uri = StrictUri::parse("https://example.com:8443/v1/items?k=v#top")
            .expect("valid RFC 3986 URI must parse");
        assert_eq!(uri.scheme, "https");
        assert_eq!(uri.normalized_scheme(), "https");
        assert_eq!(uri.host, "example.com");
        assert_eq!(uri.port, Some(8443));
        assert_eq!(uri.path, "/v1/items");
        assert_eq!(uri.query.as_deref(), Some("k=v"));
        assert_eq!(uri.fragment.as_deref(), Some("top"));

        let upper = StrictUri::parse("HTTPS+Test-1.0://Example.COM/v1/ok%20item")
            .expect("mixed-case RFC 3986 scheme with valid percent-encoding must parse");
        assert_eq!(upper.normalized_scheme(), "https+test-1.0");
        assert_eq!(upper.normalized_host(), "example.com");
    }

    #[test]
    fn rejects_control_chars_whitespace_and_nul() {
        for bad in [
            "https://example.com/a b",
            "https://example.com/a\tb",
            "https://example.com/a\nb",
            "https://example.com/a\0b",
            "https://example.com/\x1f",
        ] {
            assert_eq!(
                StrictUri::parse(bad),
                Err(UriError::ForbiddenControlOrWhitespace),
                "expected ForbiddenControlOrWhitespace for `{bad:?}`"
            );
        }
    }

    #[test]
    fn rejects_malformed_percent_encoding() {
        for bad in [
            "https://example.com/v1/%ZZ",
            "https://example.com/v1/%2",
            "https://example.com/v1/%",
            "https://example.com/v1/items?k=%G0",
        ] {
            assert_eq!(
                StrictUri::parse(bad),
                Err(UriError::InvalidPercentEncoding),
                "expected InvalidPercentEncoding for `{bad}`"
            );
        }
    }

    #[test]
    fn rejects_dotdot_path_traversal_raw_and_percent_encoded() {
        for bad in [
            "https://example.com/v1/../secret",
            "https://example.com/..",
            "https://example.com/v1/%2e%2e/secret",
            "https://example.com/v1/.%2E/secret",
        ] {
            assert_eq!(
                StrictUri::parse(bad),
                Err(UriError::PathTraversalForbidden),
                "expected PathTraversalForbidden for `{bad}`"
            );
        }
    }

    #[test]
    fn rejects_invalid_scheme_and_port() {
        assert_eq!(
            StrictUri::parse("1https://example.com/a"),
            Err(UriError::InvalidScheme)
        );
        assert_eq!(
            StrictUri::parse("https://example.com:99999/a"),
            Err(UriError::InvalidPort)
        );
        assert_eq!(
            StrictUri::parse("https://example.com:/a"),
            Err(UriError::InvalidPort)
        );
    }
}
