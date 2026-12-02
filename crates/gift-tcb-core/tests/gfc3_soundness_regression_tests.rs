// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! Adversarial soundness regression tests for Wall-2 `GFC3-v1 Raw` (`A01` P0/P1 fixes).
//!
//! Covers:
//! - `P0-1`: Vacuous `OP_ANTI_TAUT` bypass with zero `CLAUSE_FLAG_IS_PREMISE` clauses.
//! - `P0-2`: Duplicate `TERM_VAR (sort, sym_id)` aliasing bypass in `OP_ANTI_TAUT`.
//! - `P0-3`: Dual-witness `OP_ANTI_TAUT` (`sub5 = 1`: `w_sat` + `w_viol`) acceptance & rejection.
//! - `P1-1`: Single-spine parity between `verify_gfc3` and `verify_gfc3_with_ext`.
//! - `P1-2`: Sort enforcement on `TERM_ADT_PROJ`, clause literals, `OP_FARKAS_I256` `Eq`, and `OP_RES_CONS`.

use gift_tcb_core::gfc3::{
    CLAUSE_FLAG_IS_PREMISE, ExtChecker, GFC3_FLAG_REQ_ANTI_TAUT, GFC3_VERSION, Gfc3Error,
    Gfc3Header, OP_ANTI_TAUT, OP_FARKAS_I256, OP_RES_CONS, OP_RUP_ADD, TERM_ADT_PROJ,
    TERM_BOOL_CONST, TERM_EQ, TERM_I64_CONST, TERM_LE, TERM_VAR, compute_cert_sha256,
    compute_vc_sha256, encode_prefix_varint4, step_tag, verify_gfc3, verify_gfc3_with_ext,
};
use gift_tcb_core::i256::I256;

fn push_pv4(out: &mut Vec<u8>, value: u32) {
    let mut buf = [0u8; 4];
    let len = encode_prefix_varint4(value, &mut buf).expect("valid PrefixVarint-4");
    out.extend_from_slice(&buf[..len]);
}

const fn lit(tid: u32, neg: bool) -> u32 {
    (tid << 1) | (neg as u32)
}

fn build_cert(flags: u16, art: &[u8; 32], sec1: &[u8], sec2: &[u8], sec3: &[u8]) -> Vec<u8> {
    let vc = compute_vc_sha256(sec1, sec2);
    let mut hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags,
        payload_len: (sec1.len() + sec2.len() + sec3.len()) as u32,
        payload_sha256: [0u8; 32],
    };
    hdr.payload_sha256 = compute_cert_sha256(art, &hdr.prefix_bytes(), &vc, sec3);
    let mut out = Vec::with_capacity(48 + hdr.payload_len as usize);
    out.extend_from_slice(&hdr.to_bytes());
    out.extend_from_slice(sec1);
    out.extend_from_slice(sec2);
    out.extend_from_slice(sec3);
    out
}

fn dummy_ext(_fuel: &mut u64, _slot: u8, _digest: &[u8; 32], _args: &[u8], _out: &[u32]) -> bool {
    false
}

#[test]
fn p0_1_rejects_vacuous_anti_taut_with_zero_premise_clauses() {
    let art = [0xA1; 32];
    // Term 0: BoolVar(sym=0)
    let mut s1 = Vec::new();
    push_pv4(&mut s1, 1);
    s1.push(TERM_VAR);
    s1.push(0);
    push_pv4(&mut s1, 0);

    // Adversarial Section 2: ZERO clauses marked CLAUSE_FLAG_IS_PREMISE (flags = 0 on both).
    let mut s2 = Vec::new();
    push_pv4(&mut s2, 2);
    s2.push(0);
    push_pv4(&mut s2, 1);
    push_pv4(&mut s2, lit(0, false));
    s2.push(0);
    push_pv4(&mut s2, 1);
    push_pv4(&mut s2, lit(0, true));

    // Attempt vacuous OP_ANTI_TAUT(sub5=0, assign_count=0) + RUP empty clause.
    let mut s3 = Vec::new();
    s3.push(step_tag(OP_ANTI_TAUT, 0));
    push_pv4(&mut s3, 0);
    s3.push(step_tag(OP_RUP_ADD, 0));
    push_pv4(&mut s3, 0);
    push_pv4(&mut s3, 2);
    push_pv4(&mut s3, 1);
    push_pv4(&mut s3, 2);

    let cert = build_cert(GFC3_FLAG_REQ_ANTI_TAUT, &art, &s1, &s2, &s3);
    assert_eq!(verify_gfc3(&cert, &art), Err(Gfc3Error::AntiTautFailed));

    // Single-spine parity: verify_gfc3_with_ext must enforce the exact same rejection.
    let exts = [ExtChecker {
        slot_id: 3,
        checker: dummy_ext,
    }];
    assert_eq!(
        verify_gfc3_with_ext(&cert, &art, &exts),
        Err(Gfc3Error::AntiTautFailed)
    );
}

#[test]
fn p0_2_rejects_duplicate_term_var_sym_id_aliasing() {
    let art = [0xA2; 32];
    // Two TERM_VAR nodes with identical (sort=1, sym_id=0): adversarial aliasing attempt.
    let mut s1 = Vec::new();
    push_pv4(&mut s1, 2);
    s1.push(TERM_VAR);
    s1.push(1);
    push_pv4(&mut s1, 0);
    s1.push(TERM_VAR);
    s1.push(1);
    push_pv4(&mut s1, 0);

    let mut s2 = Vec::new();
    push_pv4(&mut s2, 0);
    let cert = build_cert(0, &art, &s1, &s2, &[]);
    assert_eq!(verify_gfc3(&cert, &art), Err(Gfc3Error::TermCycleOrOob));

    // Distinct sorts sharing sym_id=0 (Bool sym=0 and Int sym=0) remain legal.
    let mut s1_ok = Vec::new();
    push_pv4(&mut s1_ok, 2);
    s1_ok.push(TERM_VAR);
    s1_ok.push(0); // Bool, sym_id=0
    push_pv4(&mut s1_ok, 0);
    s1_ok.push(TERM_VAR);
    s1_ok.push(1); // Int, sym_id=0
    push_pv4(&mut s1_ok, 0);

    let mut s2_ok = Vec::new();
    push_pv4(&mut s2_ok, 2);
    s2_ok.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut s2_ok, 1);
    push_pv4(&mut s2_ok, lit(0, false));
    s2_ok.push(0);
    push_pv4(&mut s2_ok, 1);
    push_pv4(&mut s2_ok, lit(0, true));

    let mut s3_ok = Vec::new();
    s3_ok.push(step_tag(OP_ANTI_TAUT, 0));
    push_pv4(&mut s3_ok, 1);
    push_pv4(&mut s3_ok, 0);
    s3_ok.push(0);
    s3_ok.push(1);
    s3_ok.push(step_tag(OP_RUP_ADD, 0));
    push_pv4(&mut s3_ok, 0);
    push_pv4(&mut s3_ok, 2);
    push_pv4(&mut s3_ok, 1);
    push_pv4(&mut s3_ok, 2);

    let cert_ok = build_cert(GFC3_FLAG_REQ_ANTI_TAUT, &art, &s1_ok, &s2_ok, &s3_ok);
    assert!(verify_gfc3(&cert_ok, &art).is_ok());
}

#[test]
fn p0_3_dual_witness_anti_taut_sub5_1_accepts_valid_and_rejects_tautology() {
    let art = [0xA3; 32];
    // Terms: 0=BoolVar(p), 1=BoolVar(q)
    let mut s1 = Vec::new();
    push_pv4(&mut s1, 2);
    s1.push(TERM_VAR);
    s1.push(0);
    push_pv4(&mut s1, 0);
    s1.push(TERM_VAR);
    s1.push(0);
    push_pv4(&mut s1, 1);

    // Premises: c1=[p], c2=[!p, q]; Negated goal: c3=[!q]
    let mut s2 = Vec::new();
    push_pv4(&mut s2, 3);
    s2.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut s2, 1);
    push_pv4(&mut s2, lit(0, false));
    s2.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut s2, 2);
    push_pv4(&mut s2, lit(0, true));
    push_pv4(&mut s2, lit(1, false));
    s2.push(0); // negated goal
    push_pv4(&mut s2, 1);
    push_pv4(&mut s2, lit(1, true));

    // Valid dual-witness OP_ANTI_TAUT (sub5=1):
    // w_sat: p=true, q=true (satisfies premises c1, c2)
    // w_viol: q=false (satisfies negated goal c3)
    let mut s3 = Vec::new();
    s3.push(step_tag(OP_ANTI_TAUT, 1));
    push_pv4(&mut s3, 2);
    push_pv4(&mut s3, 0);
    s3.push(0);
    s3.push(1);
    push_pv4(&mut s3, 1);
    s3.push(0);
    s3.push(1);
    push_pv4(&mut s3, 1);
    push_pv4(&mut s3, 1);
    s3.push(0);
    s3.push(0);
    s3.push(step_tag(OP_RUP_ADD, 0));
    push_pv4(&mut s3, 0);
    push_pv4(&mut s3, 3);
    push_pv4(&mut s3, 1);
    push_pv4(&mut s3, 2);
    push_pv4(&mut s3, 3);

    let cert = build_cert(GFC3_FLAG_REQ_ANTI_TAUT, &art, &s1, &s2, &s3);
    assert!(verify_gfc3(&cert, &art).is_ok());

    // Forged w_viol (q=true fails negated goal [!q]) must be rejected.
    let mut s3_bad_viol = Vec::new();
    s3_bad_viol.push(step_tag(OP_ANTI_TAUT, 1));
    push_pv4(&mut s3_bad_viol, 2);
    push_pv4(&mut s3_bad_viol, 0);
    s3_bad_viol.push(0);
    s3_bad_viol.push(1);
    push_pv4(&mut s3_bad_viol, 1);
    s3_bad_viol.push(0);
    s3_bad_viol.push(1);
    push_pv4(&mut s3_bad_viol, 1);
    push_pv4(&mut s3_bad_viol, 1);
    s3_bad_viol.push(0);
    s3_bad_viol.push(1); // fails [!q]
    let cert_bad_viol = build_cert(GFC3_FLAG_REQ_ANTI_TAUT, &art, &s1, &s2, &s3_bad_viol);
    assert_eq!(
        verify_gfc3(&cert_bad_viol, &art),
        Err(Gfc3Error::AntiTautFailed)
    );

    // Invalid sub5=2 must fail closed.
    let mut s3_bad_sub = Vec::new();
    s3_bad_sub.push(step_tag(OP_ANTI_TAUT, 2));
    let cert_bad_sub = build_cert(0, &art, &s1, &s2, &s3_bad_sub);
    assert_eq!(
        verify_gfc3(&cert_bad_sub, &art),
        Err(Gfc3Error::InvalidStepSub5(2))
    );
}

#[test]
fn p1_2_enforces_sorts_on_adt_proj_clause_lit_farkas_eq_and_res_cons() {
    let art = [0xA4; 32];
    let mut empty_s2 = Vec::new();
    push_pv4(&mut empty_s2, 0);

    // 1. TERM_ADT_PROJ on Int term must fail with InvalidSort(1).
    let mut s1_proj = Vec::new();
    push_pv4(&mut s1_proj, 2);
    s1_proj.push(TERM_I64_CONST);
    s1_proj.extend_from_slice(&42i64.to_le_bytes());
    s1_proj.push(TERM_ADT_PROJ);
    push_pv4(&mut s1_proj, 0);
    push_pv4(&mut s1_proj, 0);
    push_pv4(&mut s1_proj, 0);
    let cert_proj = build_cert(0, &art, &s1_proj, &empty_s2, &[]);
    assert_eq!(
        verify_gfc3(&cert_proj, &art),
        Err(Gfc3Error::InvalidSort(1))
    );

    // 2. Section 2 clause literal referencing Int term must fail with InvalidSort(1).
    let mut s1_int = Vec::new();
    push_pv4(&mut s1_int, 1);
    s1_int.push(TERM_I64_CONST);
    s1_int.extend_from_slice(&7i64.to_le_bytes());
    let mut s2_bad_lit = Vec::new();
    push_pv4(&mut s2_bad_lit, 1);
    s2_bad_lit.push(0);
    push_pv4(&mut s2_bad_lit, 1);
    push_pv4(&mut s2_bad_lit, lit(0, false));
    let cert_lit = build_cert(0, &art, &s1_int, &s2_bad_lit, &[]);
    assert_eq!(verify_gfc3(&cert_lit, &art), Err(Gfc3Error::InvalidSort(1)));

    // 3. OP_FARKAS_I256 over Eq(Bool, Bool) must fail with InvalidSort(0).
    let mut s1_beq = Vec::new();
    push_pv4(&mut s1_beq, 3);
    s1_beq.push(TERM_BOOL_CONST);
    s1_beq.push(0);
    s1_beq.push(TERM_BOOL_CONST);
    s1_beq.push(1);
    s1_beq.push(TERM_EQ);
    push_pv4(&mut s1_beq, 0);
    push_pv4(&mut s1_beq, 1);
    let mut s2_beq = Vec::new();
    push_pv4(&mut s2_beq, 1);
    s2_beq.push(0);
    push_pv4(&mut s2_beq, 1);
    push_pv4(&mut s2_beq, lit(2, false));
    let mut s3_farkas = Vec::new();
    s3_farkas.push(step_tag(OP_FARKAS_I256, 0));
    push_pv4(&mut s3_farkas, 1);
    push_pv4(&mut s3_farkas, 1);
    s3_farkas.extend_from_slice(&I256::ONE.to_le_bytes());
    let cert_farkas = build_cert(0, &art, &s1_beq, &s2_beq, &s3_farkas);
    assert_eq!(
        verify_gfc3(&cert_farkas, &art),
        Err(Gfc3Error::InvalidSort(0))
    );

    // 4. OP_RES_CONS with Bool budget_term must fail with InvalidSort(0).
    let mut s1_rc = Vec::new();
    push_pv4(&mut s1_rc, 3);
    s1_rc.push(TERM_BOOL_CONST);
    s1_rc.push(1);
    s1_rc.push(TERM_I64_CONST);
    s1_rc.extend_from_slice(&0i64.to_le_bytes());
    s1_rc.push(TERM_LE);
    push_pv4(&mut s1_rc, 1);
    push_pv4(&mut s1_rc, 1);
    let mut s2_rc = Vec::new();
    push_pv4(&mut s2_rc, 1);
    s2_rc.push(0);
    push_pv4(&mut s2_rc, 1);
    push_pv4(&mut s2_rc, lit(2, false));
    let mut s3_rc = Vec::new();
    s3_rc.push(step_tag(OP_RES_CONS, 0x01));
    push_pv4(&mut s3_rc, 0);
    push_pv4(&mut s3_rc, 0);
    push_pv4(&mut s3_rc, 0); // BoolConst as budget_term!
    push_pv4(&mut s3_rc, 1);
    let cert_rc = build_cert(0, &art, &s1_rc, &s2_rc, &s3_rc);
    assert_eq!(verify_gfc3(&cert_rc, &art), Err(Gfc3Error::InvalidSort(0)));
}
