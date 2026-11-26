// @spec(SPEC-M5)
fn parse_audit_args(args: &[String]) -> Result<Option<AuditArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut strict = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--strict" => strict = true,
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc audit`"));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
            }
        }
    }

    let Some(file_path) = file else {
        return Err("error: missing <file.gift> argument for `giftc audit`".to_string());
    };

    Ok(Some(AuditArgs {
        file: file_path,
        strict,
    }))
}

fn count_borrow_first_ref_params(lib_rs: &str) -> usize {
    let mut count = 0usize;
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("pub fn ") && !trimmed.starts_with("fn ") {
            continue;
        }
        let Some(open_idx) = trimmed.find('(') else {
            continue;
        };
        let Some(close_rel) = trimmed[open_idx + 1..].find(')') else {
            continue;
        };
        let params_str = &trimmed[open_idx + 1..open_idx + 1 + close_rel];
        for param in params_str.split(',') {
            let p = param.trim();
            if p.is_empty() || p.starts_with('&') || p.starts_with("self") {
                continue;
            }
            if let Some((_, rhs)) = p.split_once(':') {
                let ty = rhs.trim();
                if ty.starts_with('&') && !ty.starts_with("&mut ") {
                    count += 1;
                }
            }
        }
    }
    count
}

fn execute_audit(parsed: &AuditArgs) -> Result<(String, bool), (u8, String)> {
    let src = std::fs::read_to_string(&parsed.file).map_err(|e| {
        (
            1u8,
            format!("error: failed to read `{}`: {e}", parsed.file.display()),
        )
    })?;
    let file_name = parsed.file.display().to_string();
    let crate_name = parsed
        .file
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| sanitize_identifier(s, "gift_audit_crate"))
        .unwrap_or_else(|| "gift_audit_crate".to_string());

    let audit = gift_v1_frontend::rust_codegen_quality_auditor::compile_and_audit_gift_quality(
        &crate_name,
        &file_name,
        &src,
    )
    .map_err(|e| (1u8, e))?;

    let built =
        gift_v1_frontend::spine_driver::spine_build_source(&crate_name, &file_name, &src).map_err(
            |diags| {
                let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
                (1u8, rendered.join("\n"))
            },
        )?;
    let borrow_first_ref_count = count_borrow_first_ref_params(&built.rust_artifact.lib_rs);

    let canonical_source = match gift_v1_frontend::surface_desugarer::desugar_surface_gift(&src) {
        Ok(rep) => rep.canonical_source,
        Err(_) => src.clone(),
    };
    let program = gift_v1_frontend::parse(&canonical_source)
        .map_err(|diag| (1u8, format!("error[{}]: {}", diag.code, diag.message)))?;
    let erasure =
        gift_v1_frontend::spine_proof_erasure_bridge::analyze_and_emit_proof_erased(&program)
            .map_err(|e| (1u8, e))?;

    let strict_passed = !parsed.strict || audit.quality_score_bps >= 10_000;
    let report = serde_json::json!({
        "ok": strict_passed,
        "file": file_name,
        "quality_score_bps": audit.quality_score_bps,
        "forbid_unsafe_code": audit.forbid_unsafe_present,
        "zero_unsafe_blocks": audit.zero_unsafe_blocks,
        "zero_hot_path_heap_allocs": audit.zero_heap_alloc_on_hot_path,
        "zero_redundant_clones": audit.zero_redundant_clones,
        "zero_dyn_dispatch": audit.zero_dyn_dispatch,
        "zero_nondeterministic_hash": audit.zero_nondeterministic_hash,
        "borrow_first_ref_count": borrow_first_ref_count,
        "repr_c_align_64": audit.cache_line_aligned_designs,
        "release_profile_lto_fat": audit.release_profile_lto_fat,
        "violations": audit.violations,
        "proof_erasure": {
            "erased_sites": erasure.erased_sites,
            "total_arith_sites": erasure.total_arith_sites,
            "retained_checked_sites": erasure.retained_checked_sites,
            "wall2_certified_designs": erasure.wall2_certified_designs,
            "erasure_ratio_bps": erasure.erasure_ratio_bps,
            "ratio": format!("{}/{}", erasure.erased_sites, erasure.total_arith_sites),
        },
    });

    Ok((report.to_string(), strict_passed))
}

fn handle_audit(args: &[String]) -> ExitCode {
    let parsed = match parse_audit_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(AUDIT_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_audit(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D Subcommand 3: `giftc multitarget <file.gift> [--out <dir>]`
// ============================================================================

const MULTITARGET_USAGE: &str = "USAGE: giftc multitarget <file.gift> [--out <dir> | -o <dir>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct MultitargetArgs {
    file: PathBuf,
    out_dir: Option<PathBuf>,
}

fn parse_multitarget_args(args: &[String]) -> Result<Option<MultitargetArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--out" | "-o" => {
                let Some(dir) = args.get(idx + 1) else {
                    return Err("error: `--out` requires a directory argument".to_string());
                };
                out_dir = Some(PathBuf::from(dir));
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc multitarget`"));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let Some(file_path) = file else {
        return Err("error: missing <file.gift> argument for `giftc multitarget`".to_string());
    };

    Ok(Some(MultitargetArgs {
        file: file_path,
        out_dir,
    }))
}

fn execute_multitarget(parsed: &MultitargetArgs) -> Result<String, (u8, String)> {
    let src = std::fs::read_to_string(&parsed.file).map_err(|e| {
        (
            1u8,
            format!("error: failed to read `{}`: {e}", parsed.file.display()),
        )
    })?;
    let file_name = parsed.file.display().to_string();
    let project_name = parsed
        .file
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| sanitize_identifier(s, "gift_multitarget"))
        .unwrap_or_else(|| "gift_multitarget".to_string());

    let bundle = gift_v1_frontend::spine_multitarget_emitter::emit_spine_multitarget_bundle(
        &project_name,
        &file_name,
        &src,
    )
    .map_err(|diags| {
        let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
        (1u8, rendered.join("\n"))
    })?;

    let wasm_policy_json =
        gift_v1_frontend::spine_multitarget_emitter::emit_spine_wasm_policy_json(
            &project_name,
            &file_name,
            &src,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?;

    let mut written_files: Vec<String> = Vec::new();
    if let Some(ref out_dir) = parsed.out_dir {
        let rust0_src = out_dir.join("rust0").join("src");
        std::fs::create_dir_all(&rust0_src).map_err(|e| {
            (
                1u8,
                format!("error: failed to create `{}`: {e}", rust0_src.display()),
            )
        })?;

        let artifacts: Vec<(PathBuf, &str)> = vec![
            (
                out_dir.join("rust0").join("Cargo.toml"),
                &bundle.rust0_artifact.cargo_toml,
            ),
            (rust0_src.join("lib.rs"), &bundle.rust0_artifact.lib_rs),
            (out_dir.join(format!("{project_name}.wit")), &bundle.wasm_wit),
            (out_dir.join("wasm_policy.json"), &wasm_policy_json),
            (out_dir.join("no_std.rs"), &bundle.no_std_rs),
            (out_dir.join("openapi.json"), &bundle.openapi_json),
            (
                out_dir.join(format!("{project_name}.proto")),
                &bundle.protobuf_proto,
            ),
            (
                out_dir.join(format!("{project_name}.d.ts")),
                &bundle.typescript_dts,
            ),
            (
                out_dir.join(format!("{project_name}.pyi")),
                &bundle.python_pyi,
            ),
        ];

        for (path, content) in artifacts {
            std::fs::write(&path, content).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to write `{}`: {e}", path.display()),
                )
            })?;
            written_files.push(path.display().to_string());
        }
    }

    let report = serde_json::json!({
        "ok": true,
        "project": project_name,
        "file": file_name,
        "stages_passed": bundle.check_report.stages_passed,
        "wasm32_wasip2_wit_bytes": bundle.wasm_wit.len(),
        "wasm32_wasip2_has_world": bundle.wasm_wit.contains("world "),
        "zero_wasi_policy_bytes": wasm_policy_json.len(),
        "no_std_bytes": bundle.no_std_rs.len(),
        "no_std_present": bundle.no_std_rs.contains("#![no_std]"),
        "max_stack_bytes_ptr4": bundle.max_stack_bytes_ptr4,
        "ptr4_within_16kib_budget": bundle.max_stack_bytes_ptr4 <= 16_384,
        "openapi_3_1_bytes": bundle.openapi_json.len(),
        "protobuf_v3_bytes": bundle.protobuf_proto.len(),
        "typescript_dts_bytes": bundle.typescript_dts.len(),
        "python_pyi_bytes": bundle.python_pyi.len(),
        "written_files": written_files,
    });
    Ok(report.to_string())
}

fn handle_multitarget(args: &[String]) -> ExitCode {
    let parsed = match parse_multitarget_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(MULTITARGET_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_multitarget(&parsed) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D Subcommand 4: `giftc dst <file.gift> [--seeds <N>] [--steps <M>]`
// ============================================================================

const DST_USAGE: &str = "USAGE: giftc dst <file.gift> [--seeds <N>] [--steps <M>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct DstArgs {
    file: PathBuf,
    seeds: usize,
    steps: usize,
}

fn parse_dst_args(args: &[String]) -> Result<Option<DstArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut seeds: usize = 32;
    let mut steps: usize = 64;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--seeds" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--seeds` requires an integer argument".to_string());
                };
                seeds = val
                    .parse::<usize>()
                    .map_err(|_| format!("error: invalid `--seeds` value `{val}`"))?;
                idx += 2;
            }
            "--steps" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--steps` requires an integer argument".to_string());
                };
                steps = val
                    .parse::<usize>()
                    .map_err(|_| format!("error: invalid `--steps` value `{val}`"))?;
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc dst`"));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let Some(file_path) = file else {
        return Err("error: missing <file.gift> argument for `giftc dst`".to_string());
    };

    Ok(Some(DstArgs {
        file: file_path,
        seeds,
        steps,
    }))
}

fn execute_dst(parsed: &DstArgs) -> Result<(String, bool), (u8, String)> {
    let src = std::fs::read_to_string(&parsed.file).map_err(|e| {
        (
            1u8,
            format!("error: failed to read `{}`: {e}", parsed.file.display()),
        )
    })?;
    let file_name = parsed.file.display().to_string();

    let rep = gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine(
        &file_name,
        &src,
        parsed.seeds,
        parsed.steps,
    )
    .map_err(|diags| {
        let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
        (1u8, rendered.join("\n"))
    })?;

    let report = serde_json::json!({
        "ok": rep.all_invariants_held,
        "file": file_name,
        "wall2_static_proof_count": rep.check_report.wall2_designs_verified,
        "designs_simulated": rep.designs_simulated,
        "seeds_per_design": rep.seeds_per_design,
        "steps_per_seed": parsed.steps,
        "total_transitions_executed": rep.total_transitions_executed,
        "all_invariants_held": rep.all_invariants_held,
        "dst_summary": rep.dst_summary,
    });
    Ok((report.to_string(), rep.all_invariants_held))
}

fn handle_dst(args: &[String]) -> ExitCode {
    let parsed = match parse_dst_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(DST_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_dst(&parsed) {
        Ok((json, held)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if held {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D++ Subcommand 1: `giftc hygiene <dir_or_files...> [--entry <fn_name>] [--out <dir>]`
// ============================================================================

const HYGIENE_USAGE: &str =
    "USAGE: giftc hygiene <dir_or_files...> [--entry <fn_name>] [--out <dir> | -o <dir>]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct HygieneArgs {
    inputs: Vec<PathBuf>,
    entry: String,
    out_dir: Option<PathBuf>,
}

fn parse_hygiene_args(args: &[String]) -> Result<Option<HygieneArgs>, String> {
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
                return Err(format!("error: unknown option `{s}` for `giftc hygiene`"));
            }
            s => {
                inputs.push(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    if inputs.is_empty() {
        return Err("error: missing <dir_or_files...> argument for `giftc hygiene`".to_string());
    }

    Ok(Some(HygieneArgs {
        inputs,
        entry,
        out_dir,
    }))
}

fn execute_hygiene(parsed: &HygieneArgs) -> Result<String, (u8, String)> {
    let files = collect_gift_source_files(&parsed.inputs).map_err(|e| (1u8, e))?;
    let (artifact, report) =
        gift_v1_frontend::spine_deadcode_hygiene_pass::compile_hygienic_workspace_binary_rust0(
            "gift_hygienic_app",
            &files,
            &parsed.entry,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?;

    if let Some(ref out_dir) = parsed.out_dir {
        let src_dir = out_dir.join("src");
        std::fs::create_dir_all(&src_dir).map_err(|e| {
            (
                1u8,
                format!("error: failed to create `{}`: {e}", src_dir.display()),
            )
        })?;
        let cargo_path = out_dir.join("Cargo.toml");
        let lib_path = src_dir.join("lib.rs");
        std::fs::write(&cargo_path, &artifact.cargo_toml).map_err(|e| {
            (
                1u8,
                format!("error: failed to write `{}`: {e}", cargo_path.display()),
            )
        })?;
        std::fs::write(&lib_path, &artifact.lib_rs).map_err(|e| {
            (
                1u8,
                format!("error: failed to write `{}`: {e}", lib_path.display()),
            )
        })?;
    }

    let summary = serde_json::json!({
        "ok": true,
        "entry_fn": parsed.entry,
        "reachable_functions": report.reachable_functions,
        "pruned_dead_functions": report.pruned_dead_functions,
        "pruned_dead_records": report.pruned_dead_records,
        "pruned_dead_enums": report.pruned_dead_enums,
        "unused_locals_prefixed": report.unused_locals_prefixed,
        "zero_allow_attributes_verified": report.zero_allow_attributes_verified,
    });
    Ok(summary.to_string())
}

fn handle_hygiene(args: &[String]) -> ExitCode {
    let parsed = match parse_hygiene_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(HYGIENE_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_hygiene(&parsed) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        },
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D++ Subcommand 2: `giftc self-host`
// ============================================================================

const SELF_HOST_USAGE: &str = "USAGE: giftc self-host";

#[derive(serde::Serialize)]
struct SelfHostProgramSummary {
    file_name: String,
    quality_score_bps: u32,
    vm_result: Option<i128>,
    wall2_designs_verified: usize,
    dst_transitions_verified: usize,
    wire_bundle_roundtrip_ok: bool,
}

#[derive(serde::Serialize)]
struct SelfHostSummary {
    ok: bool,
    positive_programs_verified: usize,
    negative_blocks_rejected: usize,
    programs: Vec<SelfHostProgramSummary>,
}

fn execute_self_host() -> Result<(String, bool), (u8, String)> {
    let report = gift_v1_frontend::spine_self_host_suite::run_spine_flagship_self_host_suite()
        .map_err(|err| (1u8, err))?;

    let programs: Vec<SelfHostProgramSummary> = report
        .positive_programs
        .iter()
        .map(|p| SelfHostProgramSummary {
            file_name: p.file_name.clone(),
            quality_score_bps: p.quality_score_bps,
            vm_result: p.vm_result,
            wall2_designs_verified: p.wall2_designs_verified,
            dst_transitions_verified: p.dst_transitions_verified,
            wire_bundle_roundtrip_ok: p.wire_bundle_roundtrip_ok,
        })
        .collect();

    let summary = SelfHostSummary {
        ok: report.all_passed,
        positive_programs_verified: report.positive_programs.len(),
        negative_blocks_rejected: report.negative_blocks_rejected,
        programs,
    };

    let json = serde_json::to_string(&summary)
        .map_err(|e| (1u8, format!("error: failed to serialize self-host report: {e}")))?;
    Ok((json, report.all_passed))
}

fn handle_self_host(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line(SELF_HOST_USAGE) {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc self-host` does not accept arguments");
        return ExitCode::from(2);
    }

    match execute_self_host() {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D+++ Subcommand 1: `giftc perf [--iterations <N>]`
// ============================================================================

const PERF_USAGE: &str = "USAGE: giftc perf [--iterations <N>]";
const DEFAULT_PERF_ITERATIONS: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct PerfArgs {
    iterations: u64,
}

#[derive(serde::Serialize)]
struct PerfSummary {
    ok: bool,
    iterations_executed: u64,
    elapsed_micros: u128,
    state_align_bytes: usize,
    state_size_bytes: usize,
    hot_path_heap_allocations: u64,
    initial_conserved_total: i128,
    final_conserved_total: i128,
    conservation_held_bit_exact: bool,
    rustc_zero_warnings: bool,
}

fn parse_perf_args(args: &[String]) -> Result<Option<PerfArgs>, String> {
    let mut iterations = DEFAULT_PERF_ITERATIONS;
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--iterations" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--iterations` requires an integer argument".to_string());
                };
                iterations = val
                    .parse::<u64>()
                    .map_err(|_| format!("error: invalid `--iterations` value `{val}`"))?;
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc perf`"));
            }
            s => {
                return Err(format!(
                    "error: unexpected positional argument `{s}` for `giftc perf`"
                ));
            }
        }
    }

    Ok(Some(PerfArgs { iterations }))
}

fn execute_perf(parsed: &PerfArgs) -> Result<(String, bool), (u8, String)> {
    let report =
        gift_v1_frontend::spine_live_perf_verifier::run_live_1m_zero_alloc_step_benchmark(
            parsed.iterations,
        )
        .map_err(|err| (1u8, err))?;

    let passed = report.conservation_held_bit_exact
        && report.rustc_zero_warnings
        && report.hot_path_heap_allocations == 0
        && report.state_align_bytes == 64;

    let summary = PerfSummary {
        ok: passed,
        iterations_executed: report.iterations_executed,
        elapsed_micros: report.elapsed_micros,
        state_align_bytes: report.state_align_bytes,
        state_size_bytes: report.state_size_bytes,
        hot_path_heap_allocations: report.hot_path_heap_allocations,
        initial_conserved_total: report.initial_conserved_total,
        final_conserved_total: report.final_conserved_total,
        conservation_held_bit_exact: report.conservation_held_bit_exact,
        rustc_zero_warnings: report.rustc_zero_warnings,
    };

    let json = serde_json::to_string(&summary)
        .map_err(|e| (1u8, format!("error: failed to serialize perf report: {e}")))?;
    Ok((json, passed))
}

fn handle_perf(args: &[String]) -> ExitCode {
    let parsed = match parse_perf_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(PERF_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_perf(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase D+++ Subcommand 2: `giftc nostd-check <file_or_dir...>`
// ============================================================================

const NOSTD_CHECK_USAGE: &str = "USAGE: giftc nostd-check <file_or_dir...>";

#[derive(Debug, Clone, PartialEq, Eq)]
struct NostdCheckArgs {
    inputs: Vec<PathBuf>,
}

#[derive(serde::Serialize)]
struct NostdCheckSummary {
    ok: bool,
    project_name: String,
    rust0_lib_compiled_clean: bool,
    nostd_lib_compiled_clean: bool,
    forbid_unsafe_verified: bool,
    nostd_attribute_verified: bool,
    max_stack_bytes_ptr4: usize,
    within_16kib_stack_budget: bool,
    diagnostics: Vec<String>,
}

fn parse_nostd_check_args(args: &[String]) -> Result<Option<NostdCheckArgs>, String> {
    let mut inputs: Vec<PathBuf> = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            s if s.starts_with('-') => {
                return Err(format!("error: unknown option `{s}` for `giftc nostd-check`"));
            }
            s => inputs.push(PathBuf::from(s)),
        }
    }

    if inputs.is_empty() {
        return Err(
            "error: missing <file_or_dir...> argument for `giftc nostd-check`".to_string(),
        );
    }

    Ok(Some(NostdCheckArgs { inputs }))
}

fn execute_nostd_check(parsed: &NostdCheckArgs) -> Result<(String, bool), (u8, String)> {
    let report = if parsed.inputs.len() == 1 && parsed.inputs[0].is_file() {
        let single_path = &parsed.inputs[0];
        let source = std::fs::read_to_string(single_path).map_err(|e| {
            (
                1u8,
                format!("error: failed to read `{}`: {e}", single_path.display()),
            )
        })?;
        let file_name = single_path.display().to_string();
        gift_v1_frontend::spine_nostd_live_verifier::verify_live_rustc_nostd_and_rust0_source(
            "gift_nostd_check",
            &file_name,
            &source,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?
    } else {
        let files = collect_gift_source_files(&parsed.inputs).map_err(|e| (1u8, e))?;
        gift_v1_frontend::spine_nostd_live_verifier::verify_live_rustc_nostd_and_rust0_workspace(
            "gift_nostd_ws",
            &files,
        )
        .map_err(|diags| {
            let rendered: Vec<String> = diags.iter().map(|d| d.render_human()).collect();
            (1u8, rendered.join("\n"))
        })?
    };

    let passed = report.rust0_lib_compiled_clean
        && report.nostd_lib_compiled_clean
        && report.forbid_unsafe_verified
        && report.nostd_attribute_verified
        && report.within_16kib_stack_budget
        && report.diagnostics.is_empty();

    let summary = NostdCheckSummary {
        ok: passed,
        project_name: report.project_name,
        rust0_lib_compiled_clean: report.rust0_lib_compiled_clean,
        nostd_lib_compiled_clean: report.nostd_lib_compiled_clean,
        forbid_unsafe_verified: report.forbid_unsafe_verified,
        nostd_attribute_verified: report.nostd_attribute_verified,
        max_stack_bytes_ptr4: report.max_stack_bytes_ptr4,
        within_16kib_stack_budget: report.within_16kib_stack_budget,
        diagnostics: report.diagnostics,
    };

    let json = serde_json::to_string(&summary)
        .map_err(|e| (1u8, format!("error: failed to serialize nostd-check report: {e}")))?;
    Ok((json, passed))
}

fn handle_nostd_check(args: &[String]) -> ExitCode {
    let parsed = match parse_nostd_check_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(NOSTD_CHECK_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_nostd_check(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}

// ============================================================================
// Phase Ω Subcommand 1: `giftc cross-crate [<file.gift> | --batch <N>] [--entry <fn_name>]`
// ============================================================================

const CROSS_CRATE_USAGE: &str =
    "USAGE: giftc cross-crate [<file.gift> | --batch <N>] [--entry <fn_name>]";
const DEFAULT_CROSS_CRATE_BATCH: usize = 5;
const CROSS_CRATE_BATCH_SEED: u64 = 0xD68_CC01;

#[derive(Debug, Clone, PartialEq, Eq)]
enum CrossCrateMode {
    Batch(usize),
    SingleFile(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CrossCrateArgs {
    mode: CrossCrateMode,
    entry: String,
}

#[derive(serde::Serialize)]
struct CrossCrateBatchSummary {
    ok: bool,
    cases_verified: usize,
    all_three_engine_bit_exact: bool,
    total_wall2_kernel_proofs: usize,
    receipts:
        Vec<gift_v1_frontend::spine_cross_crate_kernel_bridge::CrossCrateVerificationReceipt>,
}

#[derive(serde::Serialize)]
struct CrossCrateSingleSummary {
    ok: bool,
    program_name: String,
    spine_stages_passed: Vec<String>,
    wall2_kernel_proofs_verified: usize,
    gfc1_wire_envelope_verified: bool,
    gift_vm_crate_value: i128,
    spine_vm_value: i128,
    native_rustc_value: i128,
    three_engine_bit_exact: bool,
}

fn parse_cross_crate_args(args: &[String]) -> Result<Option<CrossCrateArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut batch: Option<usize> = None;
    let mut entry = "main".to_string();
    let mut idx = 0;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => return Ok(None),
            "--batch" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--batch` requires an integer argument".to_string());
                };
                let parsed = val
                    .parse::<usize>()
                    .map_err(|_| format!("error: invalid `--batch` value `{val}`"))?;
                batch = Some(parsed);
                idx += 2;
            }
            "--entry" => {
                let Some(val) = args.get(idx + 1) else {
                    return Err("error: `--entry` requires a function name".to_string());
                };
                entry = val.clone();
                idx += 2;
            }
            s if s.starts_with('-') => {
                return Err(format!(
                    "error: unknown option `{s}` for `giftc cross-crate`"
                ));
            }
            s => {
                if file.is_some() {
                    return Err(format!("error: unexpected extra argument `{s}`"));
                }
                file = Some(PathBuf::from(s));
                idx += 1;
            }
        }
    }

    let mode = match (file, batch) {
        (Some(_), Some(_)) => {
            return Err(
                "error: cannot combine <file.gift> with `--batch` for `giftc cross-crate`"
                    .to_string(),
            );
        }
        (Some(path), None) => CrossCrateMode::SingleFile(path),
        (None, Some(n)) => CrossCrateMode::Batch(n),
        (None, None) => CrossCrateMode::Batch(DEFAULT_CROSS_CRATE_BATCH),
    };

    Ok(Some(CrossCrateArgs { mode, entry }))
}

fn execute_cross_crate(parsed: &CrossCrateArgs) -> Result<(String, bool), (u8, String)> {
    match &parsed.mode {
        CrossCrateMode::Batch(n) => {
            let receipts =
                gift_v1_frontend::spine_cross_crate_kernel_bridge::run_cross_crate_differential_batch(
                    CROSS_CRATE_BATCH_SEED,
                    *n,
                )
                .map_err(|err| (1u8, err))?;

            let all_three_engine_bit_exact = receipts
                .iter()
                .all(|r| r.three_engine_bit_exact && r.gfc1_wire_envelope_verified);
            let total_wall2_kernel_proofs: usize = receipts
                .iter()
                .map(|r| r.wall2_kernel_proofs_verified)
                .sum();

            let summary = CrossCrateBatchSummary {
                ok: all_three_engine_bit_exact,
                cases_verified: receipts.len(),
                all_three_engine_bit_exact,
                total_wall2_kernel_proofs,
                receipts,
            };

            let json = serde_json::to_string(&summary).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to serialize cross-crate batch report: {e}"),
                )
            })?;
            Ok((json, all_three_engine_bit_exact))
        }
        CrossCrateMode::SingleFile(file_path) => {
            let source = std::fs::read_to_string(file_path).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to read `{}`: {e}", file_path.display()),
                )
            })?;
            let file_name = file_path.display().to_string();
            let receipt =
                gift_v1_frontend::spine_cross_crate_kernel_bridge::verify_three_engine_cross_crate_closure(
                    "gift_cross_crate",
                    &file_name,
                    &source,
                    &parsed.entry,
                )
                .map_err(|err| (1u8, err))?;

            let passed = receipt.three_engine_bit_exact && receipt.gfc1_wire_envelope_verified;
            let summary = CrossCrateSingleSummary {
                ok: passed,
                program_name: receipt.program_name,
                spine_stages_passed: receipt.spine_stages_passed,
                wall2_kernel_proofs_verified: receipt.wall2_kernel_proofs_verified,
                gfc1_wire_envelope_verified: receipt.gfc1_wire_envelope_verified,
                gift_vm_crate_value: receipt.gift_vm_crate_value,
                spine_vm_value: receipt.spine_vm_value,
                native_rustc_value: receipt.native_rustc_value,
                three_engine_bit_exact: receipt.three_engine_bit_exact,
            };

            let json = serde_json::to_string(&summary).map_err(|e| {
                (
                    1u8,
                    format!("error: failed to serialize cross-crate receipt: {e}"),
                )
            })?;
            Ok((json, passed))
        }
    }
}

fn handle_cross_crate(args: &[String]) -> ExitCode {
    let parsed = match parse_cross_crate_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(CROSS_CRATE_USAGE) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return ExitCode::from(2);
        }
    };

    match execute_cross_crate(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            ExitCode::from(code)
        }
    }
}


fn handle_pareto(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc pareto") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc pareto` does not accept extra positional arguments");
        return ExitCode::from(2);
    }
    const P1_PARETO_SAMPLE: &str = "\
type Account { balance: Int, active: Bool }
type Status = Pending | Settled | Failed
unit Ledger { total: Int }
fn credit(a: Int, amt: Int) -> Int {
    bind next = a + amt
    next
}
";
    const BITWIDTH_PARETO_SAMPLE: &str = "Escrow3 {\n  buyer = 100\n  seller = 100\n  fee = 55\n  always buyer >= 0 && seller >= 0 && fee >= 0\n  keep buyer + seller + fee <= 255\n  pay(amt) when 0 < amt <= buyer {\n    buyer -= amt\n    seller += amt\n  }\n}";
    let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
    let p1_report = match frontend.check_p1_end_to_end("pareto_p1_canonical", P1_PARETO_SAMPLE) {
        Ok(rep) => rep,
        Err(errs) => {
            write_stderr_line(&format!("error: pareto P-1 check failed: {}", errs.join("; ")));
            return ExitCode::from(1);
        }
    };
    let bw = match gift_v1_frontend::omega_stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(
        BITWIDTH_PARETO_SAMPLE,
    ) {
        Ok(cg) => cg,
        Err(e) => {
            write_stderr_line(&format!("error: pareto bitwidth synthesis failed: {e}"));
            return ExitCode::from(1);
        }
    };
    let report = serde_json::json!({
        "ok": true,
        "frontend": "p1_canonical",
        "keyword_budget": gift_v1_frontend::p1_canonical::P1_KEYWORD_BUDGET,
        "global_keywords": gift_v1_frontend::p1_canonical::P1_GLOBAL_KEYWORDS.len(),
        "contextual_keywords": gift_v1_frontend::p1_canonical::P1_CONTEXTUAL_KEYWORDS.len(),
        "loop_domain_keywords": gift_v1_frontend::p1_canonical::P1_LOOP_DOMAIN_KEYWORDS.len(),
        "grammar_productions": gift_v1_frontend::v27_unified_cst::GRAMMAR_PRODUCTION_COUNT,
        "wall2_tag": p1_report.wall2_tag,
        "mir_stack_bytes": p1_report.mir_stack_bytes,
        "bitwidth_optimal_packed_bytes": bw.optimal_packed_bytes,
        "bitwidth_memory_saved_vs_i64_bps": bw.memory_saved_vs_i64_bps,
    });
    let json = serde_json::to_string_pretty(&report)
        .unwrap_or_else(|_| "{\"ok\":true}".to_string());
    match write_stdout_line(&json) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

fn handle_bitwidth(args: &[String]) -> ExitCode {
    if args.len() == 1 && (args[0] == "-h" || args[0] == "--help") {
        return match write_stdout_line("USAGE: giftc bitwidth <file.gift>") {
            Ok(()) => ExitCode::SUCCESS,
            Err(code) => code,
        };
    }
    let Some(file_arg) = args.first() else {
        write_stderr_line("error: missing <file.gift> argument for `giftc bitwidth`");
        return ExitCode::from(2);
    };
    let src = match std::fs::read_to_string(file_arg) {
        Ok(s) => s,
        Err(e) => {
            write_stderr_line(&format!("error: failed to read `{file_arg}`: {e}"));
            return ExitCode::from(1);
        }
    };
    match gift_v1_frontend::omega_stage6_bitwidth_bridge::verify_bitwidth_layout_live_rustc(&src) {
        Ok(report) => {
            let json = serde_json::to_string_pretty(&report)
                .unwrap_or_else(|_| "{\"ok\":true}".to_string());
            match write_stdout_line(&json) {
                Ok(()) => ExitCode::SUCCESS,
                Err(code) => code,
            }
        }
        Err(e) => {
            write_stderr_line(&format!("error: bitwidth proof failed: {e}"));
            ExitCode::from(1)
        }
    }
}

