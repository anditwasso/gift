// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
fn leb128_unsigned_and_signed_edge_cases() {
    let uleb: &[(u32, &[u8])] = &[
        (0, &[0x00]),
        (127, &[0x7F]),
        (128, &[0x80, 0x01]),
        (16_384, &[0x80, 0x80, 0x01]),
        (u32::MAX, &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
    ];
    let sleb: &[(i64, &[u8])] = &[
        (0, &[0x00]),
        (-1, &[0x7F]),
        (63, &[0x3F]),
        (64, &[0xC0, 0x00]),
        (-64, &[0x40]),
        (-65, &[0xBF, 0x7F]),
        (
            i64::MAX,
            &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
        ),
        (
            i64::MIN,
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x7F],
        ),
    ];
    let mut buf = Vec::new();
    for &(v, exp) in uleb {
        buf.clear();
        encode_uleb128(v, &mut buf);
        assert_eq!(buf.as_slice(), exp);
    }
    for &(v, exp) in sleb {
        buf.clear();
        encode_sleb128_i64(v, &mut buf);
        assert_eq!(buf.as_slice(), exp);
    }
    for &(v, exp) in &[(0i32, &[0x00][..]), (-1, &[0x7F]), (64, &[0xC0, 0x00])] {
        buf.clear();
        encode_sleb128_i32(v, &mut buf);
        assert_eq!(buf.as_slice(), exp);
    }
}

#[test]
fn compile_arithmetic_bitwise_and_cmp() {
    let mut module = make_module("arith_suite", &[(1, "main", 2)], 1);
    let mut cfg = CfgBuilder::new();
    let entry = cfg.new_block();
    cfg.switch_to_block(entry);
    let (p0, p1) = (emit_param(&mut cfg, 0), emit_param(&mut cfg, 1));
    let mut acc = p0;
    for (op, rhs) in [
        (OpCode::IAdd, p1),
        (OpCode::ISub, p1),
        (OpCode::IMul, p0),
        (OpCode::IDivS, p1),
        (OpCode::IRemS, p0),
        (OpCode::BitAnd, p1),
        (OpCode::BitOr, p0),
        (OpCode::BitXor, p1),
        (OpCode::Shl, p1),
        (OpCode::ShrS, p1),
        (OpCode::ShrU, p1),
    ] {
        acc = emit_pure(&mut cfg, op, acc.raw(), rhs.raw(), 0, TY_I64);
    }
    let cmp = emit_pure(
        &mut cfg,
        OpCode::ICmp,
        acc.raw(),
        p0.raw(),
        CmpPred::GeS.as_u32(),
        TY_BOOL,
    );
    let sel = emit_pure(
        &mut cfg,
        OpCode::Select,
        cmp.raw(),
        acc.raw(),
        p1.raw(),
        TY_I64,
    );
    emit_ret(&mut cfg, sel);
    module.functions.push(cfg.finish(1, 1));

    let wasm = compile_module_wasm32(&module).expect("arith compilation should succeed");
    let info = validate_wasm_binary(&wasm).expect("validator round-trip should pass");
    assert_eq!(
        (
            info.version,
            info.type_count,
            info.function_count,
            info.code_body_count
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(info.exports, ["main"]);
    assert!(info.within_client_budget);
    // i64.add, i64.div_s, i64.rem_s, i64.ge_s, i64.extend_i32_u, select
    for op in [0x7Cu8, 0x7F, 0x81, 0x59, 0xAD, 0x1B] {
        assert!(wasm.contains(&op));
    }
}

#[test]
fn compile_diamond_branch_with_phi() {
    let mut module = make_module("branch_phi", &[(1, "main", 1)], 1);
    let mut cfg = CfgBuilder::new();
    let (b_entry, b_then, b_else, b_merge) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );

    cfg.switch_to_block(b_entry);
    let (p0, zero) = (emit_param(&mut cfg, 0), emit_c64(&mut cfg, 0));
    let cond = emit_pure(
        &mut cfg,
        OpCode::ICmp,
        p0.raw(),
        zero.raw(),
        CmpPred::GtS.as_u32(),
        TY_BOOL,
    );
    emit_term(
        &mut cfg,
        OpCode::Branch,
        cond.raw(),
        b_then.raw(),
        b_else.raw(),
    );

    cfg.switch_to_block(b_then);
    let v_then = emit_c64(&mut cfg, 100);
    emit_jmp(&mut cfg, b_merge);

    cfg.switch_to_block(b_else);
    let v_else = emit_c64(&mut cfg, -100);
    emit_jmp(&mut cfg, b_merge);

    cfg.switch_to_block(b_merge);
    let merged = emit_phi(
        &mut cfg,
        &[b_then.raw(), v_then.raw(), b_else.raw(), v_else.raw()],
    );
    emit_ret(&mut cfg, merged);
    for (src, dst) in [
        (b_entry, b_then),
        (b_entry, b_else),
        (b_then, b_merge),
        (b_else, b_merge),
    ] {
        cfg.add_edge(src, dst);
    }
    module.functions.push(cfg.finish(1, 1));

    let wasm = compile_module_wasm32(&module).expect("branch/phi compilation should succeed");
    let info = validate_wasm_binary(&wasm).expect("branch/phi binary should validate");
    assert!(info.within_client_budget);
    // loop, block, br_table, br_if
    for op in [0x03u8, 0x02, 0x0E, 0x0D] {
        assert!(wasm.contains(&op));
    }
}

#[test]
fn compile_counting_loop_with_phi_accumulator() {
    let mut module = make_module("loop_sum", &[(1, "sum_to", 1)], 1);
    let mut cfg = CfgBuilder::new();
    let (b_entry, b_header, b_body, b_exit) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );

    cfg.switch_to_block(b_entry);
    let (n, zero, one) = (
        emit_param(&mut cfg, 0),
        emit_c64(&mut cfg, 0),
        emit_c64(&mut cfg, 1),
    );
    emit_jmp(&mut cfg, b_header);

    cfg.switch_to_block(b_header);
    let i_phi = emit_phi(&mut cfg, &[b_entry.raw(), zero.raw(), b_body.raw(), 9]);
    let acc_phi = emit_phi(&mut cfg, &[b_entry.raw(), zero.raw(), b_body.raw(), 8]);
    let cond = emit_pure(
        &mut cfg,
        OpCode::ICmp,
        i_phi.raw(),
        n.raw(),
        CmpPred::LtS.as_u32(),
        TY_BOOL,
    );
    emit_term(
        &mut cfg,
        OpCode::Branch,
        cond.raw(),
        b_body.raw(),
        b_exit.raw(),
    );

    cfg.switch_to_block(b_body);
    let acc_next = emit_pure(
        &mut cfg,
        OpCode::IAdd,
        acc_phi.raw(),
        i_phi.raw(),
        0,
        TY_I64,
    );
    let i_next = emit_pure(&mut cfg, OpCode::IAdd, i_phi.raw(), one.raw(), 0, TY_I64);
    assert_eq!((acc_next.raw(), i_next.raw()), (8, 9));
    emit_jmp(&mut cfg, b_header);

    cfg.switch_to_block(b_exit);
    emit_ret(&mut cfg, acc_phi);
    module.functions.push(cfg.finish(1, 1));

    let wasm = compile_module_wasm32(&module).expect("loop compilation should succeed");
    let info = validate_wasm_binary(&wasm).expect("loop binary should validate");
    assert_eq!(info.exports, ["sum_to"]);
    assert!(info.within_client_budget);
}
