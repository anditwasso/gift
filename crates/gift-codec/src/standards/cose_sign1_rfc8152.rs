// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! RFC 8152 Section 4.2 & 4.4 `COSE_Sign1` deterministic envelope codec and
//! `Sig_structure` CBOR encoder/decoder backed by canonical RFC 8949 CBOR.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use crate::standards::cbor_seq_cddl::{CborError, CborLimits, CborValue, decode_cbor, encode_cbor};

/// CBOR tag number for `COSE_Sign1` (RFC 8152 Section 4.2: `#6.18(...)`).
pub const COSE_SIGN1_CBOR_TAG: u64 = 18;

/// Context string for `COSE_Sign1` `Sig_structure` (RFC 8152 Section 4.4).
pub const COSE_CONTEXT_SIGNATURE1: &str = "Signature1";

/// RFC 8152 Table 2 common header parameter labels.
pub const COSE_HEADER_ALG: i128 = 1;
pub const COSE_HEADER_CRIT: i128 = 2;
pub const COSE_HEADER_CONTENT_TYPE: i128 = 3;
pub const COSE_HEADER_KID: i128 = 4;
pub const COSE_HEADER_IV: i128 = 5;
pub const COSE_HEADER_PARTIAL_IV: i128 = 6;

/// Canonical diagnostic code for underlying RFC 8949 CBOR codec errors.
pub const ERR_COSE_CBOR: &str = "E-CODEC-COSE-CBOR";
/// Canonical diagnostic code for missing or mismatched `#6.18` `COSE_Sign1` CBOR tag.
pub const ERR_COSE_INVALID_TAG: &str = "E-CODEC-COSE-INVALID-TAG";
/// Canonical diagnostic code for malformed `COSE_Sign1` array or header types.
pub const ERR_COSE_INVALID_STRUCTURE: &str = "E-CODEC-COSE-INVALID-STRUCTURE";
/// Canonical diagnostic code for duplicate header labels within or across header buckets.
pub const ERR_COSE_DUPLICATE_HEADER: &str = "E-CODEC-COSE-DUPLICATE-HEADER";
/// Canonical diagnostic code for non-canonical empty protected header map (`h'a0'` instead of `h''`).
pub const ERR_COSE_NON_CANONICAL_EMPTY_PROTECTED: &str = "E-CODEC-COSE-NON-CANONICAL-PROTECTED";
/// Canonical diagnostic code for detached payload envelopes verified/signed without external payload.
pub const ERR_COSE_MISSING_PAYLOAD: &str = "E-CODEC-COSE-MISSING-PAYLOAD";
/// Canonical diagnostic code for rejected cryptographic `COSE_Sign1` signature verification.
pub const ERR_COSE_SIGNATURE_REJECTED: &str = "E-CODEC-COSE-SIGNATURE-REJECTED";
/// Canonical diagnostic code for missing or mismatched pinned protected-header `alg` parameter.
pub const ERR_COSE_ALGORITHM_MISMATCH: &str = "E-CODEC-COSE-ALGORITHM-MISMATCH";

/// Structured error returned by RFC 8152 `COSE_Sign1` operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoseError {
    pub code: &'static str,
    pub message: String,
}

impl CoseError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Returns the canonical diagnostic code for this `COSE_Sign1` error,
    /// aligned with `gift-security` error conventions.
    #[must_use]
    pub const fn diagnostic_code(&self) -> &'static str {
        self.code
    }
}

impl From<CborError> for CoseError {
    fn from(err: CborError) -> Self {
        Self::new(ERR_COSE_CBOR, err.to_string())
    }
}

impl fmt::Display for CoseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for CoseError {}

/// Standard COSE algorithm identifiers (RFC 8152 / IANA COSE Algorithms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoseAlgorithm {
    HmacSha256,
    Es256,
    EdDsa,
    Es384,
    Es512,
    Custom(i128),
}

impl CoseAlgorithm {
    #[must_use]
    pub const fn to_id(self) -> i128 {
        match self {
            Self::HmacSha256 => 5,
            Self::Es256 => -7,
            Self::EdDsa => -8,
            Self::Es384 => -35,
            Self::Es512 => -36,
            Self::Custom(n) => n,
        }
    }

    #[must_use]
    pub const fn from_id(id: i128) -> Self {
        match id {
            5 => Self::HmacSha256,
            -7 => Self::Es256,
            -8 => Self::EdDsa,
            -35 => Self::Es384,
            -36 => Self::Es512,
            other => Self::Custom(other),
        }
    }
}

/// COSE header parameter label (`int` or `tstr` per RFC 8152 Section 1.5).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoseHeaderKey {
    Int(i128),
    Text(String),
}

impl CoseHeaderKey {
    fn to_cbor(&self) -> Result<CborValue, CoseError> {
        match self {
            Self::Int(n) => Ok(CborValue::from_i128(*n)?),
            Self::Text(s) => Ok(CborValue::Text(s.clone())),
        }
    }

    fn from_cbor(val: &CborValue) -> Result<Self, CoseError> {
        if let Some(n) = val.as_i128() {
            return Ok(Self::Int(n));
        }
        if let CborValue::Text(s) = val {
            return Ok(Self::Text(s.clone()));
        }
        Err(CoseError::new(
            ERR_COSE_INVALID_STRUCTURE,
            "COSE header map keys must be integers or text strings",
        ))
    }
}

/// Deterministic COSE header parameter bucket (`BTreeMap<CoseHeaderKey, CborValue>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoseHeaders {
    pub params: BTreeMap<CoseHeaderKey, CborValue>,
}

impl CoseHeaders {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_int(&mut self, label: i128, value: CborValue) {
        self.params.insert(CoseHeaderKey::Int(label), value);
    }

    pub fn insert_text(&mut self, label: impl Into<String>, value: CborValue) {
        self.params.insert(CoseHeaderKey::Text(label.into()), value);
    }

    pub fn set_algorithm(&mut self, alg: CoseAlgorithm) -> Result<(), CoseError> {
        let val = CborValue::from_i128(alg.to_id())?;
        self.insert_int(COSE_HEADER_ALG, val);
        Ok(())
    }

    #[must_use]
    pub fn algorithm(&self) -> Option<CoseAlgorithm> {
        self.params
            .get(&CoseHeaderKey::Int(COSE_HEADER_ALG))
            .and_then(CborValue::as_i128)
            .map(CoseAlgorithm::from_id)
    }

    pub fn set_kid(&mut self, kid: Vec<u8>) {
        self.insert_int(COSE_HEADER_KID, CborValue::Bytes(kid));
    }

    #[must_use]
    pub fn kid(&self) -> Option<&[u8]> {
        match self.params.get(&CoseHeaderKey::Int(COSE_HEADER_KID)) {
            Some(CborValue::Bytes(b)) => Some(b.as_slice()),
            _ => None,
        }
    }

    fn to_cbor_map(&self) -> Result<CborValue, CoseError> {
        let mut entries = Vec::with_capacity(self.params.len());
        for (k, v) in &self.params {
            entries.push((k.to_cbor()?, v.clone()));
        }
        Ok(CborValue::Map(entries))
    }

    fn from_cbor_map(val: &CborValue) -> Result<Self, CoseError> {
        let CborValue::Map(entries) = val else {
            return Err(CoseError::new(
                ERR_COSE_INVALID_STRUCTURE,
                "COSE header bucket must be a CBOR map",
            ));
        };
        let mut params = BTreeMap::new();
        for (k, v) in entries {
            let key = CoseHeaderKey::from_cbor(k)?;
            if params.insert(key, v.clone()).is_some() {
                return Err(CoseError::new(
                    ERR_COSE_DUPLICATE_HEADER,
                    "duplicate header label in COSE header map",
                ));
            }
        }
        Ok(Self { params })
    }
}

/// RFC 8152 Section 4.2 `COSE_Sign1` single-signer envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoseSign1 {
    pub protected: CoseHeaders,
    pub unprotected: CoseHeaders,
    /// Embedded payload (`Some`) or detached payload (`None`, encoded as CBOR `null`).
    pub payload: Option<Vec<u8>>,
    pub signature: Vec<u8>,
}

impl CoseSign1 {
    /// Creates a new [`CoseSign1`] envelope after checking header bucket disjointness.
    pub fn new(
        protected: CoseHeaders,
        unprotected: CoseHeaders,
        payload: Option<Vec<u8>>,
        signature: Vec<u8>,
    ) -> Result<Self, CoseError> {
        ensure_disjoint_headers(&protected, &unprotected)?;
        Ok(Self {
            protected,
            unprotected,
            payload,
            signature,
        })
    }

    /// Encodes `protected` headers per RFC 8152 Section 3:
    /// an empty header map encodes as empty `b""` (`h''`), otherwise deterministic CBOR map bytes.
    pub fn encode_protected_bstr(&self, limits: &CborLimits) -> Result<Vec<u8>, CoseError> {
        ensure_disjoint_headers(&self.protected, &self.unprotected)?;
        if self.protected.params.is_empty() {
            return Ok(Vec::new());
        }
        let map = self.protected.to_cbor_map()?;
        Ok(encode_cbor(&map, limits)?)
    }

    /// Encodes the RFC 8152 Section 4.4 `Sig_structure` CBOR bytes to be signed or verified:
    /// `["Signature1", body_protected_bstr, external_aad_bstr, payload_bstr]`.
    pub fn sig_structure_cbor(
        &self,
        external_aad: &[u8],
        detached_payload: Option<&[u8]>,
        limits: &CborLimits,
    ) -> Result<Vec<u8>, CoseError> {
        let effective_payload = match (&self.payload, detached_payload) {
            (Some(embedded), None) => embedded.as_slice(),
            (None, Some(detached)) => detached,
            (Some(_), Some(_)) => {
                return Err(CoseError::new(
                    ERR_COSE_INVALID_STRUCTURE,
                    "cannot pass detached_payload when COSE_Sign1 already embeds payload",
                ));
            }
            (None, None) => {
                return Err(CoseError::new(
                    ERR_COSE_MISSING_PAYLOAD,
                    "COSE_Sign1 has detached payload (null) and no detached_payload was supplied",
                ));
            }
        };

        let protected_bstr = self.encode_protected_bstr(limits)?;
        let sig_struct = CborValue::Array(vec![
            CborValue::Text(COSE_CONTEXT_SIGNATURE1.to_string()),
            CborValue::Bytes(protected_bstr),
            CborValue::Bytes(external_aad.to_vec()),
            CborValue::Bytes(effective_payload.to_vec()),
        ]);
        Ok(encode_cbor(&sig_struct, limits)?)
    }

    /// Signs the canonical `Sig_structure` using `signer` and stores the resulting signature.
    pub fn sign_with<F>(
        &mut self,
        external_aad: &[u8],
        detached_payload: Option<&[u8]>,
        limits: &CborLimits,
        signer: F,
    ) -> Result<(), CoseError>
    where
        F: FnOnce(&[u8]) -> Result<Vec<u8>, CoseError>,
    {
        let tbs = self.sig_structure_cbor(external_aad, detached_payload, limits)?;
        self.signature = signer(&tbs)?;
        Ok(())
    }

    /// Verifies `self.signature` over the canonical `Sig_structure` using `verifier`.
    pub fn verify_with<F>(
        &self,
        external_aad: &[u8],
        detached_payload: Option<&[u8]>,
        limits: &CborLimits,
        verifier: F,
    ) -> Result<(), CoseError>
    where
        F: FnOnce(&[u8], &[u8]) -> bool,
    {
        let tbs = self.sig_structure_cbor(external_aad, detached_payload, limits)?;
        if verifier(&tbs, &self.signature) {
            Ok(())
        } else {
            Err(CoseError::new(
                ERR_COSE_SIGNATURE_REJECTED,
                "COSE_Sign1 signature verification failed",
            ))
        }
    }

    /// Verifies that the protected header pins `expected_alg` (preventing
    /// algorithm-confusion downgrades, aligned with `gift-security` signing
    /// policies) before delegating to [`Self::verify_with`].
    pub fn verify_with_pinned_algorithm<F>(
        &self,
        expected_alg: CoseAlgorithm,
        external_aad: &[u8],
        detached_payload: Option<&[u8]>,
        limits: &CborLimits,
        verifier: F,
    ) -> Result<(), CoseError>
    where
        F: FnOnce(&[u8], &[u8]) -> bool,
    {
        if self.protected.algorithm() != Some(expected_alg) {
            return Err(CoseError::new(
                ERR_COSE_ALGORITHM_MISMATCH,
                format!(
                    "COSE_Sign1 protected alg mismatch: expected {:?}, got {:?}",
                    expected_alg,
                    self.protected.algorithm()
                ),
            ));
        }
        self.verify_with(external_aad, detached_payload, limits, verifier)
    }

    fn to_cbor_array(&self, limits: &CborLimits) -> Result<CborValue, CoseError> {
        let protected_bstr = self.encode_protected_bstr(limits)?;
        let unprotected_map = self.unprotected.to_cbor_map()?;
        let payload_cbor = match &self.payload {
            Some(p) => CborValue::Bytes(p.clone()),
            None => CborValue::Null,
        };
        Ok(CborValue::Array(vec![
            CborValue::Bytes(protected_bstr),
            unprotected_map,
            payload_cbor,
            CborValue::Bytes(self.signature.clone()),
        ]))
    }

    /// Encodes as an untagged `COSE_Sign1` 4-element CBOR array.
    pub fn encode_untagged(&self, limits: &CborLimits) -> Result<Vec<u8>, CoseError> {
        let arr = self.to_cbor_array(limits)?;
        Ok(encode_cbor(&arr, limits)?)
    }

    /// Encodes as a `#6.18(...)` CBOR-tagged `COSE_Sign1` structure.
    pub fn encode_tagged(&self, limits: &CborLimits) -> Result<Vec<u8>, CoseError> {
        let arr = self.to_cbor_array(limits)?;
        let tagged = CborValue::Tag(COSE_SIGN1_CBOR_TAG, Box::new(arr));
        Ok(encode_cbor(&tagged, limits)?)
    }

    /// Decodes a `COSE_Sign1` envelope from CBOR bytes.
    pub fn decode(
        bytes: &[u8],
        require_tag_18: bool,
        limits: &CborLimits,
    ) -> Result<Self, CoseError> {
        let root = decode_cbor(bytes, limits)?;
        let body = match root {
            CborValue::Tag(tag, inner) => {
                if tag != COSE_SIGN1_CBOR_TAG {
                    return Err(CoseError::new(
                        ERR_COSE_INVALID_TAG,
                        format!("expected COSE_Sign1 tag #{COSE_SIGN1_CBOR_TAG}, got #{tag}"),
                    ));
                }
                *inner
            }
            other => {
                if require_tag_18 {
                    return Err(CoseError::new(
                        ERR_COSE_INVALID_TAG,
                        "COSE_Sign1 requires CBOR tag #6.18",
                    ));
                }
                other
            }
        };

        let CborValue::Array(items) = body else {
            return Err(CoseError::new(
                ERR_COSE_INVALID_STRUCTURE,
                "COSE_Sign1 must be a 4-element CBOR array",
            ));
        };
        let [prot_val, unprot_val, payload_val, sig_val]: [CborValue; 4] =
            items.try_into().map_err(|_| {
                CoseError::new(
                    ERR_COSE_INVALID_STRUCTURE,
                    "COSE_Sign1 array must have exactly 4 elements",
                )
            })?;

        let CborValue::Bytes(prot_bytes) = prot_val else {
            return Err(CoseError::new(
                ERR_COSE_INVALID_STRUCTURE,
                "COSE_Sign1 protected field must be a byte string",
            ));
        };
        let protected = if prot_bytes.is_empty() {
            CoseHeaders::new()
        } else {
            if prot_bytes == [0xA0] {
                return Err(CoseError::new(
                    ERR_COSE_NON_CANONICAL_EMPTY_PROTECTED,
                    "empty COSE protected headers MUST encode as h'' rather than empty map h'a0'",
                ));
            }
            let prot_cbor = decode_cbor(&prot_bytes, limits)?;
            CoseHeaders::from_cbor_map(&prot_cbor)?
        };

        let unprotected = CoseHeaders::from_cbor_map(&unprot_val)?;
        ensure_disjoint_headers(&protected, &unprotected)?;

        let payload = match payload_val {
            CborValue::Bytes(p) => Some(p),
            CborValue::Null => None,
            _ => {
                return Err(CoseError::new(
                    ERR_COSE_INVALID_STRUCTURE,
                    "COSE_Sign1 payload must be a byte string or null",
                ));
            }
        };

        let CborValue::Bytes(signature) = sig_val else {
            return Err(CoseError::new(
                ERR_COSE_INVALID_STRUCTURE,
                "COSE_Sign1 signature must be a byte string",
            ));
        };

        Ok(Self {
            protected,
            unprotected,
            payload,
            signature,
        })
    }
}

fn ensure_disjoint_headers(
    protected: &CoseHeaders,
    unprotected: &CoseHeaders,
) -> Result<(), CoseError> {
    for key in protected.params.keys() {
        if unprotected.params.contains_key(key) {
            return Err(CoseError::new(
                ERR_COSE_DUPLICATE_HEADER,
                "COSE header label duplicated across protected and unprotected buckets",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cose_sign1_tagged_roundtrip_and_sig_structure_determinism() {
        let limits = CborLimits::default();
        let mut protected = CoseHeaders::new();
        protected
            .set_algorithm(CoseAlgorithm::EdDsa)
            .expect("set alg");
        let mut unprotected = CoseHeaders::new();
        unprotected.set_kid(b"key-2026-01".to_vec());

        let mut env = CoseSign1::new(
            protected,
            unprotected,
            Some(b"gift-attestation".to_vec()),
            Vec::new(),
        )
        .expect("new envelope");

        // Deterministic synthetic signer (prefix + Blake3 digest of Sig_structure)
        env.sign_with(b"aad-v1", None, &limits, |tbs| {
            let hash = blake3::hash(tbs);
            Ok(hash.as_bytes().to_vec())
        })
        .expect("sign");

        let wire = env.encode_tagged(&limits).expect("encode tagged");
        let decoded = CoseSign1::decode(&wire, true, &limits).expect("decode tagged");
        assert_eq!(decoded, env);
        assert_eq!(decoded.protected.algorithm(), Some(CoseAlgorithm::EdDsa));
        assert_eq!(decoded.unprotected.kid(), Some(b"key-2026-01".as_slice()));

        assert_eq!(
            decoded.verify_with(b"aad-v1", None, &limits, |tbs, sig| {
                blake3::hash(tbs).as_bytes() == sig
            }),
            Ok(())
        );
        assert_eq!(
            decoded
                .verify_with(b"wrong-aad", None, &limits, |tbs, sig| {
                    blake3::hash(tbs).as_bytes() == sig
                })
                .unwrap_err()
                .diagnostic_code(),
            ERR_COSE_SIGNATURE_REJECTED
        );
    }

    #[test]
    fn rejects_empty_map_a0_protected_and_duplicate_header_labels() {
        let limits = CborLimits::default();
        let mut prot = CoseHeaders::new();
        prot.set_algorithm(CoseAlgorithm::Es256).expect("alg");
        let mut unprot = CoseHeaders::new();
        unprot.set_algorithm(CoseAlgorithm::Es256).expect("alg");
        assert_eq!(
            CoseSign1::new(prot, unprot, Some(b"x".to_vec()), vec![1, 2])
                .unwrap_err()
                .diagnostic_code(),
            ERR_COSE_DUPLICATE_HEADER
        );

        // Manually construct #6.18([h'a0', {}, h'01', h'02']) -> rejected per RFC 8152 Section 3
        let bad_cbor = CborValue::Tag(
            18,
            Box::new(CborValue::Array(vec![
                CborValue::Bytes(vec![0xA0]),
                CborValue::Map(Vec::new()),
                CborValue::Bytes(vec![1]),
                CborValue::Bytes(vec![2]),
            ])),
        );
        let bad_bytes = encode_cbor(&bad_cbor, &limits).expect("encode");
        assert_eq!(
            CoseSign1::decode(&bad_bytes, true, &limits)
                .unwrap_err()
                .diagnostic_code(),
            ERR_COSE_NON_CANONICAL_EMPTY_PROTECTED
        );
    }

    #[test]
    fn verify_with_pinned_algorithm_enforces_protected_header_alg() {
        let limits = CborLimits::default();
        let mut protected = CoseHeaders::new();
        protected
            .set_algorithm(CoseAlgorithm::EdDsa)
            .expect("set alg");
        let mut env = CoseSign1::new(
            protected,
            CoseHeaders::new(),
            Some(b"pinned-payload".to_vec()),
            Vec::new(),
        )
        .expect("new envelope");
        env.sign_with(b"aad", None, &limits, |tbs| {
            Ok(blake3::hash(tbs).as_bytes().to_vec())
        })
        .expect("sign");

        assert_eq!(
            env.verify_with_pinned_algorithm(
                CoseAlgorithm::EdDsa,
                b"aad",
                None,
                &limits,
                |tbs, sig| blake3::hash(tbs).as_bytes() == sig,
            ),
            Ok(())
        );
        assert_eq!(
            env.verify_with_pinned_algorithm(
                CoseAlgorithm::Es256,
                b"aad",
                None,
                &limits,
                |_, _| true,
            )
            .unwrap_err()
            .diagnostic_code(),
            ERR_COSE_ALGORITHM_MISMATCH
        );
    }
}
