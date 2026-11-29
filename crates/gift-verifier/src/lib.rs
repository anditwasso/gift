// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Independent Wall 2 verification library for Gift.
//!
//! Combines Rust-0 AST and target-derived static stack-frame bound checking,
//! `GFC1 v2` 22-opcode proof certificate validation, Alethe-to-`GFC1` proof
//! translation, and a deterministic SMT-LIB2 worker pool with MARCO MUS
//! extraction.

pub mod alethe_to_gfc1;
pub mod error_codes;
pub mod gfc1_cert;
pub mod rust0_ast_verifier;
pub mod smt_worker_pool;

const ERR_E_W2_GATE_DENIED: &str = "E-W2-GATE-DENIED";
const ERR_E_W2_GATE_EXEC: &str = "E-W2-GATE-EXEC";
const ERR_E_W2_IO: &str = "E-W2-IO";

use gfc1_cert::{
    BindingInputs, CertError, Gfc1V2Cert, hash_cert_bytes_sha256, hash_gift_source_sha256,
    hash_rust0_artifact_sha256,
};
pub use rust0_ast_verifier::{
    AbiMetrics, CallEdgeEvidence, CrateRootSpec, FunctionStackEvidence, ItemVisibility,
    StackBoundEvidence, TargetAbi, TypeLayout, verify_rust0_workspace,
};
use rust0_ast_verifier::{AstViolation, Rust0Config, TargetStackPolicy, verify_rust0_source};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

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
            code: error_codes::ERR_LIMIT_STACK_LAW,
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

/// Structured fail-closed Wall 2 gate error emitted for I/O failures (`E-W2-IO`),
/// gate execution failures (`E-W2-GATE-EXEC`), and artifact rejections (`E-W2-GATE-DENIED`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wall2GateError {
    pub code: &'static str,
    pub detail: String,
    pub underlying: Option<Wall2Error>,
}

/// Reads at most `max_bytes` from `path`, failing closed with `E-W2-IO` on open,
/// read, EOF-probe, or size-limit errors.
pub fn read_bounded_wall2_file(
    path: &Path,
    label: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, Wall2GateError> {
    let file = File::open(path).map_err(|e| Wall2GateError {
        code: ERR_E_W2_IO,
        detail: format!("failed to open {label} file `{}`: {e}", path.display()),
        underlying: None,
    })?;
    let mut limited = file.take(max_bytes);
    let mut buf = Vec::new();
    if let Err(e) = limited.read_to_end(&mut buf) {
        return Err(Wall2GateError {
            code: ERR_E_W2_IO,
            detail: format!("failed to read {label} file `{}`: {e}", path.display()),
            underlying: None,
        });
    }
    let mut probe = [0u8; 1];
    match limited.into_inner().read(&mut probe) {
        Ok(0) => Ok(buf),
        Ok(_) => Err(Wall2GateError {
            code: ERR_E_W2_IO,
            detail: format!(
                "{label} file `{}` exceeds {max_bytes} byte limit",
                path.display()
            ),
            underlying: None,
        }),
        Err(e) => Err(Wall2GateError {
            code: ERR_E_W2_IO,
            detail: format!(
                "failed to verify EOF on {label} file `{}`: {e}",
                path.display()
            ),
            underlying: None,
        }),
    }
}

/// Reads a bounded UTF-8 file for Wall 2 verification, returning `E-W2-IO` on I/O or UTF-8 failure.
pub fn read_bounded_wall2_utf8(
    path: &Path,
    label: &str,
    max_bytes: u64,
) -> Result<String, Wall2GateError> {
    let bytes = read_bounded_wall2_file(path, label, max_bytes)?;
    String::from_utf8(bytes).map_err(|e| Wall2GateError {
        code: ERR_E_W2_IO,
        detail: format!("{label} file `{}` is not valid UTF-8: {e}", path.display()),
        underlying: None,
    })
}

/// Executes the fail-closed Wall 2 build gate against a Rust-0 artifact and optional
/// `GFC1 v2` certificate. On any AST or certificate rejection, purges `purge_on_reject_path`
/// (when provided) and returns `E-W2-GATE-DENIED`.
pub fn enforce_wall2_build_gate(
    rust0_src: &str,
    ast_cfg: Rust0Config,
    cert_bytes: Option<&[u8]>,
    gift_src: Option<&[u8]>,
    target_bin: Option<&[u8]>,
    strict: bool,
    purge_on_reject_path: Option<&Path>,
) -> Result<(Wall2Report, Wall2VerifiedReceipt), Wall2GateError> {
    match verify_wall2_bundle_with_receipt(
        rust0_src, ast_cfg, cert_bytes, gift_src, target_bin, strict,
    ) {
        Ok(verified) => Ok(verified),
        Err(err) => {
            if let Some(artifact_path) = purge_on_reject_path {
                let _ = fs::remove_file(artifact_path);
            }
            Err(Wall2GateError {
                code: ERR_E_W2_GATE_DENIED,
                detail: format!("Wall 2 build gate rejected artifact: {err:?}"),
                underlying: Some(err),
            })
        }
    }
}

/// Runs a fail-closed Wall 2 gate invocation via an injected executor closure,
/// keeping `gift-verifier` free of `std::process` dependencies.
///
/// - Executor launch/transport failure -> `E-W2-GATE-EXEC`
/// - Verifier rejection (`Wall2Error`) -> `E-W2-GATE-DENIED`
pub fn run_wall2_gate_with_executor<F>(
    executor: F,
    purge_on_reject_path: Option<&Path>,
) -> Result<(Wall2Report, Wall2VerifiedReceipt), Wall2GateError>
where
    F: FnOnce() -> Result<Result<(Wall2Report, Wall2VerifiedReceipt), Wall2Error>, String>,
{
    match executor() {
        Err(exec_err) => {
            if let Some(artifact_path) = purge_on_reject_path {
                let _ = fs::remove_file(artifact_path);
            }
            Err(Wall2GateError {
                code: ERR_E_W2_GATE_EXEC,
                detail: format!("failed to execute independent Wall 2 verifier gate: {exec_err}"),
                underlying: None,
            })
        }
        Ok(Err(wall2_err)) => {
            if let Some(artifact_path) = purge_on_reject_path {
                let _ = fs::remove_file(artifact_path);
            }
            Err(Wall2GateError {
                code: ERR_E_W2_GATE_DENIED,
                detail: format!("Wall 2 verifier gate denied build artifact: {wall2_err:?}"),
                underlying: Some(wall2_err),
            })
        }
        Ok(Ok(verified)) => Ok(verified),
    }
}

#[cfg(test)]
mod wall2_gate_tests {
    use super::{ERR_E_W2_GATE_DENIED, ERR_E_W2_GATE_EXEC, ERR_E_W2_IO};
    use super::{
        Rust0Config, enforce_wall2_build_gate, read_bounded_wall2_file, read_bounded_wall2_utf8,
        run_wall2_gate_with_executor, verify_wall2_bundle_with_receipt,
    };
    use std::env;
    use std::fs;
    use std::path::PathBuf;

    fn temp_test_path(tag: &str) -> PathBuf {
        env::temp_dir().join(format!("gift_verifier_wall2_{tag}.tmp"))
    }

    #[test]
    fn read_bounded_wall2_emits_e_w2_io_on_missing_oversized_and_invalid_utf8() {
        let missing = temp_test_path("missing_file_never_exists");
        let _ = fs::remove_file(&missing);
        match read_bounded_wall2_file(&missing, "rust0", 64) {
            Err(err) => assert_eq!(err.code, ERR_E_W2_IO),
            Ok(bytes) => panic!(
                "expected E-W2-IO for missing file, got {} bytes",
                bytes.len()
            ),
        }

        let oversized = temp_test_path("oversized");
        if let Err(e) = fs::write(&oversized, b"0123456789abcdef") {
            panic!("failed to create temp file: {e}");
        }
        match read_bounded_wall2_file(&oversized, "rust0", 8) {
            Err(err) => assert_eq!(err.code, ERR_E_W2_IO),
            Ok(bytes) => panic!(
                "expected E-W2-IO for oversized file, got {} bytes",
                bytes.len()
            ),
        }
        let _ = fs::remove_file(&oversized);

        let bad_utf8 = temp_test_path("bad_utf8");
        if let Err(e) = fs::write(&bad_utf8, [0xFFu8, 0xFEu8, 0xFDu8]) {
            panic!("failed to create temp file: {e}");
        }
        match read_bounded_wall2_utf8(&bad_utf8, "rust0", 64) {
            Err(err) => assert_eq!(err.code, ERR_E_W2_IO),
            Ok(text) => panic!("expected E-W2-IO for invalid UTF-8, got `{text}`"),
        }
        let _ = fs::remove_file(&bad_utf8);
    }

    #[test]
    fn build_gate_emits_e_w2_gate_denied_and_purges_artifact_on_reject() {
        let artifact = temp_test_path("denied_artifact");
        if let Err(e) = fs::write(&artifact, "pub fn bad() { unsafe { let _x = 1; } }") {
            panic!("failed to write temp artifact: {e}");
        }
        assert!(artifact.exists());

        match enforce_wall2_build_gate(
            "pub fn bad() { unsafe { let _x = 1; } }",
            Rust0Config::strict_core_m0(),
            None,
            None,
            None,
            true,
            Some(artifact.as_path()),
        ) {
            Err(err) => {
                assert_eq!(err.code, ERR_E_W2_GATE_DENIED);
                assert!(err.underlying.is_some());
            }
            Ok(ok) => panic!("expected E-W2-GATE-DENIED, got {ok:?}"),
        }
        assert!(
            !artifact.exists(),
            "rejected artifact must be purged fail-closed"
        );
    }

    #[test]
    fn gate_executor_emits_e_w2_gate_exec_on_launch_failure_and_passes_valid_rust0() {
        let artifact = temp_test_path("exec_fail_artifact");
        if let Err(e) = fs::write(&artifact, "pub fn ok() -> u64 { 42 }") {
            panic!("failed to write temp artifact: {e}");
        }
        match run_wall2_gate_with_executor(
            || Err("verifier binary unavailable".to_owned()),
            Some(artifact.as_path()),
        ) {
            Err(err) => {
                assert_eq!(err.code, ERR_E_W2_GATE_EXEC);
                assert!(err.underlying.is_none());
            }
            Ok(ok) => panic!("expected E-W2-GATE-EXEC, got {ok:?}"),
        }
        assert!(
            !artifact.exists(),
            "artifact must be purged when gate execution fails"
        );

        let valid_src = "pub fn safe_add(a: u64, b: u64) -> u64 { a.saturating_add(b) }";
        match run_wall2_gate_with_executor(
            || {
                Ok(verify_wall2_bundle_with_receipt(
                    valid_src,
                    Rust0Config::strict_core_m0(),
                    None,
                    None,
                    None,
                    true,
                ))
            },
            None,
        ) {
            Ok((report, _receipt)) => assert_eq!(report.verified_functions, 1),
            Err(err) => panic!("valid Rust-0 must pass Wall 2 gate, got: {err:?}"),
        }
    }
}
