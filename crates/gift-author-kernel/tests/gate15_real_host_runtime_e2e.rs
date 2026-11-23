//! Gate 15: Real Executable Rust Host Runtime Glue Layer & End-to-End Business Loop Adversarial Suite
//!
//! Compiles a real `.gift` treasury wire transfer specification containing `linear authority WireSignGrant`
//! through `compile_gift_request_json`, links the generated Rust business core (`lib.rs`) with the real
//! `gift_author_kernel::host_runtime` (`IdempotentTxStore`, `LinearGrantDispenser`,
//! `AuditedBitemporalRuntime`) via `rustc --edition 2024` into a real native host executable binary,
//! and executes it to verify:
//!   1. First legitimate transfer succeeds and consumes the one-shot linear lease (both compile-time
//!      affine ownership and runtime `LinearGrantDispenser` audit ledger, obeying Axiom A4).
//!   2. Idempotent retry with the same `tx_id` and identical payload returns the original receipt
//!      without re-executing side effects or double-debiting.
//!   3. Replay with the same `tx_id` and a tampered payload is strictly intercepted with
//!      `IdempotencyPayloadConflict`.
//!   4. The 4D bitemporal ledger (`BitemporalFactLedger`) synchronously records state transitions
//!      and preserves non-retroactive legality at occurrence time even after stricter post-hoc norms.
//!   5. Negative compile-time adversarial test proving `HostGrantTicket<WireSignGrantLease>` cannot
//!      be cloned or consumed twice (`rustc` E0382).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use gift_author_kernel::rust_target;
use serde_json::{Value, json};

const TREASURY_WIRE_E2E_GIFT: &str = r#"
record WireTransferOrder {
  tx_id: Text;
  from_account: Text;
  to_account: Text;
  amount_cents: Int;
}

export design TreasuryWireTransfer(order: WireTransferOrder) {
  must AmountPositive: order.amount_cents > 0;
  must MaxSingleWire: order.amount_cents <= 100000;
  extern capability DispatchWire(
    tx_id: Text,
    from_account: Text,
    to_account: Text,
    amount_cents: Int
  ) -> Result<Text, Text>
    effect BankTransfer
    linear authority WireSignGrant;
}
"#;

/// Discovers the compiled `libgift_author_kernel*.rlib` and all Cargo dependency search directories
/// for both classic (`target/<profile>/deps`) and Cargo 1.100+ (`target/<profile>/build/<pkg>/<hash>/out`)
/// layouts. Uses only deterministic `BTreeSet` ordering.
fn locate_kernel_rlib_and_dep_dirs() -> (PathBuf, BTreeSet<PathBuf>) {
    let exe = std::env::current_exe().expect("current_exe must resolve");
    let mut profile_dir: Option<PathBuf> = None;
    for anc in exe.ancestors() {
        if anc.join("build").is_dir() || anc.join("deps").is_dir() {
            profile_dir = Some(anc.to_path_buf());
            break;
        }
    }
    let profile_dir = profile_dir.unwrap_or_else(|| {
        panic!(
            "Could not locate Cargo profile dir from test executable {}",
            exe.display()
        )
    });

    let mut dep_dirs: BTreeSet<PathBuf> = BTreeSet::new();
    let mut kernel_rlibs: Vec<PathBuf> = Vec::new();

    fn collect_rlib_dirs(dir: &Path, dep_dirs: &mut BTreeSet<PathBuf>, kernel_rlibs: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut has_artifact = false;
        let mut subdirs = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                subdirs.push(path);
            } else if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                if fname.ends_with(".rlib") || fname.ends_with(".so") || fname.ends_with(".dylib") || fname.ends_with(".dll") {
                    has_artifact = true;
                    if fname.starts_with("libgift_author_kernel") && fname.ends_with(".rlib") {
                        kernel_rlibs.push(path);
                    }
                }
            }
        }
        if has_artifact {
            dep_dirs.insert(dir.to_path_buf());
        }
        subdirs.sort();
        for sub in subdirs {
            collect_rlib_dirs(&sub, dep_dirs, kernel_rlibs);
        }
    }

    if profile_dir.join("deps").is_dir() {
        collect_rlib_dirs(&profile_dir.join("deps"), &mut dep_dirs, &mut kernel_rlibs);
    }
    if profile_dir.join("build").is_dir() {
        collect_rlib_dirs(&profile_dir.join("build"), &mut dep_dirs, &mut kernel_rlibs);
    }

    // Prefer the hashed rlib inside build/ or deps/ (exact match to the test's dependency graph);
    // fall back to top-level libgift_author_kernel.rlib if present.
    kernel_rlibs.sort_by_key(|p| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
    });
    let rlib = kernel_rlibs
        .pop()
        .or_else(|| {
            let top = profile_dir.join("libgift_author_kernel.rlib");
            top.exists().then_some(top)
        })
        .unwrap_or_else(|| {
            panic!(
                "Could not locate libgift_author_kernel*.rlib under {}",
                profile_dir.display()
            )
        });

    (rlib, dep_dirs)
}

#[test]
fn gate15_real_host_runtime_e2e_wire_transfer_and_bitemporal_audit() {
    // 1. Compile real .gift source via compile_gift_request_json
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "treasury_wire_e2e.gift",
        "crate_name": "treasury_wire_e2e",
        "source": TREASURY_WIRE_E2E_GIFT
    });
    let out_bytes = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap())
        .expect("compile_gift_request_json must succeed");
    let report: Value = serde_json::from_slice(&out_bytes).expect("valid JSON report");
    assert_eq!(
        report["verdict"],
        json!({"tag": "complete"}),
        "unexpected verdict: {report}"
    );
    assert_eq!(report["dlf_class"], json!("executable_deterministic"));

    let lib_rs = report["artifacts"][0]["content"]
        .as_str()
        .expect("generated lib.rs artifact must be present");
    assert!(
        lib_rs.contains("pub struct WireSignGrantLease"),
        "missing affine lease struct:\n{lib_rs}"
    );
    assert!(
        lib_rs.contains("pub trait GiftCapabilities"),
        "missing GiftCapabilities trait:\n{lib_rs}"
    );
    assert!(
        lib_rs.contains(
            "fn dispatch_wire(&self, tx_id: String, from_account: String, to_account: String, amount_cents: i64, lease: WireSignGrantLease) -> Result<String, String>;"
        ),
        "GiftCapabilities::dispatch_wire signature mismatch:\n{lib_rs}"
    );

    // 2. Compile generated business core lib.rs with real rustc --edition 2024
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_m1_gate15_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create tmp dir");

    let gen_lib_rs = tmp.join("lib.rs");
    let gen_rlib = tmp.join("libtreasury_wire_e2e.rlib");
    std::fs::write(&gen_lib_rs, lib_rs).expect("write generated lib.rs");

    let c_core = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "--crate-type",
            "lib",
            "--crate-name",
            "treasury_wire_e2e",
            "-o",
        ])
        .arg(&gen_rlib)
        .arg(&gen_lib_rs)
        .output()
        .expect("rustc must run for generated core");
    assert!(
        c_core.status.success(),
        "rustc failed on generated business core:\n{}",
        String::from_utf8_lossy(&c_core.stderr)
    );

    // 3. Locate compiled gift_author_kernel rlib & deps, then link real host executable binary
    let (kernel_rlib, dep_dirs) = locate_kernel_rlib_and_dep_dirs();

    let host_driver_src = r#"
use std::cell::RefCell;
use std::collections::BTreeMap;

use gift_author_kernel::bitemporal_chisholm::{
    EvidenceBit, FactStatus, FactValue, NormPredicate, NormTemporalStatus,
};
use gift_author_kernel::host_runtime::{
    AuditedBitemporalRuntime, AuditedTransitionReceipt, GrantStatus, HostRuntimeError,
    StateFactUpdate, canonical_payload_digest,
};
use treasury_wire_e2e::{GiftCapabilities, WireSignGrantLease, __gift_record_2 as WireTransferOrder, __must_AmountPositive, __must_MaxSingleWire};

struct BankState {
    balances: BTreeMap<String, i64>,
    dispatch_count: usize,
}

struct RealHostBank {
    state: RefCell<BankState>,
}

impl RealHostBank {
    fn new(initial: BTreeMap<String, i64>) -> Self {
        Self {
            state: RefCell::new(BankState {
                balances: initial,
                dispatch_count: 0,
            }),
        }
    }

    fn balance(&self, acct: &str) -> i64 {
        *self.state.borrow().balances.get(acct).unwrap_or(&0)
    }

    fn dispatch_count(&self) -> usize {
        self.state.borrow().dispatch_count
    }
}

impl GiftCapabilities for RealHostBank {
    fn dispatch_wire(
        &self,
        tx_id: String,
        from_account: String,
        to_account: String,
        amount_cents: i64,
        _lease: WireSignGrantLease,
    ) -> Result<String, String> {
        let mut st = self.state.borrow_mut();
        let from_bal = *st.balances.get(&from_account).unwrap_or(&0);
        if amount_cents <= 0 {
            return Err("amount_cents must be positive".to_owned());
        }
        if from_bal < amount_cents {
            return Err(format!(
                "insufficient funds in {from_account}: {from_bal} < {amount_cents}"
            ));
        }
        st.balances.insert(from_account.clone(), from_bal - amount_cents);
        let to_bal = *st.balances.get(&to_account).unwrap_or(&0);
        st.balances.insert(to_account.clone(), to_bal + amount_cents);
        st.dispatch_count += 1;
        Ok(format!(
            "WIRE_SETTLED:{tx_id}:{from_account}->{to_account}:{amount_cents}"
        ))
    }
}

fn wire_payload_digest(order: &WireTransferOrder) -> String {
    let mut fields = BTreeMap::new();
    fields.insert("tx_id".to_owned(), order.tx_id.clone());
    fields.insert("from_account".to_owned(), order.from_account.clone());
    fields.insert("to_account".to_owned(), order.to_account.clone());
    fields.insert("amount_cents".to_owned(), order.amount_cents.to_string());
    canonical_payload_digest(&fields)
}

fn main() {
    assert_eq!(
        std::mem::size_of::<WireSignGrantLease>(),
        0,
        "affine linear lease must remain zero-sized"
    );

    // Initialize bank state (exact integer cents, zero floats)
    let mut initial_balances = BTreeMap::new();
    initial_balances.insert("acct_treasury".to_owned(), 500_000_i64);
    initial_balances.insert("acct_vendor".to_owned(), 0_i64);
    let bank = RealHostBank::new(initial_balances);

    // Initialize deterministic Host Runtime
    let mut runtime = AuditedBitemporalRuntime::new();
    runtime.register_authority("WireSignGrant");

    // Seed initial bitemporal account state at t=0
    runtime
        .record_fact_transition("balance:acct_treasury", FactValue::Int(500_000), 0, Some(100), 0)
        .expect("seed treasury balance");

    // Register v1 normative rule effective [0, 200): max single wire <= 100_000 cents
    runtime
        .register_norm(
            "wire_single_limit",
            1,
            0,
            Some(200),
            0,
            NormPredicate::IntLe(100_000),
            true,
            "v1 treasury limit: <= 100,000 cents",
        )
        .expect("register v1 norm");

    // Axiom A4 check: unauthorized authority minting MUST fail
    let unauth_err = runtime
        .issue_lease(
            "RogueSelfMintedGrant",
            "untrusted_caller",
            "bypass",
            99,
            WireSignGrantLease::mint_host_lease,
        )
        .unwrap_err();
    assert!(
        matches!(unauth_err, HostRuntimeError::UnauthorizedAuthority { .. }),
        "A4 must block unregistered authority minting: {unauth_err:?}"
    );

    // ========================================================================
    // Verification 1: First legitimate transfer succeeds & consumes one-shot lease
    // ========================================================================
    let order = WireTransferOrder {
        tx_id: "tx-wire-2026-001".to_owned(),
        from_account: "acct_treasury".to_owned(),
        to_account: "acct_vendor".to_owned(),
        amount_cents: 80_000,
    };
    // Verify compiled .gift business core invariants before host dispatch
    assert!(__must_AmountPositive(order.clone()), "compiled must AmountPositive must hold");
    assert!(__must_MaxSingleWire(order.clone()), "compiled must MaxSingleWire must hold");
    let over_limit = WireTransferOrder {
        tx_id: "tx-over-limit".to_owned(),
        from_account: "acct_treasury".to_owned(),
        to_account: "acct_vendor".to_owned(),
        amount_cents: 150_000,
    };
    assert!(!__must_MaxSingleWire(over_limit), "compiled must MaxSingleWire must reject 150_000");

    let digest = wire_payload_digest(&order);

    let ticket = runtime
        .issue_lease(
            "WireSignGrant",
            "treasury_controller",
            "vendor_invoice_001",
            100,
            WireSignGrantLease::mint_host_lease,
        )
        .expect("host dispenser must issue WireSignGrant ticket");
    let issued_grant_id = ticket.grant_id().to_owned();

    let first_outcome = runtime
        .execute_audited_tx(
            &order.tx_id,
            &digest,
            "WireSignGrant",
            Some(ticket),
            100,
            |lease| {
                let receipt = bank.dispatch_wire(
                    order.tx_id.clone(),
                    order.from_account.clone(),
                    order.to_account.clone(),
                    order.amount_cents,
                    lease,
                )?;
                let post_treasury_bal = bank.balance(&order.from_account);
                Ok(AuditedTransitionReceipt {
                    receipt,
                    fact_updates: vec![
                        StateFactUpdate {
                            fact_id: format!("tx:{}:amount_cents", order.tx_id),
                            value: FactValue::Int(order.amount_cents),
                            valid_from: 100,
                            valid_to: None,
                        },
                        StateFactUpdate {
                            fact_id: "balance:acct_treasury".to_owned(),
                            value: FactValue::Int(post_treasury_bal),
                            valid_from: 100,
                            valid_to: None,
                        },
                    ],
                })
            },
        )
        .expect("first legitimate transfer must succeed");

    assert!(!first_outcome.is_replay());
    assert_eq!(
        first_outcome.receipt(),
        "WIRE_SETTLED:tx-wire-2026-001:acct_treasury->acct_vendor:80000"
    );
    assert_eq!(bank.balance("acct_treasury"), 420_000);
    assert_eq!(bank.balance("acct_vendor"), 80_000);
    assert_eq!(bank.dispatch_count(), 1);
    assert_eq!(runtime.grant_dispenser().consumed_count(), 1);
    assert!(matches!(
        runtime.grant_dispenser().get(&issued_grant_id).unwrap().status,
        GrantStatus::Consumed { .. }
    ));

    // Runtime grant replay attempt on the already-consumed grant_id MUST fail
    let grant_replay_err = runtime
        .grant_dispenser_mut()
        .consume_grant_id(
            &issued_grant_id,
            "WireSignGrant",
            "tx-wire-2026-999",
            "sha256:fake",
            101,
        )
        .unwrap_err();
    assert!(
        matches!(grant_replay_err, HostRuntimeError::GrantAlreadyConsumed { .. }),
        "consumed grant_id replay must be blocked: {grant_replay_err:?}"
    );

    // ========================================================================
    // Verification 2: Same tx_id idempotent retry returns original receipt without double-debit
    // ========================================================================
    let replay_outcome = runtime
        .execute_audited_tx(
            &order.tx_id,
            &digest,
            "WireSignGrant",
            None::<gift_author_kernel::host_runtime::HostGrantTicket<WireSignGrantLease>>,
            105,
            |_lease| panic!("side effect MUST NOT re-execute on idempotent replay"),
        )
        .expect("identical payload retry must return idempotent replay");
    assert!(replay_outcome.is_replay());
    assert_eq!(replay_outcome.receipt(), first_outcome.receipt());
    assert_eq!(bank.balance("acct_treasury"), 420_000);
    assert_eq!(bank.balance("acct_vendor"), 80_000);
    assert_eq!(bank.dispatch_count(), 1);
    assert_eq!(runtime.grant_dispenser().consumed_count(), 1);

    // ========================================================================
    // Verification 3: Same tx_id with tampered payload MUST be rejected
    // ========================================================================
    let tampered_order = WireTransferOrder {
        tx_id: order.tx_id.clone(),
        from_account: order.from_account.clone(),
        to_account: order.to_account.clone(),
        amount_cents: 95_000, // tampered!
    };
    let tampered_digest = wire_payload_digest(&tampered_order);
    let conflict_err = runtime
        .execute_audited_tx(
            &tampered_order.tx_id,
            &tampered_digest,
            "WireSignGrant",
            None::<gift_author_kernel::host_runtime::HostGrantTicket<WireSignGrantLease>>,
            110,
            |_lease| panic!("tampered payload MUST NOT execute"),
        )
        .unwrap_err();
    assert!(
        matches!(conflict_err, HostRuntimeError::IdempotencyPayloadConflict { .. }),
        "tampered payload must trigger IdempotencyPayloadConflict: {conflict_err:?}"
    );
    assert_eq!(bank.balance("acct_treasury"), 420_000);
    assert_eq!(bank.balance("acct_vendor"), 80_000);
    assert_eq!(bank.dispatch_count(), 1);

    // ========================================================================
    // Verification 4: Post-hoc norm tightening does NOT retroactively invalidate t=100 legality
    // ========================================================================
    runtime
        .register_norm(
            "wire_single_limit",
            2,
            200,
            None,
            200,
            NormPredicate::IntLe(50_000),
            true,
            "v2 tightened treasury limit: <= 50,000 cents",
        )
        .expect("register v2 tightened norm");

    // Non-retroactive audit at judge_time=300, norm_time=250 for fact_time=100
    let audit_wire = runtime
        .audit_at_times(
            100,
            300,
            250,
            300,
            "tx:tx-wire-2026-001:amount_cents",
            Some("wire_single_limit"),
        )
        .expect("4D bitemporal audit must succeed");
    assert_eq!(audit_wire.fact_status, FactStatus::Active);
    assert_eq!(audit_wire.active_value, Some(FactValue::Int(80_000)));
    assert_eq!(audit_wire.norm_at_fact_version, Some(1));
    assert_eq!(audit_wire.norm_at_cut_version, Some(2));
    assert_eq!(audit_wire.compliant_at_fact_time, EvidenceBit::Support);
    assert_eq!(audit_wire.compliant_at_norm_time, EvidenceBit::Refute);
    assert!(audit_wire.retroactive_norm_detected);
    assert_eq!(
        audit_wire.norm_temporal_status,
        NormTemporalStatus::RetroactiveNormDrift
    );
    assert_eq!(
        audit_wire.primary_verdict,
        EvidenceBit::Support,
        "non-retroactivity iron law: legality at t=100 must remain SUPPORT"
    );

    // Arbitrary historical time-slice audit: balance at t=50 (pre-wire) vs t=150 (post-wire)
    let bal_pre = runtime
        .audit_at_times(50, 300, 50, 300, "balance:acct_treasury", None)
        .expect("pre-wire balance slice");
    assert_eq!(bal_pre.active_value, Some(FactValue::Int(500_000)));

    let bal_post = runtime
        .audit_at_times(150, 300, 150, 300, "balance:acct_treasury", None)
        .expect("post-wire balance slice");
    assert_eq!(bal_post.active_value, Some(FactValue::Int(420_000)));

    // Verify complete host audit trail recorded all 3 events in order
    let kinds: Vec<&str> = runtime
        .audit_trail()
        .iter()
        .map(|e| e.event_kind.as_str())
        .collect();
    assert_eq!(
        kinds,
        vec!["TX_COMMITTED", "IDEMPOTENT_REPLAY", "CONFLICT_REJECTED"]
    );

    println!(
        "GATE15_E2E_OK|grant={}|treasury={}|vendor={}|dispatches={}|v_fact={:?}|v_norm={:?}|primary={}",
        issued_grant_id,
        bank.balance("acct_treasury"),
        bank.balance("acct_vendor"),
        bank.dispatch_count(),
        audit_wire.norm_at_fact_version,
        audit_wire.norm_at_cut_version,
        audit_wire.primary_verdict.label()
    );
}
"#;

    let driver_rs = tmp.join("host_driver.rs");
    let driver_bin = tmp.join("host_driver");
    std::fs::write(&driver_rs, host_driver_src).expect("write host_driver.rs");

    let mut cmd = Command::new("rustc");
    cmd.args(["--edition", "2024"]);
    for dir in &dep_dirs {
        cmd.arg("-L").arg(format!("dependency={}", dir.display()));
    }
    cmd.arg("--extern")
        .arg(format!("treasury_wire_e2e={}", gen_rlib.display()))
        .arg("--extern")
        .arg(format!("gift_author_kernel={}", kernel_rlib.display()))
        .arg("-o")
        .arg(&driver_bin)
        .arg(&driver_rs);

    let c_host = cmd.output().expect("rustc must compile host driver");
    assert!(
        c_host.status.success(),
        "rustc failed to link real host runtime binary:\n{}",
        String::from_utf8_lossy(&c_host.stderr)
    );

    // 4. Execute the real native host binary and verify stdout & exit status
    let run = Command::new(&driver_bin)
        .output()
        .expect("execute real host runtime binary");
    assert!(
        run.status.success(),
        "real host binary failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("GATE15_E2E_OK|grant=grant:WireSignGrant:000001|treasury=420000|vendor=80000|dispatches=1|v_fact=Some(1)|v_norm=Some(2)|primary=SUPPORT"),
        "unexpected host binary stdout:\n{stdout}"
    );

    // 5. Negative compile-time adversarial test: double-moving HostGrantTicket<WireSignGrantLease>
    //    MUST be rejected at compile time by rustc (E0382)
    let replay_ticket_src = r#"
use gift_author_kernel::host_runtime::AuditedBitemporalRuntime;
use treasury_wire_e2e::WireSignGrantLease;

fn main() {
    let mut rt = AuditedBitemporalRuntime::new();
    rt.register_authority("WireSignGrant");
    let ticket = rt
        .issue_lease("WireSignGrant", "ops", "wire", 10, WireSignGrantLease::mint_host_lease)
        .unwrap();
    let _ = rt.grant_dispenser_mut().consume_ticket(ticket, "WireSignGrant", "tx1", "d1", 11);
    let _ = rt.grant_dispenser_mut().consume_ticket(ticket, "WireSignGrant", "tx2", "d2", 12);
}
"#;
    let replay_rs = tmp.join("ticket_replay_attack.rs");
    let replay_bin = tmp.join("ticket_replay_attack");
    std::fs::write(&replay_rs, replay_ticket_src).expect("write ticket_replay_attack.rs");

    let mut replay_cmd = Command::new("rustc");
    replay_cmd.args(["--edition", "2024"]);
    for dir in &dep_dirs {
        replay_cmd
            .arg("-L")
            .arg(format!("dependency={}", dir.display()));
    }
    replay_cmd
        .arg("--extern")
        .arg(format!("treasury_wire_e2e={}", gen_rlib.display()))
        .arg("--extern")
        .arg(format!("gift_author_kernel={}", kernel_rlib.display()))
        .arg("-o")
        .arg(&replay_bin)
        .arg(&replay_rs);

    let c_replay = replay_cmd.output().expect("rustc replay ticket check");
    assert!(
        !c_replay.status.success(),
        "rustc MUST reject double move of HostGrantTicket<WireSignGrantLease>"
    );
    let replay_stderr = String::from_utf8_lossy(&c_replay.stderr);
    assert!(
        replay_stderr.contains("E0382") || replay_stderr.contains("use of moved value"),
        "expected E0382 use of moved value, got:\n{replay_stderr}"
    );
}
