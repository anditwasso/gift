// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)
#![forbid(unsafe_code)]

//! Gift P-1 self-hosting Crucible end-to-end test suite (ADR-063 / ADR-064).
//!
//! Coverage:
//!
//!   Crucible #1: Lexical state machine (bounded `for ... by ... within ...`, `Set([...])`, `[k: v]`, `match` single `_`, `break`/`continue`, `_helper` module-private visibility);
//!
//!   Crucible #2: Account ledger state transitions (`Vault(k: v)` FE-01, `always`/`keep`/`never` invariants, `<-`/`+=`/`-=`, `round half_even`, `[:]`);
//!
//!   Crucible #3: Timeout-bounded validated rule engine (`port ... within`, `check ... within ... else { Never }`, `else`-less `Unit`-typed `when`);
//!
//!   Negative red-line regression tests (22 P-1 keywords SSOT with legacy 14-keyword compatibility subset lock, <=44 productions, forbidding `?.`, `:` indented blocks, trailing closures, non-`Never` check else, and `break` outside loops).

use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_BLOCK_BRACE_ONLY, ERR_E_SYN_FORBIDDEN_OPT_CHAIN,
    ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE, ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP,
    ERR_E_TYP_GUARD_MUST_BE_NEVER, ERR_E_TYP_WHEN_MISSING_ELSE,
};

use crate::unified_cst::{GRAMMAR_PRODUCTION_COUNT, parse};
use crate::unified_direct_lower::{HirItem, HirModule, emit_rust0, lower_program};
use crate::unified_lexer::{GLOBAL_KEYWORDS, Visibility, lex};

fn compile_pipeline(src: &str) -> (HirModule, String) {
    let lex_out = lex(src);
    assert!(
        lex_out.diagnostics.is_empty(),
        "lexer errors: {:?}",
        lex_out.diagnostics
    );
    let cst = parse(&lex_out.tokens);
    assert!(
        cst.diagnostics.is_empty(),
        "parser errors: {:?}",
        cst.diagnostics
    );
    let hir = lower_program(&cst);
    assert!(
        hir.diagnostics.is_empty(),
        "lowering errors: {:?}",
        hir.diagnostics
    );
    let rust0 = emit_rust0(&hir);
    (hir, rust0)
}

/// Crucible #1: Self-hosting lexical state machine.
const CRUCIBLE_LEXER_FSM: &str = r#"
unit LexCursor(pos: Int, emitted: Int, state: Str)


decide _classify_keyword(word: Str) -> Str {
    bind keywords = Set(["always", "keep", "never", "when", "else", "check", "match", "for"])
    when keywords.contains(word) {
        "KW"
    } else {
        "IDENT"
    }
}


decide scan_stream(limit: Int, sample: Str) -> LexCursor within 200ms {
    bind cursor = LexCursor(pos: 0, emitted: 0, state: "START")
    bind counts = ["KW": 0, "IDENT": 0]


    for idx in 0..limit by 1 within 1024 {
        check idx < limit else {
            break
        }
        bind tag = _classify_keyword(sample)
        when tag == "KW" {
            cursor.emitted += 1
        }
        match tag {
            "KW" => {
                cursor.state <- "IN_KW"
                cursor.pos += 1
            },
            "IDENT" => {
                cursor.state <- "IN_IDENT"
                cursor.pos += 1
                continue
            },
            _ => {
                break
            }
        }
    }
    cursor
}
"#;

/// Crucible #2: Account ledger state transitions.
const CRUCIBLE_LEDGER_TRANSITION: &str = r#"
unit Vault(owner: Str, balance: Int, frozen: Bool)


port audit_transfer(from: Str, to: Str, amount: Int) -> () within 100ms


always vault_non_negative {
    true
}


keep supply_invariant {
    true
}


never negative_balance_allowed {
    false
}


decide _compute_fee(amount: Int) -> Int round half_even {
    amount / 100
}


decide apply_transfer(src: Vault, dst: Vault, amount: Int) -> Vault round half_even {
    check amount > 0 else {
        reject("amount_must_be_positive")
    }
    check !src.frozen else {
        reject("source_vault_frozen")
    }
    bind fee = _compute_fee(amount)
    bind total_debit = amount + fee
    check src.balance >= total_debit else {
        reject("insufficient_balance")
    }


    bind next_src = Vault(owner: src.owner, balance: src.balance, frozen: false)
    bind tags = ["kind": "transfer"]


    next_src.balance -= total_debit
    dst.balance += amount
    audit_transfer(src.owner, dst.owner, amount)
    next_src
}
"#;

/// Crucible #3: Timeout-bounded validated rule engine.
const CRUCIBLE_RULE_ENGINE: &str = r#"
unit RuleContext(account_id: Str, score: Int, flagged: Bool)
unit RuleVerdict(passed: Bool, penalty: Int, reason: Str)


port fetch_risk_score(account_id: Str) -> Int within 250ms
port halt_pipeline(reason: Str) -> Never


decide _score_penalty(score: Int) -> Int {
    when score > 80 {
        50
    } else when score > 50 {
        20
    } else {
        0
    }
}


decide evaluate_rules(ctx: RuleContext, rules: List<Str>, limit: Int) -> RuleVerdict within 500ms round half_up {
    bind critical_set = Set(["AML", "KYC", "SANCTION"])
    bind verdict = RuleVerdict(passed: true, penalty: 0, reason: "ok")
    bind live_score = fetch_risk_score(ctx.account_id)


    for rule in rules within 64 {
        check live_score <= limit within 50ms else {
            halt_pipeline("risk_limit_exceeded")
        }
        when critical_set.contains(rule) {
            verdict.penalty += _score_penalty(live_score)
        }
        when verdict.penalty >= 50 {
            verdict.passed <- false
            verdict.reason <- "high_penalty"
            break
        }
    }


    verdict
}
"#;

#[test]
fn crucible_01_lexer_fsm_end_to_end() {
    let (hir, rust0) = compile_pipeline(CRUCIBLE_LEXER_FSM);
    assert_eq!(hir.items.len(), 3);

    // Verify FE-04: _classify_keyword is module-private and scan_stream is public
    match &hir.items[1] {
        HirItem::Decide(d) => {
            assert_eq!(d.name, "_classify_keyword");
            assert_eq!(d.visibility, Visibility::ModulePrivate);
        }
        other => panic!("expected Decide, got {:?}", other),
    }
    match &hir.items[2] {
        HirItem::Decide(d) => {
            assert_eq!(d.name, "scan_stream");
            assert_eq!(d.visibility, Visibility::Public);
        }
        other => panic!("expected Decide, got {:?}", other),
    }

    assert!(rust0.contains("pub(crate) fn _classify_keyword"));
    assert!(rust0.contains("BTreeSet::from"));
    assert!(rust0.contains("let mut __fuel: i64 = 1024;"));
    assert!(rust0.contains("cursor.state = \"IN_KW\".to_string();"));
}

#[test]
fn crucible_02_ledger_transition_end_to_end() {
    let (hir, rust0) = compile_pipeline(CRUCIBLE_LEDGER_TRANSITION);
    assert_eq!(hir.items.len(), 7);
    assert!(rust0.contains("pub(crate) fn _compute_fee"));
    assert!(rust0.contains("// decide round: half_even"));
    assert!(
        rust0.contains("Vault { owner: src.owner.clone(), balance: src.balance, frozen: false }"),
        "Vault constructor emission mismatch: {rust0}"
    );
    assert!(rust0.contains("next_src.balance -= total_debit;"));
    assert!(rust0.contains("dst.balance += amount;"));
}

#[test]
fn crucible_03_rule_engine_timeout_and_check_end_to_end() {
    let (hir, rust0) = compile_pipeline(CRUCIBLE_RULE_ENGINE);
    assert_eq!(hir.items.len(), 6);
    assert!(
        rust0.contains("/// within: 250u64 /* 250ms */"),
        "Zone C port timeout budget must be emitted as a doc comment on the stub:
{rust0}"
    );
    assert!(rust0.contains("// decide within: 500u64 /* 500ms */"));
    assert!(rust0.contains("// check within: 50u64 /* 50ms */"));
    assert!(rust0.contains("halt_pipeline(\"risk_limit_exceeded\".to_string())"));
    assert!(rust0.contains("verdict.passed = false;"));
}

#[test]
fn spec_locks_keyword_count_and_ll1_production_budget() {
    assert_eq!(
        GLOBAL_KEYWORDS.len(),
        14,
        "must freeze at exactly 14 global keywords"
    );
    const {
        assert!(
            GRAMMAR_PRODUCTION_COUNT <= 44,
            "LL(1) production count must be <= 44"
        );
    }
}

#[test]
fn rejects_forbidden_optional_chaining_syntax() {
    let lex_out = lex("decide f(x: Int) -> Int { x?.value }");
    assert!(
        lex_out
            .diagnostics
            .iter()
            .any(|d| d.code == ERR_E_SYN_FORBIDDEN_OPT_CHAIN),
        "must reject `?.` optional chaining, got diagnostics: {:?}",
        lex_out.diagnostics
    );
}

#[test]
fn rejects_colon_indentation_block_syntax() {
    let lex_out = lex("decide f(x: Int) -> (): x");
    assert!(lex_out.diagnostics.is_empty());
    let cst = parse(&lex_out.tokens);
    assert!(
        cst.diagnostics
            .iter()
            .any(|d| d.code == ERR_E_SYN_BLOCK_BRACE_ONLY),
        "must reject `:` indentation block, got diagnostics: {:?}",
        cst.diagnostics
    );
}

#[test]
fn rejects_trailing_closure_syntax() {
    let lex_out = lex("decide f() -> () { run(1) { 2 } }");
    assert!(lex_out.diagnostics.is_empty());
    let cst = parse(&lex_out.tokens);
    assert!(
        cst.diagnostics
            .iter()
            .any(|d| d.code == ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE),
        "must reject trailing closure, got diagnostics: {:?}",
        cst.diagnostics
    );
}

#[test]
fn rejects_check_else_non_never_and_when_without_else_non_unit() {
    let src = r#"
    decide bad(x: Int) -> () {
        check x > 0 else {
            42
        }
        when x > 1 {
            99
        }
    }
    "#;
    let lex_out = lex(src);
    assert!(lex_out.diagnostics.is_empty());
    let cst = parse(&lex_out.tokens);
    assert!(cst.diagnostics.is_empty());
    let hir = lower_program(&cst);

    assert!(
        hir.diagnostics
            .iter()
            .any(|d| d.code == ERR_E_TYP_GUARD_MUST_BE_NEVER),
        "non-Never `check else` must error, got diagnostics: {:?}",
        hir.diagnostics
    );
    assert!(
        hir.diagnostics
            .iter()
            .any(|d| d.code == ERR_E_TYP_WHEN_MISSING_ELSE),
        "non-Unit `when` without `else` must error, got diagnostics: {:?}",
        hir.diagnostics
    );
}

#[test]
fn rejects_loop_control_outside_for_loop() {
    let lex_out = lex("decide bad() -> () { break }");
    assert!(lex_out.diagnostics.is_empty());
    let cst = parse(&lex_out.tokens);
    assert!(
        cst.diagnostics
            .iter()
            .any(|d| d.code == ERR_E_SYN_LOOP_CTRL_OUTSIDE_LOOP),
        "`break` outside loop must error, got diagnostics: {:?}",
        cst.diagnostics
    );
}
