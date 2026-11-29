//! @spec(SPEC-M2)
//! Unit tests for Stage 1 -> Stage 2 CST/HIR lowering and cross-module linking.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::cross_module_linker::{
    ERR_PKG_CYCLE, ERR_PKG_PRIVATE_ACCESS, ERR_PKG_UNRESOLVED_MODULE, ERR_PKG_UNRESOLVED_SYMBOL,
};
use crate::diagnostic_catalog_ssot::ERR_E_SYN_NO_AT_ATTR;

const ERR_E_PKG_DUPLICATE_MODULE: &str = "E-PKG-DUPLICATE-MODULE";

#[test]
fn test_single_file_lowering_success() {
    let files = vec![SourceFile {
        path: "src/vault.gift".to_string(),
        content: r#"
module finance.vault;

use std.collections;

type Account = { balance: Int, limit: Int };
type TxKind = Deposit | Withdraw;

design Vault {
    state balance: Int = 100;
    on Deposit(amt: Int) when amt > 0 {
        balance = balance + amt;
    }
    spec must balance >= 0;
}

pub fn net_amount(gross: Int, fee: Int) -> Int {
    gross -? fee
}
"#
        .to_string(),
    }];

    let ws = lower_sources_to_resolved(&files)
        .expect("valid single-file Gift program should resolve cleanly");

    assert_eq!(ws.topo_order, vec!["finance.vault".to_string()]);
    assert_eq!(ws.units.len(), 1);

    let unit = ws
        .units
        .get("finance.vault")
        .expect("module finance.vault should be indexed");
    assert_eq!(unit.file, "src/vault.gift");
    assert_eq!(unit.program.records.len(), 1);
    assert_eq!(unit.program.enums.len(), 1);
    assert_eq!(unit.program.designs.len(), 1);
    assert_eq!(unit.program.functions.len(), 1);

    assert!(
        ws.linked
            .resolved_table
            .contains_key(&("finance.vault".to_string(), "net_amount".to_string()))
    );
    assert!(
        ws.linked
            .resolved_table
            .contains_key(&("finance.vault".to_string(), "Vault".to_string()))
    );
}

#[test]
fn test_multi_file_topological_linking() {
    let files = vec![
        SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module app.main;

use core.math.add_checked;
use core.ledger;

pub fn run() -> Int {
    let sum = add_checked(40, 2);
    apply_fee(sum, 2)
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/ledger.gift".to_string(),
            content: r#"
module core.ledger;

use core.math.add_checked;

pub type Entry = { amount: Int };

pub fn apply_fee(amount: Int, fee: Int) -> Int {
    add_checked(amount, -fee)
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/math.gift".to_string(),
            content: r#"
module core.math;

pub fn add_checked(a: Int, b: Int) -> Int {
    a +? b
}
"#
            .to_string(),
        },
    ];

    let ws = lower_sources_to_resolved(&files)
        .expect("acyclic multi-file workspace should link in topological order");

    assert_eq!(
        ws.topo_order,
        vec![
            "core.math".to_string(),
            "core.ledger".to_string(),
            "app.main".to_string(),
        ]
    );
    assert_eq!(ws.units.len(), 3);
    assert!(ws.linked.call_edges.contains(&(
        "core.ledger".to_string(),
        "core.math::add_checked".to_string()
    )));
    assert!(
        ws.linked
            .call_edges
            .contains(&("app.main".to_string(), "core.math::add_checked".to_string()))
    );
    assert!(
        ws.linked
            .call_edges
            .contains(&("app.main".to_string(), "core.ledger::apply_fee".to_string()))
    );
}

#[test]
fn test_syntax_error_recovery_multi_diagnostics() {
    let files = vec![SourceFile {
        path: "src/broken.gift".to_string(),
        content: r#"
module broken.sample

@pure
fn missing_body(x: Int) -> Int
"#
        .to_string(),
    }];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("malformed file must fail with multi-error diagnostics");

    assert!(
        errs.len() >= 2,
        "expected multiple recovered syntax diagnostics, got {}: {errs:?}",
        errs.len()
    );
    assert!(
        errs.iter().any(|d| d.code == ERR_E_SYN_NO_AT_ATTR),
        "expected E-SYN-NO-AT-ATTR in diagnostics: {errs:?}"
    );
    assert!(
        errs.iter()
            .all(|d| d.file == "src/broken.gift" && !d.fix_hint.is_empty() && d.witness.is_some()),
        "every diagnostic must carry file path, witness, and actionable fix_hint"
    );
}

#[test]
fn test_cyclic_import_rejection() {
    let files = vec![
        SourceFile {
            path: "src/alpha.gift".to_string(),
            content: r#"
module pkg.alpha;

use pkg.beta.from_beta;

pub fn from_alpha() -> Int {
    from_beta()
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/beta.gift".to_string(),
            content: r#"
module pkg.beta;

use pkg.alpha.from_alpha;

pub fn from_beta() -> Int {
    from_alpha()
}
"#
            .to_string(),
        },
    ];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("cyclic imports between modules must be rejected");

    assert!(
        errs.iter().any(|d| d.code == ERR_PKG_CYCLE),
        "expected {ERR_PKG_CYCLE} diagnostic, got: {errs:?}"
    );
    let cycle_diag = errs
        .iter()
        .find(|d| d.code == ERR_PKG_CYCLE)
        .expect("cycle diagnostic present");
    assert_eq!(cycle_diag.stage, "stage1_link");
    assert!(cycle_diag.witness.is_some());
}

#[test]
fn test_private_visibility_rejection() {
    let files = vec![
        SourceFile {
            path: "src/secret.gift".to_string(),
            content: r#"
module bank.secret;

pub fn public_api(x: Int) -> Int {
    internal_key(x)
}

fn internal_key(x: Int) -> Int {
    x + 1
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/caller.gift".to_string(),
            content: r#"
module app.caller;

use bank.secret.internal_key;

pub fn exploit() -> Int {
    internal_key(10)
}
"#
            .to_string(),
        },
    ];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("importing a private function must fail visibility check");

    assert!(
        errs.iter().any(|d| d.code == ERR_PKG_PRIVATE_ACCESS),
        "expected {ERR_PKG_PRIVATE_ACCESS} diagnostic, got: {errs:?}"
    );
}

#[test]
fn test_unresolved_module_rejection() {
    let files = vec![SourceFile {
        path: "src/app.gift".to_string(),
        content: r#"
module app.entry;

use missing.dep.helper;

pub fn main() -> Int {
    1
}
"#
        .to_string(),
    }];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("importing an absent module must fail with E-PKG-UNRESOLVED-MODULE");

    assert!(
        errs.iter().any(|d| d.code == ERR_PKG_UNRESOLVED_MODULE),
        "expected {ERR_PKG_UNRESOLVED_MODULE}, got: {errs:?}"
    );
}

#[test]
fn test_duplicate_module_declaration_rejected() {
    let files = vec![
        SourceFile {
            path: "src/first.gift".to_string(),
            content: "module dup.mod; pub fn a() -> Int { 1 }".to_string(),
        },
        SourceFile {
            path: "src/second.gift".to_string(),
            content: "module dup.mod; pub fn b() -> Int { 2 }".to_string(),
        },
    ];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("duplicate module declarations must be rejected");

    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].code, ERR_E_PKG_DUPLICATE_MODULE);
    assert_eq!(errs[0].file, "src/second.gift");
}

#[test]
fn test_proof_witness_and_fix_hint_for_at_attribute() {
    let files = vec![SourceFile {
        path: "src/at_attr.gift".to_string(),
        content: "\u{FEFF}module demo.attr;\r\n@pure\r\npub fn calc(x: Int) -> Int { x +? 1 }\r\n"
            .to_string(),
    }];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("@ attribute must be rejected with proof-level witness and fix hint");

    let at_diag = errs
        .iter()
        .find(|d| d.code == ERR_E_SYN_NO_AT_ATTR)
        .expect("E-SYN-NO-AT-ATTR diagnostic must be emitted");

    let witness = at_diag
        .witness
        .as_deref()
        .expect("E-SYN-NO-AT-ATTR must carry witness");
    assert!(
        witness.contains("@pure"),
        "witness should capture offending `@pure` snippet, got: {witness}"
    );
    assert!(
        at_diag.derivation.len() >= 3,
        "derivation chain must include proof-level steps, got: {:?}",
        at_diag.derivation
    );
    assert!(
        at_diag.fix_hint.contains("zero-`@`"),
        "fix_hint must be specific to E-SYN-NO-AT-ATTR, got: {}",
        at_diag.fix_hint
    );
}

#[test]
fn test_proof_witness_and_fix_hint_for_cyclic_imports() {
    let files = vec![
        SourceFile {
            path: "src/a.gift".to_string(),
            content: "module ring.a; use ring.b.fb; pub fn fa() -> Int { fb() }".to_string(),
        },
        SourceFile {
            path: "src/b.gift".to_string(),
            content: "module ring.b; use ring.c.fc; pub fn fb() -> Int { fc() }".to_string(),
        },
        SourceFile {
            path: "src/c.gift".to_string(),
            content: "module ring.c; use ring.a.fa; pub fn fc() -> Int { fa() }".to_string(),
        },
    ];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("3-module cycle must fail with exact cycle counterexample");

    let cycle_diag = errs
        .iter()
        .find(|d| d.code == ERR_PKG_CYCLE)
        .expect("E-PKG-CYCLE diagnostic must be emitted");
    let witness = cycle_diag
        .witness
        .as_deref()
        .expect("E-PKG-CYCLE must carry exact cycle path witness");
    assert!(
        witness.contains(" -> ")
            && witness.contains("ring.a")
            && witness.contains("ring.b")
            && witness.contains("ring.c"),
        "cycle witness must list full cycle path, got: {witness}"
    );
    assert!(
        cycle_diag
            .derivation
            .iter()
            .any(|step| step.contains("participating files:")),
        "derivation must list participating files, got: {:?}",
        cycle_diag.derivation
    );
    assert!(
        cycle_diag.fix_hint.contains("acyclic DAG"),
        "fix_hint must give cycle-breaking guidance, got: {}",
        cycle_diag.fix_hint
    );
}

#[test]
fn test_proof_witness_and_fix_hint_for_unresolved_imports() {
    let files = vec![
        SourceFile {
            path: "src/provider.gift".to_string(),
            content: "module core.provider; pub fn real_fn() -> Int { 7 }".to_string(),
        },
        SourceFile {
            path: "src/consumer.gift".to_string(),
            content: r#"
module app.consumer;
use ghost.mod.missing;
use core.provider.nonexistent_fn;
pub fn run() -> Int { 1 }
"#
            .to_string(),
        },
    ];

    let errs = lower_sources_to_resolved(&files)
        .expect_err("unresolved module and unresolved symbol must both emit witnesses");

    let mod_diag = errs
        .iter()
        .find(|d| d.code == ERR_PKG_UNRESOLVED_MODULE)
        .expect("E-PKG-UNRESOLVED-MODULE must be emitted");
    let mod_witness = mod_diag
        .witness
        .as_deref()
        .expect("E-PKG-UNRESOLVED-MODULE must carry witness");
    assert!(
        mod_witness.contains("ghost.mod") && mod_witness.contains("core.provider"),
        "unresolved module witness must name missing and available modules, got: {mod_witness}"
    );
    assert!(
        mod_diag.fix_hint.contains("module ghost.mod;"),
        "fix_hint must be specific to missing module, got: {}",
        mod_diag.fix_hint
    );

    let sym_diag = errs
        .iter()
        .find(|d| d.code == ERR_PKG_UNRESOLVED_SYMBOL)
        .expect("E-PKG-UNRESOLVED-SYMBOL must be emitted");
    let sym_witness = sym_diag
        .witness
        .as_deref()
        .expect("E-PKG-UNRESOLVED-SYMBOL must carry witness");
    assert!(
        sym_witness.contains("core.provider::nonexistent_fn") && sym_witness.contains("real_fn"),
        "unresolved symbol witness must include candidate exports, got: {sym_witness}"
    );
    assert!(
        sym_diag.fix_hint.contains("core.provider::nonexistent_fn"),
        "fix_hint must reference the missing qualified symbol, got: {}",
        sym_diag.fix_hint
    );
}

#[test]
fn test_multi_file_topological_order_symbol_inspection_and_visibility_audit() {
    let clean_files = vec![
        SourceFile {
            path: "src/top.gift".to_string(),
            content: r#"
module app.top;
use mid.service.compute;
pub fn entry() -> Int { compute(5) }
"#
            .to_string(),
        },
        SourceFile {
            path: "src/mid.gift".to_string(),
            content: r#"
module mid.service;
use base.ops.double;
pub fn compute(x: Int) -> Int { double(x) +? 1 }
"#
            .to_string(),
        },
        SourceFile {
            path: "src/base.gift".to_string(),
            content: r#"
module base.ops;
pub fn double(x: Int) -> Int { x +? x }
"#
            .to_string(),
        },
    ];

    let ws = lower_sources_with_visibility_audit(&clean_files)
        .expect("properly `pub`-exported DAG must pass strict visibility audit");
    assert_eq!(
        ws.topo_order,
        vec![
            "base.ops".to_string(),
            "mid.service".to_string(),
            "app.top".to_string(),
        ]
    );

    let table = inspect_workspace_symbol_table(&ws);
    assert_eq!(table.len(), 3);
    assert_eq!(table["base.ops"][0].name, "double");
    assert_eq!(table["base.ops"][0].file, "src/base.gift");
    assert_eq!(table["base.ops"][0].visibility, Visibility::Pub);

    // Under strict visibility audit, a module with zero `pub` keywords keeps
    // its functions strictly `Private` and rejects cross-module imports.
    let unexported_files = vec![
        SourceFile {
            path: "src/internal.gift".to_string(),
            content: "module core.internal; fn secret_step(x: Int) -> Int { x +? 1 }".to_string(),
        },
        SourceFile {
            path: "src/client.gift".to_string(),
            content: "module app.client; use core.internal.secret_step; pub fn go() -> Int { secret_step(2) }"
                .to_string(),
        },
    ];

    let audit_errs = lower_sources_with_visibility_audit(&unexported_files)
        .expect_err("strict visibility audit must reject unannotated cross-module access");
    let priv_diag = audit_errs
        .iter()
        .find(|d| d.code == ERR_PKG_PRIVATE_ACCESS)
        .expect("E-PKG-PRIVATE-ACCESS must be emitted under strict audit");
    let priv_witness = priv_diag
        .witness
        .as_deref()
        .expect("E-PKG-PRIVATE-ACCESS must carry visibility counterexample witness");
    assert!(
        priv_witness.contains("core.internal::secret_step")
            && priv_witness.contains("src/internal.gift"),
        "visibility witness must identify symbol and defining file, got: {priv_witness}"
    );
    assert!(
        priv_diag.fix_hint.contains("`pub`"),
        "fix_hint must explain how to promote visibility, got: {}",
        priv_diag.fix_hint
    );
}

#[test]
fn test_p1_stage1_hir_lowering_valid_program() {
    let src = r#"
// ADR-072 / ADR-073 valid P-1 source
unit USD
type Order(id: Int, amount: Int)
type Receipt(ok: Bool)

port Ledger {
    fn record(x: Int) -> Bool
}

fn settle(o: Order) -> Int {
    bind next = o.amount + 1
    when next > 0 {
        next
    } else {
        decide("reject")
    }
}

decide RiskPolicy {
    when true {
        true
    } else {
        false
    }
}
"#;
    let out = lower_p1_source_to_stage1_hir("finance.p1_ledger", src)
        .expect("valid P-1 program should pass Stage 1 CST->HIR lowering bridge");
    assert_eq!(out.module_name, "finance.p1_ledger");
    assert_eq!(out.type_count, 2);
    assert_eq!(out.fn_count, 1);
    assert_eq!(out.unit_count, 1);
    assert_eq!(out.port_count, 1);
    assert_eq!(out.decide_count, 1);
    assert!(out.keyword_audit_ok);
    assert!(out.diagnostics.is_empty());
}

#[test]
fn test_p1_stage1_hir_rejects_semicolon_and_at_attr() {
    let with_semicolon = "fn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
    let semi_errs = lower_p1_source_to_stage1_hir("bad.semi", with_semicolon)
        .expect_err("P-1 Stage 1 must reject forbidden semicolon `;`");
    assert!(
        semi_errs
            .iter()
            .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:")),
        "expected semicolon violation diagnostic: {semi_errs:?}"
    );

    let with_at = "@pure\nfn bad_attr() -> Int {\n    1\n}\n";
    let at_errs = lower_p1_source_to_stage1_hir("bad.attr", with_at)
        .expect_err("P-1 Stage 1 must reject forbidden `@` attribute");
    assert!(
        at_errs
            .iter()
            .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-ATTR:")),
        "expected P-1 `@` surface violation diagnostic: {at_errs:?}"
    );
    assert!(
        at_errs.iter().any(|e| e.starts_with("E-SYN-NO-AT-ATTR:")),
        "expected lexer-level `@` rejection diagnostic: {at_errs:?}"
    );

    let with_legacy = "pub fn legacy() -> Int {\n    1\n}\n";
    let legacy_errs = lower_p1_source_to_stage1_hir("bad.legacy", with_legacy)
        .expect_err("P-1 Stage 1 must reject legacy top-level keywords");
    assert!(
        legacy_errs
            .iter()
            .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-LEGACY-DECL:")),
        "expected legacy top-level keyword violation diagnostic: {legacy_errs:?}"
    );
}

#[test]
fn test_p1_stage1_hir_populates_real_lowered_program_and_direct_api() {
    let src = r#"
unit USD
type Order { id: Int, amount: Int }
type Status = Pending | Settled
port audit_log(msg: Str) -> Unit
fn settle(o: Order) -> Int ! audit_log {
    bind next = o.amount + 1
    next
}
decide add_one(x: Int) -> Int {
    x + 1
}
always non_negative {
    1 >= 0
}
"#;
    let out = lower_p1_source_to_stage1_hir("finance.p1_direct", src)
        .expect("standard P-1 source should pass Stage 1 CST->Program typed lowering");
    assert_eq!(out.type_count, 2);
    assert_eq!(out.fn_count, 1);
    assert_eq!(out.unit_count, 1);
    assert_eq!(out.port_count, 1);
    assert_eq!(out.decide_count, 1);
    let prog = out
        .lowered_program
        .as_ref()
        .expect("lowered_program must be populated with real Program IR");
    assert_eq!(prog.records.len(), 2);
    assert_eq!(prog.enums.len(), 1);
    assert_eq!(prog.effects.len(), 1);
    assert_eq!(prog.functions.len(), 2);
    assert_eq!(prog.designs.len(), 1);

    let direct = lower_p1_source_to_program(src)
        .expect("lower_p1_source_to_program should return typed Program");
    assert_eq!(&direct, prog);

    let err = lower_p1_source_to_program(
        "fn bad() -> Int {
    bind x = 1;
    x
}
",
    )
    .expect_err("lower_p1_source_to_program must reject forbidden semicolon");
    assert!(
        err.iter()
            .any(|e| e.starts_with("E-SYN-P1-FORBIDDEN-SEMICOLON:")),
        "expected semicolon diagnostic, got: {err:?}"
    );
}

#[test]
fn test_p1_stage1_hir_propagates_direct_lowering_errors() {
    let malformed = "fn broken( -> Int {
    1
}
";
    let errs = lower_p1_source_to_stage1_hir("bad.direct_lower", malformed).expect_err(
        "Stage 1 HIR must propagate lower_p1_source_direct errors instead of swallowing them",
    );
    assert!(
        !errs.is_empty(),
        "expected non-empty diagnostics propagated from lower_p1_source_direct"
    );
}
