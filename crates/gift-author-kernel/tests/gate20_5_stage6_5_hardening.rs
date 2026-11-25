use std::collections::BTreeMap;
use gift_author_kernel::rust_pure_bridge::audit_pure_rust_helpers;
use gift_author_kernel::session_types::{
    LocalType, SessionPayload, detect_bounded_session_deadlock, validate_affine_crash_branches,
};
use gift_author_kernel::smt_solver::{
    ConstraintPriority, LinearAtom, RelOp, SmtBudget, SmtConstraint, SmtVerdict, solve_with_mus,
};
use gift_author_kernel::workspace_gift::{
    contains_ident_token_aware, replace_qualified_ident_token_aware,
};

#[test]
fn gate20_5_pure_bridge_blocks_macro_loop_attr_leak() {
    let bad_macro = r#"
        macro_rules! sneaky { () => { unsafe {} }; }
        pub fn f(x: i64) -> i64 { x }
    "#;
    let r1 = audit_pure_rust_helpers(bad_macro);
    assert!(!r1.approved, "macro_rules! must be rejected");
    assert!(r1.violations.iter().any(|v| v.code == "ForbiddenMacroDefinition"));

    let bad_loop = r#"
        pub fn spin() -> i64 { loop {} }
    "#;
    let r2 = audit_pure_rust_helpers(bad_loop);
    assert!(!r2.approved, "unbounded loop must be rejected");
    assert!(r2.violations.iter().any(|v| v.code == "ForbiddenUnboundedLoop"));

    let bad_attr = r#"
        #[no_mangle]
        pub fn exported(x: i64) -> i64 { x }
    "#;
    let r3 = audit_pure_rust_helpers(bad_attr);
    assert!(!r3.approved, "#[no_mangle] must be rejected");
    assert!(r3.violations.iter().any(|v| v.code == "ForbiddenAttribute"));

    let bad_leak = r#"
        pub fn leak_it(v: Vec<i64>) -> &'static [i64] { Box::leak(v.into_boxed_slice()) }
    "#;
    let r4 = audit_pure_rust_helpers(bad_leak);
    assert!(!r4.approved, "Box::leak must be rejected");
    assert!(r4.violations.iter().any(|v| v.code == "ForbiddenMemoryLeak"));
}

#[test]
fn gate20_5_smt_solver_blocks_i128_min_overflow_without_panic() {
    let cs = vec![SmtConstraint {
        id: "c_min".to_owned(),
        label: "min_bound".to_owned(),
        priority: ConstraintPriority::Hard,
        atom: LinearAtom::Bound {
            var: "x".to_owned(),
            op: RelOp::Ge,
            value: i128::MIN,
        },
    }];
    let rep = solve_with_mus(&cs, SmtBudget::default());
    assert!(
        matches!(rep.verdict, SmtVerdict::Unsat { .. }),
        "i128::MIN negation overflow must return safe Unsat/R6, never panic"
    );
}

#[test]
fn gate20_5_workspace_token_aware_replace_protects_prefix_and_comments() {
    let src = "// m.Order in comment\nlet s = \"m.Order in string\";\nlet a: m.Order = x;\nlet b: m.OrderItem = y;\n";
    let out = replace_qualified_ident_token_aware(src, "m.Order", "Order");
    assert!(out.contains("// m.Order in comment"), "comment must be untouched");
    assert!(out.contains("\"m.Order in string\""), "string literal must be untouched");
    assert!(out.contains("let a: Order = x;"), "exact qualified ident must be replaced");
    assert!(out.contains("let b: m.OrderItem = y;"), "prefix-sharing ident must NOT be corrupted");
    assert!(!contains_ident_token_aware("// Order\nlet b: OrderItem = y;", "Order"));
    assert!(contains_ident_token_aware("let a: Order = x;", "Order"));
}

#[test]
fn gate20_5_session_types_detects_depth1_deadlock_and_affine_crash() {
    let mut dead_after_step = BTreeMap::new();
    let mut a_b0 = BTreeMap::new();
    let mut a_wait = BTreeMap::new();
    a_wait.insert("reply".to_owned(), (SessionPayload::Int, LocalType::End));
    a_b0.insert(
        "hello".to_owned(),
        (SessionPayload::Int, LocalType::Branch { from: "B".to_owned(), branches: a_wait }),
    );
    dead_after_step.insert("A".to_owned(), LocalType::Select { to: "B".to_owned(), branches: a_b0 });

    let mut b_b0 = BTreeMap::new();
    let mut b_wait = BTreeMap::new();
    b_wait.insert("ack".to_owned(), (SessionPayload::Int, LocalType::End));
    b_b0.insert(
        "hello".to_owned(),
        (SessionPayload::Int, LocalType::Branch { from: "A".to_owned(), branches: b_wait }),
    );
    dead_after_step.insert("B".to_owned(), LocalType::Branch { from: "A".to_owned(), branches: b_b0 });

    let res = detect_bounded_session_deadlock(&dead_after_step, 3);
    assert!(res.is_err(), "bounded k=3 checker must catch depth-1 deadlock");
    assert_eq!(res.unwrap_err().code, "DeadlockWaitCycle");

    let affine_res = validate_affine_crash_branches(&dead_after_step);
    assert!(affine_res.is_err());
    assert_eq!(affine_res.unwrap_err().code, "MissingAffineCrashBranch");
}
