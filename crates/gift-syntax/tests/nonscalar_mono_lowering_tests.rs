#![forbid(unsafe_code)]

use gift_ir::types::IrCompoundLayout;
use gift_ir::upq::OpCode;
use gift_syntax::lower::lower_source_file;
use gift_syntax::parse;

#[test]
fn payload_enum_slice_array_and_monomorphization_lower_cleanly() {
    let src = r#"
type Pair<A, B> {
    first: A
    second: B
}

type Expr =
    | Lit(Int)
    | Add { lhs: Int, rhs: Int }
    | Zero

fn id<T>(x: T) -> T {
    x
}

fn eval(e: Expr) -> Int {
    match e {
        Expr.Lit(v) -> v
        Expr.Add { lhs: l, rhs: r } -> l + r
        Expr.Zero -> 0
    }
}

fn main() -> Int {
    bind p = Pair { first: 10, second: 32 }
    bind arr = [1, 2, 3, 4]
    bind sub = slice(arr, 1, 3)
    bind a = Lit(id(p.first))
    bind b = Zero
    arr[0] = 5
    eval(a) + eval(b) + sub[0] + len(sub) + id(p.second)
}
"#;
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let lowered = lower_source_file("nonscalar_mono_test", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lower diags: {:?}",
        lowered.diagnostics
    );

    let m = &lowered.module;
    assert!(
        m.fn_sigs.iter().any(|s| s.name == "id<I64>"),
        "expected monomorphized `id<I64>`, got {:?}",
        m.fn_sigs.iter().map(|s| &s.name).collect::<Vec<_>>()
    );
    let pair_ty = m
        .types
        .iter()
        .find(|t| t.name == "Pair<I64, I64>")
        .expect("monomorphized Pair<I64, I64>");
    assert!(matches!(
        m.compound_layout_of(pair_ty.id),
        Some(IrCompoundLayout::Struct { .. })
    ));

    let expr_ty = m
        .types
        .iter()
        .find(|t| t.name == "Expr")
        .expect("Expr enum");
    assert!(matches!(
        m.compound_layout_of(expr_ty.id),
        Some(IrCompoundLayout::Enum { .. })
    ));

    let eval_arena = m.find_fn_by_name("eval").expect("eval fn");
    assert!(
        eval_arena
            .nodes
            .iter()
            .any(|n| n.opcode() == Some(OpCode::EnumTag)),
        "payload enum match must emit EnumTag"
    );
    assert!(
        eval_arena
            .nodes
            .iter()
            .any(|n| n.opcode() == Some(OpCode::EnumPayload)),
        "payload enum match must emit EnumPayload"
    );

    let main_arena = m.find_fn_by_name("main").expect("main fn");
    for expected_op in [
        OpCode::StructNew,
        OpCode::ArrayNew,
        OpCode::IndexAddr,
        OpCode::SliceNew,
        OpCode::EnumNew,
        OpCode::SliceSet,
        OpCode::SliceGet,
        OpCode::SliceLen,
        OpCode::StructProj,
    ] {
        assert!(
            main_arena
                .nodes
                .iter()
                .any(|n| n.opcode() == Some(expected_op)),
            "missing expected opcode {expected_op:?} in main"
        );
    }

    for arena in &m.functions {
        arena
            .validate_typed(m)
            .expect("semantic validation should succeed");
    }
}
