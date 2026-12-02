// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `parser`.

use super::*;

fn assert_ok_lossless(src: &str) -> ParseResult {
    let res = parse(src);
    assert!(
        res.is_ok(),
        "expected zero errors, got diags={:?} lex={:?}",
        res.diagnostics,
        res.lex_errors
    );
    assert_eq!(res.cst.text(), src);
    res
}
fn assert_diag_count(src: &str, code: DiagCode, expected: usize) {
    let res = parse(src);
    let actual = res
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .count();
    assert_eq!(
        actual, expected,
        "expected {expected} {code:?} errors: {:?}",
        res.diagnostics
    );
    assert_eq!(res.cst.text(), src);
}

#[test]
fn parses_spec_end_to_end_example_losslessly() {
    let res = assert_ok_lossless(
        "//! Order settlement module.\n\
             /// Order lifecycle state machine.\n\
             type OrderState = {\n  | #1 Pending\n  | #2 Paid(Decimal<2>)\n  | #3 : _\n} by Eq, Codec\n\n\
             port Ledger {\n  fn commit(s: OrderState) -> Outcome4\n}\n\n\
             unit Millis = Int by Eq\n\n\
             fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {\n\
               always chk: s != OrderState.Pending\n\
               within GasBudget(1000) {\n    cap.commit(s)\n  }\n}\n",
    );
    assert_eq!(res.cst.kind(), SyntaxKind::SourceFile);
}

#[test]
fn pratt_18_level_precedence_and_non_assoc_chain_assign() {
    assert_ok_lossless(
        "fn f(a: Int, b: Int) -> Int {\n\
               bind x = 0..10 |> sum ?? 42\n\
               bind y = -a.b(1, k: 2)[0]? + 3 * 4\n\
               bind z = |v: Int| v + 1\n\
               bind w = || 99\n\
               always p: a == b ==> a <= b\n\
               x + y + z(w())\n}\n",
    );
    assert_diag_count("fn bad() {\n  a = b = c\n}\n", DiagCode::ESynChainAssign, 1);
}

#[test]
fn break_no_block_and_expr_no_struct_disambiguation() {
    assert_ok_lossless(
        "fn loops(items: [Int], cond: Bool) -> Int? {\n\
               for x in items {\n    when cond {\n      break x\n    } else {\n      continue\n    }\n  }\n\
               for x in items {\n    when break {\n      x\n    }\n  }\n\
               match Status {\n    Status.Ok(v) when v > 0 -> v\n    _ -> decide \"handle remaining\"\n  }\n}\n",
    );
}

#[test]
fn loop_control_outside_for_emits_diagnostic() {
    assert_diag_count(
        "fn outside() {\n  break 1\n  continue\n}\n",
        DiagCode::ESynLoopCtrlOutside,
        2,
    );
}

#[test]
fn generic_shr_splitting_stays_lossless() {
    assert_ok_lossless(
        "type Nested = Map<Str, Vec<Option<Array<U8, 32>>>>\n\
             fn g(x: Int) -> Int = x.<Vec<Option<Int>>>()\n",
    );
}

#[test]
fn wildcard_import_rejected_and_lossless() {
    assert_diag_count(
        "bind std.io.*\nbind std.fmt.{ Display, * }\n",
        DiagCode::ESynWildcardImport,
        2,
    );
}

#[test]
fn adversarial_garbage_never_panics_or_loops_and_is_lossless() {
    for src in [
        "",
        "   \n\n  ",
        ")))))))",
        "{{{{{{{{",
        "fn (((( == == ==",
        "type = = = | # | # :",
        "bind a.b.c = = ! @ ; /* */ ?.",
        "match { when { for { within {",
        "\"unterminated { 1 + 2",
        "a = b = c = d = e",
        "x >> >> >>= >= <<<<",
    ] {
        assert_eq!(
            parse(src).cst.text(),
            src,
            "lossless roundtrip failed on: {src:?}"
        );
    }
}

#[test]
fn parses_multiline_binary_exprs_and_preserves_uncoded_ir_diagnostics() {
    assert_ok_lossless(
        "fn calc(a: Int, b: Int, c: Int) -> Bool {\n\
               bind x = a\n    + b\n    * c\n    - 1\n    / 2\n    % 3\n\
               bind y = x\n    & 7\n    | 8\n    ^ 1\n    << 2\n    >> 1\n\
               y\n    == 0\n}\n",
    );
    let broken = parse("fn broken( -> Int { }\n");
    assert!(!broken.diagnostics.is_empty());
    assert!(broken.diagnostics.iter().any(|d| d.code.is_none()));
    assert_eq!(broken.to_ir_diagnostics().len(), broken.diagnostics.len());
}
