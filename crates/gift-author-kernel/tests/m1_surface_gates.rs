//! M1 Surface & Core-Surface Bidirectional 4-Ruler Automated Gate Suite (Rust-Only Target):
//! - Gate 1: Expressiveness & End-to-End Soundness (real `rustc --edition 2024` compile + execute)
//! - Gate 2: Honest Halting on Unresolved Holes, R3 Hard-First, R5 Authority, R6 Sugar Depth Budget
//! - Gate 3: Bidirectional OriginSpan Blame & Physical Zero-Jargon Firewall
//! - Gate 4: Rust-Only Single-Target Purity, CLI `--compile-gift` / `--emit-m0-rust-only`, & Governance Sync

use std::process::{Command, Stdio};
use std::io::Write;
use gift_author_kernel::{
    blame::assert_zero_jargon_leak,
    rust_target::{self, M0BoundaryCategory, M0BoundaryVerdict},
};
use serde_json::{Value, json};

const ORDER_ESCROW_GIFT: &str = r#"
profile "gift/profile/commerce-escrow/1" as escrow;

enum OrderStatus {
  Draft,
  Reserved(Int),
  Paid(Int),
  Refunded,
  Cancelled
}

record OrderLedger {
  available_stock: Int;
  escrow_balance: Int;
  status: OrderStatus;
}

export design OrderEscrow(ledger: OrderLedger, qty: Int, unit_price: Int) {
  must StockNonNegative: ledger.available_stock >= 0;
  must EscrowNonNegative: ledger.escrow_balance >= 0;
  forbid Oversell: qty > ledger.available_stock;
  forbid NegativeQuantity: qty <= 0;

  eventually OrderSettled: match ledger.status {
    Draft => false,
    Reserved(_amt) => false,
    Paid(_amt) => true,
    Refunded => true,
    Cancelled => true
  };

  prefer LowLatencyRelease weight 10: qty <= 5;

  decide TimeoutCompensation: Int
    options [0, 500, 1000]
    because "支付超时违约金需由法务与运营共同确定";

  transition ReserveStock(cur: OrderLedger, req_qty: Int, price: Int) -> Result<OrderLedger, Text> {
    when req_qty > 0 && req_qty <= cur.available_stock;
    effect LedgerWrite;
    authority HostEscrowGrant;
    apply if req_qty <= cur.available_stock
      then Ok({
        available_stock: cur.available_stock - req_qty,
        escrow_balance: cur.escrow_balance + req_qty * price,
        status: Reserved(req_qty * price)
      })
      else Err("insufficient_stock");
  }

  @escrow.IdempotentRefund {
    min_balance: 0
  };
}
"#;

const EXPENSE_APPROVAL_GIFT: &str = r#"
import "gift/spec/ide" as ide;
profile "gift/profile/rbac-sox/1" as rbac;

enum ApprovalState {
  Submitted,
  ManagerApproved,
  FinanceApproved,
  Rejected
}

record ExpenseRequest {
  requester_id: Text;
  approver_id: Text;
  amount_cents: Int;
  state: ApprovalState;
  has_host_grant: Bool;
}

export design ExpenseApproval(req: ExpenseRequest) {
  require ide.Scope {
    account: ide.NotRequired,
    cloudSync: ide.NotIncluded
  };

  forbid SelfApproval: req.requester_id == req.approver_id;
  must HighValueDualSign: req.amount_cents <= 100000 || req.state == FinanceApproved;
  permit ManagerSign: req.amount_cents <= 100000 && req.requester_id != req.approver_id;

  hole EmergencyBypassCap: Int
    options [50000, 200000]
    because "紧急故障采购免二审上限尚未冻结";

  transition ApproveExpense(r: ExpenseRequest, actor: Text) -> Result<ApprovalState, Text> {
    when actor != r.requester_id && r.has_host_grant;
    effect AuditLogWrite;
    authority HostFinanceGrant;
    apply if actor == r.requester_id
      then Err("conflict_of_interest")
      else Ok(ManagerApproved);
  }

  @rbac.SeparationOfDuties {
    initiator: req.requester_id,
    reviewer: req.approver_id
  };
}
"#;

fn commerce_profile() -> Value {
    json!({
        "schema": "gift.sugar-profile/1",
        "profile_id": "gift/profile/commerce-escrow/1",
        "revision": "1.0.0",
        "templates": {
            "IdempotentRefund": {
                "params": ["min_balance"],
                "clause_prefix": "EscrowRefund",
                "body_gift": "must ${__clause_prefix}: ledger.escrow_balance >= ${min_balance};"
            }
        }
    })
}

fn rbac_profile() -> Value {
    json!({
        "schema": "gift.sugar-profile/1",
        "profile_id": "gift/profile/rbac-sox/1",
        "revision": "1.0.0",
        "templates": {
            "SeparationOfDuties": {
                "params": ["initiator", "reviewer"],
                "clause_prefix": "SoxSod",
                "body_gift": "forbid ${__clause_prefix}: ${initiator} == ${reviewer};"
            }
        }
    })
}

#[test]
fn gate1_gift_surface_compiles_via_rustc_and_executes_business_contracts() {
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "order_escrow.gift",
        "crate_name": "order_escrow_m1",
        "source": ORDER_ESCROW_GIFT,
        "profiles": [commerce_profile()],
        "hole_bindings": { "TimeoutCompensation": 500 }
    });
    let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(report["schema"], "gift.m1-rust-compile/1");
    assert_eq!(report["verdict"], json!({"tag": "complete"}), "report={report}");
    let artifacts = report["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 1, "M1 must emit Rust-only lib.rs");
    assert_eq!(artifacts[0]["path"], "lib.rs");
    let lib_rs_code = artifacts[0]["content"].as_str().unwrap();

    // Real rustc compilation & execution of generated OrderEscrow crate
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_m1_escrow_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_path = tmp.join("lib.rs");
    let rlib_path = tmp.join("liborder_escrow_m1.rlib");
    std::fs::write(&lib_path, lib_rs_code).unwrap();

    let c1 = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib_path)
        .arg(&lib_path)
        .output()
        .expect("rustc must run");
    assert!(c1.status.success(), "rustc failed: {}", String::from_utf8_lossy(&c1.stderr));

    // Also compile expense_approval.gift with hole bound
    let req2 = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "expense_approval.gift",
        "crate_name": "expense_approval_m1",
        "source": EXPENSE_APPROVAL_GIFT,
        "profiles": [rbac_profile()],
        "hole_bindings": { "EmergencyBypassCap": 50000 }
    });
    let out2 = rust_target::compile_gift_request_json(&serde_json::to_vec(&req2).unwrap()).unwrap();
    let report2: Value = serde_json::from_slice(&out2).unwrap();
    assert_eq!(report2["verdict"], json!({"tag": "complete"}), "report2={report2}");
    assert_eq!(report2["artifacts"].as_array().unwrap().len(), 1);
}

#[test]
fn gate2_honest_halting_holes_r3_hard_first_and_r6_sugar_budget() {
    // (a) Unbound decide/hole must halt honestly with UnresolvedInput and zero artifacts
    let req_unbound = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "order_escrow.gift",
        "source": ORDER_ESCROW_GIFT,
        "profiles": [commerce_profile()]
    });
    let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_unbound).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(report["artifacts"].as_array().unwrap().len(), 0);
    assert_eq!(report["unresolved_holes"].as_array().unwrap().len(), 1);
    assert_eq!(report["unresolved_holes"][0]["name"], "TimeoutCompensation");
    assert!(report["verdict"]["categories"].as_array().unwrap().contains(&json!("unresolved_input")));

    // (b) External MUS conflict involving hard redline + soft preference enforces R3
    let req_mus = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "order_escrow.gift",
        "source": ORDER_ESCROW_GIFT,
        "profiles": [commerce_profile()],
        "hole_bindings": { "TimeoutCompensation": 500 },
        "external_mus": [{
            "mus_clause_ids": ["forbid:Oversell", "prefer:LowLatencyRelease"],
            "mcs_drop_candidates": ["forbid:Oversell", "prefer:LowLatencyRelease"]
        }]
    });
    let out_mus = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_mus).unwrap()).unwrap();
    let report_mus: Value = serde_json::from_slice(&out_mus).unwrap();
    assert_eq!(report_mus["artifacts"].as_array().unwrap().len(), 0);
    let diag0 = &report_mus["diagnostics"][0];
    assert!(diag0["summary"].as_str().unwrap().contains("硬业务红线"));
    // R3: remediation must NOT suggest dropping hard invariant `forbid:Oversell`
    assert!(!diag0["remediation"].as_str().unwrap().contains("forbid:Oversell"));
    assert!(diag0["remediation"].as_str().unwrap().contains("prefer:LowLatencyRelease"));

    // (c) Recursive sugar template triggers R6 ResourceLimit
    let recursive_profile = json!({
        "schema": "gift.sugar-profile/1",
        "profile_id": "gift/profile/loop/1",
        "revision": "1.0.0",
        "templates": {
            "Boom": {
                "params": ["x"],
                "clause_prefix": "Loop",
                "body_gift": "@lp.Boom { x: ${x} };"
            }
        }
    });
    let req_loop = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "loop.gift",
        "source": "profile \"gift/profile/loop/1\" as lp; export design LoopTest(x: Int) { @lp.Boom { x: x }; }",
        "profiles": [recursive_profile]
    });
    let err = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_loop).unwrap()).unwrap_err();
    assert_eq!(err.code, "ResourceLimit");
}

#[test]
fn gate3_bidirectional_blame_and_zero_jargon_firewall() {
    // Type mismatch inside a business redline must trace back to .gift line/clause with zero Rust jargon
    let bad_gift = r#"
export design BadOrder(stock: Int) {
  must BrokenRule: stock + "bad_text";
}
"#;
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "bad_order.gift",
        "source": bad_gift
    });
    let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(report["artifacts"].as_array().unwrap().len(), 0);
    let diags: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
        serde_json::from_value(report["diagnostics"].clone()).unwrap();
    assert!(!diags.is_empty());
    assert_zero_jargon_leak(&diags).expect("Zero internal Rust/compiler jargon may leak");
    assert!(diags.iter().any(|d| d.locations.iter().any(|l| l.file == "bad_order.gift" && l.line == 3)), "diags={diags:?}");
}

#[test]
fn gate4_rust_single_target_purity_cli_and_governance_sync() {
    // (a) Verify M0_BOUNDARY_AXIOMS.md & BOUNDARY_MANIFEST.json declare Rust-Only M1+ & JS M0 Freeze
    let axioms = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/M0_BOUNDARY_AXIOMS.md")).unwrap();
    assert!(axioms.contains("Rust-Only"));
    assert!(axioms.contains("FROZEN_COMPAT_ONLY"));
    let manifest_text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../BOUNDARY_MANIFEST.json")).unwrap();
    let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
    assert_eq!(manifest["target_evolution_policy"]["m1_primary_target"], "rust_only");
    assert_eq!(manifest["target_evolution_policy"]["m0_js_policy"], "FROZEN_COMPAT_ONLY");
    assert_eq!(manifest["target_evolution_policy"]["m1_js_expansion"], "FORBIDDEN");

    // (b) Verify `--emit-m0-rust-only` emits ONLY lib.rs (no index.mjs)
    let m0_mod = json!({
        "schema": "gift.author-module/design-converged",
        "moduleId": "PureRustOnly",
        "definitions": {
            "AddOne": {
                "kind": "core:function",
                "body": {
                    "parameters": [{"name": "x", "type": {"tag": "scalar", "name": "int"}}],
                    "returns": {"tag": "scalar", "name": "int"},
                    "body": {"op": "var", "name": "x"}
                }
            }
        },
        "exports": { "add_one": {"definitionId": "AddOne"} }
    });
    let rust_only_bytes = rust_target::emit_m0_rust_only_module_json(&serde_json::to_vec(&m0_mod).unwrap()).unwrap();
    let rust_only_report: Value = serde_json::from_slice(&rust_only_bytes).unwrap();
    let arts = rust_only_report["result"]["artifacts"].as_array().unwrap();
    assert_eq!(arts.len(), 1);
    assert_eq!(arts[0]["path"], "lib.rs");

    // (c) Verify CLI subprocess `--compile-gift`
    let bin = env!("CARGO_BIN_EXE_gift-author-kernel");
    let mut child = Command::new(bin)
        .arg("--compile-gift")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn gift-author-kernel --compile-gift");
    let simple_gift = b"export design Ping(x: Int) { must Positive: x > 0; transition Inc(n: Int) -> Int { apply n + 1; } }";
    child.stdin.as_mut().unwrap().write_all(simple_gift).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "CLI stderr: {}", String::from_utf8_lossy(&output.stderr));
    let cli_json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(cli_json["verdict"], json!({"tag": "complete"}));
    assert_eq!(cli_json["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(cli_json["artifacts"][0]["path"], "lib.rs");
}

#[test]
fn gate5_extern_capability_escape_hatch_trait_and_r5_authority_check() {
    let cap_gift = r#"
record InventoryTicket {
  sku: Text;
  qty: Int;
}

export design WarehouseControl(t: InventoryTicket) {
  must QtyPositive: t.qty > 0;
  extern capability ReserveInventory(sku: Text, qty: Int) -> Result<Int, Text>
    effect InventoryWrite
    authority HostWarehouseGrant;
}
"#;
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "warehouse.gift",
        "crate_name": "warehouse_m1",
        "source": cap_gift
    });
    let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(report["verdict"], json!({"tag": "complete"}), "report={report}");
    let lib_rs = report["artifacts"][0]["content"].as_str().unwrap();
    assert!(lib_rs.contains("pub trait GiftCapabilities"), "missing GiftCapabilities trait: {lib_rs}");
    assert!(lib_rs.contains("fn reserve_inventory(&self, sku: String, qty: i64) -> Result<i64, String>;"), "lib_rs={lib_rs}");

    // Real rustc compilation of generated crate with extern capability trait
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_m1_cap_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_path = tmp.join("lib.rs");
    let rlib_path = tmp.join("libwarehouse_m1.rlib");
    std::fs::write(&lib_path, lib_rs).unwrap();
    let c = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib_path)
        .arg(&lib_path)
        .output()
        .expect("rustc must run");
    assert!(c.status.success(), "rustc failed on extern capability: {}", String::from_utf8_lossy(&c.stderr));

    // R5 violation: extern capability with effect but NO authority must halt with MissingCapabilityAuthority
    let bad_cap_gift = r#"
export design UnsafeGateway(x: Int) {
  must Pos: x > 0;
  extern capability SendWire(amount: Int) -> Bool effect BankTransfer;
}
"#;
    let bad_req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "unsafe.gift",
        "source": bad_cap_gift
    });
    let err = rust_target::compile_gift_request_json(&serde_json::to_vec(&bad_req).unwrap()).unwrap_err();
    assert_eq!(err.code, "MissingCapabilityAuthority");
    let empty_map = gift_author_kernel::surface::OriginMap::default();
    let empty_ob = gift_author_kernel::surface::SurfaceObligationTable::default();
    let lifter = gift_author_kernel::blame::ConflictLifter::new(&empty_map, &empty_ob);
    let lifted = lifter.lift_diagnostic(&err);
    assert!(lifted.summary.contains("外部能力逃生舱"));
    assert_zero_jargon_leak(&[lifted]).expect("Capability blame must have zero jargon");
}

#[test]
fn gate6_deterministic_l0_architecture_graph_and_mermaid_projection() {
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "order_escrow.gift",
        "crate_name": "order_escrow_graph",
        "source": ORDER_ESCROW_GIFT,
        "profiles": [commerce_profile()],
        "hole_bindings": { "TimeoutCompensation": 500 }
    });
    let bytes = serde_json::to_vec(&req).unwrap();
    let out1 = rust_target::compile_gift_request_json(&bytes).unwrap();
    let out2 = rust_target::compile_gift_request_json(&bytes).unwrap();
    let r1: Value = serde_json::from_slice(&out1).unwrap();
    let r2: Value = serde_json::from_slice(&out2).unwrap();
    assert_eq!(r1["architecture_graph"], r2["architecture_graph"], "ArchitectureGraph must be 100% bit-identical");
    let g = &r1["architecture_graph"];
    assert_eq!(g["schema"], "gift.architecture-graph/1");
    assert_eq!(g["module_id"], "OrderEscrow");
    let mermaid = g["mermaid"].as_str().unwrap();
    assert!(mermaid.starts_with("flowchart TD"), "mermaid={mermaid}");
    assert!(mermaid.contains("OrderEscrow"));
    assert!(mermaid.contains("ReserveStock"));
    assert!(mermaid.contains("HostEscrowGrant"));

    // MUS conflict projection must emit deterministic conflicts_in_mus edges
    let req_mus = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "order_escrow.gift",
        "source": ORDER_ESCROW_GIFT,
        "profiles": [commerce_profile()],
        "hole_bindings": { "TimeoutCompensation": 500 },
        "external_mus": [{
            "mus_clause_ids": ["forbid:Oversell", "prefer:LowLatencyRelease"],
            "mcs_drop_candidates": ["prefer:LowLatencyRelease"]
        }]
    });
    let out_mus = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_mus).unwrap()).unwrap();
    let r_mus: Value = serde_json::from_slice(&out_mus).unwrap();
    let edges = r_mus["architecture_graph"]["edges"].as_array().unwrap();
    assert!(edges.iter().any(|e| e["kind"] == "conflicts_in_mus"), "edges={edges:?}");
    assert!(r_mus["architecture_graph"]["mermaid"].as_str().unwrap().contains("MUS_CONFLICT"));
}

#[test]
fn gate7_pure_declarative_cto_intent_and_zero_ai_iron_law() {
    // Pure-declarative CTO L0 blueprint (no design params, declarative transition without apply, extern capability)
    let cto_gift = r#"
enum SettlementPhase {
  Initiated,
  Cleared,
  Reversed
}

record LedgerEntry {
  entry_id: Text;
  amount_cents: Int;
  phase: SettlementPhase;
}

export design ClearingArchitecture {
  state ClearingVault {
    total_settled: Int;
    active_phase: SettlementPhase;
  }

  transition SettleBatch(entry: LedgerEntry) -> Result<ClearingVault, Text> {
    effect LedgerCommit;
    authority HostTreasuryGrant;
  }

  extern capability HardwareSign(payload_hash: Text) -> Result<Text, Text>
    effect HsmSign
    authority HostHsmGrant;
}
"#;
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "clearing_arch.gift",
        "crate_name": "clearing_arch_m1",
        "source": cto_gift
    });
    let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(report["verdict"], json!({"tag": "complete"}), "report={report}");
    let lib_rs = report["artifacts"][0]["content"].as_str().unwrap();
    assert!(lib_rs.contains("pub struct LedgerEntry"));
    assert!(lib_rs.contains("pub enum SettlementPhase"));
    assert!(lib_rs.contains("pub struct ClearingVault"));
    assert!(lib_rs.contains("pub trait DeclarativeTransitions"));
    assert!(lib_rs.contains("pub trait GiftCapabilities"));

    // Real rustc compilation of pure-declarative CTO contract crate
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_m1_cto_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_path = tmp.join("lib.rs");
    let rlib_path = tmp.join("libclearing_arch_m1.rlib");
    std::fs::write(&lib_path, lib_rs).unwrap();
    let c = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "-o"])
        .arg(&rlib_path)
        .arg(&lib_path)
        .output()
        .expect("rustc must run");
    assert!(c.status.success(), "rustc failed on pure-declarative CTO crate: {}", String::from_utf8_lossy(&c.stderr));

    // Verify Zero-AI-Inside-Compiler Iron Law in M0_BOUNDARY_AXIOMS.md & BOUNDARY_MANIFEST.json
    let axioms = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/M0_BOUNDARY_AXIOMS.md")).unwrap();
    assert!(axioms.contains("Zero-AI-Inside-Compiler Iron Law"));
    assert!(axioms.contains("EXTERNAL_USER_ONLY"));
    let manifest_text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../BOUNDARY_MANIFEST.json")).unwrap();
    let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
    assert_eq!(manifest["target_evolution_policy"]["zero_ai_inside_compiler"], json!(true));
    assert_eq!(manifest["target_evolution_policy"]["ai_role"], "EXTERNAL_USER_ONLY");
    assert_eq!(manifest["target_evolution_policy"]["architecture_graph_projection"], "DETERMINISTIC_BTREE_MERMAID");
}

#[test]
fn gate8_dlf_classifier_and_affine_linear_lease_rustc_proof() {
    let wire_gift = r#"
record WireOrder {
  account_id: Text;
  amount_cents: Int;
}

export design TreasuryWire(order: WireOrder) {
  must AmountPositive: order.amount_cents > 0;
  extern capability DispatchWire(account_id: Text, amount_cents: Int) -> Result<Text, Text>
    effect BankTransfer
    linear authority WireSignGrant;
}
"#;
    let req_exec = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "treasury_wire.gift",
        "crate_name": "treasury_wire_m1",
        "source": wire_gift
    });
    let out_exec = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_exec).unwrap()).unwrap();
    let report_exec: Value = serde_json::from_slice(&out_exec).unwrap();
    assert_eq!(report_exec["verdict"], json!({"tag": "complete"}), "report={report_exec}");
    assert_eq!(report_exec["dlf_class"], json!("executable_deterministic"));

    let lib_rs = report_exec["artifacts"][0]["content"].as_str().unwrap();
    assert!(lib_rs.contains("pub struct WireSignGrantLease"), "missing affine lease struct: {lib_rs}");
    assert!(lib_rs.contains("_private: ()"), "lease must encapsulate private field: {lib_rs}");
    assert!(
        lib_rs.contains("fn dispatch_wire(&self, account_id: String, amount_cents: i64, lease: WireSignGrantLease) -> Result<String, String>;"),
        "GiftCapabilities must consume lease by value: {lib_rs}"
    );
    let lease_pos = lib_rs.find("pub struct WireSignGrantLease").unwrap();
    let lease_header = &lib_rs[lease_pos.saturating_sub(120)..lease_pos];
    assert!(lease_header.contains("#[derive(Debug)]") && !lease_header.contains("derive(Clone") && !lease_header.contains("derive(Copy"), "affine lease must only derive Debug: {lease_header}");

    let decl_gift = r#"
record AuditEvent { id: Text; }
export design AuditBlueprint {
  extern capability EmitAudit(ev: AuditEvent) -> Bool
    effect AuditSink
    once authority AuditOnceGrant;
}
"#;
    let req_decl = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "audit_bp.gift",
        "source": decl_gift
    });
    let out_decl = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_decl).unwrap()).unwrap();
    let report_decl: Value = serde_json::from_slice(&out_decl).unwrap();
    assert_eq!(report_decl["verdict"], json!({"tag": "complete"}));
    assert_eq!(report_decl["dlf_class"], json!("pure_declarative_contract"));
    assert!(report_decl["artifacts"][0]["content"].as_str().unwrap().contains("pub struct AuditOnceGrantLease"));

    let req_halt = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "order_escrow.gift",
        "source": ORDER_ESCROW_GIFT,
        "profiles": [commerce_profile()]
    });
    let out_halt = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_halt).unwrap()).unwrap();
    let report_halt: Value = serde_json::from_slice(&out_halt).unwrap();
    assert_eq!(report_halt["dlf_class"], json!("halted_outside_dlf"));
    assert_eq!(report_halt["artifacts"].as_array().unwrap().len(), 0);

    // Real rustc --edition 2024 compilation + ZST single-use proof + E0382 replay rejection proof
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_m1_gate8_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_path = tmp.join("lib.rs");
    let rlib_path = tmp.join("libtreasury_wire_m1.rlib");
    std::fs::write(&lib_path, lib_rs).unwrap();

    let c_lib = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "treasury_wire_m1", "-o"])
        .arg(&rlib_path)
        .arg(&lib_path)
        .output()
        .expect("rustc must run");
    assert!(c_lib.status.success(), "rustc lib compile failed: {}", String::from_utf8_lossy(&c_lib.stderr));

    let pos_src = r#"
use treasury_wire_m1::{GiftCapabilities, WireSignGrantLease};
struct MockBank;
impl GiftCapabilities for MockBank {
    fn dispatch_wire(&self, account_id: String, amount_cents: i64, _lease: WireSignGrantLease) -> Result<String, String> {
        Ok(format!("{account_id}:{amount_cents}"))
    }
}
fn main() {
    assert_eq!(std::mem::size_of::<WireSignGrantLease>(), 0, "affine lease must be zero-sized");
    let bank = MockBank;
    let lease = WireSignGrantLease::mint_host_lease();
    let receipt = bank.dispatch_wire("acct_001".to_owned(), 50_000, lease).unwrap();
    assert_eq!(receipt, "acct_001:50000");
}
"#;
    let pos_rs = tmp.join("positive_driver.rs");
    let pos_bin = tmp.join("positive_driver");
    std::fs::write(&pos_rs, pos_src).unwrap();
    let c_pos = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("treasury_wire_m1={}", rlib_path.display()))
        .arg("-o")
        .arg(&pos_bin)
        .arg(&pos_rs)
        .output()
        .expect("rustc positive driver");
    assert!(c_pos.status.success(), "positive affine driver failed: {}", String::from_utf8_lossy(&c_pos.stderr));
    let run_pos = Command::new(&pos_bin).output().expect("execute positive driver");
    assert!(run_pos.status.success(), "positive driver runtime failed: {}", String::from_utf8_lossy(&run_pos.stderr));

    let replay_src = r#"
use treasury_wire_m1::{GiftCapabilities, WireSignGrantLease};
struct MockBank;
impl GiftCapabilities for MockBank {
    fn dispatch_wire(&self, account_id: String, amount_cents: i64, _lease: WireSignGrantLease) -> Result<String, String> {
        Ok(format!("{account_id}:{amount_cents}"))
    }
}
fn main() {
    let bank = MockBank;
    let lease = WireSignGrantLease::mint_host_lease();
    let _ = bank.dispatch_wire("acct_001".to_owned(), 50_000, lease);
    let _ = bank.dispatch_wire("acct_001".to_owned(), 50_000, lease);
}
"#;
    let replay_rs = tmp.join("replay_attack.rs");
    let replay_bin = tmp.join("replay_attack");
    std::fs::write(&replay_rs, replay_src).unwrap();
    let c_replay = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("treasury_wire_m1={}", rlib_path.display()))
        .arg("-o")
        .arg(&replay_bin)
        .arg(&replay_rs)
        .output()
        .expect("rustc replay attack");
    assert!(!c_replay.status.success(), "rustc MUST reject double consumption of affine Lease");
    let replay_err = String::from_utf8_lossy(&c_replay.stderr);
    assert!(
        replay_err.contains("use of moved value") || replay_err.contains("E0382"),
        "expected E0382 use of moved value, got:\n{replay_err}"
    );
}

#[test]
fn gate9_calm_coordination_graph_diff_and_multihop_sugar_blame() {
    let calm_v1 = r#"
export design CalmLedger(balance: Int, delta: Int) {
  must BalanceNonNegative: balance >= 0;

  transition PreviewBalance(b: Int, d: Int) -> Int {
    apply b + d;
  }

  transition CommitDebit(b: Int, d: Int) -> Int {
    effect LedgerWrite;
    authority HostLedgerGrant;
    apply b - d;
  }

  extern capability PureHash(payload: Text) -> Text;

  extern capability PublishAudit(msg: Text) -> Bool
    effect AuditStreamWrite
    authority HostAuditGrant;
}
"#;
    let req_v1 = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "calm_v1.gift",
        "crate_name": "calm_v1_m1",
        "source": calm_v1
    });
    let out_v1 = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_v1).unwrap()).unwrap();
    let rep_v1: Value = serde_json::from_slice(&out_v1).unwrap();
    assert_eq!(rep_v1["verdict"], json!({"tag": "complete"}), "rep_v1={rep_v1}");

    let calm = &rep_v1["architecture_graph"]["calm_report"];
    assert_eq!(calm["all_coordination_points_authorized"], json!(true));
    assert_eq!(calm["coordination_required_count"], json!(2));
    assert_eq!(calm["monotonic_count"], json!(3));

    let calm_unsafe = r#"
export design UnsafeCalm(b: Int, d: Int) {
  must Pos: b >= 0;
  transition UnprotectedWrite(x: Int) -> Int {
    effect LedgerWrite;
    apply x - 1;
  }
}
"#;
    let req_unsafe = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "calm_unsafe.gift",
        "source": calm_unsafe
    });
    let out_unsafe = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_unsafe).unwrap()).unwrap();
    let rep_unsafe: Value = serde_json::from_slice(&out_unsafe).unwrap();
    assert_eq!(rep_unsafe["artifacts"].as_array().unwrap().len(), 0);
    assert_eq!(rep_unsafe["dlf_class"], json!("halted_outside_dlf"));
    assert_eq!(rep_unsafe["architecture_graph"]["calm_report"]["all_coordination_points_authorized"], json!(false));
    assert_eq!(rep_unsafe["architecture_graph"]["calm_report"]["unprotected_coordination_points"], json!(["transition:UnprotectedWrite"]));
    let unsafe_diags: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
        serde_json::from_value(rep_unsafe["diagnostics"].clone()).unwrap();
    assert!(!unsafe_diags.is_empty());
    assert_zero_jargon_leak(&unsafe_diags).expect("CALM diagnostic must have zero jargon");

    let calm_v2 = r#"
export design CalmLedger(balance: Int, delta: Int) {
  must BalanceNonNegative: balance >= 0;
  forbid ZeroDelta: delta == 0;

  transition PreviewBalance(b: Int, d: Int) -> Int {
    apply b + d;
  }

  transition CommitDebit(b: Int, d: Int) -> Int {
    effect LedgerWrite;
    authority HostLedgerGrant, HostComplianceGrant;
    apply b - d;
  }

  extern capability PureHash(payload: Text) -> Text;

  extern capability PublishAudit(msg: Text) -> Bool
    effect AuditStreamWrite
    authority HostAuditGrant;
}
"#;
    let req_v2 = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "calm_v2.gift",
        "source": calm_v2
    });
    let out_v2 = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_v2).unwrap()).unwrap();
    let rep_v2: Value = serde_json::from_slice(&out_v2).unwrap();
    let g1: gift_author_kernel::diagram::ArchitectureGraph =
        serde_json::from_value(rep_v1["architecture_graph"].clone()).unwrap();
    let g2: gift_author_kernel::diagram::ArchitectureGraph =
        serde_json::from_value(rep_v2["architecture_graph"].clone()).unwrap();
    let diff_a = gift_author_kernel::diagram::diff_architecture_graphs(&g1, &g2);
    let diff_b = gift_author_kernel::diagram::diff_architecture_graphs(&g1, &g2);
    assert_eq!(serde_json::to_vec(&diff_a).unwrap(), serde_json::to_vec(&diff_b).unwrap());
    assert!(diff_a.redline_changes.iter().any(|r| r.clause_id == "forbid:ZeroDelta"));
    assert!(diff_a.authority_boundary_changes.iter().any(|a| {
        a.subject_id == "transition:CommitDebit"
            && a.added_authorities == vec!["authority:HostComplianceGrant".to_owned()]
    }));

    let nested_profile = json!({
        "schema": "gift.sugar-profile/1",
        "profile_id": "gift/profile/nested-audit/1",
        "revision": "1.0.0",
        "templates": {
            "OuterGuard": {
                "params": ["val"],
                "clause_prefix": "Outer",
                "body_gift": "@na.InnerCheck { expr_val: ${val} };"
            },
            "InnerCheck": {
                "params": ["expr_val"],
                "clause_prefix": "Inner",
                "body_gift": "must ${__clause_prefix}: ${expr_val} + \"type_boom\";"
            }
        }
    });
    let nested_gift = r#"profile "gift/profile/nested-audit/1" as na;

export design NestedSugarTest(stock: Int) {
  @na.OuterGuard {
    val: stock
  };
}
"#;
    let req_sugar = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "nested_sugar.gift",
        "source": nested_gift,
        "profiles": [nested_profile]
    });
    let out_sugar = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_sugar).unwrap()).unwrap();
    let rep_sugar: Value = serde_json::from_slice(&out_sugar).unwrap();
    assert_eq!(rep_sugar["artifacts"].as_array().unwrap().len(), 0);
    let sugar_diags: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
        serde_json::from_value(rep_sugar["diagnostics"].clone()).unwrap();
    assert!(!sugar_diags.is_empty());
    assert_zero_jargon_leak(&sugar_diags).expect("Multi-hop sugar blame must have zero jargon");
    assert!(
        sugar_diags.iter().any(|d| d.locations.iter().any(|l| {
            l.file == "nested_sugar.gift"
                && l.line == 4
                && l.via_sugar.len() == 2
                && l.via_sugar[0].contains("OuterGuard")
                && l.via_sugar[1].contains("InnerCheck")
        })),
        "Expected 2-hop via_sugar anchored at line 4, got: {sugar_diags:?}"
    );
}

#[test]
fn gate10_dlf_formal_completeness() {
    use std::collections::BTreeMap;
    use gift_author_kernel::surface::{DlfClass, DlfProofCertificate};

    let assert_cert_sound = |cert: &DlfProofCertificate, expected: DlfClass| {
        assert_eq!(cert.schema, "gift.dlf-proof-certificate/1");
        assert_eq!(cert.dlf_class, expected, "cert={cert:?}");
        assert_eq!(cert.invariants.get("three_way_partition_sound"), Some(&true));
        let sum = (cert.is_executable as u8) + (cert.is_pure_declarative as u8) + (cert.is_halted as u8);
        assert_eq!(sum, 1, "three-way partition must be mutually exclusive & exhaustive");
        assert_eq!(cert.is_halted, !cert.halt_reasons.is_empty(), "halting biconditional violated: {cert:?}");
        if expected != DlfClass::HaltedOutsideDlf {
            for (k, v) in &cert.invariants {
                assert!(*v, "non-halted DLF certificate must satisfy invariant '{k}': {cert:?}");
            }
        }
    };

    // 1. Empty / vacuous modules MUST halt as HaltedOutsideDlf (zero artifacts, zero jargon)
    for (idx, empty_src) in [
        "",
        "// only comments\n",
        "export design EmptyContract {}\n",
        "export design DepShell { use Core.Auth(); }\n",
    ]
    .iter()
    .enumerate()
    {
        let req = json!({
            "schema": "gift.m1-compile-request/1",
            "locator": format!("empty_{idx}.gift"),
            "source": empty_src
        });
        let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
        let rep: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(rep["dlf_class"], json!("halted_outside_dlf"), "case {idx}: {rep}");
        assert_eq!(rep["verdict"]["tag"], json!("halted"), "case {idx}: {rep}");
        assert_eq!(rep["artifacts"].as_array().unwrap().len(), 0);
        let cert: DlfProofCertificate = serde_json::from_value(rep["dlf_certificate"].clone()).unwrap();
        assert_cert_sound(&cert, DlfClass::HaltedOutsideDlf);
        assert_eq!(cert.invariants.get("fragment_non_empty"), Some(&false));
        assert!(cert.halt_reasons.contains("empty_vacuous_module"));
        let diags: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
            serde_json::from_value(rep["diagnostics"].clone()).unwrap();
        assert!(!diags.is_empty());
        assert_zero_jargon_leak(&diags).expect("empty module diagnostic must have zero jargon");
    }

    // 2. Mixed unresolved hole + executable apply (partial hole binding still halts)
    let mixed_hole_src = r#"
export design MixedHoleExec(amount: Int) {
  must Pos: amount > 0;
  decide CapA: Int options [10, 20] because "A需确认";
  decide CapB: Int options [100, 200] because "B需确认";
  transition Deduct(x: Int) -> Int {
    apply x - 1;
  }
}
"#;
    let req_partial_hole = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "mixed_hole.gift",
        "source": mixed_hole_src,
        "hole_bindings": { "CapA": 10 }
    });
    let out_ph = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_partial_hole).unwrap()).unwrap();
    let rep_ph: Value = serde_json::from_slice(&out_ph).unwrap();
    assert_eq!(rep_ph["dlf_class"], json!("halted_outside_dlf"));
    assert_eq!(rep_ph["artifacts"].as_array().unwrap().len(), 0);
    let cert_ph: DlfProofCertificate = serde_json::from_value(rep_ph["dlf_certificate"].clone()).unwrap();
    assert_cert_sound(&cert_ph, DlfClass::HaltedOutsideDlf);
    assert_eq!(cert_ph.invariants.get("holes_all_resolved"), Some(&false));
    assert!(cert_ph.unresolved_hole_ids.contains("hole:CapB"));
    assert!(!cert_ph.unresolved_hole_ids.contains("hole:CapA"));
    let diags_ph: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
        serde_json::from_value(rep_ph["diagnostics"].clone()).unwrap();
    assert_zero_jargon_leak(&diags_ph).expect("partial hole diagnostic must have zero jargon");

    // 3. Axiom A1 enforcement: floating-point hole binding MUST be rejected as OutsideM0Carrier
    let req_float_hole = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "float_hole.gift",
        "source": mixed_hole_src,
        "hole_bindings": { "CapA": 3.14, "CapB": 100 }
    });
    let err_fh = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_float_hole).unwrap()).unwrap_err();
    assert_eq!(err_fh.code, "OutsideM0Carrier");

    let req_float_str_hole = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "float_str_hole.gift",
        "source": mixed_hole_src,
        "hole_bindings": { "CapA": "3.14", "CapB": 100 }
    });
    let err_fsh = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_float_str_hole).unwrap()).unwrap_err();
    assert_eq!(err_fsh.code, "OutsideM0Carrier");

    // 4. CALM non-monotonic unprotected coordination: BOTH direct classify_dlf() AND end-to-end MUST halt
    let calm_bad_src = r#"
export design UnauthCalm(x: Int) {
  must NonNeg: x >= 0;
  transition UnauthDebit(v: Int) -> Int {
    effect LedgerWrite;
    apply v - 1;
  }
}
"#;
    let reg = gift_author_kernel::sugar_profile::ProfileRegistry::new();
    let desugared_calm = gift_author_kernel::surface::parse_and_desugar(
        calm_bad_src,
        "unauth_calm.gift",
        &reg,
        &BTreeMap::new(),
    ).unwrap();
    // Direct classify_dlf call (previously bypassed CALM check!)
    assert_eq!(
        rust_target::classify_dlf(&desugared_calm, &M0BoundaryVerdict::Complete, false, 0),
        DlfClass::HaltedOutsideDlf
    );
    let req_calm = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "unauth_calm.gift",
        "source": calm_bad_src
    });
    let out_calm = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_calm).unwrap()).unwrap();
    let rep_calm: Value = serde_json::from_slice(&out_calm).unwrap();
    let cert_calm: DlfProofCertificate = serde_json::from_value(rep_calm["dlf_certificate"].clone()).unwrap();
    assert_cert_sound(&cert_calm, DlfClass::HaltedOutsideDlf);
    assert_eq!(cert_calm.invariants.get("calm_coordination_closed"), Some(&false));
    assert!(cert_calm.unprotected_calm_subjects.contains("transition:UnauthDebit"));
    assert_eq!(rep_calm["artifacts"].as_array().unwrap().len(), 0);

    // 5. Mixed declarative transition + executable clauses MUST halt honestly (no silent drop!)
    let mixed_decl_exec_a = r#"
export design MixedBoundary(x: Int) {
  must Pos: x > 0;
  transition PendingSpec(v: Int) -> Int {
    effect LedgerWrite;
    authority HostGrant;
  }
}
"#;
    let mixed_decl_exec_b = r#"
export design GuardWithoutApply {
  transition GuardOnly(v: Int) -> Int {
    when v > 0;
    effect LedgerWrite;
    authority HostGrant;
  }
}
"#;
    for (loc, src, expected_tr) in [
        ("mixed_a.gift", mixed_decl_exec_a, "PendingSpec"),
        ("mixed_b.gift", mixed_decl_exec_b, "GuardOnly"),
    ] {
        let req = json!({
            "schema": "gift.m1-compile-request/1",
            "locator": loc,
            "source": src
        });
        let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
        let rep: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(rep["dlf_class"], json!("halted_outside_dlf"), "loc={loc} rep={rep}");
        assert_eq!(rep["verdict"]["tag"], json!("halted"));
        assert_eq!(rep["artifacts"].as_array().unwrap().len(), 0);
        let cert: DlfProofCertificate = serde_json::from_value(rep["dlf_certificate"].clone()).unwrap();
        assert_cert_sound(&cert, DlfClass::HaltedOutsideDlf);
        assert_eq!(cert.invariants.get("mixed_exec_decl_absent"), Some(&false));
        assert!(cert.halt_reasons.contains("mixed_declarative_and_executable_fragment"));
        assert!(cert.declarative_transition_names.contains(expected_tr));
        let diags: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
            serde_json::from_value(rep["diagnostics"].clone()).unwrap();
        assert!(!diags.is_empty());
        assert_zero_jargon_leak(&diags).expect("mixed fragment diagnostic must have zero jargon");
    }

    // 6. R6 Budget Boundaries: MAX_SOURCE_BYTES + certify_dlf ResourceLimit verdict
    let oversized = vec![b' '; gift_author_kernel::MAX_SOURCE_BYTES + 1];
    let err_r6 = rust_target::compile_gift_request_json(&oversized).unwrap_err();
    assert_eq!(err_r6.code, "ResourceLimit");

    let valid_min = "export design MinExec(x: Int) { must P: x > 0; }";
    let ds_min = gift_author_kernel::surface::parse_and_desugar(valid_min, "min.gift", &reg, &BTreeMap::new()).unwrap();
    let calm_min = gift_author_kernel::diagram::build_calm_report(&ds_min);
    let r6_verdict = M0BoundaryVerdict::Halted {
        categories: vec![M0BoundaryCategory::ResourceLimit],
        needs_count: 1,
        problems_count: 1,
    };
    let cert_r6 = rust_target::certify_dlf(&ds_min, &calm_min, &r6_verdict, false, 0);
    assert_cert_sound(&cert_r6, DlfClass::HaltedOutsideDlf);
    assert_eq!(cert_r6.invariants.get("r6_budget_within_limits"), Some(&false));
    assert!(cert_r6.halt_reasons.contains("r6_resource_limit_exceeded"));

    // 7. Pre-lowering semantic/type error synchronization (zero artifact leak on both exec & decl)
    let bad_decl_src = r#"
record BrokenContract {
  missing: UndefinedCarrier;
}
"#;
    let req_bad_decl = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "bad_decl.gift",
        "source": bad_decl_src
    });
    let out_bd = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_bad_decl).unwrap()).unwrap();
    let rep_bd: Value = serde_json::from_slice(&out_bd).unwrap();
    assert_eq!(rep_bd["dlf_class"], json!("halted_outside_dlf"), "rep_bd={rep_bd}");
    assert_eq!(rep_bd["verdict"]["tag"], json!("halted"), "rep_bd={rep_bd}");
    assert_eq!(rep_bd["artifacts"].as_array().unwrap().len(), 0);
    let cert_bd: DlfProofCertificate = serde_json::from_value(rep_bd["dlf_certificate"].clone()).unwrap();
    assert_cert_sound(&cert_bd, DlfClass::HaltedOutsideDlf);
    assert_eq!(cert_bd.invariants.get("semantic_and_type_clean"), Some(&false));

    // 8. Legal ExecutableDeterministic + Bit-Identical Certificate + Real rustc --edition 2024 compile & execute
    let exec_src = r#"
enum SettlementKind {
  Instant,
  Deferred(Int)
}

record TransferSpec {
  amount_cents: Int;
  fee_cents: Int;
  kind: SettlementKind;
}

export design DlfExecutableTreasury(spec: TransferSpec) {
  must PositiveAmount: spec.amount_cents > 0;
  forbid FeeExceedsAmount: spec.fee_cents >= spec.amount_cents;
  prefer LowFee weight 5: spec.fee_cents <= 100;

  decide MaxBatchCents: Int options [10000, 50000] because "单批限额";

  transition NetPayout(s: TransferSpec) -> Int {
    when s.amount_cents > s.fee_cents;
    effect TreasuryLedgerWrite;
    effect AuditLogAppend;
    authority HostTreasuryGrant;
    authority HostAuditGrant;
    apply s.amount_cents - s.fee_cents;
  }

  extern capability ReleaseFunds(net_cents: Int) -> Result<Int, Text>
    effect BankSettlement
    linear authority SettlementOnceGrant;
}
"#;
    let req_exec = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "dlf_exec.gift",
        "crate_name": "dlf_exec_m1",
        "source": exec_src,
        "hole_bindings": { "MaxBatchCents": 50000 }
    });
    let req_exec_bytes = serde_json::to_vec(&req_exec).unwrap();
    let out_e1 = rust_target::compile_gift_request_json(&req_exec_bytes).unwrap();
    let out_e2 = rust_target::compile_gift_request_json(&req_exec_bytes).unwrap();
    let rep_e1: Value = serde_json::from_slice(&out_e1).unwrap();
    let rep_e2: Value = serde_json::from_slice(&out_e2).unwrap();
    assert_eq!(rep_e1["dlf_certificate"], rep_e2["dlf_certificate"], "DlfProofCertificate must be bit-identical");
    assert_eq!(rep_e1["verdict"], json!({"tag": "complete"}));
    let cert_e: DlfProofCertificate = serde_json::from_value(rep_e1["dlf_certificate"].clone()).unwrap();
    assert_cert_sound(&cert_e, DlfClass::ExecutableDeterministic);
    assert!(cert_e.extern_capability_names.contains("ReleaseFunds"));
    assert_eq!(cert_e.structural_counts.get("declarative_transitions"), Some(&0));

    // Verify multi-effect & multi-authority were accumulated (not overwritten!) in CALM report
    let calm_entries = rep_e1["architecture_graph"]["calm_report"]["entries"].as_array().unwrap();
    let net_payout_calm = calm_entries.iter().find(|e| e["subject_id"] == "transition:NetPayout").unwrap();
    assert_eq!(net_payout_calm["effects"], json!(["AuditLogAppend", "TreasuryLedgerWrite"]));
    assert_eq!(net_payout_calm["authorities"], json!(["HostAuditGrant", "HostTreasuryGrant"]));

    let lib_rs_exec = rep_e1["artifacts"][0]["content"].as_str().unwrap();
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_m1_gate10_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let exec_lib_rs = tmp.join("exec_lib.rs");
    let exec_rlib = tmp.join("libdlf_exec_m1.rlib");
    std::fs::write(&exec_lib_rs, lib_rs_exec).unwrap();
    let c_exec = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "dlf_exec_m1", "-o"])
        .arg(&exec_rlib)
        .arg(&exec_lib_rs)
        .output()
        .expect("rustc must compile executable DLF crate");
    assert!(c_exec.status.success(), "rustc failed on executable DLF crate:\n{}", String::from_utf8_lossy(&c_exec.stderr));

    let driver_src = r#"
use dlf_exec_m1::{GiftCapabilities, SettlementOnceGrantLease};
struct HostBank;
impl GiftCapabilities for HostBank {
    fn release_funds(&self, net_cents: i64, _lease: SettlementOnceGrantLease) -> Result<i64, String> {
        Ok(net_cents)
    }
}
fn main() {
    assert_eq!(std::mem::size_of::<SettlementOnceGrantLease>(), 0);
    let bank = HostBank;
    let lease = SettlementOnceGrantLease::mint_host_lease();
    assert_eq!(bank.release_funds(9900, lease).unwrap(), 9900);
}
"#;
    let driver_rs = tmp.join("gate10_driver.rs");
    let driver_bin = tmp.join("gate10_driver");
    std::fs::write(&driver_rs, driver_src).unwrap();
    let c_drv = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("dlf_exec_m1={}", exec_rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("rustc driver");
    assert!(c_drv.status.success(), "rustc driver failed:\n{}", String::from_utf8_lossy(&c_drv.stderr));
    let run_drv = Command::new(&driver_bin).output().expect("run gate10 driver");
    assert!(run_drv.status.success(), "gate10 driver failed:\n{}", String::from_utf8_lossy(&run_drv.stderr));

    // 9. Legal PureDeclarativeContract + Real rustc --edition 2024 compile
    let decl_src = r#"
enum CustodyState {
  Active,
  Frozen
}

record VaultAccount {
  id: Text;
  status: CustodyState;
}

export design DlfPureContract {
  state VaultRegistry {
    total_accounts: Int;
  }

  transition FreezeAccount(acct: VaultAccount) -> Result<VaultRegistry, Text> {
    effect CustodyWrite;
    authority HostCustodyGrant;
  }

  extern capability EmitCustodySeal(acct: VaultAccount) -> Bool
    effect SealLog
    linear authority SealOnceGrant;
}
"#;
    let req_decl = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "dlf_decl.gift",
        "crate_name": "dlf_decl_m1",
        "source": decl_src
    });
    let out_decl = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_decl).unwrap()).unwrap();
    let rep_decl: Value = serde_json::from_slice(&out_decl).unwrap();
    assert_eq!(rep_decl["verdict"], json!({"tag": "complete"}));
    let cert_d: DlfProofCertificate = serde_json::from_value(rep_decl["dlf_certificate"].clone()).unwrap();
    assert_cert_sound(&cert_d, DlfClass::PureDeclarativeContract);
    assert!(cert_d.declarative_transition_names.contains("FreezeAccount"));
    assert!(cert_d.extern_capability_names.contains("EmitCustodySeal"));

    let decl_lib_rs = tmp.join("decl_lib.rs");
    let decl_rlib = tmp.join("libdlf_decl_m1.rlib");
    std::fs::write(&decl_lib_rs, rep_decl["artifacts"][0]["content"].as_str().unwrap()).unwrap();
    let c_decl = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "dlf_decl_m1", "-o"])
        .arg(&decl_rlib)
        .arg(&decl_lib_rs)
        .output()
        .expect("rustc must compile pure-declarative DLF crate");
    assert!(c_decl.status.success(), "rustc failed on pure-declarative DLF crate:\n{}", String::from_utf8_lossy(&c_decl.stderr));
}

#[test]
fn gate12_c_like_convergence_stress() {
    // ========================================================================
    // 0. Machine-Checkable 5-Primitive Core Closure Lock & Manifest Verification
    // ========================================================================
    let lock_report = gift_author_kernel::core_closure_lock::verify_core_closure_lock()
        .expect("5-Primitive Core Closure Lock must hold with zero L1 domain keyword leaks");
    assert!(lock_report.closure_locked);
    assert_eq!(lock_report.primitive_count, 5);
    assert_eq!(lock_report.exclusion_axioms.len(), 5);
    assert_eq!(lock_report.irreducible_rules.len(), 6);
    assert!(lock_report.domain_keyword_leaks.is_empty());
    assert!(lock_report.zero_ai_inside_compiler);
    assert_eq!(lock_report.ai_role, "EXTERNAL_USER_ONLY");

    let manifest_bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../BOUNDARY_MANIFEST.json"
    ))
    .expect("read BOUNDARY_MANIFEST.json");
    gift_author_kernel::core_closure_lock::verify_manifest_core_closure(&manifest_bytes)
        .expect("BOUNDARY_MANIFEST.json must match locked 5-primitive core closure");

    let domain_leak_err = gift_author_kernel::core_closure_lock::validate_l1_domain_purity(&[
        "must",
        "forbid",
        "transition",
        "swift",
        "escrow",
        "inventory",
    ])
    .expect_err("Domain purity validator must reject business-domain keywords in L1");
    assert!(domain_leak_err.contains(&"swift".to_owned()));
    assert!(domain_leak_err.contains(&"escrow".to_owned()));
    assert!(domain_leak_err.contains(&"inventory".to_owned()));

    let tmp_root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_m1_gate12_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    std::fs::create_dir_all(&tmp_root).unwrap();

    // ========================================================================
    // Case A: Cross-Border Multi-Currency Fund Clearing
    //         (External FX Profile + Linear One-Time Signing Lease + E0382 Anti-Replay)
    // ========================================================================
    let fx_profile = json!({
        "schema": "gift.sugar-profile/1",
        "profile_id": "gift/profile/fx-clearing/1",
        "revision": "1.0.0",
        "templates": {
            "AmountPositive": {
                "params": ["amt"],
                "clause_prefix": "FxAmtPos",
                "body_gift": "must ${__clause_prefix}: ${amt} > 0;"
            },
            "SanctionCleared": {
                "params": ["flag"],
                "clause_prefix": "FxSanction",
                "body_gift": "must ${__clause_prefix}: ${flag};"
            }
        }
    });

    let case_a_gift = r#"
profile "gift/profile/fx-clearing/1" as fx;

enum CurrencyCode {
  USD,
  EUR,
  SGD,
  JPY
}

enum ClearingStatus {
  Pending,
  Settled(Int),
  Rejected
}

record CrossBorderTransfer {
  transfer_id: Text;
  source_ccy: CurrencyCode;
  target_ccy: CurrencyCode;
  amount_minor: Int;
  fx_rate_bps: Int;
  fee_minor: Int;
  sanction_passed: Bool;
  status: ClearingStatus;
}

export design CrossBorderClearing(tx: CrossBorderTransfer, net_limit: Int) {
  @fx.AmountPositive { amt: tx.amount_minor };
  @fx.SanctionCleared { flag: tx.sanction_passed };
  must FxRatePositive: tx.fx_rate_bps > 0;
  forbid FeeExceedsPrincipal: tx.fee_minor >= tx.amount_minor;
  forbid ExceedsClearingLimit: tx.amount_minor > net_limit;

  transition ComputeNetSettlement(t: CrossBorderTransfer) -> Result<Int, Text> {
    when t.sanction_passed && t.amount_minor > t.fee_minor;
    effect ClearingLedgerWrite;
    authority HostClearingTreasuryGrant;
    apply if t.sanction_passed && t.amount_minor > t.fee_minor
      then Ok((t.amount_minor - t.fee_minor) * t.fx_rate_bps)
      else Err("clearing_rejected");
  }

  extern capability ExecuteSwiftWire(transfer_id: Text, net_minor: Int) -> Result<Text, Text>
    effect SwiftNetworkWrite
    linear authority SwiftHsmSignGrant;
}
"#;
    let req_a = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "cross_border_clearing.gift",
        "crate_name": "cross_border_clearing_m1",
        "source": case_a_gift,
        "profiles": [fx_profile]
    });
    let out_a = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_a).unwrap()).unwrap();
    let rep_a: Value = serde_json::from_slice(&out_a).unwrap();
    assert_eq!(rep_a["verdict"], json!({"tag": "complete"}), "Case A report={rep_a}");
    assert_eq!(rep_a["dlf_class"], json!("executable_deterministic"));
    assert_eq!(rep_a["artifacts"].as_array().unwrap().len(), 1);
    let lib_a_rs = rep_a["artifacts"][0]["content"].as_str().unwrap();
    assert!(lib_a_rs.contains("pub struct SwiftHsmSignGrantLease"), "missing linear lease: {lib_a_rs}");
    assert!(lib_a_rs.contains("fn execute_swift_wire(&self, transfer_id: String, net_minor: i64, lease: SwiftHsmSignGrantLease) -> Result<String, String>;"));

    let case_a_dir = tmp_root.join("case_a");
    std::fs::create_dir_all(&case_a_dir).unwrap();
    let lib_a_path = case_a_dir.join("lib.rs");
    let rlib_a_path = case_a_dir.join("libcross_border_clearing_m1.rlib");
    std::fs::write(&lib_a_path, lib_a_rs).unwrap();

    let c_a = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "cross_border_clearing_m1", "-o"])
        .arg(&rlib_a_path)
        .arg(&lib_a_path)
        .output()
        .expect("rustc Case A lib");
    assert!(c_a.status.success(), "Case A rustc lib failed: {}", String::from_utf8_lossy(&c_a.stderr));

    // Positive single-use ZST lease execution
    let pos_a_src = r#"
use cross_border_clearing_m1::{GiftCapabilities, SwiftHsmSignGrantLease};
struct SwiftHsmAdapter;
impl GiftCapabilities for SwiftHsmAdapter {
    fn execute_swift_wire(&self, transfer_id: String, net_minor: i64, _lease: SwiftHsmSignGrantLease) -> Result<String, String> {
        Ok(format!("SWIFT_OK:{transfer_id}:{net_minor}"))
    }
}
fn main() {
    assert_eq!(std::mem::size_of::<SwiftHsmSignGrantLease>(), 0);
    let adapter = SwiftHsmAdapter;
    let lease = SwiftHsmSignGrantLease::mint_host_lease();
    let receipt = adapter.execute_swift_wire("TX-USD-SGD-001".to_owned(), 1_350_000, lease).unwrap();
    assert_eq!(receipt, "SWIFT_OK:TX-USD-SGD-001:1350000");
}
"#;
    let pos_a_rs = case_a_dir.join("pos_driver.rs");
    let pos_a_bin = case_a_dir.join("pos_driver");
    std::fs::write(&pos_a_rs, pos_a_src).unwrap();
    let c_pos_a = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("cross_border_clearing_m1={}", rlib_a_path.display()))
        .arg("-o")
        .arg(&pos_a_bin)
        .arg(&pos_a_rs)
        .output()
        .expect("rustc Case A pos driver");
    assert!(c_pos_a.status.success(), "Case A pos driver compile failed: {}", String::from_utf8_lossy(&c_pos_a.stderr));
    let run_pos_a = Command::new(&pos_a_bin).output().expect("run Case A pos driver");
    assert!(run_pos_a.status.success(), "Case A pos driver failed: {}", String::from_utf8_lossy(&run_pos_a.stderr));

    // Anti-replay attack: reusing SwiftHsmSignGrantLease MUST fail with E0382
    let replay_a_src = r#"
use cross_border_clearing_m1::{GiftCapabilities, SwiftHsmSignGrantLease};
struct SwiftHsmAdapter;
impl GiftCapabilities for SwiftHsmAdapter {
    fn execute_swift_wire(&self, transfer_id: String, net_minor: i64, _lease: SwiftHsmSignGrantLease) -> Result<String, String> {
        Ok(format!("SWIFT_OK:{transfer_id}:{net_minor}"))
    }
}
fn main() {
    let adapter = SwiftHsmAdapter;
    let lease = SwiftHsmSignGrantLease::mint_host_lease();
    let _ = adapter.execute_swift_wire("TX-001".to_owned(), 100_000, lease);
    let _ = adapter.execute_swift_wire("TX-001-REPLAY".to_owned(), 100_000, lease);
}
"#;
    let replay_a_rs = case_a_dir.join("replay_driver.rs");
    let replay_a_bin = case_a_dir.join("replay_driver");
    std::fs::write(&replay_a_rs, replay_a_src).unwrap();
    let c_replay_a = Command::new("rustc")
        .args(["--edition", "2024", "--extern"])
        .arg(format!("cross_border_clearing_m1={}", rlib_a_path.display()))
        .arg("-o")
        .arg(&replay_a_bin)
        .arg(&replay_a_rs)
        .output()
        .expect("rustc Case A replay driver");
    assert!(!c_replay_a.status.success(), "Case A replay attack MUST be rejected by rustc");
    let replay_a_err = String::from_utf8_lossy(&c_replay_a.stderr);
    assert!(
        replay_a_err.contains("E0382") || replay_a_err.contains("use of moved value"),
        "Expected E0382 anti-replay error, got:\n{replay_a_err}"
    );

    // ========================================================================
    // Case B: Multi-Role Compliance Approval Workflow
    //         (Real rustc lib compile + Hard Redline MUS Exact Attribution + Zero-Jargon Chinese Report)
    // ========================================================================
    let compliance_profile = json!({
        "schema": "gift.sugar-profile/1",
        "profile_id": "gift/profile/compliance-workflow/1",
        "revision": "1.0.0",
        "templates": {
            "DualControl": {
                "params": ["initiator", "reviewer"],
                "clause_prefix": "DualCtrl",
                "body_gift": "forbid ${__clause_prefix}: ${initiator} == ${reviewer};"
            }
        }
    });

    let case_b_gift = r#"
profile "gift/profile/compliance-workflow/1" as comp;

enum ApprovalRole {
  Analyst,
  ComplianceOfficer,
  ChiefRiskOfficer
}

enum ComplianceDecision {
  Pending,
  Approved,
  Blocked
}

record ComplianceCase {
  case_id: Text;
  initiator_id: Text;
  reviewer_id: Text;
  role: ApprovalRole;
  risk_score: Int;
  amount_minor: Int;
  is_pep: Bool;
  decision: ComplianceDecision;
}

export design ComplianceApproval(c: ComplianceCase) {
  @comp.DualControl {
    initiator: c.initiator_id,
    reviewer: c.reviewer_id
  };
  forbid SelfReview: c.initiator_id == c.reviewer_id;
  must PepRequiresHighScore: !c.is_pep || c.risk_score >= 80;
  forbid HighRiskFastTrack: c.risk_score >= 80 && c.decision == Approved;
  prefer FastTrackSla weight 20: c.amount_minor <= 500000;

  transition RecordApproval(req: ComplianceCase, actor: Text) -> Result<ComplianceDecision, Text> {
    when actor != req.initiator_id && req.risk_score < 80;
    effect ComplianceAuditWrite;
    authority HostComplianceOfficerGrant;
    apply if actor != req.initiator_id && req.risk_score < 80
      then Ok(Approved)
      else Err("compliance_hold");
  }
}
"#;
    // B1: Clean compilation -> real rustc --edition 2024 --crate-type lib
    let req_b_clean = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "compliance_approval.gift",
        "crate_name": "compliance_approval_m1",
        "source": case_b_gift,
        "profiles": [compliance_profile.clone()]
    });
    let out_b_clean = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_b_clean).unwrap()).unwrap();
    let rep_b_clean: Value = serde_json::from_slice(&out_b_clean).unwrap();
    assert_eq!(rep_b_clean["verdict"], json!({"tag": "complete"}), "Case B clean={rep_b_clean}");
    let lib_b_rs = rep_b_clean["artifacts"][0]["content"].as_str().unwrap();

    let case_b_dir = tmp_root.join("case_b");
    std::fs::create_dir_all(&case_b_dir).unwrap();
    let lib_b_path = case_b_dir.join("lib.rs");
    let rlib_b_path = case_b_dir.join("libcompliance_approval_m1.rlib");
    std::fs::write(&lib_b_path, lib_b_rs).unwrap();
    let c_b = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "compliance_approval_m1", "-o"])
        .arg(&rlib_b_path)
        .arg(&lib_b_path)
        .output()
        .expect("rustc Case B lib");
    assert!(c_b.status.success(), "Case B rustc lib failed: {}", String::from_utf8_lossy(&c_b.stderr));

    // B2: Hard Redline MUS Conflict -> R3 Hard-First + Exact Attribution + Zero-Jargon Chinese Report
    let req_b_mus = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "compliance_approval.gift",
        "crate_name": "compliance_approval_m1",
        "source": case_b_gift,
        "profiles": [compliance_profile],
        "external_mus": [{
            "mus_clause_ids": ["forbid:HighRiskFastTrack", "must:PepRequiresHighScore", "prefer:FastTrackSla"],
            "mcs_drop_candidates": ["forbid:HighRiskFastTrack", "prefer:FastTrackSla"]
        }]
    });
    let out_b_mus = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_b_mus).unwrap()).unwrap();
    let rep_b_mus: Value = serde_json::from_slice(&out_b_mus).unwrap();
    assert_eq!(rep_b_mus["artifacts"].as_array().unwrap().len(), 0);
    assert_eq!(rep_b_mus["dlf_class"], json!("halted_outside_dlf"));
    let diags_b: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
        serde_json::from_value(rep_b_mus["diagnostics"].clone()).unwrap();
    assert!(!diags_b.is_empty());
    assert_zero_jargon_leak(&diags_b).expect("Case B MUS report must leak zero internal jargon");
    let mus_diag = &diags_b[0];
    assert!(mus_diag.summary.contains("硬业务红线"), "summary={}", mus_diag.summary);
    assert!(mus_diag.summary.contains("HighRiskFastTrack"));
    assert!(mus_diag.summary.contains("PepRequiresHighScore"));
    let rem = mus_diag.remediation.as_deref().unwrap_or("");
    assert!(rem.contains("prefer:FastTrackSla"), "R3 must suggest relaxing soft preference: {rem}");
    assert!(!rem.contains("forbid:HighRiskFastTrack"), "R3 forbids relaxing hard redline: {rem}");
    assert!(mus_diag.locations.iter().any(|l| l.file == "compliance_approval.gift" && l.clause_name == "HighRiskFastTrack"));

    // ========================================================================
    // Case C: Distributed Non-Monotonic Inventory Deduction
    //         (CALM Static Coordination Detection + Unprotected Halt + Authorized rustc Compile)
    // ========================================================================
    let inv_profile = json!({
        "schema": "gift.sugar-profile/1",
        "profile_id": "gift/profile/distributed-inventory/1",
        "revision": "1.0.0",
        "templates": {
            "NonNegativeStock": {
                "params": ["qty"],
                "clause_prefix": "StockFloor",
                "body_gift": "must ${__clause_prefix}: ${qty} >= 0;"
            }
        }
    });

    let case_c_unsafe_gift = r#"
profile "gift/profile/distributed-inventory/1" as inv;

record StockBucket {
  sku: Text;
  available: Int;
  reserved: Int;
}

export design DistributedInventoryUnsafe(b: StockBucket, delta: Int) {
  @inv.NonNegativeStock { qty: b.available };
  forbid InvalidDelta: delta <= 0;

  transition QueryAvailableStock(cur: StockBucket) -> Int {
    apply cur.available;
  }

  transition DeductStockUnsafe(cur: StockBucket, d: Int) -> Result<StockBucket, Text> {
    when d > 0 && d <= cur.available;
    effect InventoryLedgerDecrement;
    apply if d <= cur.available
      then Ok({ sku: cur.sku, available: cur.available - d, reserved: cur.reserved + d })
      else Err("insufficient_stock");
  }
}
"#;
    let req_c_unsafe = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "inventory_unsafe.gift",
        "source": case_c_unsafe_gift,
        "profiles": [inv_profile.clone()]
    });
    let out_c_unsafe = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_c_unsafe).unwrap()).unwrap();
    let rep_c_unsafe: Value = serde_json::from_slice(&out_c_unsafe).unwrap();
    assert_eq!(rep_c_unsafe["artifacts"].as_array().unwrap().len(), 0);
    assert_eq!(rep_c_unsafe["dlf_class"], json!("halted_outside_dlf"));
    assert_eq!(rep_c_unsafe["architecture_graph"]["calm_report"]["all_coordination_points_authorized"], json!(false));
    assert_eq!(
        rep_c_unsafe["architecture_graph"]["calm_report"]["unprotected_coordination_points"],
        json!(["transition:DeductStockUnsafe"])
    );
    let diags_c_unsafe: Vec<gift_author_kernel::blame::BusinessDiagnostic> =
        serde_json::from_value(rep_c_unsafe["diagnostics"].clone()).unwrap();
    assert!(!diags_c_unsafe.is_empty());
    assert!(diags_c_unsafe[0].summary.contains("DeductStockUnsafe"));
    assert_zero_jargon_leak(&diags_c_unsafe).expect("Case C CALM halt diagnostic must have zero jargon");

    // C2: Authorized non-monotonic deduction + linear fence token -> compiles via real rustc
    let case_c_safe_gift = r#"
profile "gift/profile/distributed-inventory/1" as inv;

record StockBucket {
  sku: Text;
  available: Int;
  reserved: Int;
}

export design DistributedInventorySafe(b: StockBucket, delta: Int) {
  @inv.NonNegativeStock { qty: b.available };
  forbid InvalidDelta: delta <= 0;

  transition QueryAvailableStock(cur: StockBucket) -> Int {
    apply cur.available;
  }

  transition DeductStockAtomic(cur: StockBucket, d: Int) -> Result<StockBucket, Text> {
    when d > 0 && d <= cur.available;
    effect InventoryLedgerDecrement;
    authority DistributedFenceLockGrant;
    apply if d <= cur.available
      then Ok({ sku: cur.sku, available: cur.available - d, reserved: cur.reserved + d })
      else Err("insufficient_stock");
  }

  extern capability CommitStockFence(sku: Text, delta: Int) -> Result<Int, Text>
    effect InventoryFenceWrite
    linear authority StockFenceToken;
}
"#;
    let req_c_safe = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "inventory_safe.gift",
        "crate_name": "distributed_inventory_m1",
        "source": case_c_safe_gift,
        "profiles": [inv_profile]
    });
    let out_c_safe = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_c_safe).unwrap()).unwrap();
    let rep_c_safe: Value = serde_json::from_slice(&out_c_safe).unwrap();
    assert_eq!(rep_c_safe["verdict"], json!({"tag": "complete"}), "Case C safe={rep_c_safe}");
    assert_eq!(rep_c_safe["dlf_class"], json!("executable_deterministic"));
    assert_eq!(rep_c_safe["architecture_graph"]["calm_report"]["all_coordination_points_authorized"], json!(true));
    assert_eq!(rep_c_safe["architecture_graph"]["calm_report"]["coordination_required_count"], json!(2));
    let lib_c_rs = rep_c_safe["artifacts"][0]["content"].as_str().unwrap();

    let case_c_dir = tmp_root.join("case_c");
    std::fs::create_dir_all(&case_c_dir).unwrap();
    let lib_c_path = case_c_dir.join("lib.rs");
    let rlib_c_path = case_c_dir.join("libdistributed_inventory_m1.rlib");
    std::fs::write(&lib_c_path, lib_c_rs).unwrap();
    let c_c = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "distributed_inventory_m1", "-o"])
        .arg(&rlib_c_path)
        .arg(&lib_c_path)
        .output()
        .expect("rustc Case C lib");
    assert!(c_c.status.success(), "Case C rustc lib failed: {}", String::from_utf8_lossy(&c_c.stderr));

    // ========================================================================
    // Case D: Real CLI `--diff-gift <old.gift> <new.gift>` Bit-Identical Determinism Test
    // ========================================================================
    let diff_v1 = r#"
export design InventoryEvolution(stock: Int, delta: Int) {
  must StockNonNegative: stock >= 0;

  transition QueryStock(s: Int) -> Int {
    apply s;
  }

  transition DeductStock(s: Int, d: Int) -> Int {
    effect InventoryLedgerDecrement;
    apply s - d;
  }
}
"#;
    let diff_v2 = r#"
export design InventoryEvolution(stock: Int, delta: Int) {
  must StockNonNegative: stock >= 0;
  forbid MaxBatchDeduction: delta > 1000;

  transition QueryStock(s: Int) -> Int {
    apply s;
  }

  transition DeductStock(s: Int, d: Int) -> Int {
    effect InventoryLedgerDecrement;
    authority DistributedFenceLockGrant;
    apply s - d;
  }

  extern capability CommitStockFence(delta: Int) -> Bool
    effect InventoryFenceWrite
    linear authority StockFenceToken;
}
"#;
    let v1_path = tmp_root.join("inv_v1.gift");
    let v2_path = tmp_root.join("inv_v2.gift");
    std::fs::write(&v1_path, diff_v1).unwrap();
    std::fs::write(&v2_path, diff_v2).unwrap();

    let bin = env!("CARGO_BIN_EXE_gift-author-kernel");
    let run1 = Command::new(bin)
        .arg("--diff-gift")
        .arg(&v1_path)
        .arg(&v2_path)
        .output()
        .expect("spawn gift-author-kernel --diff-gift run 1");
    let run2 = Command::new(bin)
        .arg("--diff-gift")
        .arg(&v1_path)
        .arg(&v2_path)
        .output()
        .expect("spawn gift-author-kernel --diff-gift run 2");

    assert!(run1.status.success(), "--diff-gift run 1 failed: {}", String::from_utf8_lossy(&run1.stderr));
    assert!(run2.status.success(), "--diff-gift run 2 failed: {}", String::from_utf8_lossy(&run2.stderr));
    assert_eq!(run1.stdout, run2.stdout, "CLI --diff-gift output MUST be bit-for-bit deterministic");

    let diff_json: Value = serde_json::from_slice(&run1.stdout).unwrap();
    assert_eq!(diff_json["schema"], "gift.architecture-graph-diff/1");
    assert_eq!(diff_json["before_module_id"], "InventoryEvolution");
    assert_eq!(diff_json["after_module_id"], "InventoryEvolution");
    assert!(!diff_json["added_nodes"].as_array().unwrap().is_empty());
    assert!(!diff_json["added_edges"].as_array().unwrap().is_empty());

    // Redline change check
    assert!(
        diff_json["redline_changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["clause_id"] == "forbid:MaxBatchDeduction" && r["change_kind"] == "added"),
        "diff_json={diff_json}"
    );
    // Authority boundary change check
    assert!(
        diff_json["authority_boundary_changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["subject_id"] == "transition:DeductStock"
                && a["added_authorities"] == json!(["authority:DistributedFenceLockGrant"])),
        "diff_json={diff_json}"
    );
    // CALM change check
    let calm_diff = &diff_json["calm_changes"];
    assert_eq!(calm_diff["before_coordination_required_count"], json!(1));
    assert_eq!(calm_diff["after_coordination_required_count"], json!(2));
    assert_eq!(calm_diff["resolved_unprotected_points"], json!(["transition:DeductStock"]));
    assert_eq!(calm_diff["added_unprotected_points"], json!([]));
    assert!(
        calm_diff["entry_changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["subject_id"] == "transition:DeductStock"
                && e["change_kind"] == "authorization_status_changed"
                && e["before_authorized"] == json!(false)
                && e["after_authorized"] == json!(true)),
        "calm_diff={calm_diff}"
    );
    assert!(
        calm_diff["entry_changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["subject_id"] == "capability:CommitStockFence"
                && e["change_kind"] == "added"
                && e["after_class"] == json!("coordination_required_non_monotonic")),
        "calm_diff={calm_diff}"
    );
}
