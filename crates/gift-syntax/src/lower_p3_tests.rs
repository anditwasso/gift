// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 3) for `lower`.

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
fn lowers_struct_shorthand_top_bind_for_break_and_extended_exprs() {
    let src = concat!(
        "bind std.io\n",
        "bind LIMIT: Int = 42\n",
        "type Point { x: Int, y: Int }\n",
        "fn id(v: Int) -> Int = v\n",
        "fn demo(x: Int, y: Int) -> Int {\n",
        "  bind pt = Point { x, y }\n",
        "  bind r = 0..10\n",
        "  bind f = |z: Int| z + 1\n",
        "  bind c = x ?? LIMIT\n",
        "  bind t = id.<Int>(c)?\n",
        "  bind found = for i in 0..LIMIT {\n",
        "    i += 1\n",
        "    when i == 5 { break i }\n",
        "  }\n",
        "  pt.x + found + t\n",
        "}\n",
    );
    let (_, lowered) = parse_lower_ok("extended", src);
    for arena in &lowered.module.functions {
        assert!(
            arena.validate(),
            "fn_def_id={} failed validate",
            arena.fn_def_id
        );
    }
    let demo = lowered.module.find_fn_by_name("demo").expect("demo");
    assert!(has_op(demo, OpCode::StructNew));
    assert!(has_op(demo, OpCode::TupleNew));
    assert!(has_op(demo, OpCode::Phi));
    assert!(!demo.ext_operands.contains(&NodeId::NONE.raw()));
    assert!(
        lowered
            .module
            .fn_sigs
            .iter()
            .any(|s| s.name.starts_with("__lambda_"))
    );
}

#[test]
fn lowers_multi_width_scalar_types_without_collapsing_to_i64() {
    let src = concat!(
        "fn all_scalars(\n",
        "  a: U8, b: U16, c: U32, d: U64, e: U128,\n",
        "  f: I8, g: I16, h: I32, i: I64, j: I128,\n",
        "  k: F32, l: F64, m: Bool, n: Str\n",
        ") -> F32 {\n",
        "  bind q = a / a\n",
        "  bind s = c >> 1\n",
        "  bind neg_k = -k\n",
        "  when k < neg_k { neg_k + k } else { k }\n",
        "}\n",
    );
    let (_, lowered) = parse_lower_ok("multi_width", src);
    let m = &lowered.module;
    let sig = m
        .find_sig_by_name("all_scalars")
        .expect("all_scalars signature");
    assert_eq!(sig.param_types.len(), 14);

    // Every scalar parameter must resolve to a distinct TypeId with exact size/align.
    let expected: [(&str, u32, u32, bool); 14] = [
        ("U8", 1, 1, true),
        ("U16", 2, 2, true),
        ("U32", 4, 4, true),
        ("U64", 8, 8, true),
        ("U128", 16, 16, true),
        ("I8", 1, 1, true),
        ("I16", 2, 2, true),
        ("I32", 4, 4, true),
        ("I64", 8, 8, true),
        ("I128", 16, 16, true),
        ("F32", 4, 4, true),
        ("F64", 8, 8, true),
        ("Bool", 1, 1, true),
        ("Str", 16, 8, false),
    ];
    let mut seen_ids = std::collections::HashSet::new();
    for (&ty_id, &(name, size, align, is_copy)) in sig.param_types.iter().zip(expected.iter()) {
        assert!(
            seen_ids.insert(ty_id),
            "scalar `{name}` collapsed onto an already-used TypeId {ty_id:?}"
        );
        let info = m
            .types
            .iter()
            .find(|t| t.id == ty_id)
            .expect("interned IrTypeInfo");
        assert_eq!(
            (
                info.name.as_str(),
                info.size_bytes,
                info.align_bytes,
                info.is_copy
            ),
            (name, size, align, is_copy)
        );
    }
    assert_eq!(sig.ret_type, sig.param_types[10], "return type must be F32");

    let arena = m.find_fn_by_name("all_scalars").expect("all_scalars arena");
    assert!(arena.validate());
    assert!(has_op(arena, OpCode::IDivU), "U8 division must emit IDivU");
    assert!(has_op(arena, OpCode::ShrU), "U32 shift must emit ShrU");
    assert!(has_op(arena, OpCode::FNeg), "F32 negation must emit FNeg");
    assert!(has_op(arena, OpCode::FCmp), "F32 compare must emit FCmp");
    assert!(has_op(arena, OpCode::FAdd), "F32 addition must emit FAdd");

    // Lowercase surface scalar aliases map to the exact same canonical TypeIds.
    let mut ml = ModuleLowerer::new("alias_check", "");
    for (upper, lower) in [
        ("U8", "u8"),
        ("U16", "u16"),
        ("U32", "u32"),
        ("U64", "u64"),
        ("U128", "u128"),
        ("I8", "i8"),
        ("I16", "i16"),
        ("I32", "i32"),
        ("I64", "i64"),
        ("I128", "i128"),
        ("F32", "f32"),
        ("F64", "f64"),
        ("Bool", "bool"),
        ("Str", "str"),
    ] {
        assert_eq!(
            ml.resolve_type_name(lower),
            ml.resolve_type_name(upper),
            "lowercase alias `{lower}` must match `{upper}`"
        );
    }
}
