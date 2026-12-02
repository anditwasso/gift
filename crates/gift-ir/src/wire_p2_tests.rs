// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `wire` (part 2: GFC3-v1 and VWT/PWT).

use super::p1_tests::{patch, rt_fixed};
use super::*;
use WireError as E;

macro_rules! rt_f {
    ($v:expr, $t:ty) => {
        rt_fixed(&$v, <$t>::to_le_bytes, <$t>::decode)
    };
}
macro_rules! assert_err {
    ($expr:expr, $pat:pat) => {
        assert!(matches!($expr, Err($pat)));
    };
}
macro_rules! assert_patches_err {
    ($dec:expr, $bytes:expr; $(($off:expr, $rep:expr) => $pat:pat),+ $(,)?) => { $(assert_err!($dec(&patch($bytes, $off, $rep)), $pat);)+ };
}

#[test]
fn gfc3_raw_full_3section_roundtrip_and_rejections() {
    use {Gfc3AntiTautAssign as A, Gfc3AntiTautVal as V, Gfc3Step as S, Gfc3Term as T};
    let payload = Gfc3Payload {
        terms: vec![
            T::BoolConst(true),
            T::I256Const([0x11; 32]),
            T::I64Const(-42),
            T::Var { sort: 1, sym_id: 7 },
            T::Not(0),
            T::Eq(1, 2),
            T::Le(2, 3),
            T::Add(2, 3),
            T::MulConst {
                coeff_le: [0x02; 32],
                a: 3,
            },
            T::App {
                fn_id: 9,
                args: vec![1, 2],
            },
            T::AdtCtor {
                type_id: 1,
                ctor_tag: 2,
                fields: vec![0, 3],
            },
            T::AdtProj {
                ctor_tag: 2,
                field_idx: 1,
                arg: 10,
            },
        ],
        clauses: vec![
            Gfc3Clause {
                flags: GFC3_CLAUSE_FLAG_IS_PREMISE,
                lits: vec![0, 9],
            },
            Gfc3Clause {
                flags: 0,
                lits: vec![10, 11],
            },
        ],
        steps: vec![
            S::RupAdd {
                lits: vec![0],
                hints: vec![1, 2],
            },
            S::EqChain {
                is_cong: true,
                target_eq_term: 5,
                hops: vec![1],
            },
            S::AdtRule {
                is_inject: false,
                lhs_term: 10,
                rhs_term: 10,
                field_idx: None,
            },
            S::AdtRule {
                is_inject: true,
                lhs_term: 10,
                rhs_term: 10,
                field_idx: Some(1),
            },
            S::FarkasI256 {
                derive_le: true,
                pairs: vec![(1, [0x01; 32])],
                out_le_term: Some(6),
            },
            S::AntiTaut {
                assigns: vec![
                    A {
                        var_term_id: 3,
                        value: V::I64(5),
                    },
                    A {
                        var_term_id: 0,
                        value: V::Bool(true),
                    },
                ],
            },
            S::Del {
                clause_ids: vec![1],
            },
            S::ExtCall(ExtCallFrame {
                ext_slot_id: 3,
                args: vec![0xCA, 0xFE],
                out_lits: vec![2],
            }),
            S::ResCons {
                res_mask_3b: 0b111,
                in_terms: vec![2],
                out_terms: vec![3],
                budget_term: 1,
                proof_clause_id: 2,
            },
        ],
    };
    let mut cert = Gfc3RawCert {
        header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, [0xAB; 32]),
        payload,
    };
    let encoded = cert.encode().expect("encode gfc3 cert");
    cert.header.payload_len = (encoded.len() - GFC3_RAW_HEADER_BYTES) as u32;
    assert_eq!(Gfc3RawCert::decode(&encoded), Ok(cert));
    assert_patches_err!(Gfc3RawCert::decode, &encoded; (0, b"X") => E::BadMagic);
    let mut trailing = encoded;
    trailing.push(0);
    assert_err!(
        Gfc3RawCert::decode(&trailing),
        E::TrailingBytes { extra: 1 }
    );
    assert_err!(
        Gfc3Payload {
            terms: vec![T::Not(0)],
            clauses: vec![],
            steps: vec![]
        }
        .encode(),
        E::InvariantViolation(_)
    );
}

#[test]
fn vwt_v1_and_pwt_v1_roundtrip_and_rejections() {
    let vwt = VwtV1 {
        abi_version: VWT_V1_ABI_VERSION,
        cap_flags: VWT_CAP_IS_SEND | VWT_CAP_IS_ZST_IMMORTAL,
        align: 1,
        size: 1,
        stride: 1,
        type_id: 0x1234,
        clone_fn: 0x100,
        drop_fn: 0x200,
        move_fn: 0x300,
        zero_pad_fn: 0x400,
    };
    assert!(vwt.validate_cross_abi().is_ok());
    let vb = rt_f!(vwt, VwtV1);
    let mut linear = vwt;
    linear.cap_flags |= VWT_CAP_HAS_LINEAR;
    assert!(linear.validate_cross_abi().is_err());
    assert_patches_err!(VwtV1::decode, &vb; (2, &0x0100u16.to_le_bytes()) => E::InvalidFlags { .. });
    let pwt = PwtV1 {
        abi_version: PWT_V1_ABI_VERSION,
        flags: 0,
        method_count: 4,
        super_pwt_count: 1,
        reserved_zero: 0,
        trait_id: 0x5678,
        vwt_ptr: 0x1000,
        methods_ptr: 0x2000,
        super_pwts_ptr: 0x3000,
    };
    let pb = rt_f!(pwt, PwtV1);
    assert_patches_err!(PwtV1::decode, &pb; (12, &[1]) => E::NonZeroReserved { .. });
}
