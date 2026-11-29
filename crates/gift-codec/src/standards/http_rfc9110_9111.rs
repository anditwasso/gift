// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! RFC 9110 HTTP Semantics (method/status/header validation, strict CRLF
//! injection guard) and RFC 9111 HTTP Caching (`Cache-Control` directive
//! parser and deterministic freshness lifetime & age calculator).

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Write as _};

const ERR_HTTP_INVALID_METHOD: &str = "E-CODEC-HTTP-INVALID-METHOD";
const ERR_HTTP_INVALID_STATUS: &str = "E-CODEC-HTTP-INVALID-STATUS";
const ERR_HTTP_INVALID_HEADER_NAME: &str = "E-CODEC-HTTP-INVALID-HEADER-NAME";
const ERR_HTTP_CRLF_INJECTION: &str = "E-CODEC-HTTP-CRLF-INJECTION";
const ERR_HTTP_INVALID_HEADER_VALUE: &str = "E-CODEC-HTTP-INVALID-HEADER-VALUE";
const ERR_HTTP_INVALID_CACHE_CONTROL: &str = "E-CODEC-HTTP-INVALID-CACHE-CONTROL";

/// Structured error returned by RFC 9110 / RFC 9111 validation and parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpError {
    pub code: &'static str,
    pub message: String,
}

impl HttpError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for HttpError {}

/// RFC 9110 Section 5.6.2 `tchar` token character predicate.
#[must_use]
pub const fn is_http_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

/// Validates an RFC 9110 HTTP token (`1*tchar`).
pub fn validate_http_token(token: &str, err_code: &'static str) -> Result<(), HttpError> {
    if token.is_empty() {
        return Err(HttpError::new(err_code, "HTTP token cannot be empty"));
    }
    for &b in token.as_bytes() {
        if !is_http_tchar(b) {
            return Err(HttpError::new(
                err_code,
                format!("invalid HTTP token byte 0x{b:02x}"),
            ));
        }
    }
    Ok(())
}

/// Validated RFC 9110 HTTP request method.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum HttpMethod {
    Get,
    Head,
    Post,
    Put,
    Delete,
    Connect,
    Options,
    Trace,
    Patch,
    Extension(String),
}

impl HttpMethod {
    /// Parses and validates an RFC 9110 method token (`1*tchar`).
    pub fn parse(raw: &str) -> Result<Self, HttpError> {
        validate_http_token(raw, ERR_HTTP_INVALID_METHOD)?;
        Ok(match raw {
            "GET" => Self::Get,
            "HEAD" => Self::Head,
            "POST" => Self::Post,
            "PUT" => Self::Put,
            "DELETE" => Self::Delete,
            "CONNECT" => Self::Connect,
            "OPTIONS" => Self::Options,
            "TRACE" => Self::Trace,
            "PATCH" => Self::Patch,
            other => Self::Extension(other.to_string()),
        })
    }

    /// Returns the canonical wire string of the method.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Connect => "CONNECT",
            Self::Options => "OPTIONS",
            Self::Trace => "TRACE",
            Self::Patch => "PATCH",
            Self::Extension(s) => s.as_str(),
        }
    }

    /// Returns `true` per RFC 9110 Section 9.2.1 if the method is safe (read-only).
    #[must_use]
    pub const fn is_safe(&self) -> bool {
        matches!(self, Self::Get | Self::Head | Self::Options | Self::Trace)
    }

    /// Returns `true` per RFC 9110 Section 9.2.2 if the method is idempotent.
    #[must_use]
    pub const fn is_idempotent(&self) -> bool {
        matches!(
            self,
            Self::Get | Self::Head | Self::Put | Self::Delete | Self::Options | Self::Trace
        )
    }

    /// Returns `true` per RFC 9110 Section 9.2.3 if responses may be cached.
    #[must_use]
    pub const fn is_cacheable(&self) -> bool {
        matches!(self, Self::Get | Self::Head)
    }
}

/// Validated 3-digit RFC 9110 HTTP status code (`100..=599`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HttpStatus(u16);

impl HttpStatus {
    /// Constructs a validated [`HttpStatus`] within `100..=599`.
    pub fn new(code: u16) -> Result<Self, HttpError> {
        if !(100..=599).contains(&code) {
            return Err(HttpError::new(
                ERR_HTTP_INVALID_STATUS,
                format!("HTTP status code {code} outside valid range 100..=599"),
            ));
        }
        Ok(Self(code))
    }

    #[must_use]
    pub const fn code(self) -> u16 {
        self.0
    }

    #[must_use]
    pub const fn is_informational(self) -> bool {
        self.0 >= 100 && self.0 < 200
    }

    #[must_use]
    pub const fn is_successful(self) -> bool {
        self.0 >= 200 && self.0 < 300
    }

    #[must_use]
    pub const fn is_redirection(self) -> bool {
        self.0 >= 300 && self.0 < 400
    }

    #[must_use]
    pub const fn is_client_error(self) -> bool {
        self.0 >= 400 && self.0 < 500
    }

    #[must_use]
    pub const fn is_server_error(self) -> bool {
        self.0 >= 500 && self.0 < 600
    }

    /// Returns `true` if heuristically cacheable per RFC 9110 Section 15.1 / RFC 9111 Section 3.
    #[must_use]
    pub const fn is_heuristically_cacheable(self) -> bool {
        matches!(
            self.0,
            200 | 203 | 204 | 206 | 300 | 301 | 404 | 405 | 410 | 414 | 501
        )
    }
}

/// Validates an RFC 9110 HTTP header field name (`1*tchar`, forbids CR/LF/NUL).
pub fn validate_header_name(name: &str) -> Result<(), HttpError> {
    if name.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0)) {
        return Err(HttpError::new(
            ERR_HTTP_CRLF_INJECTION,
            "CRLF or NUL injection detected in HTTP header name",
        ));
    }
    validate_http_token(name, ERR_HTTP_INVALID_HEADER_NAME)
}

/// Validates an RFC 9110 HTTP header field value with strict CRLF/CTL injection guards.
///
/// Rejects `\r`, `\n`, `\0`, all C0 controls except HTAB (`0x09`), and DEL (`0x7F`).
pub fn validate_header_value(value: &str) -> Result<(), HttpError> {
    for &b in value.as_bytes() {
        if matches!(b, b'\r' | b'\n' | 0) {
            return Err(HttpError::new(
                ERR_HTTP_CRLF_INJECTION,
                "CRLF or NUL injection detected in HTTP header value",
            ));
        }
        if (b < 0x20 && b != b'\t') || b == 0x7F {
            return Err(HttpError::new(
                ERR_HTTP_INVALID_HEADER_VALUE,
                format!("illegal control byte 0x{b:02x} in HTTP header value"),
            ));
        }
    }
    Ok(())
}

/// Deterministic, CRLF-guarded HTTP header map (canonical lowercase field names).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HttpHeaders {
    entries: BTreeMap<String, Vec<String>>,
}

impl HttpHeaders {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a validated `(name, value)` header field, normalizing `name` to lowercase.
    pub fn append(&mut self, name: &str, value: &str) -> Result<(), HttpError> {
        validate_header_name(name)?;
        validate_header_value(value)?;
        let trimmed = value.trim_matches(|c| c == ' ' || c == '\t').to_string();
        self.entries
            .entry(name.to_ascii_lowercase())
            .or_default()
            .push(trimmed);
        Ok(())
    }

    /// Returns all values associated with `name` (case-insensitive).
    #[must_use]
    pub fn get_all(&self, name: &str) -> Option<&[String]> {
        self.entries
            .get(&name.to_ascii_lowercase())
            .map(Vec::as_slice)
    }

    /// Serializes headers deterministically in canonical lowercase sorted order (`name: value\r\n`).
    #[must_use]
    pub fn to_wire_block(&self) -> String {
        let mut out = String::new();
        for (name, values) in &self.entries {
            for val in values {
                let _ = write!(out, "{name}: {val}\r\n");
            }
        }
        out
    }
}

/// Parsed RFC 9111 Section 5.2 `Cache-Control` directives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CacheControl {
    pub max_age: Option<u64>,
    pub s_maxage: Option<u64>,
    pub no_cache: bool,
    pub no_store: bool,
    pub no_transform: bool,
    pub must_revalidate: bool,
    pub proxy_revalidate: bool,
    pub must_understand: bool,
    pub public: bool,
    pub private: bool,
    pub immutable: bool,
    pub stale_while_revalidate: Option<u64>,
    pub stale_if_error: Option<u64>,
    pub max_stale: Option<Option<u64>>,
    pub min_fresh: Option<u64>,
    pub only_if_cached: bool,
    pub extensions: BTreeMap<String, Option<String>>,
}

/// Parses an RFC 9111 `Cache-Control` header field value.
pub fn parse_cache_control(header_value: &str) -> Result<CacheControl, HttpError> {
    validate_header_value(header_value)?;
    let mut cc = CacheControl::default();
    let directives = split_cache_control_directives(header_value)?;
    for raw_dir in directives {
        let trimmed = raw_dir.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (name_raw, arg_opt) = match trimmed.split_once('=') {
            Some((k, v)) => (k.trim(), Some(unquote_cc_arg(v.trim())?)),
            None => (trimmed, None),
        };
        validate_http_token(name_raw, ERR_HTTP_INVALID_CACHE_CONTROL)?;
        let name = name_raw.to_ascii_lowercase();
        apply_cc_directive(&mut cc, &name, arg_opt)?;
    }
    Ok(cc)
}

fn apply_cc_directive(
    cc: &mut CacheControl,
    name: &str,
    arg_opt: Option<String>,
) -> Result<(), HttpError> {
    match name {
        "max-age" => cc.max_age = Some(parse_delta_seconds(arg_opt.as_deref(), "max-age")?),
        "s-maxage" => cc.s_maxage = Some(parse_delta_seconds(arg_opt.as_deref(), "s-maxage")?),
        "no-cache" => cc.no_cache = true,
        "no-store" => cc.no_store = true,
        "no-transform" => cc.no_transform = true,
        "must-revalidate" => cc.must_revalidate = true,
        "proxy-revalidate" => cc.proxy_revalidate = true,
        "must-understand" => cc.must_understand = true,
        "public" => cc.public = true,
        "private" => cc.private = true,
        "immutable" => cc.immutable = true,
        "only-if-cached" => cc.only_if_cached = true,
        "stale-while-revalidate" => {
            cc.stale_while_revalidate = Some(parse_delta_seconds(
                arg_opt.as_deref(),
                "stale-while-revalidate",
            )?);
        }
        "stale-if-error" => {
            cc.stale_if_error = Some(parse_delta_seconds(arg_opt.as_deref(), "stale-if-error")?);
        }
        "min-fresh" => {
            cc.min_fresh = Some(parse_delta_seconds(arg_opt.as_deref(), "min-fresh")?);
        }
        "max-stale" => {
            cc.max_stale = Some(match arg_opt.as_deref() {
                Some(s) => Some(parse_delta_seconds(Some(s), "max-stale")?),
                None => None,
            });
        }
        other => {
            cc.extensions.insert(other.to_string(), arg_opt);
        }
    }
    Ok(())
}

fn parse_delta_seconds(arg: Option<&str>, directive: &str) -> Result<u64, HttpError> {
    let raw = arg.ok_or_else(|| {
        HttpError::new(
            ERR_HTTP_INVALID_CACHE_CONTROL,
            format!("directive '{directive}' requires delta-seconds argument"),
        )
    })?;
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(HttpError::new(
            ERR_HTTP_INVALID_CACHE_CONTROL,
            format!("directive '{directive}' delta-seconds must be digits, got '{raw}'"),
        ));
    }
    raw.parse::<u64>().map_err(|_| {
        HttpError::new(
            ERR_HTTP_INVALID_CACHE_CONTROL,
            format!("directive '{directive}' delta-seconds overflow"),
        )
    })
}

fn split_cache_control_directives(input: &str) -> Result<Vec<&str>, HttpError> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, b) in input.bytes().enumerate() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_quotes = false;
            }
            continue;
        }
        match b {
            b'"' => in_quotes = true,
            b',' => {
                parts.push(input.get(start..idx).unwrap_or(""));
                start = idx + 1;
            }
            _ => {}
        }
    }
    if in_quotes {
        return Err(HttpError::new(
            ERR_HTTP_INVALID_CACHE_CONTROL,
            "unterminated quoted string in Cache-Control",
        ));
    }
    parts.push(input.get(start..).unwrap_or(""));
    Ok(parts)
}

fn unquote_cc_arg(raw: &str) -> Result<String, HttpError> {
    if !raw.starts_with('"') {
        validate_http_token(raw, ERR_HTTP_INVALID_CACHE_CONTROL)?;
        return Ok(raw.to_string());
    }
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| {
            HttpError::new(
                ERR_HTTP_INVALID_CACHE_CONTROL,
                "unterminated quoted argument in Cache-Control",
            )
        })?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let next = chars.next().ok_or_else(|| {
                HttpError::new(
                    ERR_HTTP_INVALID_CACHE_CONTROL,
                    "trailing backslash in Cache-Control quoted string",
                )
            })?;
            out.push(next);
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

/// Inputs for RFC 9111 Section 4.2 freshness lifetime and current-age calculation
/// (all timestamps in Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshnessInput {
    pub request_time_secs: u64,
    pub response_time_secs: u64,
    pub now_secs: u64,
    pub date_header_secs: Option<u64>,
    pub age_header_secs: u64,
    pub expires_secs: Option<u64>,
    pub last_modified_secs: Option<u64>,
    pub status: HttpStatus,
    pub is_shared_cache: bool,
    pub cache_control: CacheControl,
}

/// Output of RFC 9111 Section 4.2 freshness calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreshnessResult {
    pub freshness_lifetime_secs: u64,
    pub current_age_secs: u64,
    pub is_fresh: bool,
    pub remaining_freshness_secs: i64,
}

/// Calculates RFC 9111 Section 4.2 freshness lifetime and current age deterministically.
#[must_use]
pub fn calculate_freshness(input: &FreshnessInput) -> FreshnessResult {
    // RFC 9111 Section 4.2.3: Calculating Age
    let date_val = input.date_header_secs.unwrap_or(input.response_time_secs);
    let apparent_age = input.response_time_secs.saturating_sub(date_val);
    let response_delay = input
        .response_time_secs
        .saturating_sub(input.request_time_secs);
    let corrected_age_value = input.age_header_secs.saturating_add(response_delay);
    let initial_age = apparent_age.max(corrected_age_value);
    let resident_time = input.now_secs.saturating_sub(input.response_time_secs);
    let current_age_secs = initial_age.saturating_add(resident_time);

    // RFC 9111 Section 4.2.1: Calculating Freshness Lifetime
    let cc = &input.cache_control;
    let freshness_lifetime_secs = if cc.no_store || cc.no_cache {
        0
    } else if input.is_shared_cache
        && let Some(s_maxage) = cc.s_maxage
    {
        s_maxage
    } else if let Some(max_age) = cc.max_age {
        max_age
    } else if let Some(expires) = input.expires_secs {
        expires.saturating_sub(date_val)
    } else if input.status.is_heuristically_cacheable()
        && let Some(last_mod) = input.last_modified_secs
    {
        // RFC 9111 Section 4.2.2: 10% of time since Last-Modified
        date_val.saturating_sub(last_mod) / 10
    } else {
        0
    };

    let is_fresh = !cc.no_store && !cc.no_cache && freshness_lifetime_secs > current_age_secs;
    let remaining_freshness_secs = i64::try_from(freshness_lifetime_secs).unwrap_or(i64::MAX)
        - i64::try_from(current_age_secs).unwrap_or(i64::MAX);

    FreshnessResult {
        freshness_lifetime_secs,
        current_age_secs,
        is_fresh,
        remaining_freshness_secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_methods_statuses_and_rejects_crlf_injection() {
        let get = HttpMethod::parse("GET").expect("GET");
        assert!(get.is_safe() && get.is_idempotent() && get.is_cacheable());
        let post = HttpMethod::parse("POST").expect("POST");
        assert!(!post.is_safe() && !post.is_idempotent() && !post.is_cacheable());

        assert_eq!(
            HttpMethod::parse("BAD METHOD").unwrap_err().code,
            ERR_HTTP_INVALID_METHOD
        );
        assert!(
            HttpStatus::new(200)
                .expect("200")
                .is_heuristically_cacheable()
        );
        assert_eq!(
            HttpStatus::new(99).unwrap_err().code,
            ERR_HTTP_INVALID_STATUS
        );

        let mut headers = HttpHeaders::new();
        headers
            .append("Cache-Control", "max-age=60")
            .expect("valid header");
        assert_eq!(
            headers
                .append("X-Evil", "ok\r\nSet-Cookie: admin=1")
                .unwrap_err()
                .code,
            ERR_HTTP_CRLF_INJECTION
        );
        assert_eq!(
            headers.append("Bad\nName", "val").unwrap_err().code,
            ERR_HTTP_CRLF_INJECTION
        );
    }

    #[test]
    fn parses_cache_control_and_computes_rfc9111_freshness() {
        let cc = parse_cache_control(
            r#"public, max-age=120, s-maxage="300", stale-while-revalidate=30"#,
        )
        .expect("parse cache-control");
        assert!(cc.public);
        assert_eq!(cc.max_age, Some(120));
        assert_eq!(cc.s_maxage, Some(300));
        assert_eq!(cc.stale_while_revalidate, Some(30));

        let shared_res = calculate_freshness(&FreshnessInput {
            request_time_secs: 1_000,
            response_time_secs: 1_005,
            now_secs: 1_105,
            date_header_secs: Some(1_005),
            age_header_secs: 10,
            expires_secs: None,
            last_modified_secs: None,
            status: HttpStatus::new(200).expect("200"),
            is_shared_cache: true,
            cache_control: cc.clone(),
        });
        // response_delay = 5, initial_age = 15, resident_time = 100 -> current_age = 115
        assert_eq!(shared_res.current_age_secs, 115);
        assert_eq!(shared_res.freshness_lifetime_secs, 300);
        assert!(shared_res.is_fresh);
        assert_eq!(shared_res.remaining_freshness_secs, 185);

        // Private cache ignores s-maxage and uses max-age=120
        let private_res = calculate_freshness(&FreshnessInput {
            request_time_secs: 1_000,
            response_time_secs: 1_005,
            now_secs: 1_110,
            date_header_secs: Some(1_005),
            age_header_secs: 10,
            expires_secs: None,
            last_modified_secs: None,
            status: HttpStatus::new(200).expect("200"),
            is_shared_cache: false,
            cache_control: cc,
        });
        assert_eq!(private_res.current_age_secs, 120);
        assert_eq!(private_res.freshness_lifetime_secs, 120);
        assert!(!private_res.is_fresh);
    }
}
