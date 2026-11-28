//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 18: Typestate (`PhantomData`) vs. Event-Driven `step_in_place` State-Machine Synthesizer.
//!
//! Selects between compile-time typestate encoding (`TypestatePhantomData`) for small,
//! strictly acyclic design transition graphs and zero-allocation `#[repr(C)]` enum-based
//! `step_in_place` machines (`EventDrivenStepInPlace`) for cyclic or large state graphs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A single directed state transition edge `(from_state --event--> to_state)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTransitionEdge {
    pub from_state: String,
    pub event: String,
    pub to_state: String,
}

/// Directed state transition graph extracted from a Gift `design` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignTransitionGraph {
    pub name: String,
    pub states: Vec<String>,
    pub edges: Vec<StateTransitionEdge>,
}

/// Synthesized Rust-0 state-machine architecture strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateMachineStrategy {
    /// Sealed-trait + zero-sized marker structs + `PhantomData<S>` consuming transitions.
    TypestatePhantomData,
    /// Zero-allocation `#[repr(C)]` state/event enums + `step_in_place(&mut self, event)`.
    EventDrivenStepInPlace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DfsColor {
    White,
    Gray,
    Black,
}

/// Detects whether `graph` contains any directed cycle or self-loop using a deterministic
/// 3-color DFS over a sorted `BTreeMap<String, Vec<String>>` adjacency list.
#[must_use]
pub fn has_transition_cycle(graph: &DesignTransitionGraph) -> bool {
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for state in &graph.states {
        adj.entry(state.clone()).or_default();
    }
    for edge in &graph.edges {
        if edge.from_state == edge.to_state {
            return true;
        }
        adj.entry(edge.to_state.clone()).or_default();
        adj.entry(edge.from_state.clone())
            .or_default()
            .push(edge.to_state.clone());
    }

    for neighbors in adj.values_mut() {
        neighbors.sort();
        neighbors.dedup();
    }

    let mut colors: BTreeMap<String, DfsColor> = adj
        .keys()
        .map(|node| (node.clone(), DfsColor::White))
        .collect();

    let all_nodes: Vec<String> = adj.keys().cloned().collect();

    for start in all_nodes {
        if colors.get(&start).copied().unwrap_or(DfsColor::White) != DfsColor::White {
            continue;
        }

        // Iterative 3-color DFS stack: `(node, next_neighbor_index)`
        let mut stack: Vec<(String, usize)> = vec![(start.clone(), 0)];
        colors.insert(start, DfsColor::Gray);

        while let Some((node, next_idx)) = stack.pop() {
            let neighbors = adj.get(&node);
            let neighbor_opt = neighbors.and_then(|list| list.get(next_idx)).cloned();

            if let Some(neighbor) = neighbor_opt {
                // Re-push current node with advanced cursor before descending.
                stack.push((node, next_idx + 1));

                match colors.get(&neighbor).copied().unwrap_or(DfsColor::White) {
                    DfsColor::Gray => return true,
                    DfsColor::White => {
                        colors.insert(neighbor.clone(), DfsColor::Gray);
                        stack.push((neighbor, 0));
                    }
                    DfsColor::Black => {}
                }
            } else {
                colors.insert(node, DfsColor::Black);
            }
        }
    }

    false
}

/// Selects `TypestatePhantomData` iff the transition graph is acyclic, non-empty, and within
/// `limits.typestate_max_states`; otherwise selects `EventDrivenStepInPlace`.
#[must_use]
pub fn select_state_machine_strategy(
    graph: &DesignTransitionGraph,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> StateMachineStrategy {
    if !has_transition_cycle(graph)
        && !graph.states.is_empty()
        && graph.states.len() <= limits.typestate_max_states
    {
        StateMachineStrategy::TypestatePhantomData
    } else {
        StateMachineStrategy::EventDrivenStepInPlace
    }
}

/// Synthesizes deterministic Rust-0 state-machine source code for `graph` according to the
/// strategy selected by [`select_state_machine_strategy`].
#[must_use]
pub fn emit_state_machine_rust0(
    graph: &DesignTransitionGraph,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> (StateMachineStrategy, String) {
    let strategy = select_state_machine_strategy(graph, limits);
    let code = match strategy {
        StateMachineStrategy::TypestatePhantomData => emit_typestate_phantom_data(graph),
        StateMachineStrategy::EventDrivenStepInPlace => emit_event_driven_step_in_place(graph),
    };
    (strategy, code)
}

fn collect_ordered_states(graph: &DesignTransitionGraph) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut ordered: Vec<String> = Vec::new();

    for state in &graph.states {
        let trimmed = state.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
            ordered.push(trimmed.to_owned());
        }
    }

    let mut extra_states: BTreeSet<String> = BTreeSet::new();
    for edge in &graph.edges {
        let from = edge.from_state.trim();
        if !from.is_empty() && !seen.contains(from) {
            extra_states.insert(from.to_owned());
        }
        let to = edge.to_state.trim();
        if !to.is_empty() && !seen.contains(to) {
            extra_states.insert(to.to_owned());
        }
    }
    for extra in extra_states {
        if seen.insert(extra.clone()) {
            ordered.push(extra);
        }
    }

    ordered
}

fn to_snake_ident(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "event".to_owned();
    }
    let mut out = String::with_capacity(trimmed.len() + 4);
    let mut prev_underscore = false;
    for (idx, ch) in trimmed.chars().enumerate() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if idx > 0 && !prev_underscore && !out.is_empty() {
                    out.push('_');
                }
                out.push(ch.to_ascii_lowercase());
            } else {
                out.push(ch);
            }
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "event".to_owned()
    } else {
        out
    }
}

fn to_pascal_ident(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Event".to_owned();
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut cap_next = true;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() {
        "Event".to_owned()
    } else {
        out
    }
}

fn emit_typestate_phantom_data(graph: &DesignTransitionGraph) -> String {
    let name = if graph.name.trim().is_empty() {
        "Machine"
    } else {
        graph.name.trim()
    };
    let states = collect_ordered_states(graph);

    let mut out = String::new();
    let _ = writeln!(out, "mod sealed {{");
    let _ = writeln!(out, "    pub trait Sealed {{}}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "pub trait {name}State: sealed::Sealed {{}}");

    for state in &states {
        let _ = writeln!(out);
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
        let _ = writeln!(out, "pub struct {state};");
        let _ = writeln!(out, "impl sealed::Sealed for {state} {{}}");
        let _ = writeln!(out, "impl {name}State for {state} {{}}");
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "#[derive(Debug, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {name}<S: {name}State> {{");
    let _ = writeln!(out, "    _state: core::marker::PhantomData<S>,");
    let _ = writeln!(out, "}}");

    if let Some(initial) = states.first() {
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {name}<{initial}> {{");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    pub const fn new() -> Self {{");
        let _ = writeln!(out, "        Self {{");
        let _ = writeln!(out, "            _state: core::marker::PhantomData,");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
    }

    let mut transitions_by_from: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for edge in &graph.edges {
        let from = edge.from_state.trim();
        let to = edge.to_state.trim();
        if from.is_empty() || to.is_empty() {
            continue;
        }
        let ev_snake = to_snake_ident(&edge.event);
        transitions_by_from
            .entry(from.to_owned())
            .or_default()
            .push((ev_snake, to.to_owned()));
    }

    for (from_state, mut transitions) in transitions_by_from {
        transitions.sort();
        transitions.dedup();
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {name}<{from_state}> {{");
        let mut emitted_methods: BTreeSet<String> = BTreeSet::new();
        for (ev_snake, to_state) in transitions {
            if !emitted_methods.insert(ev_snake.clone()) {
                continue;
            }
            let _ = writeln!(out, "    #[must_use]");
            let _ = writeln!(
                out,
                "    pub fn on_{ev_snake}(self) -> {name}<{to_state}> {{"
            );
            let _ = writeln!(out, "        {name} {{");
            let _ = writeln!(out, "            _state: core::marker::PhantomData,");
            let _ = writeln!(out, "        }}");
            let _ = writeln!(out, "    }}");
        }
        let _ = writeln!(out, "}}");
    }

    out
}

fn emit_event_driven_step_in_place(graph: &DesignTransitionGraph) -> String {
    let name = if graph.name.trim().is_empty() {
        "Machine"
    } else {
        graph.name.trim()
    };
    let states = collect_ordered_states(graph);

    let mut events_set: BTreeSet<String> = BTreeSet::new();
    for edge in &graph.edges {
        events_set.insert(to_pascal_ident(&edge.event));
    }

    let mut out = String::new();
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {name}State {{");
    if states.is_empty() {
        let _ = writeln!(out, "    Idle,");
    } else {
        for state in &states {
            let _ = writeln!(out, "    {state},");
        }
    }
    let _ = writeln!(out, "}}");

    let _ = writeln!(out);
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {name}Event {{");
    if events_set.is_empty() {
        let _ = writeln!(out, "    Noop,");
    } else {
        for ev in &events_set {
            let _ = writeln!(out, "    {ev},");
        }
    }
    let _ = writeln!(out, "}}");

    let _ = writeln!(out);
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {name} {{");
    let _ = writeln!(out, "    pub state: {name}State,");
    let _ = writeln!(out, "}}");

    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name} {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(initial: {name}State) -> Self {{");
    let _ = writeln!(out, "        Self {{ state: initial }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn step_in_place(&mut self, event: {name}Event) {{"
    );
    let _ = writeln!(out, "        match (self.state, event) {{");

    let mut unique_arms: BTreeMap<(String, String), String> = BTreeMap::new();
    for edge in &graph.edges {
        let from = edge.from_state.trim();
        let to = edge.to_state.trim();
        if from.is_empty() || to.is_empty() {
            continue;
        }
        let ev_pascal = to_pascal_ident(&edge.event);
        unique_arms
            .entry((from.to_owned(), ev_pascal))
            .or_insert_with(|| to.to_owned());
    }

    for ((from_state, ev_pascal), to_state) in unique_arms {
        let _ = writeln!(
            out,
            "            ({name}State::{from_state}, {name}Event::{ev_pascal}) => {{"
        );
        let _ = writeln!(out, "                self.state = {name}State::{to_state};");
        let _ = writeln!(out, "            }}");
    }
    let _ = writeln!(out, "            _ => {{}}");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear_order_graph() -> DesignTransitionGraph {
        DesignTransitionGraph {
            name: String::from("Order"),
            states: vec![
                String::from("Draft"),
                String::from("Submitted"),
                String::from("Settled"),
            ],
            edges: vec![
                StateTransitionEdge {
                    from_state: String::from("Draft"),
                    event: String::from("submit"),
                    to_state: String::from("Submitted"),
                },
                StateTransitionEdge {
                    from_state: String::from("Submitted"),
                    event: String::from("settle"),
                    to_state: String::from("Settled"),
                },
            ],
        }
    }

    #[test]
    fn test_has_transition_cycle_acyclic_cyclic_and_self_loop() {
        assert!(!has_transition_cycle(&linear_order_graph()));

        let cyclic = DesignTransitionGraph {
            name: String::from("RetryFlow"),
            states: vec![String::from("Pending"), String::from("Retrying")],
            edges: vec![
                StateTransitionEdge {
                    from_state: String::from("Pending"),
                    event: String::from("retry"),
                    to_state: String::from("Retrying"),
                },
                StateTransitionEdge {
                    from_state: String::from("Retrying"),
                    event: String::from("requeue"),
                    to_state: String::from("Pending"),
                },
            ],
        };
        assert!(has_transition_cycle(&cyclic));

        let self_loop = DesignTransitionGraph {
            name: String::from("Heartbeat"),
            states: vec![String::from("Alive")],
            edges: vec![StateTransitionEdge {
                from_state: String::from("Alive"),
                event: String::from("ping"),
                to_state: String::from("Alive"),
            }],
        };
        assert!(has_transition_cycle(&self_loop));
    }

    #[test]
    fn test_emit_typestate_phantom_data_for_small_acyclic_graph() {
        let mut limits = crate::workspace_manifest::Rust0ArchitectureLimits::default();
        limits.typestate_max_states = 8;

        let graph = linear_order_graph();
        let (strategy, code) = emit_state_machine_rust0(&graph, &limits);
        assert_eq!(strategy, StateMachineStrategy::TypestatePhantomData);
        assert!(code.contains("mod sealed {"));
        assert!(code.contains("pub trait Sealed {}"));
        assert!(code.contains("pub struct Order<S: OrderState>"));
        assert!(code.contains("_state: core::marker::PhantomData<S>"));
        assert!(code.contains("pub fn on_submit(self) -> Order<Submitted>"));
        assert!(code.contains("pub fn on_settle(self) -> Order<Settled>"));
    }

    #[test]
    fn test_emit_event_driven_step_in_place_for_cyclic_or_over_limit_graph() {
        let mut limits = crate::workspace_manifest::Rust0ArchitectureLimits::default();
        limits.typestate_max_states = 2;

        // Exceeds typestate_max_states (3 > 2)
        let graph = linear_order_graph();
        let (strategy, code) = emit_state_machine_rust0(&graph, &limits);
        assert_eq!(strategy, StateMachineStrategy::EventDrivenStepInPlace);
        assert!(code.contains("#[repr(C)]"));
        assert!(code.contains("pub enum OrderState"));
        assert!(code.contains("pub enum OrderEvent"));
        assert!(code.contains("pub fn step_in_place(&mut self, event: OrderEvent)"));
    }
}
