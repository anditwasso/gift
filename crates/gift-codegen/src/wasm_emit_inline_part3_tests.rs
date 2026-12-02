// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
fn constant_folding_inlines_int_and_bool_and_shrinks_wasm() {
    let mut module = make_module("const_fold", &[(1, "main", 0)], 1);
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let a = emit_c64(&mut cfg, 40);
    let b = emit_c64(&mut cfg, 2);
    let flag = emit_pure(&mut cfg, OpCode::ConstBool, 1, 0, 0, TY_BOOL);
    let sum = emit_pure(&mut cfg, OpCode::IAdd, a.raw(), b.raw(), 0, TY_I64);
    let sel = emit_pure(
        &mut cfg,
        OpCode::Select,
        flag.raw(),
        sum.raw(),
        b.raw(),
        TY_I64,
    );
    emit_ret(&mut cfg, sel);
    module.functions.push(cfg.finish(1, 1));

    let wasm = compile_module_wasm32(&module).expect("const fold compile should succeed");
    let info = validate_wasm_binary(&wasm).expect("const fold binary should validate");
    assert!(info.within_client_budget);
    // i64.const, i32.const, select
    for op in [0x42u8, 0x41, 0x1B] {
        assert!(wasm.contains(&op));
    }
    assert!(
        wasm.len() < 64,
        "folded constant-only module should be compact (< 64 bytes), got {} bytes",
        wasm.len()
    );
}

#[test]
fn peephole_fuses_local_tee_forwards_single_use_and_drops_dead_sets() {
    let run = |mut ops: Vec<WasmOp>| {
        peephole_optimize_wasm_ops(&mut ops);
        ops
    };

    assert_eq!(
        run(vec![
            WasmOp::I64Const(7),
            WasmOp::LocalSet(2),
            WasmOp::LocalGet(2),
            WasmOp::Return,
            WasmOp::End
        ]),
        [WasmOp::I64Const(7), WasmOp::Return, WasmOp::End]
    );
    assert_eq!(
        run(vec![
            WasmOp::I64Const(7),
            WasmOp::LocalSet(2),
            WasmOp::LocalGet(2),
            WasmOp::LocalGet(2),
            WasmOp::I64Binop(OpCode::IAdd),
            WasmOp::Return,
            WasmOp::End,
        ]),
        [
            WasmOp::I64Const(7),
            WasmOp::LocalTee(2),
            WasmOp::LocalGet(2),
            WasmOp::I64Binop(OpCode::IAdd),
            WasmOp::Return,
            WasmOp::End,
        ]
    );
    assert_eq!(
        run(vec![
            WasmOp::LocalGet(0),
            WasmOp::LocalGet(1),
            WasmOp::I64Binop(OpCode::IAdd),
            WasmOp::LocalSet(3),
            WasmOp::I64Const(0),
            WasmOp::End,
        ]),
        [
            WasmOp::LocalGet(0),
            WasmOp::LocalGet(1),
            WasmOp::I64Binop(OpCode::IAdd),
            WasmOp::Drop,
            WasmOp::I64Const(0),
            WasmOp::End,
        ]
    );
    assert_eq!(
        run(vec![
            WasmOp::I64Const(9),
            WasmOp::LocalSet(4),
            WasmOp::I64Const(0),
            WasmOp::End
        ]),
        [WasmOp::I64Const(0), WasmOp::End]
    );

    // End-to-end module verifying local.tee (0x22) + drop (0x1A) + < 16 KiB valid Wasm 1.0
    let mut module = make_module("peephole_e2e", &[(1, "main", 2)], 1);
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let (p0, p1) = (emit_param(&mut cfg, 0), emit_param(&mut cfg, 1));
    let s = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), p1.raw(), 0, TY_I64);
    let sq = emit_pure(&mut cfg, OpCode::IMul, s.raw(), s.raw(), 0, TY_I64);
    let c5 = emit_c64(&mut cfg, 5);
    let res = emit_pure(&mut cfg, OpCode::IAdd, sq.raw(), c5.raw(), 0, TY_I64);
    let _dead = emit_pure(&mut cfg, OpCode::ISub, p0.raw(), p1.raw(), 0, TY_I64);
    emit_ret(&mut cfg, res);
    module.functions.push(cfg.finish(1, 1));

    let wasm = compile_module_wasm32(&module).expect("peephole e2e compile should succeed");
    let info = validate_wasm_binary(&wasm).expect("peephole e2e binary should validate");
    assert!(info.within_client_budget);
    assert!(wasm.contains(&0x22)); // local.tee
    assert!(wasm.contains(&0x1A)); // drop
}

#[cfg(feature = "wasm-wheels")]
#[test]
fn wasm_wheels_compile_module_wasm32_passes_wasmparser() {
    let mut module = make_module("wasmparser_check", &[(1, "add_one", 1)], 1);
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let p0 = emit_param(&mut cfg, 0);
    let one = emit_c64(&mut cfg, 1);
    let sum = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), one.raw(), 0, TY_I64);
    emit_ret(&mut cfg, sum);
    module.functions.push(cfg.finish(1, 1));

    let wasm = compile_module_wasm32(&module).expect("compile_module_wasm32 should succeed");
    assert!(validate_wasm_with_wasmparser(&wasm).is_ok());
    assert!(wasmparser::validate(&wasm).is_ok());
    assert!(validate_wasm_with_wasmparser(b"not-valid-wasm").is_err());
}

#[cfg(feature = "wasm-wheels")]
#[test]
fn wasm_wheels_encoder_outputs_pass_wasmparser_and_validator() {
    for (wasm, expected_export) in [
        (emit_i64_identity_module_with_wasm_encoder(), "identity"),
        (encode_minimal_wasm_module("answer", 42), "answer"),
    ] {
        assert!(wasmparser::validate(&wasm).is_ok());
        assert!(validate_wasm_with_wasmparser(&wasm).is_ok());
        let info = validate_wasm_binary(&wasm).expect("encoder module should validate");
        assert_eq!(
            (
                info.version,
                info.type_count,
                info.function_count,
                info.code_body_count
            ),
            (1, 1, 1, 1)
        );
        assert_eq!(info.exports, [expected_export]);
        assert!(info.within_client_budget);
    }
}
