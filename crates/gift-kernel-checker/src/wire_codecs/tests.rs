//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

// ============================================================================
// 10. Binary test vectors (round-trip + adversarial mutation rejection + 22-domain registry checks).
// ============================================================================

use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn test_22_domain_registry_uniqueness_and_isolation() {
    assert_eq!(DOMAIN_REGISTRY.len(), 22);
    let mut seen_tags: BTreeSet<&'static [u8]> = BTreeSet::new();
    let mut tcb_count = 0usize;
    let mut non_tcb_count = 0usize;

    for (idx, spec) in DOMAIN_REGISTRY.iter().enumerate() {
        assert_eq!(spec.id as usize, idx + 1);
        assert!(
            spec.tag.ends_with(b"\0"),
            "domain tag must be NUL-terminated"
        );
        assert!(seen_tags.insert(spec.tag), "duplicate domain tag detected");
        match spec.algorithm {
            HashAlgorithm::Sha256Tcb => tcb_count += 1,
            HashAlgorithm::Blake3NonTcb => non_tcb_count += 1,
        }
    }
    assert_eq!(tcb_count, 12);
    assert_eq!(non_tcb_count, 10);
    let span_domain = DOMAIN_REGISTRY.iter().find(|spec| spec.id == 18).unwrap();
    assert_eq!(span_domain.tag, DOMAIN_TAG_GFTSPAN2);
    assert_eq!(span_domain.algorithm, HashAlgorithm::Sha256Tcb);

    // Identical input under different domains must produce distinct digests (cross-domain collision resistance).
    let h1 = domain_sha256(DOMAIN_TAG_01, &[(1, b"payload")]).unwrap();
    let h2 = domain_sha256(DOMAIN_TAG_02, &[(1, b"payload")]).unwrap();
    assert_ne!(h1, h2);
}

#[test]
fn test_standard_sha256_and_blake3_vectors() {
    // FIPS 180-4 SHA-256("abc")
    let sha_abc = sha256_bytes(b"abc");
    let expected_sha = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
        0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
        0x15, 0xad,
    ];
    assert_eq!(sha_abc, expected_sha);

    // Official BLAKE3("")
    let b3_empty = blake3_bytes(b"");
    let expected_b3 = [
        0xaf, 0x13, 0x49, 0xb9, 0xf5, 0xf9, 0xa1, 0xa6, 0xa0, 0x40, 0x4d, 0xea, 0x36, 0xdc, 0xc9,
        0x49, 0x9b, 0xcb, 0x25, 0xc9, 0xad, 0xc1, 0x12, 0xb7, 0xcc, 0x9a, 0x93, 0xca, 0xe4, 0x1f,
        0x32, 0x62,
    ];
    assert_eq!(b3_empty, expected_b3);
}

#[test]
fn test_gfc1_v2_roundtrip_and_strict_rejection() {
    let cert = Gfc1Certificate {
        flags: GFC1_FLAG_HAS_WITNESS,
        ast_fn_sha256: [0x11; 32],
        vc_sha256: [0x22; 32],
        fn_symbol: "ledger::transfer".to_owned(),
        terms: vec![
            Gfc1Term {
                kind: 0,
                lhs: 0,
                rhs: 0,
            },
            Gfc1Term {
                kind: 0,
                lhs: 1,
                rhs: 0,
            },
            Gfc1Term {
                kind: 1,
                lhs: 0,
                rhs: 1,
            },
        ],
        clauses: vec![vec![-3, 1, 2], vec![-1, 4]],
        steps: vec![
            Gfc1Step {
                opcode: Gfc1Opcode::Farkas,
                clause_id: 0,
                hints: vec![1, 1],
            },
            Gfc1Step {
                opcode: Gfc1Opcode::MapDelta,
                clause_id: 1,
                hints: vec![0],
            },
            Gfc1Step {
                opcode: Gfc1Opcode::SlabUndoInv,
                clause_id: 1,
                hints: vec![],
            },
        ],
        witness_pred_sha256: Some([0x33; 32]),
    };

    let bytes = cert.encode(true).expect("strict encode must succeed");
    assert_eq!(bytes.get(..4), Some(GFC1_MAGIC.as_slice()));
    let decoded = Gfc1Certificate::decode(&bytes, true).expect("strict decode must succeed");
    assert_eq!(cert, decoded);

    // Flipping a single bit must trigger `DigestMismatch`.
    let mut tampered = bytes.clone();
    if let Some(b) = tampered.get_mut(82) {
        *b ^= 0x01;
    }
    assert_eq!(
        Gfc1Certificate::decode(&tampered, true),
        Err(WireError::DigestMismatch)
    );

    // `0xFF` DevHole must be rejected in strict mode and permitted in non-strict mode.
    let mut hole_cert = cert;
    hole_cert.steps.push(Gfc1Step {
        opcode: Gfc1Opcode::DevHole,
        clause_id: 0,
        hints: vec![],
    });
    assert_eq!(
        hole_cert.encode(true),
        Err(WireError::DevHoleForbiddenInStrictMode)
    );
    let dev_bytes = hole_cert.encode(false).expect("dev mode allows 0xFF");
    assert_eq!(
        Gfc1Certificate::decode(&dev_bytes, true),
        Err(WireError::DevHoleForbiddenInStrictMode)
    );
}

#[test]
fn test_gfi1_gsp2_roundtrip() {
    // GFI1 v2
    let mut sections = BTreeMap::new();
    sections.insert(GFI1_SEC_PKG_META, b"pkg=gift-ledger@1.0.0".to_vec());
    sections.insert(GFI1_SEC_SCHEMA_WIRE_MANIFEST, b"schema_v2".to_vec());
    let iface = Gfi1Interface {
        flags: 0x0002,
        type_effect_hash: [0xA1; 32],
        zone_seam_hash: [0xA2; 32],
        memir_contract_hash: [0xA3; 32],
        spec_summary_hash: [0xA4; 32],
        core_m0_surface_hash: [0xA5; 32],
        schema_wire_hash: [0xA6; 32],
        sections,
    };
    let iface_bytes = iface.encode().unwrap();
    assert_eq!(Gfi1Interface::decode(&iface_bytes).unwrap(), iface);

    // GSP2 + GFCBOR1
    let snap = Gsp2Snapshot {
        flags: 0,
        epoch_id: 42,
        schema_hash: [0xC1; 32],
        state_variant: 3,
        payload: CborValue::Map(vec![
            (CborValue::Text("zz".to_owned()), CborValue::Unsigned(99)),
            (CborValue::Text("a".to_owned()), CborValue::Bool(true)),
        ]),
    };
    let snap_bytes = snap.encode().unwrap();
    let dec = Gsp2Snapshot::decode(&snap_bytes).unwrap();
    // RFC 8949 Section 4.2 ordering: `"a"` (len 1) must precede `"zz"` (len 2).
    if let CborValue::Map(ref pairs) = dec.payload {
        assert_eq!(
            pairs.first().map(|(k, _)| k),
            Some(&CborValue::Text("a".to_owned()))
        );
        assert_eq!(
            pairs.get(1).map(|(k, _)| k),
            Some(&CborValue::Text("zz".to_owned()))
        );
    } else {
        panic!("expected CBOR map");
    }
}

fn span_table() -> GftSpanTable {
    GftSpanTable {
        flags: GFTSPAN2_FLAG_HAS_DEFSYM,
        build_hash: [0xB1; 32],
        files: vec![SpanFileEntry {
            file_id: 1,
            kind: 0,
            path: "src/ledger.gift".to_owned(),
        }],
        entries: vec![SpanWireEntry {
            ir_node_id: 100,
            file_id: 1,
            byte_start: 12,
            byte_end: 48,
            sugar_origin: 7,
            pass_origin: 2,
            zone: 1,
            kind: 1,
            reserved: 0,
            def_sym_id: 0,
        }],
        def_syms: vec!["ledger::transfer".to_owned()],
    }
}

#[test]
fn gftspan2_matches_independent_wire_bytes_and_domain_vector() {
    // Header, file table, span, definition symbol table and digest, packed independently with
    // Python struct and hashlib using the wire schema and Domain 18 field framing.
    let golden = b"GFTSPAN2\x02\0\x01\0\x01\0\0\0\x01\0\0\0\
        \xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\
        \xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\xb1\
        \x01\0\0\0\0\x0f\0\0\0src/ledger.gift\
        \x64\0\0\0\0\0\0\0\x01\0\0\0\x0c\0\0\0\x30\0\0\0\
        \x07\0\0\0\x02\0\0\0\x01\x01\0\0\0\0\0\0\
        \x01\0\0\0\x10\0\0\0ledger::transfer\
        \x4d\x6b\x37\x75\xdf\x71\xe5\x31\x1e\x11\xd8\xd5\xd0\xad\xad\x9d\
        \x2f\xc2\xd6\xc3\x23\x90\x9d\xd9\xd3\x25\xe8\x8e\xa3\x77\xc3\x91";
    let table = span_table();
    assert_eq!(table.encode().unwrap().as_slice(), golden.as_slice());
    assert_eq!(GftSpanTable::decode(golden), Ok(table));

    let source: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/conformance/lean_rust_golden_vectors.json"
    ))
    .unwrap();
    let vector = &source["wall2_contracts"]["gftspan2_domain18_sha256"];
    let sample = vector["sample_payload_ascii"].as_str().unwrap();
    let digest = domain_sha256(DOMAIN_TAG_GFTSPAN2, &[(1, sample.as_bytes())]).unwrap();
    let actual = digest.map(|byte| format!("{byte:02x}")).concat();
    assert_eq!(
        actual,
        vector["expected_framed_field_sha256_hex"].as_str().unwrap()
    );
}

#[test]
fn gftspan2_rejects_invalid_provenance_and_truncated_tables() {
    let table = span_table();
    let mut wire = table.encode().unwrap();
    let body_end = wire.len() - 32;
    let original = wire.clone();
    *wire.get_mut(GFTSPAN2_HEADER_LEN).unwrap() ^= 1;
    assert_eq!(GftSpanTable::decode(&wire), Err(WireError::DigestMismatch));

    // Authenticate an impossible file count to exercise structure checks separately from SHA-256.
    wire.clone_from(&original);
    wire.get_mut(12..16)
        .unwrap()
        .copy_from_slice(&u32::MAX.to_le_bytes());
    let digest = domain_sha256(DOMAIN_TAG_GFTSPAN2, &[(1, wire.get(..body_end).unwrap())]).unwrap();
    wire.get_mut(body_end..).unwrap().copy_from_slice(&digest);
    assert_eq!(GftSpanTable::decode(&wire), Err(WireError::UnexpectedEof));

    // With a valid digest, an entry still cannot reference a file absent from the table.
    wire.clone_from(&original);
    let entry_start = GFTSPAN2_HEADER_LEN + 9 + table.files.first().unwrap().path.len();
    *wire.get_mut(entry_start + 8).unwrap() = 2;
    let digest = domain_sha256(DOMAIN_TAG_GFTSPAN2, &[(1, wire.get(..body_end).unwrap())]).unwrap();
    wire.get_mut(body_end..).unwrap().copy_from_slice(&digest);
    assert_eq!(
        GftSpanTable::decode(&wire),
        Err(WireError::IndexOutOfBounds("GFTSPAN2 file_id"))
    );

    let mut invalid_range = table;
    invalid_range.entries.first_mut().unwrap().byte_end = 11;
    assert_eq!(
        invalid_range.encode(),
        Err(WireError::NonCanonicalOrder("GFTSPAN2 byte range"))
    );
}

#[test]
fn test_gfcbor1_dos_depth_and_canonical_rejection() {
    // 1. Construct a depth-18 nested array; Zone A (limit 16) must reject it.
    let mut deep_bytes = vec![0x81u8; 18];
    deep_bytes.push(0x00);
    assert!(matches!(
        decode_gfcbor1(&deep_bytes, CborLimits::ZONE_A),
        Err(WireError::MaxDepthExceeded(_))
    ));

    // 2. Non-minimal integer encoding (`0x18 0x05` for 5 instead of canonical `0x05`) must be rejected.
    assert_eq!(
        decode_gfcbor1(&[0x18, 0x05], CborLimits::ZONE_C),
        Err(WireError::NonCanonicalVarint)
    );

    // 3. Out-of-order map keys (`"bb"` before `"a"`) must be rejected.
    let bad_map = [0xA2, 0x62, b'b', b'b', 0x01, 0x61, b'a', 0x02];
    assert_eq!(
        decode_gfcbor1(&bad_map, CborLimits::ZONE_C),
        Err(WireError::NonCanonicalOrder("GFCBOR1 map keys"))
    );

    // 4. Duplicate map keys must be rejected.
    let dup_map = [0xA2, 0x61, b'a', 0x01, 0x61, b'a', 0x02];
    assert_eq!(
        decode_gfcbor1(&dup_map, CborLimits::ZONE_C),
        Err(WireError::DuplicateKey)
    );
}

#[test]
fn test_ct_eq_bytes_and_gfc1_section_and_step_bounds() {
    assert!(ct_eq_bytes(b"digest-32-bytes", b"digest-32-bytes"));
    assert!(!ct_eq_bytes(b"digest-32-bytes", b"digest-32-byteX"));
    assert!(!ct_eq_bytes(b"short", b"longer"));

    // Out-of-bounds step.clause_id must be rejected on decode.
    let bad_clause_cert = Gfc1Certificate {
        flags: 0,
        ast_fn_sha256: [0x11; 32],
        vc_sha256: [0x22; 32],
        fn_symbol: "m::f".to_owned(),
        terms: vec![],
        clauses: vec![vec![1]],
        steps: vec![Gfc1Step {
            opcode: Gfc1Opcode::Input,
            clause_id: 1,
            hints: vec![],
        }],
        witness_pred_sha256: None,
    };
    let encoded_bad_clause = bad_clause_cert.encode(true).expect("encode succeeds");
    assert_eq!(
        Gfc1Certificate::decode(&encoded_bad_clause, true),
        Err(WireError::IndexOutOfBounds("GFC1 step.clause_id"))
    );

    // Out-of-bounds step.hints must be rejected on decode.
    let bad_hint_cert = Gfc1Certificate {
        flags: 0,
        ast_fn_sha256: [0x11; 32],
        vc_sha256: [0x22; 32],
        fn_symbol: "m::f".to_owned(),
        terms: vec![],
        clauses: vec![vec![1]],
        steps: vec![Gfc1Step {
            opcode: Gfc1Opcode::Rup,
            clause_id: 0,
            hints: vec![2],
        }],
        witness_pred_sha256: None,
    };
    let encoded_bad_hint = bad_hint_cert.encode(true).expect("encode succeeds");
    assert_eq!(
        Gfc1Certificate::decode(&encoded_bad_hint, true),
        Err(WireError::IndexOutOfBounds("GFC1 step.hints"))
    );

    // Missing mandatory STEPS section must be rejected on decode.
    let mut sec_meta = Vec::new();
    sec_meta.extend_from_slice(&1u32.to_le_bytes());
    sec_meta.push(b'f');
    let sections: [(u16, u32, &[u8]); 3] = [
        (GFC1_SEC_META, 1, &sec_meta),
        (GFC1_SEC_TERMS, 0, &[]),
        (GFC1_SEC_CLAUSES, 0, &[]),
    ];
    let dir_bytes = sections.len() * 16;
    let body_bytes: usize = sections.iter().map(|(_, _, d)| d.len()).sum();
    let total_len = GFC1_HEADER_LEN + dir_bytes + body_bytes + 32;
    let mut raw = Vec::with_capacity(total_len);
    raw.extend_from_slice(GFC1_MAGIC);
    raw.extend_from_slice(&GFC1_VERSION_V2.to_le_bytes());
    raw.extend_from_slice(&0u16.to_le_bytes());
    raw.extend_from_slice(&(total_len as u32).to_le_bytes());
    raw.extend_from_slice(&(sections.len() as u32).to_le_bytes());
    raw.extend_from_slice(&[0x11; 32]);
    raw.extend_from_slice(&[0x22; 32]);
    let mut off = (GFC1_HEADER_LEN + dir_bytes) as u32;
    for (tag, cnt, data) in &sections {
        raw.extend_from_slice(&tag.to_le_bytes());
        raw.extend_from_slice(&0u16.to_le_bytes());
        raw.extend_from_slice(&off.to_le_bytes());
        raw.extend_from_slice(&(data.len() as u32).to_le_bytes());
        raw.extend_from_slice(&cnt.to_le_bytes());
        off = off.saturating_add(data.len() as u32);
    }
    for (_, _, data) in &sections {
        raw.extend_from_slice(data);
    }
    let digest = domain_sha256(DOMAIN_TAG_09, &[(1, &raw)]).expect("hash");
    raw.extend_from_slice(&digest);
    assert_eq!(
        Gfc1Certificate::decode(&raw, true),
        Err(WireError::MissingMandatorySection("STEPS"))
    );
}
