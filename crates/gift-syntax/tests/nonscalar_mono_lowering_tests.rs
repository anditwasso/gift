// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use gift_ir::diag::DiagCode;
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

#[test]
fn polymorphic_recursion_terminates_with_hb04_diagnostic() {
    let src = r#"
type Wrap<T> {
    val: T
}

fn poly<T>(x: T) -> Int {
    poly(Wrap { val: x })
}

fn main() -> Int {
    poly(1)
}
"#;
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let lowered = lower_source_file("poly_rec_hb04_test", &parsed.cst, src);
    assert!(
        lowered
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::ETypPolyRecursion),
        "expected HB-04 ETypPolyRecursion diagnostic, got {:?}",
        lowered.diagnostics
    );
    assert!(
        !lowered
            .diagnostics
            .iter()
            .any(|d| d.message.contains("unresolved call target")),
        "unexpected spurious unresolved-call diagnostic: {:?}",
        lowered.diagnostics
    );
    assert!(
        lowered.module.functions.len() <= 20,
        "monomorphization queue must terminate within MAX_MONO_DEPTH, got {} functions",
        lowered.module.functions.len()
    );
}

#[test]
fn nonscalar_compound_layouts_compute_real_sizes_and_offsets() {
    let src = r#"
type Pair16 {
    a: I64
    b: I64
}

type PayloadMsg =
    | Big { p: Pair16, tag_ext: I64 }
    | Empty

fn check_layouts(
    bytes: Array<U8, 4>,
    words: Slice<I32>,
    tup: (Pair16, I64),
    msg: PayloadMsg
) -> Int {
    len(bytes) + len(words)
}
"#;
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let lowered = lower_source_file("real_layout_test", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lower diags: {:?}",
        lowered.diagnostics
    );
    let m = &lowered.module;

    let bytes_ty = m
        .types
        .iter()
        .find(|t| t.name == "Array<U8, 4>")
        .expect("Array<U8, 4>");
    match m.compound_layout_of(bytes_ty.id) {
        Some(IrCompoundLayout::Array {
            elem_size_bytes,
            len,
            ..
        }) => {
            assert_eq!(elem_size_bytes, 1, "U8 array stride must be 1 byte");
            assert_eq!(len, Some(4));
        }
        other => panic!("expected Array layout for Array<U8, 4>, got {other:?}"),
    }

    let words_ty = m
        .types
        .iter()
        .find(|t| t.name == "Slice<I32>")
        .expect("Slice<I32>");
    match m.compound_layout_of(words_ty.id) {
        Some(IrCompoundLayout::Slice {
            elem_size_bytes, ..
        }) => {
            assert_eq!(elem_size_bytes, 4, "I32 slice stride must be 4 bytes");
        }
        other => panic!("expected Slice layout for Slice<I32>, got {other:?}"),
    }

    let tup_ty = m
        .types
        .iter()
        .find(|t| t.name == "Tuple<Pair16, I64>")
        .expect("Tuple<Pair16, I64>");
    match m.compound_layout_of(tup_ty.id) {
        Some(IrCompoundLayout::Struct {
            fields,
            size_bytes,
            align_bytes,
        }) => {
            assert_eq!(fields.len(), 2);
            assert_eq!(fields[0].byte_offset, 0);
            assert_eq!(fields[0].byte_size, 16);
            assert_eq!(fields[1].byte_offset, 16);
            assert_eq!(fields[1].byte_size, 8);
            assert_eq!(size_bytes, 24);
            assert_eq!(align_bytes, 8);
        }
        other => panic!("expected Struct layout for Tuple<Pair16, I64>, got {other:?}"),
    }

    let msg_ty = m
        .types
        .iter()
        .find(|t| t.name == "PayloadMsg")
        .expect("PayloadMsg enum");
    match m.compound_layout_of(msg_ty.id) {
        Some(IrCompoundLayout::Enum {
            variants,
            size_bytes,
            align_bytes,
        }) => {
            assert_eq!(size_bytes, 32, "8B tag + 16B Pair16 + 8B I64 = 32B");
            assert_eq!(align_bytes, 8);
            let big = variants
                .iter()
                .find(|v| v.name == "Big")
                .expect("Big variant");
            assert_eq!(big.payload_fields.len(), 2);
            assert_eq!(big.payload_fields[0].byte_offset, 8);
            assert_eq!(big.payload_fields[0].byte_size, 16);
            assert_eq!(big.payload_fields[1].byte_offset, 24);
            assert_eq!(big.payload_fields[1].byte_size, 8);
            assert_eq!(big.payload_size_bytes, 24);
        }
        other => panic!("expected Enum layout for PayloadMsg, got {other:?}"),
    }
}
