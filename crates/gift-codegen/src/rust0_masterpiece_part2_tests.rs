// SPDX-License-Identifier: MPL-2.0
use super::*;

pub(super) fn build_fib_module(
    mod_name: &str,
    cmp_pred: CmpPred,
    cmp_imm: u64,
    ext_second_call: bool,
    param_name: Option<&str>,
) -> (UpqModule, [NodeId; 3]) {
    let (mut module, mut b) = (new_module(mod_name), CfgBuilder::new());
    let (bb_entry, bb_base, bb_rec, bb_merge) =
        (b.new_block(), b.new_block(), b.new_block(), b.new_block());

    b.switch_to_block(bb_entry);
    let (n_param, cmp_c) = (
        emit_inline(&mut b, OpCode::Param, PURE, 0, 0, 0, TY_I64),
        emit_i64(&mut b, cmp_imm),
    );
    let cond = emit_inline(
        &mut b,
        OpCode::ICmp,
        PURE,
        n_param.raw(),
        cmp_c.raw(),
        cmp_pred.as_u32(),
        TY_BOOL,
    );
    emit_inline(
        &mut b,
        OpCode::Branch,
        TERM,
        cond.raw(),
        bb_base.raw(),
        bb_rec.raw(),
        TY_UNIT,
    );
    b.add_edge(bb_entry, bb_base);
    b.add_edge(bb_entry, bb_rec);

    b.switch_to_block(bb_base);
    emit_inline(&mut b, OpCode::Jump, TERM, bb_merge.raw(), 0, 0, TY_UNIT);
    b.add_edge(bb_base, bb_merge);

    b.switch_to_block(bb_rec);
    let (one, two) = (emit_i64(&mut b, 1), emit_i64(&mut b, 2));
    let n_minus_1 = emit_inline(
        &mut b,
        OpCode::ISub,
        PURE,
        n_param.raw(),
        one.raw(),
        0,
        TY_I64,
    );
    let call_1 = emit_inline(
        &mut b,
        OpCode::Call,
        NodeFlags::EMPTY,
        1,
        n_minus_1.raw(),
        NodeId::NONE.raw(),
        TY_I64,
    );
    let n_minus_2 = emit_inline(
        &mut b,
        OpCode::ISub,
        PURE,
        n_param.raw(),
        two.raw(),
        0,
        TY_I64,
    );
    let call_2 = if ext_second_call {
        emit_ext(
            &mut b,
            OpCode::Call,
            NodeFlags::EMPTY,
            1,
            &[n_minus_2.raw()],
            TY_I64,
        )
    } else {
        emit_inline(
            &mut b,
            OpCode::Call,
            NodeFlags::EMPTY,
            1,
            n_minus_2.raw(),
            NodeId::NONE.raw(),
            TY_I64,
        )
    };
    let rec_sum = emit_inline(
        &mut b,
        OpCode::IAdd,
        PURE,
        call_1.raw(),
        call_2.raw(),
        0,
        TY_I64,
    );
    emit_inline(&mut b, OpCode::Jump, TERM, bb_merge.raw(), 0, 0, TY_UNIT);
    b.add_edge(bb_rec, bb_merge);

    b.switch_to_block(bb_merge);
    let (off, len) =
        b.push_ext_operands(&[bb_base.raw(), n_param.raw(), bb_rec.raw(), rec_sum.raw()]);
    let phi_res = b.emit(
        UpqNode::new(OpCode::Phi, meta(OperandEnc::ExtSlice), PURE, off, len, 0),
        TY_I64,
        DebugSpan::DUMMY,
    );
    emit_inline(&mut b, OpCode::Return, TERM, phi_res.raw(), 0, 0, TY_UNIT);

    push_i64_fn(&mut module, "fib", 1, b.finish(1, 1));
    if let Some(p) = param_name {
        module.fn_param_names.insert(1, vec![String::from(p)]);
    }
    (module, [n_minus_1, n_minus_2, rec_sum])
}

#[test]
fn multiblock_cfg_with_icmp_branch_phi_and_recursive_call_passes_10000_bps_audit() {
    let (module, _) = build_fib_module("fib_recursive", CmpPred::LtS, 2, true, None);
    let src = emit_single_crate_rust0(&module, &[]);
    assert_masterpiece(&src);
    assert_has(
        &src,
        &[
            "if p0 < 2 {",
            "return Ok(p0);",
            "fib(p0.checked_sub(1).ok_or(DomainError::ArithmeticOverflow)?)?",
            "fib(p0.checked_sub(2).ok_or(DomainError::ArithmeticOverflow)?)?",
            ".checked_add(",
        ],
    );
    assert_lacks(
        &src,
        &[
            "match __pc",
            "let v0 = p0;",
            ": i64 =",
            "DomainDesignState",
            "fused_checked_sum",
        ],
    );

    let ws = emit_masterpiece_rust0(&module, &[]);
    assert_ws_masterpiece(&ws);
    assert_has(
        &ws.files["core_domain/src/lib.rs"],
        &[
            "pub struct DomainDesignState",
            "pub fn main_entry()",
            "if p0 < 2 {",
        ],
    );
    assert_lacks(
        &ws.files["core_domain/src/lib.rs"],
        &["match __pc", "fused_checked_sum"],
    );
}

#[test]
fn structured_if_else_uses_human_param_names_and_proof_erased_wrapping_sub() {
    let (module, [n_minus_1, n_minus_2, rec_sum]) =
        build_fib_module("fib_proof_erased", CmpPred::LeS, 1, false, Some("n"));
    let certs = vec![
        cert(n_minus_1, 0, 91, "W2-FIB-SUB1"),
        cert(n_minus_2, 0, 90, "W2-FIB-SUB2"),
        cert(rec_sum, 0, 7_540_113_804_746_346_429, "W2-FIB-ADD"),
    ];

    let erased = emit_single_crate_rust0(&module, &certs);
    assert_has(
        &erased,
        &[
            "pub fn fib(n: i64) -> Result<i64, DomainError> {",
            "if n <= 1 {",
            "return Ok(n);",
            "fib(n.wrapping_sub(1) /* proof_cert: W2-FIB-SUB1 */)?",
            "fib(n.wrapping_sub(2) /* proof_cert: W2-FIB-SUB2 */)?",
            "fib_val",
            ".wrapping_add(",
            "/* proof_cert: W2-FIB-ADD */)",
        ],
    );
    assert_lacks(
        &erased,
        &[
            "checked_sub",
            "checked_add",
            "p0",
            "match __pc",
            ": i64 =",
            "1i64",
            "2i64",
        ],
    );
    assert_masterpiece(&erased);

    let checked = emit_single_crate_rust0(&module, &[]);
    assert_has(
        &checked,
        &[
            "pub fn fib(n: i64) -> Result<i64, DomainError> {",
            "fib(n.checked_sub(1).ok_or(DomainError::ArithmeticOverflow)?)?",
            "fib(n.checked_sub(2).ok_or(DomainError::ArithmeticOverflow)?)?",
        ],
    );
    assert_lacks(&checked, &["p0", ": i64 =", "1i64", "2i64"]);
    assert_masterpiece(&checked);

    for kw in [
        "type", "match", "loop", "ref", "mut", "fn", "in", "mod", "self", "Self",
    ] {
        let s = sanitize_param_ident(kw, 0);
        assert!(!RUST_2024_KEYWORDS.contains(&s.as_str()) && s.ends_with("_param"));
    }
    assert_eq!(
        (
            sanitize_param_ident("maxCount", 0).as_str(),
            sanitize_param_ident("", 2).as_str()
        ),
        ("max_count", "p2")
    );
}
