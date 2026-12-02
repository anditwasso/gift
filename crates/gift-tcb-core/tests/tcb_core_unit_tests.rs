// SPDX-License-Identifier: MPL-2.0
//! Integration-style unit tests for `gift-tcb-core` public APIs (`TEST-SEP` compliant).

use core::cmp::Ordering;

use gift_tcb_core::gfc3::{
    CLAUSE_FLAG_IS_PREMISE, ExtChecker, GFC3_FLAG_REQ_ANTI_TAUT, GFC3_MAX_PAYLOAD_LEN,
    GFC3_VERSION, Gfc3Error, Gfc3Header, OP_ADT_RULE, OP_ANTI_TAUT, OP_DEL, OP_EQ_CHAIN,
    OP_EXT_CALL, OP_FARKAS_I256, OP_RES_CONS, OP_RUP_ADD, PREFIX_VARINT4_MAX, TERM_ADD,
    TERM_ADT_CTOR, TERM_APP, TERM_BOOL_CONST, TERM_EQ, TERM_I64_CONST, TERM_LE, TERM_NOT, TERM_VAR,
    compute_cert_sha256, compute_ext_witness_digest, compute_vc_sha256, decode_prefix_varint4,
    encode_prefix_varint4, step_tag, verify_gfc3, verify_gfc3_with_ext,
};
use gift_tcb_core::i256::I256;
use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

#[test]
fn evidence_mk_id_and_receipt() {
    assert!(EvidenceLevel::Trust < EvidenceLevel::Dst);
    assert!(EvidenceLevel::Dst < EvidenceLevel::Proven);
    assert_eq!(EvidenceLevel::from_u8(2), Some(EvidenceLevel::Proven));
    assert_eq!(EvidenceLevel::from_u8(3), None);
    assert_eq!(MkId::new(12).map(MkId::get), Some(12));
    assert!(MkId::new(13).is_none());

    let mk = MkId::new(5).expect("valid mk_id");
    let r = CoreReceipt::seal(mk, EvidenceLevel::Proven, b"kernel-proof");
    assert_eq!(r.mk_id(), mk);
    assert_eq!(r.evidence(), EvidenceLevel::Proven);
    assert!(r.verify_payload(b"kernel-proof"));
    assert!(!r.verify_payload(b"tampered"));
}

const Z: I256 = I256::ZERO;
const O: I256 = I256::ONE;
const N: I256 = I256::NEG_ONE;
const MIN: I256 = I256::MIN;
const MAX: I256 = I256::MAX;
const fn from_i64(v: i64) -> I256 {
    I256::from_i64(v)
}

#[test]
fn i256_basics_bytes_and_ordering() {
    assert!(Z.is_zero() && !Z.is_neg() && !Z.is_pos());
    assert!(O.is_pos() && !O.is_neg());
    assert!(N.is_neg() && !N.is_pos());
    assert_eq!(
        (from_i64(-1), from_i64(0), from_i64(42).to_le_bytes()[0]),
        (N, Z, 42)
    );
    let sample = I256([
        0x0123_4567_89ab_cdef,
        0xfedc_ba98_7654_3210,
        7,
        0x7fff_ffff_ffff_ffff,
    ]);
    assert_eq!(I256::from_le_bytes(sample.to_le_bytes()), sample);
    for w in [MIN, from_i64(-100), from_i64(-50), N, Z, O, MAX].windows(2) {
        assert_eq!(w[0].cmp(&w[1]), Ordering::Less);
    }
}

#[test]
fn i256_checked_add_sub_neg_and_overflows() {
    let a = I256([u64::MAX, u64::MAX, 0, 0]);
    let c = I256([0, 0, 1, 0]);
    let max_m1 = I256([u64::MAX - 1, u64::MAX, u64::MAX, (1 << 63) - 1]);
    for (sub, x, y, want) in [
        (false, from_i64(10), from_i64(-3), Some(from_i64(7))),
        (false, MAX, O, None),
        (false, MIN, N, None),
        (false, MAX, N, Some(max_m1)),
        (false, a, O, Some(c)),
        (true, MIN, O, None),
        (true, MAX, N, None),
        (true, Z, MIN, None),
        (true, c, O, Some(a)),
    ] {
        assert_eq!(
            if sub {
                x.checked_sub(y)
            } else {
                x.checked_add(y)
            },
            want
        );
    }
    assert_eq!(MIN.checked_neg(), None);
    assert_eq!(MAX.checked_neg(), Some(MIN.checked_add(O).unwrap()));
}

#[test]
fn i256_checked_mul_exact_and_boundaries() {
    let p128 = I256([0, 0, 1, 0]);
    let p127 = I256([0, 1u64 << 63, 0, 0]);
    let big = I256([0, 1, 0, 0]);
    for (x, y, want) in [
        (from_i64(-7), from_i64(9), Some(from_i64(-63))),
        (from_i64(-7), from_i64(-9), Some(from_i64(63))),
        (MIN, Z, Some(Z)),
        (MIN, O, Some(MIN)),
        (MIN, N, None),
        (MAX, from_i64(2), None),
        (p128, p127, None),
        (p128.checked_neg().unwrap(), p127, Some(MIN)),
        (big, big, Some(p128)),
    ] {
        assert_eq!(x.checked_mul(y), want);
    }
}

const NIST_ABC: &[u8; 32] = b"\xba\x78\x16\xbf\x8f\x01\xcf\xea\x41\x41\x40\xde\x5d\xae\x22\x23\
    \xb0\x03\x61\xa3\x96\x17\x7a\x9c\xb4\x10\xff\x61\xf2\x00\x15\xad";

#[test]
fn sha256_nist_abc_oneshot_and_streaming() {
    assert_eq!(Sha256::digest(b"abc"), *NIST_ABC);
    let mut h = Sha256::new();
    h.update(b"a");
    h.update(b"bc");
    assert_eq!(h.finalize(), *NIST_ABC);
}

struct Buf {
    data: [u8; 4096],
    len: usize,
}

impl Buf {
    fn new() -> Self {
        Self {
            data: [0; 4096],
            len: 0,
        }
    }
    fn u8(&mut self, v: u8) {
        self.data[self.len] = v;
        self.len += 1;
    }
    fn bytes(&mut self, s: &[u8]) {
        self.data[self.len..self.len + s.len()].copy_from_slice(s);
        self.len += s.len();
    }
    fn pv4(&mut self, v: u32) {
        let mut b = [0u8; 4];
        let n = encode_prefix_varint4(v, &mut b).unwrap();
        self.bytes(&b[..n]);
    }
    fn slice(&self) -> &[u8] {
        &self.data[..self.len]
    }
}

fn build_proof(flags: u16, artifact: &[u8; 32], sec1: &[u8], sec2: &[u8], sec3: &[u8]) -> Buf {
    let mut out = Buf::new();
    let vc = compute_vc_sha256(sec1, sec2);
    let mut hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags,
        payload_len: (sec1.len() + sec2.len() + sec3.len()) as u32,
        payload_sha256: [0u8; 32],
    };
    hdr.payload_sha256 = compute_cert_sha256(artifact, &hdr.prefix_bytes(), &vc, sec3);
    out.bytes(&hdr.to_bytes());
    out.bytes(sec1);
    out.bytes(sec2);
    out.bytes(sec3);
    out
}

fn lit(tid: u32, neg: bool) -> u32 {
    (tid << 1) | u32::from(neg)
}

#[test]
fn gfc3_header_parse_quota_and_rejections() {
    let hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags: 1,
        payload_len: 1024,
        payload_sha256: [0xAB; 32],
    };
    let mut raw = hdr.to_bytes();
    let parsed = Gfc3Header::parse(&raw).expect("valid header");
    assert_eq!(parsed, hdr);
    assert_eq!(parsed.quota(), 16 * (48 + 1024));

    raw[0] = b'X';
    assert_eq!(Gfc3Header::parse(&raw), Err(Gfc3Error::InvalidMagic));
    raw[0] = b'G';
    raw[10..12].copy_from_slice(&0x0002u16.to_le_bytes());
    assert_eq!(Gfc3Header::parse(&raw), Err(Gfc3Error::ReservedFlagsSet(2)));
    raw[10..12].copy_from_slice(&0u16.to_le_bytes());
    raw[12..16].copy_from_slice(&(GFC3_MAX_PAYLOAD_LEN + 1).to_le_bytes());
    assert_eq!(
        Gfc3Header::parse(&raw),
        Err(Gfc3Error::PayloadTooLarge(GFC3_MAX_PAYLOAD_LEN + 1))
    );
}

#[test]
fn gfc3_prefix_varint4_canonical_and_rejections() {
    for &v in &[
        0u32,
        127,
        128,
        16_383,
        16_384,
        2_097_151,
        2_097_152,
        PREFIX_VARINT4_MAX,
    ] {
        let mut buf = [0u8; 4];
        let n = encode_prefix_varint4(v, &mut buf).expect("encode");
        assert_eq!(decode_prefix_varint4(&buf[..n]), Ok((v, n)));
    }
    assert_eq!(
        decode_prefix_varint4(&[0x00, 0x01, 0x02, 0x03]),
        Err(Gfc3Error::InvalidVarintTag)
    );
    assert_eq!(
        decode_prefix_varint4(&[0x02, 0x00]),
        Err(Gfc3Error::OverlongVarint)
    );
    assert_eq!(
        decode_prefix_varint4(&[0xFC, 0xFF, 0x00]),
        Err(Gfc3Error::OverlongVarint)
    );
}

#[test]
fn gfc3_op_rup_add_del_and_anti_taut() {
    let art = [0x11; 32];
    // Terms: 0=BoolVar(p), 1=BoolVar(q)
    let mut s1 = Buf::new();
    s1.pv4(2);
    s1.u8(TERM_VAR);
    s1.u8(0);
    s1.pv4(0);
    s1.u8(TERM_VAR);
    s1.u8(0);
    s1.pv4(1);
    // Clauses: c1=[p] (premise), c2=[!p, q], c3=[!q]
    let mut s2 = Buf::new();
    s2.pv4(3);
    s2.u8(CLAUSE_FLAG_IS_PREMISE);
    s2.pv4(1);
    s2.pv4(lit(0, false));
    s2.u8(0);
    s2.pv4(2);
    s2.pv4(lit(0, true));
    s2.pv4(lit(1, false));
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(1, true));
    // Steps: ANTI_TAUT(p=true), RUP_ADD [q] hints=[1,2], DEL [2], RUP_ADD [] hints=[4,3]
    let mut s3 = Buf::new();
    s3.u8(step_tag(OP_ANTI_TAUT, 0));
    s3.pv4(1);
    s3.pv4(0);
    s3.u8(0);
    s3.u8(1);
    s3.u8(step_tag(OP_RUP_ADD, 0));
    s3.pv4(1);
    s3.pv4(lit(1, false));
    s3.pv4(2);
    s3.pv4(1);
    s3.pv4(2);
    s3.u8(step_tag(OP_DEL, 0));
    s3.pv4(1);
    s3.pv4(2);
    s3.u8(step_tag(OP_RUP_ADD, 0));
    s3.pv4(0);
    s3.pv4(2);
    s3.pv4(4);
    s3.pv4(3);

    let proof = build_proof(
        GFC3_FLAG_REQ_ANTI_TAUT,
        &art,
        s1.slice(),
        s2.slice(),
        s3.slice(),
    );
    let v = verify_gfc3(proof.slice(), &art).expect("valid rup+del+anti_taut");
    assert_eq!(v.steps_executed, 4);

    // Reject missing ANTI_TAUT when flag is set
    let mut s3_no_at = Buf::new();
    s3_no_at.u8(step_tag(OP_RUP_ADD, 0));
    s3_no_at.pv4(0);
    s3_no_at.pv4(3);
    s3_no_at.pv4(1);
    s3_no_at.pv4(2);
    s3_no_at.pv4(3);
    let p_no_at = build_proof(
        GFC3_FLAG_REQ_ANTI_TAUT,
        &art,
        s1.slice(),
        s2.slice(),
        s3_no_at.slice(),
    );
    assert_eq!(
        verify_gfc3(p_no_at.slice(), &art),
        Err(Gfc3Error::MissingAntiTaut)
    );

    // Reject double DEL
    let mut s3_dbl = Buf::new();
    s3_dbl.u8(step_tag(OP_DEL, 0));
    s3_dbl.pv4(2);
    s3_dbl.pv4(2);
    s3_dbl.pv4(2);
    let p_dbl = build_proof(0, &art, s1.slice(), s2.slice(), s3_dbl.slice());
    assert_eq!(
        verify_gfc3(p_dbl.slice(), &art),
        Err(Gfc3Error::InvalidClauseRef(2))
    );

    // Reject dangling reference after DEL
    let mut s3_dang = Buf::new();
    s3_dang.u8(step_tag(OP_DEL, 0));
    s3_dang.pv4(1);
    s3_dang.pv4(2);
    s3_dang.u8(step_tag(OP_RUP_ADD, 0));
    s3_dang.pv4(0);
    s3_dang.pv4(3);
    s3_dang.pv4(1);
    s3_dang.pv4(2);
    s3_dang.pv4(3);
    let p_dang = build_proof(0, &art, s1.slice(), s2.slice(), s3_dang.slice());
    assert_eq!(
        verify_gfc3(p_dang.slice(), &art),
        Err(Gfc3Error::InvalidClauseRef(2))
    );

    // Reject forged ANTI_TAUT (p=false fails premise [p])
    let mut s3_bad_at = Buf::new();
    s3_bad_at.u8(step_tag(OP_ANTI_TAUT, 0));
    s3_bad_at.pv4(1);
    s3_bad_at.pv4(0);
    s3_bad_at.u8(0);
    s3_bad_at.u8(0);
    let p_bad_at = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad_at.slice());
    assert_eq!(
        verify_gfc3(p_bad_at.slice(), &art),
        Err(Gfc3Error::AntiTautFailed)
    );
}

#[test]
fn gfc3_op_eq_chain_trans_sym_refl_cong() {
    let art = [0x22; 32];
    // Terms: 0=x, 1=y, 2=z, 3=Eq(x,y), 4=Eq(z,y), 5=Eq(x,z), 6=f(x), 7=f(z), 8=Eq(f(x),f(z)), 9=Eq(x,x)
    let mut s1 = Buf::new();
    s1.pv4(10);
    for sym in 0..3 {
        s1.u8(TERM_VAR);
        s1.u8(1);
        s1.pv4(sym);
    }
    s1.u8(TERM_EQ);
    s1.pv4(0);
    s1.pv4(1);
    s1.u8(TERM_EQ);
    s1.pv4(2);
    s1.pv4(1);
    s1.u8(TERM_EQ);
    s1.pv4(0);
    s1.pv4(2);
    s1.u8(TERM_APP);
    s1.pv4(7);
    s1.pv4(1);
    s1.pv4(0);
    s1.u8(TERM_APP);
    s1.pv4(7);
    s1.pv4(1);
    s1.pv4(2);
    s1.u8(TERM_EQ);
    s1.pv4(6);
    s1.pv4(7);
    s1.u8(TERM_EQ);
    s1.pv4(0);
    s1.pv4(0);
    // Clauses: c1=[x=y], c2=[z=y], c3=[!(f(x)=f(z))]
    let mut s2 = Buf::new();
    s2.pv4(3);
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(3, false));
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(4, false));
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(8, true));
    // Steps: c4=REFL(x=x), c5=TRANS+SYM(x=z via c1,c2), c6=CONG(f(x)=f(z) via c5), c7=RUP [] via c6,c3
    let mut s3 = Buf::new();
    s3.u8(step_tag(OP_EQ_CHAIN, 0));
    s3.pv4(9);
    s3.pv4(0);
    s3.u8(step_tag(OP_EQ_CHAIN, 0));
    s3.pv4(5);
    s3.pv4(2);
    s3.pv4(1);
    s3.pv4(2);
    s3.u8(step_tag(OP_EQ_CHAIN, 1));
    s3.pv4(8);
    s3.pv4(1);
    s3.pv4(5);
    s3.u8(step_tag(OP_RUP_ADD, 0));
    s3.pv4(0);
    s3.pv4(2);
    s3.pv4(6);
    s3.pv4(3);

    let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
    assert!(verify_gfc3(proof.slice(), &art).is_ok());

    // Reject broken transitivity chain
    let mut s3_bad = Buf::new();
    s3_bad.u8(step_tag(OP_EQ_CHAIN, 0));
    s3_bad.pv4(5);
    s3_bad.pv4(1);
    s3_bad.pv4(1);
    let p_bad = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad.slice());
    assert_eq!(
        verify_gfc3(p_bad.slice(), &art),
        Err(Gfc3Error::EqChainFailed)
    );
}

#[test]
fn gfc3_op_adt_disjoint_and_inject() {
    let art = [0x33; 32];
    // Terms: 0=x, 1=y, 2=Some(x), 3=Some(y), 4=None, 5=Eq(Some(x),Some(y)), 6=Eq(x,y), 7=Eq(Some(x),None)
    let mut s1 = Buf::new();
    s1.pv4(8);
    s1.u8(TERM_VAR);
    s1.u8(1);
    s1.pv4(0);
    s1.u8(TERM_VAR);
    s1.u8(1);
    s1.pv4(1);
    s1.u8(TERM_ADT_CTOR);
    s1.pv4(1);
    s1.pv4(1);
    s1.pv4(1);
    s1.pv4(0);
    s1.u8(TERM_ADT_CTOR);
    s1.pv4(1);
    s1.pv4(1);
    s1.pv4(1);
    s1.pv4(1);
    s1.u8(TERM_ADT_CTOR);
    s1.pv4(1);
    s1.pv4(0);
    s1.pv4(0);
    s1.u8(TERM_EQ);
    s1.pv4(2);
    s1.pv4(3);
    s1.u8(TERM_EQ);
    s1.pv4(0);
    s1.pv4(1);
    s1.u8(TERM_EQ);
    s1.pv4(2);
    s1.pv4(4);
    // Clauses: c1=[Some(x)=Some(y)], c2=[!(x=y)]
    let mut s2 = Buf::new();
    s2.pv4(2);
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(5, false));
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(6, true));
    // Steps: c3=ADT_DISJOINT(Some(x),None), c4=ADT_INJECT(Some(x),Some(y),0), c5=RUP [] hints=[1,4,2]
    let mut s3 = Buf::new();
    s3.u8(step_tag(OP_ADT_RULE, 0));
    s3.pv4(2);
    s3.pv4(4);
    s3.u8(step_tag(OP_ADT_RULE, 1));
    s3.pv4(2);
    s3.pv4(3);
    s3.pv4(0);
    s3.u8(step_tag(OP_RUP_ADD, 0));
    s3.pv4(0);
    s3.pv4(3);
    s3.pv4(1);
    s3.pv4(4);
    s3.pv4(2);

    let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
    assert!(verify_gfc3(proof.slice(), &art).is_ok());

    // Reject DISJOINT on identical constructor tags
    let mut s3_bad = Buf::new();
    s3_bad.u8(step_tag(OP_ADT_RULE, 0));
    s3_bad.pv4(2);
    s3_bad.pv4(3);
    let p_bad = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad.slice());
    assert_eq!(
        verify_gfc3(p_bad.slice(), &art),
        Err(Gfc3Error::AdtRuleFailed)
    );
}

#[test]
fn gfc3_op_farkas_i256_and_res_cons() {
    let art = [0x44; 32];
    // Prove: x <= 5, 6 <= x => UNSAT via Farkas; also derive (out <= in + budget) + RES_CONS
    // Terms: 0=x, 1=5, 2=6, 3=LE(x,5), 4=LE(6,x), 5=in, 6=out, 7=budget, 8=ADD(in,budget), 9=LE(out,in+budget)
    let mut s1 = Buf::new();
    s1.pv4(10);
    s1.u8(TERM_VAR);
    s1.u8(1);
    s1.pv4(0);
    s1.u8(TERM_I64_CONST);
    s1.bytes(&5i64.to_le_bytes());
    s1.u8(TERM_I64_CONST);
    s1.bytes(&6i64.to_le_bytes());
    s1.u8(TERM_LE);
    s1.pv4(0);
    s1.pv4(1);
    s1.u8(TERM_LE);
    s1.pv4(2);
    s1.pv4(0);
    s1.u8(TERM_VAR);
    s1.u8(1);
    s1.pv4(1);
    s1.u8(TERM_VAR);
    s1.u8(1);
    s1.pv4(2);
    s1.u8(TERM_VAR);
    s1.u8(1);
    s1.pv4(3);
    s1.u8(TERM_ADD);
    s1.pv4(5);
    s1.pv4(7);
    s1.u8(TERM_LE);
    s1.pv4(6);
    s1.pv4(8);
    // Clauses: c1=[x<=5], c2=[6<=x], c3=[out <= in + budget]
    let mut s2 = Buf::new();
    s2.pv4(3);
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(3, false));
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(4, false));
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(9, false));
    // Steps: RES_CONS(mask=0b010, in=[5], out=[6], budget=7, proof=c3), FARKAS_I256(DERIVE_EMPTY, (c1,1)+(c2,1))
    let mut s3 = Buf::new();
    s3.u8(step_tag(OP_RES_CONS, 0b010));
    s3.pv4(1);
    s3.pv4(5);
    s3.pv4(1);
    s3.pv4(6);
    s3.pv4(7);
    s3.pv4(3);
    s3.u8(step_tag(OP_FARKAS_I256, 0));
    s3.pv4(2);
    s3.pv4(1);
    s3.bytes(&I256::ONE.to_le_bytes());
    s3.pv4(2);
    s3.bytes(&I256::ONE.to_le_bytes());

    let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
    let v = verify_gfc3(proof.slice(), &art).expect("valid farkas + res_cons");
    assert_eq!(v.res_cons_mask, 0b010);

    // Reject non-positive Farkas coefficient (0 or -1)
    let mut s3_neg = Buf::new();
    s3_neg.u8(step_tag(OP_FARKAS_I256, 0));
    s3_neg.pv4(1);
    s3_neg.pv4(1);
    s3_neg.bytes(&I256::ZERO.to_le_bytes());
    let p_neg = build_proof(0, &art, s1.slice(), s2.slice(), s3_neg.slice());
    assert_eq!(
        verify_gfc3(p_neg.slice(), &art),
        Err(Gfc3Error::FarkasNonPositiveCoeff)
    );

    // Reject Farkas arithmetic overflow (MAX * 5 + MAX * 5)
    let mut s3_ovf = Buf::new();
    s3_ovf.u8(step_tag(OP_FARKAS_I256, 0));
    s3_ovf.pv4(2);
    s3_ovf.pv4(1);
    s3_ovf.bytes(&I256::MAX.to_le_bytes());
    s3_ovf.pv4(2);
    s3_ovf.bytes(&I256::MAX.to_le_bytes());
    let p_ovf = build_proof(0, &art, s1.slice(), s2.slice(), s3_ovf.slice());
    assert_eq!(
        verify_gfc3(p_ovf.slice(), &art),
        Err(Gfc3Error::ArithmeticOverflow)
    );

    // Reject forged RES_CONS (wrong conservation terms)
    let mut s3_bad_rc = Buf::new();
    s3_bad_rc.u8(step_tag(OP_RES_CONS, 0b010));
    s3_bad_rc.pv4(1);
    s3_bad_rc.pv4(6);
    s3_bad_rc.pv4(1);
    s3_bad_rc.pv4(5);
    s3_bad_rc.pv4(7);
    s3_bad_rc.pv4(3);
    let p_bad_rc = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad_rc.slice());
    assert_eq!(
        verify_gfc3(p_bad_rc.slice(), &art),
        Err(Gfc3Error::ResConsFailed)
    );
}

#[test]
fn gfc3_op_ext_call_and_malformed_rejections() {
    let art = [0x55; 32];
    let mut s1 = Buf::new();
    s1.pv4(1);
    s1.u8(TERM_BOOL_CONST);
    s1.u8(0);
    let mut s2 = Buf::new();
    s2.pv4(0);
    let mut s3 = Buf::new();
    s3.u8(step_tag(OP_EXT_CALL, 2));
    s3.pv4(3);
    s3.bytes(b"ok!");
    s3.pv4(0);

    let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
    // Fail-closed when no extension registered
    assert_eq!(
        verify_gfc3(proof.slice(), &art),
        Err(Gfc3Error::ExtCheckerMissing(2))
    );

    fn ok_ext(fuel: &mut u64, slot: u8, digest: &[u8; 32], args: &[u8], out_lits: &[u32]) -> bool {
        if *fuel < 2 {
            return false;
        }
        *fuel -= 2;
        *digest == compute_ext_witness_digest(slot, args, out_lits) && args == b"ok!"
    }
    let exts = [ExtChecker {
        slot_id: 2,
        checker: ok_ext,
    }];
    let v = verify_gfc3_with_ext(proof.slice(), &art, &exts).expect("ext_call accepted");
    assert_eq!(v.invoked_ext_mask, 1u16 << 2);

    // Malformed rejections: empty, truncated, bad digest, trailing bytes, DAG cycle, unproven empty clause
    assert_eq!(verify_gfc3(&[], &art), Err(Gfc3Error::TruncatedHeader));
    assert_eq!(
        verify_gfc3(&proof.slice()[..proof.len - 1], &art),
        Err(Gfc3Error::TruncatedPayload)
    );
    assert_eq!(
        verify_gfc3(proof.slice(), &[0x99; 32]),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    let mut trailing = Buf::new();
    trailing.bytes(proof.slice());
    trailing.u8(0xFF);
    assert_eq!(
        verify_gfc3(trailing.slice(), &art),
        Err(Gfc3Error::TrailingBytes)
    );

    // DAG cycle / self-reference (node 0 references node 0)
    let mut s1_cyc = Buf::new();
    s1_cyc.pv4(1);
    s1_cyc.u8(TERM_NOT);
    s1_cyc.pv4(0);
    let p_cyc = build_proof(0, &art, s1_cyc.slice(), s2.slice(), &[]);
    assert_eq!(
        verify_gfc3(p_cyc.slice(), &art),
        Err(Gfc3Error::TermCycleOrOob)
    );

    // Unproven empty clause (empty section 3)
    let p_no_empty = build_proof(0, &art, s1.slice(), s2.slice(), &[]);
    assert_eq!(
        verify_gfc3(p_no_empty.slice(), &art),
        Err(Gfc3Error::EmptyClauseNotDerived)
    );
}

#[test]
fn gfc3_rejects_flags_downgrade_adt_arg_spoof_and_bad_sorts() {
    let art = [0x66; 32];
    // 1. Flags 1-bit downgrade (byte 10 bit 0: 1 -> 0) must be rejected.
    let mut s1 = Buf::new();
    s1.pv4(1);
    s1.u8(TERM_VAR);
    s1.u8(0);
    s1.pv4(0);
    let mut s2 = Buf::new();
    s2.pv4(2);
    s2.u8(CLAUSE_FLAG_IS_PREMISE);
    s2.pv4(1);
    s2.pv4(lit(0, false));
    s2.u8(0);
    s2.pv4(1);
    s2.pv4(lit(0, true));
    let mut s3 = Buf::new();
    s3.u8(step_tag(OP_ANTI_TAUT, 0));
    s3.pv4(1);
    s3.pv4(0);
    s3.u8(0);
    s3.u8(1);
    s3.u8(step_tag(OP_RUP_ADD, 0));
    s3.pv4(0);
    s3.pv4(2);
    s3.pv4(1);
    s3.pv4(2);
    let mut proof = build_proof(
        GFC3_FLAG_REQ_ANTI_TAUT,
        &art,
        s1.slice(),
        s2.slice(),
        s3.slice(),
    );
    assert!(verify_gfc3(proof.slice(), &art).is_ok());
    proof.data[10] ^= 0x01;
    assert_eq!(
        verify_gfc3(proof.slice(), &art),
        Err(Gfc3Error::TargetDigestMismatch)
    );

    // 2. OP_ANTI_TAUT must compare AdtCtor type_id and arguments (Some(1) != Some(2)).
    let mut a1 = Buf::new();
    a1.pv4(5);
    a1.u8(TERM_I64_CONST);
    a1.bytes(&1i64.to_le_bytes());
    a1.u8(TERM_I64_CONST);
    a1.bytes(&2i64.to_le_bytes());
    a1.u8(TERM_ADT_CTOR);
    a1.pv4(1);
    a1.pv4(1);
    a1.pv4(1);
    a1.pv4(0);
    a1.u8(TERM_ADT_CTOR);
    a1.pv4(1);
    a1.pv4(1);
    a1.pv4(1);
    a1.pv4(1);
    a1.u8(TERM_EQ);
    a1.pv4(2);
    a1.pv4(3);
    let mut a2 = Buf::new();
    a2.pv4(1);
    a2.u8(CLAUSE_FLAG_IS_PREMISE);
    a2.pv4(1);
    a2.pv4(lit(4, false));
    let mut a3 = Buf::new();
    a3.u8(step_tag(OP_ANTI_TAUT, 0));
    a3.pv4(0);
    let p_adt = build_proof(0, &art, a1.slice(), a2.slice(), a3.slice());
    assert_eq!(
        verify_gfc3(p_adt.slice(), &art),
        Err(Gfc3Error::AntiTautFailed)
    );

    // 3. Section 1 sort checks: NOT(Int) and LE(Bool, Bool) rejected.
    let mut b1 = Buf::new();
    b1.pv4(2);
    b1.u8(TERM_I64_CONST);
    b1.bytes(&0i64.to_le_bytes());
    b1.u8(TERM_NOT);
    b1.pv4(0);
    let mut e2 = Buf::new();
    e2.pv4(0);
    assert_eq!(
        verify_gfc3(
            build_proof(0, &art, b1.slice(), e2.slice(), &[]).slice(),
            &art
        ),
        Err(Gfc3Error::InvalidSort(1))
    );
    let mut b2 = Buf::new();
    b2.pv4(2);
    b2.u8(TERM_BOOL_CONST);
    b2.u8(1);
    b2.u8(TERM_LE);
    b2.pv4(0);
    b2.pv4(0);
    assert_eq!(
        verify_gfc3(
            build_proof(0, &art, b2.slice(), e2.slice(), &[]).slice(),
            &art
        ),
        Err(Gfc3Error::InvalidSort(0))
    );
}
