// SPDX-License-Identifier: MPL-2.0
//! Integration regression tests for Round 2 Pure-Intent syntax, lowering, and formatting ergonomics.

use gift_ir::module::{BuiltinIntrinsic, TY_I64, TY_STR};
use gift_ir::upq::{OpCode, UpqFunctionArena};
use gift_syntax::cst::{CstNode, SyntaxKind};
use gift_syntax::fmt::{FormatConfig, format_source};
use gift_syntax::lower::lower_source_file;
use gift_syntax::parse;

fn has_cst_kind(node: &CstNode, target: SyntaxKind) -> bool {
    node.kind() == target || node.child_nodes().any(|c| has_cst_kind(c, target))
}

fn find_first_cst_kind(node: &CstNode, target: SyntaxKind) -> Option<&CstNode> {
    if node.kind() == target {
        return Some(node);
    }
    node.child_nodes()
        .find_map(|c| find_first_cst_kind(c, target))
}

fn has_opcode(arena: &UpqFunctionArena, op: OpCode) -> bool {
    arena.nodes.iter().any(|n| n.opcode() == Some(op))
}

fn calls_callee(arena: &UpqFunctionArena, callee_fn_def_id: u64) -> bool {
    let target = u32::try_from(callee_fn_def_id).unwrap_or(u32::MAX);
    arena
        .nodes
        .iter()
        .any(|n| n.opcode() == Some(OpCode::Call) && n.a == target)
}

#[test]
fn anonymous_and_named_contracts_parse_and_lower() {
    let src = "\
always amount > 0
keep balance >= 0
never x < 0
always pos: amount > 0

fn deposit(amount: I64, balance: I64) -> I64 {
    always amount > 0
    never balance < 0
    balance + amount
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );

    let lowered = lower_source_file("contracts_demo", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered.diagnostics
    );

    let contracts = &lowered.module.contracts;
    assert_eq!(contracts.len(), 6);

    assert_eq!(contracts[0].kind, "always");
    assert_eq!(contracts[0].name, None);
    assert_eq!(contracts[0].expr_src, "amount > 0");

    assert_eq!(contracts[1].kind, "keep");
    assert_eq!(contracts[1].name, None);
    assert_eq!(contracts[1].expr_src, "balance >= 0");

    assert_eq!(contracts[2].kind, "never");
    assert_eq!(contracts[2].name, None);
    assert_eq!(contracts[2].expr_src, "x < 0");

    assert_eq!(contracts[3].kind, "always");
    assert_eq!(contracts[3].name.as_deref(), Some("pos"));
    assert_eq!(contracts[3].expr_src, "amount > 0");

    assert_eq!(contracts[4].kind, "always");
    assert_eq!(contracts[4].name.as_deref(), Some("deposit"));
    assert_eq!(contracts[5].kind, "never");
    assert_eq!(contracts[5].name.as_deref(), Some("deposit"));

    let deposit = lowered
        .module
        .find_fn_by_name("deposit")
        .expect("deposit arena");
    assert!(deposit.validate());
    assert!(has_opcode(deposit, OpCode::Assert));
}

#[test]
fn record_spread_parses_formats_and_lowers_to_proj_and_new() {
    let src = "\
type Account {
    balance: I64,
    limit: I64,
}

fn debit(base: Account, amt: I64) -> Account {
    Account { ..base, balance: base.balance - amt }
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );
    assert!(has_cst_kind(&parsed.cst, SyntaxKind::StructExpr));

    let cfg = FormatConfig::default();
    let formatted = format_source(src, &cfg).expect("format_source should succeed");
    let formatted_twice = format_source(&formatted, &cfg).expect("format_source idempotence");
    assert_eq!(formatted, formatted_twice);
    assert!(
        formatted.contains("..base"),
        "expected `..base` without space, got:\n{formatted}"
    );
    assert!(
        !formatted.contains(".. base"),
        "unexpected extra space after `..`:\n{formatted}"
    );

    let lowered = lower_source_file("spread_demo", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered.diagnostics
    );

    let debit = lowered
        .module
        .find_fn_by_name("debit")
        .expect("debit arena");
    assert!(debit.validate());
    assert!(
        has_opcode(debit, OpCode::StructProj),
        "expected StructProj for carried-over spread field"
    );
    assert!(
        has_opcode(debit, OpCode::StructNew),
        "expected StructNew for spread record construction"
    );
}

#[test]
fn polymorphic_print_lowers_int_and_str_in_helper_and_main() {
    let src = "\
fn log_both(n: I64, msg: Str) -> Unit {
    print(n)
    print(msg)
}

fn main() -> Unit {
    print(42)
    print(\"hello\")
    log_both(7, \"ok\")
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );

    let lowered = lower_source_file("print_demo", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered.diagnostics
    );

    assert_eq!(
        BuiltinIntrinsic::resolve_print_for_ty(TY_I64.raw()),
        BuiltinIntrinsic::PrintI64
    );
    assert_eq!(
        BuiltinIntrinsic::resolve_print_for_ty(TY_STR.raw()),
        BuiltinIntrinsic::WriteStdout
    );

    let print_i64_sig = lowered
        .module
        .find_sig_by_name(BuiltinIntrinsic::PrintI64.symbol_name())
        .expect("__gift_print_i64 sig registered");
    let write_stdout_sig = lowered
        .module
        .find_sig_by_name(BuiltinIntrinsic::WriteStdout.symbol_name())
        .expect("__gift_write_stdout sig registered");

    let helper = lowered
        .module
        .find_fn_by_name("log_both")
        .expect("log_both arena");
    let main_fn = lowered.module.find_fn_by_name("main").expect("main arena");
    assert!(helper.validate());
    assert!(main_fn.validate());

    assert!(calls_callee(helper, print_i64_sig.fn_def_id));
    assert!(calls_callee(helper, write_stdout_sig.fn_def_id));
    assert!(calls_callee(main_fn, print_i64_sig.fn_def_id));
    assert!(calls_callee(main_fn, write_stdout_sig.fn_def_id));
}

#[test]
fn optional_fn_param_types_and_return_type_inference() {
    let src = "\
fn add(a, b) {
    a + b
}

fn greet() {
    \"hello\"
}

fn mixed(x, y: I64) {
    x + y
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );

    let lowered = lower_source_file("infer_demo", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered.diagnostics
    );

    let add_sig = lowered.module.find_sig_by_name("add").expect("add sig");
    assert_eq!(add_sig.param_types, vec![TY_I64, TY_I64]);
    assert_eq!(add_sig.ret_type, TY_I64);

    let greet_sig = lowered.module.find_sig_by_name("greet").expect("greet sig");
    assert!(greet_sig.param_types.is_empty());
    assert_eq!(greet_sig.ret_type, TY_STR);

    let mixed_sig = lowered.module.find_sig_by_name("mixed").expect("mixed sig");
    assert_eq!(mixed_sig.param_types, vec![TY_I64, TY_I64]);
    assert_eq!(mixed_sig.ret_type, TY_I64);

    for fn_name in ["add", "greet", "mixed"] {
        assert!(
            lowered
                .module
                .find_fn_by_name(fn_name)
                .expect("fn arena")
                .validate()
        );
    }
}

#[test]
fn unary_minus_parses_and_lowers_to_ineg() {
    let src = "\
fn neg_val(x: I64) -> I64 {
    bind a = -15
    a + -x
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );
    assert!(has_cst_kind(&parsed.cst, SyntaxKind::UnaryExpr));

    let lowered = lower_source_file("unary_demo", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered.diagnostics
    );

    let neg_fn = lowered
        .module
        .find_fn_by_name("neg_val")
        .expect("neg_val arena");
    assert!(neg_fn.validate());
    assert!(has_opcode(neg_fn, OpCode::INeg));
}

#[test]
fn lambda_and_pipe_precedence_parses_and_lowers() {
    let src = "\
fn g(n: I64) -> I64 {
    n * 2
}

fn pipe_lambda(x: I64) -> I64 {
    x |> |v| v + 1 |> g
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );

    // Outer PipeExpr should be `(x |> |v| v + 1) |> g`, so its LHS is itself a PipeExpr
    // containing the LambdaExpr rather than the lambda swallowing `|> g`.
    let outer_pipe =
        find_first_cst_kind(&parsed.cst, SyntaxKind::PipeExpr).expect("outer PipeExpr");
    let outer_children: Vec<&CstNode> = outer_pipe.child_nodes().collect();
    assert_eq!(outer_children.len(), 2);
    assert_eq!(outer_children[0].kind(), SyntaxKind::PipeExpr);
    assert_eq!(outer_children[1].kind(), SyntaxKind::PathExpr);
    assert!(has_cst_kind(outer_children[0], SyntaxKind::LambdaExpr));

    let lowered = lower_source_file("pipe_lambda_demo", &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered.diagnostics
    );
    for fn_name in ["g", "pipe_lambda"] {
        assert!(
            lowered
                .module
                .find_fn_by_name(fn_name)
                .expect("fn arena")
                .validate()
        );
    }
}

#[test]
fn format_source_preserves_left_arrow_and_triple_quoted_strings() {
    let src = "\
fn banner() -> Str {
    \"\"\"hello
world\"\"\"
}

fn sum_items(items: [I64]) -> I64 {
    bind acc = 0
    for x <- items {
        acc = acc + x
    }
    acc
}
";
    let cfg = FormatConfig::default();
    let formatted = format_source(src, &cfg).expect("format_source should succeed");
    let formatted_twice = format_source(&formatted, &cfg).expect("format_source idempotence");
    assert_eq!(formatted, formatted_twice);
    assert!(
        formatted.contains("<-"),
        "expected `<-` preserved:\n{formatted}"
    );
    assert!(
        formatted.contains("\"\"\"hello\nworld\"\"\""),
        "expected triple-quoted string preserved:\n{formatted}"
    );
}

#[test]
fn format_source_preserves_typed_lambdas_and_record_spread() {
    let src = "\
fn transform(base: State) -> State {
    bind f = |xs: [I64]| xs
    State { ..base, count: 1 }
}
";
    let cfg = FormatConfig::default();
    let formatted = format_source(src, &cfg).expect("format_source should succeed");
    let formatted_twice = format_source(&formatted, &cfg).expect("format_source idempotence");
    assert_eq!(formatted, formatted_twice);
    assert!(
        formatted.contains("|xs: [I64]|"),
        "expected typed lambda `|xs: [I64]|` preserved:\n{formatted}"
    );
    assert!(
        formatted.contains("..base"),
        "expected record spread `..base` preserved:\n{formatted}"
    );
    assert!(
        !formatted.contains(".. base"),
        "unexpected space in record spread:\n{formatted}"
    );
}

#[test]
fn leading_dot_variant_parses_cleanly() {
    let src = "\
type Status =
    | Pending
    | Active(I64)

fn default_status() -> Status {
    .Pending
}

fn unwrap_status(s: Status) -> I64 {
    match s {
        .Active(v) -> v
        .Pending -> 0
    }
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );
    assert_eq!(parsed.cst.text(), src);
}

#[test]
fn match_or_pattern_parses_cleanly() {
    let src = "\
type Color =
    | A
    | B
    | C

fn classify(c: Color) -> I64 {
    match c {
        A | B -> 1
        C -> 2
    }
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );
    assert!(has_cst_kind(&parsed.cst, SyntaxKind::MatchArm));
    assert_eq!(parsed.cst.text(), src);
}

#[test]
fn format_source_preserves_raw_strings_leading_dot_and_or_patterns() {
    let src = "\
fn raw_banner() -> Str {
    r#\"hello\"#
}

fn classify(x: State) -> I64 {
    bind s = .Pending
    match x {
        A | B -> 1
        .Active -> 2
    }
}
";
    let cfg = FormatConfig::default();
    let formatted = format_source(src, &cfg).expect("format_source should succeed");
    let formatted_twice = format_source(&formatted, &cfg).expect("format_source idempotence");
    assert_eq!(formatted, formatted_twice);
    assert!(
        formatted.contains(r##"r#"hello"#"##),
        "expected raw string `r#\"hello\"#` preserved:\n{formatted}"
    );
    assert!(
        formatted.contains(".Pending"),
        "expected leading-dot `.Pending` preserved:\n{formatted}"
    );
    assert!(
        formatted.contains(".Active"),
        "expected leading-dot `.Active` preserved:\n{formatted}"
    );
    assert!(
        formatted.contains("A | B"),
        "expected or-pattern `A | B` preserved:\n{formatted}"
    );
}

#[test]
fn struct_lowering_computes_nonzero_repr_layout_and_is_deterministic() {
    let src = "\
type OrderPacket {
    flag: Bool,
    amount: I64,
    tag: U8,
}

fn read_amount(p: OrderPacket) -> I64 {
    p.amount
}
";
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse errors: {:?}",
        parsed.diagnostics
    );

    let lowered_a = lower_source_file("layout_demo", &parsed.cst, src);
    let lowered_b = lower_source_file("layout_demo", &parsed.cst, src);
    assert!(
        lowered_a.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered_a.diagnostics
    );
    assert!(
        lowered_b.diagnostics.is_empty(),
        "lowering diagnostics: {:?}",
        lowered_b.diagnostics
    );

    let info_a = lowered_a
        .module
        .types
        .iter()
        .find(|t| t.name == "OrderPacket")
        .expect("OrderPacket IrTypeInfo");
    let info_b = lowered_b
        .module
        .types
        .iter()
        .find(|t| t.name == "OrderPacket")
        .expect("OrderPacket IrTypeInfo");

    assert!(info_a.size_bytes > 0, "expected non-zero size_bytes");
    assert!(info_a.align_bytes > 0, "expected non-zero align_bytes");
    assert_eq!(
        info_a.size_bytes % info_a.align_bytes,
        0,
        "size_bytes must be a multiple of align_bytes"
    );
    assert_eq!(info_a.field_count, 3);
    assert_eq!(info_a, info_b);
    assert_eq!(lowered_a.module.types, lowered_b.module.types);
}
