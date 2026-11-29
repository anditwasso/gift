// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M3)
//!
//! Audited `sota-wheels` cryptographic and JWT validation bridges for `gift-security`.
//!
//! Provides:
//! - Constant-time byte-slice equality backed by `subtle::ConstantTimeEq`.
//! - Deterministic `jsonwebtoken::Validation` construction from canonical `BTreeSet` inputs.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use jsonwebtoken::{Algorithm, Validation};
use subtle::ConstantTimeEq;

/// Constant-time byte-slice equality backed by `subtle::ConstantTimeEq`.
///
/// Returns `true` if and only if `a` and `b` have equal length and identical bytes.
#[must_use]
pub fn ct_eq_subtle(a: &[u8], b: &[u8]) -> bool {
    bool::from(a.ct_eq(b))
}

/// Deterministic configuration for constructing a [`jsonwebtoken::Validation`] policy.
///
/// Uses ordered [`BTreeSet`] collections so issuer, audience, and required-claim sets
/// are materialized in canonical lexicographical order before being passed to
/// `jsonwebtoken`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JwtValidationConfig {
    /// Allowed signature verification algorithm (pinned to a single algorithm).
    pub algorithm: Algorithm,
    /// Clock-skew leeway in seconds applied to `exp` and `nbf` checks.
    pub leeway_secs: u64,
    /// Whether the `exp` (expiration time) claim must be validated.
    pub validate_exp: bool,
    /// Whether the `nbf` (not before) claim must be validated.
    pub validate_nbf: bool,
    /// Accepted `iss` (issuer) values; empty disables issuer pinning.
    pub issuers: BTreeSet<String>,
    /// Accepted `aud` (audience) values; empty disables audience validation.
    pub audiences: BTreeSet<String>,
    /// Optional pinned `sub` (subject) value.
    pub subject: Option<String>,
    /// Required JWT registered claim names (e.g. `"exp"`, `"iss"`, `"sub"`).
    pub required_claims: BTreeSet<String>,
}

impl Default for JwtValidationConfig {
    fn default() -> Self {
        let mut required_claims = BTreeSet::new();
        required_claims.insert(String::from("exp"));
        required_claims.insert(String::from("iss"));
        required_claims.insert(String::from("sub"));

        Self {
            algorithm: Algorithm::EdDSA,
            leeway_secs: 0,
            validate_exp: true,
            validate_nbf: true,
            issuers: BTreeSet::new(),
            audiences: BTreeSet::new(),
            subject: None,
            required_claims,
        }
    }
}

impl JwtValidationConfig {
    /// Creates a hardened default configuration pinned to `algorithm`.
    #[must_use]
    pub fn new(algorithm: Algorithm) -> Self {
        Self {
            algorithm,
            ..Self::default()
        }
    }

    /// Sets the clock-skew leeway in seconds.
    #[must_use]
    pub fn with_leeway_secs(mut self, leeway_secs: u64) -> Self {
        self.leeway_secs = leeway_secs;
        self
    }

    /// Configures whether `exp` validation is enforced.
    #[must_use]
    pub fn with_validate_exp(mut self, validate_exp: bool) -> Self {
        self.validate_exp = validate_exp;
        self
    }

    /// Configures whether `nbf` validation is enforced.
    #[must_use]
    pub fn with_validate_nbf(mut self, validate_nbf: bool) -> Self {
        self.validate_nbf = validate_nbf;
        self
    }

    /// Adds an accepted `iss` (issuer) value.
    #[must_use]
    pub fn with_issuer(mut self, issuer: impl Into<String>) -> Self {
        self.issuers.insert(issuer.into());
        self
    }

    /// Adds an accepted `aud` (audience) value.
    #[must_use]
    pub fn with_audience(mut self, audience: impl Into<String>) -> Self {
        self.audiences.insert(audience.into());
        self
    }

    /// Pins the expected `sub` (subject) claim.
    #[must_use]
    pub fn with_subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// Adds a required claim name (such as `"exp"`, `"nbf"`, `"iss"`, `"aud"`, or `"sub"`).
    #[must_use]
    pub fn with_required_claim(mut self, claim: impl Into<String>) -> Self {
        self.required_claims.insert(claim.into());
        self
    }

    /// Materializes a [`jsonwebtoken::Validation`] instance from this configuration.
    #[must_use]
    pub fn build(&self) -> Validation {
        build_jwt_validation(self)
    }
}

/// Deterministically builds a [`jsonwebtoken::Validation`] policy from `config`.
///
/// Algorithm pinning, clock-skew leeway, temporal claim checks, issuer/audience sets,
/// optional subject pinning, and required claim names are applied in canonical order.
#[must_use]
pub fn build_jwt_validation(config: &JwtValidationConfig) -> Validation {
    let mut validation = Validation::new(config.algorithm);
    validation.leeway = config.leeway_secs;
    validation.validate_exp = config.validate_exp;
    validation.validate_nbf = config.validate_nbf;
    validation.sub = config.subject.clone();

    if !config.issuers.is_empty() {
        let issuers: Vec<&str> = config.issuers.iter().map(String::as_str).collect();
        validation.set_issuer(&issuers);
    }

    if config.audiences.is_empty() {
        validation.validate_aud = false;
    } else {
        validation.validate_aud = true;
        let audiences: Vec<&str> = config.audiences.iter().map(String::as_str).collect();
        validation.set_audience(&audiences);
    }

    let required_claims: Vec<&str> = config.required_claims.iter().map(String::as_str).collect();
    validation.set_required_spec_claims(&required_claims);

    validation
}

#[cfg(test)]
mod tests {
    use super::{JwtValidationConfig, build_jwt_validation, ct_eq_subtle};
    use jsonwebtoken::Algorithm;

    #[test]
    fn ct_eq_subtle_handles_equal_unequal_and_length_mismatch() {
        assert!(ct_eq_subtle(b"", b""));
        assert!(ct_eq_subtle(b"gift-secret-token", b"gift-secret-token"));
        assert!(!ct_eq_subtle(b"gift-secret-token", b"gift-secret-tokeN"));
        assert!(!ct_eq_subtle(b"gift-secret", b"gift-secret-token"));
        assert!(!ct_eq_subtle(b"", b"a"));
    }

    #[test]
    fn build_jwt_validation_defaults_are_hardened() {
        let config = JwtValidationConfig::default();
        let validation = build_jwt_validation(&config);

        assert_eq!(validation.algorithms, vec![Algorithm::EdDSA]);
        assert_eq!(validation.leeway, 0);
        assert!(validation.validate_exp);
        assert!(validation.validate_nbf);
        assert!(!validation.validate_aud);
        assert!(validation.iss.is_none());
        assert!(validation.aud.is_none());
        assert!(validation.sub.is_none());
        assert!(validation.required_spec_claims.contains("exp"));
        assert!(validation.required_spec_claims.contains("iss"));
        assert!(validation.required_spec_claims.contains("sub"));
    }

    #[test]
    fn build_jwt_validation_applies_deterministic_pinned_policy() {
        let config = JwtValidationConfig::new(Algorithm::ES256)
            .with_leeway_secs(15)
            .with_validate_exp(true)
            .with_validate_nbf(true)
            .with_issuer("https://auth.gift.example")
            .with_issuer("https://auth-backup.gift.example")
            .with_audience("gift-ledger-api")
            .with_subject("svc-settlement")
            .with_required_claim("nbf");

        let validation = config.build();

        assert_eq!(validation.algorithms, vec![Algorithm::ES256]);
        assert_eq!(validation.leeway, 15);
        assert!(validation.validate_exp);
        assert!(validation.validate_nbf);
        assert!(validation.validate_aud);
        assert_eq!(validation.sub.as_deref(), Some("svc-settlement"));
        assert!(
            validation
                .iss
                .as_ref()
                .is_some_and(|iss| iss.contains("https://auth.gift.example")
                    && iss.contains("https://auth-backup.gift.example"))
        );
        assert!(
            validation
                .aud
                .as_ref()
                .is_some_and(|aud| aud.contains("gift-ledger-api"))
        );
        assert!(validation.required_spec_claims.contains("exp"));
        assert!(validation.required_spec_claims.contains("nbf"));
        assert!(validation.required_spec_claims.contains("iss"));
        assert!(validation.required_spec_claims.contains("sub"));
    }
}
