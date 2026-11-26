#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Canonical Lean 4.36.0 Specification Exporter absorbed from `gift-author-kernel`.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeanEntitySpec {
    pub entity_name: String,
    pub fields: BTreeMap<String, String>,
    pub conservation_cap: Option<u64>,
}

/// Emits a zero-`sorry`, zero-`axiom` Lean 4.36.0 theorem module for a Gift entity conservation law.
pub fn export_lean4_conservation_module(spec: &LeanEntitySpec) -> String {
    let mut out = String::new();
    out.push_str(&format!("-- Auto-exported Lean 4.36.0 module for `{}`\n", spec.entity_name));
    out.push_str(&format!("namespace GiftExport_{}\n\n", spec.entity_name));
    if let Some(cap) = spec.conservation_cap {
        let field_names: Vec<&str> = spec.fields.keys().map(String::as_str).collect();
        let params: String = field_names
            .iter()
            .map(|f| format!("({f} : Nat)"))
            .collect::<Vec<_>>()
            .join(" ");
        let sum_expr = if field_names.is_empty() {
            "0".to_string()
        } else {
            field_names.join(" + ")
        };
        let bounds = if field_names.is_empty() {
            "True".to_string()
        } else {
            field_names
                .iter()
                .map(|f| format!("{f} ≤ {cap}"))
                .collect::<Vec<_>>()
                .join(" ∧ ")
        };
        out.push_str(&format!(
            "theorem conservation_bounds {params} (h : {sum_expr} ≤ {cap}) : {bounds} := by\n  omega\n\n"
        ));
    }
    out.push_str(&format!("end GiftExport_{}\n", spec.entity_name));
    out
}
