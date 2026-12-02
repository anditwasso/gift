// SPDX-License-Identifier: MPL-2.0
//! End-to-end `GFC3-v1 Raw` certificate bridge for cross-layer verification parity.
//!
//! Emits minimal, semantically sound `GFC3-v1 Raw` binary certificates via
//! [`crate::gfc3_emit`] that are accepted byte-for-byte by
//! `gift_tcb_core::gfc3::verify_gfc3` without introducing any Cargo dependency
//! on `gift-tcb-core` or external crates.

use gift_ir::module::UpqModule;

pub use crate::gfc3_emit::verify_module_contracts_and_emit_gfc3;

use crate::gfc3_emit::{
    DagTerm, GFC3_HEADER_LEN, GFC3_MAGIC, GFC3_MAX_PAYLOAD_LEN, GFC3_VERSION, Gfc3Emitter,
    ProofStep, TermSort, encode_lit, i256_from_i64,
};

/// Bitmask of valid header flag bits (`REQ_ANTI_TAUT = 0x0001`, `REQ_DUAL_WITNESS = 0x0002`).
const GFC3_ALLOWED_FLAGS: u16 = 0x0003;

/// Emits a semantically sound `GFC3-v1 Raw` RUP refutation certificate
/// (`Assume(p)` + `Assume(!p)` -> `RUP_ADD([])`) committed to `artifact_sha256`.
///
/// The emitted byte stream is byte-compatible with `gift_tcb_core::gfc3::verify_gfc3`.
///
/// # Errors
///
/// Returns `Err(String)` if term interning, input clause encoding, or final
/// `GFC3-v1 Raw` serialization fails in [`Gfc3Emitter`].
pub fn emit_verified_rup_certificate(artifact_sha256: [u8; 32]) -> Result<Vec<u8>, String> {
    let mut emitter = Gfc3Emitter::new(false);
    let p = emitter
        .intern_term(DagTerm::Var {
            sort: TermSort::Bool,
            sym_id: 0,
        })
        .map_err(|err| err.to_string())?;

    let c1 = emitter
        .add_input_clause(false, vec![encode_lit(p, false)])
        .map_err(|err| err.to_string())?;
    let c2 = emitter
        .add_input_clause(false, vec![encode_lit(p, true)])
        .map_err(|err| err.to_string())?;

    emitter.push_step(ProofStep::RupAdd {
        lits: Vec::new(),
        hints: vec![c1, c2],
    });

    let cert = emitter
        .finish(&artifact_sha256)
        .map_err(|err| err.to_string())?;
    Ok(cert.bytes)
}

/// Emits a semantically sound `GFC3-v1 Raw` `FARKAS_I256` contradiction certificate
/// (`x <= 0` and `-x <= -1` -> empty clause) committed to `artifact_sha256`.
///
/// The emitted byte stream is byte-compatible with `gift_tcb_core::gfc3::verify_gfc3`.
///
/// # Errors
///
/// Returns `Err(String)` if term interning, input clause encoding, or final
/// `GFC3-v1 Raw` serialization fails in [`Gfc3Emitter`].
pub fn emit_verified_farkas_certificate(artifact_sha256: [u8; 32]) -> Result<Vec<u8>, String> {
    let mut emitter = Gfc3Emitter::new(false);
    let x = emitter
        .intern_term(DagTerm::Var {
            sort: TermSort::Int,
            sym_id: 0,
        })
        .map_err(|err| err.to_string())?;
    let zero = emitter
        .intern_term(DagTerm::I64Const(0))
        .map_err(|err| err.to_string())?;
    let neg_one = emitter
        .intern_term(DagTerm::I64Const(-1))
        .map_err(|err| err.to_string())?;
    let neg_x = emitter
        .intern_term(DagTerm::MulConst {
            coeff_le: i256_from_i64(-1),
            arg: x,
        })
        .map_err(|err| err.to_string())?;
    let x_le_zero = emitter
        .intern_term(DagTerm::Le(x, zero))
        .map_err(|err| err.to_string())?;
    let neg_x_le_neg_one = emitter
        .intern_term(DagTerm::Le(neg_x, neg_one))
        .map_err(|err| err.to_string())?;

    let c1 = emitter
        .add_input_clause(false, vec![encode_lit(x_le_zero, false)])
        .map_err(|err| err.to_string())?;
    let c2 = emitter
        .add_input_clause(false, vec![encode_lit(neg_x_le_neg_one, false)])
        .map_err(|err| err.to_string())?;

    emitter.push_step(ProofStep::FarkasI256 {
        derive_le: false,
        pairs: vec![(c1, i256_from_i64(1)), (c2, i256_from_i64(1))],
        out_le_term: None,
    });

    let cert = emitter
        .finish(&artifact_sha256)
        .map_err(|err| err.to_string())?;
    Ok(cert.bytes)
}

/// Validates the 48-byte `GFC3-v1 Raw` envelope header and exact payload framing
/// of `cert_bytes`, returning the declared `payload_len` on success.
///
/// This pre-flight check enforces wire framing on the Wall 1 producer side while
/// leaving independent cryptographic and proof-step verification to
/// `gift_tcb_core::gfc3::verify_gfc3` in Wall 2.
///
/// # Errors
///
/// Returns `Err(String)` if `cert_bytes` is shorter than 48 bytes, has a mismatched
/// magic or version word, sets reserved flag bits, declares a zero or oversized
/// payload, has a non-exact trailing byte length, or carries an all-zero digest.
pub fn verify_gfc3_envelope_header(cert_bytes: &[u8]) -> Result<u32, String> {
    let header = cert_bytes
        .get(..GFC3_HEADER_LEN)
        .ok_or_else(|| format!("GFC3 certificate truncated: {} bytes", cert_bytes.len()))?;
    if header.get(0..8) != Some(GFC3_MAGIC.as_slice()) {
        return Err("GFC3 header magic mismatch".to_string());
    }
    let version = u16::from_le_bytes([
        *header.get(8).ok_or("GFC3 header missing version")?,
        *header.get(9).ok_or("GFC3 header missing version")?,
    ]);
    if version != GFC3_VERSION {
        return Err(format!("GFC3 unsupported version: {version}"));
    }
    let flags = u16::from_le_bytes([
        *header.get(10).ok_or("GFC3 header missing flags")?,
        *header.get(11).ok_or("GFC3 header missing flags")?,
    ]);
    if (flags & !GFC3_ALLOWED_FLAGS) != 0 {
        return Err(format!("GFC3 reserved header flags set: {flags:#06x}"));
    }
    let payload_len = u32::from_le_bytes([
        *header.get(12).ok_or("GFC3 header missing payload_len")?,
        *header.get(13).ok_or("GFC3 header missing payload_len")?,
        *header.get(14).ok_or("GFC3 header missing payload_len")?,
        *header.get(15).ok_or("GFC3 header missing payload_len")?,
    ]);
    if payload_len == 0 || payload_len > GFC3_MAX_PAYLOAD_LEN {
        return Err(format!("GFC3 invalid payload_len: {payload_len}"));
    }
    let expected_total = usize::try_from(payload_len)
        .ok()
        .and_then(|n| GFC3_HEADER_LEN.checked_add(n))
        .ok_or_else(|| "GFC3 payload_len overflow".to_string())?;
    if cert_bytes.len() != expected_total {
        return Err(format!(
            "GFC3 length mismatch: got {} bytes, expected {expected_total}",
            cert_bytes.len()
        ));
    }
    let digest = header.get(16..48).ok_or("GFC3 header missing digest")?;
    if digest.iter().all(|&b| b == 0) {
        return Err("GFC3 header commitment digest is all-zero".to_string());
    }
    Ok(payload_len)
}

/// Runs the end-to-end Wall 1 contract verification bridge (`vc_gen` -> `gfc3_emit`
/// -> envelope framing validation) for `module` committed to `artifact_sha256`.
///
/// Returns `(obligations_verified, gfc3_bytes)` ready for independent Wall 2
/// replay via `gift_tcb_core::gfc3::verify_gfc3`.
///
/// # Errors
///
/// Returns `Err(String)` if any contract in `module` is falsified, vacuous, or
/// tautological, if `GFC3-v1 Raw` emission fails, or if the emitted envelope
/// fails [`verify_gfc3_envelope_header`].
pub fn verify_contract_end_to_end(
    module: &UpqModule,
    artifact_sha256: [u8; 32],
) -> Result<(usize, Vec<u8>), String> {
    let (obligations, bytes) = verify_module_contracts_and_emit_gfc3(module, artifact_sha256)?;
    let _payload_len = verify_gfc3_envelope_header(&bytes)?;
    Ok((obligations, bytes))
}

#[cfg(test)]
#[path = "e2e_bridge_tests.rs"]
mod tests;
