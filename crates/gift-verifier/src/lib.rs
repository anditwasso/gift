// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]

//! Independent Wall 2 verification library for Gift.
//!
//! Combines Rust-0 AST and static stack-frame bound checking, `GFC1 v2`
//! proof certificate validation, Alethe-to-`GFC1` proof translation, and a
//! deterministic SMT-LIB2 worker pool with MARCO MUS extraction.


pub mod alethe_to_gfc1;
pub mod gfc1_cert;
pub mod rust0_ast_verifier;
pub mod smt_worker_pool;


use gfc1_cert::{BindingInputs, CertError, Gfc1V2Cert};
use rust0_ast_verifier::{AstViolation, Rust0Config, verify_rust0_source};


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


/// Unified Wall 2 verification entry point: validates the Rust-0 AST and 16 KiB stack-frame bound, then verifies the `GFC1 v2` certificate and hash bindings.
pub fn verify_wall2_bundle(
    rust0_src: &str,
    ast_cfg: Rust0Config,
    cert_bytes: Option<&[u8]>,
    gift_src: Option<&[u8]>,
    target_bin: Option<&[u8]>,
    strict: bool,
) -> Result<Wall2Report, Wall2Error> {
    let ast_report = verify_rust0_source(rust0_src, ast_cfg).map_err(Wall2Error::Ast)?;


    if let Some(raw_cert) = cert_bytes {
        let cert = Gfc1V2Cert::parse_and_verify(raw_cert, strict).map_err(Wall2Error::Cert)?;
        let bindings = BindingInputs {
            gift_src,
            rust0_src: Some(rust0_src.as_bytes()),
            target_bin,
        };
        cert.verify_bindings(&bindings).map_err(Wall2Error::Cert)?;
        if cert.meta.max_stack_bytes as usize > ast_cfg.max_stack_bytes {
            return Err(Wall2Error::Cert(CertError::StackBudgetExceeded {
                claimed: cert.meta.max_stack_bytes as usize,
                limit: ast_cfg.max_stack_bytes,
            }));
        }
        return Ok(Wall2Report {
            verified_functions: ast_report.function_count,
            max_estimated_stack_bytes: ast_report.max_call_chain_stack_bytes,
            cert_verified: true,
            fn_symbol: Some(cert.meta.fn_symbol),
        });
    }


    Ok(Wall2Report {
        verified_functions: ast_report.function_count,
        max_estimated_stack_bytes: ast_report.max_call_chain_stack_bytes,
        cert_verified: false,
        fn_symbol: None,
    })
}