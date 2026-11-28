// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Ultra-Compact Agent Diagnostic Formatter (`giftc check --llm-compact`).
//!
//! Formats causal diagnostics under a strict `< 40 Token` per-error budget:
//! `CODE | file:line:col | witness | patch`
//! with zero internal Rust IR leakage.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactDiagnostic {
    pub code: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub witness: String,
    pub patch: String,
}

impl CompactDiagnostic {
    pub fn render_line(&self) -> String {
        format!(
            "{} | {}:{}:{} | {} | {}",
            self.code,
            self.file,
            self.line,
            self.col,
            self.witness.replace('\n', " "),
            self.patch.replace('\n', " ")
        )
    }
}

pub fn render_llm_compact_batch(diags: &[CompactDiagnostic]) -> String {
    diags
        .iter()
        .map(CompactDiagnostic::render_line)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERR_VER_WALL2_REJECTED: &str = "E-VER-WALL2-REJECTED";

    #[test]
    fn renders_single_line_under_token_budget() {
        let d = CompactDiagnostic {
            code: ERR_VER_WALL2_REJECTED.to_string(),
            file: "escrow.gift".to_string(),
            line: 14,
            col: 5,
            witness: "buyer=200,seller=0 violates keep".to_string(),
            patch: "add `check amt <= buyer else { Err(\"oob\")? }`".to_string(),
        };
        let rendered = d.render_line();
        assert!(!rendered.contains('\n'));
        assert!(rendered.split_whitespace().count() < 25);
    }
}
