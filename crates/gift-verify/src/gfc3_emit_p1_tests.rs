// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `gfc3_emit`.

use super::*;

fn var(sort: TermSort, sym_id: u32) -> DagTerm {
    DagTerm::Var { sort, sym_id }
}
fn ctor(type_id: u32, ctor_tag: u32) -> DagTerm {
    DagTerm::AdtCtor {
        type_id,
        ctor_tag,
        fields: vec![],
    }
}
fn wa(var_term_id: u32, value: WitnessValue) -> WitnessAssign {
    WitnessAssign { var_term_id, value }
}

#[test]
fn emit_rup_del_and_anti_taut_certificate() {
    let mut emitter = Gfc3Emitter::new(true);
    let p = emitter.intern_term(var(TermSort::Bool, 0)).expect("term p");
    let q = emitter.intern_term(var(TermSort::Bool, 1)).expect("term q");

    let c1 = emitter
        .add_input_clause(true, vec![encode_lit(p, false)])
        .expect("c1");
    let c2 = emitter
        .add_input_clause(false, vec![encode_lit(p, true), encode_lit(q, false)])
        .expect("c2");
    let c3 = emitter
        .add_input_clause(false, vec![encode_lit(q, true)])
        .expect("c3");
    assert_eq!((c1, c2, c3), (1, 2, 3));

    emitter.push_step(ProofStep::AntiTaut {
        assigns: vec![wa(p, WitnessValue::Bool(true))],
    });
    emitter.push_step(ProofStep::RupAdd {
        lits: vec![encode_lit(q, false)],
        hints: vec![c1, c2],
    });
    emitter.push_step(ProofStep::Del {
        clause_ids: vec![c2],
    });
    emitter.push_step(ProofStep::RupAdd {
        lits: vec![],
        hints: vec![4, c3],
    });

    let cert = emitter.finish(&[0x11u8; 32]).expect("valid cert");
    assert_eq!(&cert.bytes[0..8], &GFC3_MAGIC);
    assert_eq!(
        u16::from_le_bytes([cert.bytes[8], cert.bytes[9]]),
        GFC3_VERSION
    );
    assert_eq!(
        u16::from_le_bytes([cert.bytes[10], cert.bytes[11]]),
        GFC3_FLAG_REQ_ANTI_TAUT
    );
    assert_eq!(
        u32::from_le_bytes([
            cert.bytes[12],
            cert.bytes[13],
            cert.bytes[14],
            cert.bytes[15]
        ]),
        cert.payload_len
    );
    assert_eq!(&cert.bytes[16..48], &cert.target_sha256);
    assert_eq!(
        cert.bytes.len(),
        GFC3_HEADER_LEN + cert.payload_len as usize
    );
    assert_eq!(cert.quota(), 16u64 * (48u64 + u64::from(cert.payload_len)));
}

#[test]
fn lower_alethe_trace_all_eight_opcodes() {
    let trace = AletheTrace {
        require_anti_taut: true,
        terms: vec![
            var(TermSort::Int, 0),
            var(TermSort::Int, 1),
            DagTerm::I64Const(0),
            DagTerm::Le(0, 1),
            DagTerm::Le(1, 0),
            DagTerm::Eq(0, 1),
            ctor(1, 0),
            ctor(1, 1),
            DagTerm::Eq(6, 7),
        ],
        steps: vec![
            AletheStep::Assume {
                is_premise: true,
                lits: vec![encode_lit(3, false)],
            },
            AletheStep::Assume {
                is_premise: false,
                lits: vec![encode_lit(5, false)],
            },
            AletheStep::AntiTautWitness {
                assigns: vec![
                    wa(0, WitnessValue::Int(i256_from_i64(1))),
                    wa(1, WitnessValue::Int(i256_from_i64(2))),
                ],
            },
            AletheStep::Trans {
                target_eq_term: 5,
                hops: vec![2],
            },
            AletheStep::AdtDisjoint {
                lhs_term: 6,
                rhs_term: 7,
            },
            AletheStep::ResCons {
                mask_3b: 0x01,
                in_terms: vec![],
                out_terms: vec![],
                budget_term: 2,
                proof_clause_id: 1,
            },
            AletheStep::ExtCall {
                slot_id: 0,
                args: vec![0xAA],
                out_lits: vec![encode_lit(4, false)],
            },
            AletheStep::Delete {
                clause_ids: vec![4],
            },
            AletheStep::LaGeneric {
                pairs: vec![(1, i256_from_i64(1))],
                out_le_term: Some(3),
            },
            AletheStep::Resolution {
                lits: vec![],
                hints: vec![1, 6],
            },
        ],
    };
    let cert = lower_alethe_trace(&trace, &[0x42u8; 32]).expect("8-opcode trace emits");
    assert_eq!(
        (cert.term_count, cert.input_clause_count, cert.step_count),
        (9, 2, 8)
    );
}

#[test]
fn emitter_rejects_missing_anti_taut_and_bad_cycles() {
    let mut emitter = Gfc3Emitter::new(true);
    assert_eq!(
        emitter.intern_term(DagTerm::Not(0)),
        Err(EmitError::TermCycleOrOob {
            node_id: 0,
            child_id: 0
        })
    );
    let p = emitter
        .intern_term(DagTerm::BoolConst(true))
        .expect("bool const");
    let _ = emitter.add_input_clause(true, vec![encode_lit(p, false)]);
    emitter.push_step(ProofStep::RupAdd {
        lits: vec![],
        hints: vec![1],
    });
    assert_eq!(emitter.finish(&[0u8; 32]), Err(EmitError::MissingAntiTaut));
}
