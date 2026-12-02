// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift.causal_quadruple.v1` JSONL export and `--llm-compact` formatting.

use super::*;
use gift_ir::diag::{DiagCode, DiagSeverity, Diagnostic};
use gift_ir::span::Span;
use gift_syntax::{lower::lower_source_file, parser::parse};

#[test]
fn llm_compact_formats_ok_error_and_machine_applicable_patch() {
    let ok = format_llm_compact_ok("check", "src/demo.gift", 2, 1, 14, 0);
    assert_eq!(ok, "OK|check|src/demo.gift|fn=2|ty=1|node=14|err=0|warn=0");

    let src = "fn main() -> I64 {\n  bind x = unknown_var\n  x\n}\n";
    let start = u32::try_from(src.find("unknown_var").expect("anchor")).expect("u32");
    let end = start + 11;
    let diags = vec![Diagnostic {
        code: DiagCode::ETypUnknownIdent,
        severity: DiagSeverity::Error,
        span: Span::new(gift_ir::span::FileId(0), start, end).expect("span"),
        message: String::from("unbound identifier `unknown_var`"),
        notes: vec![],
        fix_hint: Some(String::from("0")),
    }];
    let compact = format_llm_compact_diagnostics("src/demo.gift", src, &diags);
    let lines: Vec<&str> = compact.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("E|src/demo.gift:2:12-2:23|b30..41|"));
    assert_eq!(lines[1], "P|b30..41|MachineApplicable|0");
}

#[test]
fn causal_quadruple_jsonl_is_deterministic_and_content_addressed() {
    let src = "fn add(a: I64, b: I64) -> I64 {\n  always pos: a >= 0\n  a + b\n}\n";
    let parsed = parse(src);
    let lowered = lower_source_file("demo.gift", &parsed.cst, src);
    let pre_nodes: usize = lowered
        .module
        .functions
        .iter()
        .map(|f| f.node_count())
        .sum();
    let vinfo = CausalVerifyInfo {
        obligations_total: 1,
        obligations_proved: 1,
        gfc3_cert_sha256: sha256_hex(b"cert"),
        gfc3_bytes: 128,
        vc_sha256: sha256_hex(b"vc"),
    };

    let j1 = export_causal_quadruple_jsonl(
        "demo.gift",
        src,
        &lowered.module,
        pre_nodes,
        OptDeltaSnapshot::default(),
        "x86_64-linux-elf64",
        "0.2.0",
        Some(&vinfo),
        true,
    );
    let j2 = export_causal_quadruple_jsonl(
        "demo.gift",
        src,
        &lowered.module,
        pre_nodes,
        OptDeltaSnapshot::default(),
        "x86_64-linux-elf64",
        "0.2.0",
        Some(&vinfo),
        true,
    );
    assert_eq!(j1, j2);
    let lines: Vec<&str> = j1.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("\"record_type\":\"gftspan1_header\""));
    assert!(lines[1].contains("\"schema_version\":\"gift.causal_quadruple.v1\""));
    assert!(lines[1].contains("\"quadruple_id\":\"sha256:"));
    assert!(lines[1].contains("\"l0_intent\":"));
    assert!(lines[1].contains("\"l1_mid_ir_constraints\":"));
    assert!(lines[1].contains("\"l2_proof_counterexample\":"));
    assert!(lines[1].contains("\"l3_physical_cost_profile\":"));
}
