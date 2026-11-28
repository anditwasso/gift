// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]

//! Independent Wall 2 verification library for Gift.
//!
//! Combines Rust-0 AST and target-derived static stack-frame bound checking,
//! `GFC1 v2` 22-opcode proof certificate validation, Alethe-to-`GFC1` proof
//! translation, and a deterministic SMT-LIB2 worker pool with MARCO MUS
//! extraction.

pub mod alethe_to_gfc1;
pub mod gfc1_cert;
pub mod rust0_ast_verifier;
pub mod smt_worker_pool;

use gfc1_cert::{
    BindingInputs, CertError, Gfc1V2Cert, hash_cert_bytes_sha256, hash_gift_source_sha256,
    hash_rust0_artifact_sha256,
};
use rust0_ast_verifier::{AstViolation, Rust0Config, TargetStackPolicy, verify_rust0_source};
use sha2::{Digest, Sha256};

const DOMAIN_WALL2_RECEIPT_V2: &[u8] = b"GIFT:WALL2:RECEIPT:V2\0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wall2Error {
    Ast(Vec<AstViolation>),
    Cert(CertError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wall2Report {
    pub verified_functions: usize,
    pub max_estimated_stack_bytes: usize,
    pub cert_verified: bool,
    pub fn_symbol: Option<String>,
}

/// Unforgeable verification receipt minted exclusively inside `gift-verifier`
/// after Rust-0 AST/stack-policy auditing and optional `GFC1 v2` certificate
/// verification succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wall2VerifiedReceipt {
    rust0_src_sha256: [u8; 32],
    gift_src_sha256: Option<[u8; 32]>,
    cert_sha256: Option<[u8; 32]>,
    target_stack_policy: TargetStackPolicy,
    effective_max_stack_bytes: usize,
    verified_functions: usize,
    max_estimated_stack_bytes: usize,
    cert_verified: bool,
    fn_symbol: Option<String>,
    strict_mode: bool,
    _sealed: (),
}

impl Wall2VerifiedReceipt {
    #[inline]
    pub const fn rust0_src_sha256(&self) -> &[u8; 32] {
        &self.rust0_src_sha256
    }

    #[inline]
    pub const fn gift_src_sha256(&self) -> Option<&[u8; 32]> {
        self.gift_src_sha256.as_ref()
    }

    #[inline]
    pub const fn cert_sha256(&self) -> Option<&[u8; 32]> {
        self.cert_sha256.as_ref()
    }

    #[inline]
    pub const fn target_stack_policy(&self) -> TargetStackPolicy {
        self.target_stack_policy
    }

    #[inline]
    pub const fn effective_max_stack_bytes(&self) -> usize {
        self.effective_max_stack_bytes
    }

    #[inline]
    pub const fn verified_functions(&self) -> usize {
        self.verified_functions
    }

    #[inline]
    pub const fn max_estimated_stack_bytes(&self) -> usize {
        self.max_estimated_stack_bytes
    }

    #[inline]
    pub const fn cert_verified(&self) -> bool {
        self.cert_verified
    }

    #[inline]
    pub fn fn_symbol(&self) -> Option<&str> {
        self.fn_symbol.as_deref()
    }

    #[inline]
    pub const fn strict_mode(&self) -> bool {
        self.strict_mode
    }

    /// Computes a deterministic domain-separated SHA-256 digest binding all
    /// receipt fields (source hashes, certificate hash, stack policy, and outcome).
    pub fn receipt_digest_sha256(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update((DOMAIN_WALL2_RECEIPT_V2.len() as u16).to_le_bytes());
        h.update(DOMAIN_WALL2_RECEIPT_V2);
        h.update(self.rust0_src_sha256);
        match self.gift_src_sha256 {
            Some(d) => {
                h.update([1u8]);
                h.update(d);
            }
            None => h.update([0u8]),
        }
        match self.cert_sha256 {
            Some(d) => {
                h.update([1u8]);
                h.update(d);
            }
            None => h.update([0u8]),
        }
        h.update((self.target_stack_policy.target_thread_stack_bytes as u64).to_le_bytes());
        match self.target_stack_policy.configured_max_step_stack_bytes {
            Some(v) => {
                h.update([1u8]);
                h.update((v as u64).to_le_bytes());
            }
            None => h.update([0u8]),
        }
        h.update((self.effective_max_stack_bytes as u64).to_le_bytes());
        h.update((self.verified_functions as u64).to_le_bytes());
        h.update((self.max_estimated_stack_bytes as u64).to_le_bytes());
        h.update([u8::from(self.cert_verified), u8::from(self.strict_mode)]);
        match &self.fn_symbol {
            Some(sym) => {
                h.update([1u8]);
                h.update((sym.len() as u32).to_le_bytes());
                h.update(sym.as_bytes());
            }
            None => h.update([0u8]),
        }
        h.finalize().into()
    }
}

/// Unified Wall 2 verification entry point: validates the Rust-0 AST and
/// target-derived stack-frame bound, then verifies the `GFC1 v2` certificate
/// and SHA-256 hash bindings.
pub fn verify_wall2_bundle(
    rust0_src: &str,
    ast_cfg: Rust0Config,
    cert_bytes: Option<&[u8]>,
    gift_src: Option<&[u8]>,
    target_bin: Option<&[u8]>,
    strict: bool,
) -> Result<Wall2Report, Wall2Error> {
    let (report, _) = verify_wall2_bundle_with_receipt(
        rust0_src, ast_cfg, cert_bytes, gift_src, target_bin, strict,
    )?;
    Ok(report)
}

/// Unified Wall 2 verification entry point that returns both the summary
/// [`Wall2Report`] and an unforgeable [`Wall2VerifiedReceipt`].
pub fn verify_wall2_bundle_with_receipt(
    rust0_src: &str,
    ast_cfg: Rust0Config,
    cert_bytes: Option<&[u8]>,
    gift_src: Option<&[u8]>,
    target_bin: Option<&[u8]>,
    strict: bool,
) -> Result<(Wall2Report, Wall2VerifiedReceipt), Wall2Error> {
    let effective_limit = ast_cfg.effective_max_stack_bytes().map_err(|msg| {
        Wall2Error::Ast(vec![AstViolation {
            code: "E-LIMIT-STACK-LAW",
            context: "<policy>".to_owned(),
            detail: msg.to_owned(),
        }])
    })?;

    let ast_report = verify_rust0_source(rust0_src, ast_cfg).map_err(Wall2Error::Ast)?;
    let rust0_src_sha256 = hash_rust0_artifact_sha256(rust0_src.as_bytes());
    let gift_src_sha256 = gift_src.map(hash_gift_source_sha256);

    if let Some(raw_cert) = cert_bytes {
        let cert = Gfc1V2Cert::parse_and_verify(raw_cert, strict).map_err(Wall2Error::Cert)?;
        let bindings = BindingInputs {
            gift_src,
            rust0_src: Some(rust0_src.as_bytes()),
            target_bin,
        };
        cert.verify_bindings(&bindings).map_err(Wall2Error::Cert)?;
        if cert.meta.max_stack_bytes as usize > effective_limit {
            return Err(Wall2Error::Cert(CertError::StackBudgetExceeded {
                claimed: cert.meta.max_stack_bytes as usize,
                limit: effective_limit,
            }));
        }
        let fn_symbol = Some(cert.meta.fn_symbol);
        let report = Wall2Report {
            verified_functions: ast_report.function_count,
            max_estimated_stack_bytes: ast_report.max_call_chain_stack_bytes,
            cert_verified: true,
            fn_symbol: fn_symbol.clone(),
        };
        let receipt = Wall2VerifiedReceipt {
            rust0_src_sha256,
            gift_src_sha256,
            cert_sha256: Some(hash_cert_bytes_sha256(raw_cert)),
            target_stack_policy: ast_cfg.stack_policy,
            effective_max_stack_bytes: effective_limit,
            verified_functions: ast_report.function_count,
            max_estimated_stack_bytes: ast_report.max_call_chain_stack_bytes,
            cert_verified: true,
            fn_symbol,
            strict_mode: strict,
            _sealed: (),
        };
        return Ok((report, receipt));
    }

    let report = Wall2Report {
        verified_functions: ast_report.function_count,
        max_estimated_stack_bytes: ast_report.max_call_chain_stack_bytes,
        cert_verified: false,
        fn_symbol: None,
    };
    let receipt = Wall2VerifiedReceipt {
        rust0_src_sha256,
        gift_src_sha256,
        cert_sha256: None,
        target_stack_policy: ast_cfg.stack_policy,
        effective_max_stack_bytes: effective_limit,
        verified_functions: ast_report.function_count,
        max_estimated_stack_bytes: ast_report.max_call_chain_stack_bytes,
        cert_verified: false,
        fn_symbol: None,
        strict_mode: strict,
        _sealed: (),
    };
    Ok((report, receipt))
}
