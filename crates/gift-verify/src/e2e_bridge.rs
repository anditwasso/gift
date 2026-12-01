//! End-to-end `GFC3-v1 Raw` certificate bridge for cross-layer verification parity.
//!
//! Emits minimal, semantically sound `GFC3-v1 Raw` binary certificates via
//! [`crate::gfc3_emit`] that are accepted byte-for-byte by
//! `gift_tcb_core::gfc3::verify_gfc3` without introducing any Cargo dependency
//! on `gift-tcb-core` or external crates.

pub use crate::gfc3_emit::verify_module_contracts_and_emit_gfc3;

use crate::gfc3_emit::{DagTerm, Gfc3Emitter, ProofStep, TermSort, encode_lit, i256_from_i64};

/// Emits a semantically sound `GFC3-v1 Raw` RUP refutation certificate
/// (`Assume(p)` + `Assume(!p)` -> `RUP_ADD([])`) committed to `artifact_sha256`.
///
/// The emitted byte stream is byte-compatible with `gift_tcb_core::gfc3::verify_gfc3`.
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

#[cfg(test)]
mod tests {
    use super::{emit_verified_farkas_certificate, emit_verified_rup_certificate};
    use crate::gfc3_emit::{
        GFC3_HEADER_LEN, GFC3_MAGIC, GFC3_VERSION, OP_FARKAS_I256, compute_cert_sha256,
        compute_vc_sha256, step_tag,
    };

    #[test]
    fn rup_certificate_header_version_and_commitment() {
        let artifact = [0xA5u8; 32];
        let bytes = emit_verified_rup_certificate(artifact).expect("rup cert emits");

        let expected_sec1: [u8; 4] = [0x03, 0x03, 0x00, 0x01];
        let expected_sec2: [u8; 7] = [0x05, 0x00, 0x03, 0x01, 0x00, 0x03, 0x03];
        let expected_sec3: [u8; 5] = [0x00, 0x01, 0x05, 0x03, 0x05];
        let expected_payload_len =
            (expected_sec1.len() + expected_sec2.len() + expected_sec3.len()) as u32;

        assert_eq!(bytes.len(), GFC3_HEADER_LEN + expected_payload_len as usize);
        assert_eq!(&bytes[0..8], &GFC3_MAGIC);
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), GFC3_VERSION);
        assert_eq!(u16::from_le_bytes([bytes[10], bytes[11]]), 0);
        assert_eq!(
            u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
            expected_payload_len
        );

        let sec1 = &bytes[GFC3_HEADER_LEN..GFC3_HEADER_LEN + expected_sec1.len()];
        let sec2_start = GFC3_HEADER_LEN + expected_sec1.len();
        let sec2 = &bytes[sec2_start..sec2_start + expected_sec2.len()];
        let sec3_start = sec2_start + expected_sec2.len();
        let sec3 = &bytes[sec3_start..];

        assert_eq!(sec1, &expected_sec1);
        assert_eq!(sec2, &expected_sec2);
        assert_eq!(sec3, &expected_sec3);

        let expected_vc = compute_vc_sha256(sec1, sec2);
        let mut hdr_prefix = [0u8; 16];
        hdr_prefix.copy_from_slice(&bytes[0..16]);
        let expected_target = compute_cert_sha256(&artifact, &hdr_prefix, &expected_vc, sec3);
        assert_eq!(&bytes[16..48], &expected_target);
    }

    #[test]
    fn farkas_certificate_header_version_and_commitment() {
        let artifact = [0x5Au8; 32];
        let bytes = emit_verified_farkas_certificate(artifact).expect("farkas cert emits");

        let sec1_len = 62usize;
        let sec2_len = 7usize;
        let sec3_len = 68usize;
        let expected_payload_len = (sec1_len + sec2_len + sec3_len) as u32;

        assert_eq!(bytes.len(), GFC3_HEADER_LEN + expected_payload_len as usize);
        assert_eq!(&bytes[0..8], &GFC3_MAGIC);
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), GFC3_VERSION);
        assert_eq!(u16::from_le_bytes([bytes[10], bytes[11]]), 0);
        assert_eq!(
            u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
            expected_payload_len
        );

        let sec1 = &bytes[GFC3_HEADER_LEN..GFC3_HEADER_LEN + sec1_len];
        let sec2_start = GFC3_HEADER_LEN + sec1_len;
        let sec2 = &bytes[sec2_start..sec2_start + sec2_len];
        let sec3_start = sec2_start + sec2_len;
        let sec3 = &bytes[sec3_start..];

        assert_eq!(sec2, &[0x05, 0x00, 0x03, 0x11, 0x00, 0x03, 0x15]);
        assert_eq!(sec3.len(), sec3_len);
        assert_eq!(sec3[0], step_tag(OP_FARKAS_I256, 0));
        assert_eq!(sec3[1], 0x05);

        let expected_vc = compute_vc_sha256(sec1, sec2);
        let mut hdr_prefix = [0u8; 16];
        hdr_prefix.copy_from_slice(&bytes[0..16]);
        let expected_target = compute_cert_sha256(&artifact, &hdr_prefix, &expected_vc, sec3);
        assert_eq!(&bytes[16..48], &expected_target);
    }

    #[test]
    fn distinct_artifacts_produce_distinct_commitments() {
        let a1 = [0x11u8; 32];
        let a2 = [0x22u8; 32];

        let rup1 = emit_verified_rup_certificate(a1).expect("rup1");
        let rup2 = emit_verified_rup_certificate(a2).expect("rup2");
        assert_eq!(&rup1[GFC3_HEADER_LEN..], &rup2[GFC3_HEADER_LEN..]);
        assert_ne!(&rup1[16..48], &rup2[16..48]);

        let fk1 = emit_verified_farkas_certificate(a1).expect("fk1");
        let fk2 = emit_verified_farkas_certificate(a2).expect("fk2");
        assert_eq!(&fk1[GFC3_HEADER_LEN..], &fk2[GFC3_HEADER_LEN..]);
        assert_ne!(&fk1[16..48], &fk2[16..48]);
    }
}
