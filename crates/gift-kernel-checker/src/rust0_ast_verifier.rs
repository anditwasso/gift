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
//! - Cryptographic SHA-256 structural digest binding certificate to exact emitted `.rs` bytes

use crate::wire_codecs::{ct_eq_bytes, sha256_bytes};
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
                write!(
                    f,
                    "E-VER-WALL2-REJECTED: emitted Rust-0 source missing `#![forbid(unsafe_code)]`"
                )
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
                write!(
                    f,
                    "E-VER-WALL2-REJECTED: GFC1 v2 certificate rejected: {reason}"
                )
            }
        }
    }
}

impl std::error::Error for Rust0VerifyError {}

/// Deterministic 256-bit SHA-256 canonical digest over normalized LF Rust-0 source bytes.
pub fn compute_rust0_source_digest(rust0_source: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let normalized = rust0_source.replace("\r\n", "\n");
    let digest = sha256_bytes(normalized.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        if let Some(&hi) = HEX.get((byte >> 4) as usize) {
            hex.push(hi as char);
        }
        if let Some(&lo) = HEX.get((byte & 0x0f) as usize) {
            hex.push(lo as char);
        }
    }
    hex
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Checks if a Rust raw string (`r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`) starts at `idx`.
/// Returns `Some((prefix_len, hash_count))` where `prefix_len` covers through the opening `"`.
fn match_raw_string_start(bytes: &[u8], idx: usize) -> Option<(usize, usize)> {
    if idx > 0 && bytes.get(idx - 1).is_some_and(|&b| is_ident_byte(b)) {
        return None;
    }
    let r_pos = if bytes.get(idx) == Some(&b'r') {
        idx
    } else if matches!(bytes.get(idx), Some(b'b' | b'c')) && bytes.get(idx + 1) == Some(&b'r') {
        idx + 1
    } else {
        return None;
    };
    let mut j = r_pos + 1;
    let mut hashes = 0usize;
    while bytes.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j) == Some(&b'"') {
        Some((j + 1 - idx, hashes))
    } else {
        None
    }
}

/// Strips `//` line comments, nested `/* */` block comments, standard string literals,
/// raw string literals (`r#"..."#`), and char literals while preserving `\n` line structure.
fn strip_comments_and_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0usize;

    while let Some(&b) = bytes.get(i) {
        // Line comment: `// ...`
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while let Some(&cur) = bytes.get(i) {
                if cur == b'\n' {
                    break;
                }
                out.push(' ');
                i += 1;
            }
            continue;
        }

        // Nested block comment: `/* ... */`
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let mut depth = 1usize;
            out.push(' ');
            out.push(' ');
            i += 2;
            while depth > 0 {
                let Some(&cur) = bytes.get(i) else {
                    break;
                };
                if cur == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if cur == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if cur == b'\n' {
                    out.push('\n');
                    i += 1;
                } else {
                    out.push(' ');
                    i += 1;
                }
            }
            continue;
        }

        // Raw string literal: `r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`
        if let Some((prefix_len, hashes)) = match_raw_string_start(bytes, i) {
            for _ in 0..prefix_len {
                out.push(' ');
            }
            i += prefix_len;
            while let Some(&cur) = bytes.get(i) {
                if cur == b'"' {
                    let mut matched = 0usize;
                    while matched < hashes && bytes.get(i + 1 + matched) == Some(&b'#') {
                        matched += 1;
                    }
                    if matched == hashes {
                        for _ in 0..=hashes {
                            out.push(' ');
                        }
                        i += 1 + hashes;
                        break;
                    }
                }
                if cur == b'\n' {
                    out.push('\n');
                } else {
                    out.push(' ');
                }
                i += 1;
            }
            continue;
        }

        // Standard string literal: `"..."` (handles `\"` and `\\` escapes)
        if b == b'"' {
            out.push(' ');
            i += 1;
            while let Some(&cur) = bytes.get(i) {
                if cur == b'\\' {
                    out.push(' ');
                    i += 1;
                    if let Some(&escaped) = bytes.get(i) {
                        if escaped == b'\n' {
                            out.push('\n');
                        } else {
                            out.push(' ');
                        }
                        i += 1;
                    }
                } else if cur == b'"' {
                    out.push(' ');
                    i += 1;
                    break;
                } else if cur == b'\n' {
                    out.push('\n');
                    i += 1;
                } else {
                    out.push(' ');
                    i += 1;
                }
            }
            continue;
        }

        // Character literal: `'"'`, `'\''`, `'\\'` (avoid confusing `'"'` with string start)
        if b == b'\'' {
            if bytes.get(i + 1) == Some(&b'\\') {
                let mut j = i + 2;
                if bytes.get(j).is_some_and(|&c| c != b'\n') {
                    j += 1;
                }
                while bytes.get(j).is_some_and(|&c| c != b'\'' && c != b'\n') && j - i <= 12 {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'\'') {
                    for _ in i..=j {
                        out.push(' ');
                    }
                    i = j + 1;
                    continue;
                }
            } else if bytes.get(i + 1).is_some_and(|&c| c != b'\n' && c != b'\'')
                && bytes.get(i + 2) == Some(&b'\'')
            {
                out.push(' ');
                out.push(' ');
                out.push(' ');
                i += 3;
                continue;
            }
        }

        if b.is_ascii() {
            out.push(b as char);
        } else {
            out.push(' ');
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
    let stripped = strip_comments_and_strings(&normalized);
    let has_forbid = stripped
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

    for (idx, code_only) in stripped.lines().enumerate() {
        if code_only.trim() == "#![forbid(unsafe_code)]" {
            continue;
        }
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
        match ct_eq_bytes(exp.as_bytes(), actual_digest.as_bytes()) {
            true => {}
            false => {
                return Err(Rust0VerifyError::DigestMismatch {
                    expected: exp.to_string(),
                    actual: actual_digest,
                });
            }
        }
    }

    let proof_report =
        verify_gfc1_proof(proof_dag).map_err(|e| Rust0VerifyError::Gfc1ProofRejected {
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
        assert_eq!(digest.len(), 64);
        let receipt = verify_emitted_rust0_with_gfc1(src, Some(&digest), &minimal_valid_dag())
            .expect("clean Rust-0 passes independent Wall 2 verifier");
        assert!(receipt.forbid_unsafe_header);
        assert!(receipt.zero_unsafe_tokens);
        assert_eq!(receipt.verified_steps, 1);
    }

    #[test]
    fn computes_real_sha256_digest() {
        assert_eq!(
            compute_rust0_source_digest("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rejects_wrapping_arith_or_unsafe_in_emitted_rust0() {
        let bad = "#![forbid(unsafe_code)]\npub fn bad(a: u8, b: u8) -> u8 { a.wrapping_add(b) }\n";
        let err = verify_emitted_rust0_with_gfc1(bad, None, &minimal_valid_dag())
            .expect_err("wrapping_add must be rejected by Wall 2");
        assert!(matches!(err, Rust0VerifyError::ForbiddenTokenFound { .. }));
    }

    #[test]
    fn strips_nested_block_comments_and_raw_strings_accurately() {
        let clean = "#![forbid(unsafe_code)]\n\
/* multi-line block comment /* nested unsafe HashMap */ still comment\n\
   wrapping_add */\n\
pub fn msg() -> &'static str { r#\"unsafe \"HashSet\" wrapping_mul\"# }\n";
        verify_emitted_rust0_with_gfc1(clean, None, &minimal_valid_dag())
            .expect("comments and raw strings containing forbidden words must not false-positive");

        let sneaky = "#![forbid(unsafe_code)]\n\
pub fn bad() {\n\
    let _ = r#\"harmless\"#; /* comment */ unsafe { }\n\
}\n";
        let err = verify_emitted_rust0_with_gfc1(sneaky, None, &minimal_valid_dag())
            .expect_err("unsafe after raw string and block comment must be caught");
        assert_eq!(
            err,
            Rust0VerifyError::ForbiddenTokenFound {
                token: "unsafe".to_string(),
                line: 3,
            }
        );
    }
}
