// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `jpi5`.

use super::*;

fn var(name: &str) -> Expr {
    Expr::Var(name.to_owned())
}
fn lam(params: &[&str], body: Expr) -> Expr {
    Expr::Lam {
        params: params.iter().map(|&p| (p.to_owned(), None)).collect(),
        body: Box::new(body),
        effects: Vec::new(),
    }
}
fn app(callee: Expr, args: Vec<Expr>) -> Expr {
    Expr::App {
        callee: Box::new(callee),
        args,
    }
}
fn let_e(name: &str, when_preds: Vec<RefinementPred>, value: Expr, body: Expr) -> Expr {
    Expr::Let {
        name: name.to_owned(),
        ann: None,
        when_preds,
        value: Box::new(value),
        body: Box::new(body),
    }
}

#[test]
fn hm_inference_and_generic_instantiation() {
    let mut solver = Jpi5Solver::new();
    let expr = let_e(
        "id",
        Vec::new(),
        lam(&["x"], var("x")),
        Expr::Tuple(vec![
            app(var("id"), vec![Expr::LitI64(42)]),
            app(var("id"), vec![Expr::LitBool(true)]),
        ]),
    );
    let inf = solver
        .infer(&TypeEnv::new(), &expr)
        .expect("HM let-polymorphism");
    assert_eq!(
        (inf.ty, inf.caps),
        (Ty::Tuple(vec![Ty::I64, Ty::Bool]), CapMask::ALL)
    );
}

#[test]
fn occurs_check_rejects_infinite_type() {
    let mut solver = Jpi5Solver::new();
    let v = solver.fresh_var();
    let rec = Ty::Fn(vec![v.clone()], Box::new(Ty::I64), Vec::new());
    assert!(matches!(
        solver.unify(&v, &rec),
        Err(Jpi5Error::OccursCheck { var: 0, .. })
    ));
    assert!(matches!(
        solver.infer(&TypeEnv::new(), &lam(&["x"], app(var("x"), vec![var("x")]))),
        Err(Jpi5Error::OccursCheck { .. })
    ));
}

#[test]
fn secret_non_leakage_and_expose_scoped_gate() {
    let mut solver = Jpi5Solver::new();
    let sec_i64 = Ty::Secret(Box::new(Ty::I64));
    let leak_err = solver.unify(&sec_i64, &Ty::I64).expect_err("Secret leak");
    assert!(
        matches!(leak_err, Jpi5Error::SecretLeak { .. }) && leak_err.code() == E_SEC_FORBIDDEN_IMPL
    );
    let pf_var = solver.fresh_var_with_caps(CapMask::PURE_FROZEN);
    assert_eq!(
        solver
            .unify(&pf_var, &sec_i64)
            .expect_err("PureFrozen")
            .code(),
        E_SEC_FORBIDDEN_IMPL
    );
    let env = TypeEnv::new().extend("key", Scheme::mono(sec_i64.clone()));
    let bad = Expr::ExposeScoped {
        secret: Box::new(var("key")),
        param: "plain".into(),
        body: Box::new(var("plain")),
    };
    assert!(matches!(
        solver.infer(&env, &bad),
        Err(Jpi5Error::SecretLeak { .. })
    ));
    let good = Expr::ExposeScoped {
        secret: Box::new(var("key")),
        param: "plain".into(),
        body: Box::new(Expr::WrapSecret(Box::new(var("plain")))),
    };
    let ok = solver
        .infer(&env, &good)
        .expect("re-wrapping inside expose_scoped");
    assert!(ok.ty == sec_i64 && ok.pc_secret && !ok.caps.is_pure_frozen() && !ok.caps.is_codec());
}

#[test]
fn monokey_and_shapekey_stability() {
    let mut solver = Jpi5Solver::new();
    let (v1, v2) = (solver.fresh_var(), solver.fresh_var());
    let (p1, p2) = (
        solver.canonicalize("std::vec::push", &[v1, Ty::I64]),
        solver.canonicalize("std::vec::push", &[v2, Ty::I64]),
    );
    assert_eq!((p1.mono, p1.shape), (p2.mono, p2.shape));
    let (m_i64, m_u64) = (
        solver.canonicalize("core::swap", &[Ty::I64]),
        solver.canonicalize("core::swap", &[Ty::U64]),
    );
    assert!(
        m_i64.mono != m_u64.mono && m_i64.shape == m_u64.shape && m_i64.shape.shape_sig == "(W64)"
    );
    let fn_a = Ty::Fn(
        vec![Ty::I64],
        Box::new(Ty::Unit),
        vec!["Net".into(), "Clock".into()],
    );
    let fn_b = Ty::Fn(
        vec![Ty::I64],
        Box::new(Ty::Unit),
        vec!["Clock".into(), "Net".into()],
    );
    assert_eq!(
        solver.canonicalize("run_task", &[fn_a]).mono,
        solver.canonicalize("run_task", &[fn_b]).mono
    );
}

#[test]
fn poly_recursion_guard_and_when_refinements() {
    let mut solver = Jpi5Solver::new().with_max_poly_rec_depth(4);
    let mut cur = Ty::I64;
    for step in 0..4 {
        let res = solver.enter_poly_instantiation("grow", std::slice::from_ref(&cur));
        if step < 3 {
            assert!(res.is_ok());
        } else {
            assert_eq!(
                res.expect_err("growing poly rec").code(),
                E_TYP_POLY_RECURSION
            );
        }
        cur = Ty::Named("Box".into(), vec![cur]);
    }
    assert!(
        solver
            .attach_when(
                "idx",
                RefinementPred::new("idx", RefinementOp::Ge, RefinementTerm::IntConst(0))
            )
            .is_ok()
    );
    assert!(
        solver
            .attach_when(
                "idx",
                RefinementPred::new("idx", RefinementOp::Lt, RefinementTerm::IntConst(10))
            )
            .is_ok()
    );
    assert_eq!(solver.refinements_for("idx").len(), 2);
    assert!(matches!(
        solver.attach_when(
            "idx",
            RefinementPred::new("idx", RefinementOp::Gt, RefinementTerm::IntConst(20))
        ),
        Err(Jpi5Error::RefinementContradiction { .. })
    ));
}

#[test]
fn zero_tax_principal_inference_pure_erased_linear_omega() {
    let (mut solver, env) = (Jpi5Solver::new(), TypeEnv::new());
    let pure_if = Expr::If {
        cond: Box::new(Expr::LitBool(true)),
        then_branch: Box::new(Expr::LitI64(10)),
        else_branch: Box::new(Expr::LitI64(42)),
    };
    let j_pure = infer_zero_tax_principal(&mut solver, &env, &pure_if).expect("pure if");
    assert!(
        j_pure.ty == Ty::I64
            && j_pure.effects.is_empty()
            && j_pure.zero_annotations
            && j_pure.interval == ClosedInterval::Range(10, 42)
            && j_pure.fuel_potential == 3
    );

    for (expr, var_name, mult, iv, fuel) in [
        (
            lam(&["ghost"], Expr::LitUnit),
            "ghost",
            Multiplicity::Zero,
            Some(ClosedInterval::singleton(0)),
            None,
        ),
        (lam(&["x"], var("x")), "x", Multiplicity::One, None, Some(2)),
        (
            lam(&["x"], Expr::Tuple(vec![var("x"), var("x")])),
            "x",
            Multiplicity::Omega,
            None,
            Some(4),
        ),
    ] {
        let j = infer_zero_tax_principal(&mut solver, &env, &expr).expect("lambda judgment");
        assert!(
            j.zero_annotations
                && j.multiplicity == mult
                && j.var_multiplicities.get(var_name) == Some(&mult)
        );
        if let Some(exp_iv) = iv {
            assert_eq!(j.interval, exp_iv);
        }
        if let Some(exp_f) = fuel {
            assert_eq!(j.fuel_potential, exp_f);
        }
    }

    let lease_env = TypeEnv::new().extend(
        "buf",
        Scheme::mono(Ty::Named("BufLease".into(), Vec::new())),
    );
    let j_lease =
        infer_zero_tax_principal(&mut solver, &lease_env, &var("buf")).expect("linear lease");
    assert!(j_lease.multiplicity == Multiplicity::One && !j_lease.caps.is_copy());

    let refined = let_e(
        "n",
        vec![
            RefinementPred::new("n", RefinementOp::Ge, RefinementTerm::IntConst(0)),
            RefinementPred::new("n", RefinementOp::Le, RefinementTerm::IntConst(100)),
        ],
        Expr::LitI64(25),
        var("n"),
    );
    let j_ref = infer_zero_tax_principal(&mut solver, &env, &refined).expect("refined let");
    assert!(
        j_ref.zero_annotations
            && j_ref.ty == Ty::I64
            && j_ref.multiplicity == Multiplicity::One
            && j_ref.interval == ClosedInterval::singleton(25)
            && j_ref.fuel_potential == 3
    );
}
