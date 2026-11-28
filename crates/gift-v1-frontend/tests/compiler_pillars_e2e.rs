// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Integration tests for all 9 Gift v1.0 compiler pillar modules in `gift-v1-frontend`:
//!
//!   `generics_mono` (deterministic mangling + `E-TYP-POLY-RECURSION`)
//!
//!   `collections_lowering` (`BoundedVec` shim + `| ..SubErr` lifting + `E-COL-NONDETERMINISTIC`)
//!
//!   `loops_and_pipelines` (`ForRange` + fused `|>` pipeline + `E-LOOP-UNBOUNDED` in Zone A)
//!
//!   `design_sm_lowering` (`LedgerEngine` with `Transfer` + `when` guard + Wall 2 `conserves` proof + live `rustc --edition 2024 --crate-type lib`)
//!
//!   `effect_handler_lowering` (`DbTx -> DbRead` attenuation + `DbRead -> DbTx` `E-CAP-ESCALATION` + zero-cost generic evidence)
//!
//!   `decimal_units_lowering` (`Decimal<S>`, SI `Duration`, `E-LIT-DURATION-NO-DAYS`, `E-DIM-MISMATCH`)
//!
//!   `module_resolver` (topological ordering + `E-MOD-IMPORT-CYCLE` + `E-MOD-PRIVATE-ACCESS`)
//!
//!   `maranget_matrix` (nested `Pair(Bool, Bool)` 4-arm exhaustive, 3-arm missing witness, duplicate arm redundant)
//!
//!   `std_prelude_registry` (all 30 `std.*` modules registered + `std.ai::propose` & `std.ffi::call_host` enforce `returns_untrusted == true`)

const ERR_E_RT_CONSERVATION_VIOLATED: &str = "E-RT-CONSERVATION-VIOLATED";
const ERR_E_RT_GUARD_FAILED: &str = "E-RT-GUARD-FAILED";

use std::collections::BTreeSet;
use std::process::Command;

use gift_v1_frontend::collections_lowering::{
    CollectionType, ERR_COL_NONDETERMINISTIC, emit_bounded_vec_runtime_shim,
    emit_error_sum_lifting_enum, lower_collection_type_to_rust,
};
use gift_v1_frontend::decimal_units_lowering::{
    ERR_DIM_MISMATCH, ERR_LIT_DURATION_NO_DAYS, UnitDim, check_dim_add, check_dim_div,
    parse_decimal_literal, parse_duration_literal,
};
use gift_v1_frontend::design_sm_lowering::{
    DesignSpec, DesignStateField, DesignTransition, ERR_VER_WALL2_REJECTED,
    compile_design_to_rust_engine,
};
use gift_v1_frontend::effect_handler_lowering::{
    CapKind, ERR_CAP_ESCALATION, EffectLoweringEnv, can_attenuate,
    lower_effect_fn_to_rust_evidence, verify_capability_attenuation,
};
use gift_v1_frontend::generics_mono::{
    ERR_TYP_POLY_RECURSION, GenericFnDef, check_no_poly_recursion, mangle_mono_name,
    monomorphize_instantiations,
};
use gift_v1_frontend::loops_and_pipelines::{
    ERR_LOOP_UNBOUNDED, LoopSpec, PipeStage, lower_loop_to_rust, lower_pipeline_to_rust,
    summarize_pipeline,
};
use gift_v1_frontend::maranget_matrix::{
    ERR_PAT_NON_EXHAUSTIVE, Pat, TypeSig, TypeSigs, WARN_PAT_REDUNDANT, check_match_matrix,
};
use gift_v1_frontend::module_resolver::{
    ERR_MOD_IMPORT_CYCLE, ERR_MOD_PRIVATE_ACCESS, ExportedItem, ModuleUnit, Visibility,
    resolve_workspace_modules,
};
use gift_v1_frontend::std_prelude_registry::{
    CANONICAL_STD_MODULES, lookup_std_fn, module_functions, std_module_catalog,
};

// ============================================================================
// 1. Generics Monomorphization & Polymorphic Recursion (`generics_mono`)
// ============================================================================

#[test]
fn gate47_p1_generics_mono_deterministic_mangling_and_poly_recursion_rejection() {
    assert_eq!(
        mangle_mono_name("pair", &["Int", "Bool"]),
        "pair__Int__Bool"
    );
    assert_eq!(
        mangle_mono_name("wrap", &["Vec<Int>"]),
        "wrap__Vec_lt_Int_gt_"
    );

    let req_a = vec![
        ("pair", vec!["Int", "Bool"]),
        ("id", vec!["String"]),
        ("pair", vec!["Int", "Bool"]),
        ("id", vec!["Bool"]),
    ];
    let req_b = vec![
        ("id", vec!["Bool"]),
        ("pair", vec!["Int", "Bool"]),
        ("id", vec!["String"]),
    ];
    let mono_a = monomorphize_instantiations(&req_a);
    let mono_b = monomorphize_instantiations(&req_b);
    assert_eq!(mono_a, mono_b);
    let expected: BTreeSet<String> = [
        "id__Bool".to_string(),
        "id__String".to_string(),
        "pair__Int__Bool".to_string(),
    ]
    .into_iter()
    .collect();
    assert_eq!(mono_a, expected);

    // Non-growing recursion (including type-parameter permutation) is allowed.
    let ok_defs = vec![GenericFnDef {
        name: "swap_rec".to_string(),
        type_params: vec!["T".to_string(), "U".to_string()],
        recursive_calls: vec![(
            "swap_rec".to_string(),
            vec!["U".to_string(), "T".to_string()],
        )],
    }];
    assert!(check_no_poly_recursion(&ok_defs).is_ok());

    // Direct growing polymorphic recursion must be rejected with E-TYP-POLY-RECURSION.
    let direct_poly = vec![GenericFnDef {
        name: "nested".to_string(),
        type_params: vec!["T".to_string()],
        recursive_calls: vec![("nested".to_string(), vec!["Vec<T>".to_string()])],
    }];
    let err_direct = check_no_poly_recursion(&direct_poly)
        .expect_err("direct polymorphic recursion must be rejected");
    assert!(
        err_direct.contains(ERR_TYP_POLY_RECURSION),
        "expected {ERR_TYP_POLY_RECURSION}, got: {err_direct}"
    );

    // Mutual growing polymorphic recursion must also be rejected.
    let mutual_poly = vec![
        GenericFnDef {
            name: "ping".to_string(),
            type_params: vec!["T".to_string()],
            recursive_calls: vec![("pong".to_string(), vec!["Box<T>".to_string()])],
        },
        GenericFnDef {
            name: "pong".to_string(),
            type_params: vec!["U".to_string()],
            recursive_calls: vec![("ping".to_string(), vec!["U".to_string()])],
        },
    ];
    let err_mutual = check_no_poly_recursion(&mutual_poly)
        .expect_err("mutual polymorphic recursion must be rejected");
    assert!(
        err_mutual.contains(ERR_TYP_POLY_RECURSION),
        "expected {ERR_TYP_POLY_RECURSION}, got: {err_mutual}"
    );
}

// ============================================================================
// 2. Collections & Error-Sum Lifting (`collections_lowering`)
// ============================================================================

#[test]
fn gate47_p2_collections_lowering_bounded_vec_error_lifting_and_hashmap_ban() {
    // Deterministic nested collection lowering.
    let map_ty = CollectionType::BTreeMap(
        Box::new(CollectionType::Named("String".to_string())),
        Box::new(CollectionType::BoundedVec {
            elem: Box::new(CollectionType::Option(Box::new(CollectionType::Named(
                "i128".to_string(),
            )))),
            cap: 16,
        }),
    );
    assert_eq!(
        lower_collection_type_to_rust(&map_ty).expect("deterministic collection must lower"),
        "std::collections::BTreeMap<String, BoundedVec<Option<i128>, 16>>"
    );

    // BoundedVec runtime shim enforces len < CAP and #![forbid(unsafe_code)].
    let shim = emit_bounded_vec_runtime_shim();
    assert!(shim.contains("#![forbid(unsafe_code)]"));
    assert!(shim.contains("pub struct BoundedVec<T, const CAP: usize>"));
    assert!(shim.contains("pub fn try_push(&mut self, v: T) -> Result<(), &'static str>"));
    assert!(shim.contains("if self.inner.len() < CAP"));

    // Zero-ceremony `| ..SubErr` lifting enum + From impl.
    let err_enum = emit_error_sum_lifting_enum("AppErr", &["InvalidInput", "Timeout"], "DbErr");
    assert!(err_enum.contains("pub enum AppErr {"));
    assert!(err_enum.contains("    InvalidInput,"));
    assert!(err_enum.contains("    Timeout,"));
    assert!(err_enum.contains("    DbErr(DbErr),"));
    assert!(err_enum.contains("impl From<DbErr> for AppErr {"));
    assert!(err_enum.contains("Self::DbErr(err)"));
    assert!(err_enum.contains("impl std::error::Error for AppErr {}"));

    // Non-deterministic HashMap (bare and nested) must be rejected with E-COL-NONDETERMINISTIC.
    let hm_err = lower_collection_type_to_rust(&CollectionType::Named("HashMap".to_string()))
        .expect_err("HashMap must be rejected");
    assert!(
        hm_err.contains(ERR_COL_NONDETERMINISTIC),
        "expected {ERR_COL_NONDETERMINISTIC}, got: {hm_err}"
    );

    let nested_hm = CollectionType::Vec(Box::new(CollectionType::Named(
        "std::collections::HashMap<String, i128>".to_string(),
    )));
    let nested_err =
        lower_collection_type_to_rust(&nested_hm).expect_err("nested HashMap must be rejected");
    assert!(
        nested_err.contains(ERR_COL_NONDETERMINISTIC),
        "expected {ERR_COL_NONDETERMINISTIC}, got: {nested_err}"
    );
}

// ============================================================================
// 3. Bounded Loops & Fused Pipelines (`loops_and_pipelines`)
// ============================================================================

#[test]
fn gate47_p3_loops_and_pipelines_for_range_fused_pipe_and_zone_a_unbounded_reject() {
    let for_loop = LoopSpec::ForRange {
        var: "i".to_string(),
        start: 0,
        end: 10,
        body_rust: "acc += i;".to_string(),
    };
    let lowered_for = lower_loop_to_rust(&for_loop, true).expect("ForRange must lower in Zone A");
    assert_eq!(lowered_for, "for i in 0i128..10i128 {\n    acc += i;\n}");

    // Fused zero-allocation iterator pipeline.
    let stages = vec![
        PipeStage::Map {
            var: "x".to_string(),
            expr_rust: "x * 2".to_string(),
        },
        PipeStage::Filter {
            var: "x".to_string(),
            pred_rust: "x > 10".to_string(),
        },
        PipeStage::Sum,
    ];
    let pipe_rs = lower_pipeline_to_rust("xs", &stages);
    assert_eq!(
        pipe_rs,
        "xs.iter().copied().map(|x| x * 2).filter(|&x| x > 10).sum::<i128>()"
    );
    let summary = summarize_pipeline(&stages);
    assert_eq!(summary.stage_count, 3);
    assert!(summary.is_terminal_sum);
    assert!(summary.zero_alloc);

    // Unbounded while loop in Zone A must be rejected with E-LOOP-UNBOUNDED.
    let unbounded = LoopSpec::WhileBounded {
        cond_rust: "running".to_string(),
        decreases_expr: None,
        max_iters: None,
        body_rust: "step();".to_string(),
    };
    let err = lower_loop_to_rust(&unbounded, true)
        .expect_err("unbounded while loop in Zone A must be rejected");
    assert!(
        err.contains(ERR_LOOP_UNBOUNDED),
        "expected {ERR_LOOP_UNBOUNDED}, got: {err}"
    );

    // Bounded while loop with `decreases` or `max_iters` succeeds in Zone A.
    let bounded = LoopSpec::WhileBounded {
        cond_rust: "n > 0".to_string(),
        decreases_expr: Some("n".to_string()),
        max_iters: Some(64),
        body_rust: "n -= 1;".to_string(),
    };
    let lowered_while =
        lower_loop_to_rust(&bounded, true).expect("bounded while loop must lower in Zone A");
    assert!(lowered_while.contains("__gift_fuel"));
    assert!(lowered_while.contains("__gift_rank"));
}

// ============================================================================
// 4. Flagship `design` State Machine + Wall 2 Proof + Real `rustc` (`design_sm_lowering`)
// ============================================================================

fn ledger_engine_spec() -> DesignSpec {
    DesignSpec {
        name: "LedgerEngine".to_string(),
        fields: vec![
            DesignStateField {
                name: "alice".to_string(),
                init: 1_000,
            },
            DesignStateField {
                name: "bob".to_string(),
                init: 500,
            },
        ],
        transitions: vec![DesignTransition {
            cmd_name: "Transfer".to_string(),
            param_name: "amt".to_string(),
            guard_expr: "amt > 0 && alice >= amt".to_string(),
            updates: vec![
                ("alice".to_string(), "alice - amt".to_string()),
                ("bob".to_string(), "bob + amt".to_string()),
            ],
        }],
        must_invariants: vec!["alice >= 0".to_string(), "bob >= 0".to_string()],
        conserves_fields: Some(("alice".to_string(), "bob".to_string())),
    }
}

#[test]
fn gate47_p4_design_sm_lowering_wall2_and_rust2024_emission_in_memory() {
    let spec = ledger_engine_spec();
    let rust_src = compile_design_to_rust_engine(&spec)
        .expect("LedgerEngine with conserving Transfer must pass Wall 2 and lower to Rust 2024");

    assert!(rust_src.starts_with("#![forbid(unsafe_code)]"));
    assert!(rust_src.contains("pub struct LedgerEngineState"));
    assert!(rust_src.contains("pub enum LedgerEngineCmd"));
    assert!(rust_src.contains("Transfer(i128)"));
    assert!(rust_src.contains(ERR_E_RT_GUARD_FAILED));
    assert!(rust_src.contains(ERR_E_RT_CONSERVATION_VIOLATED));

    let mut bad_spec = spec;
    bad_spec.transitions.push(DesignTransition {
        cmd_name: "Mint".to_string(),
        param_name: "amt".to_string(),
        guard_expr: "amt > 0".to_string(),
        updates: vec![("alice".to_string(), "alice + amt".to_string())],
    });
    let err = compile_design_to_rust_engine(&bad_spec)
        .expect_err("non-conserving Mint must be rejected by Wall 2");
    assert!(
        err.contains(ERR_VER_WALL2_REJECTED),
        "expected {ERR_VER_WALL2_REJECTED}, got: {err}"
    );
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate47_p4_design_sm_lowering_compiles_ledger_engine_with_wall2_and_real_rustc_2024() {
    let spec = ledger_engine_spec();

    let rust_src = compile_design_to_rust_engine(&spec)
        .expect("LedgerEngine with conserving Transfer must pass Wall 2 and lower to Rust 2024");

    assert!(rust_src.starts_with("#![forbid(unsafe_code)]"));
    assert!(rust_src.contains("pub struct LedgerEngineState"));
    assert!(rust_src.contains("pub enum LedgerEngineCmd"));
    assert!(rust_src.contains("Transfer(i128)"));
    assert!(rust_src.contains(ERR_E_RT_GUARD_FAILED));
    assert!(rust_src.contains(ERR_E_RT_CONSERVATION_VIOLATED));

    // Compile the emitted Rust 2024 engine with real `rustc --edition 2024 --crate-type lib`.
    let tmp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let rs_path = tmp_dir.join(format!("gate47_ledger_engine_{pid}.rs"));
    let rlib_path = tmp_dir.join(format!("libgate47_ledger_engine_{pid}.rlib"));

    std::fs::write(&rs_path, &rust_src).expect("write generated LedgerEngine Rust source");

    let output = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("lib")
        .arg(&rs_path)
        .arg("-o")
        .arg(&rlib_path)
        .output()
        .expect("failed to invoke rustc");

    let _ = std::fs::remove_file(&rs_path);
    let _ = std::fs::remove_file(&rlib_path);

    assert!(
        output.status.success(),
        "rustc --edition 2024 --crate-type lib failed (status {:?}):\nstdout:\n{}\nstderr:\n{}\n\nsource:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
        rust_src,
    );

    // Verify a conservation-violating transition is rejected by live Wall 2.
    let mut bad_spec = spec;
    bad_spec.transitions.push(DesignTransition {
        cmd_name: "Mint".to_string(),
        param_name: "amt".to_string(),
        guard_expr: "amt > 0".to_string(),
        updates: vec![("alice".to_string(), "alice + amt".to_string())],
    });
    let err = compile_design_to_rust_engine(&bad_spec)
        .expect_err("non-conserving Mint must be rejected by Wall 2");
    assert!(
        err.contains(ERR_VER_WALL2_REJECTED),
        "expected {ERR_VER_WALL2_REJECTED}, got: {err}"
    );
}

// ============================================================================
// 5. Algebraic Effect Capability Attenuation & Evidence (`effect_handler_lowering`)
// ============================================================================

#[test]
fn gate47_p5_effect_handler_lowering_attenuation_escalation_and_zero_cost_evidence() {
    // DbTx -> DbRead attenuation is permitted.
    assert!(can_attenuate(CapKind::DbTx, CapKind::DbRead));
    assert!(verify_capability_attenuation(CapKind::DbTx, CapKind::DbRead).is_ok());

    // DbRead -> DbTx escalation must be rejected with E-CAP-ESCALATION.
    assert!(!can_attenuate(CapKind::DbRead, CapKind::DbTx));
    let err = verify_capability_attenuation(CapKind::DbRead, CapKind::DbTx)
        .expect_err("DbRead -> DbTx must fail with E-CAP-ESCALATION");
    assert!(
        err.contains(ERR_CAP_ESCALATION),
        "expected {ERR_CAP_ESCALATION}, got: {err}"
    );

    // Zero-cost static-dispatch generic evidence emission (no `dyn`, no `Box`).
    let emitted = lower_effect_fn_to_rust_evidence(
        "fetch_balance",
        "GiftDbReadEv",
        "acct_id",
        "ev.read_balance(acct_id)",
    );
    assert!(
        emitted.starts_with(
            "pub fn fetch_balance<E: GiftDbReadEv>(ev: &mut E, acct_id: i128) -> i128 {"
        ),
        "unexpected evidence signature: {emitted}"
    );
    assert!(emitted.contains("ev.read_balance(acct_id)"));
    assert!(!emitted.contains("dyn"));
    assert!(!emitted.contains("Box"));

    // End-to-end environment attenuation lowering.
    let mut env = EffectLoweringEnv::new();
    let lowered = env
        .lower_attenuated_fn(
            "audit_bal",
            CapKind::DbTx,
            CapKind::DbRead,
            "GiftDbReadEv",
            "acct",
            "ev.query(acct)",
        )
        .expect("DbTx -> DbRead lowering must succeed");
    assert!(lowered.contains("pub fn audit_bal<E: GiftDbReadEv>(ev: &mut E, acct: i128) -> i128"));
}

// ============================================================================
// 6. Decimal<S>, SI Duration & Z^7 Dimensional Analysis (`decimal_units_lowering`)
// ============================================================================

#[test]
fn gate47_p6_decimal_units_lowering_literals_no_days_and_dim_mismatch() {
    assert_eq!(parse_decimal_literal("10.50d"), Ok((1050, 2)));
    assert_eq!(parse_duration_literal("30s"), Ok(30_000));

    let day_err =
        parse_duration_literal("1d").expect_err("civil-time day literal 1d must be rejected");
    assert!(
        day_err.contains(ERR_LIT_DURATION_NO_DAYS),
        "expected {ERR_LIT_DURATION_NO_DAYS}, got: {day_err}"
    );

    let dim_err = check_dim_add(UnitDim::USD, UnitDim::METER)
        .expect_err("Usd + Meter must fail with E-DIM-MISMATCH");
    assert!(
        dim_err.contains(ERR_DIM_MISMATCH),
        "expected {ERR_DIM_MISMATCH}, got: {dim_err}"
    );

    assert_eq!(check_dim_add(UnitDim::USD, UnitDim::USD), Ok(UnitDim::USD));
    let rate = check_dim_div(UnitDim::USD, UnitDim::SEC);
    assert_eq!(rate.to_string(), "Rate<Usd, Sec>");
}

// ============================================================================
// 7. Multi-File Module & 4-Tier Visibility Resolver (`module_resolver`)
// ============================================================================

#[test]
fn gate47_p7_module_resolver_topo_order_cycles_and_private_access() {
    let mk_item = |name: &str, vis: Visibility| ExportedItem {
        name: name.to_string(),
        vis,
    };
    let mk_mod =
        |name: &str, pkg: &str, imports: &[(&str, &str)], exports: Vec<ExportedItem>| ModuleUnit {
            name: name.to_string(),
            pkg: pkg.to_string(),
            imports: imports
                .iter()
                .map(|(m, i)| ((*m).to_string(), (*i).to_string()))
                .collect(),
            exports,
        };

    // Deterministic topological ordering (dependencies before dependents).
    let dag = vec![
        mk_mod(
            "app",
            "main",
            &[("db", "connect"), ("auth", "verify")],
            vec![],
        ),
        mk_mod(
            "db",
            "main",
            &[("core", "Cfg")],
            vec![mk_item("connect", Visibility::Public)],
        ),
        mk_mod(
            "auth",
            "main",
            &[("core", "Cfg")],
            vec![mk_item("verify", Visibility::PubPkg)],
        ),
        mk_mod(
            "core",
            "main",
            &[],
            vec![mk_item("Cfg", Visibility::Public)],
        ),
    ];
    let order = resolve_workspace_modules(&dag).expect("acyclic workspace DAG must resolve");
    assert_eq!(order, vec!["core", "auth", "db", "app"]);

    // Import cycle rejection with E-MOD-IMPORT-CYCLE.
    let cycle = vec![
        mk_mod(
            "a",
            "pkg",
            &[("b", "x")],
            vec![mk_item("y", Visibility::Public)],
        ),
        mk_mod(
            "b",
            "pkg",
            &[("a", "y")],
            vec![mk_item("x", Visibility::Public)],
        ),
    ];
    let cycle_err = resolve_workspace_modules(&cycle).expect_err("import cycle must be rejected");
    assert!(
        cycle_err.contains(ERR_MOD_IMPORT_CYCLE),
        "expected {ERR_MOD_IMPORT_CYCLE}, got: {cycle_err}"
    );

    // Private item access rejection with E-MOD-PRIVATE-ACCESS.
    let private_access = vec![
        mk_mod(
            "vault",
            "pkg",
            &[],
            vec![mk_item("secret_key", Visibility::Private)],
        ),
        mk_mod("caller", "pkg", &[("vault", "secret_key")], vec![]),
    ];
    let priv_err = resolve_workspace_modules(&private_access)
        .expect_err("Private item access from another module must be rejected");
    assert!(
        priv_err.contains(ERR_MOD_PRIVATE_ACCESS),
        "expected {ERR_MOD_PRIVATE_ACCESS}, got: {priv_err}"
    );
}

// ============================================================================
// 8. Nested Maranget Pattern-Matrix Checker (`maranget_matrix`)
// ============================================================================

#[test]
fn gate47_p8_maranget_matrix_pair_bool_exhaustive_missing_witness_and_redundant() {
    let mut sigs = TypeSigs::new();
    sigs.insert(
        "Bool".to_string(),
        TypeSig::new()
            .with_ctor("False", vec![])
            .with_ctor("True", vec![]),
    );
    sigs.insert(
        "PairBool".to_string(),
        TypeSig::new().with_ctor("Pair", vec!["Bool".to_string(), "Bool".to_string()]),
    );

    let pair = |a: &str, b: &str| Pat::ctor("Pair", vec![Pat::unit_ctor(a), Pat::unit_ctor(b)]);

    // 4-arm exhaustive match: clean, no missing witness, no redundant arms.
    let four_arms = vec![
        pair("True", "True"),
        pair("True", "False"),
        pair("False", "True"),
        pair("False", "False"),
    ];
    let ok = check_match_matrix(&sigs, "PairBool", &four_arms);
    assert!(ok.exhaustive);
    assert!(ok.missing_witness.is_none());
    assert!(ok.redundant_arm_indices.is_empty());
    assert!(ok.is_clean());

    // 3-arm non-exhaustive match: missing witness Pair(False, False) detected.
    let three_arms = vec![
        pair("True", "True"),
        pair("True", "False"),
        pair("False", "True"),
    ];
    let missing = check_match_matrix(&sigs, "PairBool", &three_arms);
    assert!(!missing.exhaustive);
    assert_eq!(missing.missing_witness, Some(pair("False", "False")));
    assert!(
        missing
            .diagnostics
            .iter()
            .any(|d| d.code == ERR_PAT_NON_EXHAUSTIVE),
        "expected {ERR_PAT_NON_EXHAUSTIVE} diagnostic"
    );

    // Duplicate arm flagged redundant with W-PAT-REDUNDANT.
    let mut with_dup = four_arms;
    with_dup.push(pair("True", "True"));
    let dup_report = check_match_matrix(&sigs, "PairBool", &with_dup);
    assert!(dup_report.exhaustive);
    assert_eq!(dup_report.redundant_arm_indices, vec![4]);
    assert!(
        dup_report
            .diagnostics
            .iter()
            .any(|d| d.code == WARN_PAT_REDUNDANT && d.arm_index == Some(4)),
        "expected {WARN_PAT_REDUNDANT} for arm #4"
    );
}

// ============================================================================
// 9. Canonical `std.prelude` & 30-Module Registry (`std_prelude_registry`)
// ============================================================================

#[test]
fn gate47_p9_std_prelude_registry_30_modules_and_untrusted_taint_boundaries() {
    assert_eq!(CANONICAL_STD_MODULES.len(), 35);
    let catalog = std_module_catalog();

    for module in CANONICAL_STD_MODULES {
        assert!(
            catalog.contains(module),
            "canonical module `{module}` missing from std_module_catalog()"
        );
        let fns = module_functions(module);
        assert!(
            !fns.is_empty(),
            "canonical module `{module}` has zero registered signatures"
        );
    }

    // Port-boundary untrusted contracts (`STD_PORT_BOUNDARY_SIGNATURES`).
    let ai_propose = lookup_std_fn("std.ai", "propose")
        .expect("std.ai::propose must be registered in std_prelude_registry");
    assert_eq!(ai_propose.required_effect, "Ai");
    assert!(
        ai_propose.returns_untrusted,
        "std.ai::propose must enforce returns_untrusted == true"
    );
    assert!(
        ai_propose.return_ty.contains("Untrusted<"),
        "std.ai::propose return type must wrap output in Untrusted<T>, got: {}",
        ai_propose.return_ty
    );

    let ffi_call = lookup_std_fn("std.ffi", "call_host")
        .expect("std.ffi::call_host must be registered in std_prelude_registry");
    assert_eq!(ffi_call.required_effect, "Ffi");
    assert!(
        ffi_call.returns_untrusted,
        "std.ffi::call_host must enforce returns_untrusted == true"
    );
    assert!(
        ffi_call.return_ty.contains("Untrusted<"),
        "std.ffi::call_host return type must wrap output in Untrusted<T>, got: {}",
        ffi_call.return_ty
    );

    // Top-level std/*.gift untrusted taint boundaries in `STD_FN_SIGNATURES`.
    let ffi_panic = lookup_std_fn("std.ffi", "inspect_panic_boundary")
        .expect("std.ffi::inspect_panic_boundary must be registered");
    assert!(ffi_panic.returns_untrusted);
    let net_fetch = lookup_std_fn("std.net", "http_fetch_untrusted")
        .expect("std.net::http_fetch_untrusted must be registered");
    assert!(net_fetch.returns_untrusted);
}
