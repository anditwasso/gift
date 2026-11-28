// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, GfcVerifyError,
    verify_gfc1_proof,
};

fn var(name: &str) -> GfcTerm {
    GfcTerm::Var(name.to_string())
}

#[test]
fn gate21_valid_euf_refl_symm_trans_cong_proof() {
    // Premises: b = a, b = c
    // Goal: f(a, d) = f(c, d)
    let a = var("a");
    let b = var("b");
    let c = var("c");
    let d = var("d");

    let target = GfcFormula::Eq(
        GfcTerm::App("f".to_string(), vec![a.clone(), d.clone()]),
        GfcTerm::App("f".to_string(), vec![c.clone(), d.clone()]),
    );

    let dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![
            GfcFormula::Eq(b.clone(), a.clone()),
            GfcFormula::Eq(b.clone(), c.clone()),
        ],
        steps: vec![
            // 0: b = a
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Eq(b.clone(), a.clone()),
            },
            // 1: a = b (Symm 0)
            GfcStep {
                rule: GfcRule::Symm(0),
                conclusion: GfcFormula::Eq(a.clone(), b.clone()),
            },
            // 2: b = c
            GfcStep {
                rule: GfcRule::Assume(1),
                conclusion: GfcFormula::Eq(b.clone(), c.clone()),
            },
            // 3: a = c (Trans 1, 2)
            GfcStep {
                rule: GfcRule::Trans(1, 2),
                conclusion: GfcFormula::Eq(a.clone(), c.clone()),
            },
            // 4: d = d (Refl d)
            GfcStep {
                rule: GfcRule::Refl(d.clone()),
                conclusion: GfcFormula::Eq(d.clone(), d.clone()),
            },
            // 5: f(a, d) = f(c, d) (Cong f [3, 4])
            GfcStep {
                rule: GfcRule::Cong {
                    fn_name: "f".to_string(),
                    arg_eqs: vec![3, 4],
                },
                conclusion: target.clone(),
            },
        ],
        target: target.clone(),
    };

    let receipt = verify_gfc1_proof(&dag).expect("valid EUF proof must verify");
    assert_eq!(receipt.magic, GFC1_V2_MAGIC);
    assert_eq!(receipt.premise_count, 2);
    assert_eq!(receipt.step_count, 6);
    assert_eq!(receipt.verified_target, target);
    assert_eq!(receipt.rule_counts.get("Refl"), Some(&1));
    assert_eq!(receipt.rule_counts.get("Symm"), Some(&1));
    assert_eq!(receipt.rule_counts.get("Trans"), Some(&1));
    assert_eq!(receipt.rule_counts.get("Cong"), Some(&1));
}

#[test]
fn gate21_valid_mccarthy_adt_disjoint_and_farkas_contra_proofs() {
    // 1. McCarthy MapSelectSame + MapSelectDiff + Trans
    let m = var("m");
    let k1 = var("k1");
    let k2 = var("k2");
    let v = GfcTerm::IntLit(42);
    let stored = GfcTerm::Store(
        Box::new(m.clone()),
        Box::new(k1.clone()),
        Box::new(v.clone()),
    );

    let mccarthy_target = GfcFormula::Eq(
        GfcTerm::Select(Box::new(stored.clone()), Box::new(k2.clone())),
        GfcTerm::Select(Box::new(m.clone()), Box::new(k2.clone())),
    );
    let mccarthy_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![GfcFormula::Neq(k1.clone(), k2.clone())],
        steps: vec![
            // 0: select(store(m, k1, 42), k1) = 42
            GfcStep {
                rule: GfcRule::MapSelectSame {
                    m: m.clone(),
                    k: k1.clone(),
                    v: v.clone(),
                },
                conclusion: GfcFormula::Eq(
                    GfcTerm::Select(Box::new(stored.clone()), Box::new(k1.clone())),
                    v.clone(),
                ),
            },
            // 1: k1 != k2
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Neq(k1.clone(), k2.clone()),
            },
            // 2: select(store(m, k1, 42), k2) = select(m, k2)
            GfcStep {
                rule: GfcRule::MapSelectDiff {
                    m: m.clone(),
                    k1: k1.clone(),
                    k2: k2.clone(),
                    v: v.clone(),
                    neq_step: 1,
                },
                conclusion: mccarthy_target.clone(),
            },
        ],
        target: mccarthy_target,
    };
    let receipt = verify_gfc1_proof(&mccarthy_dag).expect("valid McCarthy proof must verify");
    assert_eq!(receipt.step_count, 3);

    // 2. AdtDisjoint: Some(x) = None() |- Bot
    let some_x = GfcTerm::Ctor("Some".to_string(), vec![var("x")]);
    let none = GfcTerm::Ctor("None".to_string(), vec![]);
    let adt_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![GfcFormula::Eq(some_x.clone(), none.clone())],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Eq(some_x, none),
            },
            GfcStep {
                rule: GfcRule::AdtDisjoint {
                    lhs_ctor: "Some".to_string(),
                    rhs_ctor: "None".to_string(),
                    eq_step: 0,
                },
                conclusion: GfcFormula::Bot,
            },
        ],
        target: GfcFormula::Bot,
    };
    let receipt = verify_gfc1_proof(&adt_dag).expect("valid AdtDisjoint proof must verify");
    assert_eq!(receipt.verified_target, GfcFormula::Bot);

    // 3. FarkasSum + FarkasContra: (4 <= 2) and (3 <= 1) |- (7 <= 3) |- Bot
    let farkas_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![
            GfcFormula::Le(GfcTerm::IntLit(4), GfcTerm::IntLit(2)),
            GfcFormula::Le(GfcTerm::IntLit(3), GfcTerm::IntLit(1)),
        ],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Le(GfcTerm::IntLit(4), GfcTerm::IntLit(2)),
            },
            GfcStep {
                rule: GfcRule::Assume(1),
                conclusion: GfcFormula::Le(GfcTerm::IntLit(3), GfcTerm::IntLit(1)),
            },
            GfcStep {
                rule: GfcRule::FarkasSum {
                    lhs_step: 0,
                    rhs_step: 1,
                },
                conclusion: GfcFormula::Le(GfcTerm::IntLit(7), GfcTerm::IntLit(3)),
            },
            GfcStep {
                rule: GfcRule::FarkasContra { le_step: 2 },
                conclusion: GfcFormula::Bot,
            },
        ],
        target: GfcFormula::Bot,
    };
    let receipt = verify_gfc1_proof(&farkas_dag).expect("valid Farkas proof must verify");
    assert_eq!(receipt.verified_target, GfcFormula::Bot);
    assert_eq!(receipt.rule_counts.get("FarkasSum"), Some(&1));
    assert_eq!(receipt.rule_counts.get("FarkasContra"), Some(&1));
}

#[test]
fn gate21_rejects_cyclic_and_forward_references() {
    let a = var("a");
    let b = var("b");

    // Self-reference (dep_idx == cur_idx)
    let self_cycle_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![],
        steps: vec![GfcStep {
            rule: GfcRule::Symm(0),
            conclusion: GfcFormula::Eq(a.clone(), b.clone()),
        }],
        target: GfcFormula::Eq(a.clone(), b.clone()),
    };
    assert_eq!(
        verify_gfc1_proof(&self_cycle_dag),
        Err(GfcVerifyError::CycleOrForwardRef {
            step_idx: 0,
            dep_idx: 0,
        })
    );

    // Forward reference (dep_idx > cur_idx)
    let forward_ref_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![GfcFormula::Eq(b.clone(), a.clone())],
        steps: vec![
            GfcStep {
                rule: GfcRule::Symm(1),
                conclusion: GfcFormula::Eq(a.clone(), b.clone()),
            },
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Eq(b.clone(), a.clone()),
            },
        ],
        target: GfcFormula::Eq(b, a),
    };
    assert_eq!(
        verify_gfc1_proof(&forward_ref_dag),
        Err(GfcVerifyError::CycleOrForwardRef {
            step_idx: 0,
            dep_idx: 1,
        })
    );
}

#[test]
fn gate21_rejects_trust_hole_zero_hole_gate() {
    let dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![],
        steps: vec![GfcStep {
            rule: GfcRule::TrustHole,
            conclusion: GfcFormula::Bot,
        }],
        target: GfcFormula::Bot,
    };

    assert_eq!(
        verify_gfc1_proof(&dag),
        Err(GfcVerifyError::ForbiddenTrustHole { step_idx: 0 })
    );
}

#[test]
fn gate21_rejects_forged_conclusion() {
    let a = var("a");
    let b = var("b");

    // Refl(a) claims a = b instead of a = a
    let forged_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![],
        steps: vec![GfcStep {
            rule: GfcRule::Refl(a.clone()),
            conclusion: GfcFormula::Eq(a.clone(), b.clone()),
        }],
        target: GfcFormula::Eq(a, b),
    };

    let err = verify_gfc1_proof(&forged_dag).expect_err("forged conclusion must be rejected");
    assert!(
        matches!(err, GfcVerifyError::RuleMismatch { step_idx: 0, .. }),
        "expected RuleMismatch at step 0, got {err:?}"
    );
}

#[test]
fn gate21_rejects_overflow_invalid_magic_and_checks_resolution_and_json_roundtrip() {
    // Checked i128 overflow in FarkasSum
    let overflow_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![
            GfcFormula::Le(GfcTerm::IntLit(i128::MAX), GfcTerm::IntLit(0)),
            GfcFormula::Le(GfcTerm::IntLit(1), GfcTerm::IntLit(0)),
        ],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Le(GfcTerm::IntLit(i128::MAX), GfcTerm::IntLit(0)),
            },
            GfcStep {
                rule: GfcRule::Assume(1),
                conclusion: GfcFormula::Le(GfcTerm::IntLit(1), GfcTerm::IntLit(0)),
            },
            GfcStep {
                rule: GfcRule::FarkasSum {
                    lhs_step: 0,
                    rhs_step: 1,
                },
                conclusion: GfcFormula::Le(GfcTerm::IntLit(i128::MIN), GfcTerm::IntLit(0)),
            },
        ],
        target: GfcFormula::Le(GfcTerm::IntLit(i128::MIN), GfcTerm::IntLit(0)),
    };
    assert_eq!(
        verify_gfc1_proof(&overflow_dag),
        Err(GfcVerifyError::ArithmeticOverflow { step_idx: 2 })
    );

    // Invalid magic rejected
    let bad_magic = GfcProofDag {
        magic: "GFC1v1".to_string(),
        premises: vec![],
        steps: vec![GfcStep {
            rule: GfcRule::Refl(var("x")),
            conclusion: GfcFormula::Eq(var("x"), var("x")),
        }],
        target: GfcFormula::Eq(var("x"), var("x")),
    };
    assert!(matches!(
        verify_gfc1_proof(&bad_magic),
        Err(GfcVerifyError::InvalidMagic { .. })
    ));

    // Resolution + Contradiction + JSON round-trip
    let p = GfcFormula::Eq(var("x"), GfcTerm::IntLit(1));
    let q = GfcFormula::Eq(var("y"), GfcTerm::IntLit(2));
    let res_dag = GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![
            GfcFormula::Clause(vec![p.clone(), q.clone()]),
            GfcFormula::Clause(vec![GfcFormula::Not(Box::new(p.clone()))]),
        ],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: GfcFormula::Clause(vec![p.clone(), q.clone()]),
            },
            GfcStep {
                rule: GfcRule::Assume(1),
                conclusion: GfcFormula::Clause(vec![GfcFormula::Not(Box::new(p.clone()))]),
            },
            GfcStep {
                rule: GfcRule::Resolution {
                    left_step: 0,
                    right_step: 1,
                    pivot: p,
                },
                conclusion: GfcFormula::Clause(vec![q.clone()]),
            },
        ],
        target: GfcFormula::Clause(vec![q]),
    };

    let json = serde_json::to_string(&res_dag).expect("serialize GfcProofDag");
    let decoded: GfcProofDag = serde_json::from_str(&json).expect("deserialize GfcProofDag");
    assert_eq!(decoded, res_dag);
    let receipt = verify_gfc1_proof(&decoded).expect("valid resolution proof must verify");
    assert_eq!(receipt.step_count, 3);
}
