// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn make_temp_dir(tag: &str) -> PathBuf {
        let id = TEST_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "giftc_phase_d_cli_{tag}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn exit_eq(actual: ExitCode, expected: ExitCode) -> bool {
        format!("{actual:?}") == format!("{expected:?}")
    }

    const SAMPLE_VAULT_GIFT: &str = r#"
module phase_d.vault;

pub design Vault {
    state alice: Int = 1000;
    state bob: Int = 0;

    on Transfer(amt: Int) when alice >= amt {
        alice = alice -? amt;
        bob = bob +? amt;
    }

    spec must alice >= 0;
    spec must bob >= 0;
    spec conserves alice + bob;
}

pub fn main() -> Int {
    let base: Int = 40;
    base +? 2
}
"#;

    #[test]
    fn help_text_lists_phase_d_subcommands() {
        assert!(HELP_ALL_TEXT.contains("workspace <check|build|run>"));
        assert!(HELP_ALL_TEXT.contains("audit <file.gift> [--strict]"));
        assert!(HELP_ALL_TEXT.contains("multitarget <file.gift> [--out <dir>]"));
        assert!(HELP_ALL_TEXT.contains("dst <file.gift> [--seeds <N>] [--steps <M>]"));
        assert!(HELP_ALL_TEXT.contains("--ergonomic"));
        assert!(HELP_ALL_TEXT.contains("--constitution"));
    }

    #[test]
    fn parse_workspace_spine_args_and_dispatch() {
        let parsed = parse_workspace_spine_args(
            "run",
            &s(&["src/a.gift", "src/b.gift", "--entry", "compute", "--out", "out_dir"]),
        )
        .expect("parse workspace args")
        .expect("expected Some");
        assert_eq!(parsed.mode, "run");
        assert_eq!(
            parsed.inputs,
            vec![PathBuf::from("src/a.gift"), PathBuf::from("src/b.gift")]
        );
        assert_eq!(parsed.entry, "compute");
        assert_eq!(parsed.out_dir, Some(PathBuf::from("out_dir")));

        assert!(parse_workspace_spine_args("check", &s(&["--help"]))
            .expect("help ok")
            .is_none());
        assert!(parse_workspace_spine_args("check", &s(&[])).is_err());
        assert!(parse_workspace_spine_args("build", &s(&["--unknown"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["workspace", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["workspace", "check", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["workspace", "check"])),
            ExitCode::from(2)
        ));
    }

    #[test]
    fn workspace_spine_check_build_run_end_to_end() {
        let tmp = make_temp_dir("workspace");
        let math_path = tmp.join("b_math.gift");
        let app_path = tmp.join("a_app.gift");
        let out_dir = tmp.join("emitted_crate");

        std::fs::write(
            &math_path,
            "module ws_math;\npub fn double_it(x: Int) -> Int { x +? x }\n",
        )
        .expect("write ws_math.gift");
        std::fs::write(
            &app_path,
            "module ws_app;\nuse ws_math.double_it;\npub fn main() -> Int { double_it(21) }\n",
        )
        .expect("write ws_app.gift");

        let check_json = execute_workspace_spine(&WorkspaceSpineArgs {
            mode: "check".to_string(),
            inputs: vec![tmp.clone()],
            entry: "main".to_string(),
            out_dir: None,
        })
        .expect("workspace check ok");
        assert!(check_json.contains("\"topo_order\":[\"ws_math\",\"ws_app\"]"));
        assert!(check_json.contains("\"stages_passed\""));

        let build_json = execute_workspace_spine(&WorkspaceSpineArgs {
            mode: "build".to_string(),
            inputs: vec![tmp.clone()],
            entry: "main".to_string(),
            out_dir: Some(out_dir.clone()),
        })
        .expect("workspace build ok");
        assert!(build_json.contains("\"mode\":\"build\""));
        assert!(out_dir.join("Cargo.toml").is_file());
        assert!(out_dir.join("src").join("lib.rs").is_file());

        let run_json = execute_workspace_spine(&WorkspaceSpineArgs {
            mode: "run".to_string(),
            inputs: vec![app_path, math_path],
            entry: "main".to_string(),
            out_dir: None,
        })
        .expect("workspace run ok");
        assert!(run_json.contains("\"entry\":\"main\""));
        assert!(run_json.contains("42"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_audit_subcommand() {
        let parsed = parse_audit_args(&s(&["vault.gift", "--strict"]))
            .expect("parse audit")
            .expect("expected Some");
        assert_eq!(parsed.file, PathBuf::from("vault.gift"));
        assert!(parsed.strict);

        assert!(parse_audit_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_audit_args(&s(&[])).is_err());
        assert!(parse_audit_args(&s(&["--bogus"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["audit", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["audit"])), ExitCode::from(2)));

        let tmp = make_temp_dir("audit");
        let file = tmp.join("vault.gift");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (json, passed) = execute_audit(&AuditArgs {
            file: file.clone(),
            strict: true,
        })
        .expect("execute audit");
        assert!(passed, "expected 10000 bps strict audit pass: {json}");
        assert!(json.contains("\"quality_score_bps\":10000"));
        assert!(json.contains("\"forbid_unsafe_code\":true"));
        assert!(json.contains("\"repr_c_align_64\":true"));
        assert!(json.contains("\"proof_erasure\""));

        assert!(exit_eq(
            dispatch(&s(&["audit", file.to_str().unwrap(), "--strict"])),
            ExitCode::SUCCESS
        ));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_multitarget_subcommand() {
        let parsed = parse_multitarget_args(&s(&["vault.gift", "--out", "dist"]))
            .expect("parse multitarget")
            .expect("expected Some");
        assert_eq!(parsed.file, PathBuf::from("vault.gift"));
        assert_eq!(parsed.out_dir, Some(PathBuf::from("dist")));

        assert!(parse_multitarget_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_multitarget_args(&s(&[])).is_err());
        assert!(parse_multitarget_args(&s(&["vault.gift", "--out"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["multitarget", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["multitarget"])), ExitCode::from(2)));

        let tmp = make_temp_dir("multitarget");
        let file = tmp.join("vault.gift");
        let out_dir = tmp.join("mt_out");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let json = execute_multitarget(&MultitargetArgs {
            file: file.clone(),
            out_dir: Some(out_dir.clone()),
        })
        .expect("execute multitarget");
        assert!(json.contains("\"wasm32_wasip2_has_world\":true"));
        assert!(json.contains("\"ptr4_within_16kib_budget\":true"));
        assert!(out_dir.join("vault.wit").is_file());
        assert!(out_dir.join("wasm_policy.json").is_file());
        assert!(out_dir.join("no_std.rs").is_file());
        assert!(out_dir.join("openapi.json").is_file());
        assert!(out_dir.join("vault.proto").is_file());
        assert!(out_dir.join("vault.d.ts").is_file());
        assert!(out_dir.join("vault.pyi").is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_dst_subcommand() {
        let parsed = parse_dst_args(&s(&["vault.gift", "--seeds", "8", "--steps", "16"]))
            .expect("parse dst")
            .expect("expected Some");
        assert_eq!(parsed.file, PathBuf::from("vault.gift"));
        assert_eq!(parsed.seeds, 8);
        assert_eq!(parsed.steps, 16);

        assert!(parse_dst_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_dst_args(&s(&[])).is_err());
        assert!(parse_dst_args(&s(&["vault.gift", "--seeds", "abc"])).is_err());
        assert!(parse_dst_args(&s(&["vault.gift", "--steps", "xyz"])).is_err());

        assert!(exit_eq(dispatch(&s(&["dst", "--help"])), ExitCode::SUCCESS));
        assert!(exit_eq(dispatch(&s(&["dst"])), ExitCode::from(2)));

        let tmp = make_temp_dir("dst");
        let file = tmp.join("vault.gift");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (json, held) = execute_dst(&DstArgs {
            file: file.clone(),
            seeds: 4,
            steps: 10,
        })
        .expect("execute dst");
        assert!(held, "expected all DST invariants to hold: {json}");
        assert!(json.contains("\"wall2_static_proof_count\":1"));
        assert!(json.contains("\"total_transitions_executed\":40"));

        assert!(exit_eq(
            dispatch(&s(&[
                "dst",
                file.to_str().unwrap(),
                "--seeds",
                "4",
                "--steps",
                "10"
            ])),
            ExitCode::SUCCESS
        ));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fuzz_help_and_constitution_dispatch() {
        assert!(exit_eq(
            dispatch(&s(&["fuzz", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["fuzz", "--constitution"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn help_text_lists_phase_d_plus_plus_subcommands() {
        assert!(HELP_ALL_TEXT.contains("hygiene <dir_or_files...> [--entry <fn>] [--out <dir>]"));
        assert!(HELP_ALL_TEXT.contains("self-host"));
    }

    #[test]
    fn parse_and_dispatch_hygiene_subcommand() {
        let parsed = parse_hygiene_args(&s(&[
            "src/a.gift",
            "src/b.gift",
            "--entry",
            "compute",
            "--out",
            "out_dir",
        ]))
        .expect("parse hygiene")
        .expect("expected Some");
        assert_eq!(
            parsed.inputs,
            vec![PathBuf::from("src/a.gift"), PathBuf::from("src/b.gift")]
        );
        assert_eq!(parsed.entry, "compute");
        assert_eq!(parsed.out_dir, Some(PathBuf::from("out_dir")));

        let default_parsed = parse_hygiene_args(&s(&["src/a.gift"]))
            .expect("parse hygiene defaults")
            .expect("expected Some");
        assert_eq!(default_parsed.entry, "main");
        assert_eq!(default_parsed.out_dir, None);

        assert!(parse_hygiene_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_hygiene_args(&s(&[])).is_err());
        assert!(parse_hygiene_args(&s(&["src/a.gift", "--entry"])).is_err());
        assert!(parse_hygiene_args(&s(&["src/a.gift", "--out"])).is_err());
        assert!(parse_hygiene_args(&s(&["--bogus"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["hygiene", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["hygiene"])), ExitCode::from(2)));

        let tmp = make_temp_dir("hygiene");
        let src_dir = tmp.join("ws_src");
        let out_dir = tmp.join("hygienic_out");
        std::fs::create_dir_all(&src_dir).expect("create ws_src");

        std::fs::write(
            src_dir.join("types_lib.gift"),
            r#"
module types_lib;

pub type Tier = Basic | Pro;

pub type LegacyStatus = Archived | Purged;

pub type Invoice = {
    amount: Int,
    tier: Tier,
};

pub type DeadAuditLog = {
    code: Int,
};
"#,
        )
        .expect("write types_lib.gift");

        std::fs::write(
            src_dir.join("math_lib.gift"),
            r#"
module math_lib;

use types_lib.Invoice;
use types_lib.Tier;

fn tier_rate(tier: Tier) -> Int {
    match tier {
        Tier.Basic => 2,
        Tier.Pro => 5,
    }
}

pub fn compute_fee(inv: Invoice) -> Int {
    let rate = tier_rate(inv.tier);
    inv.amount *? rate
}

fn unused_helper(x: Int) -> Int {
    x +? 1
}
"#,
        )
        .expect("write math_lib.gift");

        std::fs::write(
            src_dir.join("app_bin.gift"),
            r#"
module app_bin;

use types_lib.Invoice;
use types_lib.Tier;
use math_lib.compute_fee;

pub fn main() -> Int {
    let scratch = 42;
    let inv = Invoice {
        amount: 100,
        tier: Tier.Pro,
    };
    compute_fee(inv)
}
"#,
        )
        .expect("write app_bin.gift");

        let json = execute_hygiene(&HygieneArgs {
            inputs: vec![src_dir.clone()],
            entry: "main".to_string(),
            out_dir: Some(out_dir.clone()),
        })
        .expect("execute hygiene");

        assert!(json.contains("\"ok\":true"), "json: {json}");
        assert!(json.contains("\"entry_fn\":\"main\""), "json: {json}");
        assert!(
            json.contains("\"reachable_functions\":[\"compute_fee\",\"main\",\"tier_rate\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"pruned_dead_functions\":[\"unused_helper\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"pruned_dead_records\":[\"DeadAuditLog\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"pruned_dead_enums\":[\"LegacyStatus\"]"),
            "json: {json}"
        );
        assert!(
            json.contains("\"unused_locals_prefixed\":1"),
            "json: {json}"
        );
        assert!(
            json.contains("\"zero_allow_attributes_verified\":true"),
            "json: {json}"
        );

        let cargo_path = out_dir.join("Cargo.toml");
        let lib_path = out_dir.join("src").join("lib.rs");
        assert!(cargo_path.is_file());
        assert!(lib_path.is_file());
        let lib_rs = std::fs::read_to_string(&lib_path).expect("read emitted lib.rs");
        assert!(lib_rs.trim_start().starts_with("#![forbid(unsafe_code)]"));
        assert!(!lib_rs.contains("#[allow("));
        assert!(!lib_rs.contains("#![allow("));
        assert!(!lib_rs.contains("unused_helper"));
        assert!(!lib_rs.contains("DeadAuditLog"));
        assert!(!lib_rs.contains("LegacyStatus"));
        assert!(lib_rs.contains("_scratch"));

        assert!(exit_eq(
            dispatch(&s(&[
                "hygiene",
                src_dir.to_str().unwrap(),
                "--entry",
                "main"
            ])),
            ExitCode::SUCCESS
        ));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_and_dispatch_self_host_subcommand() {
        assert!(exit_eq(
            dispatch(&s(&["self-host", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["self-host", "--unknown"])),
            ExitCode::from(2)
        ));

        let (json, passed) = execute_self_host().expect("execute self-host");
        assert!(passed, "expected flagship self-host suite to pass: {json}");
        assert!(json.contains("\"ok\":true"), "json: {json}");
        assert!(
            json.contains("\"positive_programs_verified\":4"),
            "json: {json}"
        );
        assert!(
            json.contains("\"negative_blocks_rejected\":5"),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"01_settlement_engine.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"02_verified_escrow_design.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"03_effectful_audit_pipeline.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"file_name\":\"ergonomic_pipeline_showcase.gift\""),
            "json: {json}"
        );
        assert!(
            json.contains("\"quality_score_bps\":10000"),
            "json: {json}"
        );
        assert!(json.contains("\"vm_result\":3970"), "json: {json}");
        assert!(json.contains("\"vm_result\":10000"), "json: {json}");
        assert!(json.contains("\"vm_result\":null"), "json: {json}");
        assert!(json.contains("\"vm_result\":465"), "json: {json}");
        assert!(
            json.contains("\"wall2_designs_verified\":1"),
            "json: {json}"
        );
        assert!(
            json.contains("\"dst_transitions_verified\":5000"),
            "json: {json}"
        );
        assert!(
            json.contains("\"wire_bundle_roundtrip_ok\":true"),
            "json: {json}"
        );

        assert!(exit_eq(
            dispatch(&s(&["self-host"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn help_text_lists_phase_d_plus_plus_plus_subcommands() {
        assert!(HELP_ALL_TEXT.contains("perf [--iterations <N>]"));
        assert!(HELP_ALL_TEXT.contains("nostd-check <file_or_dir...>"));
    }

    #[test]
    fn parse_and_dispatch_perf_subcommand() {
        let default_parsed = parse_perf_args(&s(&[]))
            .expect("parse default perf")
            .expect("expected Some");
        assert_eq!(default_parsed.iterations, 1_000_000);

        let custom_parsed = parse_perf_args(&s(&["--iterations", "10000"]))
            .expect("parse custom perf")
            .expect("expected Some");
        assert_eq!(custom_parsed.iterations, 10_000);

        assert!(parse_perf_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_perf_args(&s(&["--iterations"])).is_err());
        assert!(parse_perf_args(&s(&["--iterations", "abc"])).is_err());
        assert!(parse_perf_args(&s(&["--bogus"])).is_err());
        assert!(parse_perf_args(&s(&["extra"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["perf", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["perf", "--unknown"])),
            ExitCode::from(2)
        ));

        let (json, passed) = execute_perf(&PerfArgs { iterations: 10_000 })
            .expect("execute perf with 10000 iterations");
        assert!(passed, "expected live perf benchmark to pass: {json}");
        assert!(json.contains("\"ok\":true"), "json: {json}");
        assert!(json.contains("\"iterations_executed\":10000"), "json: {json}");
        assert!(json.contains("\"elapsed_micros\":"), "json: {json}");
        assert!(
            json.contains(&format!(
                "\"state_align_bytes\":{}",
                core::mem::align_of::<i128>()
            )),
            "json: {json}"
        );
        assert!(json.contains("\"state_size_bytes\":"), "json: {json}");
        assert!(
            json.contains("\"hot_path_heap_allocations\":0"),
            "json: {json}"
        );
        assert!(
            json.contains("\"initial_conserved_total\":1000000000"),
            "json: {json}"
        );
        assert!(
            json.contains("\"final_conserved_total\":1000000000"),
            "json: {json}"
        );
        assert!(
            json.contains("\"conservation_held_bit_exact\":true"),
            "json: {json}"
        );
        assert!(
            json.contains("\"rustc_zero_warnings\":true"),
            "json: {json}"
        );

        assert!(exit_eq(
            dispatch(&s(&["perf", "--iterations", "10000"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn parse_and_dispatch_nostd_check_subcommand() {
        let single_parsed = parse_nostd_check_args(&s(&["vault.gift"]))
            .expect("parse single nostd-check")
            .expect("expected Some");
        assert_eq!(single_parsed.inputs, vec![PathBuf::from("vault.gift")]);

        let multi_parsed = parse_nostd_check_args(&s(&["src/a.gift", "src/b.gift"]))
            .expect("parse multi nostd-check")
            .expect("expected Some");
        assert_eq!(
            multi_parsed.inputs,
            vec![PathBuf::from("src/a.gift"), PathBuf::from("src/b.gift")]
        );

        assert!(parse_nostd_check_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_nostd_check_args(&s(&[])).is_err());
        assert!(parse_nostd_check_args(&s(&["--bogus"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["nostd-check", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(dispatch(&s(&["nostd-check"])), ExitCode::from(2)));

        let tmp = make_temp_dir("nostd_check");
        let single_file = tmp.join("vault.gift");
        std::fs::write(&single_file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (single_json, single_passed) = execute_nostd_check(&NostdCheckArgs {
            inputs: vec![single_file.clone()],
        })
        .expect("execute single-file nostd-check");
        assert!(
            single_passed,
            "expected single-file nostd-check to pass: {single_json}"
        );
        assert!(single_json.contains("\"ok\":true"), "json: {single_json}");
        assert!(
            single_json.contains("\"project_name\":\"gift_nostd_check\""),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"rust0_lib_compiled_clean\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"nostd_lib_compiled_clean\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"forbid_unsafe_verified\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"nostd_attribute_verified\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"max_stack_bytes_ptr4\":"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"within_16kib_stack_budget\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"diagnostics\":[]"),
            "json: {single_json}"
        );

        assert!(exit_eq(
            dispatch(&s(&["nostd-check", single_file.to_str().unwrap()])),
            ExitCode::SUCCESS
        ));

        let ws_dir = tmp.join("ws_nostd");
        std::fs::create_dir_all(&ws_dir).expect("create ws_nostd dir");
        std::fs::write(
            ws_dir.join("math.gift"),
            "module demo.math;
pub fn add_bonus(a: Int, b: Int) -> Int {
    a +? b
}
",
        )
        .expect("write math.gift");
        std::fs::write(
            ws_dir.join("vault.gift"),
            r#"module demo.vault;
design Vault {
    state from_bal: Int = 100;
    state to_bal: Int = 0;
    on Transfer(amt: Int) when from_bal >= amt {
        from_bal = from_bal -? amt;
        to_bal = to_bal +? amt;
    }
    spec conserves from_bal + to_bal;
}
"#,
        )
        .expect("write ws vault.gift");

        let (ws_json, ws_passed) = execute_nostd_check(&NostdCheckArgs {
            inputs: vec![ws_dir.clone()],
        })
        .expect("execute workspace nostd-check");
        assert!(ws_passed, "expected workspace nostd-check to pass: {ws_json}");
        assert!(ws_json.contains("\"ok\":true"), "json: {ws_json}");
        assert!(
            ws_json.contains("\"project_name\":\"gift_nostd_ws\""),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"rust0_lib_compiled_clean\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"nostd_lib_compiled_clean\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"forbid_unsafe_verified\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"nostd_attribute_verified\":true"),
            "json: {ws_json}"
        );
        assert!(
            ws_json.contains("\"within_16kib_stack_budget\":true"),
            "json: {ws_json}"
        );
        assert!(ws_json.contains("\"diagnostics\":[]"), "json: {ws_json}");

        assert!(exit_eq(
            dispatch(&s(&["nostd-check", ws_dir.to_str().unwrap()])),
            ExitCode::SUCCESS
        ));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn help_text_lists_phase_omega_subcommands() {
        assert!(HELP_ALL_TEXT.contains("cross-crate [<file.gift> | --batch <N>] [--entry <fn>]"));
        assert!(HELP_ALL_TEXT.contains("--master"));
        assert!(HELP_ALL_TEXT.contains("--repro"));
    }

    #[test]
    fn parse_and_dispatch_cross_crate_batch_and_single_file() {
        let default_parsed = parse_cross_crate_args(&s(&[]))
            .expect("parse default cross-crate")
            .expect("expected Some");
        assert_eq!(default_parsed.mode, CrossCrateMode::Batch(5));
        assert_eq!(default_parsed.entry, "main");

        let batch_parsed = parse_cross_crate_args(&s(&["--batch", "3"]))
            .expect("parse batch cross-crate")
            .expect("expected Some");
        assert_eq!(batch_parsed.mode, CrossCrateMode::Batch(3));
        assert_eq!(batch_parsed.entry, "main");

        let single_parsed =
            parse_cross_crate_args(&s(&["vault.gift", "--entry", "settle_total"]))
                .expect("parse single-file cross-crate")
                .expect("expected Some");
        assert_eq!(
            single_parsed.mode,
            CrossCrateMode::SingleFile(PathBuf::from("vault.gift"))
        );
        assert_eq!(single_parsed.entry, "settle_total");

        assert!(parse_cross_crate_args(&s(&["--help"])).expect("help").is_none());
        assert!(parse_cross_crate_args(&s(&["vault.gift", "--batch", "3"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--batch"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--batch", "abc"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--entry"])).is_err());
        assert!(parse_cross_crate_args(&s(&["--bogus"])).is_err());
        assert!(parse_cross_crate_args(&s(&["a.gift", "b.gift"])).is_err());

        assert!(exit_eq(
            dispatch(&s(&["cross-crate", "--help"])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["cross-crate", "--unknown"])),
            ExitCode::from(2)
        ));

        let (batch_json, batch_passed) = execute_cross_crate(&CrossCrateArgs {
            mode: CrossCrateMode::Batch(3),
            entry: "main".to_string(),
        })
        .expect("execute cross-crate --batch 3");
        assert!(
            batch_passed,
            "expected cross-crate batch 3 to pass: {batch_json}"
        );
        assert!(batch_json.contains("\"ok\":true"), "json: {batch_json}");
        assert!(
            batch_json.contains("\"cases_verified\":3"),
            "json: {batch_json}"
        );
        assert!(
            batch_json.contains("\"all_three_engine_bit_exact\":true"),
            "json: {batch_json}"
        );
        assert!(
            batch_json.contains("\"total_wall2_kernel_proofs\":3"),
            "json: {batch_json}"
        );
        assert!(batch_json.contains("\"receipts\":["), "json: {batch_json}");

        assert!(exit_eq(
            dispatch(&s(&["cross-crate", "--batch", "3"])),
            ExitCode::SUCCESS
        ));

        let tmp = make_temp_dir("cross_crate");
        let file = tmp.join("vault.gift");
        std::fs::write(&file, SAMPLE_VAULT_GIFT).expect("write vault.gift");

        let (single_json, single_passed) = execute_cross_crate(&CrossCrateArgs {
            mode: CrossCrateMode::SingleFile(file.clone()),
            entry: "main".to_string(),
        })
        .expect("execute single-file cross-crate");
        assert!(
            single_passed,
            "expected single-file cross-crate to pass: {single_json}"
        );
        assert!(single_json.contains("\"ok\":true"), "json: {single_json}");
        assert!(
            single_json.contains("\"three_engine_bit_exact\":true"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"gift_vm_crate_value\":42"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"spine_vm_value\":42"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"native_rustc_value\":42"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"wall2_kernel_proofs_verified\":1"),
            "json: {single_json}"
        );
        assert!(
            single_json.contains("\"gfc1_wire_envelope_verified\":true"),
            "json: {single_json}"
        );

        assert!(exit_eq(
            dispatch(&s(&[
                "cross-crate",
                file.to_str().unwrap(),
                "--entry",
                "main"
            ])),
            ExitCode::SUCCESS
        ));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fuzz_master_and_repro_dispatch() {
        assert_eq!(parse_u64_seed("42").expect("decimal seed"), 42);
        assert_eq!(
            parse_u64_seed("0xD68_CC01").expect("hex seed"),
            0xD68_CC01
        );
        assert!(parse_u64_seed("not_a_seed").is_err());

        let master_summary = run_fuzz_master(0xD68_CC01, 2);
        let master_json = serde_json::to_string(&master_summary).expect("serialize FuzzMasterSummary");
        assert!(master_summary.ok, "expected fuzz --master to pass: {master_json}");
        assert_eq!(master_summary.mode, "master");
        assert_eq!(master_summary.suites_run, 11);

        assert!(exit_eq(
            dispatch(&s(&[
                "fuzz",
                "--master",
                "--cases",
                "2",
                "--seed",
                "0xD68_CC01"
            ])),
            ExitCode::SUCCESS
        ));
        assert!(exit_eq(
            dispatch(&s(&["fuzz", "--repro", "0x2026_1125"])),
            ExitCode::SUCCESS
        ));
    }

    #[test]
    fn parse_and_dispatch_unified_cli_without_omega_split_end_to_end() {
        // Retire `giftc omega` split command (unknown command exit 2);
        // `giftc pareto` requires `<file.gift>` or `--self-test` (missing arg exits 2).
        assert_eq!(dispatch(&s(&["omega", "pareto"])), ExitCode::from(2));
        assert_eq!(dispatch(&s(&["pareto"])), ExitCode::from(2));
        assert_eq!(
            dispatch(&s(&["pareto", "--self-test"])),
            ExitCode::SUCCESS
        );

        // Directory name must be unique: a fixed name collides across parallel or repeated runs, causing flaky `build --out` failures.
        let dir = std::env::temp_dir().join(format!(
            "giftc_unified_cli_e2e_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("vault.gift");
        std::fs::write(
            &f,
            "unit Vault {\n    buyer: Int = 100,\n    seller: Int = 0,\n}\n\nfn main() -> Int {\n    42\n}\n",
        )
        .expect("write unified gift file");
        let fp = f.to_string_lossy().to_string();
        let build_out = dir.join("built_crate");
        // All four commands dispatch by surface: this fixture uses the v1.0-unified surface (`Name { field = ... }`),
        // so `check`, `build`, `run`, `fmt`, and `test` are served by the unified pipeline and must all succeed.
        // This test verifies the dispatch boundary so active surfaces route cleanly without misdetection.
        assert_eq!(dispatch(&s(&["check", &fp])), ExitCode::SUCCESS);
        assert_eq!(
            dispatch(&s(&["build", &fp, "--out", build_out.to_str().unwrap()])),
            ExitCode::SUCCESS
        );
        assert_eq!(dispatch(&s(&["run", &fp])), ExitCode::SUCCESS);
        assert_eq!(dispatch(&s(&["fmt", &fp])), ExitCode::SUCCESS);
        assert_eq!(dispatch(&s(&["test", &fp, "--seeds", "8"])), ExitCode::SUCCESS);

        let rgba = dir.join("rgba.gift");
        std::fs::write(
            &rgba,
            "RGBA:\n  r = 255\n  g = 128\n  b = 64\n  a = 255\n  always 0 <= r && r < 256\n  always 0 <= g && g < 256\n  always 0 <= b && b < 256\n  always 0 <= a && a < 256\n",
        )
        .expect("write rgba file");
        let rp = rgba.to_string_lossy().to_string();
        assert_eq!(dispatch(&s(&["bitwidth", &rp])), ExitCode::SUCCESS);

        // Legacy 30-keyword surface must be rejected unconditionally (ADR-068)
        let leg = dir.join("legacy.gift");
        std::fs::write(&leg, "module legacy;\npub fn main() -> Int { return 7; }\n").unwrap();
        let lp = leg.to_string_lossy().to_string();
        assert_eq!(dispatch(&s(&["check", &lp])), ExitCode::FAILURE);
        // `--legacy-ir` has been removed: the flag itself must be rejected as an unknown option (exit code 2, not 1).
        assert_eq!(dispatch(&s(&["check", &lp, "--legacy-ir"])), ExitCode::from(2));
        // The other three commands must also reject legacy sources.
        assert_eq!(dispatch(&s(&["run", &lp])), ExitCode::FAILURE);
        assert_eq!(dispatch(&s(&["build", &lp])), ExitCode::FAILURE);
        assert_eq!(dispatch(&s(&["fmt", &lp])), ExitCode::FAILURE);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_tier_help_separates_everyday_commands_from_help_all() {
        for verb in [
            "new <name>",
            "init [",
            "check <file.gift>",
            "run <file.gift>",
            "build <file.gift>",
            "test <file.gift>",
            "watch [<dir>]",
            "repl [",
            "debug [",
            "fmt <file.gift>",
            "doc <file.gift>",
            "lsp",
            "pkg <subcommand>",
            "ops <subcommand>",
            "graph <subcommand>",
            "dev <subcommand>",
            "Run 'giftc --help-all' to see all 58 subcommands & legacy aliases.",
        ] {
            assert!(HELP_TEXT.contains(verb), "HELP_TEXT missing `{verb}`");
        }
        assert!(!HELP_TEXT.contains("nostd-check"));
        assert!(!HELP_TEXT.contains("holes-triage"));
        assert!(HELP_ALL_TEXT.contains("nostd-check"));
        assert!(HELP_ALL_TEXT.contains("holes-triage"));
        assert!(exit_eq(dispatch(&s(&["--help"])), ExitCode::SUCCESS));
        assert!(exit_eq(dispatch(&s(&["--help-all"])), ExitCode::SUCCESS));
    }
}
