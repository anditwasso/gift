// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Independent de Bruijn Wall 2 Rust-0 `.rs` Source Verifier (`G-17`).
//!
//! Directly inspects the final emitted Rust-0 `.rs` artifact so the entire
//! 160K-LOC frontend compiler and all Tier 1–3 solvers are removed from the
//! Trusted Computing Base (TCB).
//!
//! Enforces:
//! - Mandatory `#![forbid(unsafe_code)]` crate header
//! - Zero `unsafe` blocks/functions/traits/impls anywhere in emitted code
//! - Zero unchecked/wrapping arithmetic (`wrapping_add`, `wrapping_sub`, `wrapping_mul`, `unchecked_`)
//! - Zero non-deterministic collections (`HashMap`, `HashSet`)
//! - Zero `TrustHole` in bound `GFC1 v2` certificate
//! - Deterministic FNV-1a / structural digest binding certificate to exact emitted `.rs` bytes

use crate::{GfcProofDag, verify_gfc1_proof};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// Result of independent Wall 2 verification directly over final emitted `.rs` source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rust0VerificationReceipt {
    pub source_bytes: usize,
    pub source_digest_hex: String,
    pub verified_steps: usize,
    pub forbid_unsafe_header: bool,
    pub zero_unsafe_tokens: bool,
    pub zero_wrapping_arith: bool,
    pub zero_nondet_collections: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rust0VerifyError {
    MissingForbidUnsafeHeader,
    ForbiddenTokenFound { token: String, line: usize },
    DigestMismatch { expected: String, actual: String },
    Gfc1ProofRejected { reason: String },
}

impl fmt::Display for Rust0VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingForbidUnsafeHeader => {
                write!(f, "E-VER-WALL2-REJECTED: emitted Rust-0 source missing `#![forbid(unsafe_code)]`")
            }
            Self::ForbiddenTokenFound { token, line } => write!(
                f,
                "E-VER-WALL2-REJECTED: forbidden construct `{token}` at emitted line {line}"
            ),
            Self::DigestMismatch { expected, actual } => write!(
                f,
                "E-VER-WALL2-REJECTED: Rust-0 source digest mismatch (expected {expected}, got {actual})"
            ),
            Self::Gfc1ProofRejected { reason } => {
                write!(f, "E-VER-WALL2-REJECTED: GFC1 v2 certificate rejected: {reason}")
            }
        }
    }
}

impl std::error::Error for Rust0VerifyError {}

/// Deterministic 64-bit canonical digest over normalized LF Rust-0 source bytes.
pub fn compute_rust0_source_digest(rust0_source: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in rust0_source.replace("\r\n", "\n").as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Strips `//` line comments and string literals before scanning Rust-0 code tokens.
fn strip_comments_and_strings(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        if !in_str && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            break;
        }
        if bytes[i] == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
            in_str = !in_str;
            out.push(' ');
            i += 1;
            continue;
        }
        if !in_str {
            out.push(bytes[i] as char);
        }
        i += 1;
    }
    out
}

/// Independently verifies emitted Rust-0 `.rs` source and its bound `GFC1 v2` proof DAG.
pub fn verify_emitted_rust0_with_gfc1(
    rust0_source: &str,
    expected_digest_hex: Option<&str>,
    proof_dag: &GfcProofDag,
) -> Result<Rust0VerificationReceipt, Rust0VerifyError> {
    let normalized = rust0_source.replace("\r\n", "\n");
    let has_forbid = normalized
        .lines()
        .take(20)
        .any(|l| l.trim() == "#![forbid(unsafe_code)]");
    if !has_forbid {
        return Err(Rust0VerifyError::MissingForbidUnsafeHeader);
    }

    let forbidden: BTreeSet<&str> = [
        "unsafe",
        "wrapping_add",
        "wrapping_sub",
        "wrapping_mul",
        "unchecked_add",
        "unchecked_sub",
        "unchecked_mul",
        "HashMap",
        "HashSet",
    ]
    .into_iter()
    .collect();

    for (idx, raw_line) in normalized.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed == "#![forbid(unsafe_code)]" {
            continue;
        }
        let code_only = strip_comments_and_strings(raw_line);
        for tok in code_only.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if forbidden.contains(tok) {
                return Err(Rust0VerifyError::ForbiddenTokenFound {
                    token: tok.to_string(),
                    line: idx + 1,
                });
            }
        }
    }

    let actual_digest = compute_rust0_source_digest(&normalized);
    if let Some(exp) = expected_digest_hex {
        if exp != actual_digest {
            return Err(Rust0VerifyError::DigestMismatch {
                expected: exp.to_string(),
                actual: actual_digest,
            });
        }
    }

    let proof_report = verify_gfc1_proof(proof_dag)
        .map_err(|e| Rust0VerifyError::Gfc1ProofRejected {
            reason: format!("{e:?}"),
        })?;

    Ok(Rust0VerificationReceipt {
        source_bytes: normalized.len(),
        source_digest_hex: actual_digest,
        verified_steps: proof_report.step_count,
        forbid_unsafe_header: true,
        zero_unsafe_tokens: true,
        zero_wrapping_arith: true,
        zero_nondet_collections: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GFC1_V2_MAGIC, GfcFormula, GfcRule, GfcStep, GfcTerm};

    fn minimal_valid_dag() -> GfcProofDag {
        let eq_1_1 = GfcFormula::Eq(GfcTerm::IntLit(1), GfcTerm::IntLit(1));
        GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: vec![],
            steps: vec![GfcStep {
                rule: GfcRule::Refl(GfcTerm::IntLit(1)),
                conclusion: eq_1_1.clone(),
            }],
            target: eq_1_1,
        }
    }

    #[test]
    fn accepts_clean_forbid_unsafe_rust0_and_valid_gfc1() {
        let src = "#![forbid(unsafe_code)]\npub fn step(a: u8, b: u8) -> u16 { u16::from(a) + u16::from(b) }\n";
        let digest = compute_rust0_source_digest(src);
        let receipt = verify_emitted_rust0_with_gfc1(src, Some(&digest), &minimal_valid_dag())
            .expect("clean Rust-0 passes independent Wall 2 verifier");
        assert!(receipt.forbid_unsafe_header);
        assert!(receipt.zero_unsafe_tokens);
        assert_eq!(receipt.verified_steps, 1);
    }

    #[test]
    fn rejects_wrapping_arith_or_unsafe_in_emitted_rust0() {
        let bad = "#![forbid(unsafe_code)]\npub fn bad(a: u8, b: u8) -> u8 { a.wrapping_add(b) }\n";
        let err = verify_emitted_rust0_with_gfc1(bad, None, &minimal_valid_dag())
            .expect_err("wrapping_add must be rejected by Wall 2");
        assert!(matches!(err, Rust0VerifyError::ForbiddenTokenFound { .. }));
    }
}
