//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::diagnostics_constitution::{RenderedDiagnostic, lookup_code};

use super::DeepCheckFinding;

// ============================================================================
// Human & SARIF 2.1.0 Multi-Finding Renderers
// ============================================================================

pub(super) fn render_human_report(
    file: &str,
    src: &str,
    passes_executed: &[String],
    findings: &[DeepCheckFinding],
) -> String {
    if findings.is_empty() {
        return format!(
            "ok: `{file}` passed all {} deep-check passes ({}) with 0 findings.\n",
            passes_executed.len(),
            passes_executed.join(", ")
        );
    }

    let mut out = String::new();
    for (idx, finding) in findings.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let rendered = RenderedDiagnostic::render_human(
            file,
            src,
            finding.line,
            finding.col,
            &finding.code,
            &finding.message,
        );
        out.push_str(&rendered);
    }
    out
}

pub(super) fn render_multi_sarif_json(
    file: &str,
    src: &str,
    findings: &[DeepCheckFinding],
) -> String {
    // Collect unique rules in deterministic BTreeMap order by code.
    let mut rules: BTreeMap<&str, (&str, &str, &str)> = BTreeMap::new();
    for f in findings {
        rules.entry(f.code.as_str()).or_insert_with(|| {
            if let Some(spec) = lookup_code(&f.code) {
                (spec.title, spec.plain_explanation, spec.fix_hint)
            } else {
                (
                    f.code.as_str(),
                    f.plain_explanation.as_str(),
                    f.fix_hint.as_str(),
                )
            }
        });
    }

    let mut rules_json = String::new();
    for (idx, (code, (title, explanation, fix_hint))) in rules.iter().enumerate() {
        if idx > 0 {
            rules_json.push_str(",\n");
        }
        rules_json.push_str(&format!(
            concat!(
                "            {{\n",
                "              \"id\": \"{esc_code}\",\n",
                "              \"name\": \"{esc_title}\",\n",
                "              \"shortDescription\": {{ \"text\": \"{esc_title}\" }},\n",
                "              \"fullDescription\": {{ \"text\": \"{esc_explanation}\" }},\n",
                "              \"help\": {{ \"text\": \"{esc_fix}\" }}\n",
                "            }}"
            ),
            esc_code = escape_json_str(code),
            esc_title = escape_json_str(title),
            esc_explanation = escape_json_str(explanation),
            esc_fix = escape_json_str(fix_hint),
        ));
    }

    let esc_file = escape_json_str(file);
    let mut results_json = String::new();
    for (idx, f) in findings.iter().enumerate() {
        if idx > 0 {
            results_json.push_str(",\n");
        }
        let snippet = extract_source_line(src, f.line);
        let combined_message = if f.message.is_empty() {
            f.plain_explanation.clone()
        } else {
            format!("{} — {}", f.message, f.plain_explanation)
        };
        results_json.push_str(&format!(
            concat!(
                "        {{\n",
                "          \"ruleId\": \"{esc_code}\",\n",
                "          \"level\": \"error\",\n",
                "          \"message\": {{ \"text\": \"{esc_message}\" }},\n",
                "          \"locations\": [\n",
                "            {{\n",
                "              \"physicalLocation\": {{\n",
                "                \"artifactLocation\": {{ \"uri\": \"{esc_file}\" }},\n",
                "                \"region\": {{\n",
                "                  \"startLine\": {line},\n",
                "                  \"startColumn\": {col},\n",
                "                  \"snippet\": {{ \"text\": \"{esc_snippet}\" }}\n",
                "                }}\n",
                "              }}\n",
                "            }}\n",
                "          ]\n",
                "        }}"
            ),
            esc_code = escape_json_str(&f.code),
            esc_message = escape_json_str(&combined_message),
            esc_file = esc_file,
            line = f.line,
            col = f.col,
            esc_snippet = escape_json_str(snippet),
        ));
    }

    let rules_block = if rules_json.is_empty() {
        "[]".to_string()
    } else {
        format!("[\n{rules_json}\n          ]")
    };
    let results_block = if results_json.is_empty() {
        "[]".to_string()
    } else {
        format!("[\n{results_json}\n      ]")
    };

    format!(
        concat!(
            "{{\n",
            "  \"$schema\": \"https://json.schemastore.org/sarif-2.1.0.json\",\n",
            "  \"version\": \"2.1.0\",\n",
            "  \"runs\": [\n",
            "    {{\n",
            "      \"tool\": {{\n",
            "        \"driver\": {{\n",
            "          \"name\": \"giftc\",\n",
            "          \"version\": \"1.0.0\",\n",
            "          \"rules\": {rules_block}\n",
            "        }}\n",
            "      }},\n",
            "      \"results\": {results_block}\n",
            "    }}\n",
            "  ]\n",
            "}}\n"
        ),
        rules_block = rules_block,
        results_block = results_block,
    )
}

fn extract_source_line(src: &str, one_based_line: usize) -> &str {
    src.lines()
        .nth(one_based_line.saturating_sub(1))
        .unwrap_or("")
}

fn escape_json_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}
