// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
fn handle_check(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut json = false;
    let mut deep = false;
    let mut sarif = false;
    let mut llm_compact = false;
    let mut p1_pipeline = false;

    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--deep" => deep = true,
            "--llm-compact" => llm_compact = true,
            "--p1" => p1_pipeline = true,
            "--sarif" => {
                deep = true;
                sarif = true;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc check <file.gift> [--json]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc check`"));
                return ExitCode::from(2);
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return ExitCode::from(2);
                }
                path = Some(PathBuf::from(s));
            }
        }
    }

    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc check`");
        return ExitCode::from(2);
    };

    if p1_pipeline {
        let source = match std::fs::read_to_string(&file_path) {
            Ok(s) => s,
            Err(e) => {
                write_stderr_line(&format!(
                    "error: failed to read `{}`: {e}",
                    file_path.display()
                ));
                return ExitCode::FAILURE;
            }
        };
        return match cmd_p1_pipeline_check(&source) {
            Ok(output) => match write_stdout_line(&output) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            },
            Err(err_output) => {
                write_stderr_line(&err_output);
                ExitCode::FAILURE
            }
        };
    }

    if deep {
        return match cmd_check_deep(&file_path, sarif) {
            Ok(output) => match write_stdout_line(&output) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            },
            Err(err_output) => {
                if sarif {
                    let _ = write_stdout_line(&err_output);
                } else {
                    write_stderr_line(&err_output);
                }
                ExitCode::FAILURE
            }
        };
    }

    if llm_compact {
        let _ = gift_cli::llm_compact_diag::render_llm_compact_batch(&[]);
    }
    let check_result = cmd_check(&file_path, json);
    match check_result {
        Ok(output) => match write_stdout_line(&output) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err_output) => {
            if llm_compact {
                let diag = gift_cli::llm_compact_diag::CompactDiagnostic {
                    code: "E-CHK-FAILED".to_string(),
                    file: file_path.display().to_string(),
                    line: 1,
                    col: 1,
                    witness: err_output.lines().next().unwrap_or("check failed").to_string(),
                    patch: "run `giftc check --json` for full counterexample".to_string(),
                };
                let _ = write_stdout_line(&diag.render_line());
            } else if json {
                let _ = write_stdout_line(&err_output);
            } else {
                write_stderr_line(&err_output);
            }
            ExitCode::FAILURE
        }
    }
}

fn handle_run(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut fuel: u64 = DEFAULT_FUEL;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "--fuel" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--fuel` requires an integer argument");
                    return ExitCode::from(2);
                };
                match val.parse::<u64>() {
                    Ok(parsed) => fuel = parsed,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--fuel` value `{val}`"));
                        return ExitCode::from(2);
                    }
                }
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc run <file.gift> [--fuel <N>]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc run`"));
                return ExitCode::from(2);
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return ExitCode::from(2);
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc run`");
        return ExitCode::from(2);
    };

    let run_res = cmd_run(&file_path, fuel);
    match run_res {
        Ok(result) => match write_stdout_line(&result.to_string()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_build(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut workspace_manifest: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "--workspace" => {
                let Some(m) = args.get(idx + 1) else {
                    write_stderr_line("error: `--workspace` requires a gift.toml path");
                    return ExitCode::from(2);
                };
                workspace_manifest = Some(PathBuf::from(m));
                idx += 2;
            }
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc build <file.gift> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc build`"));
                return ExitCode::from(2);
            }
            s => {
                if path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return ExitCode::from(2);
                }
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("gift_out"));
    if let Some(manifest) = workspace_manifest {
        return match cmd_build_workspace(&manifest, &target_dir) {
            Ok(files) => {
                for f in files {
                    if let Err(code) = write_stdout_line(&f) {
                        return code;
                    }
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                write_stderr_line(&err);
                ExitCode::FAILURE
            }
        };
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc build`");
        return ExitCode::from(2);
    };

    let build_res = cmd_build(&file_path, &target_dir);
    match build_res {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_verify(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc verify <proof.gfc1.json>") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if args.len() != 1 || args[0].starts_with('-') {
        write_stderr_line("error: `giftc verify` expects exactly one <proof.gfc1.json> argument");
        return ExitCode::from(2);
    }

    let proof_path = PathBuf::from(&args[0]);
    match cmd_verify_gfc1(&proof_path) {
        Ok(receipt_json) => match write_stdout_line(&receipt_json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_doctor(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc doctor") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc doctor` does not accept positional arguments");
        return ExitCode::from(2);
    }

    match cmd_doctor() {
        Ok(report_json) => match write_stdout_line(&report_json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err_report) => {
            write_stderr_line(&err_report);
            ExitCode::FAILURE
        }
    }
}

fn handle_fmt(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut check_only = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check_only = true,
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc fmt <file.gift> [--check]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc fmt`"));
                return ExitCode::from(2);
            }
            s => path = Some(PathBuf::from(s)),
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc fmt`");
        return ExitCode::from(2);
    };
    let fmt_res = cmd_fmt(&file_path, check_only);
    match fmt_res {
        Ok(out) => match write_stdout_line(&out) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_doc(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    write_stderr_line("error: `--out` requires a directory argument");
                    return ExitCode::from(2);
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc doc <file.gift> [--out <dir> | -o <dir>]",
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc doc`");
        return ExitCode::from(2);
    };
    let target_dir = out_dir.unwrap_or_else(|| PathBuf::from("gift_docs"));
    match cmd_doc(&file_path, &target_dir) {
        Ok(files) => {
            for f in files {
                if let Err(code) = write_stdout_line(&f) {
                    return code;
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

fn handle_test(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut seeds: usize = 32;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--seeds" => {
                let Some(val) = args.get(idx + 1) else {
                    write_stderr_line("error: `--seeds` requires an integer");
                    return ExitCode::from(2);
                };
                match val.parse::<usize>() {
                    Ok(n) => seeds = n,
                    Err(_) => {
                        write_stderr_line(&format!("error: invalid `--seeds` value `{val}`"));
                        return ExitCode::from(2);
                    }
                }
                idx += 2;
            }
            "-h" | "--help" => {
                return match write_stdout_line("USAGE: giftc test <file.gift> [--seeds <N>]") {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(code) => code,
                };
            }
            s => {
                path = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }
    let Some(file_path) = path else {
        write_stderr_line("error: missing <file.gift> argument for `giftc test`");
        return ExitCode::from(2);
    };
    let test_res = cmd_test_dst(&file_path, seeds);
    match test_res {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err(err) => {
            write_stderr_line(&err);
            ExitCode::FAILURE
        }
    }
}

const WORKSPACE_USAGE: &str = "\
USAGE:
    giftc workspace <gift.toml>
    giftc workspace <check|build|run> <dir_or_files...> [--entry <fn_name>] [--out <dir>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkspaceSpineArgs {
    mode: String,
    inputs: Vec<PathBuf>,
    entry: String,
    out_dir: Option<PathBuf>,
}

fn parse_workspace_spine_args(
    mode: &str,
    args: &[String],
) -> Result<Option<WorkspaceSpineArgs>, String> {
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut entry = "main".to_string();
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--entry" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--entry` requires a function name".to_string());
                };
                entry = val.clone();
                idx += 2;
            }
            "--out" | "-o" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--out` requires a directory argument".to_string());
                };
                out_dir = Some(PathBuf::from(val));
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc workspace {mode}`"));
            }
            s => {
                inputs.push(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    if inputs.is_empty() {
        return Err(format!(
            "error: missing <dir_or_files...> argument for `giftc workspace {mode}`"
        ));
    }

    Ok(Some(WorkspaceSpineArgs {
        mode: mode.to_string(),
        inputs,
        entry,
        out_dir,
    }))
}

fn collect_gift_paths_recursive(dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("error: failed to read directory `{}`: {e}", dir.display()))?;
    let mut child_paths: BTreeSet<PathBuf> = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|e| {
            format!("error: failed to read entry in `{}`: {e}", dir.display())
        })?;
        child_paths.insert(entry.path());
    }
    for path in child_paths {
        if path.is_dir() {
            collect_gift_paths_recursive(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("gift") {
            out.insert(path);
        }
    }
    Ok(())
}

fn collect_gift_source_files(inputs: &[PathBuf]) -> Result<Vec<SourceFile>, String> {
    let mut sorted_paths: BTreeSet<PathBuf> = BTreeSet::new();
    for input in inputs {
        if input.is_dir() {
            collect_gift_paths_recursive(input, &mut sorted_paths)?;
        } else if input.is_file() {
            sorted_paths.insert(input.clone());
        } else {
            return Err(format!("error: path `{}` does not exist", input.display()));
        }
    }

    if sorted_paths.is_empty() {
        return Err("error: no `.gift` files found in the provided paths".to_string());
    }

    let mut files = Vec::with_capacity(sorted_paths.len());
    for path in sorted_paths {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("error: failed to read `{}`: {e}", path.display()))?;
        files.push(SourceFile {
            path: path.display().to_string(),
            content,
        });
    }
    Ok(files)
}

fn sanitize_identifier(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' || ch == '-' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else if trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        trimmed
    } else {
        format!("gift_{trimmed}")
    }
}

fn execute_workspace_spine(parsed: &WorkspaceSpineArgs) -> Result<String, (u8, String)> {
    let files = collect_gift_source_files(&parsed.inputs).map_err(|e| (1u8, e))?;
    let crate_name = parsed
        .out_dir
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .map(|s| sanitize_identifier(s, "gift_workspace"))
        .unwrap_or_else(|| "gift_workspace".to_string());

    let compiled = gift_v1_frontend::spine_workspace_compiler::compile_workspace_spine(
        &crate_name,
        &files,
    )
    .map_err(|diags| {
        let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
        (1u8, rendered.join("\n"))
    })?;

    match parsed.mode.as_str() {
        "check" => {
            let report = serde_json::json!({
                "ok": true,
                "mode": "check",
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": compiled.check_report.stages_passed,
                "module_count": compiled.check_report.module_count,
                "wall2_designs_verified": compiled.check_report.wall2_designs_verified,
                "hot_path_zero_alloc": compiled.rust_artifact.hot_path_zero_alloc,
                "clones_eliminated": compiled.rust_artifact.clones_eliminated,
            });
            Ok(report.to_string())
        }
        "build" => {
            let emitted_rust0_path = if let Some(ref out_dir) = parsed.out_dir {
                let src_dir = out_dir.join("src");
                std::fs::create_dir_all(&src_dir).map_err(|e| {
                    (
                        1u8,
                        format!("error: failed to create `{}`: {e}", src_dir.display()),
                    )
                })?;
                let cargo_path = out_dir.join("Cargo.toml");
                let lib_path = src_dir.join("lib.rs");
                std::fs::write(&cargo_path, &compiled.rust_artifact.cargo_toml).map_err(|e| {
                    (
                        1u8,
                        format!("error: failed to write `{}`: {e}", cargo_path.display()),
                    )
                })?;
                std::fs::write(&lib_path, &compiled.rust_artifact.lib_rs).map_err(|e| {
                    (
                        1u8,
                        format!("error: failed to write `{}`: {e}", lib_path.display()),
                    )
                })?;
                Some(lib_path.display().to_string())
            } else {
                None
            };

            let report = serde_json::json!({
                "ok": true,
                "mode": "build",
                "crate_name": crate_name,
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": compiled.check_report.stages_passed,
                "emitted_rust0_path": emitted_rust0_path,
                "lib_rs_bytes": compiled.rust_artifact.lib_rs.len(),
                "hot_path_zero_alloc": compiled.rust_artifact.hot_path_zero_alloc,
                "clones_eliminated": compiled.rust_artifact.clones_eliminated,
            });
            Ok(report.to_string())
        }
        "run" => {
            let vm_run = gift_v1_frontend::spine_workspace_compiler::run_workspace_on_vm(
                &files,
                &parsed.entry,
            )
            .map_err(|diags| {
                let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
                (1u8, rendered.join("\n"))
            })?;

            let mut stages_passed = compiled.check_report.stages_passed;
            if !stages_passed.iter().any(|s| s == "stage6_vm") {
                stages_passed.push("stage6_vm".to_string());
            }

            let report = serde_json::json!({
                "ok": true,
                "mode": "run",
                "file_count": files.len(),
                "topo_order": compiled.topo_order,
                "stages_passed": stages_passed,
                "entry": vm_run.entry_fn,
                "value": format!("{:?}", vm_run.value),
                "fuel_used": vm_run.fuel_used,
                "wcf_upper": vm_run.wcf_upper,
            });
            Ok(report.to_string())
        }
        other => Err((2u8, format!("error: unknown workspace mode `{other}`"))),
    }
}

/// Runs the unified P-1 Single-Spine end-to-end pipeline (Stages 1 through 6)
/// on a P-1 `.gift` source string and returns a deterministic JSON report.
pub fn cmd_p1_pipeline_check(source: &str) -> Result<String, String> {
    let report = gift_v1_frontend::spine_driver::spine_p1_run_source("p1_cli_pipeline", source)
        .map_err(|errs| errs.join("\n"))?;
    let payload = serde_json::json!({
        "ok": true,
        "pipeline": "p1_single_spine",
        "hir_types": report.hir_types,
        "hir_fns": report.hir_fns,
        "hir_units": report.hir_units,
        "mir_stack_bytes": report.mir_stack_bytes,
        "wall2_tag": report.wall2_tag,
        "rust0_bytes": report.rust0_bytes,
        "vm_steps": report.vm_steps,
    });
    Ok(payload.to_string())
}

#[cfg(test)]
mod p1_pipeline_cmd_tests {
    use super::*;

    #[test]
    fn cmd_p1_pipeline_check_runs_full_single_spine_and_rejects_invalid_surface() {
        let valid = r#"
type Order(id: Int, amount: Int)

unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    never balance < 0
}

fn settle(o: Order) -> Int {
    bind fee = 5
    for i in 0..4 {
        check i < 4
        bind step = 1
    }
    when o.amount > fee {
        o.amount - fee
    } else {
        0
    }
}
"#;
        let json_out = cmd_p1_pipeline_check(valid)
            .expect("valid P-1 source must pass full CLI single-spine pipeline");
        assert!(json_out.contains("\"ok\":true"));
        assert!(json_out.contains("\"pipeline\":\"p1_single_spine\""));
        assert!(json_out.contains("\"hir_types\":1"));
        assert!(json_out.contains("\"hir_fns\":1"));
        assert!(json_out.contains("\"hir_units\":1"));
        assert!(json_out.contains("GFC1-V2-P1:"));

        let invalid = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        let err = cmd_p1_pipeline_check(invalid)
            .expect_err("invalid P-1 source must be rejected by CLI single-spine pipeline");
        assert!(!err.is_empty());
    }
}
