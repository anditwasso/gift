// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 1) for `lower`.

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
fn lowers_multi_function_arithmetic_when_else_and_contracts() {
    let src = concat!(
        "type Point { x: Int, y: Int }\n",
        "type Status = {\n  | #1 Ok\n  | #2 Err(Int)\n}\n",
        "port Console {\n  fn write(v: Int)\n}\n",
        "always global_ok: 1 < 2\n",
        "fn clamp_pos(x: Int) -> Int {\n",
        "  keep non_neg: x >= -1000\n",
        "  never overflow_guard: x > 1000000\n",
        "  when x < 0 { -x } else when x == 0 { 1 } else { x * 2 + 1 }\n",
        "}\n",
        "fn add(a: Int, b: Int) -> Int = a + b\n",
        "fn main() -> Int {\n",
        "  bind v = add(clamp_pos(-5), 10)\n",
        "  bind flag = v > 10 && !false || false\n",
        "  bind res = when flag { v - 3 } else { 0 }\n",
        "  print_i64(res)\n  res\n}\n",
    );
    let (_, lowered) = parse_lower_ok("demo", src);
    let m = &lowered.module;
    assert_eq!(m.name, "demo");
    for (name, fc) in [("Point", 2), ("Status", 2)] {
        assert!(
            m.types
                .iter()
                .any(|t| t.name == name && t.field_count == fc)
        );
    }
    assert!(m.effect_names.iter().any(|e| e == "Console"));

    assert_eq!(m.contracts.len(), 3);
    assert_eq!(m.contracts[0].kind, "always");
    assert_eq!(m.contracts[0].name.as_deref(), Some("global_ok"));
    assert_eq!(m.contracts[1].kind, "keep");
    assert_eq!(m.contracts[2].kind, "never");

    assert_eq!(m.functions.len(), 3);
    assert!(m.find_sig_by_name("__gift_print_i64").is_some());
    assert!(m.entry_fn_id.is_some());
    for arena in &m.functions {
        assert!(
            arena.validate(),
            "fn_def_id={} failed validation",
            arena.fn_def_id
        );
    }

    let clamp_arena = m.find_fn_by_name("clamp_pos").expect("clamp_pos present");
    assert!(clamp_arena.block_count() >= 5);
    for op in [OpCode::Branch, OpCode::Phi, OpCode::Assert, OpCode::Return] {
        assert!(has_op(clamp_arena, op));
    }

    let add_arena = m.find_fn_by_name("add").expect("add present");
    assert!(has_op(add_arena, OpCode::IAdd) && has_op(add_arena, OpCode::Return));

    let main_arena = m.find_fn_by_name("main").expect("main present");
    let call_count = main_arena
        .nodes
        .iter()
        .filter(|n| n.opcode() == Some(OpCode::Call))
        .count();
    assert_eq!(call_count, 3, "expected calls to clamp_pos, add, print_i64");
}

#[test]
fn lowers_for_loop_and_is_resilient_on_partial_syntax() {
    let src =
        "fn sum_to(n: Int) -> Int {\n  bind acc = 0\n  for i in 0..n { acc += i }\n  acc\n}\n";
    let (_, lowered) = parse_lower_ok("loops", src);
    let arena = lowered.module.find_fn_by_name("sum_to").expect("sum_to");
    assert!(arena.validate() && arena.block_count() >= 5);
    for op in [OpCode::StackSlot, OpCode::Branch, OpCode::Jump] {
        assert!(has_op(arena, op));
    }

    let broken = "fn broken(a: Int) -> Int {\n  bind x =\n  when a < {\n}\n";
    let parsed_broken = parse(broken);
    let lowered_broken = lower_source_file("broken", &parsed_broken.cst, broken);
    for f in &lowered_broken.module.functions {
        assert!(f.validate());
    }
}

#[test]
fn preserves_fn_param_names_for_fib_and_transfer() {
    let src = concat!(
        "type Ledger { from_bal: I64, to_bal: I64 }\n",
        "fn fib(n: I64) -> I64 { when n <= 1 { n } else { fib(n - 1) + fib(n - 2) } }\n",
        "fn transfer(ledger: Ledger, amount: I64) -> I64 { amount }\n",
    );
    let (_, lowered) = parse_lower_ok("param_names", src);
    let m = &lowered.module;

    let fib_id = m.find_sig_by_name("fib").expect("fib present").fn_def_id;
    assert_eq!(
        m.fn_param_names.get(&fib_id),
        Some(&vec![String::from("n")])
    );
    assert_eq!(m.param_name(fib_id, 0), Some("n"));
    assert_eq!(m.param_name(fib_id, 1), None);

    let transfer_id = m
        .find_sig_by_name("transfer")
        .expect("transfer present")
        .fn_def_id;
    assert_eq!(
        m.fn_param_names.get(&transfer_id),
        Some(&vec![String::from("ledger"), String::from("amount")])
    );
    assert_eq!(m.param_name(transfer_id, 0), Some("ledger"));
    assert_eq!(m.param_name(transfer_id, 1), Some("amount"));
    assert_eq!(m.param_name(transfer_id, 2), None);
}

#[test]
fn lowers_untagged_record_fields_with_deterministic_wire_tags() {
    let src = concat!(
        "type Point { x: I64, y: I64 }\n",
        "type Ledger { from_bal: I64, to_bal: I64 }\n",
        "type Mixed { #2 second: I64, first: I64, third: I64 }\n",
    );
    let (parsed, lowered) = parse_lower_ok("records", src);
    let m = &lowered.module;
    for (name, fields) in [("Point", 2), ("Ledger", 2), ("Mixed", 3)] {
        assert!(
            m.types
                .iter()
                .any(|t| t.name == name && t.field_count == fields)
        );
    }

    let bodies: Vec<&CstNode> = children_of_kind(&parsed.cst, SyntaxKind::TypeDecl)
        .filter_map(|td| child_of_kind(td, SyntaxKind::RecordBody))
        .collect();
    let expected: &[(&[(&str, u32)], usize)] = &[
        (&[("x", 1), ("y", 2)], 2),
        (&[("from_bal", 1), ("to_bal", 2)], 2),
        (&[("second", 2), ("first", 1), ("third", 3)], 3),
    ];
    for (body, &(pairs, exp_count)) in bodies.into_iter().zip(expected) {
        let (count, tags) = synthesize_record_wire_tags(body).expect("wire tags");
        assert_eq!(count, exp_count);
        for &(field, tag) in pairs {
            assert_eq!(tags.get(field), Some(&tag));
        }
    }
}
