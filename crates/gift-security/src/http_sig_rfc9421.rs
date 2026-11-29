// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M4)
//!
//! Deterministic RFC 9421 HTTP Message Signatures (Section 2.3 & 2.5):
//! - Canonical signature base builder (`@method`, `@target-uri`, `@authority`,
//!   HTTP header fields, and `@signature-params`)
//! - Strict `keyid`, `created`, `expires`, and `alg` validation
//! - Constant-time HMAC-SHA256 signing and verification built on [`crate::hkdf_hmac_rfc5869`]
//! - Zero wall-clock calls (explicit `now_unix_s` in [`SigVerifyPolicy`])

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{self, Write as _};

use crate::hkdf_hmac_rfc5869::{SHA256_DIGEST_LEN, hmac_sha256, hmac_sha256_verify};

/// Canonical diagnostic code for invalid RFC 9421 signature parameters.
pub const ERR_HTTP_SIG_INVALID_PARAMS: &str = "E-SEC-HTTPSIG-INVALID-PARAMS";
/// Canonical diagnostic code for missing or unknown covered HTTP components.
pub const ERR_HTTP_SIG_MISSING_COMPONENT: &str = "E-SEC-HTTPSIG-MISSING-COMPONENT";
/// Canonical diagnostic code for expired or future-dated signatures.
pub const ERR_HTTP_SIG_TIMESTAMP: &str = "E-SEC-HTTPSIG-TIMESTAMP";
/// Canonical diagnostic code for failed cryptographic signature verification.
pub const ERR_HTTP_SIG_VERIFICATION_FAILED: &str = "E-SEC-HTTPSIG-VERIFY-FAILED";
/// Canonical diagnostic code for policy-required component coverage violations.
pub const ERR_HTTP_SIG_POLICY_VIOLATION: &str = "E-SEC-HTTPSIG-POLICY";

/// RFC 9421 derived component for the HTTP request method.
pub const COMP_METHOD: &str = "@method";
/// RFC 9421 derived component for the full target URI.
pub const COMP_TARGET_URI: &str = "@target-uri";
/// RFC 9421 derived component for the HTTP authority (`host[:port]`).
pub const COMP_AUTHORITY: &str = "@authority";
/// RFC 9421 reserved signature-parameters component identifier.
pub const COMP_SIGNATURE_PARAMS: &str = "@signature-params";

/// Supported RFC 9421 signature algorithms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpSigAlgorithm {
    /// RFC 9421 Section 3.3.4 `hmac-sha256`.
    HmacSha256,
}

impl HttpSigAlgorithm {
    /// Returns the RFC 9421 wire algorithm identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HmacSha256 => "hmac-sha256",
        }
    }

    /// Parses an RFC 9421 wire algorithm identifier.
    pub fn parse(raw: &str) -> Result<Self, HttpSigError> {
        match raw {
            "hmac-sha256" => Ok(Self::HmacSha256),
            _ => Err(HttpSigError::InvalidParams {
                reason: "unsupported RFC 9421 signature algorithm",
            }),
        }
    }
}

/// Errors produced by RFC 9421 signature base construction and verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpSigError {
    /// Signature metadata parameters failed validation.
    InvalidParams { reason: &'static str },
    /// A covered component was missing from the message or unsupported.
    MissingComponent { component: String },
    /// Signature `created` or `expires` timestamp failed freshness policy.
    TimestampOutOfWindow { reason: &'static str },
    /// Required policy component was not covered by the signature.
    PolicyComponentUncovered { component: String },
    /// Cryptographic HMAC-SHA256 verification failed.
    VerificationFailed,
}

impl HttpSigError {
    /// Returns the canonical diagnostic code for this RFC 9421 error.
    #[must_use]
    pub const fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::InvalidParams { .. } => ERR_HTTP_SIG_INVALID_PARAMS,
            Self::MissingComponent { .. } => ERR_HTTP_SIG_MISSING_COMPONENT,
            Self::TimestampOutOfWindow { .. } => ERR_HTTP_SIG_TIMESTAMP,
            Self::PolicyComponentUncovered { .. } => ERR_HTTP_SIG_POLICY_VIOLATION,
            Self::VerificationFailed => ERR_HTTP_SIG_VERIFICATION_FAILED,
        }
    }
}

impl fmt::Display for HttpSigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidParams { reason } => {
                write!(f, "[{ERR_HTTP_SIG_INVALID_PARAMS}] {reason}")
            }
            Self::MissingComponent { component } => {
                write!(
                    f,
                    "[{ERR_HTTP_SIG_MISSING_COMPONENT}] covered component '{component}' missing or invalid"
                )
            }
            Self::TimestampOutOfWindow { reason } => {
                write!(f, "[{ERR_HTTP_SIG_TIMESTAMP}] {reason}")
            }
            Self::PolicyComponentUncovered { component } => {
                write!(
                    f,
                    "[{ERR_HTTP_SIG_POLICY_VIOLATION}] policy-required component '{component}' not covered"
                )
            }
            Self::VerificationFailed => {
                write!(
                    f,
                    "[{ERR_HTTP_SIG_VERIFICATION_FAILED}] RFC 9421 HMAC-SHA256 signature verification failed"
                )
            }
        }
    }
}

impl Error for HttpSigError {}

/// HTTP message inputs for RFC 9421 canonical signature base construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpSigMessage {
    /// HTTP method (`GET`, `POST`, etc.).
    pub method: String,
    /// Full target URI (`https://example.com/foo?bar=baz`).
    pub target_uri: String,
    /// Target authority (`example.com` or `example.com:8443`).
    pub authority: String,
    /// Lowercase HTTP header fields (`header-name -> canonical field value`).
    pub headers: BTreeMap<String, String>,
}

impl HttpSigMessage {
    /// Constructs a new HTTP signature message with normalized header keys.
    #[must_use]
    pub fn new(
        method: impl Into<String>,
        target_uri: impl Into<String>,
        authority: impl Into<String>,
    ) -> Self {
        Self {
            method: method.into(),
            target_uri: target_uri.into(),
            authority: authority.into(),
            headers: BTreeMap::new(),
        }
    }

    /// Inserts or replaces an HTTP header field, normalizing its name to ASCII lowercase
    /// and trimming surrounding HTTP OWS (`' '` / `'\t'`).
    pub fn insert_header(&mut self, name: &str, value: &str) -> Result<(), HttpSigError> {
        let lower = name.trim().to_ascii_lowercase();
        if !is_valid_header_name(&lower) {
            return Err(HttpSigError::InvalidParams {
                reason: "invalid HTTP header field name",
            });
        }
        let cleaned = value.trim_matches([' ', '\t']);
        if cleaned.bytes().any(|b| b == b'\r' || b == b'\n') {
            return Err(HttpSigError::InvalidParams {
                reason: "HTTP header value contains CR/LF",
            });
        }
        self.headers.insert(lower, cleaned.to_owned());
        Ok(())
    }

    fn resolve_component(&self, component: &str) -> Result<String, HttpSigError> {
        match component {
            COMP_METHOD => {
                let m = self.method.trim();
                if m.is_empty() || !is_valid_http_token(m) {
                    return Err(HttpSigError::MissingComponent {
                        component: COMP_METHOD.to_owned(),
                    });
                }
                Ok(m.to_ascii_uppercase())
            }
            COMP_TARGET_URI => {
                let uri = self.target_uri.trim();
                if uri.is_empty() || has_control_or_crlf(uri) {
                    return Err(HttpSigError::MissingComponent {
                        component: COMP_TARGET_URI.to_owned(),
                    });
                }
                Ok(uri.to_owned())
            }
            COMP_AUTHORITY => {
                let auth = self.authority.trim();
                if auth.is_empty() || has_control_or_crlf(auth) {
                    return Err(HttpSigError::MissingComponent {
                        component: COMP_AUTHORITY.to_owned(),
                    });
                }
                Ok(auth.to_owned())
            }
            other => {
                if other.starts_with('@') {
                    return Err(HttpSigError::MissingComponent {
                        component: other.to_owned(),
                    });
                }
                let lower = other.to_ascii_lowercase();
                if lower != other || !is_valid_header_name(&lower) {
                    return Err(HttpSigError::MissingComponent {
                        component: other.to_owned(),
                    });
                }
                self.headers
                    .get(&lower)
                    .cloned()
                    .ok_or_else(|| HttpSigError::MissingComponent {
                        component: other.to_owned(),
                    })
            }
        }
    }
}

/// RFC 9421 signature parameters metadata (`@signature-params`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureParams {
    /// Ordered list of covered component identifiers (must exclude `@signature-params`).
    pub covered_components: Vec<String>,
    /// Non-empty key identifier (`keyid`).
    pub keyid: String,
    /// Signature creation Unix timestamp in seconds (`created >= 0`).
    pub created: i64,
    /// Optional signature expiration Unix timestamp in seconds (`expires > created`).
    pub expires: Option<i64>,
    /// Signature algorithm (`hmac-sha256`).
    pub alg: HttpSigAlgorithm,
    /// Optional anti-replay nonce.
    pub nonce: Option<String>,
    /// Optional application-specific tag.
    pub tag: Option<String>,
}

impl SignatureParams {
    /// Validates `keyid`, `created`, `expires`, `nonce`, `tag`, and `covered_components`.
    pub fn validate(&self) -> Result<(), HttpSigError> {
        if !is_valid_sf_string(&self.keyid) {
            return Err(HttpSigError::InvalidParams {
                reason: "keyid must be non-empty safe printable ASCII",
            });
        }
        if self.created < 0 {
            return Err(HttpSigError::InvalidParams {
                reason: "created timestamp must be non-negative",
            });
        }
        if let Some(exp) = self.expires
            && exp <= self.created
        {
            return Err(HttpSigError::InvalidParams {
                reason: "expires timestamp must be strictly greater than created",
            });
        }
        if let Some(ref nonce) = self.nonce
            && !is_valid_sf_string(nonce)
        {
            return Err(HttpSigError::InvalidParams {
                reason: "nonce must be non-empty safe printable ASCII",
            });
        }
        if let Some(ref tag) = self.tag
            && !is_valid_sf_string(tag)
        {
            return Err(HttpSigError::InvalidParams {
                reason: "tag must be non-empty safe printable ASCII",
            });
        }

        let mut seen = BTreeSet::new();
        for comp in &self.covered_components {
            if comp == COMP_SIGNATURE_PARAMS {
                return Err(HttpSigError::InvalidParams {
                    reason: "@signature-params must not appear inside covered_components",
                });
            }
            if !is_valid_sf_string(comp) {
                return Err(HttpSigError::InvalidParams {
                    reason: "covered component identifier contains invalid characters",
                });
            }
            if !seen.insert(comp.as_str()) {
                return Err(HttpSigError::InvalidParams {
                    reason: "duplicate covered component in @signature-params",
                });
            }
        }
        Ok(())
    }

    /// Formats the `@signature-params` structured-field value (`(...) ;created=...;keyid=...;alg=...`).
    pub fn format_params_value(&self) -> Result<String, HttpSigError> {
        self.validate()?;
        let mut out = String::with_capacity(128);
        out.push('(');
        for (idx, comp) in self.covered_components.iter().enumerate() {
            if idx > 0 {
                out.push(' ');
            }
            out.push('"');
            out.push_str(comp);
            out.push('"');
        }
        out.push(')');
        let _ = write!(out, ";created={}", self.created);
        if let Some(exp) = self.expires {
            let _ = write!(out, ";expires={exp}");
        }
        let _ = write!(out, ";keyid=\"{}\"", self.keyid);
        let _ = write!(out, ";alg=\"{}\"", self.alg.as_str());
        if let Some(ref nonce) = self.nonce {
            let _ = write!(out, ";nonce=\"{nonce}\"");
        }
        if let Some(ref tag) = self.tag {
            let _ = write!(out, ";tag=\"{tag}\"");
        }
        Ok(out)
    }
}

/// Signed RFC 9421 signature artifact (`Signature-Input` params + raw signature digest bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpSignature {
    /// Label used in `Signature-Input` and `Signature` headers (e.g. `"sig1"`).
    pub label: String,
    /// Validated signature parameters.
    pub params: SignatureParams,
    /// Raw HMAC-SHA256 tag bytes.
    pub signature_bytes: [u8; SHA256_DIGEST_LEN],
}

impl HttpSignature {
    /// Formats the RFC 9421 `Signature-Input` header value (`<label>=<params>`).
    pub fn format_signature_input_header(&self) -> Result<String, HttpSigError> {
        if !is_valid_http_token(&self.label) {
            return Err(HttpSigError::InvalidParams {
                reason: "signature label must be a valid HTTP token",
            });
        }
        let params_val = self.params.format_params_value()?;
        Ok(format!("{}={params_val}", self.label))
    }

    /// Formats the RFC 9421 `Signature` header value (`<label>=:<base64>:`).
    pub fn format_signature_header(&self) -> Result<String, HttpSigError> {
        if !is_valid_http_token(&self.label) {
            return Err(HttpSigError::InvalidParams {
                reason: "signature label must be a valid HTTP token",
            });
        }
        let encoded = encode_base64(&self.signature_bytes);
        Ok(format!("{}=:{encoded}:", self.label))
    }
}

/// Deterministic verification policy for RFC 9421 signatures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigVerifyPolicy {
    /// Explicit evaluation timestamp in Unix seconds (zero wall-clock access).
    pub now_unix_s: i64,
    /// Maximum permitted signature age (`now_unix_s - created <= max_age_s`).
    pub max_age_s: i64,
    /// Maximum permitted future clock skew (`created <= now_unix_s + max_future_skew_s`).
    pub max_future_skew_s: i64,
    /// Components that must be covered by the signature.
    pub required_components: Vec<String>,
}

/// Builds the RFC 9421 Section 2.5 canonical signature base string for `msg` and `params`.
pub fn build_signature_base(
    msg: &HttpSigMessage,
    params: &SignatureParams,
) -> Result<String, HttpSigError> {
    let params_value = params.format_params_value()?;
    let mut base = String::with_capacity(256);
    for comp in &params.covered_components {
        let value = msg.resolve_component(comp)?;
        let _ = writeln!(base, "\"{comp}\": {value}");
    }
    let _ = write!(base, "\"{COMP_SIGNATURE_PARAMS}\": {params_value}");
    Ok(base)
}

/// Signs `msg` with `params` using HMAC-SHA256 (`key`) and default label `"sig1"`.
pub fn sign_hmac_sha256(
    label: &str,
    msg: &HttpSigMessage,
    params: &SignatureParams,
    key: &[u8],
) -> Result<HttpSignature, HttpSigError> {
    if !is_valid_http_token(label) {
        return Err(HttpSigError::InvalidParams {
            reason: "signature label must be a valid HTTP token",
        });
    }
    if key.is_empty() {
        return Err(HttpSigError::InvalidParams {
            reason: "HMAC-SHA256 signing key must be non-empty",
        });
    }
    let base = build_signature_base(msg, params)?;
    let tag = hmac_sha256(key, base.as_bytes());
    Ok(HttpSignature {
        label: label.to_owned(),
        params: params.clone(),
        signature_bytes: tag,
    })
}

/// Verifies `sig` over `msg` using `key` under deterministic freshness and coverage `policy`.
pub fn verify_hmac_sha256(
    msg: &HttpSigMessage,
    sig: &HttpSignature,
    key: &[u8],
    policy: &SigVerifyPolicy,
) -> Result<(), HttpSigError> {
    if key.is_empty() {
        return Err(HttpSigError::InvalidParams {
            reason: "HMAC-SHA256 verification key must be non-empty",
        });
    }
    if policy.max_age_s < 0 || policy.max_future_skew_s < 0 {
        return Err(HttpSigError::InvalidParams {
            reason: "verification policy age/skew bounds must be non-negative",
        });
    }
    sig.params.validate()?;

    let max_created = policy.now_unix_s.saturating_add(policy.max_future_skew_s);
    if sig.params.created > max_created {
        return Err(HttpSigError::TimestampOutOfWindow {
            reason: "signature created timestamp exceeds future skew allowance",
        });
    }
    let min_created = policy.now_unix_s.saturating_sub(policy.max_age_s);
    if sig.params.created < min_created {
        return Err(HttpSigError::TimestampOutOfWindow {
            reason: "signature created timestamp is older than max_age_s",
        });
    }
    if let Some(exp) = sig.params.expires
        && policy.now_unix_s > exp
    {
        return Err(HttpSigError::TimestampOutOfWindow {
            reason: "signature has passed its expires timestamp",
        });
    }

    for req in &policy.required_components {
        if !sig.params.covered_components.iter().any(|c| c == req) {
            return Err(HttpSigError::PolicyComponentUncovered {
                component: req.clone(),
            });
        }
    }

    let base = build_signature_base(msg, &sig.params)?;
    if !hmac_sha256_verify(key, base.as_bytes(), &sig.signature_bytes) {
        return Err(HttpSigError::VerificationFailed);
    }
    Ok(())
}

/// Encodes `input` bytes using standard RFC 4648 Base64 without slice indexing.
#[must_use]
pub fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let (chunks, rem) = input.as_chunks::<3>();
    for &[a, b, c] in chunks {
        out.push(b64_char(a >> 2));
        out.push(b64_char(((a & 0x03) << 4) | (b >> 4)));
        out.push(b64_char(((b & 0x0F) << 2) | (c >> 6)));
        out.push(b64_char(c & 0x3F));
    }
    match rem {
        [] => {}
        [a] => {
            out.push(b64_char(a >> 2));
            out.push(b64_char((a & 0x03) << 4));
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            out.push(b64_char(a >> 2));
            out.push(b64_char(((a & 0x03) << 4) | (b >> 4)));
            out.push(b64_char((b & 0x0F) << 2));
            out.push('=');
        }
        _ => {}
    }
    out
}

#[must_use]
const fn b64_char(val: u8) -> char {
    match val {
        0..=25 => (b'A' + val) as char,
        26..=51 => (b'a' + (val - 26)) as char,
        52..=61 => (b'0' + (val - 52)) as char,
        62 => '+',
        63 => '/',
        _ => '=',
    }
}

#[must_use]
fn is_valid_sf_string(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| (0x20..=0x7E).contains(&b) && b != b'"' && b != b'\\')
}

#[must_use]
fn has_control_or_crlf(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 || b == 0x7F)
}

#[must_use]
fn is_valid_http_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| {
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
        })
}

#[must_use]
fn is_valid_header_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('@')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod http_sig_rfc9421_tests {
    use super::*;

    #[test]
    fn canonical_signature_base_and_hmac_sha256_roundtrip() {
        let mut msg =
            HttpSigMessage::new("post", "https://example.com/foo?param=Value", "example.com");
        msg.insert_header("Content-Type", "application/json")
            .expect("header");

        let params = SignatureParams {
            covered_components: vec![
                COMP_METHOD.to_owned(),
                COMP_TARGET_URI.to_owned(),
                COMP_AUTHORITY.to_owned(),
                "content-type".to_owned(),
            ],
            keyid: "test-shared-secret".to_owned(),
            created: 1_700_000_000,
            expires: Some(1_700_000_300),
            alg: HttpSigAlgorithm::HmacSha256,
            nonce: Some("n-42".to_owned()),
            tag: None,
        };

        let base = build_signature_base(&msg, &params).expect("signature base");
        assert_eq!(
            base,
            concat!(
                "\"@method\": POST\n",
                "\"@target-uri\": https://example.com/foo?param=Value\n",
                "\"@authority\": example.com\n",
                "\"content-type\": application/json\n",
                "\"@signature-params\": (\"@method\" \"@target-uri\" \"@authority\" \"content-type\");created=1700000000;expires=1700000300;keyid=\"test-shared-secret\";alg=\"hmac-sha256\";nonce=\"n-42\""
            )
        );

        let key = b"super-secret-rfc9421-hmac-key-32";
        let sig = sign_hmac_sha256("sig1", &msg, &params, key).expect("sign");
        assert!(
            sig.format_signature_input_header()
                .expect("sig input")
                .starts_with("sig1=(")
        );
        assert!(
            sig.format_signature_header()
                .expect("sig header")
                .starts_with("sig1=:")
        );

        let policy = SigVerifyPolicy {
            now_unix_s: 1_700_000_050,
            max_age_s: 300,
            max_future_skew_s: 30,
            required_components: vec![COMP_METHOD.to_owned(), COMP_AUTHORITY.to_owned()],
        };
        verify_hmac_sha256(&msg, &sig, key, &policy).expect("verify");

        // Tampering with authority fails verification
        let mut tampered = msg.clone();
        tampered.authority = "evil.example".to_owned();
        assert_eq!(
            verify_hmac_sha256(&tampered, &sig, key, &policy).unwrap_err(),
            HttpSigError::VerificationFailed
        );

        // Expired timestamp fails verification
        let expired_policy = SigVerifyPolicy {
            now_unix_s: 1_700_000_400,
            max_age_s: 600,
            max_future_skew_s: 30,
            required_components: vec![],
        };
        assert_eq!(
            verify_hmac_sha256(&msg, &sig, key, &expired_policy)
                .unwrap_err()
                .diagnostic_code(),
            ERR_HTTP_SIG_TIMESTAMP
        );
    }

    #[test]
    fn rejects_invalid_params_and_missing_required_components() {
        let msg = HttpSigMessage::new("GET", "https://gift.dev/", "gift.dev");
        let bad_params = SignatureParams {
            covered_components: vec![COMP_SIGNATURE_PARAMS.to_owned()],
            keyid: "k1".to_owned(),
            created: 100,
            expires: None,
            alg: HttpSigAlgorithm::HmacSha256,
            nonce: None,
            tag: None,
        };
        assert_eq!(
            build_signature_base(&msg, &bad_params)
                .unwrap_err()
                .diagnostic_code(),
            ERR_HTTP_SIG_INVALID_PARAMS
        );

        let good_params = SignatureParams {
            covered_components: vec![COMP_METHOD.to_owned()],
            keyid: "k1".to_owned(),
            created: 100,
            expires: None,
            alg: HttpSigAlgorithm::HmacSha256,
            nonce: None,
            tag: None,
        };
        let sig = sign_hmac_sha256("sig1", &msg, &good_params, b"key").expect("sign");
        let strict_policy = SigVerifyPolicy {
            now_unix_s: 110,
            max_age_s: 60,
            max_future_skew_s: 5,
            required_components: vec![COMP_AUTHORITY.to_owned()],
        };
        assert_eq!(
            verify_hmac_sha256(&msg, &sig, b"key", &strict_policy)
                .unwrap_err()
                .diagnostic_code(),
            ERR_HTTP_SIG_POLICY_VIOLATION
        );
    }
}
