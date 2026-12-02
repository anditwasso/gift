#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

//! Golden cross-layer parity tests between `gift-verify`'s `gfc3_emit` / `e2e_bridge`
//! certificate encoding and `gift-tcb-core`'s independent `verify_gfc3` verifier.
//!
//! Zero external crates; constructs canonical `GFC3-v1 Raw` RUP and `FARKAS_I256`
//! certificates byte-for-byte identical to `gift_verify::e2e_bridge`, verifies
//! `verify_gfc3` acceptance, and confirms single-bit tampering rejection across
//! header, commitment, and proof-step bytes.

use gift_tcb_core::gfc3::{
    GFC3_FLAG_REQ_ANTI_TAUT, GFC3_HEADER_LEN, GFC3_MAGIC, GFC3_VERSION, Gfc3Error, Gfc3Header,
    OP_FARKAS_I256, OP_RUP_ADD, TERM_I64_CONST, TERM_LE, TERM_MUL_CONST, TERM_VAR,
    compute_cert_sha256, compute_vc_sha256, encode_prefix_varint4, step_tag, verify_gfc3,
};
use gift_tcb_core::i256::I256;

fn push_pv4(out: &mut Vec<u8>, value: u32) {
    let mut buf = [0u8; 4];
    let len = encode_prefix_varint4(value, &mut buf).expect("valid PrefixVarint-4");
    out.extend_from_slice(&buf[..len]);
}

const fn encode_lit(term_id: u32, negated: bool) -> u32 {
    (term_id << 1) | (negated as u32)
}

fn assemble_certificate(
    artifact_sha256: &[u8; 32],
    flags: u16,
    sec1: &[u8],
    sec2: &[u8],
    sec3: &[u8],
) -> (Vec<u8>, [u8; 32]) {
    let vc_sha256 = compute_vc_sha256(sec1, sec2);
    let payload_len = (sec1.len() + sec2.len() + sec3.len()) as u32;
    let mut hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags,
        payload_len,
        payload_sha256: [0u8; 32],
    };
    hdr.payload_sha256 =
        compute_cert_sha256(artifact_sha256, &hdr.prefix_bytes(), &vc_sha256, sec3);

    let mut bytes = Vec::with_capacity(GFC3_HEADER_LEN + payload_len as usize);
    bytes.extend_from_slice(&hdr.to_bytes());
    bytes.extend_from_slice(sec1);
    bytes.extend_from_slice(sec2);
    bytes.extend_from_slice(sec3);
    (bytes, vc_sha256)
}

/// Builds the canonical `GFC3-v1 Raw` RUP certificate matching
/// `gift_verify::e2e_bridge::emit_verified_rup_certificate` byte-for-byte:
/// `Assume(p)` + `Assume(!p)` -> `RUP_ADD([], hints=[1, 2])`.
fn build_canonical_rup_certificate(artifact_sha256: &[u8; 32]) -> (Vec<u8>, [u8; 32]) {
    let mut sec1 = Vec::new();
    push_pv4(&mut sec1, 1);
    sec1.push(TERM_VAR);
    sec1.push(0); // TermSort::Bool
    push_pv4(&mut sec1, 0);

    let mut sec2 = Vec::new();
    push_pv4(&mut sec2, 2);
    sec2.push(0); // is_premise = false
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, encode_lit(0, false));
    sec2.push(0); // is_premise = false
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, encode_lit(0, true));

    let mut sec3 = Vec::new();
    sec3.push(step_tag(OP_RUP_ADD, 0));
    push_pv4(&mut sec3, 0); // empty clause []
    push_pv4(&mut sec3, 2); // 2 hints
    push_pv4(&mut sec3, 1); // c1
    push_pv4(&mut sec3, 2); // c2

    assert_eq!(sec1, [0x03, 0x03, 0x00, 0x01]);
    assert_eq!(sec2, [0x05, 0x00, 0x03, 0x01, 0x00, 0x03, 0x03]);
    assert_eq!(sec3, [0x00, 0x01, 0x05, 0x03, 0x05]);

    assemble_certificate(artifact_sha256, 0, &sec1, &sec2, &sec3)
}

/// Builds the canonical `GFC3-v1 Raw` `FARKAS_I256` certificate matching
/// `gift_verify::e2e_bridge::emit_verified_farkas_certificate` byte-for-byte:
/// `x <= 0` and `-x <= -1` -> empty clause via `FARKAS_I256((c1, 1), (c2, 1))`.
fn build_canonical_farkas_certificate(artifact_sha256: &[u8; 32]) -> (Vec<u8>, [u8; 32]) {
    let mut sec1 = Vec::new();
    push_pv4(&mut sec1, 6);
    // Term 0: Var(Int, sym_id = 0) -> x
    sec1.push(TERM_VAR);
    sec1.push(1); // TermSort::Int
    push_pv4(&mut sec1, 0);
    // Term 1: I64Const(0)
    sec1.push(TERM_I64_CONST);
    sec1.extend_from_slice(&0i64.to_le_bytes());
    // Term 2: I64Const(-1)
    sec1.push(TERM_I64_CONST);
    sec1.extend_from_slice(&(-1i64).to_le_bytes());
    // Term 3: MulConst(-1, x) -> -x
    sec1.push(TERM_MUL_CONST);
    sec1.extend_from_slice(&I256::NEG_ONE.to_le_bytes());
    push_pv4(&mut sec1, 0);
    // Term 4: Le(x, 0)
    sec1.push(TERM_LE);
    push_pv4(&mut sec1, 0);
    push_pv4(&mut sec1, 1);
    // Term 5: Le(-x, -1)
    sec1.push(TERM_LE);
    push_pv4(&mut sec1, 3);
    push_pv4(&mut sec1, 2);

    let mut sec2 = Vec::new();
    push_pv4(&mut sec2, 2);
    sec2.push(0); // is_premise = false
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, encode_lit(4, false));
    sec2.push(0); // is_premise = false
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, encode_lit(5, false));

    let mut sec3 = Vec::new();
    sec3.push(step_tag(OP_FARKAS_I256, 0));
    push_pv4(&mut sec3, 2);
    push_pv4(&mut sec3, 1);
    sec3.extend_from_slice(&I256::ONE.to_le_bytes());
    push_pv4(&mut sec3, 2);
    sec3.extend_from_slice(&I256::ONE.to_le_bytes());

    assert_eq!(sec1.len(), 62);
    assert_eq!(sec2, [0x05, 0x00, 0x03, 0x11, 0x00, 0x03, 0x15]);
    assert_eq!(sec3.len(), 68);

    assemble_certificate(artifact_sha256, 0, &sec1, &sec2, &sec3)
}

#[test]
fn golden_rup_certificate_parity_and_tamper_rejection() {
    let artifact_sha256 = [0xA5u8; 32];
    let (bytes, expected_vc) = build_canonical_rup_certificate(&artifact_sha256);

    assert_eq!(bytes.len(), GFC3_HEADER_LEN + 16);
    assert_eq!(&bytes[0..8], &GFC3_MAGIC);

    let verdict = verify_gfc3(&bytes, &artifact_sha256).expect("canonical RUP cert must verify");
    assert_eq!(verdict.vc_sha256, expected_vc);
    assert_eq!(verdict.steps_executed, 1);
    assert_eq!(verdict.invoked_ext_mask, 0);
    assert_eq!(verdict.res_cons_mask, 0);
    assert!(verdict.fuel_remaining > 0);

    // Wrong artifact digest must fail commitment check.
    let mut wrong_artifact = artifact_sha256;
    wrong_artifact[0] ^= 0x01;
    assert_eq!(
        verify_gfc3(&bytes, &wrong_artifact),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    // Targeted single-bit tampering checks: header magic, version, flags, commitment, proof step.
    let mut bad_magic = bytes.clone();
    bad_magic[0] ^= 0x01;
    assert_eq!(
        verify_gfc3(&bad_magic, &artifact_sha256),
        Err(Gfc3Error::InvalidMagic)
    );

    let mut bad_version = bytes.clone();
    bad_version[8] ^= 0x01;
    assert_eq!(
        verify_gfc3(&bad_version, &artifact_sha256),
        Err(Gfc3Error::UnsupportedVersion(0))
    );

    let mut bad_flag_req_at = bytes.clone();
    bad_flag_req_at[10] ^= GFC3_FLAG_REQ_ANTI_TAUT as u8;
    assert_eq!(
        verify_gfc3(&bad_flag_req_at, &artifact_sha256),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    let mut bad_commitment = bytes.clone();
    bad_commitment[16] ^= 0x80;
    assert_eq!(
        verify_gfc3(&bad_commitment, &artifact_sha256),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    let mut bad_step_hint = bytes.clone();
    bad_step_hint[bytes.len() - 1] ^= 0x02;
    assert_eq!(
        verify_gfc3(&bad_step_hint, &artifact_sha256),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    // Exhaustive single-bit tampering across every byte and bit of the certificate.
    for byte_idx in 0..bytes.len() {
        for bit in 0..8u8 {
            let mut tampered = bytes.clone();
            tampered[byte_idx] ^= 1u8 << bit;
            assert!(
                verify_gfc3(&tampered, &artifact_sha256).is_err(),
                "RUP single-bit flip at byte {byte_idx} bit {bit} must be rejected"
            );
        }
    }
}

#[test]
fn golden_farkas_certificate_parity_and_tamper_rejection() {
    let artifact_sha256 = [0x5Au8; 32];
    let (bytes, expected_vc) = build_canonical_farkas_certificate(&artifact_sha256);

    assert_eq!(bytes.len(), GFC3_HEADER_LEN + 137);
    assert_eq!(&bytes[0..8], &GFC3_MAGIC);

    let verdict =
        verify_gfc3(&bytes, &artifact_sha256).expect("canonical FARKAS_I256 cert must verify");
    assert_eq!(verdict.vc_sha256, expected_vc);
    assert_eq!(verdict.steps_executed, 1);
    assert_eq!(verdict.invoked_ext_mask, 0);
    assert_eq!(verdict.res_cons_mask, 0);
    assert!(verdict.fuel_remaining > 0);

    // Wrong artifact digest must fail commitment check.
    let mut wrong_artifact = artifact_sha256;
    wrong_artifact[31] ^= 0x80;
    assert_eq!(
        verify_gfc3(&bytes, &wrong_artifact),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    // Targeted single-bit tampering checks: header, commitment, and Farkas proof step.
    let mut bad_magic = bytes.clone();
    bad_magic[7] ^= 0x01;
    assert_eq!(
        verify_gfc3(&bad_magic, &artifact_sha256),
        Err(Gfc3Error::InvalidMagic)
    );

    let mut bad_commitment = bytes.clone();
    bad_commitment[47] ^= 0x01;
    assert_eq!(
        verify_gfc3(&bad_commitment, &artifact_sha256),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    // Flipping bit 0 or bit 1 of the first Farkas coefficient is caught by the Section 3 digest.
    let coeff1_offset = GFC3_HEADER_LEN + 62 + 7 + 3;
    let mut zero_coeff = bytes.clone();
    zero_coeff[coeff1_offset] ^= 0x01;
    assert_eq!(
        verify_gfc3(&zero_coeff, &artifact_sha256),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    let mut unbalanced_coeff = bytes.clone();
    unbalanced_coeff[coeff1_offset] ^= 0x02;
    assert_eq!(
        verify_gfc3(&unbalanced_coeff, &artifact_sha256),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    // Exhaustive single-bit tampering across every byte and bit of the certificate.
    for byte_idx in 0..bytes.len() {
        for bit in 0..8u8 {
            let mut tampered = bytes.clone();
            tampered[byte_idx] ^= 1u8 << bit;
            assert!(
                verify_gfc3(&tampered, &artifact_sha256).is_err(),
                "FARKAS single-bit flip at byte {byte_idx} bit {bit} must be rejected"
            );
        }
    }
}
