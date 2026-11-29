// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M2)

use super::*;
use crate::cross_module_linker::{ERR_PKG_CYCLE, ERR_PKG_PRIVATE_ACCESS};
use crate::diagnostic_catalog_ssot::ERR_E_VER_WALL2_REJECTED;

fn sample_three_module_workspace() -> Vec<SourceFile> {
    // Deliberately pass files out of topological order to prove deterministic DAG sorting.
    vec![
        SourceFile {
            path: "src/settlement_app.gift".to_string(),
            content: r#"
module settlement_app;

use core_types.SettlementOrder;
use core_types.FeeTier;
use fee_math.compute_total_charge;
use fee_math.apply_discount;

pub design SettlementVault {
    state pending: Int = 5000;
    state settled: Int = 0;

    on Settle(amt: Int) when pending >= amt {
        pending = pending -? amt;
        settled = settled +? amt;
    }

    spec conserves pending + settled;
}

pub fn main() -> Int {
    let std_order = SettlementOrder {
        amount: 200,
        tier: FeeTier.Standard,
    };
    let exp_order = SettlementOrder {
        amount: 100,
        tier: FeeTier.Express,
    };
    let inst_order = SettlementOrder {
        amount: 400,
        tier: FeeTier.Institutional,
    };

    let c1 = compute_total_charge(std_order);
    let c2 = compute_total_charge(exp_order);
    let c3 = compute_total_charge(inst_order) |> apply_discount;

    var bonus: Int = 0;
    for i in 0..4 {
        bonus = bonus +? i;
    }

    c1 +? c2 +? c3 +? bonus
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/fee_math.gift".to_string(),
            content: r#"
module fee_math;

use core_types.SettlementOrder;
use core_types.FeeTier;

fn tier_multiplier(tier: FeeTier) -> Int {
    match tier {
        FeeTier.Standard => 3,
        FeeTier.Express => 5,
        FeeTier.Institutional => 2,
    }
}

pub fn compute_total_charge(order: SettlementOrder) -> Int {
    let mult = tier_multiplier(order.tier);
    let fee = order.amount *? mult;
    order.amount +? fee
}

pub fn apply_discount(total: Int) -> Int {
    if total > 500 {
        total -? 50
    } else {
        total
    }
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/core_types.gift".to_string(),
            content: r#"
module core_types;

pub type FeeTier = Standard | Express | Institutional;

pub type SettlementOrder = {
    amount: Int,
    tier: FeeTier,
};
"#
            .to_string(),
        },
    ]
}

#[test]
fn three_module_workspace_compiles_in_topo_order_and_emits_rust0() {
    let files = sample_three_module_workspace();
    let output = compile_workspace_spine("settlement_ws_crate", &files)
        .expect("3-module workspace must compile cleanly through all 6 stages");

    assert_eq!(
        output.topo_order,
        vec![
            "core_types".to_string(),
            "fee_math".to_string(),
            "settlement_app".to_string(),
        ]
    );

    assert_eq!(output.check_report.module_count, 3);
    assert_eq!(output.check_report.wall2_designs_verified, 1);
    assert_eq!(
        output.check_report.stages_passed,
        vec![
            STAGE_1_2.to_string(),
            STAGE_3.to_string(),
            STAGE_4.to_string(),
            STAGE_5.to_string(),
            STAGE_6_RUST0.to_string(),
        ]
    );

    assert_eq!(output.merged_program.records.len(), 1);
    assert_eq!(output.merged_program.records[0].name, "SettlementOrder");
    assert_eq!(output.merged_program.enums.len(), 1);
    assert_eq!(output.merged_program.enums[0].name, "FeeTier");
    assert_eq!(output.merged_program.designs.len(), 1);
    assert_eq!(output.merged_program.designs[0].name, "SettlementVault");
    assert_eq!(output.merged_program.functions.len(), 4);

    assert!(
        output
            .rust_artifact
            .lib_rs
            .starts_with("#![forbid(unsafe_code)]")
    );
    assert!(
        output
            .rust_artifact
            .lib_rs
            .contains("pub struct SettlementOrder")
    );
    assert!(output.rust_artifact.lib_rs.contains("pub enum FeeTier"));
    assert!(
        output
            .rust_artifact
            .lib_rs
            .contains("pub fn compute_total_charge")
    );
    assert!(output.rust_artifact.lib_rs.contains("pub fn main"));
    assert!(
        output
            .rust_artifact
            .cargo_toml
            .contains("edition = \"2024\"")
    );
    assert!(output.rust_artifact.hot_path_zero_alloc);
}

#[test]
fn cyclic_module_dependency_rejected_with_cycle_witness() {
    let cyclic_files = vec![
        SourceFile {
            path: "src/ring_a.gift".to_string(),
            content: "module ring_a; use ring_b.fb; pub fn fa() -> Int { fb() }".to_string(),
        },
        SourceFile {
            path: "src/ring_b.gift".to_string(),
            content: "module ring_b; use ring_c.fc; pub fn fb() -> Int { fc() }".to_string(),
        },
        SourceFile {
            path: "src/ring_c.gift".to_string(),
            content: "module ring_c; use ring_a.fa; pub fn fc() -> Int { fa() }".to_string(),
        },
    ];

    let compile_errs = compile_workspace_spine("cyclic_ws", &cyclic_files)
        .expect_err("cyclic workspace must be rejected at Stage 1-2");
    let cycle_diag = compile_errs
        .iter()
        .find(|d| d.code == ERR_PKG_CYCLE)
        .expect("expected E-PKG-CYCLE diagnostic");
    assert_eq!(cycle_diag.stage, STAGE_1_2);
    let witness = cycle_diag
        .witness
        .as_deref()
        .expect("E-PKG-CYCLE must include cycle path witness");
    assert!(
        witness.contains("ring_a") && witness.contains("ring_b") && witness.contains("ring_c"),
        "cycle witness should list all participating modules, got: {witness}"
    );

    let vm_errs = run_workspace_on_vm(&cyclic_files, "fa")
        .expect_err("cyclic workspace must also be rejected before VM execution");
    assert!(vm_errs.iter().any(|d| d.code == ERR_PKG_CYCLE));
}

#[test]
fn private_symbol_access_across_modules_rejected() {
    let files = vec![
        SourceFile {
            path: "src/vault_secret.gift".to_string(),
            content: r#"
module vault_secret;

pub fn public_rate(x: Int) -> Int {
    x +? 1
}

fn secret_multiplier(x: Int) -> Int {
    x *? 99
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/app_client.gift".to_string(),
            content: r#"
module app_client;

use vault_secret.secret_multiplier;

pub fn main() -> Int {
    secret_multiplier(10)
}
"#
            .to_string(),
        },
    ];

    let compile_errs = compile_workspace_spine("private_violation_ws", &files)
        .expect_err("importing a private function across modules must be rejected");
    let priv_diag = compile_errs
        .iter()
        .find(|d| d.code == ERR_PKG_PRIVATE_ACCESS)
        .expect("expected E-PKG-PRIVATE-ACCESS diagnostic");
    assert_eq!(priv_diag.stage, STAGE_1_2);
    assert!(
        priv_diag.witness.is_some(),
        "E-PKG-PRIVATE-ACCESS must include counterexample witness"
    );
    assert!(
        priv_diag.fix_hint.contains("`pub`"),
        "fix_hint should guide visibility promotion, got: {}",
        priv_diag.fix_hint
    );

    let vm_errs = run_workspace_on_vm(&files, "main")
        .expect_err("VM path must enforce the same cross-module visibility rejection");
    assert!(vm_errs.iter().any(|d| d.code == ERR_PKG_PRIVATE_ACCESS));
}

#[test]
#[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
fn multi_module_vm_and_rust0_bit_exact_parity() {
    let files = sample_three_module_workspace();

    // Expected arithmetic:
    //   c1 = 200 + (200 * 3) = 800
    //   c2 = 100 + (100 * 5) = 600
    //   c3 = apply_discount(400 + (400 * 2)) = apply_discount(1200) = 1150
    //   bonus = 0 + 1 + 2 + 3 = 6
    //   total = 800 + 600 + 1150 + 6 = 2556
    let expected: i128 = 2556;

    let vm_run = run_workspace_on_vm(&files, "main")
        .expect("3-module workspace must execute cleanly on gift-vm");
    assert_eq!(vm_run.entry_fn, "main");
    assert_eq!(vm_run.value, VmVal::Int(expected));
    assert!(vm_run.fuel_used > 0);
    assert!(vm_run.fuel_used <= vm_run.wcf_upper);

    let compiled = compile_workspace_spine("settlement_parity_ws", &files)
        .expect("3-module workspace must emit clean Rust-0 crate");

    // When `rustc` is available on the host, compile the emitted Rust-0 library
    // with `--edition 2024 -C opt-level=3 -D warnings` and verify bit-exact parity
    // with `gift-vm`.
    if std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let tmp_dir = std::env::temp_dir().join(format!("gift_ws_parity_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).expect("create temp parity dir");

        let lib_path = tmp_dir.join("lib.rs");
        let rlib_path = tmp_dir.join("libsettlement_parity_ws.rlib");
        let driver_path = tmp_dir.join("driver.rs");
        let bin_path = tmp_dir.join("driver_bin");

        std::fs::write(&lib_path, &compiled.rust_artifact.lib_rs).expect("write emitted lib.rs");
        std::fs::write(
            &driver_path,
            "fn main() { println!(\"{}\", settlement_parity_ws::main()); }\n",
        )
        .expect("write parity driver");

        let lib_compile = std::process::Command::new("rustc")
            .args([
                "--edition",
                "2024",
                "--crate-type",
                "lib",
                "--crate-name",
                "settlement_parity_ws",
                "-C",
                "opt-level=3",
                "-D",
                "warnings",
            ])
            .arg(&lib_path)
            .arg("-o")
            .arg(&rlib_path)
            .output()
            .expect("invoke rustc for emitted Rust-0 lib");

        let driver_compile = std::process::Command::new("rustc")
            .args(["--edition", "2024", "-C", "opt-level=3", "-D", "warnings"])
            .arg("--extern")
            .arg(format!("settlement_parity_ws={}", rlib_path.display()))
            .arg(&driver_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("invoke rustc for parity driver");

        let run_out = if lib_compile.status.success() && driver_compile.status.success() {
            Some(
                std::process::Command::new(&bin_path)
                    .output()
                    .expect("execute compiled Rust-0 parity binary"),
            )
        } else {
            None
        };

        let _ = std::fs::remove_dir_all(&tmp_dir);

        assert!(
            lib_compile.status.success(),
            "emitted Rust-0 lib failed rustc -D warnings:\n{}",
            String::from_utf8_lossy(&lib_compile.stderr)
        );
        assert!(
            driver_compile.status.success(),
            "parity driver failed rustc:\n{}",
            String::from_utf8_lossy(&driver_compile.stderr)
        );
        let run_out = run_out.expect("parity binary output");
        assert!(
            run_out.status.success(),
            "parity binary exited non-zero: {}",
            String::from_utf8_lossy(&run_out.stderr)
        );
        let stdout = String::from_utf8_lossy(&run_out.stdout).trim().to_string();
        let rust0_val: i128 = stdout
            .parse()
            .expect("Rust-0 driver stdout must parse as i128");
        assert_eq!(
            VmVal::Int(rust0_val),
            vm_run.value,
            "Rust-0 native execution and gift-vm must be bit-exact"
        );
    }
}

#[test]
fn cross_module_symbol_collision_rejected_deterministically() {
    let colliding_files = vec![
        SourceFile {
            path: "src/mod_a.gift".to_string(),
            content: "module mod_a; pub fn calc(x: Int) -> Int { x +? 1 }".to_string(),
        },
        SourceFile {
            path: "src/mod_b.gift".to_string(),
            content: "module mod_b; pub fn calc(x: Int) -> Int { x +? 2 }".to_string(),
        },
    ];

    let errs = compile_workspace_spine("collision_ws", &colliding_files)
        .expect_err("colliding top-level functions across modules must fail merge");
    assert!(
        errs.iter().any(|d| d.code == ERR_PKG_SYMBOL_COLLISION),
        "expected {ERR_PKG_SYMBOL_COLLISION}, got: {errs:?}"
    );
}

#[test]
fn three_module_workspace_design_passes_wall2_5000_dst_and_vm() {
    // Deliberately pass files out of topological order to prove deterministic DAG sorting.
    let files = vec![
        SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module app;

use types.SettlementMode;
use types.ClearingTicket;
use vault.ClearingVault;
use vault.clearing_fee;

pub fn main() -> Int {
    let t1 = ClearingTicket {
        principal: 150,
        mode: SettlementMode.Instant,
    };
    let t2 = ClearingTicket {
        principal: 250,
        mode: SettlementMode.Deferred,
    };
    let f1 = clearing_fee(t1);
    let f2 = clearing_fee(t2);
    f1 +? f2
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/vault.gift".to_string(),
            content: r#"
module vault;

use types.SettlementMode;
use types.ClearingTicket;

pub design ClearingVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Release(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec conserves buyer + escrow + seller;
}

pub fn clearing_fee(ticket: ClearingTicket) -> Int {
    let rate = match ticket.mode {
        SettlementMode.Instant => 4,
        SettlementMode.Deferred => 2,
    };
    ticket.principal *? rate
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/types.gift".to_string(),
            content: r#"
module types;

pub type SettlementMode = Instant | Deferred;

pub type ClearingTicket = {
    principal: Int,
    mode: SettlementMode,
};
"#
            .to_string(),
        },
    ];

    let compiled = compile_workspace_spine("clearing_ws_crate", &files)
        .expect("3-module clearing workspace must compile through all 6 stages");
    assert_eq!(compiled.merged_program.designs.len(), 1);
    assert_eq!(compiled.merged_program.designs[0].name, "ClearingVault");
    assert!(
        compiled.rust_artifact.lib_rs.contains("step_in_place"),
        "emitted Rust-0 workspace crate must contain `step_in_place` engine"
    );

    let report =
        verify_and_simulate_workspace_designs("clearing_ws_crate", &files, 100, 50, Some("main"))
            .expect("3-module workspace with 3-party ClearingVault must pass Wall 2, 5,000 DST steps, and gift-vm");

    assert_eq!(
        report.topo_order,
        vec!["types".to_string(), "vault".to_string(), "app".to_string(),]
    );
    assert_eq!(report.wall2_designs_verified, 1);
    assert_eq!(report.designs_simulated, 1);
    assert_eq!(report.seeds_per_design, 100);
    assert_eq!(report.total_transitions_executed, 5_000);
    assert!(report.all_invariants_held);
    // Expected arithmetic: (150 * 4) + (250 * 2) = 600 + 500 = 1100.
    assert_eq!(report.vm_entry_result, Some(VmVal::Int(1100)));
}

#[test]
fn multi_module_leaking_design_rejected_statically_with_wall2_before_dst() {
    let files = vec![
        SourceFile {
            path: "src/types.gift".to_string(),
            content: r#"
module types;

pub type LedgerTag = {
    id: Int,
};
"#
            .to_string(),
        },
        SourceFile {
            path: "src/vault.gift".to_string(),
            content: r#"
module vault;

use types.LedgerTag;

pub design LeakingVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt +? 1;
    }

    spec conserves buyer + escrow;
}

pub fn tag_id(t: LedgerTag) -> Int {
    t.id
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module app;

use types.LedgerTag;
use vault.LeakingVault;
use vault.tag_id;

pub fn main() -> Int {
    tag_id(LedgerTag { id: 7 })
}
"#
            .to_string(),
        },
    ];

    let errs =
        verify_and_simulate_workspace_designs("leaking_ws_crate", &files, 100, 50, Some("main"))
            .expect_err(
                "leaking design in vault.gift must be rejected statically before DST starts",
            );

    assert!(
        errs.iter().any(|d| d.code == ERR_E_VER_WALL2_REJECTED),
        "expected E-VER-WALL2-REJECTED diagnostic, got: {errs:?}"
    );
}

#[test]
fn duplicate_design_across_modules_rejected_with_proof_grade_diagnostic() {
    let files = vec![
        SourceFile {
            path: "src/vault_a.gift".to_string(),
            content: r#"
module vault_a;

pub design Vault {
    state a: Int = 100;
    state b: Int = 0;

    on Move(amt: Int) when a >= amt {
        a = a -? amt;
        b = b +? amt;
    }

    spec conserves a + b;
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/vault_b.gift".to_string(),
            content: r#"
module vault_b;

pub design Vault {
    state x: Int = 200;
    state y: Int = 0;

    on Shift(amt: Int) when x >= amt {
        x = x -? amt;
        y = y +? amt;
    }

    spec conserves x + y;
}
"#
            .to_string(),
        },
    ];

    let compile_errs = compile_workspace_spine("dup_design_ws", &files)
        .expect_err("duplicate design Vault across two modules must be rejected");
    let dup_diag = compile_errs
        .iter()
        .find(|d| d.code == ERR_MOD_DUPLICATE_DESIGN)
        .expect("expected E-MOD-DUPLICATE-DESIGN diagnostic");
    assert_eq!(dup_diag.stage, STAGE_1_2);
    assert!(!dup_diag.derivation.is_empty());
    assert!(!dup_diag.fix_hint.is_empty());
    let witness = dup_diag
        .witness
        .as_deref()
        .expect("E-MOD-DUPLICATE-DESIGN must include a counterexample witness");
    assert!(
        witness.contains("Vault") && witness.contains("vault_a") && witness.contains("vault_b"),
        "witness must identify duplicate design and both modules, got: {witness}"
    );

    let dst_errs = verify_and_simulate_workspace_designs("dup_design_ws", &files, 20, 25, None)
        .expect_err("verify_and_simulate_workspace_designs must reject duplicate designs");
    assert!(dst_errs.iter().any(|d| d.code == ERR_MOD_DUPLICATE_DESIGN));
}

#[test]
fn workspace_without_designs_succeeds_with_zero_dst_and_optional_vm_entry() {
    let files = vec![
        SourceFile {
            path: "src/math_lib.gift".to_string(),
            content: r#"
module math_lib;

pub fn add_two(x: Int) -> Int {
    x +? 2
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/entry.gift".to_string(),
            content: r#"
module entry;

use math_lib.add_two;

pub fn main() -> Int {
    add_two(40)
}
"#
            .to_string(),
        },
    ];

    let with_vm = verify_and_simulate_workspace_designs("pure_ws", &files, 25, 20, Some("main"))
        .expect("pure workspace without designs must succeed");
    assert_eq!(
        with_vm.topo_order,
        vec!["math_lib".to_string(), "entry".to_string()]
    );
    assert_eq!(with_vm.wall2_designs_verified, 0);
    assert_eq!(with_vm.designs_simulated, 0);
    assert_eq!(with_vm.seeds_per_design, 25);
    assert_eq!(with_vm.total_transitions_executed, 0);
    assert!(with_vm.all_invariants_held);
    assert_eq!(with_vm.vm_entry_result, Some(VmVal::Int(42)));

    let without_vm = verify_and_simulate_workspace_designs("pure_ws", &files, 25, 20, None)
        .expect("pure workspace without entry_fn must succeed");
    assert_eq!(without_vm.vm_entry_result, None);
    assert!(without_vm.all_invariants_held);
}

#[test]
fn cross_module_generic_records_and_functions_compile_and_execute_on_vm() {
    let files = vec![
        SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module app;

use generics;

pub fn main() -> Int {
    let p_ib = Pair<Int, Bool> { first: 42, second: true };
    let p_ii = Pair<Int, Int> { first: 15, second: 27 };
    let a = pick_first<Int, Bool>(p_ib);
    let b = pick_first<Int, Int>(p_ii);
    let c = id(42);
    let flag = id(true);
    if flag {
        a +? b +? c
    } else {
        0
    }
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/generics.gift".to_string(),
            content: r#"
module generics;

pub type Pair<A, B> = { first: A, second: B };

pub fn pick_first<A, B>(p: Pair<A, B>) -> A {
    p.first
}

pub fn id<T>(x: T) -> T {
    x
}
"#
            .to_string(),
        },
    ];

    let compiled = compile_cross_module_generic_workspace("cross_mod_gen_ws", &files)
        .expect("cross-module generic records and functions must compile cleanly");

    assert_eq!(
        compiled.topo_order,
        vec!["generics".to_string(), "app".to_string()]
    );

    let rec_names: BTreeSet<&str> = compiled
        .merged_program
        .records
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert!(rec_names.contains("PairMonoIntBool"));
    assert!(rec_names.contains("PairMonoIntInt"));
    assert!(
        !rec_names.contains("Pair"),
        "unused default fallback record `Pair` should be pruned, got: {rec_names:?}"
    );
    assert_eq!(
        compiled.merged_program.records.len(),
        rec_names.len(),
        "merged records must have zero duplicate names"
    );

    let fn_names: BTreeSet<&str> = compiled
        .merged_program
        .functions
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    assert!(fn_names.contains("pick_first_mono_int_bool"));
    assert!(fn_names.contains("pick_first_mono_int_int"));
    assert!(fn_names.contains("id_mono_int"));
    assert!(fn_names.contains("id_mono_bool"));
    assert!(fn_names.contains("main"));
    assert!(
        !fn_names.contains("pick_first") && !fn_names.contains("id"),
        "uncalled default fallback generic functions should be pruned, got: {fn_names:?}"
    );
    assert_eq!(
        compiled.merged_program.functions.len(),
        fn_names.len(),
        "merged functions must have zero duplicate names"
    );

    assert!(
        compiled
            .rust_artifact
            .lib_rs
            .contains("pub struct PairMonoIntBool")
    );
    assert!(
        compiled
            .rust_artifact
            .lib_rs
            .contains("pub struct PairMonoIntInt")
    );
    assert!(compiled.rust_artifact.lib_rs.contains("pub fn id_mono_int"));
    assert!(
        compiled
            .rust_artifact
            .lib_rs
            .contains("pub fn id_mono_bool")
    );

    let vm_run = run_workspace_on_vm(&files, "main")
        .expect("cross-module generic workspace must execute cleanly on gift-vm");
    // Expected: 42 + 15 + 42 = 99
    assert_eq!(vm_run.value, VmVal::Int(99));
}

#[test]
fn cross_module_generic_explicit_inferred_and_diamond_dedup_on_vm() {
    let files = vec![
        SourceFile {
            path: "src/lib_generics.gift".to_string(),
            content: r#"
module lib_generics;

pub type Pair<A, B> = { first: A, second: B };

pub fn pick_left<A, B>(a: A, _b: B) -> A {
    a
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/mod_b.gift".to_string(),
            content: r#"
module mod_b;

use lib_generics.Pair;
use lib_generics.pick_left;

pub fn from_b() -> Int {
    let p = Pair<Int, Bool> { first: 10, second: true };
    let v = pick_left<Int, Bool>(p.first, p.second);
    v +? 5
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/mod_c.gift".to_string(),
            content: r#"
module mod_c;

use lib_generics;

pub fn from_c() -> Int {
    let p = Pair<Int, Bool> { first: 20, second: false };
    pick_left(p.first, p.second)
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module app;

use mod_b.from_b;
use mod_c.from_c;

pub fn main() -> Int {
    from_b() +? from_c()
}
"#
            .to_string(),
        },
    ];

    // Verify standalone pre-linker helper injects generic templates into both mod_b and mod_c.
    let propagated = propagate_cross_module_generics(&files);
    let prop_b = propagated
        .iter()
        .find(|f| f.path == "src/mod_b.gift")
        .expect("mod_b present");
    let prop_c = propagated
        .iter()
        .find(|f| f.path == "src/mod_c.gift")
        .expect("mod_c present");
    assert!(prop_b.content.contains("pub fn pick_left<A, B>"));
    assert!(prop_c.content.contains("pub type Pair<A, B>"));

    // Both mod_b and mod_c instantiate Pair<Int, Bool> and pick_left<Int, Bool>;
    // workspace merge must deduplicate both without ERR_PKG_SYMBOL_COLLISION.
    let compiled = compile_workspace_spine("diamond_gen_ws", &files)
        .expect("diamond cross-module generic workspace must compile with deduplication");

    assert_eq!(
        compiled
            .merged_program
            .records
            .iter()
            .filter(|r| r.name == "PairMonoIntBool")
            .count(),
        1
    );
    assert_eq!(
        compiled
            .merged_program
            .functions
            .iter()
            .filter(|f| f.name == "pick_left_mono_int_bool")
            .count(),
        1
    );
    assert!(
        !compiled
            .merged_program
            .functions
            .iter()
            .any(|f| f.name == "pick_left"),
        "uncalled default `pick_left` fallback must be pruned"
    );

    let vm_run = run_workspace_on_vm(&files, "main")
        .expect("diamond cross-module generic workspace must execute on gift-vm");
    // Expected: (10 + 5) + 20 = 35
    assert_eq!(vm_run.value, VmVal::Int(35));
}

#[test]
#[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
fn cross_module_generic_workspace_vm_and_rust0_bit_exact_parity() {
    let files = vec![
        SourceFile {
            path: "src/generics.gift".to_string(),
            content: r#"
module generics;

pub type Pair<A, B> = { first: A, second: B };

pub fn pick_first<A, B>(p: Pair<A, B>) -> A {
    p.first
}

pub fn id<T>(x: T) -> T {
    x
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module app;

use generics;

pub fn main() -> Int {
    let p1 = Pair<Int, Bool> { first: 100, second: true };
    let p2 = Pair<Int, Int> { first: 23, second: 7 };
    let x = pick_first<Int, Bool>(p1);
    let y = pick_first<Int, Int>(p2);
    let z = id(19);
    if id(true) {
        x +? y +? z
    } else {
        0
    }
}
"#
            .to_string(),
        },
    ];

    let vm_run = run_workspace_on_vm(&files, "main")
        .expect("cross-module generic workspace must execute on gift-vm");
    // Expected: 100 + 23 + 19 = 142
    assert_eq!(vm_run.value, VmVal::Int(142));

    let compiled = compile_cross_module_generic_workspace("gen_parity_ws", &files)
        .expect("cross-module generic workspace must emit clean Rust-0 crate");

    if std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let tmp_dir =
            std::env::temp_dir().join(format!("gift_ws_gen_parity_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).expect("create temp generic parity dir");

        let lib_path = tmp_dir.join("lib.rs");
        let rlib_path = tmp_dir.join("libgen_parity_ws.rlib");
        let driver_path = tmp_dir.join("driver.rs");
        let bin_path = tmp_dir.join("driver_bin");

        std::fs::write(&lib_path, &compiled.rust_artifact.lib_rs)
            .expect("write emitted generic lib.rs");
        std::fs::write(
            &driver_path,
            r#"fn main() { println!("{}", gen_parity_ws::main()); }"#,
        )
        .expect("write generic parity driver");

        let lib_compile = std::process::Command::new("rustc")
            .args([
                "--edition",
                "2024",
                "--crate-type",
                "lib",
                "--crate-name",
                "gen_parity_ws",
                "-C",
                "opt-level=3",
                "-D",
                "warnings",
            ])
            .arg(&lib_path)
            .arg("-o")
            .arg(&rlib_path)
            .output()
            .expect("invoke rustc for emitted generic Rust-0 lib");

        let driver_compile = std::process::Command::new("rustc")
            .args(["--edition", "2024", "-C", "opt-level=3", "-D", "warnings"])
            .arg("--extern")
            .arg(format!("gen_parity_ws={}", rlib_path.display()))
            .arg(&driver_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("invoke rustc for generic parity driver");

        let run_out = if lib_compile.status.success() && driver_compile.status.success() {
            Some(
                std::process::Command::new(&bin_path)
                    .output()
                    .expect("execute compiled generic Rust-0 parity binary"),
            )
        } else {
            None
        };

        let _ = std::fs::remove_dir_all(&tmp_dir);

        assert!(
            lib_compile.status.success(),
            "emitted generic Rust-0 lib failed rustc -D warnings:
{}",
            String::from_utf8_lossy(&lib_compile.stderr)
        );
        assert!(
            driver_compile.status.success(),
            "generic parity driver failed rustc:
{}",
            String::from_utf8_lossy(&driver_compile.stderr)
        );
        let run_out = run_out.expect("generic parity binary output");
        assert!(
            run_out.status.success(),
            "generic parity binary exited non-zero: {}",
            String::from_utf8_lossy(&run_out.stderr)
        );
        let stdout = String::from_utf8_lossy(&run_out.stdout).trim().to_string();
        let rust0_val: i128 = stdout
            .parse()
            .expect("Rust-0 generic driver stdout must parse as i128");
        assert_eq!(
            VmVal::Int(rust0_val),
            vm_run.value,
            "cross-module generic Rust-0 native execution and gift-vm must be bit-exact"
        );
    }
}

#[test]
fn private_generic_function_not_propagated_across_modules() {
    let files = vec![
        SourceFile {
            path: "src/secret_gen.gift".to_string(),
            content: r#"
module secret_gen;

pub fn public_id<T>(x: T) -> T {
    x
}

fn secret_id<T>(x: T) -> T {
    x
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/client.gift".to_string(),
            content: r#"
module client;

use secret_gen.secret_id;

pub fn main() -> Int {
    secret_id(7)
}
"#
            .to_string(),
        },
    ];

    let errs = compile_cross_module_generic_workspace("priv_gen_ws", &files)
        .expect_err("importing a private generic function must still be rejected");
    assert!(
        errs.iter().any(|d| d.code == ERR_PKG_PRIVATE_ACCESS),
        "expected {ERR_PKG_PRIVATE_ACCESS}, got: {errs:?}"
    );
}
