//! @spec(SPEC-M4)
//! Unit tests for Stage 3 Single-Spine THIR checker.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::diagnostics::{
    ERR_E_COL_INVALID_TYPE, ERR_E_EFF_CONTAINMENT, ERR_E_EFF_PURE_VIOLATION,
    ERR_E_LIT_DECIMAL_SCALE_MISMATCH, ERR_E_LIT_UNIT_MISMATCH, ERR_E_TYP_ARITY_MISMATCH,
    ERR_E_TYP_MISMATCH, ERR_E_TYP_UNKNOWN_FIELD, ERR_E_TYP_UNKNOWN_VARIANT,
};
use super::*;
use crate::diagnostic_catalog_ssot::{
    ERR_E_TYP_COND_NOT_BOOL, ERR_E_TYP_LET_MISMATCH, ERR_E_TYP_MISSING_FIELD,
    ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT, ERR_E_TYP_NON_EXHAUSTIVE, ERR_E_TYP_REDUNDANT_ARM,
    ERR_E_TYP_WHEN_BRANCH_MISMATCH,
};

#[test]
fn test_valid_pure_and_effectful_functions_lower_to_thir() {
    let src = r#"
        type Ledger = { from_bal: Int, to_bal: Int };
        type TxKind = Transfer | Fee;
        effect Db {
            fn write(amount: Int) -> Int;
        }

        fn net_amount(a: Int, b: Int) -> Int {
            let diff = a - b;
            diff
        }

        fn commit_tx(kind: TxKind, amt: Int) -> Int with Db {
            let adj = match kind {
                TxKind.Transfer => net_amount(amt, 0),
                TxKind.Fee => net_amount(amt, 1)
            };
            Db.write(adj)
        }
    "#;

    let program = crate::parse(src).expect("valid .gift source must parse");
    let thir = check_program_to_thir(&program).expect("valid program must lower to THIR");

    assert_eq!(thir.functions.len(), 2);
    assert!(thir.checked_expr_count >= 10);

    let pure_fn = thir
        .functions
        .get("net_amount")
        .expect("net_amount must be in THIR");
    assert_eq!(pure_fn.inferred_ret, Ty::Int);
    assert!(pure_fn.effect_row.is_pure());
    assert!(pure_fn.evidence_lowering.generic_params.is_empty());
    assert!(pure_fn.evidence_lowering.evidence_args.is_empty());

    let eff_fn = thir
        .functions
        .get("commit_tx")
        .expect("commit_tx must be in THIR");
    assert_eq!(eff_fn.inferred_ret, Ty::Int);
    assert_eq!(eff_fn.effect_row, EffectRow::closed(["Db"]));
    assert_eq!(
        eff_fn.evidence_lowering.generic_params,
        vec!["E_Db: DbPort".to_string()]
    );
    assert_eq!(
        eff_fn.evidence_lowering.evidence_args,
        vec!["ev_db: &E_Db".to_string()]
    );
}

#[test]
fn test_type_mismatch_produces_thir_diagnostic() {
    let src = r#"
        fn bad_return(x: Int) -> Bool {
            x + 1
        }
    "#;

    let program = crate::parse(src).expect("source with type error must still parse");
    let diags = check_program_to_thir(&program).expect_err("type mismatch must fail THIR");

    assert!(
        diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH),
        "expected {ERR_E_TYP_MISMATCH} diagnostic, got: {diags:?}"
    );
    let mismatch = diags
        .iter()
        .find(|d| d.code == ERR_E_TYP_MISMATCH)
        .expect("mismatch diagnostic present");
    assert!(!mismatch.derivation.is_empty());
    assert!(!mismatch.fix_hint.is_empty());
}

#[test]
fn test_pure_effect_violation_produces_thir_diagnostic() {
    let src = r#"
        effect Db {
            fn query(id: Int) -> Int;
        }

        fn run_db(id: Int) -> Int with Db {
            Db.query(id)
        }

        fn sneaky_pure(id: Int) -> Int {
            run_db(id)
        }
    "#;

    let program = crate::parse(src).expect("source must parse");
    let diags = check_program_to_thir(&program)
        .expect_err("calling effectful fn from pure fn must fail THIR");

    assert!(
        diags.iter().any(|d| d.code == ERR_E_EFF_PURE_VIOLATION),
        "expected {ERR_E_EFF_PURE_VIOLATION}, got: {diags:?}"
    );
    let viol = diags
        .iter()
        .find(|d| d.code == ERR_E_EFF_PURE_VIOLATION)
        .expect("pure violation diagnostic present");
    assert!(viol.fix_hint.contains("with Db"));
    assert!(!viol.derivation.is_empty());
}

#[test]
fn test_unknown_field_and_unknown_variant_rejected() {
    let bad_field_src = r#"
        type Account = { balance: Int };

        fn read_missing(acc: Account) -> Int {
            acc.nonexistent
        }
    "#;
    let bad_field_prog = crate::parse(bad_field_src).expect("bad field source must parse");
    let field_diags =
        check_program_to_thir(&bad_field_prog).expect_err("unknown field access must be rejected");
    assert!(
        field_diags
            .iter()
            .any(|d| d.code == ERR_E_TYP_UNKNOWN_FIELD),
        "expected {ERR_E_TYP_UNKNOWN_FIELD}, got: {field_diags:?}"
    );

    let bad_variant_src = r#"
        type Status = Active | Closed;

        fn bogus_status() -> Status {
            Status.Pending
        }
    "#;
    let bad_variant_prog = crate::parse(bad_variant_src).expect("bad variant source must parse");
    let variant_diags = check_program_to_thir(&bad_variant_prog)
        .expect_err("unknown enum variant must be rejected");
    assert!(
        variant_diags
            .iter()
            .any(|d| d.code == ERR_E_TYP_UNKNOWN_VARIANT),
        "expected {ERR_E_TYP_UNKNOWN_VARIANT}, got: {variant_diags:?}"
    );
}

#[test]
fn test_effect_containment_subset_and_missing_effect_rejection() {
    let valid_subset_src = r#"
        effect Db {
            fn write(v: Int) -> Int;
        }
        effect Audit {
            fn log(v: Int) -> Int;
        }

        fn write_only(v: Int) -> Int with Db {
            Db.write(v)
        }

        fn write_and_audit(v: Int) -> Int with Db + Audit {
            let written = write_only(v);
            Audit.log(written)
        }
    "#;
    let valid_prog = crate::parse(valid_subset_src).expect("valid subset source must parse");
    let thir = check_program_to_thir(&valid_prog)
        .expect("effectful subset call must pass Rémy row containment");
    let both = thir
        .functions
        .get("write_and_audit")
        .expect("write_and_audit must exist in THIR");
    assert_eq!(both.effect_row, EffectRow::closed(["Audit", "Db"]));
    assert_eq!(
        both.evidence_lowering.generic_params,
        vec!["E_Audit: AuditPort".to_string(), "E_Db: DbPort".to_string()]
    );

    let missing_eff_src = r#"
        effect Db {
            fn write(v: Int) -> Int;
        }
        effect Audit {
            fn log(v: Int) -> Int;
        }

        fn missing_db(v: Int) -> Int with Audit {
            Db.write(v)
        }
    "#;
    let missing_prog = crate::parse(missing_eff_src).expect("missing effect source must parse");
    let diags = check_program_to_thir(&missing_prog)
        .expect_err("performing undeclared Db in `with Audit` fn must fail");
    assert!(
        diags.iter().any(|d| d.code == ERR_E_EFF_CONTAINMENT),
        "expected {ERR_E_EFF_CONTAINMENT}, got: {diags:?}"
    );
}

#[test]
fn test_generic_function_and_control_flow_exhaustive_lowering() {
    let src = r#"
        type PairInt = { left: Int, right: Int };

        fn identity<T>(x: T) -> T {
            x
        }

        fn sum_pair(flag: Bool) -> Int {
            let p = PairInt { left: 10, right: 20 };
            var acc = 0;
            for i in 0..3 {
                acc = acc + i;
            }
            let picked = if flag { identity(p.left) } else { identity(p.right) };
            return acc + picked;
        }
    "#;

    let program = crate::parse(src).expect("generic + control-flow source must parse");
    let thir = check_program_to_thir(&program)
        .expect("generic function and control flow must lower cleanly to THIR");

    assert_eq!(thir.functions.len(), 2);
    assert_eq!(
        thir.functions["identity"].inferred_ret,
        Ty::Named("T".to_string(), Vec::new())
    );
    assert_eq!(thir.functions["sum_pair"].inferred_ret, Ty::Int);
    assert!(thir.functions["sum_pair"].effect_row.is_pure());
    assert!(thir.checked_expr_count >= 12);
}

#[test]
fn test_generic_function_instantiation_and_coherence() {
    let valid_src = r#"
        fn pick_first<A, B>(a: A, b: B) -> A {
            a
        }

        fn same<T>(x: T, y: T) -> T {
            x
        }

        fn caller() -> Int {
            let a = pick_first(10, true);
            let b = same(a, 32);
            b
        }
    "#;
    let valid_prog = crate::parse(valid_src).expect("valid generic program must parse");
    let thir = check_program_with_protocol_coherence(&valid_prog)
        .expect("valid generic instantiations must pass protocol coherence");
    assert_eq!(thir.functions["caller"].inferred_ret, Ty::Int);

    let conflict_src = r#"
        fn same<T>(x: T, y: T) -> T {
            x
        }

        fn bad_call() -> Int {
            same(1, true)
        }
    "#;
    let conflict_prog = crate::parse(conflict_src).expect("conflicting generic call must parse");
    let conflict_diags = check_program_with_protocol_coherence(&conflict_prog)
        .expect_err("conflicting generic instantiation must fail");
    let mismatch = conflict_diags
        .iter()
        .find(|d| d.code == ERR_E_TYP_MISMATCH)
        .unwrap_or_else(|| panic!("expected {ERR_E_TYP_MISMATCH} on conflicting T instantiation"));
    assert!(
        mismatch
            .derivation
            .iter()
            .any(|step| step.contains("generic instantiation of `same`")),
        "expected generic instantiation trace in derivation, got: {:?}",
        mismatch.derivation
    );

    let dup_tp_src = r#"
        fn dup_tp<T, T>(x: T) -> T {
            x
        }
    "#;
    let dup_tp_prog = crate::parse(dup_tp_src).expect("duplicate type param must parse");
    let dup_diags = check_program_with_protocol_coherence(&dup_tp_prog)
        .expect_err("duplicate type parameter must be rejected");
    assert!(
        dup_diags.iter().any(|d| d.code == ERR_E_TYP_ARITY_MISMATCH),
        "expected {ERR_E_TYP_ARITY_MISMATCH}, got: {dup_diags:?}"
    );

    let bad_btree_src = r#"
        type BadCache = { entries: BTreeMap<Int> };
        fn ok() -> Int { 1 }
    "#;
    let bad_btree_prog = crate::parse(bad_btree_src).expect("BTreeMap with wrong arity must parse");
    let btree_diags = check_program_with_protocol_coherence(&bad_btree_prog)
        .expect_err("BTreeMap<Int> missing value type must be rejected");
    assert!(
        btree_diags.iter().any(|d| d.code == ERR_E_COL_INVALID_TYPE),
        "expected {ERR_E_COL_INVALID_TYPE}, got: {btree_diags:?}"
    );
}

#[test]
fn test_transitive_effect_violation_derivation_chain() {
    let src = r#"
        effect Db {
            fn query(id: Int) -> Int;
        }

        fn leaf_db(id: Int) -> Int with Db {
            Db.query(id)
        }

        fn mid_service(id: Int) -> Int with Db {
            leaf_db(id)
        }

        fn pure_entry(id: Int) -> Int {
            mid_service(id)
        }
    "#;

    let program = crate::parse(src).expect("transitive effect source must parse");
    let diags = check_program_to_thir(&program)
        .expect_err("transitive effect call from pure function must fail");
    let viol = diags
        .iter()
        .find(|d| d.code == ERR_E_EFF_PURE_VIOLATION)
        .unwrap_or_else(|| panic!("expected {ERR_E_EFF_PURE_VIOLATION}"));

    let chain_step = viol
        .derivation
        .iter()
        .find(|s| s.contains("fn pure_entry (pure)"))
        .expect("derivation must include full caller->callee call-edge chain");
    assert!(
        chain_step.contains("calls fn mid_service (with Db)")
            && chain_step.contains("calls fn leaf_db (with Db)")
            && chain_step.contains("performs Db.query")
            && chain_step.contains("effect Db"),
        "unexpected call-edge chain: {chain_step}"
    );

    let direct_src = r#"
        effect Db {
            fn query(id: Int) -> Int;
        }

        fn direct_pure(id: Int) -> Int {
            Db.query(id)
        }
    "#;
    let direct_prog = crate::parse(direct_src).expect("direct pure perform must parse");
    let direct_diags =
        check_program_to_thir(&direct_prog).expect_err("direct perform in pure fn must fail");
    let direct_viol = direct_diags
        .iter()
        .find(|d| d.code == ERR_E_EFF_PURE_VIOLATION)
        .unwrap_or_else(|| panic!("expected {ERR_E_EFF_PURE_VIOLATION} for direct perform"));
    assert!(
        direct_viol
            .derivation
            .iter()
            .any(|s| s == "fn direct_pure (pure) -> performs Db.query -> effect Db"),
        "expected direct perform chain, got: {:?}",
        direct_viol.derivation
    );
}

#[test]
fn test_decimal_and_duration_literal_type_checking() {
    let valid_src = r#"
        fn compute_budget() -> Int {
            let subtotal = 12.50d + 0.50d;
            let timeout = 500ms + 2s;
            subtotal + timeout
        }
    "#;
    let valid_prog = crate::parse(valid_src).expect("valid decimal/duration source must parse");
    let thir = check_program_to_thir(&valid_prog)
        .expect("matching decimal scales and SI durations must pass THIR");
    assert_eq!(thir.functions["compute_budget"].inferred_ret, Ty::Int);

    let scale_mismatch_src = r#"
        fn bad_scale() -> Int {
            12.5d + 1.25d
        }
    "#;
    let scale_prog = crate::parse(scale_mismatch_src).expect("decimal scale mismatch must parse");
    let scale_diags =
        check_program_to_thir(&scale_prog).expect_err("mismatched decimal scales must fail THIR");
    assert!(
        scale_diags
            .iter()
            .any(|d| d.code == ERR_E_LIT_DECIMAL_SCALE_MISMATCH),
        "expected {ERR_E_LIT_DECIMAL_SCALE_MISMATCH}, got: {scale_diags:?}"
    );

    let unit_mix_src = r#"
        fn bad_unit_mix() -> Int {
            12.50d + 500ms
        }
    "#;
    let unit_prog = crate::parse(unit_mix_src).expect("mixed decimal/duration must parse");
    let unit_diags = check_program_to_thir(&unit_prog)
        .expect_err("mixing decimal and duration literals must fail THIR");
    assert!(
        unit_diags.iter().any(|d| d.code == ERR_E_LIT_UNIT_MISMATCH),
        "expected {ERR_E_LIT_UNIT_MISMATCH}, got: {unit_diags:?}"
    );

    let bad_ret_src = r#"
        fn bad_duration_ret() -> Bool {
            500ms
        }
    "#;
    let bad_ret_prog = crate::parse(bad_ret_src).expect("duration returned as Bool must parse");
    let bad_ret_diags =
        check_program_to_thir(&bad_ret_prog).expect_err("duration returned as Bool must fail THIR");
    assert!(
        bad_ret_diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH),
        "expected {ERR_E_TYP_MISMATCH}, got: {bad_ret_diags:?}"
    );
}

#[test]
fn test_record_and_enum_type_mismatches() {
    let bad_field_ty_src = r#"
        type Account = { balance: Int, active: Bool };

        fn make_bad_account() -> Account {
            Account { balance: true, active: true }
        }
    "#;
    let bad_field_prog =
        crate::parse(bad_field_ty_src).expect("record field type mismatch must parse");
    let field_diags = check_program_to_thir(&bad_field_prog)
        .expect_err("Bool for Int record field must fail THIR");
    assert!(
        field_diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH),
        "expected {ERR_E_TYP_MISMATCH} for record field, got: {field_diags:?}"
    );

    let missing_field_src = r#"
        type Account = { balance: Int, active: Bool };

        fn make_incomplete() -> Account {
            Account { balance: 100 }
        }
    "#;
    let missing_prog = crate::parse(missing_field_src).expect("missing record field must parse");
    let missing_diags = check_program_to_thir(&missing_prog)
        .expect_err("missing field in record literal must fail THIR");
    assert!(
        missing_diags
            .iter()
            .any(|d| d.code == ERR_E_TYP_MISSING_FIELD),
        "expected {ERR_E_TYP_MISSING_FIELD}, got: {missing_diags:?}"
    );

    let rec_as_enum_src = r#"
        type Account = { balance: Int };
        type Status = Open | Closed;

        fn wrong_nominal() -> Status {
            Account { balance: 42 }
        }
    "#;
    let rec_as_enum_prog =
        crate::parse(rec_as_enum_src).expect("record returned as enum must parse");
    let nominal_diags = check_program_to_thir(&rec_as_enum_prog)
        .expect_err("returning record for enum return type must fail THIR");
    assert!(
        nominal_diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH),
        "expected {ERR_E_TYP_MISMATCH} for record vs enum, got: {nominal_diags:?}"
    );

    let wrong_enum_arm_src = r#"
        type Status = Open | Closed;
        type Role = Admin | User;

        fn bad_match(s: Status) -> Int {
            match s {
                Role.Admin => 1,
                Status.Closed => 2
            }
        }
    "#;
    let wrong_arm_prog =
        crate::parse(wrong_enum_arm_src).expect("mismatched enum match arm must parse");
    let arm_diags = check_program_to_thir(&wrong_arm_prog)
        .expect_err("match arm from wrong enum must fail THIR");
    assert!(
        arm_diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH),
        "expected {ERR_E_TYP_MISMATCH} for wrong enum match arm, got: {arm_diags:?}"
    );
}

#[test]
fn test_stage3_thir_invokes_native_final_paradigm_bridge() {
    let rtti_src = r#"
        fn inspect(x: Int) -> Int {
            typeof(x)
        }
    "#;
    let rtti_prog = crate::parse(rtti_src).expect("rtti test must parse");
    let rtti_diags = check_program_to_thir(&rtti_prog).expect_err("typeof must fail Stage 3 THIR");
    assert!(
        rtti_diags
            .iter()
            .any(|d| d.code == ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT),
        "expected {ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT}, got: {rtti_diags:?}"
    );

    let paradigm_src = r#"
        type Mode = Fast | Safe | Strict;

        fn bad_paradigm(m: Mode, x: Int) -> Int {
            let flag: Bool = 1;
            let v = if x { 1 } else { true };
            match m {
                Mode.Fast => v,
                Mode.Fast => 2,
            }
        }
    "#;
    let paradigm_prog = crate::parse(paradigm_src).expect("paradigm test must parse");
    let diags =
        check_program_to_thir(&paradigm_prog).expect_err("paradigm violations must fail THIR");
    let codes: BTreeSet<&str> = diags.iter().map(|d| d.code.as_str()).collect();
    assert!(codes.contains(ERR_E_TYP_LET_MISMATCH), "got: {codes:?}");
    assert!(codes.contains(ERR_E_TYP_COND_NOT_BOOL), "got: {codes:?}");
    assert!(
        codes.contains(ERR_E_TYP_WHEN_BRANCH_MISMATCH),
        "got: {codes:?}"
    );
    assert!(codes.contains(ERR_E_TYP_REDUNDANT_ARM), "got: {codes:?}");
    assert!(codes.contains(ERR_E_TYP_NON_EXHAUSTIVE), "got: {codes:?}");
}

#[test]
fn test_union_find_path_compression_and_union_by_rank() {
    let mut uf = UnionFindUnifier::new();
    let chain_len: u32 = 256;
    let vars: Vec<u32> = (0..chain_len).map(|_| uf.fresh_var_id()).collect();

    for pair in vars.windows(2) {
        uf.unify(&Ty::Var(pair[0]), &Ty::Var(pair[1]))
            .expect("variable chain union must succeed");
    }

    let root = uf.find(vars[0]);
    let max_rank = (0..chain_len)
        .filter_map(|v| uf.rank_of(v))
        .max()
        .unwrap_or(0);
    assert!(
        max_rank <= 9,
        "union by rank must keep tree rank logarithmic (<= 9), got {max_rank}"
    );

    // Path compression: after find(v), every node's immediate parent is `root`.
    for &v in &vars {
        assert_eq!(uf.find(v), root);
        assert_eq!(uf.parent_of(v), Some(root));
    }

    uf.unify(&Ty::Var(vars[(chain_len - 1) as usize]), &Ty::Int)
        .expect("binding tail of chain to Int must succeed");
    assert_eq!(uf.resolve(&Ty::Var(vars[0])), Ty::Int);
}

#[test]
fn test_union_find_transitive_unification() {
    let mut uf = UnionFindUnifier::new();
    let a = uf.fresh_var();
    let b = uf.fresh_var();
    let c = uf.fresh_var();
    let d = uf.fresh_var();

    uf.unify(&a, &b).expect("a = b");
    uf.unify(&b, &Ty::Named("Option".to_string(), vec![c.clone()]))
        .expect("b = Option<c>");
    uf.unify(&c, &d).expect("c = d");
    uf.unify(&d, &Ty::Int).expect("d = Int");

    let expected = Ty::Named("Option".to_string(), vec![Ty::Int]);
    assert_eq!(uf.resolve(&a), expected);
    assert_eq!(uf.resolve(&b), expected);
    assert_eq!(uf.resolve(&c), Ty::Int);
    assert_eq!(uf.resolve(&d), Ty::Int);
}

#[test]
fn test_union_find_occurs_check_rejects_infinite_type() {
    let mut uf = UnionFindUnifier::new();
    let a = uf.fresh_var();
    let self_wrap = Ty::Named("Option".to_string(), vec![a.clone()]);
    let err = uf
        .unify(&a, &self_wrap)
        .expect_err("direct recursive type a = Option<a> must fail occurs-check");
    assert!(
        matches!(err, TypeError::InfiniteType { .. }),
        "expected InfiniteType, got {err:?}"
    );

    // Two-hop mutual cycle: x = Option<y>, y = Vec<x>.
    let x = uf.fresh_var();
    let y = uf.fresh_var();
    uf.unify(&x, &Ty::Named("Option".to_string(), vec![y.clone()]))
        .expect("x = Option<y> is acyclic before closing cycle");
    let err2 = uf
        .unify(&y, &Ty::Named("Vec".to_string(), vec![x.clone()]))
        .expect_err("mutual cycle y = Vec<x> must fail occurs-check");
    assert!(
        matches!(err2, TypeError::InfiniteType { .. }),
        "expected InfiniteType on mutual cycle, got {err2:?}"
    );
}

#[test]
fn test_omitted_return_type_resolves_concrete_in_thir() {
    let src = r#"
        fn add_one(x: Int) -> _ {
            x + 1
        }
    "#;
    let program = crate::parse(src).expect("omitted return type must parse");
    let thir = check_program_to_thir(&program).expect("omitted return type must lower to THIR");
    let f = thir
        .functions
        .get("add_one")
        .expect("add_one must be in THIR");
    assert_eq!(
        f.inferred_ret,
        Ty::Int,
        "ThirFunction.inferred_ret must resolve to concrete Ty::Int, not placeholder `_`"
    );
}

#[test]
fn test_stage3_extracts_type_obligations_and_methods_from_p1_source() {
    let ir_src = r#"
        type Counter = { value: Int };

        fn make_counter() -> Counter {
            Counter { value: 10 }
        }
    "#;
    let p1_src = r#"
type Counter {
    value: Int = 0
    always value >= 0
    keep value >= old.value
    never value < 0
    fn increment(self: Counter, by: Int) -> Counter { Counter(value: self.value + by) }
}
"#;
    let program = crate::parse(ir_src).expect("record program must parse");
    let thir = check_program_to_thir_with_source(&program, p1_src)
        .expect("valid type-owned obligations and methods must pass Stage 3 THIR");

    let obligations = thir
        .type_obligations
        .get("Counter")
        .expect("Counter must own invariant obligations in ThirProgram");
    assert_eq!(obligations.len(), 3);
    assert_eq!(obligations[0].kind, TypeObligationKind::Always);
    assert_eq!(obligations[1].kind, TypeObligationKind::Keep);
    assert_eq!(obligations[2].kind, TypeObligationKind::Never);
    assert!(obligations[0].referenced_fields.contains("value"));

    let method = thir
        .type_methods
        .get(&("Counter".to_string(), "increment".to_string()))
        .expect("Counter::increment must be registered in ThirProgram.type_methods");
    assert_eq!(method.mangled_name, "Counter__increment");
    assert_eq!(method.receiver_param.as_deref(), Some("self"));
    assert_eq!(
        method.inferred_ret,
        Ty::Named("Counter".to_string(), Vec::new())
    );
    assert!(method.decl.is_some());
}

#[test]
fn test_stage3_rejects_type_invariant_referencing_undeclared_field() {
    let ir_src = r#"
        type Counter = { value: Int };
    "#;
    let p1_src = r#"
type Counter {
    value: Int = 0
    always missing_field >= 0
}
"#;
    let program = crate::parse(ir_src).expect("record program must parse");
    let diags = check_program_to_thir_with_source(&program, p1_src)
        .expect_err("type invariant referencing undeclared field must fail Stage 3 THIR");
    assert!(
        diags.iter().any(|d| d.code == "E-TYP-UNKNOWN-FIELD"),
        "expected E-TYP-UNKNOWN-FIELD, got: {diags:?}"
    );
}
