// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `fmt`.

use super::*;

fn cfg_w(max_width: usize) -> FormatConfig {
    FormatConfig {
        max_width,
        indent_width: 2,
    }
}

fn verify(src: &str, cfg: &FormatConfig) -> FormatVerification {
    let ver = verify_triple_gate(src, cfg)
        .unwrap_or_else(|e| panic!("triple gate failed at width {}: {e}", cfg.max_width));
    assert!(ver.valid_output && ver.idempotent && ver.token_stream_equivalent);
    ver
}

#[test]
fn doc_ir_will_break_propagation() {
    let flat = Doc::group(Doc::concat(vec![
        Doc::text("a"),
        Doc::line(),
        Doc::text("b"),
    ]));
    assert!(!flat.will_break());
    assert_eq!(flat.render(&FormatConfig::default()), "a b");

    let with_comment = Doc::group(Doc::indent(
        2,
        Doc::group(Doc::concat(vec![
            Doc::text("a"),
            Doc::text(" // keep me safe"),
            Doc::hard_line(),
            Doc::text("b"),
        ])),
    ));
    assert!(with_comment.will_break());
    assert_eq!(with_comment.render(&cfg_w(200)), "a // keep me safe\n  b");
}

#[test]
fn doc_ir_wraps_at_max_width() {
    let doc = Doc::group(Doc::concat(vec![
        Doc::text("call("),
        Doc::indent(
            2,
            Doc::concat(vec![
                Doc::soft_line(),
                Doc::text("alpha,"),
                Doc::line(),
                Doc::text("beta,"),
                Doc::line(),
                Doc::text("gamma"),
            ]),
        ),
        Doc::soft_line(),
        Doc::text(")"),
    ]));
    assert_eq!(doc.render(&cfg_w(80)), "call(alpha, beta, gamma)");
    assert_eq!(
        doc.render(&cfg_w(15)),
        "call(\n  alpha,\n  beta,\n  gamma\n)"
    );
}

#[test]
fn formats_spec_example_canonically_and_passes_triple_gate() {
    let messy = concat!(
        "type   OrderState={|#1 Pending|#2 Paid(Decimal<2>)|#3 _}\n",
        "fn   settle( s:OrderState , cap : Ledger )->Outcome4   by  Ledger {\n",
        "    always chk:s!=OrderState.Pending\n  within GasBudget( 1000 ){cap.commit(s)}\n}\n",
    );
    let ver = verify(messy, &FormatConfig::default());
    assert_eq!(ver.comment_count, 0);
    assert_eq!(
        ver.formatted,
        concat!(
            "type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }\n\n",
            "fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {\n",
            "  always chk: s != OrderState.Pending\n  within GasBudget(1000) {\n    cap.commit(s)\n  }\n}\n",
        )
    );
}

#[test]
fn preserves_all_three_comment_kinds_and_prevents_swallowing() {
    let src = concat!(
        "//! Module doc for ledger settlement\n//! Second module doc line\n",
        "/// Settles an order cleanly\nfn settle(\n  s: OrderState, // trailing comment inside params\n  cap: Ledger\n",
        ") -> Outcome4 by Ledger {\n  // leading comment inside block\n",
        "  always chk: s != OrderState.Pending // inline invariant note\n",
        "  cap.commit(s)\n  // dangling comment at end of block\n}\n// dangling file comment\n",
    );
    let ver = verify(src, &cfg_w(120));
    assert_eq!(ver.comment_count, 8);
    for needle in [
        "s: OrderState, // trailing comment inside params\n",
        "//! Module doc for ledger settlement\n//! Second module doc line\n\n/// Settles an order cleanly\n",
        "// dangling comment at end of block\n}",
    ] {
        assert!(ver.formatted.contains(needle));
    }
    assert!(ver.formatted.ends_with("// dangling file comment\n"));
}

#[test]
fn wraps_long_params_and_pipelines_at_max_width_idempotently() {
    let src = concat!(
        "bind std.ledger.{AccountId, Outcome4}\nbind std.math.Decimal\n",
        "fn transfer(from: AccountId, to: AccountId, amount: Decimal<2>, memo: String) -> Outcome4 by Ledger {\n",
        "  always positive: amount > 0\n",
        "  bind res = from |> validate_account |> debit(amount)? |> credit(to, amount)?\n  res\n}\n",
    );
    let ver = verify(src, &cfg_w(52));
    for needle in [
        "fn transfer(\n  from: AccountId,\n",
        "\n    |> validate_account\n",
        "bind std.ledger.{AccountId, Outcome4}\nbind std.math.Decimal\n\nfn transfer",
    ] {
        assert!(ver.formatted.contains(needle));
    }
}

#[test]
fn rejects_forbidden_surface_debt_and_cr() {
    let cfg = FormatConfig::default();
    let cases: &[(&str, fn(&FormatError) -> bool)] = &[
        ("bind x = 1;\n", |e| {
            matches!(e, FormatError::ForbiddenSemicolon { .. })
        }),
        ("bind x = 1\r\n", |e| {
            matches!(e, FormatError::CarriageReturn { .. })
        }),
        ("@inline fn f() {}\n", |e| {
            matches!(e, FormatError::ForbiddenAt { .. })
        }),
        ("/* block */ fn f() {}\n", |e| {
            matches!(e, FormatError::ForbiddenBlockComment { .. })
        }),
        ("bind x = a?.b\n", |e| {
            matches!(e, FormatError::ForbiddenOptChain { .. })
        }),
        ("bind __secret = 1\n", |e| {
            matches!(e, FormatError::DoubleUnderscoreIdent { .. })
        }),
        ("bind x = \u{202E}1\n", |e| {
            matches!(e, FormatError::BidiControl { .. })
        }),
        ("fn f(x: Int {\n", |e| {
            matches!(e, FormatError::UnbalancedDelimiter { .. })
        }),
    ];
    for (src, pred) in cases {
        let err = format_source(src, &cfg).expect_err("forbidden syntax must fail");
        assert!(pred(&err), "unexpected error for {src:?}: {err}");
    }
}

#[test]
fn handles_lambdas_unary_minus_ranges_units_and_strings() {
    let src = concat!(
        "fn demo(xs: [Int]) -> Int {\n  bind neg = -42\n  bind delay = 50ms\n",
        "  bind msg = \"total=\\{xs.len()}\"\n  bind r = 0..10 |> map(|x| x + 1)\n",
        "  bind z = run(|| -1)\n  when neg < 0 {\n    neg\n  } else {\n    0\n  }\n}\n",
    );
    let ver = verify(src, &FormatConfig::default());
    for needle in [
        "bind neg = -42",
        "bind delay = 50ms",
        "bind msg = \"total=\\{xs.len()}\"",
        "0..10 |> map(|x| x + 1)",
        "run(|| -1)",
        "} else {",
    ] {
        assert!(ver.formatted.contains(needle), "missing {needle:?}");
    }
}

#[test]
fn empty_and_whitespace_only_inputs() {
    let cfg = FormatConfig::default();
    assert_eq!(format_source("", &cfg).unwrap(), "");
    assert_eq!(format_source("   \n\n  \t \n", &cfg).unwrap(), "");
    let ver = verify("  \n", &cfg);
    assert_eq!(
        (
            ver.formatted.as_str(),
            ver.code_token_count,
            ver.comment_count
        ),
        ("", 0, 0)
    );
}

#[test]
fn sum_type_wraps_on_width_and_comment_will_break() {
    let src = "type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }\n";
    assert_eq!(
        verify(src, &cfg_w(35)).formatted,
        "type OrderState = {\n  | #1 Pending\n  | #2 Paid(Decimal<2>)\n  | #3 _\n}\n"
    );
    let commented = "type OrderState = { | #1 Pending // initial\n | #2 Paid(Decimal<2>) }\n";
    assert!(
        verify(commented, &cfg_w(200))
            .formatted
            .contains("| #1 Pending // initial\n  | #2 Paid(Decimal<2>)")
    );
}

#[test]
fn ports_units_matches_loops_and_nested_generics_idempotent_across_widths() {
    let src = concat!(
        "//! Core domain module\nbind std.io.{Read, Write}\n\n",
        "unit Usd = Decimal<2> by Eq, Ord\n\nport Ledger {\n  /// Commits a settled order\n",
        "  fn commit(order: Option<Option<OrderState>>) -> Outcome4\n}\n\n",
        "fn process(items: [Int], limit: Int) -> Int? {\n",
        "  keep bounded: limit >= 0\n  never negative: limit < 0\n",
        "  check sanity: limit >= 0 ==> true\n  for item in items {\n",
        "    when item > limit {\n      break item\n    } else {\n      continue\n    }\n  }\n}\n\n",
        "fn classify(x: Int) -> String {\n  match x {\n    0 -> \"zero\"\n    _ -> decide \"handle nonzero\"\n  }\n}\n",
    );
    for width in [28, 40, 60, 80, 100, 140] {
        assert!(
            verify(src, &cfg_w(width))
                .formatted
                .contains("Option<Option<OrderState>>")
        );
    }
}

#[test]
fn formats_scientific_notation_and_v1_interpolated_multiline_strings() {
    let src = concat!(
        "fn demo(name: String) -> String {\n  bind a = 2.5e-3 + 1E+10 + 1e5\n",
        "  bind s = \"hello {name} and \\{literal}\"\n  bind m = \"line one\nline two\"\n  s\n}\n",
    );
    let formatted = format_source(src, &FormatConfig::default()).expect("should format cleanly");
    for needle in [
        "2.5e-3 + 1E+10 + 1e5",
        "\"hello {name} and \\{literal}\"",
        "\"line one\nline two\"",
    ] {
        assert!(formatted.contains(needle), "got: {formatted}");
    }
    assert_eq!(
        format_source(&formatted, &FormatConfig::default()).expect("idempotent"),
        formatted
    );
}
