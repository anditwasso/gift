// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `wire` (part 3: GFCBOR1, GFTREC01, GSP2, and S1-S4 seams).

use super::p1_tests::{patch, rt_fixed, rt_vec};
use super::*;
use WireError as E;

macro_rules! rt_f {
    ($v:expr, $t:ty) => {
        rt_fixed(&$v, <$t>::to_le_bytes, <$t>::decode)
    };
}
macro_rules! rt_v {
    ($v:expr, $t:ty) => {
        rt_vec(&$v, <$t>::encode, <$t>::decode)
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
fn gfcbor1_canonical_zst_sorted_keys_and_dos_guards() {
    use CborValue as C;
    assert_eq!(
        rt_vec(&C::Zst, encode_gfcbor1, decode_gfcbor1),
        vec![GFCBOR1_ZST_BYTE]
    );
    let arr = C::Array(vec![
        C::Zst,
        C::from_negative_i64(-10).unwrap(),
        C::Bytes(vec![1, 2, 3]),
    ]);
    let map = C::Map(vec![
        (C::Unsigned(100), C::Text("hundred".into())),
        (C::Unsigned(1), C::Bool(true)),
        (C::Unsigned(2), arr.clone()),
    ]);
    assert_eq!(
        decode_gfcbor1(&encode_gfcbor1(&map).expect("encode map")).expect("decode map"),
        C::Map(vec![
            (C::Unsigned(1), C::Bool(true)),
            (C::Unsigned(2), arr),
            (C::Unsigned(100), C::Text("hundred".into()))
        ]),
    );
    for bad in [
        &[0xA2, 0x02, 0xF5, 0x01, 0xF5][..],
        &[0xA2, 0x01, 0xF5, 0x01, 0xF4],
        &[0x18, 0x00],
        &[0x9F, 0xFF],
    ] {
        assert_err!(decode_gfcbor1(bad), E::InvalidCbor(_));
    }
    assert_err!(decode_gfcbor1(&[0xF6, 0x00]), E::TrailingBytes { extra: 1 });
    let mut deep = vec![0x81; GFCBOR1_MAX_DEPTH + 1];
    deep.push(0xF6);
    assert_err!(
        decode_gfcbor1(&deep),
        E::DosLimitExceeded {
            limit: "GFCBOR1.depth",
            ..
        }
    );
    let big = encode_gfcbor1(&C::Bytes(vec![0; 512])).unwrap();
    assert_err!(
        decode_gfcbor1_with_limits(&big, GFCBOR1_MAX_DEPTH, 256),
        E::DosLimitExceeded {
            limit: "GFCBOR1.alloc_bytes",
            ..
        }
    );
}

#[test]
fn gftrec01_roundtrip_and_rejections() {
    let mk = |seq_no, kind: Gftrec01FrameKind, fill, payload: Vec<u8>| Gftrec01Frame {
        header: Gftrec01FrameHeader {
            seq_no,
            frame_kind: kind.to_u16(),
            flags: 0,
            payload_len: payload.len() as u32,
            causal_frame_m64: [fill; 32],
        },
        payload,
    };
    let stream = Gftrec01Stream {
        file_header: Gftrec01FileHeader::new(0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210),
        frames: vec![
            mk(
                0,
                Gftrec01FrameKind::SessionStart,
                0x11,
                vec![GFCBOR1_ZST_BYTE],
            ),
            mk(
                1,
                Gftrec01FrameKind::ExtensionDiag(0x8001),
                0x22,
                vec![0x01, 0x02],
            ),
        ],
        tail_chain_blake3: [0x99; 32],
    };
    let bytes = rt_v!(stream, Gftrec01Stream);
    assert_patches_err!(Gftrec01Stream::decode, &bytes;
        (0, b"X") => E::BadMagic, (GFTREC01_FILE_HEADER_BYTES, &5u64.to_le_bytes()) => E::InvariantViolation(_),
        (GFTREC01_FILE_HEADER_BYTES + 8, &0x000Du16.to_le_bytes()) => E::InvalidEnum { .. });
}

#[test]
fn gsp2_roundtrip_and_rejections() {
    let bytes = rt_v!(
        Gsp2Snapshot {
            header: Gsp2Header::new(10, 42, [0x44; 32], 3, 1),
            payload: vec![GFCBOR1_ZST_BYTE],
            mac_blake3: [0x77; 32]
        },
        Gsp2Snapshot
    );
    assert_patches_err!(Gsp2Snapshot::decode, &bytes; (4, &1u16.to_le_bytes()) => E::UnsupportedVersion { expected: 2, actual: 1 });
    assert_err!(
        Gsp2Snapshot::decode(&bytes[..bytes.len() - 1]),
        E::Truncated { .. }
    );
}

#[test]
fn seams_s1_s2_s3_s4_roundtrip_and_rejections() {
    let port = Gfport1 {
        magic: GFPORT1_MAGIC,
        version: GFPORT1_VERSION,
        op_flags: GFPORT1_OP_FLAG_IDEMPOTENT_RETRY | GFPORT1_OP_FLAG_DETERMINISTIC_REPLAY,
        port_id: 7,
        op_id: 3,
        req_ptr: 0x1000,
        req_len: 16,
        resp_cap: 64,
        resp_ptr: 0x2000,
        resp_len: 8,
        budget_count: 2,
        budget_ptr: 0x3000,
        causal_seq: 99,
        outcome: Outcome4::ok(42),
        reserved_zero: 0,
    };
    let pbytes = rt_f!(port, Gfport1);
    assert_patches_err!(Gfport1::decode, &pbytes; (6, &0x0008u16.to_le_bytes()) => E::InvalidFlags { .. });
    let flags = BUDGET_FLAG_HARD_LIMIT | BUDGET_FLAG_MONOTONIC_STRICT;
    let (b0, b1, b_over) = (
        BudgetEntryV1::new(BudgetResourceKind::CpuFuel, flags, 1000, 100),
        BudgetEntryV1::new(BudgetResourceKind::CpuFuel, flags, 1000, 250),
        BudgetEntryV1::new(BudgetResourceKind::CpuFuel, flags, 1000, 1001),
    );
    assert!(b0.validate_post_call(&b1).is_ok());
    let _ = rt_f!(b0, BudgetEntryV1);
    assert!(b1.validate_post_call(&b0).is_err() && b0.validate_post_call(&b_over).is_err());
    let _ = rt_v!(
        ExtCallFrame {
            ext_slot_id: 15,
            args: vec![1, 2, 3],
            out_lits: vec![4, 5]
        },
        ExtCallFrame
    );
    assert_err!(
        ExtCallFrame {
            ext_slot_id: 16,
            args: vec![],
            out_lits: vec![]
        }
        .encode(),
        E::InvalidEnum { .. }
    );
    assert!(
        validate_ext_mask(EXT_MASK_INTERVAL_PADE | EXT_MASK_AARA_LOG).is_ok()
            && validate_ext_mask(0x0010).is_err()
    );
    let (sref, d) = (
        UpqSliceRef {
            ptr: 0xDEAD_0000,
            len: 64,
            elem_stride: 16,
        },
        UpqSliceRef::default(),
    );
    let _ = rt_f!(sref, UpqSliceRef);
    let view = UpqViewV1 {
        magic: UPQ_VIEW_V1_MAGIC,
        version: UPQ_VIEW_V1_VERSION,
        flags: 0,
        struct_size: UPQ_VIEW_V1_BYTES as u32,
        reserved_zero: 0,
        spine_epoch: 5,
        fn_def_id: 12,
        nodes: sref,
        ext_operands: d,
        block_spans: d,
        types: d,
        quant_weights: d,
        res_cons: d,
        debug_spans: d,
        proof_obls: d,
        unwind_edges: d,
        cov_hooks: d,
        reserved_ext: [0; 16],
    };
    let vbytes = rt_f!(view, UpqViewV1);
    assert_patches_err!(UpqViewV1::decode, &vbytes; (200, &[0xFF]) => E::NonZeroReserved { .. });
}
