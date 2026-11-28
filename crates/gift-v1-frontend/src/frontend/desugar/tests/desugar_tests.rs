// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)

use super::*;
use gift_vm::{VmOutcome, vm_run};

use crate::diagnostic_catalog_ssot::ERR_E_VER_WALL2_REJECTED;
const ERR_DESUGAR_AMBIGUOUS_VARIANT: &str = "E-DESUGAR-AMBIGUOUS-VARIANT";
const ERR_DESUGAR_MALFORMED_CLOSURE: &str = "E-DESUGAR-MALFORMED-CLOSURE";
const ERR_DESUGAR_MALFORMED_GUARD: &str = "E-DESUGAR-MALFORMED-GUARD";
const ERR_DESUGAR_UNKNOWN_RECORD_SPREAD: &str = "E-DESUGAR-UNKNOWN-RECORD-SPREAD";
const ERR_TYP_GENERIC_ARITY: &str = "E-TYP-GENERIC-ARITY";
const ERR_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_VER_CONSERVATION_VIOLATED: &str = "E-VER-CONSERVATION-VIOLATED";

#[test]
fn canonical_source_is_byte_for_byte_untouched_and_comments_strings_ignored() {
    let src = r#"// Comment with sugar: x |> foo |> |y| y +? 1
/* Block comment: match k { .A | .B when true => Ledger { ..l, x: 1 } } */
type Ledger = { from_bal: Int, to_bal: Int };
type TxKind = Transfer | Fee | Refund;

fn sample_str() -> Int {
    let msg = "x |> foo |> |y| y +? 1; Ledger { ..l, a: 1 }; .Transfer";
    0
}

fn main() -> Int {
    let k = TxKind.Transfer;
    match k {
        TxKind.Transfer => 10,
        TxKind.Fee => 20,
        TxKind.Refund => 30,
    }
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.canonical_source, src);
    assert_eq!(report.pipes_rewritten, 0);
    assert_eq!(report.closures_inlined, 0);
    assert_eq!(report.or_patterns_expanded, 0);
    assert_eq!(report.record_spreads_expanded, 0);
    assert_eq!(report.dot_variants_resolved, 0);
    assert_eq!(report.guarded_arms_noted, 0);
    assert_eq!(report.nary_conserves_desugared, 0);

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    let instrs = crate::lower_main_to_vm(&prog).unwrap();
    let (outcome, _) = vm_run(&instrs, 1000);
    assert_eq!(outcome, VmOutcome::Halted(10));
}

#[test]
fn desugars_pipe_operator_with_and_without_extra_args_and_executes() {
    let src = r#"
fn double(x: Int) -> Int {
    x *? 2
}
fn add(x: Int, y: Int) -> Int {
    x +? y
}
fn main() -> Int {
    let v = 5
        |> double
        |> add(7)
        |> double;
    v
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.pipes_rewritten, 3);
    assert_eq!(report.closures_inlined, 0);
    assert!(!report.canonical_source.contains("|>"));
    assert!(
        report
            .canonical_source
            .contains("double(add(double(5), 7))")
    );
    assert_eq!(src.lines().count(), report.canonical_source.lines().count());

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    let instrs = crate::lower_main_to_vm(&prog).unwrap();
    let (outcome, _) = vm_run(&instrs, 1000);
    // double(5) = 10; add(10, 7) = 17; double(17) = 34
    assert_eq!(outcome, VmOutcome::Halted(34));
}

#[test]
fn desugars_inline_pipe_closures_chained_with_functions_and_executes() {
    let src = r#"
fn inc(x: Int) -> Int {
    x +? 1
}
fn main() -> Int {
    let res = 10 |> |x| x *? 3 +? 2 |> inc |> |y| y -? 5;
    res
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.closures_inlined, 2);
    assert_eq!(report.pipes_rewritten, 1);
    assert!(!report.canonical_source.contains("|>"));
    assert!(
        report
            .canonical_source
            .contains("{ let x = 10; x *? 3 +? 2 }")
    );
    assert!(report.canonical_source.contains("let y = inc("));

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    let instrs = crate::lower_main_to_vm(&prog).unwrap();
    let (outcome, _) = vm_run(&instrs, 1000);
    // 10 * 3 + 2 = 32; inc(32) = 33; 33 - 5 = 28
    assert_eq!(outcome, VmOutcome::Halted(28));
}

#[test]
fn desugars_or_patterns_in_match_arms_and_executes() {
    let src = r#"
type TxKind = Transfer | Fee | Refund;

fn score(k: TxKind, amt: Int) -> Int {
    match k {
        TxKind.Transfer | TxKind.Fee => amt +? 5,
        TxKind.Refund => 0 -? amt,
    }
}

fn main() -> Int {
    let a = score(TxKind.Transfer, 10);
    let b = score(TxKind.Fee, 20);
    let c = score(TxKind.Refund, 3);
    a +? b +? c
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.or_patterns_expanded, 1);
    assert!(
        report
            .canonical_source
            .contains("TxKind.Transfer => amt +? 5, TxKind.Fee => amt +? 5")
    );
    assert_eq!(src.lines().count(), report.canonical_source.lines().count());

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    let instrs = crate::lower_main_to_vm(&prog).unwrap();
    let (outcome, _) = vm_run(&instrs, 1000);
    // 15 + 25 + (-3) = 37
    assert_eq!(outcome, VmOutcome::Halted(37));
}

#[test]
fn desugars_guarded_match_arms_records_metadata_and_executes() {
    let src = r#"
type TxKind = Transfer | Fee | Refund;

fn bonus(k: TxKind, amt: Int) -> Int {
    match k {
        TxKind.Transfer when amt >= 100 => amt +? 50,
        TxKind.Fee => 1,
        TxKind.Refund => 2,
    }
}

fn main() -> Int {
    let high = bonus(TxKind.Transfer, 120);
    let low = bonus(TxKind.Transfer, 40);
    high +? low
}
"#;
    let (report, metas) = desugar_surface_gift_with_meta(src).unwrap();
    assert_eq!(report.guarded_arms_noted, 1);
    assert_eq!(metas.len(), 1);
    assert_eq!(metas[0].enum_name, "TxKind");
    assert_eq!(metas[0].variant, "Transfer");
    assert_eq!(metas[0].guard_expr, "amt >= 100");
    assert!(
        report
            .canonical_source
            .contains("TxKind.Transfer => if amt >= 100 { amt +? 50 } else { 0 }")
    );

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    let instrs = crate::lower_main_to_vm(&prog).unwrap();
    let (outcome, _) = vm_run(&instrs, 1000);
    // 170 + 0 = 170
    assert_eq!(outcome, VmOutcome::Halted(170));
}

#[test]
fn desugars_leading_dot_variants_in_match_and_expressions_and_executes() {
    let src = r#"
type Mode = Fast | Slow | Safe;

fn weight(m: Mode) -> Int {
    match m {
        .Fast => 3,
        .Slow => 1,
        .Safe => 2,
    }
}

fn main() -> Int {
    let chosen: Mode = .Fast;
    weight(chosen) +? weight(.Safe)
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.dot_variants_resolved, 5);
    assert!(report.canonical_source.contains("Mode.Fast => 3"));
    assert!(
        report
            .canonical_source
            .contains("let chosen: Mode = Mode.Fast;")
    );
    assert!(report.canonical_source.contains("weight(Mode.Safe)"));

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    let instrs = crate::lower_main_to_vm(&prog).unwrap();
    let (outcome, _) = vm_run(&instrs, 1000);
    // 3 + 2 = 5
    assert_eq!(outcome, VmOutcome::Halted(5));
}

#[test]
fn desugars_record_spread_functional_update_and_checks_cleanly() {
    let src = r#"
type Account = { id: Int, balance: Int, nonce: Int };

fn credit(acc: Account, delta: Int) -> Account {
    Account { ..acc, balance: acc.balance +? delta }
}

fn total_fields(acc: Account) -> Int {
    acc.id +? acc.balance +? acc.nonce
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.record_spreads_expanded, 1);
    assert!(
        report
            .canonical_source
            .contains("Account { id: acc.id, balance: acc.balance +? delta, nonce: acc.nonce }")
    );
    assert_eq!(src.lines().count(), report.canonical_source.lines().count());

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    assert_eq!(summary.record_count, 1);
}

#[test]
fn emits_proof_level_diagnostics_on_malformed_sugar() {
    // 1. Ambiguous leading-dot variant across two enums
    let ambiguous = r#"
type A = Shared | OnlyA;
type B = Shared | OnlyB;
fn main() -> Int {
    let x = .Shared;
    0
}
"#;
    let err = desugar_surface_gift(ambiguous).unwrap_err();
    assert!(err.contains(ERR_DESUGAR_AMBIGUOUS_VARIANT));

    // 2. Record spread on undeclared record type
    let bad_spread = r#"
fn f(x: Int) -> Int {
    MissingRec { ..x, a: 1 }
}
"#;
    let err = desugar_surface_gift(bad_spread).unwrap_err();
    assert!(err.contains(ERR_DESUGAR_UNKNOWN_RECORD_SPREAD));

    // 3. Malformed inline pipe closure (empty body)
    let bad_closure = r#"
fn main() -> Int {
    10 |> |x| ;
}
"#;
    let err = desugar_surface_gift(bad_closure).unwrap_err();
    assert!(err.contains(ERR_DESUGAR_MALFORMED_CLOSURE));

    // 4. Empty `when` guard in match arm
    let bad_guard = r#"
type K = A | B;
fn f(k: K) -> Int {
    match k {
        K.A when => 1,
        K.B => 2,
    }
}
"#;
    let err = desugar_surface_gift(bad_guard).unwrap_err();
    assert!(err.contains(ERR_DESUGAR_MALFORMED_GUARD));
}

#[test]
fn nary_conserves_leaves_two_term_design_byte_for_byte_untouched() {
    let src = r#"
design TwoPartyLedger {
    state alice: Int = 500;
    state bob: Int = 500;

    on Transfer(amt: Int) when alice >= amt {
        alice = alice -? amt;
        bob = bob +? amt;
    }

    spec conserves alice + bob;
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.canonical_source, src);
    assert_eq!(report.nary_conserves_desugared, 0);
    assert_eq!(desugar_nary_conserves_count(src), 0);
}

#[test]
fn desugars_three_party_escrow_vault_nary_conserves_and_verifies_wall2() {
    let src = r#"
design EscrowVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Release(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec conserves buyer + escrow + seller;
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.nary_conserves_desugared, 1);
    assert_eq!(desugar_nary_conserves_count(src), 1);
    assert!(
        report
            .canonical_source
            .contains("spec conserves __conserved_sum + __conserved_sink;")
    );
    assert_eq!(src.lines().count(), report.canonical_source.lines().count());

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);

    let spine_report =
        crate::spine_driver::spine_check_source("escrow_vault_3party.gift", src).unwrap();
    assert_eq!(spine_report.wall2_designs_verified, 1);
}

#[test]
fn desugars_four_party_clearing_house_nary_conserves_and_verifies_wall2() {
    let src = r#"
design ClearingHouse {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;
    state fee_pool: Int = 0;

    on Fund(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on SplitSettle(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt -? 1;
        fee_pool = fee_pool +? 1;
    }

    on CollectFee(amt: Int) when seller >= amt {
        seller = seller -? amt;
        fee_pool = fee_pool +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec conserves buyer + escrow + seller + fee_pool;
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.nary_conserves_desugared, 1);
    assert_eq!(src.lines().count(), report.canonical_source.lines().count());

    let prog = crate::parse(&report.canonical_source).unwrap();
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);

    let spine_report =
        crate::spine_driver::spine_check_source("clearing_house_4party.gift", src).unwrap();
    assert_eq!(spine_report.wall2_designs_verified, 1);
}

#[test]
fn rejects_leaking_three_party_nary_conserves_with_wall2() {
    let src = r#"
design LeakingEscrowVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Release(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt +? 1;
    }

    spec conserves buyer + escrow + seller;
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.nary_conserves_desugared, 1);
    assert!(
        report
            .canonical_source
            .contains("__conserved_sum = __conserved_sum +? 1;")
    );

    let prog = crate::parse(&report.canonical_source).unwrap();
    let chk_err = crate::check_program(&prog).unwrap_err();
    assert!(
        chk_err.iter().any(|d| d.code == ERR_E_VER_WALL2_REJECTED),
        "expected {ERR_E_VER_WALL2_REJECTED} from check_program, got: {chk_err:?}"
    );

    let spine_err =
        crate::spine_driver::spine_check_source("leaking_escrow_3party.gift", src).unwrap_err();
    assert!(
        spine_err
            .iter()
            .any(|d| d.code == ERR_VER_CONSERVATION_VIOLATED || d.code == ERR_E_VER_WALL2_REJECTED),
        "expected Wall 2 conservation rejection from spine_check_source, got: {spine_err:?}"
    );
}

#[test]
fn desugars_and_monomorphizes_single_type_param_generic_across_types_and_pipes() {
    let src = r#"
type Point = { x: Int, y: Int };
type Status = Active | Paused;

fn id<T>(x: T) -> T { x }

fn main() -> Int {
    let a = id(42);
    let b = id<Int>(10);
    let c = 8 |> id;
    let d = 5 |> id<Int>;
    let flag = id(true);
    let p = id(Point { x: 3, y: 4 });
    let s = id(Status.Active);
    let bonus = if flag {
        match s {
            Status.Active => p.x +? p.y,
            Status.Paused => 0,
        }
    } else {
        0
    };
    a +? b +? c +? d +? bonus
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.pipes_rewritten, 2);
    assert!(
        report
            .canonical_source
            .contains("fn id_mono_int(x: Int) -> Int")
    );
    assert!(
        report
            .canonical_source
            .contains("fn id_mono_bool(x: Bool) -> Bool")
    );
    assert!(
        report
            .canonical_source
            .contains("fn id_mono_point(x: Point) -> Point")
    );
    assert!(
        report
            .canonical_source
            .contains("fn id_mono_status(x: Status) -> Status")
    );
    assert!(!report.canonical_source.contains("fn id<T>"));

    let check = crate::spine_driver::spine_check_source("generic_id.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build = crate::spine_driver::spine_build_source("generic_id_crate", "generic_id.gift", src)
        .unwrap();
    assert!(build.rust_artifact.lib_rs.contains("pub fn id_mono_int"));
    assert!(build.rust_artifact.lib_rs.contains("pub fn id_mono_bool"));

    let run = crate::spine_driver::spine_run_source("generic_id.gift", src, "main").unwrap();
    // 42 + 10 + 8 + 5 + (3 + 4) = 72
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(72));
}

#[test]
fn desugars_and_monomorphizes_multi_type_param_generic_and_executes_on_vm() {
    let src = r#"
type Status = Active | Paused;

fn pick_first<A, B>(a: A, b: B) -> A { a }

fn main() -> Int {
    let n = pick_first(100, true);
    let s = pick_first(Status.Active, 50);
    let extra = match s {
        Status.Active => 23,
        Status.Paused => 0,
    };
    n +? extra
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert!(
        report
            .canonical_source
            .contains("fn pick_first_mono_int_bool(a: Int, b: Bool) -> Int")
    );
    assert!(
        report
            .canonical_source
            .contains("fn pick_first_mono_status_int(a: Status, b: Int) -> Status")
    );

    let check = crate::spine_driver::spine_check_source("generic_pair.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build =
        crate::spine_driver::spine_build_source("generic_pair_crate", "generic_pair.gift", src)
            .unwrap();
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub fn pick_first_mono_int_bool")
    );

    let run = crate::spine_driver::spine_run_source("generic_pair.gift", src, "main").unwrap();
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(123));
}

#[test]
fn rejects_conflicting_generic_call_with_thir_type_mismatch_and_checks_arity() {
    let conflicting = r#"
fn same<T>(a: T, b: T) -> T { a }

fn main() -> Int {
    same(10, true)
}
"#;
    let report = desugar_surface_gift(conflicting).unwrap();
    assert!(
        report
            .canonical_source
            .contains("fn same_mono_int(a: Int, b: Int) -> Int")
    );
    assert!(report.canonical_source.contains("same_mono_int(10, true)"));

    let err =
        crate::spine_driver::spine_check_source("generic_conflict.gift", conflicting).unwrap_err();
    assert!(
        err.iter().any(|d| d.code == ERR_TYP_MISMATCH),
        "expected {ERR_TYP_MISMATCH} from spine_check_source, got: {err:?}"
    );

    let bad_arity = r#"
fn same<T>(a: T, b: T) -> T { a }

fn main() -> Int {
    same<Int, Bool>(10, 20)
}
"#;
    let arity_err = desugar_surface_gift(bad_arity).unwrap_err();
    assert!(
        arity_err.contains(ERR_TYP_GENERIC_ARITY),
        "expected {ERR_TYP_GENERIC_ARITY}, got: {arity_err}"
    );
}

#[test]
fn uncalled_generic_function_defaults_to_concrete_int_and_checks_cleanly() {
    let src = r#"
fn id<T>(x: T) -> T { x }
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert!(report.canonical_source.contains("fn id(x: Int) -> Int"));

    let prog = crate::parse(&report.canonical_source).unwrap();
    assert_eq!(prog.functions.len(), 1);
    assert!(prog.functions[0].type_params.is_empty());
    let summary = crate::check_program(&prog).unwrap();
    assert!(summary.checked_ok);
}

#[test]
fn desugars_nested_generic_calls_and_executes_on_vm() {
    let src = r#"
fn id<T>(x: T) -> T { x }
fn select_left<A, B>(a: A, b: B) -> A { a }

fn main() -> Int {
    let a = id(id(42));
    let b = id(select_left(10, true));
    let c = select_left(id(20), id(true));
    let d = id<Int>(id(8));
    a +? b +? c +? d
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert!(
        report
            .canonical_source
            .contains("id_mono_int(id_mono_int(42))"),
        "expected nested id_mono_int rewrite, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("select_left_mono_int_bool(id_mono_int(20), id_mono_bool(true))"),
        "expected nested select_left rewrite, got:\n{}",
        report.canonical_source
    );
    assert!(!report.canonical_source.contains("fn id<T>"));
    assert!(!report.canonical_source.contains("fn select_left<A, B>"));

    let check = crate::spine_driver::spine_check_source("nested_generics.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build = crate::spine_driver::spine_build_source(
        "nested_generics_crate",
        "nested_generics.gift",
        src,
    )
    .unwrap();
    assert!(build.rust_artifact.lib_rs.contains("pub fn id_mono_int"));
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub fn select_left_mono_int_bool")
    );

    let run = crate::spine_driver::spine_run_source("nested_generics.gift", src, "main").unwrap();
    // 42 + 10 + 20 + 8 = 80
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(80));
}

#[test]
fn desugars_generic_calling_generic_and_executes_on_vm() {
    let src = r#"
fn id<T>(x: T) -> T { x }
fn apply_id<T>(x: T) -> T { id(x) }
fn apply_twice<T>(x: T) -> T { id(id(x)) }

fn main() -> Int {
    let a = apply_id(15);
    let b = apply_twice(27);
    let flag = apply_id(true);
    if flag { a +? b } else { 0 }
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert!(
        report
            .canonical_source
            .contains("fn apply_id_mono_int(x: Int) -> Int { id_mono_int(x) }"),
        "expected apply_id_mono_int calling id_mono_int, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("fn apply_twice_mono_int(x: Int) -> Int { id_mono_int(id_mono_int(x)) }"),
        "expected apply_twice_mono_int calling nested id_mono_int, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("fn apply_id_mono_bool(x: Bool) -> Bool { id_mono_bool(x) }")
    );
    assert!(!report.canonical_source.contains("<T>"));

    let check = crate::spine_driver::spine_check_source("generic_calls_generic.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build = crate::spine_driver::spine_build_source(
        "generic_calls_generic_crate",
        "generic_calls_generic.gift",
        src,
    )
    .unwrap();
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub fn apply_id_mono_int")
    );
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub fn apply_twice_mono_int")
    );

    let run =
        crate::spine_driver::spine_run_source("generic_calls_generic.gift", src, "main").unwrap();
    // 15 + 27 = 42
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));
}

#[test]
fn desugars_generic_record_pair_explicit_and_inferred_and_executes_on_vm() {
    let src = r#"
type Pair<A, B> = { first: A, second: B };

fn read_pair_first(p: Pair<Int, Bool>) -> Int {
    if p.second { p.first } else { 0 }
}

fn main() -> Int {
    let p1 = Pair<Int, Bool> { first: 10, second: true };
    let p2 = Pair { first: 25, second: true };
    let p3 = Pair { first: 11, second: 14 };
    read_pair_first(p1) +? read_pair_first(p2) +? p3.first +? p3.second
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert!(
        report
            .canonical_source
            .contains("type PairMonoIntBool = { first: Int, second: Bool };"),
        "expected PairMonoIntBool decl, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("type PairMonoIntInt = { first: Int, second: Int };"),
        "expected PairMonoIntInt decl, got:\n{}",
        report.canonical_source
    );
    assert!(!report.canonical_source.contains("Pair<"));
    assert!(
        report
            .canonical_source
            .contains("fn read_pair_first(p: PairMonoIntBool) -> Int")
    );

    let check = crate::spine_driver::spine_check_source("generic_pair_rec.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build = crate::spine_driver::spine_build_source(
        "generic_pair_rec_crate",
        "generic_pair_rec.gift",
        src,
    )
    .unwrap();
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub struct PairMonoIntBool")
    );
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub struct PairMonoIntInt")
    );

    let run = crate::spine_driver::spine_run_source("generic_pair_rec.gift", src, "main").unwrap();
    // 10 + 25 + 11 + 14 = 60
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(60));
}

#[test]
fn desugars_generic_record_boxed_with_generic_function_and_enum_on_vm() {
    let src = r#"
type Status = Active | Paused;
type Boxed<T> = { val: T };

fn id<T>(x: T) -> T { x }

fn main() -> Int {
    let bi: Boxed<Int> = Boxed { val: 30 };
    let bs = Boxed { val: Status.Active };
    let bi2 = id(bi);
    let extra = match bs.val {
        Status.Active => 12,
        Status.Paused => 0,
    };
    bi2.val +? extra
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert!(
        report
            .canonical_source
            .contains("type BoxedMonoInt = { val: Int };"),
        "expected BoxedMonoInt decl, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("type BoxedMonoStatus = { val: Status };"),
        "expected BoxedMonoStatus decl, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("fn id_mono_boxedmonoint(x: BoxedMonoInt) -> BoxedMonoInt")
    );
    assert!(!report.canonical_source.contains("Boxed<"));

    let check = crate::spine_driver::spine_check_source("generic_boxed.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build =
        crate::spine_driver::spine_build_source("generic_boxed_crate", "generic_boxed.gift", src)
            .unwrap();
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub struct BoxedMonoInt")
    );
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub struct BoxedMonoStatus")
    );

    let run = crate::spine_driver::spine_run_source("generic_boxed.gift", src, "main").unwrap();
    // 30 + 12 = 42
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));
}

#[test]
fn desugars_generic_enum_outcome_in_signatures_match_and_vm() {
    let src = r#"
type Outcome<T, E> = Ok | Err;
type Status<T> = Ready | Pending;

fn score_outcome(o: Outcome<Int, String>) -> Int {
    match o {
        Outcome.Ok => 30,
        Outcome.Err => 0,
    }
}

fn score_status(s: Status<Int>) -> Int {
    match s {
        .Ready => 12,
        .Pending => 0,
    }
}

fn main() -> Int {
    let o: Outcome<Int, String> = Outcome<Int, String>.Ok;
    let s: Status<Int> = Status.Ready;
    score_outcome(o) +? score_status(s)
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.generic_enums_desugared, 2);
    assert!(
        report.canonical_source.contains("type Outcome = Ok | Err;"),
        "expected desugared Outcome enum, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("type Status = Ready | Pending;"),
        "expected desugared Status enum, got:\n{}",
        report.canonical_source
    );
    assert!(!report.canonical_source.contains("Outcome<"));
    assert!(!report.canonical_source.contains("Status<"));
    assert!(
        report
            .canonical_source
            .contains("fn score_outcome(o: Outcome) -> Int")
    );

    let check = crate::spine_driver::spine_check_source("generic_enum.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build =
        crate::spine_driver::spine_build_source("generic_enum_crate", "generic_enum.gift", src)
            .unwrap();
    assert!(build.rust_artifact.lib_rs.contains("pub enum Outcome"));
    assert!(build.rust_artifact.lib_rs.contains("pub enum Status"));

    let run = crate::spine_driver::spine_run_source("generic_enum.gift", src, "main").unwrap();
    // 30 + 12 = 42
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));

    // Verify arity mismatch on generic enum is rejected deterministically.
    let bad_arity = r#"
type Outcome<T, E> = Ok | Err;

fn bad(o: Outcome<Int>) -> Int {
    match o {
        Outcome.Ok => 1,
        Outcome.Err => 0,
    }
}
"#;
    let err = desugar_surface_gift(bad_arity).unwrap_err();
    assert!(
        err.contains(ERR_TYP_GENERIC_ARITY),
        "expected {ERR_TYP_GENERIC_ARITY}, got: {err}"
    );
}

#[test]
fn desugars_top_level_handle_audit_perform_and_executes_on_vm() {
    let src = r#"
effect Audit {
    fn log(code: Int) -> Int;
}

handle Audit {
    fn log(code: Int) -> Int {
        code +? 10
    }
}

fn main() -> Int {
    let a = perform Audit.log(5);
    let b = perform Audit.log(perform Audit.log(2));
    a +? b
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.top_level_handles_desugared, 1);
    assert!(
        report
            .canonical_source
            .contains("fn _handle_audit_log(code: Int) -> Int"),
        "expected _handle_audit_log helper fn, got:\n{}",
        report.canonical_source
    );
    assert!(
        report.canonical_source.contains("_handle_audit_log(5)"),
        "expected perform Audit.log(5) rewrite, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("_handle_audit_log(_handle_audit_log(2))"),
        "expected nested perform rewrite, got:\n{}",
        report.canonical_source
    );
    assert!(!report.canonical_source.contains("handle Audit"));
    assert!(!report.canonical_source.contains("perform Audit.log"));

    let check = crate::spine_driver::spine_check_source("top_handle.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let build = crate::spine_driver::spine_build_source("top_handle_crate", "top_handle.gift", src)
        .unwrap();
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("pub fn _handle_audit_log(code: i128) -> i128")
    );

    let run = crate::spine_driver::spine_run_source("top_handle.gift", src, "main").unwrap();
    // (5 + 10) + ((2 + 10) + 10) = 15 + 22 = 37
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(37));
}

#[test]
fn desugars_top_level_standalone_spec_without_touching_design_specs() {
    let src = r#"
spec must 1 +? 1 == 2;

spec DomainRules {
    must balance >= 0;
    forbid balance < 0;
}

spec conserves total_balance(a: Int, b: Int);

fn main() -> Int {
    42
}
"#;
    let report = desugar_surface_gift(src).unwrap();
    assert_eq!(report.top_level_specs_normalized, 2);
    assert!(
        report
            .canonical_source
            .contains("spec conserves total_balance(a: Int, b: Int);"),
        "expected top-level spec conserves untouched, got:\n{}",
        report.canonical_source
    );
    assert!(
        report
            .canonical_source
            .contains("/* spec must 1 +? 1 == 2; */"),
        "expected top-level spec must normalized, got:\n{}",
        report.canonical_source
    );

    let check = crate::spine_driver::spine_check_source("top_spec.gift", src).unwrap();
    assert!(check.diagnostics.is_empty());

    let run = crate::spine_driver::spine_run_source("top_spec.gift", src, "main").unwrap();
    assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));
}
