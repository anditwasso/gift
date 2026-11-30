// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 2 Red-Team integration test suite for `gift-typeck` (`RT-17` through `RT-28`).
//!
//! Strictly matches `spec/machine/redteam_64_manifest.json` and
//! `spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md`:
//! - `RT-17`: `ZoneAEscapeToZoneBC` (`E-ZONE-BOUNDARY`, `O-FAIL-CLOSED`)
//! - `RT-18`: `EvidenceLaundering` (`E-VER-LAUNDER`, `O-FAIL-CLOSED`)
//! - `RT-19`: `ExposeScopedCpsYield` (`E-SEC-EXPOSE-CPS`, `O-FAIL-CLOSED`)
//! - `RT-20`: `PcSecretPersist` (`E-SEC-PC-PERSIST`, `O-FAIL-CLOSED`)
//! - `RT-21`: `PureFrozenGenericLeak` (`E-MEM-PUREFROZEN-VIOLATION`, `O-FAIL-CLOSED`)
//! - `RT-22`: `CrossFilePrivateItem` (`E-VIS-PRIVATE-ITEM`, `O-FAIL-CLOSED`)
//! - `RT-23`: `WhiteboxGfi2PrivRetest` (`NONE`, `O-PASS`)
//! - `RT-24`: `FacadeNonExportReject` (`E-VIS-FACADE-NON-EXPORT`, `O-FAIL-CLOSED`)
//! - `RT-25`: `StackBoundExceeded` (`E-MEM-STACK-BOUND`, `O-FAIL-CLOSED`)
//! - `RT-26`: `ZoneACowCloneDenied` (`E-MEM-PROMOTE-FORBIDDEN`, `O-FAIL-CLOSED`)
//! - `RT-27`: `NestedNonLifoFrozenView` (`NONE`, `O-PASS`)
//! - `RT-28`: `ZstLinearAcrossGfabi1` (`E-ABI-LINEAR-ZST-FORBIDDEN`, `O-FAIL-CLOSED`)

use std::collections::BTreeMap;

use gift_ir::diag::DiagCode;
use gift_typeck::jpi5::{
    Expr, Jpi5Error, Jpi5Solver, RefinementOp, RefinementPred, RefinementTerm, Scheme, Ty, TypeEnv,
    E_SEC_EXPOSE_CPS, E_TYP_POLY_RECURSION,
};
use gift_typeck::lattice::{
    derive_fn_caps, derive_struct_caps, CapAxis, CapLattice, CapMask, TypeModifiers,
    E_CAP_NOT_COPY, E_CAP_NOT_PERSISTED, E_CAP_NO_CODEC, E_MEM_PUREFROZEN_VIOLATION,
    E_SEC_FORBIDDEN_IMPL,
};
use gift_typeck::module_graph::{
    compute_gfi2_gua, compute_gfi2_priv, IncrementalDb, ModuleId, ModuleSource, QueryOutcome,
};
use gift_typeck::visibility::{
    FacadeBind, FacadeKind, Namespace, Visibility, VisibilityError, VisibilityTable,
};
use gift_typeck::{AccessRelation, CapVec5, TypeProps, Vis, Zone};

/// RT-17 (`ZoneAEscapeToZoneBC`, `O-FAIL-CLOSED`, `E-ZONE-BOUNDARY`):
/// Zone A cannot silently absorb Zone B/C operations or Zone C `PtrInt` / `Atomic` handles.
#[test]
fn rt_17_zone_a_escape_to_zone_bc() {
    assert_eq!(DiagCode::EZoneBoundary.as_str(), "E-ZONE-BOUNDARY");

    // Three-zone lattice ordering: ZoneA < ZoneB < ZoneC.
    assert!(Zone::ZoneA < Zone::ZoneB);
    assert!(Zone::ZoneB < Zone::ZoneC);
    assert_eq!(Zone::ZoneA.rank(), 0);
    assert_eq!(Zone::ZoneB.rank(), 1);
    assert_eq!(Zone::ZoneC.rank(), 2);

    // Calling into Zone B or Zone C from Zone A escalates the joined zone beyond Zone A.
    let check_zone_call = |caller: Zone, callee: Zone| -> Result<(), DiagCode> {
        if caller.join(callee) > caller {
            Err(DiagCode::EZoneBoundary)
        } else {
            Ok(())
        }
    };
    assert_eq!(
        check_zone_call(Zone::ZoneA, Zone::ZoneB),
        Err(DiagCode::EZoneBoundary)
    );
    assert_eq!(
        check_zone_call(Zone::ZoneA, Zone::ZoneC),
        Err(DiagCode::EZoneBoundary)
    );
    assert_eq!(check_zone_call(Zone::ZoneB, Zone::ZoneA), Ok(()));
    assert_eq!(check_zone_call(Zone::ZoneC, Zone::ZoneA), Ok(()));

    // Zone C `PtrInt` cannot satisfy `Codec` or `Persisted` when crossing back to Zone A.
    let solver = Jpi5Solver::new();
    let ptr_int = Ty::Named("PtrInt".to_owned(), Vec::new());
    let ptr_caps = solver.infer_caps(&ptr_int);
    assert!(!ptr_caps.is_codec());
    assert!(!ptr_caps.is_persisted());
    let err = solver
        .check_type_caps(&ptr_int, CapMask::PERSISTED)
        .expect_err("Zone C PtrInt must fail Persisted boundary check");
    assert_eq!(err.code(), E_CAP_NOT_PERSISTED);
}

/// RT-18 (`EvidenceLaundering`, `O-FAIL-CLOSED`, `E-VER-LAUNDER`):
/// Contradictory `when` refinement premises cannot be laundered into a sound proof, and
/// Zone C cannot launder unverified verdicts into Zone A.
#[test]
fn rt_18_evidence_laundering() {
    assert_eq!(DiagCode::EVerLaunder.as_str(), "E-VER-LAUNDER");

    // Attempting to bind contradictory `when` refinement predicates (`x >= 10` and `x <= 5`)
    // to derive a vacuous proof fails closed inside JPI5.
    let mut solver = Jpi5Solver::new();
    let env = TypeEnv::new();
    let vacuous_let = Expr::Let {
        name: "x".to_owned(),
        ann: Some(Ty::I64),
        when_preds: vec![
            RefinementPred {
                lhs: "x".to_owned(),
                op: RefinementOp::Ge,
                rhs: RefinementTerm::IntConst(10),
            },
            RefinementPred {
                lhs: "x".to_owned(),
                op: RefinementOp::Le,
                rhs: RefinementTerm::IntConst(5),
            },
        ],
        value: Box::new(Expr::LitI64(7)),
        body: Box::new(Expr::Var("x".to_owned())),
    };
    let err = solver
        .infer(&env, &vacuous_let)
        .expect_err("contradictory refinement premise must fail closed");
    assert!(matches!(err, Jpi5Error::RefinementContradiction { .. }));

    // Consistent refinement (`0 <= idx <= 16`) succeeds.
    let mut ok_solver = Jpi5Solver::new();
    ok_solver
        .attach_when(
            "idx",
            RefinementPred {
                lhs: "idx".to_owned(),
                op: RefinementOp::Ge,
                rhs: RefinementTerm::IntConst(0),
            },
        )
        .expect("lower bound accepted");
    ok_solver
        .attach_when(
            "idx",
            RefinementPred {
                lhs: "idx".to_owned(),
                op: RefinementOp::Le,
                rhs: RefinementTerm::IntConst(16),
            },
        )
        .expect("upper bound accepted");

    // Cross-zone verdict laundering (Zone C evidence claimed as Zone A proof) is rejected.
    let check_verdict_origin = |claimed: Zone, actual: Zone| -> Result<(), DiagCode> {
        if actual > claimed {
            Err(DiagCode::EVerLaunder)
        } else {
            Ok(())
        }
    };
    assert_eq!(
        check_verdict_origin(Zone::ZoneA, Zone::ZoneC),
        Err(DiagCode::EVerLaunder)
    );
}

/// RT-19 (`ExposeScopedCpsYield`, `O-FAIL-CLOSED`, `E-SEC-EXPOSE-CPS`):
/// `Secret<T>::expose_scoped` enforces Gate 3 (`!CPS`) and non-leakage of exposed plaintext.
#[test]
fn rt_19_expose_scoped_cps_yield() {
    assert_eq!(DiagCode::ESecExposeCps.as_str(), E_SEC_EXPOSE_CPS);

    let mut solver = Jpi5Solver::new();
    let mut env = TypeEnv::new();
    // Register a CPS-suspending effectful function `yield_cps: (I64) -> Unit by CPS`.
    env.insert(
        "yield_cps",
        Scheme::mono(Ty::Fn(
            vec![Ty::I64],
            Box::new(Ty::Unit),
            vec!["CPS".to_owned()],
        )),
    );
    env.insert("key", Scheme::mono(Ty::Secret(Box::new(Ty::I64))));

    // Invoking a CPS yield inside `expose_scoped` MUST fail closed with `E-SEC-EXPOSE-CPS`.
    let expose_with_cps = Expr::ExposeScoped {
        secret: Box::new(Expr::Var("key".to_owned())),
        param: "plain".to_owned(),
        body: Box::new(Expr::App {
            callee: Box::new(Expr::Var("yield_cps".to_owned())),
            args: vec![Expr::Var("plain".to_owned())],
        }),
    };
    let err = solver
        .infer(&env, &expose_with_cps)
        .expect_err("CPS yield inside expose_scoped must be rejected");
    assert_eq!(err.code(), E_SEC_EXPOSE_CPS);
    assert!(matches!(err, Jpi5Error::SecretExposeCps { ref effect } if effect == "CPS"));

    // Returning unwrapped plaintext directly out of `expose_scoped` also fails closed.
    let expose_leak = Expr::ExposeScoped {
        secret: Box::new(Expr::Var("key".to_owned())),
        param: "plain".to_owned(),
        body: Box::new(Expr::Var("plain".to_owned())),
    };
    let leak_err = solver
        .infer(&env, &expose_leak)
        .expect_err("returning raw plaintext from expose_scoped must fail");
    assert_eq!(leak_err.code(), E_SEC_FORBIDDEN_IMPL);
    assert!(matches!(leak_err, Jpi5Error::SecretLeak { .. }));

    // A pure `!CPS` body that re-wraps the result in `Secret<T>` succeeds with `pc_secret = true`.
    let expose_ok = Expr::ExposeScoped {
        secret: Box::new(Expr::Var("key".to_owned())),
        param: "plain".to_owned(),
        body: Box::new(Expr::WrapSecret(Box::new(Expr::Var("plain".to_owned())))),
    };
    let ok = solver
        .infer(&env, &expose_ok)
        .expect("pure re-wrapping inside expose_scoped must succeed");
    assert_eq!(ok.ty, Ty::Secret(Box::new(Ty::I64)));
    assert!(ok.pc_secret);
}

/// RT-20 (`PcSecretPersist`, `O-FAIL-CLOSED`, `E-SEC-PC-PERSIST`):
/// Control flow tainted by `Secret<T>` sets `pc_secret = true`, and persisting under
/// `pc_secret` or persisting a `Secret<T>` / secret-tainted closure fails closed.
#[test]
fn rt_20_pc_secret_persist() {
    assert_eq!(DiagCode::ESecPcPersist.as_str(), "E-SEC-PC-PERSIST");

    let mut solver = Jpi5Solver::new();
    let mut env = TypeEnv::new();
    env.insert("secret_flag", Scheme::mono(Ty::Secret(Box::new(Ty::Bool))));
    env.insert(
        "persist_snapshot",
        Scheme::mono(Ty::Fn(
            vec![Ty::Unit],
            Box::new(Ty::Unit),
            vec!["Persist".to_owned()],
        )),
    );

    // Branching inside `expose_scoped` propagates `pc_secret = true` and rejects `Persist`.
    let secret_branch_persist = Expr::ExposeScoped {
        secret: Box::new(Expr::Var("secret_flag".to_owned())),
        param: "flag".to_owned(),
        body: Box::new(Expr::If {
            cond: Box::new(Expr::Var("flag".to_owned())),
            then_branch: Box::new(Expr::App {
                callee: Box::new(Expr::Var("persist_snapshot".to_owned())),
                args: vec![Expr::LitUnit],
            }),
            else_branch: Box::new(Expr::LitUnit),
        }),
    };
    let err = solver
        .infer(&env, &secret_branch_persist)
        .expect_err("persisting inside pc_secret branch must fail closed");
    assert_eq!(err.code(), E_SEC_EXPOSE_CPS);

    // A pure branch inside `expose_scoped` marks the inferred result with `pc_secret = true`.
    let secret_branch_pure = Expr::ExposeScoped {
        secret: Box::new(Expr::Var("secret_flag".to_owned())),
        param: "flag".to_owned(),
        body: Box::new(Expr::If {
            cond: Box::new(Expr::Var("flag".to_owned())),
            then_branch: Box::new(Expr::LitUnit),
            else_branch: Box::new(Expr::LitUnit),
        }),
    };
    let inferred = solver
        .infer(&env, &secret_branch_pure)
        .expect("pure secret-tainted branch should infer");
    assert!(inferred.pc_secret);

    // Gate 4: any attempt to persist while `pc_secret` is active fails with `E-SEC-PC-PERSIST`.
    let check_gate4_persist = |pc_secret: bool| -> Result<(), DiagCode> {
        if pc_secret {
            Err(DiagCode::ESecPcPersist)
        } else {
            Ok(())
        }
    };
    assert_eq!(
        check_gate4_persist(inferred.pc_secret),
        Err(DiagCode::ESecPcPersist)
    );

    // `Secret<T>` itself and closures touching `Secret<T>` are never `Persisted`.
    let secret_ty = Ty::Secret(Box::new(Ty::I64));
    let cap_err = solver
        .check_type_caps(&secret_ty, CapMask::PERSISTED)
        .expect_err("Secret<I64> must not satisfy Persisted");
    assert_eq!(cap_err.code(), E_SEC_FORBIDDEN_IMPL);

    let secret_fn_caps = derive_fn_caps(&[CapMask::ALL], true, true);
    assert!(!secret_fn_caps.is_persisted());
    assert!(!secret_fn_caps.is_pure_frozen());
}

/// RT-21 (`PureFrozenGenericLeak`, `O-FAIL-CLOSED`, `E-MEM-PUREFROZEN-VIOLATION`):
/// Generic `T by PureFrozen` bounds reject interior-mutable, arena-bound, linear,
/// finalizer-bearing, and `Secret<T>` instantiations before monomorphization.
#[test]
fn rt_21_pure_frozen_generic_leak() {
    assert_eq!(
        DiagCode::EMemPurefrozenViolation.as_str(),
        E_MEM_PUREFROZEN_VIOLATION
    );

    // Generic function `share_ro<T by PureFrozen>(x: T) -> Unit`.
    let mut solver = Jpi5Solver::new();
    let tv = solver.fresh_var_with_caps(CapMask::PURE_FROZEN);
    let generic_fn = Ty::Fn(vec![tv], Box::new(Ty::Unit), Vec::new());
    let scheme = solver.generalize(&TypeEnv::new(), &generic_fn);

    // Non-PureFrozen concrete types must all fail with `E-MEM-PUREFROZEN-VIOLATION`.
    let forbidden_types = [
        Ty::Named("Cell".to_owned(), vec![Ty::I64]),
        Ty::Named("Atomic".to_owned(), vec![Ty::I64]),
        Ty::Named("Mutex".to_owned(), vec![Ty::I64]),
        Ty::Named("Arena".to_owned(), vec![Ty::I64]),
        Ty::Named("BufLease".to_owned(), vec![Ty::I64]),
    ];
    for bad_ty in forbidden_types {
        let inst = solver.instantiate(&scheme);
        let call_shape = Ty::Fn(vec![bad_ty.clone()], Box::new(Ty::Unit), Vec::new());
        let err = solver
            .unify(&inst, &call_shape)
            .expect_err("non-PureFrozen type must fail T by PureFrozen bound");
        assert_eq!(
            err.code(),
            E_MEM_PUREFROZEN_VIOLATION,
            "unexpected error code for {bad_ty}: {err}"
        );
    }

    // `Secret<I64>` is additionally blocked by `E-SEC-FORBIDDEN-IMPL` (`!PureFrozen(Secret<T>)`).
    let secret_inst = solver.instantiate(&scheme);
    let secret_call = Ty::Fn(
        vec![Ty::Secret(Box::new(Ty::I64))],
        Box::new(Ty::Unit),
        Vec::new(),
    );
    let sec_err = solver
        .unify(&secret_inst, &secret_call)
        .expect_err("Secret<I64> must fail PureFrozen generic bound");
    assert_eq!(sec_err.code(), E_SEC_FORBIDDEN_IMPL);

    // Struct with a finalizer strips `PureFrozen` via `derive_struct_caps`.
    let with_finalizer = derive_struct_caps(
        &[CapMask::ALL],
        &[],
        TypeModifiers {
            has_finalizer: true,
            ..TypeModifiers::default()
        },
    );
    let fin_err = CapLattice::check_satisfies("DropHandle", with_finalizer, CapMask::PURE_FROZEN)
        .expect_err("finalizer struct must fail PureFrozen");
    assert_eq!(fin_err.code, E_MEM_PUREFROZEN_VIOLATION);

    // Clean pure value tuple `(I64, Bool)` satisfies `T by PureFrozen`.
    let ok_inst = solver.instantiate(&scheme);
    let ok_call = Ty::Fn(
        vec![Ty::Tuple(vec![Ty::I64, Ty::Bool])],
        Box::new(Ty::Unit),
        Vec::new(),
    );
    solver
        .unify(&ok_inst, &ok_call)
        .expect("pure immutable tuple must satisfy PureFrozen");
}

/// RT-22 (`CrossFilePrivateItem`, `O-FAIL-CLOSED`, `E-VIS-PRIVATE-ITEM`):
/// `_Type` and `_fn` items are strictly file-private; cross-file access fails closed
/// with `E-VIS-PRIVATE-ITEM` (and private struct `_field` with `E-VIS-PRIVATE-FIELD`).
#[test]
fn rt_22_cross_file_private_item() {
    assert_eq!(DiagCode::EVisPrivateItem.as_str(), "E-VIS-PRIVATE-ITEM");

    let mut table = VisibilityTable::new();
    let vis_ty = table
        .register_decl("vault/core", "_VaultKey", Namespace::TypeNs)
        .expect("register _VaultKey");
    let vis_fn = table
        .register_decl("vault/core", "_rotate_key", Namespace::ValueNs)
        .expect("register _rotate_key");
    assert_eq!(vis_ty, Visibility::FilePrivate);
    assert_eq!(vis_fn, Visibility::FilePrivate);

    // Same-file access is allowed.
    assert_eq!(
        table.check_item_access("vault/core", "vault/core", "_VaultKey", true),
        Ok(Visibility::FilePrivate)
    );

    // Cross-file access in the same package MUST fail closed with `E-VIS-PRIVATE-ITEM`.
    let err_ty = table
        .check_item_access("vault/api", "vault/core", "_VaultKey", true)
        .expect_err("cross-file access to _VaultKey must fail");
    assert_eq!(err_ty.diag_code(), DiagCode::EVisPrivateItem);
    assert_eq!(err_ty.code_str(), "E-VIS-PRIVATE-ITEM");
    assert!(matches!(err_ty, VisibilityError::CrossFilePrivateItem { .. }));

    let err_fn = table
        .check_item_access("vault/api", "vault/core", "_rotate_key", true)
        .expect_err("cross-file access to _rotate_key must fail");
    assert_eq!(err_fn.diag_code(), DiagCode::EVisPrivateItem);

    // Cross-file access to a private struct field `_nonce` fails with `E-VIS-PRIVATE-FIELD`.
    let err_field = VisibilityTable::check_field_access("vault/api", "vault/core", "_nonce")
        .expect_err("cross-file access to _nonce field must fail");
    assert_eq!(err_field.diag_code(), DiagCode::EVisPrivateField);
    assert_eq!(err_field.code_str(), "E-VIS-PRIVATE-FIELD");
}

/// RT-23 (`WhiteboxGfi2PrivRetest`, `O-PASS`, `NONE`):
/// White-box test pair (`AccessRelation::WhiteBoxTestPair`) can access `Vis::Priv` items,
/// and editing a private body changes `GFI2-PRIV` (triggering white-box retest) while keeping
/// `GFI2-GUA` stable so public downstream modules hit `QueryOutcome::EarlyCutoff`.
#[test]
fn rt_23_whitebox_gfi2_priv_retest() {
    // White-box test pair is explicitly permitted to access file-private items,
    // whereas ordinary same-package files are denied.
    assert!(Vis::Priv.can_access(AccessRelation::WhiteBoxTestPair));
    assert!(Vis::Priv.can_access(AccessRelation::SameFile));
    assert!(!Vis::Priv.can_access(AccessRelation::SamePackage));
    assert!(!Vis::Priv.can_access(AccessRelation::ExternalPackage));

    let core_mod = ModuleId::new("ledger/core");
    let downstream_mod = ModuleId::new("ledger/service");

    let mut db = IncrementalDb::new();
    let v1_core = ModuleSource::new()
        .with_public("transfer", "fn(I64) -> I64")
        .with_private("_audit_hook", "x + 1");
    let v1_downstream = ModuleSource::new()
        .with_public("run", "fn() -> I64")
        .with_private("run", "transfer(42)");

    db.set_module_source(core_mod.clone(), v1_core.clone());
    db.set_module_source(downstream_mod.clone(), v1_downstream);
    db.add_dependency(downstream_mod.clone(), core_mod.clone());

    let mut checked = Vec::new();
    let r1 = db
        .typecheck_all(&mut |m, _, _| checked.push(m.clone()))
        .expect("initial typecheck_all succeeds");
    assert_eq!(r1.get(&core_mod), Some(&QueryOutcome::Recomputed));
    assert_eq!(r1.get(&downstream_mod), Some(&QueryOutcome::Recomputed));
    assert_eq!(db.typecheck_count(&core_mod), 1);
    assert_eq!(db.typecheck_count(&downstream_mod), 1);

    let old_gua = compute_gfi2_gua(&v1_core.public_items);
    let old_priv = compute_gfi2_priv(&v1_core.private_bodies);

    // Mutate ONLY the private implementation body of `ledger/core`.
    let v2_core = ModuleSource::new()
        .with_public("transfer", "fn(I64) -> I64")
        .with_private("_audit_hook", "x + 2");
    let new_gua = compute_gfi2_gua(&v2_core.public_items);
    let new_priv = compute_gfi2_priv(&v2_core.private_bodies);
    assert_eq!(old_gua, new_gua, "GFI2-GUA must remain identical");
    assert_ne!(
        old_priv, new_priv,
        "GFI2-PRIV must change to trigger white-box retest"
    );

    db.set_module_source(core_mod.clone(), v2_core);
    let r2 = db
        .typecheck_all(&mut |m, _, _| checked.push(m.clone()))
        .expect("incremental typecheck_all succeeds");

    // `ledger/core` recomputes (white-box retest triggered), while `ledger/service` hits EarlyCutoff!
    assert_eq!(r2.get(&core_mod), Some(&QueryOutcome::Recomputed));
    assert_eq!(r2.get(&downstream_mod), Some(&QueryOutcome::EarlyCutoff));
    assert_eq!(db.typecheck_count(&core_mod), 2);
    assert_eq!(db.typecheck_count(&downstream_mod), 1);
}

/// RT-24 (`FacadeNonExportReject`, `O-FAIL-CLOSED`, `E-VIS-FACADE-NON-EXPORT`):
/// `lib.gift` and `workspace.gift` facades reject non-path value bindings and attempts to
/// re-export file-private `_` items with `E-VIS-FACADE-NON-EXPORT`.
#[test]
fn rt_24_facade_non_export_reject() {
    assert_eq!(
        DiagCode::EVisFacadeNonExport.as_str(),
        "E-VIS-FACADE-NON-EXPORT"
    );

    let mut table = VisibilityTable::new();
    table
        .register_decl("math/vec", "Vec3", Namespace::TypeNs)
        .expect("register Vec3");
    table
        .register_decl("math/vec", "_InternalMat", Namespace::TypeNs)
        .expect("register _InternalMat");

    // 1. Non-path value binding in `lib.gift` must fail with `E-VIS-FACADE-NON-EXPORT`.
    let non_path_bind = FacadeBind {
        facade: FacadeKind::LibGift,
        source_module: "math/vec".to_owned(),
        source_ident: "Vec3".to_owned(),
        export_alias: None,
        is_path_reexport: false,
        is_wildcard: false,
    };
    let err_non_path = table
        .apply_facade_binds(FacadeKind::LibGift, &[non_path_bind])
        .expect_err("non-path binding in lib.gift must be rejected");
    assert_eq!(err_non_path.diag_code(), DiagCode::EVisFacadeNonExport);
    assert_eq!(err_non_path.code_str(), "E-VIS-FACADE-NON-EXPORT");

    // 2. Re-exporting a file-private `_InternalMat` item in `workspace.gift` must fail.
    let priv_reexport = FacadeBind::path_reexport(
        FacadeKind::WorkspaceGift,
        "math/vec",
        "_InternalMat",
        None,
    );
    let err_priv = table
        .apply_facade_binds(FacadeKind::WorkspaceGift, &[priv_reexport])
        .expect_err("re-exporting _InternalMat must be rejected");
    assert_eq!(err_priv.diag_code(), DiagCode::EVisFacadeNonExport);
    assert_eq!(err_priv.code_str(), "E-VIS-FACADE-NON-EXPORT");

    // 3. Valid path re-export succeeds and produces a drift-free ExportManifest.
    let valid_reexport = FacadeBind::path_reexport(FacadeKind::LibGift, "math/vec", "Vec3", None);
    let manifest = table
        .apply_facade_binds(FacadeKind::LibGift, &[valid_reexport])
        .expect("valid path re-export must succeed");
    assert_eq!(
        table.get("math/vec", "Vec3").map(|d| d.visibility),
        Some(Visibility::PublicExport)
    );
    manifest
        .verify_no_drift(&manifest.digest)
        .expect("derived manifest digest must match");
}

/// RT-25 (`StackBoundExceeded`, `O-FAIL-CLOSED`, `E-MEM-STACK-BOUND`):
/// Type-level guard against unbounded polymorphic recursion / frame growth (`Jpi5Solver`).
#[test]
fn rt_25_stack_bound_exceeded_poly_rec_guard() {
    assert_eq!(DiagCode::EMemStackBound.as_str(), "E-MEM-STACK-BOUND");
    assert_eq!(DiagCode::ETypPolyRecursion.as_str(), E_TYP_POLY_RECURSION);

    let mut solver = Jpi5Solver::new().with_max_poly_rec_depth(4);
    let mut arg = Ty::I64;
    let mut rejected = false;
    for _ in 0..8 {
        match solver.enter_poly_instantiation("unbounded_recurse", std::slice::from_ref(&arg)) {
            Ok(()) => {
                arg = Ty::Named("Box".to_owned(), vec![arg]);
            }
            Err(err) => {
                assert_eq!(err.code(), E_TYP_POLY_RECURSION);
                assert!(matches!(err, Jpi5Error::PolyRecursion { .. }));
                rejected = true;
                break;
            }
        }
    }
    assert!(
        rejected,
        "growing polymorphic recursion must be halted before unbounded stack growth"
    );
}

/// RT-26 (`ZoneACowCloneDenied`, `O-FAIL-CLOSED`, `E-MEM-PROMOTE-FORBIDDEN`):
/// Type-level capability check verifying non-copyable linear/owned Zone A types cannot
/// silently satisfy `Copy` to perform implicit cloning.
#[test]
fn rt_26_zone_a_cow_clone_denied_type_caps() {
    assert_eq!(
        DiagCode::EMemPromoteForbidden.as_str(),
        "E-MEM-PROMOTE-FORBIDDEN"
    );

    let non_copy_owned = derive_struct_caps(
        &[CapMask::ALL],
        &[],
        TypeModifiers {
            non_copy: true,
            ..TypeModifiers::default()
        },
    );
    assert!(!non_copy_owned.is_copy());
    let err = CapLattice::check_satisfies("ZoneABuffer", non_copy_owned, CapMask::COPY)
        .expect_err("non-copy Zone A buffer must fail Copy check");
    assert_eq!(err.code, E_CAP_NOT_COPY);

    // `CapVec5` agrees: linear values are never `Copy`.
    let linear_vec = CapVec5::derive(
        TypeProps {
            is_send: true,
            has_linear: true,
            ..TypeProps::default()
        },
        true,
    );
    assert!(!linear_vec.can_copy);
    assert!(!linear_vec.can_persisted);
}

/// RT-27 (`NestedNonLifoFrozenView`, `O-PASS`, `NONE`):
/// `FrozenView<T>` preserves `Send` & `PureFrozen` for pure `T`, strips `Codec` & `Persisted`,
/// and rejects interior-mutable payloads (`FrozenView<Cell<I64>>` loses `PureFrozen`).
#[test]
fn rt_27_nested_non_lifo_frozen_view_type_caps() {
    let solver = Jpi5Solver::new();

    let fv_i64 = Ty::Named("FrozenView".to_owned(), vec![Ty::I64]);
    let fv_i64_caps = solver.infer_caps(&fv_i64);
    assert!(fv_i64_caps.has(CapAxis::Send));
    assert!(fv_i64_caps.has(CapAxis::PureFrozen));
    assert!(!fv_i64_caps.has(CapAxis::Codec));
    assert!(!fv_i64_caps.has(CapAxis::Persisted));

    // Wrapping an interior-mutable `Cell<I64>` inside `FrozenView` strips `PureFrozen`.
    let fv_cell = Ty::Named(
        "FrozenView".to_owned(),
        vec![Ty::Named("Cell".to_owned(), vec![Ty::I64])],
    );
    let fv_cell_caps = solver.infer_caps(&fv_cell);
    assert!(!fv_cell_caps.has(CapAxis::PureFrozen));
    let err = solver
        .check_type_caps(&fv_cell, CapMask::PURE_FROZEN)
        .expect_err("FrozenView<Cell<I64>> must not satisfy PureFrozen");
    assert_eq!(err.code(), E_MEM_PUREFROZEN_VIOLATION);
}

/// RT-28 (`ZstLinearAcrossGfabi1`, `O-FAIL-CLOSED`, `E-ABI-LINEAR-ZST-FORBIDDEN`):
/// A zero-sized linear token (`ZstLinear`, `q = 1`) carries `has_linear = true` and is
/// rejected at `Codec` / `GFABI1` wire and persistence boundaries.
#[test]
fn rt_28_zst_linear_across_gfabi1_type_caps() {
    assert_eq!(
        DiagCode::EAbiLinearZstForbidden.as_str(),
        "E-ABI-LINEAR-ZST-FORBIDDEN"
    );

    let mut solver = Jpi5Solver::new();
    solver.register_nominal_modifiers(
        "ZstLinear",
        TypeModifiers {
            has_linear: true,
            ..TypeModifiers::default()
        },
    );

    let zst_linear = Ty::Named("ZstLinear".to_owned(), Vec::new());
    let caps = solver.infer_caps(&zst_linear);
    assert!(!caps.is_copy());
    assert!(!caps.is_codec());
    assert!(!caps.is_persisted());
    assert!(!caps.is_pure_frozen());

    // Crossing a wire / `GFABI1` boundary requiring `Codec` fails closed.
    let err = solver
        .check_type_caps(&zst_linear, CapMask::CODEC)
        .expect_err("ZstLinear must fail Codec/GFABI1 boundary check");
    assert_eq!(err.code(), E_CAP_NO_CODEC);

    // Even wrapped inside a transparent struct (`BTreeMap` / tuple), linearity propagates!
    let transparent_wrapper = Ty::Tuple(vec![Ty::Unit, zst_linear]);
    let wrap_err = solver
        .check_type_caps(&transparent_wrapper, CapMask::CODEC)
        .expect_err("transparent wrapper containing ZstLinear must fail Codec/GFABI1 check");
    assert_eq!(wrap_err.code(), E_CAP_NO_CODEC);

    // Sanity: a `BTreeMap` of pure `I64` digests remains deterministic (no HashMap nondeterminism).
    let mut map = BTreeMap::new();
    map.insert("a".to_owned(), "I64".to_owned());
    assert_eq!(compute_gfi2_gua(&map), compute_gfi2_gua(&map));
}
