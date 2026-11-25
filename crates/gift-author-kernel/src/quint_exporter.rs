//! Stage 11 `.gift` -> Quint (`.qnt`) Offline Model-Checker Exporter
//! (`src/quint_exporter.rs`).
//!
//! Exports verified Honda-Yoshida Multiparty Session Type (`GlobalType`) protocols
//! into deterministic Quint (`.qnt`) specifications for offline safety and
//! weak-fairness (`WF1`) liveness model checking.
//!
//! Strictly enforces Gift M0/M1 iron laws:
//! - `#![forbid(unsafe_code)]`
//! - Pure `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`)
//! - Exact discrete types only (zero floating-point arithmetic)
//! - Zero `.unwrap()` calls
//! - Bounded recursion depth (`MAX_SESSION_DEPTH`)

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::session_types::{GlobalType, MAX_SESSION_DEPTH, SessionPayload, verify_global_protocol};

pub const QUINT_EXPORTER_SCHEMA: &str = "gift.quint-exporter/1";
const MAX_MODULE_NAME_LEN: usize = 64;
const INITIAL_STATE: &str = "s0";
const TERMINAL_STATE: &str = "done";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct QuintTransition {
    action_name: String,
    from_state: String,
    to_state: String,
    sender: String,
    receiver: String,
    label: String,
    payload_kind: String,
}

struct LoweringState {
    next_state_id: usize,
    transitions: Vec<QuintTransition>,
    active_states: BTreeSet<String>,
    rec_targets: BTreeMap<String, String>,
}

impl LoweringState {
    fn new() -> Self {
        Self {
            next_state_id: 0,
            transitions: Vec::new(),
            active_states: BTreeSet::new(),
            rec_targets: BTreeMap::new(),
        }
    }

    fn alloc_state(&mut self) -> String {
        let id = self.next_state_id;
        self.next_state_id += 1;
        format!("s{id}")
    }

    fn lower_node(
        &mut self,
        node: &GlobalType,
        assigned_state: Option<String>,
        depth: usize,
    ) -> Result<String, String> {
        if depth > MAX_SESSION_DEPTH {
            return Err(format!(
                "protocol nesting depth exceeds safe bound ({MAX_SESSION_DEPTH})"
            ));
        }

        match node {
            GlobalType::End => Ok(TERMINAL_STATE.to_owned()),
            GlobalType::Var { var } => self
                .rec_targets
                .get(var)
                .cloned()
                .ok_or_else(|| format!("unbound recursion variable `{var}` in global protocol")),
            GlobalType::Rec { var, body } => {
                let entry_state = match assigned_state {
                    Some(s) => s,
                    None => self.alloc_state(),
                };
                let prev = self.rec_targets.insert(var.clone(), entry_state.clone());
                let lowered = self.lower_node(body, Some(entry_state.clone()), depth + 1);
                match prev {
                    Some(old) => {
                        self.rec_targets.insert(var.clone(), old);
                    }
                    None => {
                        self.rec_targets.remove(var);
                    }
                }
                lowered
            }
            GlobalType::Send { from, to, branches } => {
                let src_state = match assigned_state {
                    Some(s) => s,
                    None => self.alloc_state(),
                };
                self.active_states.insert(src_state.clone());

                for (label, (payload, cont)) in branches {
                    let dst_state = self.lower_node(cont, None, depth + 1)?;
                    let idx = self.transitions.len();
                    let action_name = format!(
                        "step_{idx}_{}_to_{}_{}",
                        sanitize_quint_ident(from),
                        sanitize_quint_ident(to),
                        sanitize_quint_ident(label),
                    );
                    self.transitions.push(QuintTransition {
                        action_name,
                        from_state: src_state.clone(),
                        to_state: dst_state,
                        sender: from.clone(),
                        receiver: to.clone(),
                        label: label.clone(),
                        payload_kind: format_payload_kind(payload),
                    });
                }

                Ok(src_state)
            }
        }
    }
}

fn validate_module_name(module_name: &str) -> Result<(), String> {
    if module_name.is_empty() {
        return Err("module_name must not be empty".to_owned());
    }
    if module_name.len() > MAX_MODULE_NAME_LEN {
        return Err(format!(
            "module_name exceeds maximum length of {MAX_MODULE_NAME_LEN} characters"
        ));
    }
    let mut chars = module_name.chars();
    let Some(first) = chars.next() else {
        return Err("module_name must not be empty".to_owned());
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(format!(
            "module_name `{module_name}` must start with an ASCII letter or underscore"
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!(
            "module_name `{module_name}` must contain only ASCII alphanumeric characters or underscores"
        ));
    }
    Ok(())
}

fn sanitize_quint_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("unnamed");
    }
    out
}

fn escape_quint_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn format_payload_kind(payload: &SessionPayload) -> String {
    match payload {
        SessionPayload::Int => "Int".to_owned(),
        SessionPayload::Bool => "Bool".to_owned(),
        SessionPayload::Text => "Text".to_owned(),
        SessionPayload::Record { name } => format!("Record({name})"),
    }
}

/// Verifies a global multiparty session protocol and exports it as a deterministic
/// Quint (`.qnt`) model-checking module with safety (`inv_no_deadlock`) and
/// weak-fairness (`WF1`) liveness (`eventually_completed`) properties.
pub fn export_global_protocol_to_quint(
    module_name: &str,
    protocol: &GlobalType,
) -> Result<String, String> {
    validate_module_name(module_name)?;

    let report = verify_global_protocol(protocol);
    if !report.deadlock_free || !report.errors.is_empty() {
        let details: Vec<String> = report
            .errors
            .iter()
            .map(|err| format!("{}: {}", err.code, err.message))
            .collect();
        return Err(format!(
            "protocol verification failed before Quint export: {}",
            details.join("; ")
        ));
    }

    if report.roles.is_empty() {
        return Err(
            "protocol contains no participating roles; cannot export empty protocol to Quint"
                .to_owned(),
        );
    }

    let roles: BTreeSet<String> = report.roles.into_iter().collect();

    let mut lowering = LoweringState::new();
    let entry_state = lowering.lower_node(protocol, None, 0)?;

    if lowering.transitions.is_empty() {
        return Err("protocol has no send transitions to export".to_owned());
    }

    let mut out = String::new();
    let role_list_comment: Vec<String> = roles.iter().cloned().collect();
    let _ = writeln!(
        out,
        "// Auto-generated by Gift Stage 11 Quint Offline Model-Checker Exporter ({QUINT_EXPORTER_SCHEMA})"
    );
    let _ = writeln!(out, "// Protocol roles: {}", role_list_comment.join(", "));
    let _ = writeln!(out, "module {module_name} {{");

    let quoted_roles: Vec<String> = roles
        .iter()
        .map(|r| format!("\"{}\"", escape_quint_str(r)))
        .collect();
    let _ = writeln!(
        out,
        "  pure val ROLES: Set[str] = Set({})",
        quoted_roles.join(", ")
    );
    let _ = writeln!(
        out,
        "  pure val INITIAL_STATE: str = \"{}\"",
        escape_quint_str(&entry_state)
    );
    let _ = writeln!(
        out,
        "  pure val TERMINAL_STATE: str = \"{}\"",
        escape_quint_str(TERMINAL_STATE)
    );

    let quoted_active: Vec<String> = lowering
        .active_states
        .iter()
        .map(|s| format!("\"{}\"", escape_quint_str(s)))
        .collect();
    let _ = writeln!(
        out,
        "  pure val ACTIVE_STATES: Set[str] = Set({})",
        quoted_active.join(", ")
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "  var role_state : str -> str");
    let _ = writeln!(
        out,
        "  var net_msgs : Set[{{ from: str, to: str, label: str }}]"
    );
    let _ = writeln!(out);

    // Emit `action init`
    let init_entries: Vec<String> = roles
        .iter()
        .map(|r| {
            format!(
                "\"{}\" -> \"{}\"",
                escape_quint_str(r),
                escape_quint_str(if entry_state.is_empty() {
                    INITIAL_STATE
                } else {
                    &entry_state
                })
            )
        })
        .collect();
    let _ = writeln!(out, "  action init = all {{");
    let _ = writeln!(out, "    role_state' = Map({}),", init_entries.join(", "));
    let _ = writeln!(out, "    net_msgs' = Set(),");
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out);

    // Emit one deterministic action per protocol send/branch transition
    for tr in &lowering.transitions {
        let sender_esc = escape_quint_str(&tr.sender);
        let receiver_esc = escape_quint_str(&tr.receiver);
        let from_esc = escape_quint_str(&tr.from_state);
        let to_esc = escape_quint_str(&tr.to_state);
        let label_esc = escape_quint_str(&tr.label);

        let _ = writeln!(
            out,
            "  // Transition: {} -> {} : {}({}) [{} -> {}]",
            tr.sender, tr.receiver, tr.label, tr.payload_kind, tr.from_state, tr.to_state
        );
        let _ = writeln!(out, "  action {} = all {{", tr.action_name);
        let _ = writeln!(out, "    role_state.get(\"{sender_esc}\") == \"{from_esc}\",");
        let _ = writeln!(
            out,
            "    role_state.get(\"{receiver_esc}\") == \"{from_esc}\","
        );
        let _ = writeln!(out, "    role_state' = ROLES.mapBy(_ => \"{to_esc}\"),");
        let _ = writeln!(
            out,
            "    net_msgs' = net_msgs.union(Set({{ from: \"{sender_esc}\", to: \"{receiver_esc}\", label: \"{label_esc}\" }})),"
        );
        let _ = writeln!(out, "  }}");
        let _ = writeln!(out);
    }

    // Terminal stuttering step so completed runs do not deadlock
    let _ = writeln!(out, "  action step_done = all {{");
    let _ = writeln!(
        out,
        "    ROLES.forall(r => role_state.get(r) == TERMINAL_STATE),"
    );
    let _ = writeln!(out, "    role_state' = role_state,");
    let _ = writeln!(out, "    net_msgs' = net_msgs,");
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out);

    // Emit unified `action step`
    let _ = writeln!(out, "  action step = any {{");
    for tr in &lowering.transitions {
        let _ = writeln!(out, "    {},", tr.action_name);
    }
    let _ = writeln!(out, "    step_done,");
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out);

    // Emit safety invariant `val inv_no_deadlock`
    let mut unique_guards: BTreeSet<(String, String, String)> = BTreeSet::new();
    for tr in &lowering.transitions {
        unique_guards.insert((
            tr.from_state.clone(),
            tr.sender.clone(),
            tr.receiver.clone(),
        ));
    }
    let guard_exprs: Vec<String> = unique_guards
        .iter()
        .map(|(from_state, sender, receiver)| {
            format!(
                "(role_state.get(\"{}\") == \"{}\" and role_state.get(\"{}\") == \"{}\")",
                escape_quint_str(sender),
                escape_quint_str(from_state),
                escape_quint_str(receiver),
                escape_quint_str(from_state),
            )
        })
        .collect();

    let _ = writeln!(
        out,
        "  val all_completed: bool = ROLES.forall(r => role_state.get(r) == TERMINAL_STATE)"
    );
    let _ = writeln!(
        out,
        "  val has_enabled_transition: bool = {}",
        guard_exprs.join(" or ")
    );
    let _ = writeln!(
        out,
        "  val inv_no_deadlock: bool = all_completed or has_enabled_transition"
    );
    let _ = writeln!(out);

    // Emit weak-fairness (`WF1`) liveness property `temporal eventually_completed`
    let _ = writeln!(
        out,
        "  // Weak-fairness (WF1) liveness specification for offline Quint model checking"
    );
    let _ = writeln!(
        out,
        "  temporal wf1_fairness = always(has_enabled_transition implies eventually(all_completed))"
    );
    let _ = writeln!(
        out,
        "  temporal eventually_completed = eventually(ROLES.forall(r => role_state.get(r) == TERMINAL_STATE))"
    );
    let _ = writeln!(out, "}}");

    Ok(out)
}
