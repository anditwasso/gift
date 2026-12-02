// SPDX-License-Identifier: MPL-2.0
use CtInstr::*;
use CtViolation::*;
use EpilogueOp::*;
use VarLatencyKind::*;
use gift_mk_crypto_ct::*;
use gift_tcb_core::EvidenceLevel;

const VALID_EPILOGUE: [EpilogueOp; 7] = [
    ZeroSimdAndFlags,
    ZeroCallerSaved,
    ZeroLocalSlots,
    RestoreCalleeSaved,
    ZeroCalleeSaveSlots,
    PopStackFrame,
    RetInstr,
];

fn ct_fn<'a>(id: u32, mask: u64, instrs: &'a [CtInstr], epi: &'a [EpilogueOp]) -> CtFunction<'a> {
    CtFunction {
        id,
        in_gift_ct_section: true,
        secret_param_mask: mask,
        instrs,
        epilogue: epi,
    }
}
fn run(mask: u64, instrs: &[CtInstr], epi: &[EpilogueOp]) -> Result<CtVerdict, CtViolation> {
    let functions = &[ct_fn(1, mask, instrs, epi)];
    verify_ct_module(&CtModule {
        functions,
        ct_abi_taint_sha256: [0; 32],
    })
}

#[test]
fn mk_id_and_epilogue_pre_pop_order() {
    assert_eq!(MK_ID.get(), 12);
    let ph = VALID_EPILOGUE
        .iter()
        .try_fold(EpiloguePhase::Active, |p, &o| step_epilogue(p, o));
    assert_eq!(ph, Some(EpiloguePhase::Returned));
    assert_eq!(
        step_epilogue(EpiloguePhase::LocalsZeroed, PopStackFrame),
        None
    );
    assert_eq!(
        step_epilogue(EpiloguePhase::StackPopped, ZeroLocalSlots),
        None
    );
}

#[test]
fn valid_ct_routine_passes_all_rules() {
    let (r0, r1, r2, r3, r4, r5, r6) = (Reg(0), Reg(1), Reg(2), Reg(3), Reg(4), Reg(5), Reg(6));
    let hi = &[ConstTimeUnary { dst: r0, src: r0 }];
    let helper = ct_fn(2, 0b01, hi, &VALID_EPILOGUE);
    let instrs = [
        LoadImm { dst: r2 },
        Branch { cond: r2 },
        MemLoad {
            dst: r3,
            base: r1,
            index: Some(r2),
            loads_secret: true,
        },
        ConstTimeAlu {
            dst: r4,
            lhs: r0,
            rhs: r3,
        },
        MemStore {
            base: r1,
            index: Some(r2),
            val: r4,
        },
        VarLatencyOp {
            kind: Div,
            dst: r5,
            lhs: r1,
            rhs: r2,
        },
        DirectCall {
            callee_id: 2,
            arg_mask: 0b01,
            dst: Some(r6),
            returns_secret: true,
        },
    ];
    let functions = &[ct_fn(1, 0b01, &instrs, &VALID_EPILOGUE), helper];
    let v = verify_ct_module(&CtModule {
        functions,
        ct_abi_taint_sha256: [0xAB; 32],
    })
    .unwrap();
    assert_eq!(
        (v.evidence, v.receipt.mk_id()),
        (EvidenceLevel::Proven, MK_ID)
    );
    assert_eq!((v.functions_verified, v.instrs_verified), (2, 8));
}

#[test]
fn g_ct_1_and_2_reject_secret_branch_and_mem_addr() {
    let (r0, r1, r2, r3) = (Reg(0), Reg(1), Reg(2), Reg(3));
    let i1 = &[
        ConstTimeAlu {
            dst: r2,
            lhs: r0,
            rhs: r1,
        },
        Branch { cond: r2 },
    ];
    let e1 = SecretTaintedBranch {
        func_id: 1,
        instr_idx: 1,
        reg: r2,
    };
    assert_eq!(run(0b01, i1, &[]), Err(e1));
    let i2 = &[MemLoad {
        dst: r3,
        base: r0,
        index: Some(r1),
        loads_secret: false,
    }];
    let e2 = SecretTaintedMemAddr {
        func_id: 1,
        instr_idx: 0,
        reg: r1,
    };
    assert_eq!(run(0b10, i2, &[]), Err(e2));
}

#[test]
fn g_ct_3_and_4_reject_var_latency_and_non_ct_or_indirect_calls() {
    let (r0, r1, r2) = (Reg(0), Reg(1), Reg(2));
    for kind in [Div, Rem, Fdiv] {
        let i = &[VarLatencyOp {
            kind,
            dst: r2,
            lhs: r1,
            rhs: r0,
        }];
        let e = SecretVarLatencyOp {
            func_id: 1,
            instr_idx: 0,
            kind,
            reg: r0,
        };
        assert_eq!(run(0b01, i, &[]), Err(e));
    }
    let i = &[DirectCall {
        callee_id: 99,
        arg_mask: 0,
        dst: None,
        returns_secret: false,
    }];
    let e = NonCtCallee {
        func_id: 1,
        instr_idx: 0,
        callee_id: 99,
    };
    assert_eq!(run(0, i, &[]), Err(e));
    let ei = IndirectOrPortDispatch {
        func_id: 1,
        instr_idx: 0,
    };
    for instr in [IndirectCall, PortDispatch { port_id: 7 }] {
        assert_eq!(run(0, &[instr], &[]), Err(ei));
    }
}

#[test]
fn p0_08_mem_store_load_prevents_taint_laundering() {
    let (r0, r1, r2, r3) = (Reg(0), Reg(1), Reg(2), Reg(3));
    let launder = &[
        MarkSecret { dst: r0 },
        MemStore {
            base: r1,
            index: None,
            val: r0,
        },
        MemLoad {
            dst: r2,
            base: r3,
            index: None,
            loads_secret: false,
        },
        Branch { cond: r2 },
    ];
    assert_eq!(
        run(0, launder, &VALID_EPILOGUE),
        Err(SecretTaintedBranch {
            func_id: 1,
            instr_idx: 3,
            reg: r2,
        })
    );
    let secret_store_addr = &[MemStore {
        base: r1,
        index: Some(r0),
        val: r2,
    }];
    assert_eq!(
        run(0b01, secret_store_addr, &VALID_EPILOGUE),
        Err(SecretTaintedMemAddr {
            func_id: 1,
            instr_idx: 0,
            reg: r0,
        })
    );
}

#[test]
fn p0_08_direct_call_enforces_secret_arg_mask_and_return_taint() {
    let (r0, r6) = (Reg(0), Reg(6));
    let helper_body = [ConstTimeUnary { dst: r0, src: r0 }];
    let helper = ct_fn(2, 0b01, &helper_body, &VALID_EPILOGUE);

    // Passing secret r1 when callee only declares r0 in secret_param_mask must fail.
    let bad_arg = &[DirectCall {
        callee_id: 2,
        arg_mask: 0b10,
        dst: None,
        returns_secret: false,
    }];
    let mods_bad = &[ct_fn(1, 0b10, bad_arg, &VALID_EPILOGUE), helper];
    assert_eq!(
        verify_ct_module(&CtModule {
            functions: mods_bad,
            ct_abi_taint_sha256: [0; 32],
        }),
        Err(SecretArgMismatch {
            func_id: 1,
            instr_idx: 0,
            callee_id: 2,
            leaked_arg_mask: 0b10,
        })
    );

    // Passing secret r0 with returns_secret=false must still taint dst and reject Branch.
    let launder_ret = &[
        DirectCall {
            callee_id: 2,
            arg_mask: 0b01,
            dst: Some(r6),
            returns_secret: false,
        },
        Branch { cond: r6 },
    ];
    let mods_ret = &[ct_fn(1, 0b01, launder_ret, &VALID_EPILOGUE), helper];
    assert_eq!(
        verify_ct_module(&CtModule {
            functions: mods_ret,
            ct_abi_taint_sha256: [0; 32],
        }),
        Err(SecretTaintedBranch {
            func_id: 1,
            instr_idx: 1,
            reg: r6,
        })
    );
}

#[test]
fn rejects_empty_epilogue_and_binds_instrs_to_receipt() {
    let e = InvalidEpilogueOrder { func_id: 1 };
    assert_eq!(run(0, &[LoadImm { dst: Reg(0) }], &[]), Err(e));
    let v1 = run(0, &[LoadImm { dst: Reg(0) }], &VALID_EPILOGUE).unwrap();
    let v2 = run(0, &[LoadImm { dst: Reg(1) }], &VALID_EPILOGUE).unwrap();
    assert_ne!(v1.receipt.digest(), v2.receipt.digest());
}

#[test]
fn i64_min_signed_neg_and_div_traps_rejected_in_ct() {
    assert!(is_signed_min_neg_trap(i64::MIN));
    assert!(!is_signed_min_neg_trap(i64::MIN + 1));
    assert!(!is_signed_min_neg_trap(0));
    assert!(!is_signed_min_neg_trap(i64::MAX));

    assert!(is_signed_min_div_trap(i64::MIN, -1));
    assert!(is_signed_min_div_trap(42, 0));
    assert!(!is_signed_min_div_trap(i64::MIN, 2));
    assert!(!is_signed_min_div_trap(i64::MAX, -1));

    let (r0, r1, r2) = (Reg(0), Reg(1), Reg(2));

    // Unguarded SignedNeg on secret register must fail closed with SecretSignedMinTrap.
    let unguarded_neg = &[SignedNeg {
        dst: r2,
        src: r0,
        checked_min_guard: false,
    }];
    assert_eq!(
        run(0b01, unguarded_neg, &VALID_EPILOGUE),
        Err(SecretSignedMinTrap {
            func_id: 1,
            instr_idx: 0,
            kind: SignedMinTrapKind::NegOverflow,
            reg: r0,
        })
    );

    // Guarded SignedNeg propagates secret taint to dst and rejects downstream secret branch.
    let guarded_neg_branch = &[
        SignedNeg {
            dst: r2,
            src: r0,
            checked_min_guard: true,
        },
        Branch { cond: r2 },
    ];
    assert_eq!(
        run(0b01, guarded_neg_branch, &VALID_EPILOGUE),
        Err(SecretTaintedBranch {
            func_id: 1,
            instr_idx: 1,
            reg: r2,
        })
    );

    // Guarded SignedNeg without secret branch passes verification cleanly.
    let guarded_neg_ok = &[SignedNeg {
        dst: r2,
        src: r0,
        checked_min_guard: true,
    }];
    assert!(run(0b01, guarded_neg_ok, &VALID_EPILOGUE).is_ok());

    // SignedMinDiv and SignedMinNeg via VarLatencyOp on secret operand must fail closed.
    let min_div = &[VarLatencyOp {
        kind: SignedMinDiv,
        dst: r2,
        lhs: r0,
        rhs: r1,
    }];
    assert_eq!(
        run(0b01, min_div, &VALID_EPILOGUE),
        Err(SecretSignedMinTrap {
            func_id: 1,
            instr_idx: 0,
            kind: SignedMinTrapKind::DivMinByNegOne,
            reg: r0,
        })
    );

    let min_neg_op = &[VarLatencyOp {
        kind: SignedMinNeg,
        dst: r2,
        lhs: r1,
        rhs: r0,
    }];
    assert_eq!(
        run(0b01, min_neg_op, &VALID_EPILOGUE),
        Err(SecretSignedMinTrap {
            func_id: 1,
            instr_idx: 0,
            kind: SignedMinTrapKind::NegOverflow,
            reg: r0,
        })
    );
}
