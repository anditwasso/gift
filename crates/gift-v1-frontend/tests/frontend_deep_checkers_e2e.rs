// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Integration tests for all 5 deep compiler analysis modules in `gift-v1-frontend`:
//!
//!   `borrow_nll` (MVS-2A NLL borrow & aliasing disjointness checker)
//!
//!   `ifc_checker` (Mode 3 IFC/TINI noninterference & branchless `CtSelect`)
//!
//!   `stack_bound` (16 KiB acyclic `core_m0` call-graph stack bound verifier)
//!
//!   `coherence_orphan` (RFC-2451 ordered covered-type coherence & orphan rule)
//!
//!   `unifier_mgu` (Robinson/Damas-Milner first-order MGU unifier with occurs check)

const ERR_E_COH_ORPHAN_IMPL: &str = "E-COH-ORPHAN-IMPL";
const ERR_E_COH_OVERLAP_IMPL: &str = "E-COH-OVERLAP-IMPL";
const ERR_E_IFC_EXPLICIT_LEAK: &str = "E-IFC-EXPLICIT-LEAK";
const ERR_E_IFC_IMPLICIT_LEAK: &str = "E-IFC-IMPLICIT-LEAK";
const ERR_E_MEM_ALIAS_CONFLICT: &str = "E-MEM-ALIAS-CONFLICT";
const ERR_E_MEM_STACK_CYCLE: &str = "E-MEM-STACK-CYCLE";
const ERR_E_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";
const ERR_E_MEM_USE_AFTER_MOVE: &str = "E-MEM-USE-AFTER-MOVE";
const ERR_E_TYP_INFINITE_TYPE: &str = "E-TYP-INFINITE-TYPE";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";

use std::collections::BTreeMap;

use gift_v1_frontend::borrow_nll::{BorrowOp, check_mvs2a_borrows};
use gift_v1_frontend::coherence_orphan::{ImplDecl, verify_global_coherence};
use gift_v1_frontend::ifc_checker::{IfcStmt, SecLevel, check_ifc_stmts};
use gift_v1_frontend::stack_bound::{FnFrame, verify_stack_bound};
use gift_v1_frontend::unifier_mgu::{Subst, UTy, apply_subst, unify};

// ============================================================================
// 1. MVS-2A NLL Borrow & Aliasing Disjointness (`borrow_nll`)
// ============================================================================

#[test]
fn gate46_borrow_nll_valid_release_allows_reborrow_and_move() {
    let ops = vec![
        BorrowOp::Declare("buf".to_string()),
        BorrowOp::BorrowShr {
            target: "buf".to_string(),
            loan: "s1".to_string(),
        },
        BorrowOp::BorrowShr {
            target: "buf".to_string(),
            loan: "s2".to_string(),
        },
        BorrowOp::Read("buf".to_string()),
        BorrowOp::Read("s1".to_string()),
        BorrowOp::Read("s2".to_string()),
        BorrowOp::EndLoan("s1".to_string()),
        BorrowOp::EndLoan("s2".to_string()),
        BorrowOp::BorrowMut {
            target: "buf".to_string(),
            loan: "m1".to_string(),
        },
        BorrowOp::Write("m1".to_string()),
        BorrowOp::EndLoan("m1".to_string()),
        BorrowOp::Write("buf".to_string()),
        BorrowOp::MoveUse("buf".to_string()),
    ];

    assert!(check_mvs2a_borrows(&ops).is_ok());
}

#[test]
fn gate46_borrow_nll_rejects_alias_conflict() {
    // Mutable borrow while shared borrow is still active.
    let mut_while_shr = vec![
        BorrowOp::Declare("x".to_string()),
        BorrowOp::BorrowShr {
            target: "x".to_string(),
            loan: "r1".to_string(),
        },
        BorrowOp::BorrowMut {
            target: "x".to_string(),
            loan: "m1".to_string(),
        },
    ];
    let err1 = check_mvs2a_borrows(&mut_while_shr)
        .expect_err("mut borrow during active shared borrow must fail");
    assert_eq!(err1.code, ERR_E_MEM_ALIAS_CONFLICT);
    assert_eq!(err1.op_index, 2);

    // Second exclusive mutable borrow while first mutable borrow is active.
    let double_mut = vec![
        BorrowOp::Declare("x".to_string()),
        BorrowOp::BorrowMut {
            target: "x".to_string(),
            loan: "m1".to_string(),
        },
        BorrowOp::BorrowMut {
            target: "x".to_string(),
            loan: "m2".to_string(),
        },
    ];
    let err2 = check_mvs2a_borrows(&double_mut).expect_err("concurrent mutable borrows must fail");
    assert_eq!(err2.code, ERR_E_MEM_ALIAS_CONFLICT);
    assert_eq!(err2.op_index, 2);

    // Shared borrow while mutable borrow is active.
    let shr_while_mut = vec![
        BorrowOp::Declare("x".to_string()),
        BorrowOp::BorrowMut {
            target: "x".to_string(),
            loan: "m1".to_string(),
        },
        BorrowOp::BorrowShr {
            target: "x".to_string(),
            loan: "r1".to_string(),
        },
    ];
    let err3 = check_mvs2a_borrows(&shr_while_mut)
        .expect_err("shared borrow during active mutable borrow must fail");
    assert_eq!(err3.code, ERR_E_MEM_ALIAS_CONFLICT);
    assert_eq!(err3.op_index, 2);
}

#[test]
fn gate46_borrow_nll_rejects_use_after_move() {
    let read_after_move = vec![
        BorrowOp::Declare("token".to_string()),
        BorrowOp::MoveUse("token".to_string()),
        BorrowOp::Read("token".to_string()),
    ];
    let err_read =
        check_mvs2a_borrows(&read_after_move).expect_err("read after move must be rejected");
    assert_eq!(err_read.code, ERR_E_MEM_USE_AFTER_MOVE);
    assert_eq!(err_read.op_index, 2);

    let borrow_after_move = vec![
        BorrowOp::Declare("token".to_string()),
        BorrowOp::MoveUse("token".to_string()),
        BorrowOp::BorrowMut {
            target: "token".to_string(),
            loan: "m1".to_string(),
        },
    ];
    let err_borrow =
        check_mvs2a_borrows(&borrow_after_move).expect_err("borrow after move must be rejected");
    assert_eq!(err_borrow.code, ERR_E_MEM_USE_AFTER_MOVE);
    assert_eq!(err_borrow.op_index, 2);
}

// ============================================================================
// 2. Mode 3 IFC/TINI Static Information Flow Checker (`ifc_checker`)
// ============================================================================

fn ifc_env() -> BTreeMap<String, SecLevel> {
    let mut env = BTreeMap::new();
    env.insert("pub_out".to_string(), SecLevel::Low);
    env.insert("secret_acc".to_string(), SecLevel::High);
    env
}

#[test]
fn gate46_ifc_allows_valid_ct_select() {
    let env = ifc_env();
    let stmts = vec![
        IfcStmt::CtSelect {
            target: "secret_acc".to_string(),
            cond_level: SecLevel::High,
            val_level: SecLevel::High,
        },
        IfcStmt::CtSelect {
            target: "secret_acc".to_string(),
            cond_level: SecLevel::High,
            val_level: SecLevel::Low,
        },
        IfcStmt::Assign {
            target: "pub_out".to_string(),
            expr_level: SecLevel::Low,
        },
    ];

    assert!(check_ifc_stmts(&env, SecLevel::Low, &stmts).is_ok());
    assert!(check_ifc_stmts(&env, SecLevel::High, &stmts[..2]).is_ok());
}

#[test]
fn gate46_ifc_rejects_explicit_leak() {
    let env = ifc_env();
    let direct_leak = vec![IfcStmt::Assign {
        target: "pub_out".to_string(),
        expr_level: SecLevel::High,
    }];
    let err = check_ifc_stmts(&env, SecLevel::Low, &direct_leak)
        .expect_err("High -> Low assignment must fail");
    assert_eq!(err.code, ERR_E_IFC_EXPLICIT_LEAK);
    assert_eq!(err.target.as_deref(), Some("pub_out"));

    let ct_select_leak = vec![IfcStmt::CtSelect {
        target: "pub_out".to_string(),
        cond_level: SecLevel::High,
        val_level: SecLevel::Low,
    }];
    let err_ct = check_ifc_stmts(&env, SecLevel::Low, &ct_select_leak)
        .expect_err("CtSelect with secret cond into Low target must fail");
    assert_eq!(err_ct.code, ERR_E_IFC_EXPLICIT_LEAK);
}

#[test]
fn gate46_ifc_rejects_implicit_leak() {
    let env = ifc_env();
    let stmts = vec![IfcStmt::If {
        cond_level: SecLevel::High,
        then_body: vec![IfcStmt::Assign {
            target: "pub_out".to_string(),
            expr_level: SecLevel::Low,
        }],
        else_body: vec![],
    }];

    let err = check_ifc_stmts(&env, SecLevel::Low, &stmts)
        .expect_err("Low write under High pc must fail");
    assert_eq!(err.code, ERR_E_IFC_IMPLICIT_LEAK);
    assert_eq!(err.target.as_deref(), Some("pub_out"));
}

// ============================================================================
// 3. 16 KiB Acyclic Call-Graph Stack Bound Verifier (`stack_bound`)
// ============================================================================

fn mk_frame(name: &str, frame_bytes: usize, callees: &[&str]) -> FnFrame {
    FnFrame {
        name: name.to_string(),
        frame_bytes,
        callees: callees.iter().map(|c| (*c).to_string()).collect(),
    }
}

#[test]
fn gate46_stack_bound_accepts_valid_acyclic_within_16384() {
    // Exact 16 KiB boundary on a single frame.
    let exact = vec![mk_frame("entry", 16_384, &[])];
    assert_eq!(verify_stack_bound(&exact, "entry").unwrap(), 16_384);

    // Diamond DAG: entry(1024) -> heavy(8192) -> leaf(2048) = 11264 <= 16384.
    let dag = vec![
        mk_frame("entry", 1_024, &["light", "heavy"]),
        mk_frame("light", 512, &["leaf"]),
        mk_frame("heavy", 8_192, &["leaf"]),
        mk_frame("leaf", 2_048, &[]),
    ];
    let worst = verify_stack_bound(&dag, "entry").expect("acyclic DAG within 16 KiB must pass");
    assert_eq!(worst, 11_264);
}

#[test]
fn gate46_stack_bound_rejects_recursion_cycle() {
    let direct = vec![mk_frame("entry", 256, &["entry"])];
    let err_direct =
        verify_stack_bound(&direct, "entry").expect_err("direct self-recursion must be rejected");
    assert_eq!(err_direct.code, ERR_E_MEM_STACK_CYCLE);

    let mutual = vec![
        mk_frame("entry", 256, &["ping"]),
        mk_frame("ping", 512, &["pong"]),
        mk_frame("pong", 512, &["ping"]),
    ];
    let err_mutual =
        verify_stack_bound(&mutual, "entry").expect_err("mutual recursion cycle must be rejected");
    assert_eq!(err_mutual.code, ERR_E_MEM_STACK_CYCLE);
}

#[test]
fn gate46_stack_bound_rejects_exceeded_16384() {
    let chain = vec![
        mk_frame("entry", 4_096, &["mid"]),
        mk_frame("mid", 8_192, &["leaf"]),
        mk_frame("leaf", 4_097, &[]),
    ];
    let err = verify_stack_bound(&chain, "entry")
        .expect_err("worst-case stack > 16384 bytes must be rejected");
    assert_eq!(err.code, ERR_E_MEM_STACK_EXCEEDED);
    assert_eq!(err.observed_bytes, 16_385);
    assert_eq!(err.limit_bytes, 16_384);
}

// ============================================================================
// 4. RFC-2451 Coherence & Orphan Rule Checker (`coherence_orphan`)
// ============================================================================

fn mk_impl(
    decl_crate: &str,
    trait_id: &str,
    trait_owner: &str,
    target_type: &str,
    type_owner: &str,
) -> ImplDecl {
    ImplDecl {
        decl_crate: decl_crate.to_string(),
        trait_id: trait_id.to_string(),
        trait_owner: trait_owner.to_string(),
        target_type: target_type.to_string(),
        type_owner: type_owner.to_string(),
    }
}

#[test]
fn gate46_coherence_accepts_valid_local_impls() {
    let impls = [
        mk_impl("ledger", "Display", "ledger", "Account", "ledger"),
        mk_impl("ledger", "StdEq", "std", "Account", "ledger"),
        mk_impl("codec", "Encode", "codec", "Account", "ledger"),
    ];
    assert!(verify_global_coherence(&impls).is_ok());
}

#[test]
fn gate46_coherence_rejects_orphan_impl() {
    let impls = [mk_impl("third_party", "StdEq", "std", "Account", "ledger")];
    let err = verify_global_coherence(&impls)
        .expect_err("foreign trait for foreign type must be rejected");
    assert_eq!(err.code, ERR_E_COH_ORPHAN_IMPL);
    assert_eq!(err.decl_crate, "third_party");
}

#[test]
fn gate46_coherence_rejects_overlap_impl() {
    let cross_crate_overlap = [
        mk_impl("codec", "Encode", "codec", "Account", "ledger"),
        mk_impl("ledger", "Encode", "codec", "Account", "ledger"),
    ];
    let err = verify_global_coherence(&cross_crate_overlap)
        .expect_err("overlapping impl across trait owner and type owner must be rejected");
    assert_eq!(err.code, ERR_E_COH_OVERLAP_IMPL);
    assert_eq!(err.conflicting_crate.as_deref(), Some("codec"));
}

// ============================================================================
// 5. Robinson / Damas-Milner MGU Unifier (`unifier_mgu`)
// ============================================================================

#[test]
fn gate46_unifier_mgu_valid_unification_is_sound_and_idempotent() {
    let t1 = UTy::arrow(UTy::Var(0), UTy::Int);
    let t2 = UTy::arrow(UTy::Bool, UTy::Var(1));
    let mut subst = Subst::new();

    unify(&t1, &t2, &mut subst).expect("compatible arrow types must unify");

    assert_eq!(subst.get(0), Some(&UTy::Bool));
    assert_eq!(subst.get(1), Some(&UTy::Int));
    let u1 = apply_subst(&subst, &t1);
    let u2 = apply_subst(&subst, &t2);
    assert_eq!(u1, u2);
    assert_eq!(u1, UTy::arrow(UTy::Bool, UTy::Int));
    assert!(subst.is_idempotent());
    assert_eq!(apply_subst(&subst, &u1), u1);
}

#[test]
fn gate46_unifier_mgu_rejects_infinite_type_occurs_check() {
    let mut subst = Subst::new();
    let cyclic_rhs = UTy::arrow(UTy::Var(0), UTy::Int);
    let err = unify(&UTy::Var(0), &cyclic_rhs, &mut subst)
        .expect_err("direct occurs-check cycle must fail");
    assert_eq!(err.code, ERR_E_TYP_INFINITE_TYPE);
    assert!(subst.is_empty());

    // Indirect cycle across two variables leaves prior substitution untouched on error.
    unify(&UTy::Var(0), &UTy::arrow(UTy::Var(1), UTy::Int), &mut subst)
        .expect("acyclic constraint must succeed");
    let before = subst.clone();
    let err_indirect = unify(
        &UTy::Var(1),
        &UTy::arrow(UTy::Var(0), UTy::Bool),
        &mut subst,
    )
    .expect_err("indirect occurs-check cycle must fail");
    assert_eq!(err_indirect.code, ERR_E_TYP_INFINITE_TYPE);
    assert_eq!(subst, before);
}

#[test]
fn gate46_unifier_mgu_rejects_type_mismatch() {
    let mut subst = Subst::new();

    let err_prim = unify(&UTy::Int, &UTy::Bool, &mut subst).expect_err("Int vs Bool must fail");
    assert_eq!(err_prim.code, ERR_E_TYP_MISMATCH);
    assert!(subst.is_empty());

    let err_named = unify(&UTy::named("Ledger"), &UTy::named("Order"), &mut subst)
        .expect_err("distinct Named types must fail");
    assert_eq!(err_named.code, ERR_E_TYP_MISMATCH);

    let err_shape = unify(&UTy::Int, &UTy::arrow(UTy::Int, UTy::Bool), &mut subst)
        .expect_err("Int vs Fn arrow must fail");
    assert_eq!(err_shape.code, ERR_E_TYP_MISMATCH);
}
