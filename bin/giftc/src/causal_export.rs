// SPDX-License-Identifier: MPL-2.0
//! Cross-layer causal quadruple (`gift.causal_quadruple.v1`) JSONL exporter and
//! `--llm-compact` diagnostic/patch formatter for `giftc`.
//!
//! Strictly `#![forbid(unsafe_code)]`, zero external JSON dependencies, and
//! deterministic key/record ordering.

use std::fmt::Write as _;

use gift_codegen::{
    persisted_cps_emit::{CpsEmitConfig, analyze_live_across_yield},
    regalloc::ALLOCATABLE_REGS,
    ssa_graph_color::allocate_registers_irc,
};
use gift_ir::{
    diag::{DiagSeverity, Diagnostic},
    hash::Sha256,
    liveness_layout::plan_pettis_hansen_layout,
    module::UpqModule,
};
use gift_verify::range_cert::derive_verified_ranges;

/// Optimization counters captured across the `giftc inspect` pipeline.
#[derive(Debug, Clone, Copy, Default)]
pub struct OptDeltaSnapshot {
    pub ipo_inlined: usize,
    pub sccp_changes: usize,
    pub gvn_eliminated: usize,
    pub egraph_rewrites: usize,
    pub gcm_hoisted: usize,
    pub gcm_sunk: usize,
    pub slp_packs: usize,
    pub dce_eliminated: usize,
}

/// Optional verification proof summary attached to exported causal quadruples.
#[derive(Debug, Clone)]
pub struct CausalVerifyInfo {
    pub obligations_total: usize,
    pub obligations_proved: usize,
    pub gfc3_cert_sha256: String,
    pub gfc3_bytes: usize,
    pub vc_sha256: String,
}

/// Computes lowercase 64-hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    bytes_to_hex(&h.finalize())
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Escapes a string as a valid RFC-8259 JSON string literal (including quotes).
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn byte_offset_to_line_col_utf16(src: &str, byte_off: usize) -> (u32, u32) {
    let clamped = byte_off.min(src.len());
    let mut line = 0u32;
    let mut utf16_col = 0u32;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line = line.saturating_add(1);
            utf16_col = 0;
        } else {
            utf16_col = utf16_col.saturating_add(u32::try_from(ch.len_utf16()).unwrap_or(1));
        }
    }
    (line, utf16_col)
}

fn byte_offset_to_1based_line_col(src: &str, byte_off: usize) -> (u32, u32) {
    let (l0, c0) = byte_offset_to_line_col_utf16(src, byte_off);
    (l0.saturating_add(1), c0.saturating_add(1))
}

fn escape_pipe_field(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('\r', "")
        .replace('\n', "\\n")
}

/// Formats a clean `--llm-compact` `OK` summary line.
#[must_use]
pub fn format_llm_compact_ok(
    cmd: &str,
    path: &str,
    fns: usize,
    tys: usize,
    nodes: usize,
    warns: usize,
) -> String {
    format!(
        "OK|{}|{}|fn={fns}|ty={tys}|node={nodes}|err=0|warn={warns}",
        escape_pipe_field(cmd),
        escape_pipe_field(path)
    )
}

/// Formats compiler diagnostics and `MachineApplicable` fix patches in `--llm-compact` format.
#[must_use]
pub fn format_llm_compact_diagnostics(path: &str, src: &str, diags: &[Diagnostic]) -> String {
    let mut lines = Vec::new();
    let esc_path = escape_pipe_field(path);
    for d in diags.iter().filter(|d| d.severity == DiagSeverity::Error) {
        let start = usize::try_from(d.span.start).unwrap_or(0).min(src.len());
        let end = usize::try_from(d.span.end)
            .unwrap_or(start)
            .clamp(start, src.len());
        let (l1, c1) = byte_offset_to_1based_line_col(src, start);
        let (l2, c2) = byte_offset_to_1based_line_col(src, end);
        lines.push(format!(
            "E|{esc_path}:{l1}:{c1}-{l2}:{c2}|b{start}..{end}|{}|{}",
            d.code.code_str(),
            escape_pipe_field(&d.message)
        ));
        if let Some(hint) = d
            .fix_hint
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty())
        {
            lines.push(format!(
                "P|b{start}..{end}|MachineApplicable|{}",
                escape_pipe_field(hint)
            ));
        }
    }
    if lines.is_empty() {
        format!("E|{esc_path}:1:1-1:1|b0..0|E-COMP-UNKNOWN|compilation failed")
    } else {
        lines.join("\n")
    }
}

/// Formats a single lex/parse failure message in `--llm-compact` format.
#[must_use]
pub fn format_llm_compact_single_error(
    path: &str,
    src: &str,
    byte_start: usize,
    byte_end: usize,
    code: &str,
    msg: &str,
    patch: Option<&str>,
) -> String {
    let start = byte_start.min(src.len());
    let end = byte_end.clamp(start, src.len());
    let (l1, c1) = byte_offset_to_1based_line_col(src, start);
    let (l2, c2) = byte_offset_to_1based_line_col(src, end);
    let mut out = format!(
        "E|{}:{l1}:{c1}-{l2}:{c2}|b{start}..{end}|{}|{}",
        escape_pipe_field(path),
        escape_pipe_field(code),
        escape_pipe_field(msg)
    );
    if let Some(rep) = patch.map(str::trim).filter(|p| !p.is_empty()) {
        let _ = write!(
            out,
            "\nP|b{start}..{end}|MachineApplicable|{}",
            escape_pipe_field(rep)
        );
    }
    out
}

/// Exports deterministic `gift.causal_quadruple.v1` JSONL records for `module`.
pub fn export_causal_quadruple_jsonl(
    path: &str,
    src: &str,
    module: &UpqModule,
    pre_opt_nodes: usize,
    opt: OptDeltaSnapshot,
    target_label: &str,
    toolchain_version: &str,
    verify_info: Option<&CausalVerifyInfo>,
    with_sidecar: bool,
) -> String {
    let mut out_lines = Vec::new();
    let gfi2_gua_sha256 = sha256_hex(
        format!(
            "{}:{}:{}",
            module.name,
            module.fn_sigs.len(),
            module.contracts.len()
        )
        .as_bytes(),
    );
    let gfi2_priv_sha256 = sha256_hex(src.as_bytes());
    let range_certs = derive_verified_ranges(module);

    let mut total_spans = 0u32;
    let mut arena_records: Vec<(u32, u32, String)> = Vec::new();
    let k_regs = ALLOCATABLE_REGS.len();

    for (idx, func) in module.functions.iter().enumerate() {
        total_spans =
            total_spans.saturating_add(u32::try_from(func.debug_spans.len()).unwrap_or(0));
        let fn_name = module
            .find_sig_by_id(func.fn_def_id)
            .map_or("anon", |s| s.name.as_str());
        let first_span = func.debug_spans.first().map_or((0usize, 0usize), |ds| {
            (
                usize::try_from(ds.start).unwrap_or(0).min(src.len()),
                usize::try_from(ds.end).unwrap_or(0).min(src.len()),
            )
        });
        let (byte_start, byte_end) = (first_span.0, first_span.1.max(first_span.0));
        let (u16_sl, u16_sc) = byte_offset_to_line_col_utf16(src, byte_start);
        let (u16_el, u16_ec) = byte_offset_to_line_col_utf16(src, byte_end);
        let excerpt = src.get(byte_start..byte_end).unwrap_or("");

        let declared_contracts_json = module
            .contracts
            .iter()
            .enumerate()
            .map(|(c_idx, c)| {
                let name_json = c
                    .name
                    .as_deref()
                    .map_or_else(|| String::from("null"), json_str);
                format!(
                    "{{\"kind\":{},\"name\":{name_json},\"expr_src\":{},\"span_id\":{c_idx}}}",
                    json_str(&c.kind),
                    json_str(&c.expr_src)
                )
            })
            .collect::<Vec<_>>()
            .join(",");

        let effects_json = module
            .effect_names
            .iter()
            .filter(|e| !e.is_empty())
            .map(|e| json_str(e))
            .collect::<Vec<_>>()
            .join(",");

        let l0_intent = format!(
            "{{\"symbol\":{},\"fn_def_id\":{},\"span_gftspan1\":{{\"file_id\":0,\"span_id\":{idx},\"byte_start\":{byte_start},\"byte_end\":{byte_end},\"utf16_start\":{{\"line\":{u16_sl},\"character\":{u16_sc}}},\"utf16_end\":{{\"line\":{u16_el},\"character\":{u16_ec}}}}},\"ast_kind\":\"FnDecl\",\"source_excerpt\":{},\"declared_contracts\":[{declared_contracts_json}],\"declared_effects\":[{effects_json}],\"decide_hint\":null}}",
            json_str(fn_name),
            func.fn_def_id,
            json_str(excerpt),
        );

        let type_refs_json = range_certs
            .ranges
            .iter()
            .take(8)
            .map(|r| {
                let cert_id = if r.proof_cert_id.is_empty() {
                    String::from("null")
                } else {
                    json_str(&r.proof_cert_id)
                };
                format!(
                    "{{\"node_id\":{},\"span_id\":0,\"surface_type\":\"I64\",\"verified_range\":{{\"min\":{},\"max\":{},\"proof_cert_id\":{cert_id}}},\"synthesized_repr\":\"I64\",\"bitwidth_saved_bits\":0}}",
                    r.node_id, r.min, r.max
                )
            })
            .collect::<Vec<_>>()
            .join(",");

        let l1_mid_ir_constraints = format!(
            "{{\"spine_epoch\":{},\"node_count_pre_opt\":{pre_opt_nodes},\"node_count_post_opt\":{},\"block_count\":{},\"opt_deltas\":{{\"ipo_inlined\":{},\"sccp_changes\":{},\"gvn_eliminated\":{},\"egraph_rewrites\":{},\"gcm_hoisted\":{},\"gcm_sunk\":{},\"slp_packs\":{},\"dce_eliminated\":{}}},\"type_refinements\":[{type_refs_json}],\"perceus_decisions\":[],\"constraints_smt\":[]}}",
            func.spine_epoch,
            func.node_count(),
            func.block_count(),
            opt.ipo_inlined,
            opt.sccp_changes,
            opt.gvn_eliminated,
            opt.egraph_rewrites,
            opt.gcm_hoisted,
            opt.gcm_sunk,
            opt.slp_packs,
            opt.dce_eliminated,
        );

        let l2_proof_counterexample = match verify_info {
            Some(vi) => format!(
                "{{\"verdict\":\"Proven\",\"proof_tier\":\"L2_ExportedVC\",\"gfc3_cert_sha256\":{},\"gfc3_bytes\":{},\"vc_sha256\":{},\"obligations_total\":{},\"obligations_proved\":{},\"decide_resolution\":{{\"hole_id\":null,\"status\":\"None\",\"unique_witness_expr\":null,\"ambiguous_witnesses\":[]}},\"marco_mus\":{{\"status\":\"NotInvoked\",\"oracle_queries\":0,\"muses\":[],\"mcses\":[],\"counterexample_model\":null}}}}",
                json_str(&vi.gfc3_cert_sha256),
                vi.gfc3_bytes,
                json_str(&vi.vc_sha256),
                vi.obligations_total,
                vi.obligations_proved,
            ),
            None => String::from(
                "{\"verdict\":\"Unchecked\",\"proof_tier\":\"None\",\"gfc3_cert_sha256\":null,\"gfc3_bytes\":0,\"vc_sha256\":null,\"obligations_total\":0,\"obligations_proved\":0,\"decide_resolution\":{\"hole_id\":null,\"status\":\"None\",\"unique_witness_expr\":null,\"ambiguous_witnesses\":[]},\"marco_mus\":{\"status\":\"NotInvoked\",\"oracle_queries\":0,\"muses\":[],\"mcses\":[],\"counterexample_model\":null}}",
            ),
        };

        let irc = allocate_registers_irc(func, k_regs);
        let hit_rate = irc
            .register_assigned
            .saturating_mul(100)
            .checked_div(irc.total_values)
            .unwrap_or(100);
        let layout = plan_pettis_hansen_layout(func);
        let (cps_resumable, cps_pts, cps_fields, cps_bytes) =
            match analyze_live_across_yield(func, &CpsEmitConfig::new(fn_name, 1)) {
                Ok(frame) if frame.liveness_converged => (
                    true,
                    frame.suspension_points.len(),
                    frame.live_fields.len(),
                    frame.struct_size_bytes,
                ),
                _ => (false, 0, 0, 0),
            };
        let static_ticks = u64::try_from(func.node_count()).unwrap_or(0);

        let l3_physical_cost_profile = format!(
            "{{\"target\":{},\"irc_regalloc\":{{\"k_regs\":{k_regs},\"hit_rate_pct\":{hit_rate},\"register_assigned\":{},\"total_values\":{},\"spill_slots\":{},\"actual_spills\":{},\"moves_coalesced\":{}}},\"layout_outlining\":{{\"ordered_blocks\":{},\"hot_fallthroughs\":{},\"cold_blocks_sunk\":{},\"outlined_spans\":[]}},\"memory_footprint\":{{\"stack_frame_bytes\":{},\"cps_resumable\":{cps_resumable},\"cps_suspension_points\":{cps_pts},\"cps_live_fields\":{cps_fields},\"cps_frame_bytes\":{cps_bytes},\"struct_packing_saved_bytes\":0,\"heap_alloc_sites\":0,\"reuse_sites\":0,\"cow_fallback_sites\":0}},\"cost_bounds\":{{\"static_cost_ticks\":{static_ticks},\"worst_case_fuel\":{static_ticks},\"calm_epoch_barriers\":0}}}}",
            json_str(target_label),
            irc.register_assigned,
            irc.total_values,
            irc.spill_slots,
            irc.actual_spills,
            irc.moves_coalesced,
            layout.ordered_blocks.len(),
            layout.fallthrough_edges,
            layout.cold_blocks.len(),
            irc.spill_slots.saturating_mul(8),
        );

        let canonical_payload = format!(
            "{{\"l0_intent\":{l0_intent},\"l1_mid_ir_constraints\":{l1_mid_ir_constraints},\"l2_proof_counterexample\":{l2_proof_counterexample},\"l3_physical_cost_profile\":{l3_physical_cost_profile}}}"
        );
        let quadruple_id = format!("sha256:{}", sha256_hex(canonical_payload.as_bytes()));

        let line = format!(
            "{{\"schema_version\":\"gift.causal_quadruple.v1\",\"quadruple_id\":{},\"toolchain_version\":{},\"unit_kind\":\"function\",\"module\":{{\"name\":{},\"uri\":{},\"gfi2_gua_sha256\":{},\"gfi2_priv_sha256\":{},\"zone\":\"ZoneA\"}},\"l0_intent\":{l0_intent},\"l1_mid_ir_constraints\":{l1_mid_ir_constraints},\"l2_proof_counterexample\":{l2_proof_counterexample},\"l3_physical_cost_profile\":{l3_physical_cost_profile}}}",
            json_str(&quadruple_id),
            json_str(toolchain_version),
            json_str(&module.name),
            json_str(path),
            json_str(&gfi2_gua_sha256),
            json_str(&gfi2_priv_sha256),
        );
        arena_records.push((
            u32::try_from(func.fn_def_id).unwrap_or(u32::MAX),
            u32::try_from(byte_start).unwrap_or(u32::MAX),
            line,
        ));
    }

    arena_records.sort_by_key(|(fn_id, bstart, _)| (*fn_id, *bstart));
    if with_sidecar {
        let gftspan1_sha256 = sha256_hex(src.as_bytes());
        out_lines.push(format!(
            "{{\"record_type\":\"gftspan1_header\",\"gftspan1_sha256\":{},\"span_count\":{total_spans}}}",
            json_str(&gftspan1_sha256)
        ));
    }
    for (_, _, line) in arena_records {
        out_lines.push(line);
    }
    out_lines.join("\n")
}

#[cfg(test)]
#[path = "causal_export_tests.rs"]
mod tests;
