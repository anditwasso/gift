//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;

#[cfg(test)]
mod p1_zero_overload_surface_tests {
    use super::validate_p1_zero_overload_surface;

    #[test]
    fn accepts_clean_p1_zero_overload_program() {
        let src = r#"
// ADR-072 / ADR-073 P-1 合法源码（字符串与注释内的符号不误报）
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
            panic!("预期检测到 P-1 物理边界违规");
        };
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-ATTR:")),
            "应报告 @ 属性违规: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-BLOCK-COMMENT:")),
            "应报告 /* 块注释违规: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-OPT-CHAIN:")),
            "应报告 ?. 可选链违规: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:")),
            "应报告分号违规: {errs:?}"
        );
    }

    #[test]
    fn rejects_legacy_bloated_top_level_declarations() {
        let src = "pub fn a() -> Int { 1 }\nuse std.io\nentity Vault { b: Int }\nstruct S { x: Int }\nlet k = 1\nvar m = 2\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("预期检测到遗留膨胀顶层声明关键字违规");
        };
        assert_eq!(errs.len(), 6, "应精确检出 6 处顶层遗留关键字: {errs:?}");
        for kw in ["`pub`", "`use`", "`entity`", "`struct`", "`let`", "`var`"] {
            assert!(
                errs.iter()
                    .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-LEGACY-DECL:") && e.contains(kw)),
                "缺少对 {kw} 的诊断: {errs:?}"
            );
        }
    }

    #[test]
    fn handles_escaped_quotes_before_forbidden_semicolon() {
        let src = "fn f() -> Str { \"a\\\";b\" };\n";
        let Err(errs) = validate_p1_zero_overload_surface(src) else {
            panic!("预期仅检测到字符串外的尾随分号");
        };
        assert_eq!(errs.len(), 1, "字符串内分号不应误报: {errs:?}");
        assert!(errs[0].starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:1:26:"));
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
            panic!("预期检测到全部目标语言机械税违规");
        };
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-ATTR:")
                    && e.contains("[E-SYN-NO-AT-ATTR]")),
            "应报告 @ 属性与规范码 E-SYN-NO-AT-ATTR: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-LIFETIME:")
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")
                    && e.contains("[E-W2-LIFETIME]")
                    && e.contains("`'a`")),
            "应报告显式生命周期 'a 与规范码 E-SYN-UNEXPECTED-TOKEN / E-W2-LIFETIME: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-LIFETIME:") && e.contains("`'static`")),
            "应报告显式生命周期 'static: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-TURBOFISH:")
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")),
            "应报告 turbofish ::<T> 与规范码 E-SYN-UNEXPECTED-TOKEN: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-ASYNC-AWAIT:")
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")
                    && e.contains("[E-W2-ASYNC]")
                    && e.contains("`async`")),
            "应报告 async 与规范码 E-W2-ASYNC: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-ASYNC-AWAIT:")
                    && e.contains("[E-SYN-UNEXPECTED-TOKEN]")
                    && e.contains("[E-W2-ASYNC]")
                    && e.contains("`await`")),
            "应报告 await 与规范码 E-W2-ASYNC: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:")
                    && e.contains("[E-SYN-FORBIDDEN-SEMICOLON]")),
            "应报告分号与规范码 E-SYN-FORBIDDEN-SEMICOLON: {errs:?}"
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
            errs.iter().any(|e| e.starts_with("E-SYN-LEGACY-LET:") && e.contains("`bind`")),
            "missing let->bind Fix-It: {errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.starts_with("E-SYN-LEGACY-VAR:") && e.contains("`bind`")),
            "missing var->bind Fix-It: {errs:?}"
        );
        assert!(
            errs.iter().any(|e| e.starts_with("E-SYN-LEGACY-IF:") && e.contains("`when`")),
            "missing if->when Fix-It: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-LEGACY-PRINTLN:") && e.contains("Console.write_line")),
            "missing println!->Console.write_line Fix-It: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-LEGACY-RETURN:") && e.contains("tail expression")),
            "missing return Fix-It: {errs:?}"
        );
        assert!(
            errs.iter()
                .any(|e| e.starts_with("E-SYN-LEGACY-WHILE:") && e.contains("`for <cond> by <rank>`")),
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
            panic!("合法 Rust-0 输出（含 &'static str）应通过质量门禁");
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
            panic!("包含 async/await 的 Rust-0 必须被 E-W2-ASYNC 拒绝");
        };
        assert!(
            async_errs.iter().any(|e| e.starts_with("E-W2-ASYNC:")),
            "应报告 E-W2-ASYNC: {async_errs:?}"
        );

        let lifetime_rust0 = r#"
#![forbid(unsafe_code)]
pub fn borrow<'a>(x: &'a i64) -> &'a i64 {
    x
}
"#;
        let Err(lifetime_errs) = enforce_final_rust0_quality_contract(lifetime_rust0) else {
            panic!("包含显式生命周期 'a 的 Rust-0 必须被 E-W2-LIFETIME 拒绝");
        };
        assert!(
            lifetime_errs
                .iter()
                .any(|e| e.starts_with("E-W2-LIFETIME:")),
            "应报告 E-W2-LIFETIME: {lifetime_errs:?}"
        );
    }
}

#[cfg(test)]
mod p1_ll1_cst_parser_tests {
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
            "P-1 type 声明不应产生语法诊断: {:?}",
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
            other => panic!("期望 CstItem::Type(Foo)，实际: {other:?}"),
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
            other => panic!("期望 CstItem::Type(E)，实际: {other:?}"),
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
            other => panic!("期望 CstItem::Type(Pos)，实际: {other:?}"),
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
            other => panic!("期望 CstItem::Type(UserId)，实际: {other:?}"),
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
            other => panic!("期望 CstItem::Fn(f)，实际: {other:?}"),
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
            "完整 P-1 unit/port/fn/for/break/continue 不应产生语法诊断: {:?}",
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
            .filter(|d| d.code == "E-SYN-LOOP-CTRL-OUTSIDE-LOOP")
            .collect();
        assert_eq!(
            loop_ctrl_errs.len(),
            2,
            "循环外 break/continue 应各报 1 条诊断: {:?}",
            cst.diagnostics
        );
    }
}
#[cfg(test)]
mod adr074_syntax_and_lsp_recovery_tests {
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
            "check cond else .Variant(...) 不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 1);

        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("期望 CstItem::Decide，实际: {:?}", cst.items[0]);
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
                    other => panic!("期望 .InvalidAmount(amt)，实际: {other:?}"),
                }
            }
            other => panic!("期望 Stmt::Check，实际: {other:?}"),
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
                other => panic!("期望 .InsufficientFunds(have: bal, need: amt)，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Check，实际: {other:?}"),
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
            other => panic!("期望带 within 的 Stmt::Check，实际: {other:?}"),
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
            "模式尾部 `..` 省略字段不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("期望 CstItem::Decide");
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
                other => panic!("期望 Pattern::Construct(Order(id, ..))，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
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
            other => panic!("期望 Stmt::Match，实际: {other:?}"),
        }

        // 非尾部的 `..` 应报告明确诊断
        let bad_src = "decide bad(o: Order) -> Int {\n    bind Order(.., id) = o\n    id\n}\n";
        let bad_cst = parse(&lex(bad_src).tokens);
        assert!(
            bad_cst
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-PATTERN-REST-NOT-TRAILING"),
            "非尾部 `..` 应报告 E-SYN-PATTERN-REST-NOT-TRAILING: {:?}",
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
            "多维数组索引 `m[i, j]` 不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        let CstItem::Decide(dec) = &cst.items[0] else {
            panic!("期望 CstItem::Decide");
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
                other => panic!("期望二维 Expr::Index，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
        }

        match &dec.body.stmts[1] {
            Stmt::Bind(b) => match &b.value {
                Expr::Index { extra_indices, .. } => {
                    assert_eq!(extra_indices.len(), 2);
                }
                other => panic!("期望三维 Expr::Index，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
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
                other => panic!("期望一维 Expr::Index，实际: {other:?}"),
            },
            other => panic!("期望 Stmt::Bind，实际: {other:?}"),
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
            "always/keep/never ... by Path 不应产生语法诊断: {:?}",
            cst.diagnostics
        );
        assert_eq!(cst.items.len(), 4);

        match &cst.items[0] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Always);
                assert_eq!(inv.name, "non_negative");
                assert_eq!(inv.proof_by.as_deref(), Some("std.proof.Linear"));
            }
            other => panic!("期望 Invariant(Always)，实际: {other:?}"),
        }
        match &cst.items[1] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Keep);
                assert_eq!(inv.name, "conservation");
                assert_eq!(inv.proof_by.as_deref(), Some("proofs.ledger.Conservation"));
            }
            other => panic!("期望 Invariant(Keep)，实际: {other:?}"),
        }
        match &cst.items[2] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Never);
                assert_eq!(inv.name, "overflow");
                assert_eq!(inv.proof_by.as_deref(), Some("BoundCheck"));
            }
            other => panic!("期望 Invariant(Never)，实际: {other:?}"),
        }
        match &cst.items[3] {
            CstItem::Invariant(inv) => {
                assert_eq!(inv.kind, InvariantKind::Always);
                assert_eq!(inv.name, "plain_rule");
                assert_eq!(inv.proof_by, None);
            }
            other => panic!("期望无 by 的 Invariant(Always)，实际: {other:?}"),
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
            "LSP 残缺成员访问不应丢弃函数体或后续顶层项: {:?}",
            cst.items
        );
        let incomplete_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == "E-SYN-INCOMPLETE-MEMBER-ACCESS")
            .collect();
        assert_eq!(
            incomplete_errs.len(),
            2,
            "两处残缺 `expr.` 均应记录恢复诊断: {:?}",
            cst.diagnostics
        );

        let CstItem::Fn(f) = &cst.items[0] else {
            panic!("期望 CstItem::Fn");
        };
        assert_eq!(
            f.body.stmts.len(),
            3,
            "后续语句不应被丢弃: {:?}",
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
            panic!("期望 CstItem::Decide");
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
            "LSP 残缺前导点变体不应丢弃任何函数体: {:?}",
            cst.items
        );
        let incomplete_errs: Vec<_> = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == "E-SYN-INCOMPLETE-LEADING-DOT-VARIANT")
            .collect();
        assert_eq!(
            incomplete_errs.len(),
            3,
            "三处残缺 `== .` / `else .` 均应记录恢复诊断: {:?}",
            cst.diagnostics
        );

        let CstItem::Fn(f) = &cst.items[0] else {
            panic!("期望 CstItem::Fn");
        };
        assert_eq!(
            f.body.stmts.len(),
            2,
            "后续语句不应被丢弃: {:?}",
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
            panic!("期望 CstItem::Decide(1)");
        };
        assert_eq!(d1.body.stmts.len(), 2, "else . 后面的 .Ok(x) 不应被丢弃");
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
            panic!("期望 CstItem::Decide(2)");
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
            cst.diagnostics.iter().any(|d| d.code == "E-SYN-MAX-DEPTH"),
            "200 层嵌套应触发 E-SYN-MAX-DEPTH，实际诊断: {:?}",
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
                .any(|d| d.code == "E-SYN-CHAINED-COMPARISON"),
            "链式比较 `a < b < c` 应触发 E-SYN-CHAINED-COMPARISON，实际诊断: {:?}",
            cst.diagnostics
        );

        let ok_src = "fn good_cmp(a: Int, b: Int, c: Int) -> Bool { a < b && b < c }";
        let ok_lex = lex(ok_src);
        assert!(ok_lex.diagnostics.is_empty(), "{:?}", ok_lex.diagnostics);
        let ok_cst = parse(&ok_lex.tokens);
        assert!(
            ok_cst.diagnostics.is_empty(),
            "显式 `&&` 连接的比较不应报错: {:?}",
            ok_cst.diagnostics
        );
    }
}

#[cfg(test)]
mod p1_generics_and_variant_payload_tests {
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
                .any(|d| d.code == "E-TYP-NON-EXHAUSTIVE-MATCH"),
            "expected E-TYP-NON-EXHAUSTIVE-MATCH, got {:?}",
            cst.diagnostics
        );
        let impure_count = cst
            .diagnostics
            .iter()
            .filter(|d| d.code == "E-EFF-CORE-M0-IMPURE")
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
                .any(|d| d.code == "E-SYN-DUP-FIELD"),
            "expected E-SYN-DUP-FIELD on duplicate unit field, got {:?}",
            cst_dup_unit.diagnostics
        );

        let dup_type = lex("type Account { id: Int, id: Int }");
        let cst_dup_type = parse(&dup_type.tokens);
        assert!(
            cst_dup_type
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-DUP-FIELD"),
            "expected E-SYN-DUP-FIELD on duplicate type field, got {:?}",
            cst_dup_type.diagnostics
        );

        let dup_ctor = lex("decide f() -> Int { Vault(a: 1, a: 2) }");
        let cst_dup_ctor = parse(&dup_ctor.tokens);
        assert!(
            cst_dup_ctor
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-DUP-FIELD"),
            "expected E-SYN-DUP-FIELD on duplicate named arg, got {:?}",
            cst_dup_ctor.diagnostics
        );

        let trailing = lex("decide f() -> () { run(1) { 2 } }");
        let cst_trailing = parse(&trailing.tokens);
        assert!(
            cst_trailing
                .diagnostics
                .iter()
                .any(|d| d.code == "E-SYN-TRAILING-CLOSURE-FORBIDDEN"),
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
