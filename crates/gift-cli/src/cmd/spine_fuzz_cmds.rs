// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

use gift_v1_frontend::diagnostic_catalog_ssot::{ERR_E_IO_READ, ERR_E_IR_LEGACY_REQUIRES_FLAG};
const ERR_E_CLI_USAGE: &str = "E-CLI-USAGE";
const ERR_E_FUZZ_CONSTITUTION: &str = "E-FUZZ-CONSTITUTION";
const ERR_E_FUZZ_ERGONOMIC: &str = "E-FUZZ-ERGONOMIC";
const ERR_E_FUZZ_MASTER: &str = "E-FUZZ-MASTER";
const ERR_E_FUZZ_ORACLE: &str = "E-FUZZ-ORACLE";
const ERR_E_FUZZ_REPRO: &str = "E-FUZZ-REPRO";

fn emit_spine_fuzz_envelope<T: serde::Serialize>(
    command: &str,
    ok: bool,
    data: T,
    diagnostics: Vec<CliDiagnosticEntry>,
    exit_code: GiftExitCode,
) -> ExitCode {
    let rendered = if ok {
        wrap_json_envelope_ok(command, data)
    } else {
        wrap_json_envelope_err(command, data, diagnostics)
    };
    match rendered {
        Ok(text) => match write_stdout_line(&text) {
            Ok(()) => exit_code.to_exit_code(),
            Err(io_code) => io_code,
        },
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
        }
    }
}

fn handle_spine(args: &[String]) -> ExitCode {
    if args
        .first()
        .is_some_and(|a| a == "-h" || a == "--help")
    {
        return match write_stdout_line(
            "USAGE: giftc spine <check|build|run> <file.gift> [--out <dir>] [--allow-legacy-ir]",
        ) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        };
    }

    let (Some(sub), Some(file_arg)) = (args.first().map(String::as_str), args.get(1)) else {
        write_stderr_line(
            "USAGE: giftc spine <check|build|run> <file.gift> [--out <dir>] [--allow-legacy-ir]",
        );
        return GiftExitCode::UsageOrIo.to_exit_code();
    };
    let allow_legacy_ir = args.iter().skip(2).any(|a| a == "--allow-legacy-ir");

    let path = PathBuf::from(file_arg);
    let file_name = path.display().to_string();
    let src = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            let msg = format!("{ERR_E_IO_READ}: failed to read `{file_name}`: {e}");
            return emit_spine_fuzz_envelope(
                "spine",
                false,
                serde_json::json!({
                    "subcommand": sub,
                    "file": file_name,
                    "error": msg,
                }),
                vec![CliDiagnosticEntry::new(ERR_E_IO_READ, "error", msg)],
                GiftExitCode::UsageOrIo,
            );
        }
    };

    if let Err(msg) = guard_legacy_ir_mode(&src, allow_legacy_ir) {
        return emit_spine_fuzz_envelope(
            "spine",
            false,
            serde_json::json!({
                "subcommand": sub,
                "file": file_name,
                "error_code": ERR_E_IR_LEGACY_REQUIRES_FLAG,
                "error": msg,
            }),
            vec![CliDiagnosticEntry::new(
                ERR_E_IR_LEGACY_REQUIRES_FLAG,
                "error",
                msg,
            )],
            GiftExitCode::Failure,
        );
    }

    match sub {
        "check" => match gift_v1_frontend::spine_driver::spine_check_source(&file_name, &src) {
            Ok(rep) => emit_spine_fuzz_envelope(
                "spine check",
                true,
                &rep,
                Vec::new(),
                GiftExitCode::Ok,
            ),
            Err(diags) => {
                let diag_entries: Vec<CliDiagnosticEntry> = diags
                    .iter()
                    .map(|d| CliDiagnosticEntry::new(d.code.clone(), "error", d.render_human()))
                    .collect();
                emit_spine_fuzz_envelope(
                    "spine check",
                    false,
                    serde_json::json!({
                        "file": file_name,
                        "error_count": diag_entries.len(),
                    }),
                    diag_entries,
                    GiftExitCode::Failure,
                )
            }
        },
        "build" => match gift_v1_frontend::spine_driver::spine_build_source(
            "gift_spine_app",
            &file_name,
            &src,
        ) {
            Ok(out) => emit_spine_fuzz_envelope(
                "spine build",
                true,
                serde_json::json!({
                    "ok": true,
                    "hot_path_zero_alloc": out.rust_artifact.hot_path_zero_alloc,
                    "clones_eliminated": out.rust_artifact.clones_eliminated,
                }),
                Vec::new(),
                GiftExitCode::Ok,
            ),
            Err(diags) => {
                let diag_entries: Vec<CliDiagnosticEntry> = diags
                    .iter()
                    .map(|d| CliDiagnosticEntry::new(d.code.clone(), "error", d.render_human()))
                    .collect();
                emit_spine_fuzz_envelope(
                    "spine build",
                    false,
                    serde_json::json!({
                        "file": file_name,
                        "error_count": diag_entries.len(),
                    }),
                    diag_entries,
                    GiftExitCode::Failure,
                )
            }
        },
        "run" => match gift_v1_frontend::spine_driver::spine_run_source(&file_name, &src, "main") {
            Ok(run) => emit_spine_fuzz_envelope(
                "spine run",
                true,
                serde_json::json!({
                    "entry": run.entry_fn,
                    "value": format!("{:?}", run.value),
                    "fuel_used": run.fuel_used,
                    "wcf_upper": run.wcf_upper,
                }),
                Vec::new(),
                GiftExitCode::Ok,
            ),
            Err(diags) => {
                let diag_entries: Vec<CliDiagnosticEntry> = diags
                    .iter()
                    .map(|d| CliDiagnosticEntry::new(d.code.clone(), "error", d.render_human()))
                    .collect();
                emit_spine_fuzz_envelope(
                    "spine run",
                    false,
                    serde_json::json!({
                        "file": file_name,
                        "error_count": diag_entries.len(),
                    }),
                    diag_entries,
                    GiftExitCode::Failure,
                )
            }
        },
        other => {
            let msg = format!("error: unknown spine subcommand `{other}`");
            emit_spine_fuzz_envelope(
                "spine",
                false,
                serde_json::json!({
                    "subcommand": other,
                    "error": msg,
                }),
                vec![CliDiagnosticEntry::new(ERR_E_CLI_USAGE, "error", msg)],
                GiftExitCode::UsageOrIo,
            )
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

fn run_fuzz_master(seed: u64, per_suite_cases: usize) -> FuzzMasterSummary {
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

    FuzzMasterSummary {
        ok,
        mode: "master",
        seed,
        suites_run: suites.len(),
        total_cases,
        total_panics_caught,
        total_failures,
        suites,
    }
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
    let mut i = 0usize;
    while let Some(arg) = args.get(i) {
        match arg.as_str() {
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc fuzz [--cases <N>] [--seed <S>] [--ergonomic] [--constitution] [--master] [--repro <S>]",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            "--cases" => {
                if let Some(val) = args.get(i.saturating_add(1)) {
                    if let Ok(n) = val.parse::<usize>() {
                        cases = n;
                        cases_explicit = true;
                    }
                    i = i.saturating_add(2);
                } else {
                    i = i.saturating_add(1);
                }
            }
            "--seed" => {
                let Some(val) = args.get(i.saturating_add(1)) else {
                    let msg = "error: missing value after `--seed`".to_owned();
                    return emit_spine_fuzz_envelope(
                        "fuzz",
                        false,
                        serde_json::json!({ "error": msg }),
                        vec![CliDiagnosticEntry::new(ERR_E_CLI_USAGE, "error", msg)],
                        GiftExitCode::UsageOrIo,
                    );
                };
                match parse_u64_seed(val) {
                    Ok(s) => seed = s,
                    Err(msg) => {
                        return emit_spine_fuzz_envelope(
                            "fuzz",
                            false,
                            serde_json::json!({ "error": msg }),
                            vec![CliDiagnosticEntry::new(ERR_E_CLI_USAGE, "error", msg)],
                            GiftExitCode::UsageOrIo,
                        );
                    }
                }
                i = i.saturating_add(2);
            }
            "--ergonomic" => {
                ergonomic = true;
                i = i.saturating_add(1);
            }
            "--constitution" => {
                constitution = true;
                i = i.saturating_add(1);
            }
            "--master" => {
                master = true;
                i = i.saturating_add(1);
            }
            "--repro" => {
                repro = true;
                if let Some(next) = args.get(i.saturating_add(1)) {
                    if !next.starts_with('-') {
                        match parse_u64_seed(next) {
                            Ok(s) => repro_seed = Some(s),
                            Err(msg) => {
                                return emit_spine_fuzz_envelope(
                                    "fuzz",
                                    false,
                                    serde_json::json!({ "error": msg }),
                                    vec![CliDiagnosticEntry::new(ERR_E_CLI_USAGE, "error", msg)],
                                    GiftExitCode::UsageOrIo,
                                );
                            }
                        }
                        i = i.saturating_add(2);
                    } else {
                        i = i.saturating_add(1);
                    }
                } else {
                    i = i.saturating_add(1);
                }
            }
            _ => i = i.saturating_add(1),
        }
    }

    if master {
        let per_suite = if cases_explicit { cases } else { 20 };
        let summary = run_fuzz_master(seed, per_suite);
        let ok = summary.ok;
        let diagnostics = if ok {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                ERR_E_FUZZ_MASTER,
                "error",
                format!(
                    "master fuzzer reported {} panics and {} failures across {} suites",
                    summary.total_panics_caught, summary.total_failures, summary.suites_run
                ),
            )]
        };
        let exit_code = if ok {
            GiftExitCode::Ok
        } else {
            GiftExitCode::Failure
        };
        return emit_spine_fuzz_envelope("fuzz", ok, summary, diagnostics, exit_code);
    }

    if repro {
        let target_seed = repro_seed.unwrap_or(seed);
        let repro_cases = if cases_explicit { cases.max(1) } else { 1 };
        let corpus = gift_v1_frontend::combinatorial_fuzzer::generate_combinatorial_corpus(
            target_seed,
            repro_cases,
        );
        let rep = gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(
            target_seed,
            repro_cases,
        );
        let ok = rep.panics_caught == 0 && rep.failures.is_empty();
        let first_case = corpus.first();
        let payload = serde_json::json!({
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
        let diagnostics = if ok {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                ERR_E_FUZZ_REPRO,
                "error",
                format!(
                    "fuzz repro seed {target_seed} reported {} panics and {} failures",
                    rep.panics_caught,
                    rep.failures.len()
                ),
            )]
        };
        let exit_code = if ok {
            GiftExitCode::Ok
        } else {
            GiftExitCode::Failure
        };
        return emit_spine_fuzz_envelope("fuzz", ok, payload, diagnostics, exit_code);
    }

    if constitution {
        let rep =
            gift_v1_frontend::diagnostic_mutation_suite::verify_all_65_diagnostic_codes_proof_grade(
            );
        let ok = rep.verified_proof_grade_codes == rep.total_catalog_codes
            && rep.zero_jargon_violations == 0
            && rep.sarif_valid;
        let payload = serde_json::json!({
            "mode": "constitution",
            "total_catalog_codes": rep.total_catalog_codes,
            "verified_proof_grade_codes": rep.verified_proof_grade_codes,
            "prefixes_verified": rep.prefixes_verified.len(),
            "zero_jargon_violations": rep.zero_jargon_violations,
            "sarif_valid": rep.sarif_valid,
        });
        let diagnostics = if ok {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                ERR_E_FUZZ_CONSTITUTION,
                "error",
                format!(
                    "diagnostic constitution audit failed: verified {}/{}, jargon_violations={}, sarif_valid={}",
                    rep.verified_proof_grade_codes,
                    rep.total_catalog_codes,
                    rep.zero_jargon_violations,
                    rep.sarif_valid
                ),
            )]
        };
        let exit_code = if ok {
            GiftExitCode::Ok
        } else {
            GiftExitCode::Failure
        };
        return emit_spine_fuzz_envelope("fuzz", ok, payload, diagnostics, exit_code);
    }

    if ergonomic {
        let rep =
            gift_v1_frontend::combinatorial_fuzzer::run_ergonomic_combinatorial_oracle(seed, cases);
        let ok = rep.panics_caught == 0 && rep.failures.is_empty();
        let payload = serde_json::json!({
            "mode": "ergonomic",
            "total_cases": rep.total_cases,
            "valid_passed": rep.valid_passed,
            "invalid_rejected_with_diag": rep.invalid_rejected_with_diag,
            "panics_caught": rep.panics_caught,
            "failures": rep.failures.len(),
        });
        let diagnostics = if ok {
            Vec::new()
        } else {
            vec![CliDiagnosticEntry::new(
                ERR_E_FUZZ_ERGONOMIC,
                "error",
                format!(
                    "ergonomic fuzzer reported {} panics and {} failures",
                    rep.panics_caught,
                    rep.failures.len()
                ),
            )]
        };
        let exit_code = if ok {
            GiftExitCode::Ok
        } else {
            GiftExitCode::Failure
        };
        return emit_spine_fuzz_envelope("fuzz", ok, payload, diagnostics, exit_code);
    }

    let rep = gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle(seed, cases);
    let ok = rep.panics_caught == 0 && rep.failures.is_empty();
    let payload = serde_json::json!({
        "total_cases": rep.total_cases,
        "valid_passed": rep.valid_passed,
        "invalid_rejected_with_diag": rep.invalid_rejected_with_diag,
        "panics_caught": rep.panics_caught,
        "failures": rep.failures.len(),
    });
    let diagnostics = if ok {
        Vec::new()
    } else {
        vec![CliDiagnosticEntry::new(
            ERR_E_FUZZ_ORACLE,
            "error",
            format!(
                "combinatorial fuzzer reported {} panics and {} failures",
                rep.panics_caught,
                rep.failures.len()
            ),
        )]
    };
    let exit_code = if ok {
        GiftExitCode::Ok
    } else {
        GiftExitCode::Failure
    };
    emit_spine_fuzz_envelope("fuzz", ok, payload, diagnostics, exit_code)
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
