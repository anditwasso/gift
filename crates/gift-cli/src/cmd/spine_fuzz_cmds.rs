// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
fn handle_spine(args: &[String]) -> ExitCode {
    if args.len() < 2 {
        write_stderr_line("USAGE: giftc spine <check|build|run> <file.gift> [--out <dir>]");
        return ExitCode::from(2);
    }
    let sub = args[0].as_str();
    let path = PathBuf::from(&args[1]);
    let src = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            write_stderr_line(&format!("error: failed to read `{}`: {e}", path.display()));
            return ExitCode::from(1);
        }
    };
    let file_name = path.display().to_string();
    match sub {
        "check" => match gift_v1_frontend::spine_driver::spine_check_source(&file_name, &src) {
            Ok(rep) => {
                let json = serde_json::to_string(&rep).unwrap_or_else(|_| "{}".to_string());
                match write_stdout_line(&json) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(c) => c,
                }
            }
            Err(diags) => {
                for d in diags {
                    write_stderr_line(&d.render_human());
                }
                ExitCode::from(1)
            }
        },
        "build" => match gift_v1_frontend::spine_driver::spine_build_source(
            "gift_spine_app",
            &file_name,
            &src,
        ) {
            Ok(out) => {
                let json = format!(
                    r#"{{"ok":true,"hot_path_zero_alloc":{},"clones_eliminated":{}}}"#,
                    out.rust_artifact.hot_path_zero_alloc, out.rust_artifact.clones_eliminated
                );
                match write_stdout_line(&json) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(c) => c,
                }
            }
            Err(diags) => {
                for d in diags {
                    write_stderr_line(&d.render_human());
                }
                ExitCode::from(1)
            }
        },
        "run" => match gift_v1_frontend::spine_driver::spine_run_source(&file_name, &src, "main") {
            Ok(run) => {
                let json = format!(
                    r#"{{"entry":"{}","value":"{:?}","fuel_used":{},"wcf_upper":{}}}"#,
                    run.entry_fn, run.value, run.fuel_used, run.wcf_upper
                );
                match write_stdout_line(&json) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(c) => c,
                }
            }
            Err(diags) => {
                for d in diags {
                    write_stderr_line(&d.render_human());
                }
                ExitCode::from(1)
            }
        },
        other => {
            write_stderr_line(&format!("error: unknown spine subcommand `{other}`"));
            ExitCode::from(2)
        }
    }
}

fn parse_u64_seed(raw: &str) -> Result<u64, String> {
    let cleaned = raw.replace('_', "");
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).map_err(|_| format!("error: invalid hex seed `{raw}`"))
    } else {
        cleaned
            .parse::<u64>()
            .map_err(|_| format!("error: invalid seed `{raw}`"))
    }
}

#[derive(serde::Serialize)]
struct FuzzMasterSuiteResult {
    suite: &'static str,
    total_cases: usize,
    panics_caught: usize,
    failures: usize,
}

#[derive(serde::Serialize)]
struct FuzzMasterSummary {
    ok: bool,
    mode: &'static str,
    seed: u64,
    suites_run: usize,
    total_cases: usize,
    total_panics_caught: usize,
    total_failures: usize,
    suites: Vec<FuzzMasterSuiteResult>,
}

fn run_fuzz_master(seed: u64, per_suite_cases: usize) -> (String, bool) {
    let comb =
        gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(seed, per_suite_cases);
    let ergo = gift_v1_frontend::combinatorial_fuzzer::run_ergonomic_combinatorial_oracle(
        seed.wrapping_add(1),
        per_suite_cases,
    );
    let generics = gift_v1_frontend::spine_generics_fuzzer::run_generics_combinatorial_oracle(
        seed.wrapping_add(2),
        per_suite_cases,
    );
    let nested_generics =
        gift_v1_frontend::spine_generics_fuzzer::run_nested_generics_and_records_oracle(
            seed.wrapping_add(3),
            per_suite_cases,
        );
    let ownership =
        gift_v1_frontend::spine_ownership_pattern_fuzzer::run_ownership_pattern_oracle(
            seed.wrapping_add(4),
            per_suite_cases,
        );
    let totality =
        gift_v1_frontend::spine_totality_loop_fuzzer::run_totality_loop_and_wcf_oracle(
            seed.wrapping_add(5),
            per_suite_cases,
        );
    let decimal = gift_v1_frontend::spine_decimal_duration_fuzzer::run_decimal_duration_oracle(
        seed.wrapping_add(6),
        per_suite_cases,
    );
    let collection = gift_v1_frontend::spine_collection_std_fuzzer::run_collection_std_oracle(
        seed.wrapping_add(7),
        per_suite_cases,
    );
    let security =
        gift_v1_frontend::spine_security_ifc_fuzzer::run_security_ifc_coherence_fuzzer(
            seed.wrapping_add(8),
            per_suite_cases,
        );
    let adversarial =
        gift_v1_frontend::adversarial_lexer_parser_fuzzer::run_adversarial_syntax_fuzzer(
            seed.wrapping_add(9),
            per_suite_cases,
        );
    let workspace = gift_v1_frontend::spine_workspace_fuzzer::run_workspace_combinatorial_oracle(
        seed.wrapping_add(10),
        per_suite_cases,
    );

    let suites = vec![
        FuzzMasterSuiteResult {
            suite: "combinatorial",
            total_cases: comb.total_cases,
            panics_caught: comb.panics_caught,
            failures: comb.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "ergonomic",
            total_cases: ergo.total_cases,
            panics_caught: ergo.panics_caught,
            failures: ergo.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "generics",
            total_cases: generics.total_cases,
            panics_caught: generics.panics_caught,
            failures: generics.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "nested_generics",
            total_cases: nested_generics.total_cases,
            panics_caught: nested_generics.panics_caught,
            failures: nested_generics.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "ownership_pattern",
            total_cases: ownership.total_cases,
            panics_caught: ownership.panics_caught,
            failures: ownership.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "totality_loop",
            total_cases: totality.oracle_report.total_cases,
            panics_caught: totality.oracle_report.panics_caught,
            failures: totality.oracle_report.failures.len() + totality.wcf_violations.len(),
        },
        FuzzMasterSuiteResult {
            suite: "decimal_duration",
            total_cases: decimal.total_cases,
            panics_caught: decimal.panics_caught,
            failures: decimal.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "collection_std",
            total_cases: collection.total_cases,
            panics_caught: collection.panics_caught,
            failures: collection.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "security_ifc",
            total_cases: security.total_cases,
            panics_caught: security.panics_caught,
            failures: security.failures.len(),
        },
        FuzzMasterSuiteResult {
            suite: "adversarial_syntax",
            total_cases: adversarial.total_cases,
            panics_caught: adversarial.panics_caught,
            failures: adversarial.failures.len() + adversarial.unexpected_accepts,
        },
        FuzzMasterSuiteResult {
            suite: "workspace",
            total_cases: workspace.total_workspaces,
            panics_caught: workspace.panics_caught,
            failures: workspace.failures.len(),
        },
    ];

    let total_cases: usize = suites.iter().map(|s| s.total_cases).sum();
    let total_panics_caught: usize = suites.iter().map(|s| s.panics_caught).sum();
    let total_failures: usize = suites.iter().map(|s| s.failures).sum();
    let ok = total_panics_caught == 0 && total_failures == 0;

    let summary = FuzzMasterSummary {
        ok,
        mode: "master",
        seed,
        suites_run: suites.len(),
        total_cases,
        total_panics_caught,
        total_failures,
        suites,
    };
    let json = serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string());
    (json, ok)
}

fn handle_fuzz(args: &[String]) -> ExitCode {
    let mut cases: usize = 100;
    let mut cases_explicit = false;
    let mut seed: u64 = 0x2026_1125;
    let mut ergonomic = false;
    let mut constitution = false;
    let mut master = false;
    let mut repro = false;
    let mut repro_seed: Option<u64> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc fuzz [--cases <N>] [--seed <S>] [--ergonomic] [--constitution] [--master] [--repro <S>]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            "--cases" if i + 1 < args.len() => {
                if let Ok(n) = args[i + 1].parse::<usize>() {
                    cases = n;
                    cases_explicit = true;
                }
                i += 2;
            }
            "--seed" if i + 1 < args.len() => {
                match parse_u64_seed(&args[i + 1]) {
                    Ok(s) => seed = s,
                    Err(msg) => {
                        write_stderr_line(&msg);
                        return ExitCode::from(2);
                    }
                }
                i += 2;
            }
            "--ergonomic" => {
                ergonomic = true;
                i += 1;
            }
            "--constitution" => {
                constitution = true;
                i += 1;
            }
            "--master" => {
                master = true;
                i += 1;
            }
            "--repro" => {
                repro = true;
                if let Some(next) = args.get(i + 1) {
                    if !next.starts_with('-') {
                        match parse_u64_seed(next) {
                            Ok(s) => repro_seed = Some(s),
                            Err(msg) => {
                                write_stderr_line(&msg);
                                return ExitCode::from(2);
                            }
                        }
                        i += 2;
                    } else {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }

    if master {
        let per_suite = if cases_explicit { cases } else { 20 };
        let (json, ok) = run_fuzz_master(seed, per_suite);
        let _ = write_stdout_line(&json);
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    if repro {
        let target_seed = repro_seed.unwrap_or(seed);
        let repro_cases = if cases_explicit { cases.max(1) } else { 1 };
        let corpus = gift_v1_frontend::combinatorial_fuzzer::generate_combinatorial_corpus(
            target_seed,
            repro_cases,
        );
        let rep =
            gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(target_seed, repro_cases);
        let ok = rep.panics_caught == 0 && rep.failures.is_empty();
        let first_case = corpus.first();
        let json = serde_json::json!({
            "ok": ok,
            "mode": "repro",
            "seed": target_seed,
            "total_cases": rep.total_cases,
            "valid_passed": rep.valid_passed,
            "invalid_rejected_with_diag": rep.invalid_rejected_with_diag,
            "panics_caught": rep.panics_caught,
            "failures": rep.failures.len(),
            "first_case_kind": first_case.map(|c| format!("{:?}", c.kind)),
            "first_case_expect_valid": first_case.map(|c| c.expect_valid),
            "first_case_entry": first_case.map(|c| c.expected_entry.as_str()),
            "first_case_source_bytes": first_case.map(|c| c.source.len()),
        });
        let _ = write_stdout_line(&json.to_string());
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    if constitution {
        let rep =
            gift_v1_frontend::diagnostic_mutation_suite::verify_all_65_diagnostic_codes_proof_grade();
        let json = serde_json::json!({
            "mode": "constitution",
            "total_catalog_codes": rep.total_catalog_codes,
            "verified_proof_grade_codes": rep.verified_proof_grade_codes,
            "prefixes_verified": rep.prefixes_verified.len(),
            "zero_jargon_violations": rep.zero_jargon_violations,
            "sarif_valid": rep.sarif_valid,
        });
        let _ = write_stdout_line(&json.to_string());
        return if rep.verified_proof_grade_codes == rep.total_catalog_codes
            && rep.zero_jargon_violations == 0
            && rep.sarif_valid
        {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    if ergonomic {
        let rep =
            gift_v1_frontend::combinatorial_fuzzer::run_ergonomic_combinatorial_oracle(seed, cases);
        let json = format!(
            r#"{{"mode":"ergonomic","total_cases":{},"valid_passed":{},"invalid_rejected_with_diag":{},"panics_caught":{},"failures":{}}}"#,
            rep.total_cases,
            rep.valid_passed,
            rep.invalid_rejected_with_diag,
            rep.panics_caught,
            rep.failures.len()
        );
        let _ = write_stdout_line(&json);
        return if rep.panics_caught == 0 && rep.failures.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    let rep = gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(seed, cases);
    let json = format!(
        r#"{{"total_cases":{},"valid_passed":{},"invalid_rejected_with_diag":{},"panics_caught":{},"failures":{}}}"#,
        rep.total_cases,
        rep.valid_passed,
        rep.invalid_rejected_with_diag,
        rep.panics_caught,
        rep.failures.len()
    );
    let _ = write_stdout_line(&json);
    if rep.panics_caught == 0 && rep.failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

// ============================================================================
// Phase D Subcommand 2: `giftc audit <file.gift> [--strict]`
// ============================================================================

const AUDIT_USAGE: &str = "USAGE: giftc audit <file.gift> [--strict]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct AuditArgs {
    file: PathBuf,
    strict: bool,
}

