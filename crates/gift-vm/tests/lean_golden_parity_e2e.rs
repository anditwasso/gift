// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
#![forbid(unsafe_code)]

const ERR_E_LIMIT_STACK_LAW: &str = "E-LIMIT-STACK-LAW";

use gift_vm::{Gfvm1Module, Instr, VmOutcome, decode_gfvm1, encode_gfvm1, vm_run};
use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct GoldenVectorSuite {
    schema_version: String,
    lean_source: String,
    vector_count: usize,
    vectors: Vec<GoldenVector>,
    #[serde(default)]
    wall2_contracts: Option<Wall2ContractsDto>,
}

#[derive(Debug, Deserialize)]
struct Wall2ContractsDto {
    gfc1_v2_opcodes: Gfc1V2OpcodesContractDto,
    target_stack_policy_class1: TargetStackPolicyContractDto,
    gftspan2_domain18_sha256: Gftspan2Domain18ContractDto,
}

#[derive(Debug, Deserialize)]
struct Gfc1V2OpcodesContractDto {
    version: u16,
    total_canonical_opcodes: usize,
    fail_closed_zero_byte: u8,
    fail_closed_undefined_samples: Vec<u8>,
    opcodes: Vec<Gfc1OpcodeEntryDto>,
}

#[derive(Debug, Deserialize)]
struct Gfc1OpcodeEntryDto {
    byte: u8,
    hex: String,
    name: String,
    strict_allowed: bool,
    min_premises: usize,
    max_premises: usize,
}

#[derive(Debug, Deserialize)]
struct TargetStackPolicyContractDto {
    divisor: usize,
    error_code: String,
    profiles: Vec<TargetStackProfileDto>,
}

#[derive(Debug, Deserialize)]
struct TargetStackProfileDto {
    name: String,
    thread_stack_bytes: usize,
    expected_ceiling_bytes: usize,
    rejected_over_ceiling_bytes: usize,
}

#[derive(Debug, Deserialize)]
struct Gftspan2Domain18ContractDto {
    domain_id: u8,
    magic: String,
    version: u16,
    algorithm: String,
    domain_tag_ascii: String,
    domain_tag_nul_terminated_len: usize,
    domain_tag_hex: String,
    sample_payload_ascii: String,
    expected_domain_sha256_hex: String,
    expected_framed_field_sha256_hex: String,
}

#[derive(Debug, Deserialize)]
struct GoldenVector {
    vector_id: String,
    lean_module: String,
    description: String,
    init_fuel: u64,
    program: Vec<GoldenInstrDto>,
    wall2_step: Option<Wall2StepPayload>,
    evidence_step: Option<EvidenceStepPayload>,
    expected_outcome: String,
    expected_value: Option<String>,
    expected_steps: u64,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op")]
enum GoldenInstrDto {
    LoadImm { dst: u16, val: String },
    Mov { dst: u16, src: u16 },
    Add { dst: u16, r1: u16, r2: u16 },
    Sub { dst: u16, r1: u16, r2: u16 },
    Mul { dst: u16, r1: u16, r2: u16 },
    Div { dst: u16, r1: u16, r2: u16 },
    Mod { dst: u16, r1: u16, r2: u16 },
    CmpLt { dst: u16, r1: u16, r2: u16 },
    CmpEq { dst: u16, r1: u16, r2: u16 },
    Jmp { target: u32 },
    BrZero { reg: u16, target: u32 },
    Ret { reg: u16 },
}

#[derive(Debug, Deserialize)]
struct Wall2StepPayload {
    rule: String,
    env_len: usize,
    parent_idx: usize,
    lhs: String,
    rhs: String,
    tag1: u64,
    tag2: u64,
    expected_valid: bool,
}

#[derive(Debug, Deserialize)]
struct EvidenceStepPayload {
    rule: String,
    caller: String,
    callee: String,
    required: String,
    expected_effective: String,
    expected_accepted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EvidenceLevelMirror {
    Draft = 0,
    Guarded = 1,
    Dst = 2,
    Proven = 3,
}

impl EvidenceLevelMirror {
    fn parse(raw: &str, vector_id: &str) -> Self {
        match raw {
            "Draft" => Self::Draft,
            "Guarded" => Self::Guarded,
            "Dst" => Self::Dst,
            "Proven" => Self::Proven,
            other => panic!("{vector_id}: unsupported EvidenceLevel '{other}'"),
        }
    }

    fn meet(self, other: Self) -> Self {
        if self <= other { self } else { other }
    }
}

fn decode_instr(dto: &GoldenInstrDto, vector_id: &str) -> Instr {
    match dto {
        GoldenInstrDto::LoadImm { dst, val } => {
            let parsed = val
                .parse::<i128>()
                .unwrap_or_else(|e| panic!("{vector_id}: invalid i128 literal '{val}': {e}"));
            Instr::LoadImm {
                dst: *dst,
                val: parsed,
            }
        }
        GoldenInstrDto::Mov { dst, src } => Instr::Mov {
            dst: *dst,
            src: *src,
        },
        GoldenInstrDto::Add { dst, r1, r2 } => Instr::Add {
            dst: *dst,
            r1: *r1,
            r2: *r2,
        },
        GoldenInstrDto::Sub { dst, r1, r2 } => Instr::Sub {
            dst: *dst,
            r1: *r1,
            r2: *r2,
        },
        GoldenInstrDto::Mul { dst, r1, r2 } => Instr::Mul {
            dst: *dst,
            r1: *r1,
            r2: *r2,
        },
        GoldenInstrDto::Div { dst, r1, r2 } => Instr::Div {
            dst: *dst,
            r1: *r1,
            r2: *r2,
        },
        GoldenInstrDto::Mod { dst, r1, r2 } => Instr::Mod {
            dst: *dst,
            r1: *r1,
            r2: *r2,
        },
        GoldenInstrDto::CmpLt { dst, r1, r2 } => Instr::CmpLt {
            dst: *dst,
            r1: *r1,
            r2: *r2,
        },
        GoldenInstrDto::CmpEq { dst, r1, r2 } => Instr::CmpEq {
            dst: *dst,
            r1: *r1,
            r2: *r2,
        },
        GoldenInstrDto::Jmp { target } => Instr::Jmp { target: *target },
        GoldenInstrDto::BrZero { reg, target } => Instr::BrZero {
            reg: *reg,
            target: *target,
        },
        GoldenInstrDto::Ret { reg } => Instr::Ret { reg: *reg },
    }
}

fn verify_wall2_step_mirror(step: &Wall2StepPayload, vector_id: &str) -> bool {
    let lhs = step
        .lhs
        .parse::<i128>()
        .unwrap_or_else(|e| panic!("{vector_id}: invalid Wall 2 lhs '{}': {e}", step.lhs));
    let rhs = step
        .rhs
        .parse::<i128>()
        .unwrap_or_else(|e| panic!("{vector_id}: invalid Wall 2 rhs '{}': {e}", step.rhs));

    match step.rule.as_str() {
        "farkasBot" => step.parent_idx < step.env_len && lhs > rhs,
        "adtDisjoint" => step.tag1 != step.tag2,
        "assume" => step.parent_idx < step.env_len,
        other => panic!("{vector_id}: unsupported Wall 2 golden rule '{other}'"),
    }
}

fn verify_evidence_step_mirror(
    step: &EvidenceStepPayload,
    vector_id: &str,
) -> (EvidenceLevelMirror, bool) {
    let caller = EvidenceLevelMirror::parse(&step.caller, vector_id);
    let callee = EvidenceLevelMirror::parse(&step.callee, vector_id);
    let required = EvidenceLevelMirror::parse(&step.required, vector_id);

    let effective = caller.meet(callee);
    let accepted = match step.rule.as_str() {
        "antiLaundering" | "meetMonotone" | "antiEscalation" | "topIdentity" => {
            effective >= required
        }
        other => panic!("{vector_id}: unsupported EvidenceLevel golden rule '{other}'"),
    };
    (effective, accepted)
}

#[test]
fn evidence_level_lattice_monotonicity_and_anti_laundering() {
    let levels = [
        EvidenceLevelMirror::Draft,
        EvidenceLevelMirror::Guarded,
        EvidenceLevelMirror::Dst,
        EvidenceLevelMirror::Proven,
    ];

    assert!(EvidenceLevelMirror::Draft < EvidenceLevelMirror::Guarded);
    assert!(EvidenceLevelMirror::Guarded < EvidenceLevelMirror::Dst);
    assert!(EvidenceLevelMirror::Dst < EvidenceLevelMirror::Proven);

    for &a in &levels {
        assert_eq!(a.meet(a), a);
        assert_eq!(
            EvidenceLevelMirror::Draft.meet(a),
            EvidenceLevelMirror::Draft
        );
        assert_eq!(
            a.meet(EvidenceLevelMirror::Draft),
            EvidenceLevelMirror::Draft
        );
        assert_eq!(EvidenceLevelMirror::Proven.meet(a), a);
        assert_eq!(a.meet(EvidenceLevelMirror::Proven), a);

        for &b in &levels {
            assert_eq!(a.meet(b), b.meet(a));
            assert!(a.meet(b) <= a);
            assert!(a.meet(b) <= b);

            for &c in &levels {
                for &d in &levels {
                    if a <= b && c <= d {
                        assert!(a.meet(c) <= b.meet(d));
                    }
                }
            }
        }
    }
}

#[test]
fn lean_rust_golden_vectors_full_parity() {
    let json_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/conformance/lean_rust_golden_vectors.json");
    let raw = fs::read_to_string(&json_path).unwrap_or_else(|e| {
        panic!(
            "failed to read golden vectors at {}: {e}",
            json_path.display()
        )
    });
    let suite: GoldenVectorSuite = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("failed to parse golden vectors JSON: {e}"));

    assert_eq!(suite.schema_version, "gift-lean-rust-golden-v1");
    assert_eq!(suite.lean_source, "proofs/lean4/Audit/GoldenVectors.lean");
    assert_eq!(suite.vector_count, suite.vectors.len());
    assert!(
        suite.vectors.len() >= 24,
        "expected at least 24 golden vectors, found {}",
        suite.vectors.len()
    );

    let mut seen_ids: Vec<String> = Vec::with_capacity(suite.vectors.len());

    for vec_entry in &suite.vectors {
        assert!(!vec_entry.vector_id.is_empty());
        assert!(!vec_entry.description.is_empty());
        assert!(
            !seen_ids.contains(&vec_entry.vector_id),
            "duplicate vector_id '{}'",
            vec_entry.vector_id
        );
        seen_ids.push(vec_entry.vector_id.clone());

        assert!(
            matches!(
                vec_entry.lean_module.as_str(),
                "Gift23" | "SharedKernelIr" | "Gift02" | "Gift54"
            ),
            "{}: unexpected lean_module '{}'",
            vec_entry.vector_id,
            vec_entry.lean_module
        );

        let prog: Vec<Instr> = vec_entry
            .program
            .iter()
            .map(|dto| decode_instr(dto, &vec_entry.vector_id))
            .collect();

        // Verify deterministic GFVM1 binary framing round-trip on every golden program.
        let module = Gfvm1Module::new(prog.clone(), Some(vec_entry.init_fuel));
        let encoded = encode_gfvm1(&module)
            .unwrap_or_else(|e| panic!("{}: encode_gfvm1 failed: {e}", vec_entry.vector_id));
        let decoded = decode_gfvm1(&encoded)
            .unwrap_or_else(|e| panic!("{}: decode_gfvm1 failed: {e}", vec_entry.vector_id));
        assert_eq!(
            decoded, module,
            "{}: GFVM1 binary round-trip mismatch",
            vec_entry.vector_id
        );

        let (actual_outcome, actual_steps) = vm_run(&decoded.instructions, vec_entry.init_fuel);
        assert_eq!(
            actual_steps, vec_entry.expected_steps,
            "{} ({}): step count mismatch",
            vec_entry.vector_id, vec_entry.description
        );

        match vec_entry.expected_outcome.as_str() {
            "Halted" => {
                let expected_val_str = vec_entry.expected_value.as_deref().unwrap_or_else(|| {
                    panic!(
                        "{}: Halted vector missing expected_value",
                        vec_entry.vector_id
                    )
                });
                let expected_val = expected_val_str.parse::<i128>().unwrap_or_else(|e| {
                    panic!(
                        "{}: invalid expected_value '{expected_val_str}': {e}",
                        vec_entry.vector_id
                    )
                });
                assert_eq!(
                    actual_outcome,
                    VmOutcome::Halted(expected_val),
                    "{} ({}): Halted value mismatch",
                    vec_entry.vector_id,
                    vec_entry.description
                );
            }
            "OutOfFuel" => {
                assert!(vec_entry.expected_value.is_none());
                assert_eq!(
                    actual_outcome,
                    VmOutcome::OutOfFuel,
                    "{} ({}): expected OutOfFuel",
                    vec_entry.vector_id,
                    vec_entry.description
                );
            }
            "ArithmeticOverflow" => {
                assert!(vec_entry.expected_value.is_none());
                assert_eq!(
                    actual_outcome,
                    VmOutcome::ArithmeticOverflow,
                    "{} ({}): expected ArithmeticOverflow",
                    vec_entry.vector_id,
                    vec_entry.description
                );
            }
            "DivisionByZero" => {
                assert!(vec_entry.expected_value.is_none());
                assert_eq!(
                    actual_outcome,
                    VmOutcome::DivisionByZero,
                    "{} ({}): expected DivisionByZero",
                    vec_entry.vector_id,
                    vec_entry.description
                );
            }
            "PcOutOfBounds" => {
                assert!(vec_entry.expected_value.is_none());
                assert_eq!(
                    actual_outcome,
                    VmOutcome::PcOutOfBounds,
                    "{} ({}): expected PcOutOfBounds",
                    vec_entry.vector_id,
                    vec_entry.description
                );
            }
            "Wall2StepValid" | "Wall2StepInvalid" => {
                let expected_valid = vec_entry.expected_outcome == "Wall2StepValid";
                let wall2 = vec_entry.wall2_step.as_ref().unwrap_or_else(|| {
                    panic!(
                        "{}: Wall 2 vector missing wall2_step payload",
                        vec_entry.vector_id
                    )
                });
                assert_eq!(
                    wall2.expected_valid, expected_valid,
                    "{}: wall2_step.expected_valid disagrees with expected_outcome",
                    vec_entry.vector_id
                );

                let actual_valid = verify_wall2_step_mirror(wall2, &vec_entry.vector_id);
                assert_eq!(
                    actual_valid, expected_valid,
                    "{} ({}): Wall 2 step verifier parity mismatch",
                    vec_entry.vector_id, vec_entry.description
                );

                let expected_flag: i128 = if expected_valid { 1 } else { 0 };
                let expected_val_str = vec_entry.expected_value.as_deref().unwrap_or_else(|| {
                    panic!(
                        "{}: Wall 2 vector missing expected_value",
                        vec_entry.vector_id
                    )
                });
                assert_eq!(
                    expected_val_str,
                    expected_flag.to_string(),
                    "{}: expected_value flag mismatch",
                    vec_entry.vector_id
                );
                assert_eq!(
                    actual_outcome,
                    VmOutcome::Halted(expected_flag),
                    "{} ({}): gift_vm Wall 2 witness execution mismatch",
                    vec_entry.vector_id,
                    vec_entry.description
                );
            }
            "EvidenceAccepted" | "EvidenceRejected" => {
                let expected_accepted = vec_entry.expected_outcome == "EvidenceAccepted";
                let ev = vec_entry.evidence_step.as_ref().unwrap_or_else(|| {
                    panic!(
                        "{}: EvidenceLevel vector missing evidence_step payload",
                        vec_entry.vector_id
                    )
                });
                assert_eq!(
                    ev.expected_accepted, expected_accepted,
                    "{}: evidence_step.expected_accepted disagrees with expected_outcome",
                    vec_entry.vector_id
                );

                let (actual_effective, actual_accepted) =
                    verify_evidence_step_mirror(ev, &vec_entry.vector_id);
                let expected_effective =
                    EvidenceLevelMirror::parse(&ev.expected_effective, &vec_entry.vector_id);
                assert_eq!(
                    actual_effective, expected_effective,
                    "{} ({}): EvidenceLevel meet parity mismatch",
                    vec_entry.vector_id, vec_entry.description
                );
                assert_eq!(
                    actual_accepted, expected_accepted,
                    "{} ({}): EvidenceLevel gate acceptance parity mismatch",
                    vec_entry.vector_id, vec_entry.description
                );

                let expected_flag: i128 = if expected_accepted { 1 } else { 0 };
                let expected_val_str = vec_entry.expected_value.as_deref().unwrap_or_else(|| {
                    panic!(
                        "{}: EvidenceLevel vector missing expected_value",
                        vec_entry.vector_id
                    )
                });
                assert_eq!(
                    expected_val_str,
                    expected_flag.to_string(),
                    "{}: expected_value flag mismatch",
                    vec_entry.vector_id
                );
                assert_eq!(
                    actual_outcome,
                    VmOutcome::Halted(expected_flag),
                    "{} ({}): gift_vm EvidenceLevel witness execution mismatch",
                    vec_entry.vector_id,
                    vec_entry.description
                );
            }
            other => panic!(
                "{}: unsupported expected_outcome '{other}'",
                vec_entry.vector_id
            ),
        }
    }

    for required_id in [
        "GV-21", "GV-22", "GV-23", "GV-24", "GV-25", "GV-26", "GV-27", "GV-28", "GV-29", "GV-30",
        "GV-31", "GV-32", "GV-33", "GV-34", "GV-35", "GV-36",
    ] {
        assert!(
            seen_ids.iter().any(|id| id == required_id),
            "missing required extended golden vector '{required_id}'"
        );
    }

    let contracts = suite
        .wall2_contracts
        .as_ref()
        .expect("extended golden suite must include wall2_contracts");

    assert_eq!(contracts.gfc1_v2_opcodes.version, 2);
    assert_eq!(contracts.gfc1_v2_opcodes.total_canonical_opcodes, 22);
    assert_eq!(contracts.gfc1_v2_opcodes.fail_closed_zero_byte, 0x00);
    assert!(
        contracts
            .gfc1_v2_opcodes
            .fail_closed_undefined_samples
            .contains(&0x00)
    );
    assert_eq!(contracts.gfc1_v2_opcodes.opcodes.len(), 22);
    for op in &contracts.gfc1_v2_opcodes.opcodes {
        assert_ne!(op.byte, 0x00, "0x00 must remain fail-closed");
        assert_eq!(op.hex, format!("0x{:02X}", op.byte));
        assert!(!op.name.is_empty());
        assert!(op.min_premises <= op.max_premises);
        if op.byte == 0xFF {
            assert!(!op.strict_allowed);
        } else {
            assert!(op.strict_allowed);
        }
    }

    assert_eq!(contracts.target_stack_policy_class1.divisor, 4);
    assert_eq!(
        contracts.target_stack_policy_class1.error_code,
        ERR_E_LIMIT_STACK_LAW
    );
    assert_eq!(contracts.target_stack_policy_class1.profiles.len(), 3);
    for profile in &contracts.target_stack_policy_class1.profiles {
        assert!(!profile.name.is_empty());
        assert_eq!(
            profile.thread_stack_bytes / contracts.target_stack_policy_class1.divisor,
            profile.expected_ceiling_bytes
        );
        assert_eq!(
            profile.rejected_over_ceiling_bytes,
            profile.expected_ceiling_bytes + 1
        );
    }

    let span2 = &contracts.gftspan2_domain18_sha256;
    assert_eq!(span2.domain_id, 18);
    assert_eq!(span2.magic, "GFTSPAN2");
    assert_eq!(span2.version, 2);
    assert_eq!(span2.algorithm, "SHA-256");
    assert_eq!(span2.domain_tag_ascii, "GIFT:GFTSPAN2:FILE:V1");
    assert_eq!(span2.domain_tag_nul_terminated_len, 22);
    assert_eq!(span2.domain_tag_hex.len(), 44);
    assert!(!span2.sample_payload_ascii.is_empty());
    assert_eq!(span2.expected_domain_sha256_hex.len(), 64);
    assert_eq!(span2.expected_framed_field_sha256_hex.len(), 64);
}
