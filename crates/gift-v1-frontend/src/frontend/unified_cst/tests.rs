//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::diagnostic_catalog_ssot::{
    ERR_E_EFF_CORE_M0_IMPURE, ERR_E_SYN_CHAINED_COMPARISON, ERR_E_SYN_DUP_FIELD,
    ERR_E_SYN_LEGACY_IF, ERR_E_SYN_LEGACY_LET, ERR_E_SYN_LEGACY_PRINTLN, ERR_E_SYN_LEGACY_RETURN,
    ERR_E_SYN_LEGACY_VAR, ERR_E_SYN_LEGACY_WHILE, ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
    ERR_E_SYN_MAX_DEPTH, ERR_E_SYN_TRAILING_CLOSURE_FORBIDDEN, ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
    ERR_E_W2_ASYNC, ERR_E_W2_LIFETIME,
};

const ERR_E_SYN_INCOMPLETE_LEADING_DOT_VARIANT: &str = "E-SYN-INCOMPLETE-LEADING-DOT-VARIANT";
const ERR_E_SYN_INCOMPLETE_MEMBER_ACCESS: &str = "E-SYN-INCOMPLETE-MEMBER-ACCESS";
const ERR_E_SYN_P1_FORBIDDEN_ASYNC_AWAIT: &str = "E-SYN-P1-FORBIDDEN-ASYNC-AWAIT";
const ERR_E_SYN_P1_FORBIDDEN_ATTR: &str = "E-SYN-P1-FORBIDDEN-ATTR";
const ERR_E_SYN_P1_FORBIDDEN_BLOCK_COMMENT: &str = "E-SYN-P1-FORBIDDEN-BLOCK-COMMENT";
const ERR_E_SYN_P1_FORBIDDEN_LEGACY_DECL: &str = "E-SYN-P1-FORBIDDEN-LEGACY-DECL";
const ERR_E_SYN_P1_FORBIDDEN_LIFETIME: &str = "E-SYN-P1-FORBIDDEN-LIFETIME";
const ERR_E_SYN_P1_FORBIDDEN_OPT_CHAIN: &str = "E-SYN-P1-FORBIDDEN-OPT-CHAIN";
const ERR_E_SYN_P1_FORBIDDEN_SEMICOLON: &str = "E-SYN-P1-FORBIDDEN-SEMICOLON";
const ERR_E_SYN_P1_FORBIDDEN_TURBOFISH: &str = "E-SYN-P1-FORBIDDEN-TURBOFISH";
const ERR_E_SYN_PATTERN_REST_NOT_TRAILING: &str = "E-SYN-PATTERN-REST-NOT-TRAILING";

#[cfg(test)]
mod p1_zero_overload_surface_tests {
    use super::validate_p1_zero_overload_surface;
    use super::*;

    #[test]
    fn accepts_clean_p1_zero_overload_program() {
        let src = r#"
// Valid ADR-072 / ADR-073 P-1 source (symbols inside strings and comments must not trigger false positives)
// ; @ /* ?. pub use entity struct
bind std.decimal.HalfEven

unit USD
type Point(x: Int, y: Int)

fn move_x(p: Point, dx: Int) -> Point {
    bind next = p.x + dx
    when next >= 0 {
        Point(x: next, y: p.y)
    } else {
        decide("todo; @tag /* block */ ?.chain \"escaped\"")
    }
}
"#;
        assert_eq!(validate_p1_zero_overload_surface(src), Ok(()));
    }

    #[test]
    fn rejects_forbidden_semicolon_attr_block_comment_and_opt_chain() {
        let src =
            "@derive(Eq)\n/* legacy */\nfn f(a: Box) -> Int {\n    bind x = a?.v;\n    x\n}\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("expected P-1 boundary violations to be detected");
        };
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_ATTR}:"))),
            "should report `@` attribute violation: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_BLOCK_COMMENT}:"))),
            "should report `/*` block comment violation: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_OPT_CHAIN}:"))),
            "should report `?.` optional-chaining violation: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_SEMICOLON}:"))),
            "should report semicolon violation: {errs:?}"
        );
    }

    #[test]
    fn rejects_legacy_bloated_top_level_declarations() {
        let src = "pub fn a() -> Int { 1 }\nuse std.io\nentity Vault { b: Int }\nstruct S { x: Int }\nlet k = 1\nvar m = 2\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("expected legacy bloated top-level keyword violations");
        };
        assert_eq!(
            errs.len(),
            6,
            "should detect exactly 6 legacy top-level keywords: {errs:?}"
        );
        for kw in ["`pub`", "`use`", "`entity`", "`struct`", "`let`", "`var`"] {
            assert!(
                errs.iter().any(|e| e
                    .starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_LEGACY_DECL}:"))
                    && e.contains(kw)),
                "missing diagnostic for `{kw}`: {errs:?}"
            );
        }
    }

    #[test]
    fn handles_escaped_quotes_before_forbidden_semicolon() {
        let src = "fn f() -> Str { \"a\\\";b\" };\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("expected only the trailing semicolon outside strings to be detected");
        };
        assert_eq!(
            errs.len(),
            1,
            "semicolons inside string literals must not trigger false positives: {errs:?}"
        );
        assert!(errs[0].starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_SEMICOLON}:1:26:")));
        assert!(errs[0].contains("[E-SYN-FORBIDDEN-SEMICOLON]"));
    }

    #[test]
    fn rejects_target_derived_mechanical_taxes_with_canonical_codes() {
        let src = r#"
@inline
async fn fetch<'a>(x: &'a Int) -> &'static Int {
    bind parsed = parse::<Int>(x);
    bind sub = async { parsed }
    sub.await
}
"#;
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("expected all target-language syntax-tax violations to be detected");
        };
        assert!(
            errs.iter().any(
                |e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_ATTR}:"))
                    && e.contains("[E-SYN-NO-AT-ATTR]")
            ),
            "should report `@` attribute with canonical code E-SYN-NO-AT-ATTR: {errs:?}"
        );
        assert!(
            errs.iter().any(
                |e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_LIFETIME}:"))
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")
                    && e.contains("[E-W2-LIFETIME]")
                    && e.contains("`'a`")
            ),
            "should report explicit lifetime `'a` with E-SYN-UNEXPECTED-TOKEN / E-W2-LIFETIME: {errs:?}"
        );
        assert!(
            errs.iter().any(
                |e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_LIFETIME}:"))
                    && e.contains("`'static`")
            ),
            "should report explicit lifetime `'static`: {errs:?}"
        );
        assert!(
            errs.iter().any(
                |e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_TURBOFISH}:"))
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")
            ),
            "should report turbofish `::<T>` with E-SYN-UNEXPECTED-TOKEN: {errs:?}"
        );
        assert!(
            errs.iter().any(
                |e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_ASYNC_AWAIT}:"))
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")
                    && e.contains("[E-W2-ASYNC]")
                    && e.contains("`async`")
            ),
            "should report `async` with E-W2-ASYNC: {errs:?}"
        );
        assert!(
            errs.iter().any(
                |e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_ASYNC_AWAIT}:"))
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")
                    && e.contains("[E-W2-ASYNC]")
                    && e.contains("`await`")
            ),
            "should report `await` with E-W2-ASYNC: {errs:?}"
        );
        assert!(
            errs.iter().any(
                |e| e.starts_with(&format!("{ERR_E_SYN_P1_FORBIDDEN_SEMICOLON}:"))
                    && e.contains("[E-SYN-FORBIDDEN-SEMICOLON]")
            ),
            "should report semicolon with E-SYN-FORBIDDEN-SEMICOLON: {errs:?}"
        );
    }

    #[test]
    fn allows_mechanical_tax_tokens_inside_strings_comments_and_ident_substrings() {
        let src = r#"
// @derive(Debug) 'a 'static ::<T> async await ;
fn async_worker(await_count: Int) -> Str {
    bind msg = "@tag 'a ::<Int> async await;"
    when await_count > 0 {
        msg
    } else {
        "ok"
    }
}
"#;
        assert_eq!(validate_p1_zero_overload_surface(src), Ok(()));
    }

    #[test]
    fn emits_actionable_fixit_hints_for_newcomer_body_mistakes() {
        let src = r#"
fn demo(x: Int) -> Int {
    let a = x + 1
    var b = a + 2
    if b > 0 {
        println!("ok")
        return b
    }
    while b > 0 {
        b -= 1
    }
    b
}
"#;
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("expected newcomer Fix-It violations");
        };
        assert!(
            errs.iter().any(|e| e.starts_with(&format!("{ERR_E_SYN_LEGACY_LET}:")) && e.contains("`bind`")),
            "missing let->bind Fix-It: {errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.starts_with(&format!("{ERR_E_SYN_LEGACY_VAR}:")) && e.contains("`bind`")),
            "missing var->bind Fix-It: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_LEGACY_IF}:")) && e.contains("`when`")),
            "missing if->when Fix-It: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_LEGACY_PRINTLN}:"))
                    && e.contains("Console.write_line")),
            "missing println!->Console.write_line Fix-It: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_LEGACY_RETURN}:"))
                    && e.contains("tail expression")),
            "missing return Fix-It: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with(&format!("{ERR_E_SYN_LEGACY_WHILE}:"))
                    && e.contains("`for <cond> by <rank>`")),
            "missing while->for Fix-It: {errs:?}"
        );
    }

    #[test]
    fn rust0_quality_contract_enforces_zero_async_await_and_explicit_lifetimes() {
        use crate::spine_driver::enforce_final_rust0_quality_contract;

        let clean_rust0 = r#"
#![forbid(unsafe_code)]
// comment mentioning async await 'a
pub fn banner() -> &'static str {
    "async await 'a"
}
pub fn add(a: i64, b: i64) -> i64 {
    a.saturating_add(b)
}
"#;
        let Ok(audit) = enforce_final_rust0_quality_contract(clean_rust0) else {
            panic!("valid Rust-0 output (including `&'static str`) should pass quality gate");
        };
        assert!(audit.forbid_unsafe_present);
        assert_eq!(audit.invariants_passed, audit.invariants_total);

        let async_rust0 = r#"
#![forbid(unsafe_code)]
pub async fn bad_async() -> i64 {
    let x = async { 1 };
    x.await
}
"#;
        let Err(async_errs) = enforce_final_rust0_quality_contract(async_rust0) else {
            panic!("Rust-0 containing async/await must be rejected with E-W2-ASYNC");
        };
        assert!(
            async_errs
                .iter()
                .any(|e| e.starts_with(&format!("{ERR_E_W2_ASYNC}:"))),
            "should report E-W2-ASYNC: {async_errs:?}"
        );

        let lifetime_rust0 = r#"
#![forbid(unsafe_code)]
pub fn borrow<'a>(x: &'a i64) -> &'a i64 {
    x
}
"#;
        let Err(lifetime_errs) = enforce_final_rust0_quality_contract(lifetime_rust0) else {
            panic!("Rust-0 containing explicit lifetime `'a` must be rejected with E-W2-LIFETIME");
        };
        assert!(
            lifetime_errs
                .iter()
                .any(|e| e.starts_with(&format!("{ERR_E_W2_LIFETIME}:"))),
            "should report E-W2-LIFETIME: {lifetime_errs:?}"
        );
    }
}

#[cfg(test)]
mod p1_ll1_cst_parser_tests {
    use super::*;
    use super::{CstFnDecl, CstItem, CstTypeDecl, parse};
    use crate::unified_lexer::lex;

    #[test]
    fn parses_p1_type_record_enum_alias_and_refinement() {
        let src = r#"
type Foo { a: Int, b: Str }
type E = A | B
type Pos = Int when it > 0
type UserId = Int
"#;
        let lex_out = lex(src);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "P-1 type declarations should produce zero syntax diagnostics: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 4);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl {
                name,
                fields,
                variants,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "Foo");
                assert_eq!(
                    fields,
                    &vec![
                        ("a".to_string(), "Int".to_string()),
                        ("b".to_string(), "Str".to_string()),
                    ]
                );
                assert!(variants.is_empty());
                assert_eq!(alias_target, &None);
                assert_eq!(refinement, &None);
            }
            other => panic!("expected CstItem::Type(Foo), got: {other:?}"),
        }

        match &cst.items[1] {
            CstItem::Type(CstTypeDecl {
                name,
                fields,
                variants,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "E");
                assert!(fields.is_empty());
                assert_eq!(variants, &vec!["A".to_string(), "B".to_string()]);
                assert_eq!(alias_target, &None);
                assert_eq!(refinement, &None);
            }
            other => panic!("expected CstItem::Type(E), got: {other:?}"),
        }

        match &cst.items[2] {
            CstItem::Type(CstTypeDecl {
                name,
                fields,
                variants,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "Pos");
                assert!(fields.is_empty());
                assert!(variants.is_empty());
                assert_eq!(alias_target.as_deref(), Some("Int"));
                assert_eq!(refinement.as_deref(), Some("it > 0"));
            }
            other => panic!("expected CstItem::Type(Pos), got: {other:?}"),
        }

        match &cst.items[3] {
            CstItem::Type(CstTypeDecl {
                name,
                alias_target,
                refinement,
                ..
            }) => {
                assert_eq!(name, "UserId");
                assert_eq!(alias_target.as_deref(), Some("Int"));
                assert_eq!(refinement, &None);
            }
            other => panic!("expected CstItem::Type(UserId), got: {other:?}"),
        }
    }

    #[test]
    fn parses_p1_fn_with_effects_and_body() {
        let src = r#"
fn f(x: Int) -> Int ! Db {
    bind y = x + 1
    y
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 1);

        match &cst.items[0] {
            CstItem::Fn(CstFnDecl {
                name,
                params,
                ret_type,
                effects,
                body_src,
                ..
            }) => {
                assert_eq!(name, "f");
                assert_eq!(params, &vec![("x".to_string(), "Int".to_string())]);
                assert_eq!(ret_type.as_deref(), Some("Int"));
                assert_eq!(effects, &vec!["Db".to_string()]);
                assert!(body_src.contains("bind y = x + 1"), "body_src={body_src}");
            }
            other => panic!("expected CstItem::Fn(f), got: {other:?}"),
        }
    }

    #[test]
    fn parses_p1_unit_port_and_for_break_continue_program() {
        let src = r#"
unit USD
port Clock(tz: Str) -> Int within 50ms
fn scan(xs: [Int]) -> Int ! Db {
    for x in xs by 1 within 10ms {
        when x < 0 {
            continue
        }
        when x == 0 {
            break
        }
    }
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "valid P-1 unit/port/fn/for/break/continue should produce zero syntax diagnostics: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 3);
        assert!(matches!(&cst.items[0], CstItem::Unit(u) if u.name == "USD"));
        assert!(matches!(&cst.items[1], CstItem::Port(p) if p.name == "Clock"));
        assert!(matches!(
            &cst.items[2],
            CstItem::Fn(f) if f.name == "scan"
                && f.effects == vec!["Db".to_string()]
                && f.body_src.contains("continue")
                && f.body_src.contains("break")
        ));
    }

    #[test]
    fn rejects_break_and_continue_outside_loop() {
        let src = r#"
fn bad_break(x: Int) -> Int {
    break
}
fn bad_continue(x: Int) -> Int {
    continue
}
"#;
        let lex_out = lex(src);
        let cst = parse(&lex_out.tokens);
        let loop_ctrl_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP)
            .collect();
        assert_eq!(
            loop_ctrl_errs.len(),
            2,
            "break/continue outside loops should each emit 1 diagnostic: {:?}",
            cst.diagnostics
        );
    }
}
#[cfg(test)]
mod adr074_syntax_and_lsp_recovery_tests {
    use super::*;
    use super::{BinaryOp, CallArg, CstItem, Expr, InvariantKind, Literal, Pattern, Stmt, parse};
    use crate::unified_lexer::lex;

    #[test]
    fn parses_check_else_single_leading_dot_variant() {
        let src = r#"
decide withdraw(bal: Int, amt: Int) -> Result {
    check amt > 0 else .InvalidAmount(amt)
    check bal >= amt else .InsufficientFunds(have: bal, need: amt)
    check bal != 0 within 50ms else .ZeroBalance
    .Ok(bal - amt)
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "check cond else .Variant(...) should produce zero syntax diagnostics: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 1);

        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("expected CstItem::Decide, got: {:?}", cst.items[0]);
        };
        assert_eq!(dec.body.stmts.len(), 4);

        match &dec.body.stmts[0] {
            Stmt::Check {
                within, else_block, ..
            } => {
                assert!(within.is_none());
                assert_eq!(else_block.stmts.len(), 1);
                match &else_block.stmts[0] {
                    Stmt::Expr(Expr::Construct {
                        type_name, args, ..
                    }) => {
                        assert_eq!(type_name, ".InvalidAmount");
                        assert_eq!(args.len(), 1);
                        assert!(matches!(
                            &args[0],
                            CallArg::Positional(Expr::Ident { name, .. }) if name == "amt"
                        ));
                    }
                    other => panic!("expected .InvalidAmount(amt), got: {other:?}"),
                }
            }
            other => panic!("expected Stmt::Check, got: {other:?}"),
        }

        match &dec.body.stmts[1] {
            Stmt::Check { else_block, .. } => match &else_block.stmts[0] {
                Stmt::Expr(Expr::Construct {
                    type_name, args, ..
                }) => {
                    assert_eq!(type_name, ".InsufficientFunds");
                    assert_eq!(args.len(), 2);
                    assert!(matches!(&args[0], CallArg::Named { name, .. } if name == "have"));
                    assert!(matches!(&args[1], CallArg::Named { name, .. } if name == "need"));
                }
                other => {
                    panic!("expected .InsufficientFunds(have: bal, need: amt), got: {other:?}")
                }
            },
            other => panic!("expected Stmt::Check, got: {other:?}"),
        }

        match &dec.body.stmts[2] {
            Stmt::Check {
                within, else_block, ..
            } => {
                assert!(within.is_some());
                assert!(matches!(
                    &else_block.stmts[0],
                    Stmt::Expr(Expr::Construct { type_name, args, .. })
                        if type_name == ".ZeroBalance" && args.is_empty()
                ));
            }
            other => panic!("expected Stmt::Check with `within`, got: {other:?}"),
        }
    }

    #[test]
    fn parses_pattern_trailing_dotdot_field_omission() {
        let src = r#"
decide inspect(order: Order) -> Int {
    bind Order(id, ..) = order
    match order {
        Order(id: oid, ..) => oid
        .Archived(..) => 0
        _ => 1
    }
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "trailing `..` rest pattern should produce zero syntax diagnostics: {:?}",
            cst.diagnostics
        );
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("expected CstItem::Decide");
        };
        assert_eq!(dec.body.stmts.len(), 2);

        match &dec.body.stmts[0] {
            Stmt::Bind(b) => match &b.pattern {
                Pattern::Construct {
                    name,
                    fields,
                    has_rest,
                    ..
                } => {
                    assert_eq!(name, "Order");
                    assert_eq!(fields.len(), 1);
                    assert_eq!(fields[0].name, "id");
                    assert!(*has_rest);
                }
                other => panic!("expected Pattern::Construct(Order(id, ..)), got: {other:?}"),
            },
            other => panic!("expected Stmt::Bind, got: {other:?}"),
        }

        match &dec.body.stmts[1] {
            Stmt::Match(m) => {
                assert_eq!(m.arms.len(), 3);
                assert!(matches!(
                    &m.arms[0].pattern,
                    Pattern::Construct { name, fields, has_rest: true, .. }
                        if name == "Order" && fields.len() == 1 && fields[0].name == "id"
                ));
                assert!(matches!(
                    &m.arms[1].pattern,
                    Pattern::Construct { name, fields, has_rest: true, .. }
                        if name == ".Archived" && fields.is_empty()
                ));
            }
            other => panic!("expected Stmt::Match, got: {other:?}"),
        }

        // Non-trailing `..` must report an explicit diagnostic
        let bad_src = "decide bad(o: Order) -> Int {\n    bind Order(.., id) = o\n    id\n}\n";
        let bad_cst = parse(&lex(bad_src).tokens);
        assert!(
            bad_cst
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_E_SYN_PATTERN_REST_NOT_TRAILING),
            "non-trailing `..` should report E-SYN-PATTERN-REST-NOT-TRAILING: {:?}",
            bad_cst.diagnostics
        );
    }

    #[test]
    fn parses_multidimensional_array_index() {
        let src = r#"
decide lookup(m: Grid, cube: Cube, arr: [Int], i: Int, j: Int, k: Int) -> Int {
    bind a = m[i, j]
    bind b = cube[i, j, k]
    bind c = arr[0]
    a + b + c
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "multidimensional index `m[i, j]` should produce zero syntax diagnostics: {:?}",
            cst.diagnostics
        );
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("expected CstItem::Decide");
        };
        assert_eq!(dec.body.stmts.len(), 4);

        match &dec.body.stmts[0] {
            Stmt::Bind(b) => match &b.value {
                Expr::Index {
                    target,
                    index,
                    extra_indices,
                    ..
                } => {
                    assert!(matches!(target.as_ref(), Expr::Ident { name, .. } if name == "m"));
                    assert!(matches!(index.as_ref(), Expr::Ident { name, .. } if name == "i"));
                    assert_eq!(extra_indices.len(), 1);
                    assert!(matches!(&extra_indices[0], Expr::Ident { name, .. } if name == "j"));
                }
                other => panic!("expected 2-D Expr::Index, got: {other:?}"),
            },
            other => panic!("expected Stmt::Bind, got: {other:?}"),
        }

        match &dec.body.stmts[1] {
            Stmt::Bind(b) => match &b.value {
                Expr::Index { extra_indices, .. } => {
                    assert_eq!(extra_indices.len(), 2);
                }
                other => panic!("expected 3-D Expr::Index, got: {other:?}"),
            },
            other => panic!("expected Stmt::Bind, got: {other:?}"),
        }

        match &dec.body.stmts[2] {
            Stmt::Bind(b) => match &b.value {
                Expr::Index {
                    index,
                    extra_indices,
                    ..
                } => {
                    assert!(
                        matches!(index.as_ref(), Expr::Literal(Literal::Int(v), _) if v == "0")
                    );
                    assert!(extra_indices.is_empty());
                }
                other => panic!("expected 1-D Expr::Index, got: {other:?}"),
            },
            other => panic!("expected Stmt::Bind, got: {other:?}"),
        }
    }

    #[test]
    fn parses_invariant_optional_by_path_evidence_slot() {
        let src = r#"
always non_negative by std.proof.Linear {
    balance >= 0
}
keep conservation {
    total == sum
} by proofs.ledger.Conservation
never overflow by BoundCheck {
    count > 1000
}
always plain_rule {
    true
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "always/keep/never ... by Path should produce zero syntax diagnostics: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 4);

        match &cst.items[0] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Always);
                assert_eq!(inv.name, "non_negative");
                assert_eq!(inv.proof_by.as_deref(), Some("std.proof.Linear"));
            }
            other => panic!("expected Invariant(Always), got: {other:?}"),
        }
        match &cst.items[1] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Keep);
                assert_eq!(inv.name, "conservation");
                assert_eq!(inv.proof_by.as_deref(), Some("proofs.ledger.Conservation"));
            }
            other => panic!("expected Invariant(Keep), got: {other:?}"),
        }
        match &cst.items[2] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Never);
                assert_eq!(inv.name, "overflow");
                assert_eq!(inv.proof_by.as_deref(), Some("BoundCheck"));
            }
            other => panic!("expected Invariant(Never), got: {other:?}"),
        }
        match &cst.items[3] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Always);
                assert_eq!(inv.name, "plain_rule");
                assert_eq!(inv.proof_by, None);
            }
            other => panic!("expected Invariant(Always) without `by`, got: {other:?}"),
        }
    }

    #[test]
    fn recovers_lsp_incomplete_member_access_without_dropping_fn_body() {
        let src = r#"
fn complete_member_newline(user: User) -> Int {
    bind a = user.
    bind b = 42
    b
}
decide complete_member_rbrace(user: User) -> Int {
    user.profile.
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert_eq!(
            cst.items.len(),
            2,
            "LSP incomplete member access must not discard the function body or subsequent top-level items: {:?}",
            cst.items
        );
        let incomplete_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == ERR_E_SYN_INCOMPLETE_MEMBER_ACCESS)
            .collect();
        assert_eq!(
            incomplete_errs.len(),
            2,
            "both incomplete `expr.` sites should record recovery diagnostics: {:?}",
            cst.diagnostics
        );

        let CstItem::Fn(f) = &cst.items[0] else {
            panic!("expected CstItem::Fn");
        };
        assert_eq!(
            f.body.stmts.len(),
            3,
            "subsequent statements must not be discarded: {:?}",
            f.body.stmts
        );
        assert!(matches!(
            &f.body.stmts[0],
            Stmt::Bind(b) if matches!(
                &b.value,
                Expr::IncompleteMemberAccess { base, .. }
                    if matches!(base.as_ref(), Expr::Ident { name, .. } if name == "user")
            )
        ));
        assert!(matches!(&f.body.stmts[1], Stmt::Bind(_)));
        assert!(matches!(&f.body.stmts[2], Stmt::Expr(Expr::Ident { name, .. }) if name == "b"));

        let CstItem::Decide(d) = &cst.items[1] else {
            panic!("expected CstItem::Decide");
        };
        assert_eq!(d.body.stmts.len(), 1);
        assert!(matches!(
            &d.body.stmts[0],
            Stmt::Expr(Expr::IncompleteMemberAccess { base, .. })
                if matches!(
                    base.as_ref(),
                    Expr::FieldAccess { field, .. } if field == "profile"
                )
        ));
    }

    #[test]
    fn recovers_lsp_incomplete_leading_dot_variant_without_dropping_fn_body() {
        let src = r#"
fn complete_eq_dot_newline(status: Status) -> Bool {
    bind matched = status == .
    matched
}
decide complete_else_dot_newline(x: Int) -> Result {
    check x > 0 else .
    .Ok(x)
}
decide complete_else_dot_rbrace(x: Int) -> Result {
    check x > 0 else .}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert_eq!(
            cst.items.len(),
            3,
            "LSP incomplete leading-dot variant must not discard any function body: {:?}",
            cst.items
        );
        let incomplete_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == ERR_E_SYN_INCOMPLETE_LEADING_DOT_VARIANT)
            .collect();
        assert_eq!(
            incomplete_errs.len(),
            3,
            "all three incomplete `== .` / `else .` sites should record recovery diagnostics: {:?}",
            cst.diagnostics
        );

        let CstItem::Fn(f) = &cst.items[0] else {
            panic!("expected CstItem::Fn");
        };
        assert_eq!(
            f.body.stmts.len(),
            2,
            "subsequent statements must not be discarded: {:?}",
            f.body.stmts
        );
        assert!(matches!(
            &f.body.stmts[0],
            Stmt::Bind(b) if matches!(
                &b.value,
                Expr::Binary {
                    op: BinaryOp::Eq,
                    rhs,
                    ..
                } if matches!(rhs.as_ref(), Expr::IncompleteLeadingDotVariant { .. })
            )
        ));

        let CstItem::Decide(d1) = &cst.items[1] else {
            panic!("expected CstItem::Decide(1)");
        };
        assert_eq!(
            d1.body.stmts.len(),
            2,
            "`.Ok(x)` after `else .` must not be discarded"
        );
        assert!(matches!(
            &d1.body.stmts[0],
            Stmt::Check { else_block, .. }
                if matches!(
                    else_block.stmts.first(),
                    Some(Stmt::Expr(Expr::IncompleteLeadingDotVariant { .. }))
                )
        ));
        assert!(matches!(
            &d1.body.stmts[1],
            Stmt::Expr(Expr::Construct { type_name, .. }) if type_name == ".Ok"
        ));

        let CstItem::Decide(d2) = &cst.items[2] else {
            panic!("expected CstItem::Decide(2)");
        };
        assert_eq!(d2.body.stmts.len(), 1);
        assert!(matches!(
            &d2.body.stmts[0],
            Stmt::Check { else_block, .. }
                if matches!(
                    else_block.stmts.first(),
                    Some(Stmt::Expr(Expr::IncompleteLeadingDotVariant { .. }))
                )
        ));
    }

    #[test]
    fn rejects_excessive_nesting_depth_without_stack_overflow() {
        let open = "(".repeat(200);
        let close = ")".repeat(200);
        let src = format!("fn deep() -> Int {{ {open}1{close} }}");
        let lex_out = lex(&src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics
                .iter()
                .any(|d| d.code == ERR_E_SYN_MAX_DEPTH),
            "200-level nesting should trigger E-SYN-MAX-DEPTH, got diagnostics: {:?}",
            cst.diagnostics
        );
    }

    #[test]
    fn handles_empty_token_slice_without_panicking() {
        let cst = parse(&[]);
        assert!(cst.items.is_empty());
        assert!(cst.diagnostics.is_empty());
    }

    #[test]
    fn rejects_chained_comparison_operators_per_adr074() {
        let src = "fn bad_cmp(a: Int, b: Int, c: Int) -> Bool { a < b < c }";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics
                .iter()
                .any(|d| d.code == ERR_E_SYN_CHAINED_COMPARISON),
            "chained comparison `a < b < c` should trigger E-SYN-CHAINED-COMPARISON, got diagnostics: {:?}",
            cst.diagnostics
        );

        let ok_src = "fn good_cmp(a: Int, b: Int, c: Int) -> Bool { a < b && b < c }";
        let ok_lex = lex(ok_src);
        assert!(ok_lex.diagnostics.is_empty(), "{:?}", ok_lex.diagnostics);
        let ok_cst = parse(&ok_lex.tokens);
        assert!(
            ok_cst.diagnostics.is_empty(),
            "comparisons joined explicitly with `&&` should not fail: {:?}",
            ok_cst.diagnostics
        );
    }
}

#[cfg(test)]
mod p1_generics_and_variant_payload_tests {
    use super::*;
    use super::{CstFnDecl, CstItem, CstTypeDecl, parse};
    use crate::unified_lexer::lex;

    #[test]
    fn preserves_generic_type_params_on_type_and_fn_decls() {
        let src = r#"
type Boxed<T>(val: T)
fn id<T>(x: T) -> T { x }
fn pair<T, U>(a: T, b: U) -> Pair<T, U> { Pair(a, b) }
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 3);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl {
                name,
                type_params,
                fields,
                variant_payloads,
                ..
            }) => {
                assert_eq!(name, "Boxed");
                assert_eq!(type_params, &vec!["T".to_string()]);
                assert_eq!(fields, &vec![("val".to_string(), "T".to_string())]);
                assert!(variant_payloads.is_empty());
            }
            other => panic!("expected CstItem::Type(Boxed), got {other:?}"),
        }

        match &cst.items[1] {
            CstItem::Fn(CstFnDecl {
                name,
                type_params,
                params,
                ret_type,
                ..
            }) => {
                assert_eq!(name, "id");
                assert_eq!(type_params, &vec!["T".to_string()]);
                assert_eq!(params, &vec![("x".to_string(), "T".to_string())]);
                assert_eq!(ret_type.as_deref(), Some("T"));
            }
            other => panic!("expected CstItem::Fn(id), got {other:?}"),
        }

        match &cst.items[2] {
            CstItem::Fn(CstFnDecl {
                name,
                type_params,
                params,
                ret_type,
                ..
            }) => {
                assert_eq!(name, "pair");
                assert_eq!(type_params, &vec!["T".to_string(), "U".to_string()]);
                assert_eq!(
                    params,
                    &vec![
                        ("a".to_string(), "T".to_string()),
                        ("b".to_string(), "U".to_string()),
                    ]
                );
                assert_eq!(ret_type.as_deref(), Some("Pair<T, U>"));
            }
            other => panic!("expected CstItem::Fn(pair), got {other:?}"),
        }
    }

    #[test]
    fn preserves_adt_variant_payloads_on_cst_type_decl() {
        let src = "type Result = Ok(Int) | Err(Text)";
        let lex_out = lex(src);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 1);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl {
                name,
                type_params,
                variants,
                variant_payloads,
                ..
            }) => {
                assert_eq!(name, "Result");
                assert!(type_params.is_empty());
                assert_eq!(variants, &vec!["Ok".to_string(), "Err".to_string()]);
                assert_eq!(
                    variant_payloads,
                    &vec![
                        ("Ok".to_string(), vec!["Int".to_string()]),
                        ("Err".to_string(), vec!["Text".to_string()]),
                    ]
                );
            }
            other => panic!("expected CstItem::Type(Result), got {other:?}"),
        }
    }

    #[test]
    fn parses_within_block_expr_with_try_and_record_spread_update() {
        let src = r#"
type Vault(owner: Text, balance: Int, nonce: Int)
port AuditLog {
    fn write(x: Int) -> Outcome<Int, Text> within 100ms
}
fn step(v: Vault, x: Int) -> Outcome<Vault, Text> ! AuditLog {
    bind written = within 100ms {
        AuditLog.write(x)
    }?
    for _ in 0..2 {
        bind _ = written
    }
    Ok(Vault(..v, balance: v.balance + written, nonce: v.nonce + 1))
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 3);
    }

    #[test]
    fn detects_non_exhaustive_match_and_impure_port_leak_in_cst() {
        let src = r#"
type OrderPhase =
  | Created
  | Authorized
  | Settled

port Audit {
  fn log(code: Int) -> Int
}

fn missing_settled_arm(phase: OrderPhase) -> Int {
  match phase {
    .Created => 1
    .Authorized => 2
  }
}

fn pure_audit_leak(code: Int) -> Int {
  Audit.log(code)
}

fn effectful_sink(code: Int) -> Int ! Audit {
  Audit.log(code)
}

fn main() -> Int {
  bind a = missing_settled_arm(.Settled)
  bind b = pure_audit_leak(401)
  bind c = effectful_sink(403)
  a + b + c
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics
                .iter()
                .any(|d| d.code == ERR_E_TYP_NON_EXHAUSTIVE_MATCH),
            "expected E-TYP-NON-EXHAUSTIVE-MATCH, got {:?}",
            cst.diagnostics
        );
        let impure_count = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == ERR_E_EFF_CORE_M0_IMPURE)
            .count();
        assert_eq!(
            impure_count, 2,
            "expected 2 E-EFF-CORE-M0-IMPURE diagnostics, got {:?}",
            cst.diagnostics
        );
    }
}

#[cfg(test)]
mod gap01_cst_unit_and_diag_tests {
    use super::*;
    use super::{CstItem, Expr, Literal, Stmt, parse};
    use crate::unified_lexer::lex;

    #[test]
    fn parses_unit_suffixed_literals_into_cst() {
        let src = "decide main() -> Decimal<USD, 2> {\n  bind a = 100USD\n  bind b = 10.50USD\n  bind c = 10.50d\n  bind d = 2000bps\n  a + b\n}";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("expected Decide item");
        };
        let Stmt::Bind(b1) = &dec.body.stmts[0] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b1.value,
            Expr::Literal(Literal::Unit { unit, scale: 0, .. }, _) if unit == "USD"
        ));
        let Stmt::Bind(b2) = &dec.body.stmts[1] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b2.value,
            Expr::Literal(Literal::Unit { unit, scale: 2, .. }, _) if unit == "USD"
        ));
        let Stmt::Bind(b3) = &dec.body.stmts[2] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b3.value,
            Expr::Literal(Literal::Unit { unit, scale: 2, .. }, _) if unit == "d"
        ));
        let Stmt::Bind(b4) = &dec.body.stmts[3] else {
            panic!("expected bind");
        };
        assert!(matches!(
            &b4.value,
            Expr::Literal(Literal::Unit { unit, scale: 0, .. }, _) if unit == "bps"
        ));
    }

    #[test]
    fn rejects_duplicate_fields_and_trailing_closures_with_canonical_codes() {
        let dup_unit = lex("unit Vault(balance: Int, balance: Int)");
        let cst_dup_unit = parse(&dup_unit.tokens);
        assert!(
            cst_dup_unit
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_E_SYN_DUP_FIELD),
            "expected E-SYN-DUP-FIELD on duplicate unit field, got {:?}",
            cst_dup_unit.diagnostics
        );

        let dup_type = lex("type Account { id: Int, id: Int }");
        let cst_dup_type = parse(&dup_type.tokens);
        assert!(
            cst_dup_type
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_E_SYN_DUP_FIELD),
            "expected E-SYN-DUP-FIELD on duplicate type field, got {:?}",
            cst_dup_type.diagnostics
        );

        let dup_ctor = lex("decide f() -> Int { Vault(a: 1, a: 2) }");
        let cst_dup_ctor = parse(&dup_ctor.tokens);
        assert!(
            cst_dup_ctor
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_E_SYN_DUP_FIELD),
            "expected E-SYN-DUP-FIELD on duplicate named arg, got {:?}",
            cst_dup_ctor.diagnostics
        );

        let trailing = lex("decide f() -> () { run(1) { 2 } }");
        let cst_trailing = parse(&trailing.tokens);
        assert!(
            cst_trailing
                .diagnostics
                .iter()
                .any(|d| d.code == ERR_E_SYN_TRAILING_CLOSURE_FORBIDDEN),
            "expected E-SYN-TRAILING-CLOSURE-FORBIDDEN, got {:?}",
            cst_trailing.diagnostics
        );
    }
}

#[cfg(test)]
mod pure_intent_optional_type_annotation_tests {
    use super::{CstFnDecl, CstItem, CstType, CstTypeDecl, Stmt, parse};
    use crate::unified_lexer::lex;

    #[test]
    fn parses_pure_intent_vault_and_transfer_without_type_annotations() {
        let src = r#"
type Vault(balance) {
    always balance >= 0
}
fn transfer(from, to, amt) {
    check amt > 0 else .Invalid
    from - amt
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "pure-intent omitted `: Type` should parse cleanly without diagnostics: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 2);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl {
                name,
                fields,
                variants,
                ..
            }) => {
                assert_eq!(name, "Vault");
                assert_eq!(fields, &vec![("balance".to_string(), "_".to_string())]);
                assert!(variants.is_empty());
            }
            other => panic!("expected CstItem::Type(Vault), got {other:?}"),
        }

        match &cst.items[1] {
            CstItem::Fn(CstFnDecl {
                name,
                params,
                ret_type,
                body,
                ..
            }) => {
                assert_eq!(name, "transfer");
                assert_eq!(
                    params,
                    &vec![
                        ("from".to_string(), "_".to_string()),
                        ("to".to_string(), "_".to_string()),
                        ("amt".to_string(), "_".to_string()),
                    ]
                );
                assert_eq!(ret_type, &None);
                assert_eq!(body.stmts.len(), 2);
                assert!(matches!(&body.stmts[0], Stmt::Check { .. }));
                assert!(matches!(&body.stmts[1], Stmt::Expr(_)));
            }
            other => panic!("expected CstItem::Fn(transfer), got {other:?}"),
        }
    }

    #[test]
    fn parses_mixed_optional_and_explicit_types_on_type_unit_port_and_decide() {
        let src = r#"
type Ledger {
    owner,
    balance = 0,
    limit: Int
}
unit Account(owner, balance: Int)
port Clearing(id, amount: Int) -> Int
decide approve(req, limit: Int) -> Bool {
    req <= limit
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "mixed optional and explicit `: Type` annotations should parse cleanly: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 4);

        match &cst.items[0] {
            CstItem::Type(CstTypeDecl { name, fields, .. }) => {
                assert_eq!(name, "Ledger");
                assert_eq!(
                    fields,
                    &vec![
                        ("owner".to_string(), "_".to_string()),
                        ("balance".to_string(), "_".to_string()),
                        ("limit".to_string(), "Int".to_string()),
                    ]
                );
            }
            other => panic!("expected CstItem::Type(Ledger), got {other:?}"),
        }

        match &cst.items[1] {
            CstItem::Unit(u) => {
                assert_eq!(u.name, "Account");
                assert_eq!(u.fields.len(), 2);
                assert_eq!(u.fields[0].name, "owner");
                assert!(matches!(
                    &u.fields[0].ty,
                    CstType::Named { name, args, .. } if name == "_" && args.is_empty()
                ));
                assert_eq!(u.fields[1].name, "balance");
                assert!(matches!(
                    &u.fields[1].ty,
                    CstType::Named { name, args, .. } if name == "Int" && args.is_empty()
                ));
            }
            other => panic!("expected CstItem::Unit(Account), got {other:?}"),
        }

        match &cst.items[2] {
            CstItem::Port(p) => {
                assert_eq!(p.name, "Clearing");
                assert_eq!(p.params.len(), 2);
                assert_eq!(p.params[0].name, "id");
                assert!(matches!(
                    &p.params[0].ty,
                    CstType::Named { name, args, .. } if name == "_" && args.is_empty()
                ));
                assert_eq!(p.params[1].name, "amount");
                assert!(matches!(
                    &p.params[1].ty,
                    CstType::Named { name, args, .. } if name == "Int" && args.is_empty()
                ));
            }
            other => panic!("expected CstItem::Port(Clearing), got {other:?}"),
        }

        match &cst.items[3] {
            CstItem::Decide(d) => {
                assert_eq!(d.name, "approve");
                assert_eq!(d.params.len(), 2);
                assert_eq!(d.params[0].name, "req");
                assert!(matches!(
                    &d.params[0].ty,
                    CstType::Named { name, args, .. } if name == "_" && args.is_empty()
                ));
                assert_eq!(d.params[1].name, "limit");
                assert!(matches!(
                    &d.params[1].ty,
                    CstType::Named { name, args, .. } if name == "Int" && args.is_empty()
                ));
            }
            other => panic!("expected CstItem::Decide(approve), got {other:?}"),
        }
    }
}

#[cfg(test)]
mod first_class_fn_type_tests {
    use super::{CstFnDecl, CstItem, parse};
    use crate::unified_lexer::lex;

    #[test]
    fn p1_first_class_fn_type_parses_cleanly() {
        let src = "fn apply(f: Fn(Int, Int) -> Int, a: Int, b: Int) -> Int {\n    f(a, b)\n}\nfn thunk(g: Fn() -> Bool) -> Bool {\n    g()\n}\n";
        let lex_out = lex(src);
        assert!(
            lex_out.diagnostics.is_empty(),
            "expected zero lex diagnostics, got: {:?}",
            lex_out.diagnostics
        );
        let cst = parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "expected zero diagnostics for Fn(...) -> ... type, got: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 2);

        match &cst.items[0] {
            CstItem::Fn(CstFnDecl { name, params, .. }) => {
                assert_eq!(name, "apply");
                assert_eq!(params.len(), 3);
                assert_eq!(params[0].0, "f");
                assert_eq!(params[0].1, "Fn(Int, Int) -> Int");
            }
            other => panic!("expected CstItem::Fn for `apply`, got {other:?}"),
        }

        match &cst.items[1] {
            CstItem::Fn(CstFnDecl { name, params, .. }) => {
                assert_eq!(name, "thunk");
                assert_eq!(params.len(), 1);
                assert_eq!(params[0].0, "g");
                assert_eq!(params[0].1, "Fn() -> Bool");
            }
            other => panic!("expected CstItem::Fn for `thunk`, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod type_member_and_lambda_tests {
    use super::{CstItem, Expr, InvariantKind, Stmt, parse};
    use crate::unified_lexer::lex;

    #[test]
    fn type_body_retains_methods_invariants_and_field_defaults() {
        let src = r#"
type Counter {
    value: Int = 0
    always value >= 0
    fn increment(self: Counter, by: Int) -> Counter { Counter(value: self.value + by) }
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let Some(CstItem::Type(decl)) = cst.items.first() else {
            panic!("expected a type declaration");
        };
        assert_eq!(decl.fields, vec![("value".to_string(), "Int".to_string())]);
        assert_eq!(decl.field_defaults.len(), 1);
        assert_eq!(decl.field_defaults[0].0, "value");
        assert_eq!(decl.methods.len(), 1);
        assert_eq!(decl.methods[0].name, "increment");
        assert_eq!(decl.invariants.len(), 1);
        assert_eq!(decl.invariants[0].kind, InvariantKind::Always);
    }

    #[test]
    fn parses_typed_and_zero_argument_lambdas_and_indirect_calls() {
        let src = r#"
fn inc() -> Fn(Int) -> Int { |x: Int| x + 1 }
fn one() -> Fn() -> Int { || 1 }
fn apply(f: Fn(Int) -> Int, x: Int) -> Int { (f)(x) }
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 3);
        let CstItem::Fn(inc) = &cst.items[0] else {
            panic!("expected `inc` function");
        };
        let Some(Stmt::Expr(Expr::Lambda { params, .. })) = inc.body.stmts.last() else {
            panic!("expected a typed lambda expression");
        };
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].name, "x");
        let CstItem::Fn(one) = &cst.items[1] else {
            panic!("expected `one` function");
        };
        assert!(
            matches!(one.body.stmts.last(), Some(Stmt::Expr(Expr::Lambda { params, .. })) if params.is_empty())
        );
        let CstItem::Fn(apply) = &cst.items[2] else {
            panic!("expected `apply` function");
        };
        assert!(matches!(
            apply.body.stmts.last(),
            Some(Stmt::Expr(Expr::IndirectCall { .. }))
        ));
    }

    #[test]
    fn does_not_continue_a_call_across_a_statement_newline() {
        let src = "decide f() -> Int {\n  bind rate = 20bps\n  (rate)\n}\n";
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let Some(CstItem::Decide(decide)) = cst.items.first() else {
            panic!("expected a decide declaration");
        };
        assert!(matches!(
            decide.body.stmts.get(1),
            Some(Stmt::Expr(Expr::Ident { name, .. })) if name == "rate"
        ));
    }
}

#[cfg(test)]
mod phase_f_ll1_pipe_disambiguation_and_logfmt_tests {
    use super::{
        BinaryOp, CallArg, CstItem, CstType, Expr, GrammarPosition, InvariantKind,
        LL1_PIPE_DISAMBIGUATION_TABLE, PipeTokenRole, Stmt, parse, resolve_ll1_pipe_role,
        validate_p1_zero_overload_surface, verify_ll1_pipe_disambiguation_table,
    };
    use crate::unified_lexer::{TokenKind, lex};

    #[test]
    fn ll1_pipe_disambiguation_table_is_conflict_free_and_orthogonal() {
        assert_eq!(verify_ll1_pipe_disambiguation_table(), Ok(()));
        assert_eq!(LL1_PIPE_DISAMBIGUATION_TABLE.len(), 4);

        assert_eq!(
            resolve_ll1_pipe_role(GrammarPosition::PrefixExprStart, TokenKind::OrOr, None),
            Some(PipeTokenRole::ZeroArgLambdaPrefix)
        );
        assert_eq!(
            resolve_ll1_pipe_role(GrammarPosition::PrefixExprStart, TokenKind::Pipe, None),
            Some(PipeTokenRole::ParameterizedLambdaPrefix)
        );
        assert_eq!(
            resolve_ll1_pipe_role(GrammarPosition::InfixExprOp, TokenKind::OrOr, None),
            Some(PipeTokenRole::LogicalOrInfix)
        );
        assert_eq!(
            resolve_ll1_pipe_role(
                GrammarPosition::InfixExprOp,
                TokenKind::Pipe,
                Some(TokenKind::Gt),
            ),
            Some(PipeTokenRole::PipelineInfix)
        );
        assert_eq!(
            resolve_ll1_pipe_role(GrammarPosition::InfixExprOp, TokenKind::Pipe, None),
            None
        );
        assert_eq!(
            resolve_ll1_pipe_role(
                GrammarPosition::InfixExprOp,
                TokenKind::Pipe,
                Some(TokenKind::Ident),
            ),
            None
        );
    }

    #[test]
    fn parses_positive_prefix_lambdas_infix_or_and_pipeline() {
        let src = r#"
fn zero_arg() -> Fn() -> Int { || 42 }
fn typed_inc() -> Fn(Int) -> Int { |x: Int| x + 1 }
fn logical_or(a: Bool, b: Bool) -> Bool { a || b }
fn pipe_lambda() -> Fn(Int) -> Int { |x| x |> f }
"#;
        assert_eq!(validate_p1_zero_overload_surface(src), Ok(()));
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 4);

        // 1. `|| 42` -> zero-argument non-capturing lambda
        let CstItem::Fn(zero_arg) = &cst.items[0] else {
            panic!("expected `zero_arg` fn");
        };
        assert!(matches!(
            zero_arg.body.stmts.last(),
            Some(Stmt::Expr(Expr::Lambda { params, .. })) if params.is_empty()
        ));

        // 2. `|x: Int| x + 1` -> typed lambda
        let CstItem::Fn(typed_inc) = &cst.items[1] else {
            panic!("expected `typed_inc` fn");
        };
        let Some(Stmt::Expr(Expr::Lambda { params, body, .. })) = typed_inc.body.stmts.last() else {
            panic!("expected typed lambda in `typed_inc`");
        };
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].name, "x");
        assert!(matches!(
            &params[0].ty,
            Some(CstType::Named { name, args, .. }) if name == "Int" && args.is_empty()
        ));
        assert!(matches!(
            body.as_ref(),
            Expr::Binary { op: BinaryOp::Add, .. }
        ));

        // 3. `a || b` -> infix logical OR
        let CstItem::Fn(logical_or) = &cst.items[2] else {
            panic!("expected `logical_or` fn");
        };
        assert!(matches!(
            logical_or.body.stmts.last(),
            Some(Stmt::Expr(Expr::Binary {
                op: BinaryOp::Or,
                ..
            }))
        ));

        // 4. `|x| x |> f` -> untyped lambda with infix pipeline body
        let CstItem::Fn(pipe_lambda) = &cst.items[3] else {
            panic!("expected `pipe_lambda` fn");
        };
        let Some(Stmt::Expr(Expr::Lambda { params, body, .. })) = pipe_lambda.body.stmts.last()
        else {
            panic!("expected untyped pipeline lambda in `pipe_lambda`");
        };
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].name, "x");
        assert!(params[0].ty.is_none());
        match body.as_ref() {
            Expr::Call { callee, args, .. } => {
                assert_eq!(callee, "f");
                assert_eq!(args.len(), 1);
                assert!(matches!(
                    &args[0],
                    CallArg::Positional(Expr::Ident { name, .. }) if name == "x"
                ));
            }
            other => panic!("expected `f(x)` pipeline call body, got {other:?}"),
        }
    }

    #[test]
    fn parses_boundary_combinations_of_prefix_lambda_infix_or_and_pipeline() {
        let src = r#"
fn lambda_with_or_body(a: Bool, b: Bool) -> Fn() -> Bool { || a || b }
fn or_with_lambda_rhs(a: Bool) -> Bool { a || || true }
fn spaced_empty_lambda() -> Fn() -> Int { | | 7 }
fn mixed_param_types() -> Fn(Int, Int) -> Int { |x: Int, y| x + y }
fn pipe_into_lambda(x: Int) -> Int { x |> |y| y + 1 }
fn or_then_pipe(a: Bool, b: Bool) -> Bool { a || b |> finalize }
"#;
        assert_eq!(validate_p1_zero_overload_surface(src), Ok(()));
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        assert_eq!(cst.items.len(), 6);

        // `|| a || b`: prefix `||` starts lambda whose body is infix `a || b`.
        let CstItem::Fn(f0) = &cst.items[0] else {
            panic!("expected fn 0");
        };
        assert!(matches!(
            f0.body.stmts.last(),
            Some(Stmt::Expr(Expr::Lambda { params, body, .. }))
                if params.is_empty()
                    && matches!(body.as_ref(), Expr::Binary { op: BinaryOp::Or, .. })
        ));

        // `a || || true`: first `||` is infix OR, second `||` is prefix zero-arg lambda.
        let CstItem::Fn(f1) = &cst.items[1] else {
            panic!("expected fn 1");
        };
        assert!(matches!(
            f1.body.stmts.last(),
            Some(Stmt::Expr(Expr::Binary {
                op: BinaryOp::Or,
                rhs,
                ..
            })) if matches!(rhs.as_ref(), Expr::Lambda { params, .. } if params.is_empty())
        ));

        // `| | 7`: space-separated empty parameter list parses as zero-arg lambda.
        let CstItem::Fn(f2) = &cst.items[2] else {
            panic!("expected fn 2");
        };
        assert!(matches!(
            f2.body.stmts.last(),
            Some(Stmt::Expr(Expr::Lambda { params, .. })) if params.is_empty()
        ));

        // `|x: Int, y| x + y`: mixed typed and untyped parameters.
        let CstItem::Fn(f3) = &cst.items[3] else {
            panic!("expected fn 3");
        };
        let Some(Stmt::Expr(Expr::Lambda { params, .. })) = f3.body.stmts.last() else {
            panic!("expected lambda in fn 3");
        };
        assert_eq!(params.len(), 2);
        assert!(params[0].ty.is_some());
        assert!(params[1].ty.is_none());

        // `x |> |y| y + 1`: pipeline into lambda produces IndirectCall with `x` argument.
        let CstItem::Fn(f4) = &cst.items[4] else {
            panic!("expected fn 4");
        };
        assert!(matches!(
            f4.body.stmts.last(),
            Some(Stmt::Expr(Expr::IndirectCall { callee, args, .. }))
                if matches!(callee.as_ref(), Expr::Lambda { .. }) && args.len() == 1
        ));

        // `a || b |> finalize`: infix `||` and infix `|>` compose without ambiguity.
        let CstItem::Fn(f5) = &cst.items[5] else {
            panic!("expected fn 5");
        };
        assert!(matches!(
            f5.body.stmts.last(),
            Some(Stmt::Expr(Expr::Call { callee, args, .. }))
                if callee == "finalize"
                    && matches!(
                        args.first(),
                        Some(CallArg::Positional(Expr::Binary { op: BinaryOp::Or, .. }))
                    )
        ));
    }

    #[test]
    fn rejects_negative_malformed_pipe_and_lambda_forms() {
        let cases = [
            ("prefix `||` missing body", "fn bad() -> Int { || }"),
            (
                "parameterized lambda missing closing `|`",
                "fn bad() -> Int { |x: Int x + 1 }",
            ),
            ("infix `||` missing rhs", "fn bad(a: Bool) -> Bool { a || }"),
            (
                "bare infix `|` without `>`",
                "fn bad(a: Int, b: Int) -> Int { a | b }",
            ),
            (
                "whitespace-split pipeline `| >`",
                "fn bad(x: Int) -> Int { x | > f }",
            ),
            (
                "lambda parameter colon missing type",
                "fn bad() -> Int { |x:| x }",
            ),
        ];

        for (label, src) in cases {
            let lex_out = lex(src);
            let cst = parse(&lex_out.tokens);
            assert!(
                !cst.diagnostics.is_empty(),
                "expected syntax diagnostic for negative case `{label}`, got clean CST: {:?}",
                cst.items
            );
        }
    }

    #[test]
    fn preserves_inline_invariant_by_path_span() {
        let src = r#"
type Positive(v: Int) {
    always v >= 0 by proofs.nonneg
}
"#;
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);
        let Some(CstItem::Type(decl)) = cst.items.first() else {
            panic!("expected Positive type");
        };
        assert_eq!(decl.invariants.len(), 1);
        let inv = &decl.invariants[0];
        assert_eq!(inv.kind, InvariantKind::Always);
        assert_eq!(inv.proof_by.as_deref(), Some("proofs.nonneg"));
        let slice = &src[inv.span.start as usize..inv.span.end as usize];
        assert_eq!(slice, "always v >= 0 by proofs.nonneg");
    }

    #[test]
    fn parses_showcase_01_logfmt_cli_losslessly_with_all_payloads_invariants_and_spans() {
        let src = include_str!("../../../../../examples/showcase/01_logfmt_cli/src/main.gift");
        assert_eq!(validate_p1_zero_overload_surface(src), Ok(()));
        let lex_out = lex(src);
        assert!(lex_out.diagnostics.is_empty(), "{:?}", lex_out.diagnostics);
        let cst = parse(&lex_out.tokens);
        assert!(cst.diagnostics.is_empty(), "{:?}", cst.diagnostics);

        let find_type = |name: &str| {
            cst.items
                .iter()
                .find_map(|item| match item {
                    CstItem::Type(t) if t.name == name => Some(t),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing type `{name}` in 01_logfmt_cli"))
        };

        // Lines 26-30: enum `LogCliError` with all 4 named-payload variants.
        let cli_err = find_type("LogCliError");
        assert_eq!(cli_err.span.line, 26);
        assert!(cli_err.span.end > cli_err.span.start);
        assert_eq!(
            cli_err.variants,
            vec![
                "InvalidSourcePath".to_string(),
                "MalformedJsonLine".to_string(),
                "CsvColumnMismatch".to_string(),
                "ConsoleIoFailed".to_string(),
            ]
        );
        assert_eq!(
            cli_err.variant_payloads,
            vec![
                ("InvalidSourcePath".to_string(), vec!["detail: Text".to_string()]),
                (
                    "MalformedJsonLine".to_string(),
                    vec!["line_no: Int".to_string(), "depth: Int".to_string()],
                ),
                (
                    "CsvColumnMismatch".to_string(),
                    vec!["expected: Int".to_string(), "actual: Int".to_string()],
                ),
                ("ConsoleIoFailed".to_string(), vec!["detail: Text".to_string()]),
            ]
        );

        // Lines 32-43: record `LogRecord` with 5 fields and 4 `always`/`never` invariants.
        let log_record = find_type("LogRecord");
        assert_eq!(log_record.span.line, 32);
        assert_eq!(
            log_record.fields,
            vec![
                ("timestamp_ms".to_string(), "Int".to_string()),
                ("level".to_string(), "LogLevel".to_string()),
                ("service".to_string(), "Text".to_string()),
                ("status_code".to_string(), "Int".to_string()),
                ("latency_ms".to_string(), "Int".to_string()),
            ]
        );
        assert_eq!(log_record.invariants.len(), 4);
        assert_eq!(log_record.invariants[0].kind, InvariantKind::Always);
        assert_eq!(log_record.invariants[0].span.line, 39);
        assert_eq!(log_record.invariants[1].kind, InvariantKind::Always);
        assert_eq!(log_record.invariants[1].span.line, 40);
        assert_eq!(log_record.invariants[2].kind, InvariantKind::Always);
        assert_eq!(log_record.invariants[2].span.line, 41);
        assert_eq!(log_record.invariants[3].kind, InvariantKind::Never);
        assert_eq!(log_record.invariants[3].span.line, 42);
        assert!(matches!(
            log_record.invariants[3].predicate,
            Expr::Binary {
                op: BinaryOp::Or,
                ..
            }
        ));
        for inv in &log_record.invariants {
            assert!(inv.span.end > inv.span.start);
        }

        // Lines 45-56: record `CsvExportSummary` with 5 fields and 4 `always`/`never` invariants.
        let summary = find_type("CsvExportSummary");
        assert_eq!(summary.span.line, 45);
        assert_eq!(
            summary.fields,
            vec![
                ("source_path".to_string(), "Text".to_string()),
                ("rows_read".to_string(), "Int".to_string()),
                ("rows_emitted".to_string(), "Int".to_string()),
                ("error_rows".to_string(), "Int".to_string()),
                ("csv_columns".to_string(), "Int".to_string()),
            ]
        );
        assert_eq!(summary.invariants.len(), 4);
        assert_eq!(summary.invariants[0].kind, InvariantKind::Always);
        assert_eq!(summary.invariants[0].span.line, 52);
        assert_eq!(summary.invariants[1].kind, InvariantKind::Always);
        assert_eq!(summary.invariants[1].span.line, 53);
        assert_eq!(summary.invariants[2].kind, InvariantKind::Always);
        assert_eq!(summary.invariants[2].span.line, 54);
        assert_eq!(summary.invariants[3].kind, InvariantKind::Never);
        assert_eq!(summary.invariants[3].span.line, 55);
        assert!(matches!(
            summary.invariants[3].predicate,
            Expr::Binary {
                op: BinaryOp::Or,
                ..
            }
        ));
        for inv in &summary.invariants {
            assert!(inv.span.end > inv.span.start);
        }

        // Verify construction sites in `run_log_pipeline` preserve all 5 named args and spans.
        let pipeline = cst
            .items
            .iter()
            .find_map(|item| match item {
                CstItem::Fn(f) if f.name == "run_log_pipeline" => Some(f),
                _ => None,
            })
            .expect("missing `run_log_pipeline` fn in 01_logfmt_cli");
        let log_record_constructs = pipeline
            .body
            .stmts
            .iter()
            .filter(|stmt| {
                matches!(
                    stmt,
                    Stmt::Bind(b)
                        if matches!(
                            &b.value,
                            Expr::Construct { type_name, args, span }
                                if type_name == "LogRecord"
                                    && args.len() == 5
                                    && span.end > span.start
                        )
                )
            })
            .count();
        assert_eq!(log_record_constructs, 2);

        assert!(matches!(
            pipeline.body.stmts.last(),
            Some(Stmt::Expr(Expr::Construct {
                type_name,
                args,
                ..
            })) if type_name == "Ok"
                && matches!(
                    args.first(),
                    Some(CallArg::Positional(Expr::Construct {
                        type_name: inner_name,
                        args: inner_args,
                        span: inner_span,
                    })) if inner_name == "CsvExportSummary"
                        && inner_args.len() == 5
                        && inner_span.end > inner_span.start
                )
        ));
    }
}
