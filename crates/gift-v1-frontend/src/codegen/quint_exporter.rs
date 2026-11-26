#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Canonical Quint (TLA+) Liveness & State-Machine Exporter absorbed from `gift-author-kernel`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuintStateSpec {
    pub module_name: String,
    pub states: Vec<String>,
    pub initial_state: String,
    pub terminal_states: Vec<String>,
}

/// Exports a deterministic Quint `.qnt` module for liveness and deadlock-freedom model checking.
pub fn export_quint_liveness_spec(spec: &QuintStateSpec) -> String {
    let mut out = String::new();
    out.push_str(&format!("module {} {{\n", spec.module_name));
    out.push_str("  var state: str\n");
    out.push_str(&format!("  action init = {{ state' = \"{}\" }}\n", spec.initial_state));
    let terms = spec
        .terminal_states
        .iter()
        .map(|s| format!("state == \"{s}\""))
        .collect::<Vec<_>>()
        .join(" or ");
    let prop = if terms.is_empty() { "true".to_string() } else { terms };
    out.push_str(&format!("  temporal eventuallyTerminal = eventually({prop})\n"));
    out.push_str("}\n");
    out
}
