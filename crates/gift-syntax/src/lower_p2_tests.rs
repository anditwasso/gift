// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `lower`.

use super::*;
use crate::parser::{ParseResult, parse};

fn parse_lower_ok(name: &str, src: &str) -> (ParseResult, LowerResult) {
    let parsed = parse(src);
    assert!(
        parsed.is_ok(),
        "parse errors: {:?} {:?}",
        parsed.diagnostics,
        parsed.lex_errors
    );
    let lowered = lower_source_file(name, &parsed.cst, src);
    assert!(
        lowered.is_ok(),
        "lowering diagnostics: {:?}",
        lowered.diagnostics
    );
    (parsed, lowered)
}

fn has_op(arena: &UpqFunctionArena, op: OpCode) -> bool {
    arena.nodes.iter().any(|n| n.opcode() == Some(op))
}

#[test]
fn lowers_match_expr_with_variants_guards_bindings_and_phi() {
    let src = concat!(
        "type Color = { | Red | Green | Blue }\n",
        "fn color_code(c: Color) -> Int {\n",
        "  match c {\n",
        "    Red -> 10\n",
        "    Green -> 20\n",
        "    Blue -> 30\n",
        "    other when other == 99 -> other + 1\n",
        "    _ -> 0\n",
        "  }\n",
        "}\n",
        "fn pick_blue() -> Color { Blue }\n",
    );
    let (_, lowered) = parse_lower_ok("match_test", src);
    let cc = lowered
        .module
        .find_fn_by_name("color_code")
        .expect("color_code");
    assert!(cc.validate());
    assert!(has_op(cc, OpCode::Branch));
    assert!(has_op(cc, OpCode::Phi));
    assert!(cc.block_count() >= 6);

    let pb = lowered
        .module
        .find_fn_by_name("pick_blue")
        .expect("pick_blue");
    assert!(pb.validate());
    assert!(
        pb.nodes
            .iter()
            .any(|n| n.opcode() == Some(OpCode::ConstInt) && n.imm64() == Some(2))
    );
}

#[test]
fn lowers_all_compound_assign_ops_float_and_undeclared_diag() {
    let src = concat!(
        "fn ops(a: Int, f: F64) -> Int {\n",
        "  bind x = a\n",
        "  x += 1\n  x -= 2\n  x *= 3\n  x /= 2\n  x %= 5\n",
        "  x &= 7\n  x |= 8\n  x ^= 1\n  x <<= 2\n  x >>= 1\n",
        "  bind y: F64 = f\n",
        "  y += 1.5\n  y -= 0.5\n  y *= 2.0\n  y /= 4.0\n",
        "  x\n",
        "}\n",
    );
    let (_, lowered) = parse_lower_ok("compound_ops", src);
    let arena = lowered.module.find_fn_by_name("ops").expect("ops");
    assert!(arena.validate());
    for op in [
        OpCode::IAdd,
        OpCode::ISub,
        OpCode::IMul,
        OpCode::IDivS,
        OpCode::IRemS,
        OpCode::BitAnd,
        OpCode::BitOr,
        OpCode::BitXor,
        OpCode::Shl,
        OpCode::ShrS,
        OpCode::FAdd,
        OpCode::FSub,
        OpCode::FMul,
        OpCode::FDiv,
    ] {
        assert!(has_op(arena, op), "missing expected opcode {op:?}");
    }

    let bad = "fn bad() -> Unit { undeclared += 1 }\n";
    let parsed = parse(bad);
    let lowered_bad = lower_source_file("bad_assign", &parsed.cst, bad);
    assert!(lowered_bad.has_errors());
}
