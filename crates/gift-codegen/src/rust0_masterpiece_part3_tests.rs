// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
fn cyclic_loop_cfg_falls_back_to_deterministic_state_machine_and_passes_audit() {
    let (mut module, mut b) = (new_module("countdown_loop"), CfgBuilder::new());
    let (bb_entry, bb_loop, bb_exit) = (b.new_block(), b.new_block(), b.new_block());

    b.switch_to_block(bb_entry);
    let n_param = emit_inline(&mut b, OpCode::Param, PURE, 0, 0, 0, TY_I64);
    emit_inline(&mut b, OpCode::Jump, TERM, bb_loop.raw(), 0, 0, TY_UNIT);
    b.add_edge(bb_entry, bb_loop);

    b.switch_to_block(bb_loop);
    let phi_ph = b.emit(
        UpqNode::new(OpCode::Phi, meta(OperandEnc::ExtSlice), PURE, 0, 0, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let (zero, one) = (emit_i64(&mut b, 0), emit_i64(&mut b, 1));
    let cond = emit_inline(
        &mut b,
        OpCode::ICmp,
        PURE,
        phi_ph.raw(),
        zero.raw(),
        CmpPred::GtS.as_u32(),
        TY_BOOL,
    );
    let dec = emit_inline(
        &mut b,
        OpCode::ISub,
        PURE,
        phi_ph.raw(),
        one.raw(),
        0,
        TY_I64,
    );
    let (off, len) =
        b.push_ext_operands(&[bb_entry.raw(), n_param.raw(), bb_loop.raw(), dec.raw()]);
    emit_inline(
        &mut b,
        OpCode::Branch,
        TERM,
        cond.raw(),
        bb_loop.raw(),
        bb_exit.raw(),
        TY_UNIT,
    );
    b.add_edge(bb_loop, bb_loop);
    b.add_edge(bb_loop, bb_exit);

    b.switch_to_block(bb_exit);
    emit_inline(&mut b, OpCode::Return, TERM, phi_ph.raw(), 0, 0, TY_UNIT);

    let mut arena = b.finish(1, 1);
    (
        arena.nodes[phi_ph.raw() as usize].a,
        arena.nodes[phi_ph.raw() as usize].b,
    ) = (off, len);
    push_i64_fn(&mut module, "countdown", 1, arena);

    let src = emit_single_crate_rust0(&module, &[]);
    assert_masterpiece(&src);
    assert_has(
        &src,
        &[
            "loop {\n        match __pc {",
            "match __prev_bb { 0u32 => p0,",
            ".checked_sub(1).ok_or(DomainError::ArithmeticOverflow)?",
        ],
    );
    assert_lacks(&src, &["let v0 = p0;"]);
}

#[test]
fn demand_driven_fused_checked_sum_emitted_only_for_slice_array_summation() {
    let (mut module, mut b) = (new_module("slice_sum_mod"), CfgBuilder::new());
    let entry = b.new_block();
    b.switch_to_block(entry);
    let arr = emit_inline(&mut b, OpCode::ArrayNew, PURE, 0, 0, 0, TY_I64);
    let elem = emit_inline(
        &mut b,
        OpCode::SliceGet,
        NodeFlags::EMPTY,
        arr.raw(),
        0,
        0,
        TY_I64,
    );
    let one = emit_i64(&mut b, 1);
    let sum = emit_inline(&mut b, OpCode::IAdd, PURE, elem.raw(), one.raw(), 0, TY_I64);
    emit_inline(&mut b, OpCode::Return, TERM, sum.raw(), 0, 0, TY_UNIT);
    push_i64_fn(&mut module, "sum_head", 0, b.finish(1, 1));

    let single = emit_single_crate_rust0(&module, &[]);
    assert_has(
        &single,
        &["pub fn fused_checked_sum(values: &[i64])", "try_fold(0i64,"],
    );
    assert_masterpiece(&single);

    let ws = emit_masterpiece_rust0(&module, &[]);
    assert_has(
        &ws.files["core_domain/src/lib.rs"],
        &["pub fn fused_checked_sum(values: &[i64])"],
    );
    assert_ws_masterpiece(&ws);
}

#[test]
fn domain_design_state_omitted_in_standalone_and_struct_assert_passes_audit() {
    let (mut module, mut b) = (new_module("payment_ledger"), CfgBuilder::new());
    let ledger_ty = TypeId(20);
    module.types.push(IrTypeInfo {
        id: ledger_ty,
        name: String::from("Ledger"),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 2,
        size_bytes: 16,
        align_bytes: 8,
    });
    module.type_fields.insert(
        ledger_ty.raw(),
        vec![
            (String::from("from_bal"), TY_I64),
            (String::from("to_bal"), TY_I64),
        ],
    );

    let entry = b.new_block();
    b.switch_to_block(entry);
    let (c100, c25, zero) = (
        emit_i64(&mut b, 100),
        emit_i64(&mut b, 25),
        emit_i64(&mut b, 0),
    );
    let ok_cond = emit_inline(
        &mut b,
        OpCode::ICmp,
        PURE,
        c25.raw(),
        zero.raw(),
        CmpPred::GeS.as_u32(),
        TY_BOOL,
    );
    emit_inline(
        &mut b,
        OpCode::Assert,
        NodeFlags::EMPTY,
        ok_cond.raw(),
        0,
        0,
        TY_UNIT,
    );
    let (off, len) = b.push_ext_operands(&[c100.raw(), c25.raw()]);
    let rec = b.emit(
        UpqNode::new(
            OpCode::StructNew,
            meta(OperandEnc::ExtSlice),
            PURE,
            off,
            len,
            0,
        ),
        ledger_ty,
        DebugSpan::DUMMY,
    );
    let proj = emit_inline(&mut b, OpCode::StructProj, PURE, rec.raw(), 1, 0, TY_I64);
    emit_inline(&mut b, OpCode::Return, TERM, proj.raw(), 0, 0, TY_UNIT);
    push_i64_fn(&mut module, "main", 0, b.finish(1, 1));
    module
        .fn_local_names
        .insert(1, BTreeMap::from([(rec.raw(), String::from("initial"))]));

    let single = emit_single_crate_rust0(&module, &[]);
    assert_masterpiece(&single);
    assert_has(
        &single,
        &[
            "pub struct Ledger {",
            "let initial = Ledger { from_bal: 100, to_bal: 25 };",
            "Ok(initial.to_bal)",
        ],
    );
    assert_lacks(&single, &["DomainDesignState"]);

    let ws = emit_masterpiece_rust0(&module, &[]);
    assert_has(
        &ws.files["core_domain/src/lib.rs"],
        &["pub struct DomainDesignState"],
    );
    assert_ws_masterpiece(&ws);
}
