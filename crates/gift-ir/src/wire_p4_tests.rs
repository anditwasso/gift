// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `wire` (part 4: GFTSPAN1 and causal quadruple provenance).

use super::p1_tests::{patch, rt_vec};
use super::*;
use WireError as E;

macro_rules! rt_v {
    ($v:expr, $t:ty) => {
        rt_vec(&$v, <$t>::encode, <$t>::decode)
    };
}

#[test]
fn gftspan1_roundtrip_and_rejections() {
    let bytes = rt_v!(
        Gftspan1Table {
            spans: vec![
                DebugSpan::new(0, 10).unwrap(),
                DebugSpan::new(10, 42).unwrap()
            ]
        },
        Gftspan1Table
    );
    let bad = patch(
        &patch(&bytes, 16, &50u32.to_le_bytes()),
        20,
        &10u32.to_le_bytes(),
    );
    assert_eq!(
        Gftspan1Table::decode(&bad),
        Err(E::InvalidSpan { start: 50, end: 10 })
    );
}

#[test]
fn causal_quadruple_jsonl_content_addressing_and_gftspan1_provenance() {
    let table = Gftspan1Table {
        spans: vec![
            DebugSpan::new(0, 12).unwrap(),
            DebugSpan::new(13, 28).unwrap(),
            DebugSpan::new(29, 44).unwrap(),
        ],
    };
    let rec = CausalQuadrupleRecord::new(
        "0.2.0",
        CausalUnitKind::Function,
        ModuleDescriptor {
            name: String::from("demo"),
            uri: String::from("file:///demo.gift"),
            gfi2_gua_sha256: "0".repeat(64),
            gfi2_priv_sha256: "1".repeat(64),
            zone: CausalZone::ZoneA,
        },
        L0Intent {
            symbol: String::from("main"),
            fn_def_id: 1,
            span_gftspan1: Gftspan1Ref {
                file_id: 0,
                span_id: 0,
                byte_start: 0,
                byte_end: 12,
                utf16_start: Utf16Position {
                    line: 0,
                    character: 0,
                },
                utf16_end: Utf16Position {
                    line: 0,
                    character: 12,
                },
            },
            ast_kind: String::from("FnDecl"),
            source_excerpt: String::from("fn main() {}"),
            declared_contracts: Vec::new(),
            declared_effects: Vec::new(),
            decide_hint: None,
        },
        L1MidIrConstraints {
            perceus_decisions: vec![PerceusDecisionRecord {
                node_id: 1,
                span_id: 1,
                opcode: String::from("DropReuse"),
                uniqueness: String::from("Unique"),
                strategy: String::from("InPlaceReuse"),
                forbid_cow_clone: true,
                aliasing_span_id: None,
            }],
            type_refinements: vec![TypeRefinement {
                node_id: 2,
                span_id: 2,
                surface_type: String::from("Int"),
                verified_range: VerifiedRangeRef {
                    min: 0,
                    max: 200,
                    proof_cert_id: Some(7),
                },
                synthesized_repr: String::from("U8"),
                bitwidth_saved_bits: 56,
            }],
            ..L1MidIrConstraints::default()
        },
        L2ProofCounterexample {
            verdict: String::from("Proven"),
            proof_tier: String::from("L2_ExportedVC"),
            decide_resolution: DecideResolutionRef {
                hole_id: None,
                status: String::from("None"),
                unique_witness_expr: None,
                ambiguous_witnesses: Vec::new(),
            },
            marco_mus: MarcoMusReportRef {
                status: String::from("NotInvoked"),
                ..MarcoMusReportRef::default()
            },
            ..L2ProofCounterexample::default()
        },
        L3PhysicalCostProfile {
            target: String::from("x86_64-linux-elf64"),
            layout_outlining: LayoutOutliningStats {
                outlined_spans: vec![OutlinedSpanRef {
                    block_id: 3,
                    category: String::from("ColdTrap"),
                    section: String::from(".text.unlikely"),
                    span_id: 2,
                }],
                ..LayoutOutliningStats::default()
            },
            ..L3PhysicalCostProfile::default()
        },
    );

    assert!(rec.quadruple_id.starts_with("sha256:"));
    assert_eq!(rec.quadruple_id.len(), 71);
    let line = rec.to_jsonl_line();
    assert!(line.contains(r#""schema_version":"gift.causal_quadruple.v1""#));
    assert!(line.contains(r#""l1_mid_ir_constraints":"#));
    assert!(line.contains(r#""l2_proof_counterexample":"#));
    assert!(line.contains(r#""l3_physical_cost_profile":"#));

    let prov = table.provenance_from_quadruple(&rec);
    assert_eq!(prov.len(), 3);
    assert_eq!(prov[0].kind, Gftspan1ProvenanceKind::PerceusReuse);
    assert_eq!(prov[1].kind, Gftspan1ProvenanceKind::BitwidthNarrowing);
    assert_eq!(prov[2].kind, Gftspan1ProvenanceKind::ColdOutlining);
}
