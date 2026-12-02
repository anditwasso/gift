// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
fn compile_multi_function_calls_and_exports() {
    let mut module = make_module(
        "multi_fn",
        &[(1, "add2", 2), (2, "sum3", 3), (3, "main", 0)],
        3,
    );

    let mut cfg1 = CfgBuilder::new();
    let b1 = cfg1.new_block();
    cfg1.switch_to_block(b1);
    let (a, b) = (emit_param(&mut cfg1, 0), emit_param(&mut cfg1, 1));
    let s = emit_pure(&mut cfg1, OpCode::IAdd, a.raw(), b.raw(), 0, TY_I64);
    emit_ret(&mut cfg1, s);
    module.functions.push(cfg1.finish(1, 1));

    let mut cfg2 = CfgBuilder::new();
    let b2 = cfg2.new_block();
    cfg2.switch_to_block(b2);
    let (x, y, z) = (
        emit_param(&mut cfg2, 0),
        emit_param(&mut cfg2, 1),
        emit_param(&mut cfg2, 2),
    );
    let xy = emit_call(&mut cfg2, OperandEnc::Inline3, 1, x.raw(), y.raw());
    let xyz = emit_pure(&mut cfg2, OpCode::IAdd, xy.raw(), z.raw(), 0, TY_I64);
    emit_ret(&mut cfg2, xyz);
    module.functions.push(cfg2.finish(2, 1));

    let mut cfg3 = CfgBuilder::new();
    let b3 = cfg3.new_block();
    cfg3.switch_to_block(b3);
    let (c10, c20, c12) = (
        emit_c64(&mut cfg3, 10),
        emit_c64(&mut cfg3, 20),
        emit_c64(&mut cfg3, 12),
    );
    let (off, len) = cfg3.push_ext_operands(&[c10.raw(), c20.raw(), c12.raw()]);
    let res = emit_call(&mut cfg3, OperandEnc::ExtSlice, 2, off, len);
    emit_ret(&mut cfg3, res);
    module.functions.push(cfg3.finish(3, 1));

    let wasm = compile_module_wasm32(&module).expect("multi-fn compile should succeed");
    let info = validate_wasm_binary(&wasm).expect("multi-fn binary should validate");
    assert_eq!(
        (info.type_count, info.function_count, info.code_body_count),
        (3, 3, 3)
    );
    assert_eq!(info.exports, ["add2", "sum3", "main"]);
    assert!(wasm.contains(&0x10)); // call
    assert!(info.within_client_budget);
}

#[test]
fn compile_struct_tuple_and_assert_in_linear_memory() {
    let mut module = make_module("agg_assert", &[(1, "transfer", 2), (2, "main", 0)], 2);

    // transfer(ledger, amount) -> StructNew(ledger.0 - amount, ledger.1 + amount, ledger.2)
    let mut tr = CfgBuilder::new();
    let b_tr = tr.new_block();
    tr.switch_to_block(b_tr);
    let (p_ledger, p_amount) = (emit_param(&mut tr, 0), emit_param(&mut tr, 1));
    let zero = emit_c64(&mut tr, 0);
    let pos_cond = emit_pure(
        &mut tr,
        OpCode::ICmp,
        p_amount.raw(),
        zero.raw(),
        CmpPred::GeS.as_u32(),
        TY_BOOL,
    );
    tr.emit(
        UpqNode::new(
            OpCode::Assert,
            meta(OperandEnc::Inline3),
            NodeFlags::EMPTY,
            pos_cond.raw(),
            0,
            0,
        ),
        TY_UNIT,
        DebugSpan::DUMMY,
    );
    let f0 = emit_pure(&mut tr, OpCode::StructProj, p_ledger.raw(), 0, 0, TY_I64);
    let f1 = emit_pure(&mut tr, OpCode::StructProj, p_ledger.raw(), 1, 0, TY_I64);
    let f2 = emit_pure(&mut tr, OpCode::StructProj, p_ledger.raw(), 2, 0, TY_I64);
    let nf0 = emit_pure(&mut tr, OpCode::ISub, f0.raw(), p_amount.raw(), 0, TY_I64);
    let nf1 = emit_pure(&mut tr, OpCode::IAdd, f1.raw(), p_amount.raw(), 0, TY_I64);
    let next = emit_agg(
        &mut tr,
        OpCode::StructNew,
        &[nf0.raw(), nf1.raw(), f2.raw()],
    );
    emit_ret(&mut tr, next);
    module.functions.push(tr.finish(1, 1));

    // main() -> TupleNew/TupleProj + StructNew/StructProj
    let mut m = CfgBuilder::new();
    let b_m = m.new_block();
    m.switch_to_block(b_m);
    let (c1000, c250, c1250, c150) = (
        emit_c64(&mut m, 1000),
        emit_c64(&mut m, 250),
        emit_c64(&mut m, 1250),
        emit_c64(&mut m, 150),
    );
    let init = emit_agg(
        &mut m,
        OpCode::StructNew,
        &[c1000.raw(), c250.raw(), c1250.raw()],
    );
    let settled = emit_call(&mut m, OperandEnc::Inline3, 1, init.raw(), c150.raw());
    let s_from = emit_pure(&mut m, OpCode::StructProj, settled.raw(), 0, 0, TY_I64);
    let s_to = emit_pure(&mut m, OpCode::StructProj, settled.raw(), 1, 0, TY_I64);
    let pair = emit_agg(&mut m, OpCode::TupleNew, &[s_from.raw(), s_to.raw()]);
    let res = emit_pure(&mut m, OpCode::TupleProj, pair.raw(), 1, 0, TY_I64);
    emit_ret(&mut m, res);
    module.functions.push(m.finish(2, 1));

    let wasm = compile_module_wasm32(&module).expect("struct/tuple/assert compile should succeed");
    let info = validate_wasm_binary(&wasm).expect("struct/tuple/assert binary should validate");
    assert!(info.within_client_budget);
    assert_eq!(info.exports, ["transfer", "main"]);
    assert!(info.section_ids.contains(&5), "must emit MemorySection (5)");
    assert!(info.section_ids.contains(&6), "must emit GlobalSection (6)");
    // Bounded memory section: id=5, len=5, count=1, flags=0x01 (has max), min=1, max=256 (0x80 0x02)
    assert!(
        wasm.windows(7)
            .any(|w| w == [0x05, 0x05, 0x01, 0x01, 0x01, 0x80, 0x02]),
        "emitted MemorySection must declare bounded limits 1..=256 aligned with gift-mk-mach-wasm"
    );
    // global.get, global.set, i64.store, i64.load, i32.eqz, if, unreachable
    for op in [0x23u8, 0x24, 0x37, 0x29, 0x45, 0x04, 0x00] {
        assert!(
            wasm.contains(&op),
            "expected opcode {op:#04x} in emitted wasm"
        );
    }
    #[cfg(feature = "wasm-wheels")]
    assert!(wasmparser::validate(&wasm).is_ok());
}

#[test]
fn validator_rejects_malformed_and_atomic_binaries() {
    for bad in [
        &[0x00, 0x61][..],
        b"BAD!\x01\x00\x00\x00",
        b"\0asm\x02\x00\x00\x00",
        &[0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, 0x01, 0x10],
    ] {
        assert!(validate_wasm_binary(bad).is_err());
    }
    let mut atomic = Vec::new();
    atomic.extend_from_slice(&WASM_MAGIC);
    atomic.extend_from_slice(&WASM_VERSION.to_le_bytes());
    push_section(
        SEC_TYPE,
        &[0x01, 0x60, 0x00, 0x01, VALTYPE_I64],
        &mut atomic,
    );
    push_section(SEC_FUNCTION, &[0x01, 0x00], &mut atomic);
    push_section(SEC_CODE, &[0x01, 0x03, 0x00, 0xFE, OP_END], &mut atomic);
    assert!(validate_wasm_binary(&atomic).is_err());
}

#[test]
fn enforces_16kib_client_budget() {
    let mut module = make_module("oversized", &[(1, "main", 0)], 1);
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let mut prev = emit_c64(&mut cfg, 1);
    for i in 0..1_500i64 {
        let c = emit_c64(&mut cfg, i64::MAX - i);
        prev = emit_pure(&mut cfg, OpCode::IAdd, prev.raw(), c.raw(), 0, TY_I64);
    }
    emit_ret(&mut cfg, prev);
    module.functions.push(cfg.finish(1, 1));

    let err = compile_module_wasm32(&module).expect_err("oversized module must fail budget");
    assert!(matches!(
        err,
        WasmEmitError::ClientBudgetExceeded { actual_bytes, budget_bytes: WASM_CLIENT_BUDGET_BYTES }
            if actual_bytes >= WASM_CLIENT_BUDGET_BYTES
    ));
}
