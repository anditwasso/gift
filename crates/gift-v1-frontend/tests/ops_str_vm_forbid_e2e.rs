// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! End-to-end verification for core operators, VM string/effect execution, loop totality, and `spec forbid`.
//!
//! Verifies end-to-end:
//!
//!   Core operators `/?`, `%?`, `&&`, `||`, `!` through all 6 stages + live `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` bit-exact parity.
//!
//!   Static literal zero-divisor rejection (`E-VER-DIV-ZERO`).
//!
//!   `String` (`VmVal::Str`) execution & equality in `gift-vm` with bit-exact Rust-0 parity.
//!
//!   Deterministic `Expr::Perform` execution in `gift-vm` via `EffectHandlerTable`.
//!
//!   Frozen `while` / `loop` rejection with canonical `E-TOT-UNBOUNDED-LOOP`.
//!
//!   `design` with compound `when a && b` guard, `spec forbid`, and general `if`/`else` in Wall 2 + real DST.
//!
//!   Proof erasure on `/?` / `%?` when divisor is statically proven positive.

const ERR_E_TOT_UNBOUNDED_LOOP: &str = "E-TOT-UNBOUNDED-LOOP";
const ERR_E_VER_DIV_ZERO: &str = "E-VER-DIV-ZERO";

use std::process::Command;

use gift_v1_frontend::parse;
use gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::spine_proof_erasure_bridge::analyze_and_emit_proof_erased;
use gift_v1_frontend::spine_stage6_vm::compile_program_to_vm_with_effects;
use gift_v1_frontend::vm_full_compiler::{
    EffectHandlerTable, VmExecResult, VmVal, exec_vm_with_effects,
};

const CORE_OPS_SRC: &str = r#"
fn calc(a: Int, b: Int, flag: Bool) -> Int {
    let q = a /? b;
    let r = a %? b;
    let ok = (q >= 3 && r == 2) || !flag;
    if ok && !false {
        q +? r
    } else {
        0
    }
}

fn entry() -> Int {
    calc(17, 5, true)
}
"#;

const STRING_EQ_SRC: &str = r#"
fn tier_bonus(tier: String) -> Int {
    if tier == "vip" {
        250
    } else if tier != "blocked" {
        100
    } else {
        0
    }
}

fn entry() -> Int {
    tier_bonus("vip") +? tier_bonus("standard") +? tier_bonus("blocked")
}
"#;

fn compile_and_run_live_rustc(lib_rs: &str, entry_call: &str, tag: &str) -> String {
    let tmp_dir = std::env::temp_dir().join(format!("gift_gate60_{}_{}", tag, std::process::id()));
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
        "live rustc --edition 2024 -C opt-level=3 -D warnings failed:\nstderr:\n{}\nsource:\n{}",
        String::from_utf8_lossy(&compile.stderr),
        full_src
    );

    let run = Command::new(&bin_path)
        .output()
        .expect("run compiled binary");
    assert!(
        run.status.success(),
        "compiled binary failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout).trim().to_string();
    let _ = std::fs::remove_dir_all(&tmp_dir);
    out
}

#[test]
fn gate60_fast_core_ops_and_string_vm_in_memory() {
    let ops_build = spine_build_source("gate60_ops", "ops.gift", CORE_OPS_SRC)
        .expect("core ops program must build cleanly");
    assert!(
        ops_build
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
    );
    let ops_vm =
        spine_run_source("ops.gift", CORE_OPS_SRC, "entry").expect("gift-vm must execute entry()");
    assert_eq!(
        ops_vm.value,
        VmVal::Int(5),
        "17 / 5 = 3, 17 % 5 = 2, 3 + 2 = 5"
    );

    let str_build = spine_build_source("gate60_str", "str_ops.gift", STRING_EQ_SRC)
        .expect("string program must build cleanly");
    assert!(
        str_build
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
    );
    let str_vm = spine_run_source("str_ops.gift", STRING_EQ_SRC, "entry")
        .expect("gift-vm must execute String equality ops");
    assert_eq!(str_vm.value, VmVal::Int(350));
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate60_01_core_ops_div_mod_and_or_not_live_rustc_vs_vm_bit_exact() {
    let build = spine_build_source("gate60_ops", "ops.gift", CORE_OPS_SRC)
        .expect("core ops program must build cleanly");
    let vm_run =
        spine_run_source("ops.gift", CORE_OPS_SRC, "entry").expect("gift-vm must execute entry()");
    assert_eq!(
        vm_run.value,
        VmVal::Int(5),
        "17 / 5 = 3, 17 % 5 = 2, 3 + 2 = 5"
    );

    let live_out = compile_and_run_live_rustc(&build.rust_artifact.lib_rs, "entry()", "ops");
    assert_eq!(
        live_out, "5",
        "live rustc -O3 -D warnings must match gift-vm bit-for-bit"
    );
}

#[test]
fn gate60_02_static_zero_divisor_rejected_with_e_ver_div_zero() {
    let src = r#"
fn bad_div(x: Int) -> Int {
    x /? 0
}
"#;
    let err = spine_check_source("div_zero.gift", src).expect_err("literal /? 0 must be rejected");
    assert!(
        err.iter()
            .any(|d| d.code.contains(ERR_E_VER_DIV_ZERO) || d.message.contains(ERR_E_VER_DIV_ZERO)),
        "expected E-VER-DIV-ZERO diagnostic, got: {err:?}"
    );
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate60_03_string_vm_val_and_equality_bit_exact_with_rust0() {
    let build = spine_build_source("gate60_str", "str_ops.gift", STRING_EQ_SRC)
        .expect("string program must build cleanly");
    let vm_run = spine_run_source("str_ops.gift", STRING_EQ_SRC, "entry")
        .expect("gift-vm must execute String equality ops");
    assert_eq!(vm_run.value, VmVal::Int(350));

    let live_out = compile_and_run_live_rustc(&build.rust_artifact.lib_rs, "entry()", "str");
    assert_eq!(live_out, "350");
}

#[test]
fn gate60_04_vm_perform_effect_executes_deterministically_with_handler_table() {
    let src = r#"
effect Audit {
    fn log(code: Int) -> Int;
}

fn audited_transfer(amt: Int) -> Int with Audit {
    let receipt = perform Audit.log(amt);
    amt +? receipt
}

fn entry() -> Int with Audit {
    audited_transfer(100)
}
"#;
    let program = parse(src).expect("effectful program must parse");
    let compiled = compile_program_to_vm_with_effects(&program, "entry")
        .expect("compile_program_to_vm_with_effects must lower Perform to PerformEffect");
    let mut table = EffectHandlerTable::default();
    table.register("Audit", "log", VmVal::Int(7));
    match exec_vm_with_effects(&compiled, compiled.wcf_upper, &mut table) {
        VmExecResult::Ok { value, .. } => {
            assert_eq!(value, VmVal::Int(107));
        }
        other => panic!("expected VmExecResult::Ok(107), got: {other:?}"),
    }
    assert_eq!(table.trace.len(), 1);
    assert_eq!(table.trace[0].effect, "Audit");
    assert_eq!(table.trace[0].op, "log");
}

#[test]
fn gate60_05_unbounded_while_and_loop_rejected_with_e_tot_unbounded_loop() {
    for (name, src) in [
        (
            "while_loop.gift",
            "fn bad(x: Int) -> Int { while x > 0 { return x; } 0 }",
        ),
        ("loop_stmt.gift", "fn bad() -> Int { loop { return 1; } }"),
    ] {
        let err =
            spine_check_source(name, src).expect_err("unbounded loop must be statically rejected");
        assert!(
            err.iter().any(|d| {
                d.code.contains(ERR_E_TOT_UNBOUNDED_LOOP)
                    || d.message.contains(ERR_E_TOT_UNBOUNDED_LOOP)
            }),
            "expected E-TOT-UNBOUNDED-LOOP for {name}, got: {err:?}"
        );
    }
}

#[test]
fn gate60_06_design_compound_and_guard_spec_forbid_and_general_if_dst() {
    let vault_src = r#"
design Vault {
    state buyer: Int = 100;
    state seller: Int = 0;

    spec must buyer >= 0;
    spec forbid buyer < 0;
    spec conserves buyer + seller;

    on pay(amt: Int)
        when amt > 0 && amt <= buyer
    {
        buyer = buyer -? amt;
        seller = seller +? amt;
    }
}
"#;
    let report = spine_check_source("vault_forbid.gift", vault_src)
        .expect("design with compound && guard and spec forbid must pass Stage 1-5");
    assert_eq!(report.stages_passed.len(), 4);
    assert_eq!(report.wall2_designs_verified, 1);

    let dst = verify_and_simulate_design_spine("vault_forbid.gift", vault_src, 4, 50)
        .expect("real design DST must execute && guard + spec forbid without error");
    assert!(dst.all_invariants_held, "expected all DST invariants held");
    assert_eq!(dst.total_transitions_executed, 200);

    // Also verify general if/else lowering in design DST directly
    let if_design_src = r#"
design CappedCounter {
    state total: Int = 0;
    spec must total >= 0;
    on add(amt: Int)
        when amt > 0
    {
        total = total +? (if amt >= 50 { 50 } else { amt });
    }
}
"#;
    let parsed_if = parse(if_design_src).expect("CappedCounter must parse");
    let dst_design = gift_v1_frontend::spine_design_dst_verifier::lower_design_decl_to_dst(
        &parsed_if.designs[0],
    )
    .expect("general if/else in design transition must lower to DST without error");
    assert_eq!(dst_design.name, "CappedCounter");
}

#[test]
fn gate60_07_proof_erasure_erases_positive_divisor_checked_div_mod() {
    let src = r#"
fn split(x: Int) -> Int {
    let q = x /? 4;
    let r = x %? 4;
    q +? r
}
"#;
    let program = parse(src).expect("split program must parse");
    let report = analyze_and_emit_proof_erased(&program)
        .expect("proof erasure bridge must succeed on /? and %?");
    assert!(
        report.erased_sites >= 2,
        "expected >= 2 erased div/mod checks for literal divisor 4, got {}",
        report.erased_sites
    );
}
