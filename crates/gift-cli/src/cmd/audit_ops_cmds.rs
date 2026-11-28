// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

/// Default target-derived stack frame bound in bytes (16 KiB compatibility default).
const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_IO_READ,
};

const ERR_E_AUDIT_EXTENDED: &str = "E-AUDIT-EXTENDED";
const ERR_E_AUDIT_STRICT: &str = "E-AUDIT-STRICT";
const ERR_E_CLI_JSON: &str = "E-CLI-JSON";
const ERR_E_CROSS_CRATE_DIVERGENCE: &str = "E-CROSS-CRATE-DIVERGENCE";
const ERR_E_DST_INVARIANT: &str = "E-DST-INVARIANT";
const ERR_E_NOSTD_CHECK_FAILED: &str = "E-NOSTD-CHECK-FAILED";
const ERR_E_PERF_FAILED: &str = "E-PERF-FAILED";
const ERR_E_SELF_HOST_FAILED: &str = "E-SELF-HOST-FAILED";

const DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES: usize = 16_384;

/// Configurable I/O and target-derived stack bound parameters for audit/ops commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AuditOpsLimitsConfig {
    /// Maximum source file size permitted during bounded reads (defaults to `gift_cli::MAX_FILE_BYTES`).
    max_file_bytes: u64,
    /// Target-derived stack frame bound in bytes (defaults to `DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES`).
    target_derived_stack_bound_bytes: usize,
}

impl Default for AuditOpsLimitsConfig {
    fn default() -> Self {
        Self {
            max_file_bytes: gift_cli::MAX_FILE_BYTES as u64,
            target_derived_stack_bound_bytes: DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES,
        }
    }
}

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
        let Some((_, after_open)) = trimmed.split_once('(') else {
            continue;
        };
        let Some((params_str, _)) = after_open.split_once(')') else {
            continue;
        };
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
    execute_audit_with_config(parsed, AuditOpsLimitsConfig::default())
}

fn execute_audit_with_config(
    parsed: &AuditArgs,
    cfg: AuditOpsLimitsConfig,
) -> Result<(String, bool), (u8, String)> {
    let src = gift_cli::read_file_to_string_bounded(&parsed.file, cfg.max_file_bytes).map_err(
        |e| {
            (
                1u8,
                format!("error: failed to read `{}`: {e}", parsed.file.display()),
            )
        },
    )?;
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

    let json = if strict_passed {
        wrap_json_envelope_ok("audit", report)?
    } else {
        wrap_json_envelope_err(
            "audit",
            report,
            vec![CliDiagnosticEntry::new(
                ERR_E_AUDIT_STRICT,
                "error",
                "strict audit quality score below 10000 bps",
            )],
        )?
    };
    Ok((json, strict_passed))
}

const AUDIT_EXTENDED_USAGE: &str =
    "USAGE: giftc audit <file.gift> [--strict] [--world-audit] [--perf-bugs] [--fmt-check]";

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExtendedAuditArgs {
    file: PathBuf,
    strict: bool,
    world_audit: bool,
    perf_bugs: bool,
    fmt_check: bool,
}

fn has_extended_audit_flag(args: &[String]) -> bool {
    for arg in args {
        if matches!(
            arg.as_str(),
            "--world-audit" | "--perf-bugs" | "--fmt-check"
        ) {
            return true;
        }
    }
    false
}

fn parse_extended_audit_args(args: &[String]) -> Result<Option<ExtendedAuditArgs>, String> {
    let mut file: Option<PathBuf> = None;
    let mut strict = false;
    let mut world_audit = false;
    let mut perf_bugs = false;
    let mut fmt_check = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--strict" => strict = true,
            "--world-audit" => world_audit = true,
            "--perf-bugs" => perf_bugs = true,
            "--fmt-check" => fmt_check = true,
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

    Ok(Some(ExtendedAuditArgs {
        file: file_path,
        strict,
        world_audit,
        perf_bugs,
        fmt_check,
    }))
}

fn extract_ident_after_prefix(line: &str, prefix: &str) -> Option<String> {
    let rest = line.strip_prefix(prefix)?.trim_start();
    let mut ident = String::new();
    for ch in rest.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ident.push(ch);
        } else {
            break;
        }
    }
    if ident.is_empty() {
        None
    } else {
        Some(ident)
    }
}

fn parse_zone_a_cap_annotation(line: &str) -> Option<u64> {
    let (_, rest) = line.split_once("@cap(")?;
    let (inner, _) = rest.split_once(')')?;
    inner.trim().parse::<u64>().ok()
}

fn extract_binding_name_before_eq(line: &str) -> Option<String> {
    let (lhs, _) = line.split_once('=')?;
    let mut last_token: Option<&str> = None;
    for tok in lhs.split_whitespace() {
        let cleaned = tok.trim_end_matches(':');
        if !cleaned.is_empty()
            && !matches!(cleaned, "let" | "mut" | "bind" | "var" | "const")
        {
            last_token = Some(cleaned);
        }
    }
    let candidate = last_token?;
    let mut ident = String::new();
    for ch in candidate.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ident.push(ch);
        } else {
            break;
        }
    }
    if ident.is_empty() {
        None
    } else {
        Some(ident)
    }
}

fn extract_method_call_parts(line: &str, receiver_prefix: &str) -> Option<(String, String, String)> {
    let (_, after_dot) = line.split_once(receiver_prefix)?;
    let receiver = receiver_prefix.trim_end_matches('.').to_string();
    let (raw_method, after_open) = after_dot.split_once('(')?;
    let method_name = raw_method.trim().to_string();
    if method_name.is_empty() {
        return None;
    }
    let raw_key = after_open.split_once(')').map_or(after_open, |(k, _)| k);
    let key_expr = raw_key.trim().to_string();
    Some((receiver, method_name, key_expr))
}

fn extract_perf_loop_summaries(
    file_name: &str,
    src: &str,
) -> Vec<gift_v1_frontend::auto_perf_bug_detector::LoopBodySummary> {
    use gift_v1_frontend::auto_perf_bug_detector::{
        AllocSite, LeaseOp, LeaseOpKind, LoopAllocKind, LoopBodySummary, NestedScanSite,
        PortCallSite, PortCallTransport, SourceSpan,
    };

    let mut summaries: Vec<LoopBodySummary> = Vec::new();
    let mut current_fn = "module_root".to_string();
    let mut current_summary = LoopBodySummary::new(&current_fn, "fn_body", 0);
    let mut brace_depth: usize = 0;
    let mut loop_stack: Vec<(usize, String, String)> = Vec::new();
    let mut preallocated: BTreeSet<String> = BTreeSet::new();
    let mut pending_cap: Option<u64> = None;

    for (idx, raw_line) in src.lines().enumerate() {
        let trimmed = raw_line.trim();
        let line_num = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }

        if let Some(cap) = parse_zone_a_cap_annotation(trimmed) {
            pending_cap = Some(cap);
        }

        if trimmed.contains("with_capacity(")
            && let Some(binding) = extract_binding_name_before_eq(trimmed) {
                preallocated.insert(binding.clone());
                current_summary.preallocated_bindings.insert(binding);
            }

        if let Some(fn_name) = extract_ident_after_prefix(trimmed, "fn ")
            .or_else(|| extract_ident_after_prefix(trimmed, "pub fn "))
            .or_else(|| extract_ident_after_prefix(trimmed, "decide "))
        {
            if !current_summary.port_calls.is_empty()
                || !current_summary.allocations.is_empty()
                || !current_summary.nested_scans.is_empty()
                || !current_summary.lease_ops.is_empty()
            {
                summaries.push(current_summary);
            }
            current_fn = fn_name;
            loop_stack.clear();
            preallocated.clear();
            current_summary = LoopBodySummary::new(&current_fn, "fn_body", 0);
        }

        let opens_for = trimmed.starts_with("for ");
        let opens_while = trimmed.starts_with("while ");
        let opens_loop = trimmed.starts_with("loop ") || trimmed == "loop {";
        if opens_for || opens_while || opens_loop {
            if !current_summary.port_calls.is_empty()
                || !current_summary.allocations.is_empty()
                || !current_summary.nested_scans.is_empty()
                || !current_summary.lease_ops.is_empty()
                || current_summary.nesting_depth > 0
            {
                summaries.push(current_summary);
            }

            let mut iter_var = "item".to_string();
            let mut collection = "items".to_string();
            if opens_for
                && let Some(rest) = trimmed.strip_prefix("for ")
                    && let Some((lhs, rhs)) = rest.split_once(" in ") {
                        let v = lhs.trim();
                        if !v.is_empty() {
                            iter_var = v.to_string();
                        }
                        let col = rhs.trim_end_matches('{').trim();
                        if !col.is_empty() {
                            collection = col.to_string();
                        }
                    }

            let outer_info = loop_stack.last().cloned();
            loop_stack.push((brace_depth, iter_var.clone(), collection.clone()));
            let depth = u32::try_from(loop_stack.len()).unwrap_or(u32::MAX);
            let label = format!("loop_{}_{}", line_num, iter_var);
            current_summary = LoopBodySummary::new(&current_fn, label, depth);
            current_summary.zone_a_loop_cap = pending_cap.take();
            current_summary.preallocated_bindings = preallocated.clone();

            if depth >= 2
                && let Some((_, outer_var, outer_col)) = outer_info {
                    current_summary.nested_scans.push(NestedScanSite {
                        outer_iter_var: outer_var,
                        outer_collection: outer_col,
                        inner_iter_var: iter_var,
                        inner_collection: collection,
                        join_predicate: "nested_scan".to_string(),
                        uses_indexed_lookup: trimmed.contains("BTreeMap")
                            || trimmed.contains("BTreeSet"),
                        inner_static_cap: current_summary.zone_a_loop_cap,
                        span: SourceSpan::new(file_name, line_num, 1),
                    });
                }
        }

        if current_summary.nesting_depth > 0 {
            let port_candidates: [(&str, PortCallTransport); 4] = [
                ("db.", PortCallTransport::Db),
                ("http.", PortCallTransport::Http),
                ("rpc.", PortCallTransport::Rpc),
                ("port.", PortCallTransport::Db),
            ];
            for (prefix, transport) in port_candidates {
                if let Some((port_name, method_name, key_expr)) =
                    extract_method_call_parts(trimmed, prefix)
                {
                    let is_batched = method_name.contains("batch");
                    current_summary.port_calls.push(PortCallSite {
                        port_name,
                        method_name,
                        transport,
                        is_batched,
                        key_expr,
                        span: SourceSpan::new(file_name, line_num, 1),
                    });
                    break;
                }
            }

            let alloc_kind = if trimmed.contains(".push_str(") {
                Some(LoopAllocKind::StringPushStr)
            } else if trimmed.contains(".push(") {
                Some(LoopAllocKind::VecPush)
            } else if trimmed.contains("Vec::new(") {
                Some(LoopAllocKind::VecNew)
            } else if trimmed.contains("String::from(") {
                Some(LoopAllocKind::StringFrom)
            } else if trimmed.contains(".insert(") {
                Some(LoopAllocKind::BTreeInsert)
            } else {
                None
            };
            if let Some(kind) = alloc_kind {
                let target_binding = extract_binding_name_before_eq(trimmed)
                    .unwrap_or_else(|| "loop_buf".to_string());
                current_summary.allocations.push(AllocSite {
                    target_binding,
                    kind,
                    has_with_capacity: trimmed.contains("with_capacity("),
                    zone_a_cap_bound: pending_cap,
                    span: SourceSpan::new(file_name, line_num, 1),
                });
            }
        }

        if trimmed.contains("acquire(") {
            let lease_id = extract_binding_name_before_eq(trimmed)
                .unwrap_or_else(|| format!("lease_{line_num}"));
            current_summary.lease_ops.push(LeaseOp {
                lease_id,
                resource_kind: "ResourceLease".to_string(),
                op: LeaseOpKind::Acquire,
                scoped_within_guard: trimmed.starts_with("within "),
                span: SourceSpan::new(file_name, line_num, 1),
            });
        } else if trimmed.contains("release(") {
            let lease_id = if let Some((_, after)) = trimmed.split_once("release(") {
                let arg = after.split_once(')').map_or(after, |(a, _)| a).trim();
                if arg.is_empty() {
                    format!("lease_{line_num}")
                } else {
                    arg.to_string()
                }
            } else {
                format!("lease_{line_num}")
            };
            current_summary.lease_ops.push(LeaseOp {
                lease_id,
                resource_kind: "ResourceLease".to_string(),
                op: LeaseOpKind::Release,
                scoped_within_guard: false,
                span: SourceSpan::new(file_name, line_num, 1),
            });
        }

        let opens = trimmed.matches('{').count();
        let closes = trimmed.matches('}').count();
        brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);
        while let Some((open_depth, _, _)) = loop_stack.last() {
            if brace_depth <= *open_depth && closes > 0 {
                loop_stack.pop();
            } else {
                break;
            }
        }
    }

    summaries.push(current_summary);
    summaries
}

fn parse_attr_u32(line: &str, key: &str) -> Option<u32> {
    let (_, rest) = line.split_once(key)?;
    let mut digits = String::new();
    for ch in rest.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            break;
        }
    }
    digits.parse::<u32>().ok()
}

fn parse_attr_token(line: &str, key: &str) -> Option<String> {
    let (_, rest) = line.split_once(key)?;
    let mut token = String::new();
    for ch in rest.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '/' | ':' | '.') {
            token.push(ch);
        } else {
            break;
        }
    }
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

fn extract_world_betterment_inputs(
    file_name: &str,
    src: &str,
) -> (
    Vec<gift_v1_frontend::world_betterment_audit::DataFieldPolicy>,
    Vec<gift_v1_frontend::world_betterment_audit::SinkWrite>,
    u64,
    u64,
    u64,
    Vec<gift_v1_frontend::world_betterment_audit::AutomatedDecisionSpec>,
) {
    use gift_v1_frontend::world_betterment_audit::{
        AutomatedDecisionSpec, DataClassification, DataFieldPolicy, DecisionDomain,
        GFTREC01_TRACE_MAGIC, SinkKind, SinkWrite,
    };

    let mut fields: Vec<DataFieldPolicy> = Vec::new();
    let mut sinks: Vec<SinkWrite> = Vec::new();
    let mut decisions: Vec<AutomatedDecisionSpec> = Vec::new();
    let mut code_lines: u64 = 0;
    let mut heap_allocs_per_op: u64 = 0;
    let mut pending_domain: Option<DecisionDomain> = None;
    let has_gftrec01 = src.contains(GFTREC01_TRACE_MAGIC);

    for (idx, raw_line) in src.lines().enumerate() {
        let trimmed = raw_line.trim();
        let line_num = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        code_lines = code_lines.saturating_add(1);

        if (trimmed.contains("Vec::new(")
            || trimmed.contains("String::from(")
            || trimmed.contains(".push("))
            && !trimmed.contains("@cap(")
            && !trimmed.contains("with_capacity(")
        {
            heap_allocs_per_op = heap_allocs_per_op.saturating_add(1);
        }

        if trimmed.contains("@domain(Finance)") {
            pending_domain = Some(DecisionDomain::Finance);
        } else if trimmed.contains("@domain(Healthcare)") {
            pending_domain = Some(DecisionDomain::Healthcare);
        } else if trimmed.contains("@domain(PublicInfra)") {
            pending_domain = Some(DecisionDomain::PublicInfra);
        } else if trimmed.contains("@domain(Entertainment)") {
            pending_domain = Some(DecisionDomain::Entertainment);
        } else if trimmed.contains("@domain(General)") {
            pending_domain = Some(DecisionDomain::General);
        }

        let classification = if trimmed.contains("@pii") {
            Some(DataClassification::Pii)
        } else if trimmed.contains("@secret") {
            Some(DataClassification::Secret)
        } else if trimmed.contains("@internal") {
            Some(DataClassification::Internal)
        } else if trimmed.contains("@public") {
            Some(DataClassification::Public)
        } else {
            None
        };
        if let Some(class) = classification {
            let field_name = if let Some((lhs, _)) = trimmed.split_once(':') {
                let mut candidate = String::new();
                for tok in lhs.split_whitespace() {
                    if !tok.starts_with('@') {
                        candidate = tok.to_string();
                    }
                }
                if candidate.is_empty() {
                    format!("field_{line_num}")
                } else {
                    candidate
                }
            } else {
                format!("field_{line_num}")
            };
            fields.push(DataFieldPolicy {
                field_name,
                classification: class,
                persisted: trimmed.contains("@persisted"),
                retention_ttl_days: parse_attr_u32(trimmed, "ttl="),
                crypto_shred_key_id: parse_attr_token(trimmed, "shred_key="),
                source_span: format!("{file_name}:{line_num}:1"),
            });
        }

        if let Some(fn_name) = extract_ident_after_prefix(trimmed, "decide ")
            .or_else(|| extract_ident_after_prefix(trimmed, "fn "))
            .or_else(|| extract_ident_after_prefix(trimmed, "pub fn "))
        {
            let domain = pending_domain.take().unwrap_or(DecisionDomain::General);
            decisions.push(AutomatedDecisionSpec {
                function_name: fn_name,
                domain,
                emits_causal_trace: has_gftrec01,
                trace_format_magic: if has_gftrec01 {
                    Some(GFTREC01_TRACE_MAGIC.to_string())
                } else {
                    None
                },
                deterministic_replay_verified: has_gftrec01,
                source_span: format!("{file_name}:{line_num}:1"),
            });
        }
    }

    for (idx, raw_line) in src.lines().enumerate() {
        let trimmed = raw_line.trim();
        let line_num = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        let sink_kind = if trimmed.contains("log(") || trimmed.contains("Log::") {
            Some(SinkKind::Log)
        } else if trimmed.contains("metric(") || trimmed.contains("Metric::") {
            Some(SinkKind::Metric)
        } else if trimmed.contains("error(") || trimmed.contains("ErrorMessage::") {
            Some(SinkKind::ErrorMessage)
        } else if trimmed.contains("encrypted_store(") {
            Some(SinkKind::EncryptedStorage)
        } else if trimmed.contains("redacted_audit(") {
            Some(SinkKind::RedactedAudit)
        } else {
            None
        };
        if let Some(sink) = sink_kind {
            for field in &fields {
                if trimmed.contains(&field.field_name) {
                    sinks.push(SinkWrite {
                        field_name: field.field_name.clone(),
                        sink,
                        call_site: format!("{file_name}:{line_num}:1"),
                    });
                }
            }
        }
    }

    let cycles_per_op = code_lines.max(1).saturating_mul(25);
    let ops_per_day: u64 = 1_000_000;
    (
        fields,
        sinks,
        cycles_per_op,
        heap_allocs_per_op,
        ops_per_day,
        decisions,
    )
}

fn execute_extended_audit(parsed: &ExtendedAuditArgs) -> Result<(String, bool), (u8, String)> {
    execute_extended_audit_with_config(parsed, AuditOpsLimitsConfig::default())
}

fn execute_extended_audit_with_config(
    parsed: &ExtendedAuditArgs,
    cfg: AuditOpsLimitsConfig,
) -> Result<(String, bool), (u8, String)> {
    let src = gift_cli::read_file_to_string_bounded(&parsed.file, cfg.max_file_bytes).map_err(
        |e| {
            (
                1u8,
                format!("error: failed to read `{}`: {e}", parsed.file.display()),
            )
        },
    )?;
    let file_name = parsed.file.display().to_string();

    let mut report_map = serde_json::Map::new();
    let mut all_passed = true;
    report_map.insert(
        "file".to_string(),
        serde_json::Value::String(file_name.clone()),
    );

    if parsed.world_audit {
        let (fields, sinks, cycles_per_op, heap_allocs_per_op, ops_per_day, decisions) =
            extract_world_betterment_inputs(&file_name, &src);
        let world_report =
            gift_v1_frontend::world_betterment_audit::run_world_betterment_audit(
                &fields,
                &sinks,
                cycles_per_op,
                heap_allocs_per_op,
                ops_per_day,
                &decisions,
            );
        if !world_report.overall_passed {
            all_passed = false;
        }
        let world_val = serde_json::to_value(&world_report).map_err(|e| {
            (
                1u8,
                format!("error: failed to serialize world-betterment audit report: {e}"),
            )
        })?;
        report_map.insert("world_betterment_audit".to_string(), world_val);
    }

    if parsed.perf_bugs {
        let summaries = extract_perf_loop_summaries(&file_name, &src);
        let perf_report =
            gift_v1_frontend::auto_perf_bug_detector::detect_perf_bugs_in_ir(&summaries);
        if !perf_report.is_clean {
            all_passed = false;
        }
        let perf_val = serde_json::json!({
            "is_clean": perf_report.is_clean,
            "analyzed_scopes": perf_report.analyzed_scopes,
            "total_bugs": perf_report.total_bugs(),
            "counts_by_kind": perf_report.counts_by_kind,
            "diagnostics": perf_report.diagnostics,
            "summary": perf_report.render_summary(),
        });
        report_map.insert("perf_bugs".to_string(), perf_val);
    }

    if parsed.fmt_check {
        let formatted = gift_v1_frontend::canonical_formatter::format_p1_canonical(&src);
        let idempotence =
            gift_v1_frontend::canonical_formatter::verify_format_idempotence(&src);
        let already_canonical = formatted == src;
        let idempotent = idempotence.is_ok();
        let fmt_passed = if parsed.strict {
            idempotent && already_canonical
        } else {
            idempotent
        };
        if !fmt_passed {
            all_passed = false;
        }
        let fmt_val = serde_json::json!({
            "indent_spaces": gift_v1_frontend::canonical_formatter::P1_CANONICAL_INDENT_SPACES,
            "already_canonical": already_canonical,
            "idempotent": idempotent,
            "idempotence_error": idempotence.err(),
            "source_bytes": src.len(),
            "formatted_bytes": formatted.len(),
        });
        report_map.insert("canonical_formatter".to_string(), fmt_val);
    }

    report_map.insert("ok".to_string(), serde_json::Value::Bool(all_passed));
    let payload = serde_json::Value::Object(report_map);
    let json = if all_passed {
        wrap_json_envelope_ok("audit", payload)?
    } else {
        wrap_json_envelope_err(
            "audit",
            payload,
            vec![CliDiagnosticEntry::new(
                ERR_E_AUDIT_EXTENDED,
                "error",
                "extended audit checks reported violations",
            )],
        )?
    };
    Ok((json, all_passed))
}

fn handle_audit(args: &[String]) -> ExitCode {
    if has_extended_audit_flag(args) {
        let parsed = match parse_extended_audit_args(args) {
            Ok(Some(p)) => p,
            Ok(None) => {
                return match write_stdout_line(AUDIT_EXTENDED_USAGE) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            Err(msg) => {
                write_stderr_line(&msg);
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
        };

        return match execute_extended_audit(&parsed) {
            Ok((json, passed)) => {
                if let Err(code) = write_stdout_line(&json) {
                    return code;
                }
                if passed {
                    GiftExitCode::Ok.to_exit_code()
                } else {
                    GiftExitCode::Failure.to_exit_code()
                }
            }
            Err((code, msg)) => {
                write_stderr_line(&msg);
                exit_from_u8(code)
            }
        };
    }

    let parsed = match parse_audit_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(AUDIT_USAGE) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    match execute_audit(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                GiftExitCode::Ok.to_exit_code()
            } else {
                GiftExitCode::Failure.to_exit_code()
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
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

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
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
    execute_multitarget_with_config(parsed, AuditOpsLimitsConfig::default())
}

fn execute_multitarget_with_config(
    parsed: &MultitargetArgs,
    cfg: AuditOpsLimitsConfig,
) -> Result<String, (u8, String)> {
    let src = gift_cli::read_file_to_string_bounded(&parsed.file, cfg.max_file_bytes).map_err(
        |e| {
            (
                1u8,
                format!("error: failed to read `{}`: {e}", parsed.file.display()),
            )
        },
    )?;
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
                out_dir.join("rust0").join(MANIFEST_CARGO_TOML),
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
        "target_derived_stack_bound_bytes": cfg.target_derived_stack_bound_bytes,
        "stack_bound_label": "target-derived stack bound",
        "ptr4_within_target_stack_bound": bundle.max_stack_bytes_ptr4 <= cfg.target_derived_stack_bound_bytes,
        "ptr4_within_16kib_budget": bundle.max_stack_bytes_ptr4 <= cfg.target_derived_stack_bound_bytes,
        "openapi_3_1_bytes": bundle.openapi_json.len(),
        "protobuf_v3_bytes": bundle.protobuf_proto.len(),
        "typescript_dts_bytes": bundle.typescript_dts.len(),
        "python_pyi_bytes": bundle.python_pyi.len(),
        "written_files": written_files,
    });
    wrap_json_envelope_ok("multitarget", report)
}

fn handle_multitarget(args: &[String]) -> ExitCode {
    let parsed = match parse_multitarget_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(MULTITARGET_USAGE) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    match execute_multitarget(&parsed) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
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

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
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
    execute_dst_with_config(parsed, AuditOpsLimitsConfig::default())
}

fn execute_dst_with_config(
    parsed: &DstArgs,
    cfg: AuditOpsLimitsConfig,
) -> Result<(String, bool), (u8, String)> {
    let src = gift_cli::read_file_to_string_bounded(&parsed.file, cfg.max_file_bytes).map_err(
        |e| {
            (
                1u8,
                format!("error: failed to read `{}`: {e}", parsed.file.display()),
            )
        },
    )?;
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
    let json = if rep.all_invariants_held {
        wrap_json_envelope_ok("dst", report)?
    } else {
        wrap_json_envelope_err(
            "dst",
            report,
            vec![CliDiagnosticEntry::new(
                ERR_E_DST_INVARIANT,
                "error",
                "DST invariant violation detected",
            )],
        )?
    };
    Ok((json, rep.all_invariants_held))
}

fn handle_dst(args: &[String]) -> ExitCode {
    let parsed = match parse_dst_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(DST_USAGE) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    match execute_dst(&parsed) {
        Ok((json, held)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if held {
                GiftExitCode::Ok.to_exit_code()
            } else {
                GiftExitCode::Failure.to_exit_code()
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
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

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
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
        let cargo_path = out_dir.join(MANIFEST_CARGO_TOML);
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
    wrap_json_envelope_ok("hygiene", summary)
}

fn handle_hygiene(args: &[String]) -> ExitCode {
    let parsed = match parse_hygiene_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(HYGIENE_USAGE) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    match execute_hygiene(&parsed) {
        Ok(json) => match write_stdout_line(&json) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        },
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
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

    let json = if report.all_passed {
        wrap_json_envelope_ok("self-host", summary)?
    } else {
        wrap_json_envelope_err(
            "self-host",
            summary,
            vec![CliDiagnosticEntry::new(
                ERR_E_SELF_HOST_FAILED,
                "error",
                "self-host suite reported failures",
            )],
        )?
    };
    Ok((json, report.all_passed))
}

fn handle_self_host(args: &[String]) -> ExitCode {
    if matches!(args, [arg] if arg == "-h" || arg == "--help") {
        return match write_stdout_line(SELF_HOST_USAGE) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        };
    }
    if !args.is_empty() {
        write_stderr_line("error: `giftc self-host` does not accept arguments");
        return GiftExitCode::UsageOrIo.to_exit_code();
    }

    match execute_self_host() {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                GiftExitCode::Ok.to_exit_code()
            } else {
                GiftExitCode::Failure.to_exit_code()
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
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

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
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
        && report.state_align_bytes == core::mem::align_of::<i128>();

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

    let json = if passed {
        wrap_json_envelope_ok("perf", summary)?
    } else {
        wrap_json_envelope_err(
            "perf",
            summary,
            vec![CliDiagnosticEntry::new(
                ERR_E_PERF_FAILED,
                "error",
                "live perf verification gate failed",
            )],
        )?
    };
    Ok((json, passed))
}

fn handle_perf(args: &[String]) -> ExitCode {
    let parsed = match parse_perf_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(PERF_USAGE) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    match execute_perf(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                GiftExitCode::Ok.to_exit_code()
            } else {
                GiftExitCode::Failure.to_exit_code()
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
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
    target_derived_stack_bound_bytes: usize,
    stack_bound_label: &'static str,
    within_target_stack_bound: bool,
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
    execute_nostd_check_with_config(parsed, AuditOpsLimitsConfig::default())
}

fn execute_nostd_check_with_config(
    parsed: &NostdCheckArgs,
    cfg: AuditOpsLimitsConfig,
) -> Result<(String, bool), (u8, String)> {
    let report = if let [single_path] = parsed.inputs.as_slice()
        && single_path.is_file()
    {
        let source =
            gift_cli::read_file_to_string_bounded(single_path, cfg.max_file_bytes).map_err(
                |e| {
                    (
                        1u8,
                        format!("error: failed to read `{}`: {e}", single_path.display()),
                    )
                },
            )?;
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

    let within_target_stack_bound =
        report.max_stack_bytes_ptr4 <= cfg.target_derived_stack_bound_bytes;
    let passed = report.rust0_lib_compiled_clean
        && report.nostd_lib_compiled_clean
        && report.forbid_unsafe_verified
        && report.nostd_attribute_verified
        && within_target_stack_bound
        && report.diagnostics.is_empty();

    let summary = NostdCheckSummary {
        ok: passed,
        project_name: report.project_name,
        rust0_lib_compiled_clean: report.rust0_lib_compiled_clean,
        nostd_lib_compiled_clean: report.nostd_lib_compiled_clean,
        forbid_unsafe_verified: report.forbid_unsafe_verified,
        nostd_attribute_verified: report.nostd_attribute_verified,
        max_stack_bytes_ptr4: report.max_stack_bytes_ptr4,
        target_derived_stack_bound_bytes: cfg.target_derived_stack_bound_bytes,
        stack_bound_label: "target-derived stack bound",
        within_target_stack_bound,
        within_16kib_stack_budget: within_target_stack_bound,
        diagnostics: report.diagnostics,
    };

    let json = if passed {
        wrap_json_envelope_ok("nostd-check", summary)?
    } else {
        wrap_json_envelope_err(
            "nostd-check",
            summary,
            vec![CliDiagnosticEntry::new(
                ERR_E_NOSTD_CHECK_FAILED,
                "error",
                "nostd check reported violations",
            )],
        )?
    };
    Ok((json, passed))
}

fn handle_nostd_check(args: &[String]) -> ExitCode {
    let parsed = match parse_nostd_check_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(NOSTD_CHECK_USAGE) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    match execute_nostd_check(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                GiftExitCode::Ok.to_exit_code()
            } else {
                GiftExitCode::Failure.to_exit_code()
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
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

    while let Some(arg) = args.get(idx) {
        match arg.as_str() {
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

            let json = if all_three_engine_bit_exact {
                wrap_json_envelope_ok("cross-crate", summary)?
            } else {
                wrap_json_envelope_err(
                    "cross-crate",
                    summary,
                    vec![CliDiagnosticEntry::new(
                        ERR_E_CROSS_CRATE_DIVERGENCE,
                        "error",
                        "three-engine cross-crate batch divergence",
                    )],
                )?
            };
            Ok((json, all_three_engine_bit_exact))
        }
        CrossCrateMode::SingleFile(file_path) => {
            let limits = AuditOpsLimitsConfig::default();
            let source = gift_cli::read_file_to_string_bounded(file_path, limits.max_file_bytes)
                .map_err(|e| {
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

            let json = if passed {
                wrap_json_envelope_ok("cross-crate", summary)?
            } else {
                wrap_json_envelope_err(
                    "cross-crate",
                    summary,
                    vec![CliDiagnosticEntry::new(
                        ERR_E_CROSS_CRATE_DIVERGENCE,
                        "error",
                        "three-engine cross-crate single-file divergence",
                    )],
                )?
            };
            Ok((json, passed))
        }
    }
}

fn handle_cross_crate(args: &[String]) -> ExitCode {
    let parsed = match parse_cross_crate_args(args) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return match write_stdout_line(CROSS_CRATE_USAGE) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        Err(msg) => {
            write_stderr_line(&msg);
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };

    match execute_cross_crate(&parsed) {
        Ok((json, passed)) => {
            if let Err(code) = write_stdout_line(&json) {
                return code;
            }
            if passed {
                GiftExitCode::Ok.to_exit_code()
            } else {
                GiftExitCode::Failure.to_exit_code()
            }
        }
        Err((code, msg)) => {
            write_stderr_line(&msg);
            exit_from_u8(code)
        }
    }
}


fn handle_pareto(args: &[String]) -> ExitCode {
    let mut self_test = false;
    let mut file_path: Option<PathBuf> = None;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                return match write_stdout_line(
                    "USAGE: giftc pareto <file.gift> | giftc pareto --self-test",
                ) {
                    Ok(()) => GiftExitCode::Ok.to_exit_code(),
                    Err(code) => code,
                };
            }
            "--self-test" => self_test = true,
            s if s.starts_with('-') => {
                write_stderr_line(&format!("error: unknown option `{s}` for `giftc pareto`"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
            s => {
                if file_path.is_some() {
                    write_stderr_line(&format!("error: unexpected extra argument `{s}`"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
                file_path = Some(PathBuf::from(s));
            }
        }
    }

    if self_test && file_path.is_some() {
        write_stderr_line(
            "error: `--self-test` cannot be combined with a `<file.gift>` path for `giftc pareto`",
        );
        return GiftExitCode::UsageOrIo.to_exit_code();
    }

    if !self_test && file_path.is_none() {
        write_stderr_line(
            "error: missing <file.gift> argument for `giftc pareto` (pass `--self-test` to run built-in sample)",
        );
        return GiftExitCode::UsageOrIo.to_exit_code();
    }

    let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();

    if let Some(path) = file_path {
        let limits = AuditOpsLimitsConfig::default();
        let src = match gift_cli::read_file_to_string_bounded(&path, limits.max_file_bytes) {
            Ok(s) => s,
            Err(e) => {
                write_stderr_line(&format!(
                    "{ERR_E_IO_READ}: failed to read `{}`: {e}",
                    path.display()
                ));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
        };
        let module_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("pareto_file");
        let p1_report = match frontend.check_p1_end_to_end(module_name, &src) {
            Ok(rep) => rep,
            Err(errs) => {
                write_stderr_line(&format!("error: pareto P-1 check failed: {}", errs.join("; ")));
                return GiftExitCode::Failure.to_exit_code();
            }
        };
        let bw = gift_v1_frontend::stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(&src)
            .ok();
        let report = serde_json::json!({
            "ok": true,
            "mode": "file",
            "file": path.display().to_string(),
            "frontend": "p1_canonical",
            "keyword_budget": gift_v1_frontend::canonical_ir::P1_KEYWORD_BUDGET,
            "global_keywords": gift_v1_frontend::canonical_ir::P1_GLOBAL_KEYWORDS.len(),
            "contextual_keywords": gift_v1_frontend::canonical_ir::P1_CONTEXTUAL_KEYWORDS.len(),
            "loop_domain_keywords": gift_v1_frontend::canonical_ir::P1_LOOP_DOMAIN_KEYWORDS.len(),
            "grammar_productions": gift_v1_frontend::unified_cst::GRAMMAR_PRODUCTION_COUNT,
            "wall2_tag": p1_report.wall2_tag,
            "mir_stack_bytes": p1_report.mir_stack_bytes,
            "bitwidth_optimal_packed_bytes": bw.as_ref().map(|b| b.optimal_packed_bytes),
            "bitwidth_memory_saved_vs_i64_bps": bw.as_ref().map(|b| b.memory_saved_vs_i64_bps),
        });
        let json = match GiftCliJsonEnvelope::ok_json("pareto", report).to_pretty_json() {
            Ok(s) => s,
            Err(e) => {
                write_stderr_line(&format!("{ERR_E_CLI_JSON}: {e}"));
                return GiftExitCode::UsageOrIo.to_exit_code();
            }
        };
        return match write_stdout_line(&json) {
            Ok(()) => GiftExitCode::Ok.to_exit_code(),
            Err(code) => code,
        };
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
    let p1_report = match frontend.check_p1_end_to_end("pareto_p1_canonical", P1_PARETO_SAMPLE) {
        Ok(rep) => rep,
        Err(errs) => {
            write_stderr_line(&format!("error: pareto P-1 check failed: {}", errs.join("; ")));
            return GiftExitCode::Failure.to_exit_code();
        }
    };
    let bw = match gift_v1_frontend::stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(
        BITWIDTH_PARETO_SAMPLE,
    ) {
        Ok(cg) => cg,
        Err(e) => {
            write_stderr_line(&format!("error: pareto bitwidth synthesis failed: {e}"));
            return GiftExitCode::Failure.to_exit_code();
        }
    };
    let report = serde_json::json!({
        "ok": true,
        "mode": "self_test",
        "frontend": "p1_canonical",
        "keyword_budget": gift_v1_frontend::canonical_ir::P1_KEYWORD_BUDGET,
        "global_keywords": gift_v1_frontend::canonical_ir::P1_GLOBAL_KEYWORDS.len(),
        "contextual_keywords": gift_v1_frontend::canonical_ir::P1_CONTEXTUAL_KEYWORDS.len(),
        "loop_domain_keywords": gift_v1_frontend::canonical_ir::P1_LOOP_DOMAIN_KEYWORDS.len(),
        "grammar_productions": gift_v1_frontend::unified_cst::GRAMMAR_PRODUCTION_COUNT,
        "wall2_tag": p1_report.wall2_tag,
        "mir_stack_bytes": p1_report.mir_stack_bytes,
        "bitwidth_optimal_packed_bytes": bw.optimal_packed_bytes,
        "bitwidth_memory_saved_vs_i64_bps": bw.memory_saved_vs_i64_bps,
    });
    let json = match GiftCliJsonEnvelope::ok_json("pareto", report).to_pretty_json() {
        Ok(s) => s,
        Err(e) => {
            write_stderr_line(&format!("{ERR_E_CLI_JSON}: {e}"));
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };
    match write_stdout_line(&json) {
        Ok(()) => GiftExitCode::Ok.to_exit_code(),
        Err(code) => code,
    }
}

fn handle_bitwidth(args: &[String]) -> ExitCode {
    let file_arg = match args {
        [arg] if arg == "-h" || arg == "--help" => {
            return match write_stdout_line("USAGE: giftc bitwidth <file.gift>") {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            };
        }
        [arg] if !arg.starts_with('-') => arg,
        _ => {
            write_stderr_line("error: `giftc bitwidth` expects exactly one <file.gift> argument");
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };
    let limits = AuditOpsLimitsConfig::default();
    let src = match gift_cli::read_file_to_string_bounded(
        std::path::Path::new(file_arg),
        limits.max_file_bytes,
    ) {
        Ok(s) => s,
        Err(e) => {
            write_stderr_line(&format!("error: failed to read `{file_arg}`: {e}"));
            return GiftExitCode::UsageOrIo.to_exit_code();
        }
    };
    match gift_v1_frontend::stage6_bitwidth_bridge::verify_bitwidth_layout_live_rustc(&src) {
        Ok(report) => {
            let json = match GiftCliJsonEnvelope::ok_json("bitwidth", report).to_pretty_json() {
                Ok(s) => s,
                Err(e) => {
                    write_stderr_line(&format!("{ERR_E_CLI_JSON}: {e}"));
                    return GiftExitCode::UsageOrIo.to_exit_code();
                }
            };
            match write_stdout_line(&json) {
                Ok(()) => GiftExitCode::Ok.to_exit_code(),
                Err(code) => code,
            }
        }
        Err(e) => {
            write_stderr_line(&format!("error: bitwidth proof failed: {e}"));
            GiftExitCode::Failure.to_exit_code()
        }
    }
}
