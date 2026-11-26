// @spec(SPEC-M4)
//! Gate 61: Milestone 70 Remaining 7-Tail Zero-Remainder Closure & Production Blueprints E2E.
//!
//! Verifies end-to-end:
//! 1. All 3 real-world production blueprints under `examples/v1_0_production_blueprints/` compile
//!    through Stages 0-6, pass Wall 2 + DST + `gift-vm`, AND execute bit-for-bit identically
//!    on live `rustc --edition 2024 -C opt-level=3 -D warnings`.
//! 2. Top-level `handle Effect { fn op(...) }` + generic enum `type Outcome<T, E> = Ok | Err;`
//!    work end-to-end with live `rustc -O3 -D warnings` vs `gift-vm` bit-exact parity.
//! 3. Wire contract tamper-detection fuzzer (`GFTSPAN1`/`GFI1`/`GFC1`) achieves 100% detection
//!    (`false_accepts == 0`) across 150+ mutations.
//! 4. Flagship `03_effectful_audit_pipeline.gift` executes deterministically via `EffectHandlerTable`
//!    recording 3 `Audit.log` trace entries while preserving pure-VM `E-VM-EFFECTFUL-ENTRY` containment.

use std::process::Command;

use gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_run_source};
use gift_v1_frontend::spine_repro_determinism_verifier::run_wire_bundle_tamper_detection_fuzzer;
use gift_v1_frontend::spine_self_host_suite::verify_effectful_audit_pipeline_with_handler_table;
use gift_v1_frontend::vm_full_compiler::VmVal;

fn compile_and_run_live_rustc(lib_rs: &str, entry_call: &str, tag: &str) -> String {
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_gate61_{}_{}",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create temp dir");

    let rs_path = tmp_dir.join("main.rs");
    let bin_path = tmp_dir.join("main_bin");

    let stripped = lib_rs
        .lines()
        .filter(|l| !l.trim_start().starts_with("#![no_std]"))
        .collect::<Vec<_>>()
        .join("\n");
    let full_src = format!(
        "{stripped}\n\nfn main() {{\n    println!(\"{{}}\", {entry_call});\n}}\n"
    );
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

    let run = Command::new(&bin_path).output().expect("run compiled binary");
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
fn gate61_01_all_3_production_blueprints_pass_spine_dst_vm_and_live_rustc_parity() {
    let blueprints = [
        (
            "01_multi_currency_clearinghouse.gift",
            include_str!("../../../examples/v1_0_production_blueprints/01_multi_currency_clearinghouse.gift"),
            "bp01",
        ),
        (
            "02_rate_limited_api_gateway.gift",
            include_str!("../../../examples/v1_0_production_blueprints/02_rate_limited_api_gateway.gift"),
            "bp02",
        ),
        (
            "03_audited_ai_proposal_escrow.gift",
            include_str!("../../../examples/v1_0_production_blueprints/03_audited_ai_proposal_escrow.gift"),
            "bp03",
        ),
    ];

    for (file_name, src, tag) in blueprints {
        let build = spine_build_source(tag, file_name, src)
            .unwrap_or_else(|e| panic!("{file_name} must build cleanly through Stages 0-6A: {e:?}"));
        let vm_run = spine_run_source(file_name, src, "main")
            .unwrap_or_else(|e| panic!("{file_name} must execute main() on gift-vm: {e:?}"));
        let VmVal::Int(vm_int) = vm_run.value else {
            panic!("{file_name} main() must return VmVal::Int, got {:?}", vm_run.value);
        };
        assert_ne!(vm_int, 0, "{file_name} main() must return non-zero checksum");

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
    }
}

#[test]
fn gate61_02_top_level_handle_and_generic_enum_live_rustc_vs_vm_parity() {
    let src = r#"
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
    let build = spine_build_source("gate61_handle", "handle_gen.gift", src)
        .expect("top-level handle + generic enum must build cleanly");
    let vm_run = spine_run_source("handle_gen.gift", src, "entry")
        .expect("top-level handle + generic enum must execute on pure gift-vm");
    assert_eq!(vm_run.value, VmVal::Int(84));

    let live_out = compile_and_run_live_rustc(&build.rust_artifact.lib_rs, "entry()", "handle");
    assert_eq!(live_out, "84");
}

#[test]
fn gate61_03_wire_tamper_fuzzer_and_flagship03_effect_handler_table() {
    let tamper = run_wire_bundle_tamper_detection_fuzzer(0x61_70_54_41, 60)
        .expect("wire tamper fuzzer must run cleanly");
    assert!(tamper.corruptions_injected >= 150);
    assert_eq!(tamper.false_accepts, 0);
    assert_eq!(tamper.corruptions_detected, tamper.corruptions_injected);

    let (checksum, trace_len) = verify_effectful_audit_pipeline_with_handler_table()
        .expect("flagship 03 must execute deterministically with EffectHandlerTable");
    assert_eq!(trace_len, 3, "expected 3 Audit.log trace entries");
    assert!(checksum > 0, "expected positive deterministic checksum");
}
