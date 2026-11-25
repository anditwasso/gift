//! Gate 18: Cross-File `.gift` Type Resolution (`record`/`enum` joint compilation through
//! `rustc --edition 2024` with preserved line numbers) & Honda-Yoshida Multiparty Session
//! Types (Projection, Mergeability, Binary Duality & Static Deadlock Wait-Cycle Interception).

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;

use gift_author_kernel::{
    rust_target::M0BoundaryVerdict,
    session_types::{
        GlobalType, LocalType, SessionPayload, check_binary_duality, detect_session_deadlock,
        project_global_to_local, verify_global_protocol,
    },
    workspace_gift::{WorkspaceGiftInput, compile_workspace},
};

const UPSTREAM_TYPES_GIFT: &str = r#"
enum SettlementStage {
  Queued,
  Settled,
  Reversed
}

record LedgerEntry {
  amount_cents: Int;
  stage: SettlementStage;
}

export design SharedLedgerTypes(entry: LedgerEntry) {
  must NonNegativeAmount: entry.amount_cents >= 0;
}
"#;

const DOWNSTREAM_SERVICE_GIFT: &str = r#"
import "./types.gift" as types;

export design ClearingService(entry: types.LedgerEntry, fee_cents: Int) {
  must PositiveEntry: entry.amount_cents > 0;
  must FeeWithinBounds: fee_cents >= 0 && fee_cents <= entry.amount_cents;

  transition NetAmount(e: types.LedgerEntry, fee: Int) -> Int {
    apply e.amount_cents - fee;
  }
}
"#;

#[test]
fn gate18_cross_file_record_and_enum_joint_compilation_passes_rustc_2024() {
    let mut files = BTreeMap::new();
    files.insert("types.gift".to_owned(), UPSTREAM_TYPES_GIFT.to_owned());
    files.insert("clearing.gift".to_owned(), DOWNSTREAM_SERVICE_GIFT.to_owned());

    let ws = WorkspaceGiftInput::from_memory(files).expect("workspace must load");
    let report = compile_workspace(&ws).expect("workspace must compile");
    assert_eq!(report.verdict, M0BoundaryVerdict::Complete);
    assert_eq!(report.topo_order, vec!["types.gift", "clearing.gift"]);

    // Verify real `rustc --edition 2024` compiles the emitted multi-module Rust crate.
    let tmp = std::env::temp_dir().join("gift_gate18_cross_file_rustc");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    for art in &report.workspace_artifacts {
        fs::write(tmp.join(&art.path), &art.content).unwrap();
    }
    let rlib_out = tmp.join("libgift_ws_gate18.rlib");
    let status = Command::new("rustc")
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--crate-name=gift_ws_gate18",
        ])
        .arg(tmp.join("lib.rs"))
        .arg("-o")
        .arg(&rlib_out)
        .output()
        .expect("rustc must execute");
    assert!(
        status.status.success(),
        "rustc failed on cross-file workspace:\n{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn gate18_cross_file_resolution_preserves_original_line_numbers() {
    // Introduce an unresolved hole on line 5 of downstream file and verify line number stays exact.
    let bad_downstream = r#"import "./types.gift" as types;

export design ClearingWithHole(entry: types.LedgerEntry) {
  must PositiveEntry: entry.amount_cents > 0;
  decide RiskLimit: Int options [1000, 5000] because "风控限额待定";
}
"#;
    let mut files = BTreeMap::new();
    files.insert("types.gift".to_owned(), UPSTREAM_TYPES_GIFT.to_owned());
    files.insert("clearing.gift".to_owned(), bad_downstream.to_owned());

    let ws = WorkspaceGiftInput::from_memory(files).unwrap();
    let report = compile_workspace(&ws).unwrap();
    let clearing_mod = &report.modules["clearing.gift"];
    assert!(!clearing_mod.unresolved_holes.is_empty());
    assert_eq!(clearing_mod.unresolved_holes[0].origin.start_line, 5);
}

#[test]
fn gate18_mpst_projection_mergeability_duality_and_deadlock_interception() {
    // 1. Valid 3-party protocol: Client -> Gateway : { pay(Int) -> Gateway -> Bank : { settle(Int).End }, cancel(Bool) -> Gateway -> Bank : { abort(Bool).End } }
    let mut bank_pay = BTreeMap::new();
    bank_pay.insert("settle".to_owned(), (SessionPayload::Int, GlobalType::End));
    let mut bank_cancel = BTreeMap::new();
    bank_cancel.insert("abort".to_owned(), (SessionPayload::Bool, GlobalType::End));

    let mut top_branches = BTreeMap::new();
    top_branches.insert(
        "pay".to_owned(),
        (
            SessionPayload::Int,
            GlobalType::Send {
                from: "Gateway".to_owned(),
                to: "Bank".to_owned(),
                branches: bank_pay,
            },
        ),
    );
    top_branches.insert(
        "cancel".to_owned(),
        (
            SessionPayload::Bool,
            GlobalType::Send {
                from: "Gateway".to_owned(),
                to: "Bank".to_owned(),
                branches: bank_cancel,
            },
        ),
    );

    let global = GlobalType::Send {
        from: "Client".to_owned(),
        to: "Gateway".to_owned(),
        branches: top_branches,
    };

    let report = verify_global_protocol(&global);
    assert!(report.errors.is_empty(), "unexpected errors: {:?}", report.errors);
    assert!(report.deadlock_free);
    assert_eq!(report.roles, vec!["Bank", "Client", "Gateway"]);

    // Bank's merged local type must accept BOTH `settle` and `abort` from Gateway.
    match &report.local_types["Bank"] {
        LocalType::Branch { from, branches } => {
            assert_eq!(from, "Gateway");
            assert!(branches.contains_key("settle"));
            assert!(branches.contains_key("abort"));
        }
        other => panic!("expected merged Branch for Bank, got {other:?}"),
    }

    // 2. Binary duality check on a 2-party protocol
    let mut bin_branches = BTreeMap::new();
    bin_branches.insert("ping".to_owned(), (SessionPayload::Int, GlobalType::End));
    let bin_global = GlobalType::Send {
        from: "Alice".to_owned(),
        to: "Bob".to_owned(),
        branches: bin_branches,
    };
    let alice = project_global_to_local(&bin_global, "Alice").unwrap();
    let bob = project_global_to_local(&bin_global, "Bob").unwrap();
    assert!(check_binary_duality("Alice", &alice, "Bob", &bob).is_ok());

    // 3. Unmergeable projection rejection (Bank must select differently in two branches without knowing choice)
    let mut bad_b1 = BTreeMap::new();
    bad_b1.insert("ok".to_owned(), (SessionPayload::Int, GlobalType::End));
    let mut bad_b2 = BTreeMap::new();
    bad_b2.insert("fail".to_owned(), (SessionPayload::Bool, GlobalType::End));
    let mut unmergeable_top = BTreeMap::new();
    unmergeable_top.insert(
        "a".to_owned(),
        (
            SessionPayload::Int,
            GlobalType::Send {
                from: "Bank".to_owned(),
                to: "Gateway".to_owned(),
                branches: bad_b1,
            },
        ),
    );
    unmergeable_top.insert(
        "b".to_owned(),
        (
            SessionPayload::Int,
            GlobalType::Send {
                from: "Bank".to_owned(),
                to: "Gateway".to_owned(),
                branches: bad_b2,
            },
        ),
    );
    let bad_global = GlobalType::Send {
        from: "Client".to_owned(),
        to: "Gateway".to_owned(),
        branches: unmergeable_top,
    };
    let bad_report = verify_global_protocol(&bad_global);
    assert!(!bad_report.errors.is_empty());
    assert_eq!(bad_report.errors[0].code, "UnmergeableProjection");

    // 4. Static deadlock wait-cycle interception (A waits on B, B waits on C, C waits on A)
    let mut deadlocked = BTreeMap::new();
    let mut one_branch = BTreeMap::new();
    one_branch.insert("msg".to_owned(), (SessionPayload::Int, LocalType::End));
    deadlocked.insert(
        "A".to_owned(),
        LocalType::Branch { from: "B".to_owned(), branches: one_branch.clone() },
    );
    deadlocked.insert(
        "B".to_owned(),
        LocalType::Branch { from: "C".to_owned(), branches: one_branch.clone() },
    );
    deadlocked.insert(
        "C".to_owned(),
        LocalType::Branch { from: "A".to_owned(), branches: one_branch },
    );
    let dl_err = detect_session_deadlock(&deadlocked).expect_err("must detect 3-party wait cycle");
    assert_eq!(dl_err.code, "DeadlockWaitCycle");
    assert_eq!(dl_err.cycle_roles, vec!["A", "B", "C", "A"]);
}
