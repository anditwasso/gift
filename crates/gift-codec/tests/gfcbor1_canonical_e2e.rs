// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use gift_codec::{
    CodecError, CodecLimits, GFCBOR1_MAGIC, TAG_BOOL, TAG_INT, TAG_MAP, WireSchema, WireVal,
    decode_gfcbor1, encode_gfcbor1, validate_evolution,
};

fn sample_values() -> Vec<WireVal> {
    let mut inner_map = BTreeMap::new();
    inner_map.insert(1, WireVal::Bool(true));
    inner_map.insert(2, WireVal::Int(i128::MIN));
    inner_map.insert(7, WireVal::Bytes(vec![0xde, 0xad, 0xbe, 0xef]));

    let mut outer_map = BTreeMap::new();
    outer_map.insert(10, WireVal::Seq(vec![WireVal::Int(0), WireVal::Int(i128::MAX)]));
    outer_map.insert(20, WireVal::Map(inner_map));
    outer_map.insert(3, WireVal::Bytes(Vec::new()));

    vec![
        WireVal::Bool(false),
        WireVal::Bool(true),
        WireVal::Int(0),
        WireVal::Int(-1),
        WireVal::Int(42),
        WireVal::Int(i128::MIN),
        WireVal::Int(i128::MAX),
        WireVal::Bytes(Vec::new()),
        WireVal::Bytes(b"gift-gfcbor1".to_vec()),
        WireVal::Seq(Vec::new()),
        WireVal::Seq(vec![
            WireVal::Bool(true),
            WireVal::Int(-999_999_999_999),
            WireVal::Bytes(vec![0, 1, 2, 255]),
        ]),
        WireVal::Map(BTreeMap::new()),
        WireVal::Map(outer_map),
    ]
}

#[test]
fn gate28_round_trip_and_canonical_injectivity() {
    let limits = CodecLimits::default();
    let values = sample_values();

    let mut encoded_samples = Vec::with_capacity(values.len());
    for v in &values {
        let bytes = encode_gfcbor1(v, &limits).expect("canonical encode must succeed");
        let decoded = decode_gfcbor1(&bytes, &limits).expect("canonical decode must succeed");
        assert_eq!(&decoded, v, "round-trip decode(encode(v)) must equal v");

        // Re-encoding decoded value must yield bit-identical bytes.
        let reencoded = encode_gfcbor1(&decoded, &limits).expect("re-encode must succeed");
        assert_eq!(bytes, reencoded, "encoding must be deterministic");

        encoded_samples.push((v, bytes));
    }

    // Canonical injectivity: encode(v1) == encode(v2) => v1 == v2.
    for (i, (v1, b1)) in encoded_samples.iter().enumerate() {
        for (j, (v2, b2)) in encoded_samples.iter().enumerate() {
            if b1 == b2 {
                assert_eq!(v1, v2, "equal encodings at ({i}, {j}) must imply equal values");
            }
            if v1 != v2 {
                assert_ne!(b1, b2, "distinct values at ({i}, {j}) must produce distinct encodings");
            }
        }
    }
}

#[test]
fn gate28_rejects_trailing_garbage_and_non_canonical_map_keys() {
    let limits = CodecLimits::default();

    // Trailing garbage rejection.
    let mut bytes = encode_gfcbor1(&WireVal::Bool(true), &limits).expect("encode bool");
    bytes.push(0x00);
    assert_eq!(
        decode_gfcbor1(&bytes, &limits),
        Err(CodecError::TrailingBytes { remaining: 1 })
    );

    // Non-monotonic map keys (tag 5 followed by tag 2).
    let mut non_monotonic = Vec::new();
    non_monotonic.extend_from_slice(GFCBOR1_MAGIC);
    non_monotonic.push(TAG_MAP);
    non_monotonic.extend_from_slice(&2u32.to_be_bytes());
    non_monotonic.extend_from_slice(&5u32.to_be_bytes());
    non_monotonic.push(TAG_BOOL);
    non_monotonic.push(0x01);
    non_monotonic.extend_from_slice(&2u32.to_be_bytes());
    non_monotonic.push(TAG_BOOL);
    non_monotonic.push(0x00);
    assert_eq!(
        decode_gfcbor1(&non_monotonic, &limits),
        Err(CodecError::NonCanonicalMapKeyOrder { prev: 5, next: 2 })
    );

    // Duplicate map keys (tag 7 followed by tag 7).
    let mut duplicate_key = Vec::new();
    duplicate_key.extend_from_slice(GFCBOR1_MAGIC);
    duplicate_key.push(TAG_MAP);
    duplicate_key.extend_from_slice(&2u32.to_be_bytes());
    duplicate_key.extend_from_slice(&7u32.to_be_bytes());
    duplicate_key.push(TAG_INT);
    duplicate_key.extend_from_slice(&1i128.to_be_bytes());
    duplicate_key.extend_from_slice(&7u32.to_be_bytes());
    duplicate_key.push(TAG_INT);
    duplicate_key.extend_from_slice(&2i128.to_be_bytes());
    assert_eq!(
        decode_gfcbor1(&duplicate_key, &limits),
        Err(CodecError::DuplicateMapKey { tag: 7 })
    );
}

#[test]
fn gate28_dos_rejection_max_depth_and_max_bytes() {
    let limits = CodecLimits {
        max_depth: 4,
        max_bytes: 64,
    };

    // Build a sequence nested 5 levels deep (leaf sits at depth 5 > max_depth 4).
    let mut deep = WireVal::Bool(true);
    for _ in 0..5 {
        deep = WireVal::Seq(vec![deep]);
    }
    assert_eq!(
        encode_gfcbor1(&deep, &limits),
        Err(CodecError::MaxDepthExceeded {
            depth: 5,
            max_depth: 4,
        })
    );

    // Encode with permissive depth, then verify decoder rejects it under tight limits.
    let permissive = CodecLimits {
        max_depth: 16,
        max_bytes: 1024,
    };
    let deep_bytes = encode_gfcbor1(&deep, &permissive).expect("permissive encode succeeds");
    assert_eq!(
        decode_gfcbor1(&deep_bytes, &limits),
        Err(CodecError::MaxDepthExceeded {
            depth: 5,
            max_depth: 4,
        })
    );

    // Byte length DoS rejection on both encode and decode.
    let oversized = WireVal::Bytes(vec![0xAB; 64]);
    let enc_err = encode_gfcbor1(&oversized, &limits).expect_err("oversized encode must fail");
    assert!(
        matches!(enc_err, CodecError::MaxBytesExceeded { max_bytes: 64, .. }),
        "expected MaxBytesExceeded, got {enc_err:?}"
    );

    let oversized_bytes = encode_gfcbor1(&oversized, &permissive).expect("permissive encode");
    assert_eq!(
        decode_gfcbor1(&oversized_bytes, &limits),
        Err(CodecError::MaxBytesExceeded {
            actual: oversized_bytes.len(),
            max_bytes: 64,
        })
    );
}

#[test]
fn gate28_permanent_tombstone_non_reuse() {
    let v1 = WireSchema::new(BTreeSet::from([1, 2, 3]), BTreeSet::new());
    let v2 = WireSchema::new(BTreeSet::from([1, 3, 4]), BTreeSet::from([2]));

    // Valid evolution: retire tag 2 into tombstones and add fresh tag 4.
    assert_eq!(validate_evolution(&v1, &v2), Ok(()));

    // Reject reusing tombstoned tag 2 in v3 (even if kept in tombstones or removed from tombstones).
    let v3_reuse_active_only = WireSchema::new(BTreeSet::from([1, 2, 3, 4]), BTreeSet::new());
    assert_eq!(
        validate_evolution(&v2, &v3_reuse_active_only),
        Err(CodecError::TombstoneReused { tag: 2 })
    );

    let v3_reuse_overlap = WireSchema::new(BTreeSet::from([1, 2, 3, 4]), BTreeSet::from([2]));
    assert_eq!(
        validate_evolution(&v2, &v3_reuse_overlap),
        Err(CodecError::TombstoneReused { tag: 2 })
    );

    // Reject dropping a tombstone without reusing it (non-monotonic tombstones).
    let v3_dropped_tombstone = WireSchema::new(BTreeSet::from([1, 3, 4]), BTreeSet::new());
    assert_eq!(
        validate_evolution(&v2, &v3_dropped_tombstone),
        Err(CodecError::TombstoneDropped { tag: 2 })
    );

    // Reject retiring an active tag without adding it to tombstones.
    let v2_unrecorded_retire = WireSchema::new(BTreeSet::from([1, 3]), BTreeSet::new());
    assert_eq!(
        validate_evolution(&v1, &v2_unrecorded_retire),
        Err(CodecError::RetiredTagNotTombstoned { tag: 2 })
    );

    // Reject an internally overlapping new schema (`active_tags ∩ tombstones != ∅`).
    let v2_self_overlap = WireSchema::new(BTreeSet::from([1, 3, 4]), BTreeSet::from([2, 4]));
    assert_eq!(
        validate_evolution(&v2, &v2_self_overlap),
        Err(CodecError::InvalidSchemaOverlap { tag: 4 })
    );
}


#[test]
fn property_500_canonical_roundtrip_and_corrupt_bytes_zero_panic() {
    let limits = CodecLimits::default();
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let next_u64 = |s: &mut u64| -> u64 {
        let mut x = *s;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *s = x;
        x
    };
    for case in 0..500u64 {
        let k1 = (next_u64(&mut state) % 1000) as i64;
        let k2 = k1.wrapping_add(1 + (next_u64(&mut state) % 100) as i64);
        let v1 = (next_u64(&mut state) as i64) / 4;
        let mut m_ab = std::collections::BTreeMap::new();
        m_ab.insert(k1, WireVal::Int(v1));
        m_ab.insert(k2, WireVal::Bool((case & 1) == 0));
        let mut m_ba = std::collections::BTreeMap::new();
        m_ba.insert(k2, WireVal::Bool((case & 1) == 0));
        m_ba.insert(k1, WireVal::Int(v1));

        let b_ab = encode_gfcbor1(&WireVal::Map(m_ab.clone()), &limits).expect("encode ab");
        let b_ba = encode_gfcbor1(&WireVal::Map(m_ba), &limits).expect("encode ba");
        assert_eq!(b_ab, b_ba, "canonical bytes must be order-independent on case {case}");
        let decoded = decode_gfcbor1(&b_ab, &limits).expect("decode canonical");
        assert_eq!(decoded, WireVal::Map(m_ab));

        // Corrupt arbitrary byte slice and ensure decode never panics.
        let mut corrupt = b_ab;
        let idx = (next_u64(&mut state) as usize) % corrupt.len();
        corrupt[idx] ^= 0xFF;
        let _ = decode_gfcbor1(&corrupt, &limits);
    }
}
