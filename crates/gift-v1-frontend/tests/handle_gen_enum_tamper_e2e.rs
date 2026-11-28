// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! End-to-end verification for top-level effect handlers, generic enums, wire tamper detection, and production blueprints.
//!
//! Verifies end-to-end:
//!
//!   All 3 canonical v1 production blueprints (`multi_currency_clearinghouse`,
//!    `rate_limited_api_gateway`, `audited_ai_proposal_escrow`) compile through Stages 0-6,
//!    pass Wall 2 + DST + `gift-vm`, AND execute bit-for-bit identically on live
//!    `rustc --edition 2024 -C opt-level=3 -D warnings` (ignored slow tier).
//!
//!   Top-level `handle Effect { fn op(...) }` + generic enum `type Outcome<T, E> = Ok | Err;`
//!    work end-to-end on `gift-vm` (default fast tier) and with live `rustc -O3 -D warnings`
//!    bit-exact parity (ignored slow tier).
//!
//!   Wire contract tamper-detection fuzzer (`GFTSPAN1`/`GFI1`/`GFC1`) achieves 100% detection
//!    (`false_accepts == 0`) across 150+ mutations (ignored slow tier).
//!
//!   Flagship `03_effectful_audit_pipeline.gift` executes deterministically via `EffectHandlerTable`
//!    recording 3 `Audit.log` trace entries while preserving pure-VM `E-VM-EFFECTFUL-ENTRY` containment
//!    (default fast tier + slow tier).

const ERR_E_VM_EFFECTFUL_ENTRY: &str = "E-VM-EFFECTFUL-ENTRY";

use std::process::Command;

use gift_v1_frontend::parse;
use gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_run_source};
use gift_v1_frontend::spine_repro_determinism_verifier::run_wire_bundle_tamper_detection_fuzzer;
use gift_v1_frontend::spine_stage6_vm::run_program_on_vm_with_effects;
use gift_v1_frontend::vm_full_compiler::{EffectHandlerTable, VmVal};

/// Canonical v1 production blueprint 01: Multi-Currency Clearinghouse
/// (kept in v1 spine syntax since on-disk `examples/blueprints/` files use P-1 surface syntax).
const MULTI_CURRENCY_CLEARINGHOUSE_V1: &str = r#"module finance.clearinghouse;

type Currency = Usd | Eur | Sgd;

type Pair<A, B> = { first: A, second: B };

type ClearingAccount = {
    principal: Int,
    settled: Int,
    currency: Currency,
};

design ClearingVault {
    state reserve: Int = 50000;
    state settled_pool: Int = 0;

    on Settle(amt: Int) when amt > 0 && amt <= reserve {
        reserve = reserve -? amt;
        settled_pool = settled_pool +? amt;
    }

    on Refund(amt: Int) when amt > 0 && amt <= settled_pool {
        settled_pool = settled_pool -? amt;
        reserve = reserve +? amt;
    }

    spec conserves reserve + settled_pool;
    spec must reserve >= 0;
    spec must settled_pool >= 0;
    spec forbid reserve < 0;
    spec forbid settled_pool < 0;
}

fn pick_first<T>(p: Pair<T, T>, take_first: Bool) -> T {
    return if take_first {
        p.first
    } else {
        p.second
    };
}

fn fx_rate_bps(c: Currency) -> Int {
    return match c {
        Currency.Usd => 10000,
        Currency.Eur => 10850,
        Currency.Sgd => 7400,
    };
}

fn tier_discount_bps(tier: String) -> Int {
    return if tier == "vip" {
        50
    } else if tier == "institutional" {
        30
    } else {
        10
    };
}

fn is_expedited(amount: Int, tier: String, halted: Bool) -> Bool {
    return !halted && (tier == "vip" || amount >= 10000);
}

fn apply_clearing_fee(gross: Int) -> Int {
    let fee = (gross *? 25) /? 10000;
    return gross -? fee;
}

fn round_to_lot(net: Int) -> Int {
    let rem = net %? 10;
    return net -? rem;
}

fn settle_account(acc: ClearingAccount, tier: String, halted: Bool) -> ClearingAccount {
    let rate = fx_rate_bps(acc.currency);
    let converted = (acc.principal *? rate) /? 10000;
    let discount = tier_discount_bps(tier);
    let expedited = is_expedited(converted, tier, halted);
    let bonus = if expedited {
        (converted *? discount) /? 10000
    } else {
        0
    };
    let cleared = converted |> apply_clearing_fee |> round_to_lot;
    let final_settled = cleared +? bonus;
    return ClearingAccount { ..acc, settled: acc.settled +? final_settled };
}

fn main() -> Int {
    let usd_acc = ClearingAccount {
        principal: 12000,
        settled: 0,
        currency: Currency.Usd,
    };
    let eur_acc = ClearingAccount {
        principal: 8000,
        settled: 0,
        currency: Currency.Eur,
    };
    let sgd_acc = ClearingAccount {
        principal: 15000,
        settled: 0,
        currency: Currency.Sgd,
    };

    let s1 = settle_account(usd_acc, "vip", false);
    let s2 = settle_account(eur_acc, "institutional", false);
    let s3 = settle_account(sgd_acc, "retail", true);

    let pair = Pair<Int, Int> { first: s1.settled, second: s2.settled };
    let primary_leg = pick_first<Int>(pair, true);
    let secondary_leg = pick_first<Int>(pair, false);

    return primary_leg +? secondary_leg +? s3.settled;
}
"#;

/// Canonical v1 production blueprint 02: Rate-Limited API Gateway.
const RATE_LIMITED_API_GATEWAY_V1: &str = r#"module gateway.rate_limiter;

type RouteVerdict = Allow | Throttle | Block;

effect Telemetry {
    fn record(code: Int) -> Int;
}

handle Telemetry {
    fn record(code: Int) -> Int {
        code +? 10
    }
}

design TokenBucket {
    state tokens: Int = 1000;
    state consumed: Int = 0;

    on Consume(cost: Int) when cost > 0 && cost <= tokens {
        tokens = tokens -? cost;
        consumed = consumed +? cost;
    }

    on Replenish(amt: Int) when amt > 0 && amt <= consumed {
        consumed = consumed -? amt;
        tokens = tokens +? amt;
    }

    spec must tokens >= 0;
    spec forbid tokens < 0;
    spec conserves tokens + consumed;
}

fn verdict_code(v: RouteVerdict) -> Int {
    return match v {
        RouteVerdict.Allow => 200,
        RouteVerdict.Throttle => 429,
        RouteVerdict.Block => 403,
    };
}

fn evaluate_request(rps: Int, quota: Int, blocked_ip: Bool, burst_ok: Bool) -> RouteVerdict {
    let ratio = (rps *? 100) /? quota;
    let over_limit = ratio >= 100;
    let high_load = ratio >= 80 && !burst_ok;
    return if blocked_ip || ratio >= 150 {
        RouteVerdict.Block
    } else if over_limit || high_load {
        RouteVerdict.Throttle
    } else {
        RouteVerdict.Allow
    };
}

fn evaluate_window(quota: Int) -> Int {
    var total_score = 0;
    for i in 0..5 {
        let rps = 60 +? i *? 35;
        let blocked_ip = (i %? 4) == 3;
        let burst_ok = (i %? 2) == 0;
        let verdict = evaluate_request(rps, quota, blocked_ip, burst_ok);
        let code = verdict_code(verdict);
        let recorded = perform Telemetry.record(code);
        total_score = total_score +? recorded;
    }
    return total_score;
}

fn main() -> Int {
    return evaluate_window(120);
}
"#;

/// Canonical v1 production blueprint 03: Audited AI Proposal Escrow.
const AUDITED_AI_PROPOSAL_ESCROW_V1: &str = r#"module ai.proposal_escrow;

type RiskBand = Low | Medium | High;

type Proposal = {
    id: Int,
    amount: Int,
    risk: RiskBand,
};

design ProposalEscrow {
    state locked: Int = 25000;
    state released: Int = 0;

    on ApproveRelease(amt: Int) when amt > 0 && amt <= locked {
        locked = locked -? amt;
        released = released +? amt;
    }

    on RecallFunds(amt: Int) when amt > 0 && amt <= released {
        released = released -? amt;
        locked = locked +? amt;
    }

    spec must locked >= 0;
    spec forbid locked < 0;
    spec conserves locked + released;
}

fn risk_cap(band: RiskBand) -> Int {
    return match band {
        RiskBand.Low => 10000,
        RiskBand.Medium => 4000,
        RiskBand.High => 1000,
    };
}

fn is_auto_approvable(p: Proposal, mode: String, human_signed: Bool) -> Bool {
    let cap = risk_cap(p.risk);
    let within_cap = p.amount > 0 && p.amount <= cap;
    let strict_mode = mode == "strict";
    let aligned_batch = (p.id %? 2) == 0;
    return if strict_mode {
        within_cap && (!aligned_batch || human_signed) && (p.amount <= 5000 || human_signed)
    } else {
        within_cap || human_signed
    };
}

fn approved_tranche(p: Proposal, mode: String, human_signed: Bool) -> Int {
    let allowed = is_auto_approvable(p, mode, human_signed);
    let reserve_holdback = p.amount /? 10;
    let audit_remainder = p.amount %? 100;
    return if allowed {
        (p.amount -? reserve_holdback) +? audit_remainder
    } else {
        0
    };
}

fn main() -> Int {
    let p1 = Proposal {
        id: 101,
        amount: 3250,
        risk: RiskBand.Low,
    };
    let p2 = Proposal {
        id: 102,
        amount: 2840,
        risk: RiskBand.Medium,
    };
    let p3 = Proposal {
        id: 103,
        amount: 6000,
        risk: RiskBand.High,
    };
    let p4 = Proposal {
        id: 104,
        amount: 1525,
        risk: RiskBand.Low,
    };

    let t1 = approved_tranche(p1, "strict", false);
    let t2 = approved_tranche(p2, "strict", true);
    let t3 = approved_tranche(p3, "strict", false);
    let t4 = approved_tranche(p4, "standard", false);

    return t1 +? t2 +? t3 +? t4;
}
"#;

/// Canonical v1 flagship 03: Effectful Audit Pipeline (`with Audit` + `perform Audit.log`).
const EFFECTFUL_AUDIT_PIPELINE_V1: &str = r#"module compliance.audit_pipeline;

type AuditLevel = Info | Warn | Critical;

type AuditRecord = {
    event_id: Int,
    amount: Int,
    level: AuditLevel,
};

effect Audit {
    fn log(event_id: Int, severity: Int, score: Int) -> Int;
}

fn severity_weight(level: AuditLevel) -> Int {
    return match level {
        AuditLevel.Info => 1,
        AuditLevel.Warn => 3,
        AuditLevel.Critical => 10,
    };
}

fn compute_risk_score(rec: AuditRecord) -> Int {
    let weight = severity_weight(rec.level);
    return rec.amount *? weight +? rec.event_id;
}

fn level_for_step(step: Int) -> AuditLevel {
    return if step == 0 {
        AuditLevel.Info
    } else if step == 1 {
        AuditLevel.Warn
    } else {
        AuditLevel.Critical
    };
}

fn emit_audit(rec: AuditRecord) -> Int with Audit {
    let sev = severity_weight(rec.level);
    let score = compute_risk_score(rec);
    return perform Audit.log(rec.event_id, sev, score);
}

fn run_audit_batch(base_amount: Int) -> Int with Audit {
    var checksum = 0;
    for i in 0..3 {
        let rec = AuditRecord {
            event_id: 100 +? i,
            amount: base_amount +? i *? 250,
            level: level_for_step(i),
        };
        let logged = emit_audit(rec);
        checksum = checksum +? logged;
    }
    return checksum;
}

fn main() -> Int with Audit {
    return run_audit_batch(500);
}
"#;

const HANDLE_GEN_ENUM_SRC: &str = r#"
type Outcome<T, E> = Ok | Err;

effect Audit {
    fn tag(x: Int) -> Int;
}

handle Audit {
    fn tag(x: Int) -> Int {
        x +? 17
    }
}

fn classify(code: Int) -> Outcome<Int, String> {
    if code > 0 {
        Outcome.Ok
    } else {
        Outcome.Err
    }
}

fn entry() -> Int {
    let tagged = perform Audit.tag(25);
    let st = classify(tagged);
    match st {
        Outcome.Ok => tagged *? 2,
        Outcome.Err => 0,
    }
}
"#;

fn run_flagship03_v1_effect_handler_table() -> (i128, usize) {
    let pure_err = spine_run_source(
        "03_effectful_audit_pipeline.gift",
        EFFECTFUL_AUDIT_PIPELINE_V1,
        "main",
    )
    .expect_err("effectful main() must be rejected on pure gift-vm with E-VM-EFFECTFUL-ENTRY");
    assert!(
        pure_err
            .iter()
            .any(|d| d.message.contains(ERR_E_VM_EFFECTFUL_ENTRY)),
        "expected E-VM-EFFECTFUL-ENTRY on pure gift-vm, got: {pure_err:?}"
    );

    let program = parse(EFFECTFUL_AUDIT_PIPELINE_V1)
        .expect("canonical v1 flagship 03 audit pipeline must parse");
    let mut table = EffectHandlerTable::default();
    let vm_run = run_program_on_vm_with_effects(&program, "main", None, &mut table)
        .expect("flagship 03 must execute deterministically with EffectHandlerTable");
    assert!(
        vm_run.fuel_used <= vm_run.wcf_upper,
        "effectful VM fuel {} exceeded static wcf_upper {}",
        vm_run.fuel_used,
        vm_run.wcf_upper
    );
    let VmVal::Int(checksum) = vm_run.value else {
        panic!(
            "expected VmVal::Int from flagship 03 main(), got {:?}",
            vm_run.value
        );
    };
    for (idx, entry) in table.trace.iter().enumerate() {
        assert_eq!(entry.effect, "Audit", "trace[{idx}] unexpected effect");
        assert_eq!(entry.op, "log", "trace[{idx}] unexpected op");
    }
    (checksum, table.trace.len())
}

fn compile_and_run_live_rustc(lib_rs: &str, entry_call: &str, tag: &str) -> String {
    let tmp_dir = std::env::temp_dir().join(format!("gift_gate61_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create temp dir");

    let rs_path = tmp_dir.join("main.rs");
    let bin_path = tmp_dir.join("main_bin");

    let stripped = lib_rs
        .lines()
        .filter(|l| !l.trim_start().starts_with("#![no_std]"))
        .collect::<Vec<_>>()
        .join("\n");
    let full_src =
        format!("{stripped}\n\nfn main() {{\n    println!(\"{{}}\", {entry_call});\n}}\n");
    std::fs::write(&rs_path, &full_src).expect("write generated rust0");

    let compile = Command::new("rustc")
        .args(["--edition", "2024", "-C", "opt-level=3", "-D", "warnings"])
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("invoke rustc");
    assert!(
        compile.status.success(),
        "live rustc --edition 2024 -C opt-level=3 -D warnings failed for {tag}:\nstderr:\n{}\nsource:\n{}",
        String::from_utf8_lossy(&compile.stderr),
        full_src
    );

    let run = Command::new(&bin_path)
        .output()
        .expect("run compiled binary");
    assert!(
        run.status.success(),
        "compiled binary failed for {tag}: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout).trim().to_string();
    let _ = std::fs::remove_dir_all(&tmp_dir);
    out
}

#[test]
fn gate61_fast_handle_generic_enum_and_effect_handler_table_in_memory() {
    let build = spine_build_source("gate61_handle", "handle_gen.gift", HANDLE_GEN_ENUM_SRC)
        .expect("top-level handle + generic enum must build cleanly");
    assert!(
        build
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
    );
    assert!(build.rust_artifact.lib_rs.contains("pub fn entry("));

    let vm_run = spine_run_source("handle_gen.gift", HANDLE_GEN_ENUM_SRC, "entry")
        .expect("top-level handle + generic enum must execute on pure gift-vm");
    assert_eq!(vm_run.value, VmVal::Int(84));

    let (checksum, trace_len) = run_flagship03_v1_effect_handler_table();
    assert_eq!(trace_len, 3, "expected 3 Audit.log trace entries");
    assert_eq!(checksum, 51, "expected deterministic 3 * 17 = 51 checksum");
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate61_01_all_3_production_blueprints_pass_spine_dst_vm_and_live_rustc_parity() {
    let blueprints = [
        (
            "01_multi_currency_clearinghouse.gift",
            MULTI_CURRENCY_CLEARINGHOUSE_V1,
            "bp01",
        ),
        (
            "02_rate_limited_api_gateway.gift",
            RATE_LIMITED_API_GATEWAY_V1,
            "bp02",
        ),
        (
            "03_audited_ai_proposal_escrow.gift",
            AUDITED_AI_PROPOSAL_ESCROW_V1,
            "bp03",
        ),
    ];

    for (file_name, src, tag) in blueprints {
        let build = spine_build_source(tag, file_name, src).unwrap_or_else(|e| {
            panic!("{file_name} must build cleanly through Stages 0-6A: {e:?}")
        });
        let vm_run = spine_run_source(file_name, src, "main")
            .unwrap_or_else(|e| panic!("{file_name} must execute main() on gift-vm: {e:?}"));
        let VmVal::Int(vm_int) = vm_run.value else {
            panic!(
                "{file_name} main() must return VmVal::Int, got {:?}",
                vm_run.value
            );
        };
        assert_ne!(
            vm_int, 0,
            "{file_name} main() must return non-zero checksum"
        );

        // Replace `pub fn main` -> `pub fn gift_entry_main` so our test harness `fn main()` doesn't collide
        let lib_renamed = build
            .rust_artifact
            .lib_rs
            .replace("pub fn main(", "pub fn gift_entry_main(")
            .replace("fn main(", "fn gift_entry_main(");
        let live_out = compile_and_run_live_rustc(&lib_renamed, "gift_entry_main()", tag);
        assert_eq!(
            live_out,
            vm_int.to_string(),
            "{file_name}: live rustc -O3 -D warnings output must match gift-vm bit-for-bit"
        );

        let dst = verify_and_simulate_design_spine(file_name, src, 4, 50)
            .unwrap_or_else(|e| panic!("{file_name} must pass real design DST: {e:?}"));
        assert!(
            dst.all_invariants_held,
            "{file_name}: all DST invariants must hold"
        );
        assert_eq!(
            dst.total_transitions_executed, 200,
            "{file_name}: expected 4 seeds * 50 steps = 200 DST transitions"
        );
    }
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate61_02_top_level_handle_and_generic_enum_live_rustc_vs_vm_parity() {
    let build = spine_build_source("gate61_handle", "handle_gen.gift", HANDLE_GEN_ENUM_SRC)
        .expect("top-level handle + generic enum must build cleanly");
    let vm_run = spine_run_source("handle_gen.gift", HANDLE_GEN_ENUM_SRC, "entry")
        .expect("top-level handle + generic enum must execute on pure gift-vm");
    assert_eq!(vm_run.value, VmVal::Int(84));

    let live_out = compile_and_run_live_rustc(&build.rust_artifact.lib_rs, "entry()", "handle");
    assert_eq!(live_out, "84");
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate61_03_wire_tamper_fuzzer_and_flagship03_effect_handler_table() {
    let tamper = run_wire_bundle_tamper_detection_fuzzer(0x61_70_54_41, 60)
        .expect("wire tamper fuzzer must run cleanly");
    assert!(tamper.corruptions_injected >= 150);
    assert_eq!(tamper.false_accepts, 0);
    assert_eq!(tamper.corruptions_detected, tamper.corruptions_injected);

    let (checksum, trace_len) = run_flagship03_v1_effect_handler_table();
    assert_eq!(trace_len, 3, "expected 3 Audit.log trace entries");
    assert_eq!(checksum, 51, "expected deterministic 3 * 17 = 51 checksum");
}
