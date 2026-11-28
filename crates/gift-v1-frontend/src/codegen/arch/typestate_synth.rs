//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 19: `O(V + E)` Typestate (`PhantomData`) vs. Event-Driven `step_in_place`
//! State-Machine Synthesizer.
//!
//! Performs dense integer-indexed `O(V + E)` graph analysis from `initial_state`:
//! - BFS reachability pruning (`reachable_states` vs `unreachable_states`)
//! - Dead-end trap detection (reachable states with out-degree 0)
//! - Iterative Tarjan SCC decomposition separating acyclic typestate prefixes
//!   from cyclic cores
//! - Minimal enum discriminant width (`#[repr(u8)]` for `<= 256` states,
//!   `#[repr(u16)]` otherwise) and compressed transition-table emission
//!   (dense `O(1)` LUT or sparse CSR).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

/// Maximum cell count (`|V_r| * |E_ev|`) for emitting a dense `O(1)` transition LUT
/// before switching to compressed sparse row (CSR) arrays.
const DENSE_TABLE_MAX_CELLS: usize = 256;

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
    /// Zero-allocation minimal-discriminant enum + compressed transition table `step_in_place`.
    EventDrivenStepInPlace,
}

/// Minimal integer discriminant width for emitted state/event enums.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscriminantWidth {
    /// Used when variant count `<= 256`.
    U8,
    /// Used when variant count `> 256`.
    U16,
}

impl DiscriminantWidth {
    /// Selects `U8` for `count <= 256`, otherwise `U16`.
    #[must_use]
    pub const fn for_count(count: usize) -> Self {
        if count <= 256 { Self::U8 } else { Self::U16 }
    }

    /// Returns the Rust `#[repr(...)]` attribute for this discriminant width.
    #[must_use]
    pub const fn repr_attr(self) -> &'static str {
        match self {
            Self::U8 => "#[repr(u8)]",
            Self::U16 => "#[repr(u16)]",
        }
    }

    /// Returns the Rust primitive integer type name for this discriminant width.
    #[must_use]
    pub const fn rust_ty(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
        }
    }
}

/// Transition-table compression format for `EventDrivenStepInPlace` emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionTableKind {
    /// Dense `const TRANSITION_TABLE: [[T; E]; S]` for `O(1)` branchless lookup.
    DenseLut,
    /// Compressed Sparse Row (`ROW_OFFSETS`, `COL_EVENTS`, `NEXT_STATES`) for large sparse graphs.
    CompressedCsr,
}

/// Complete `O(V + E)` reachability, dead-end, SCC, and compression analysis of a
/// [`DesignTransitionGraph`] rooted at `initial_state`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateGraphAnalysis {
    pub initial_state: String,
    pub reachable_states: Vec<String>,
    pub unreachable_states: Vec<String>,
    pub dead_end_trap_states: Vec<String>,
    pub sccs: Vec<Vec<String>>,
    pub cyclic_sccs: Vec<Vec<String>>,
    pub acyclic_prefix_states: Vec<String>,
    pub cyclic_core_states: Vec<String>,
    pub state_discriminant_width: DiscriminantWidth,
    pub event_discriminant_width: DiscriminantWidth,
    pub table_kind: TransitionTableKind,
}

/// Dense integer-indexed directed graph representation for `O(V + E)` passes.
struct DenseGraph {
    names: Vec<String>,
    adj: Vec<Vec<usize>>,
    has_self_loop: Vec<bool>,
}

fn build_dense_graph(graph: &DesignTransitionGraph) -> (DenseGraph, BTreeMap<String, usize>) {
    let names = collect_ordered_states(graph);
    let mut name_to_idx: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, state) in names.iter().enumerate() {
        name_to_idx.insert(state.clone(), idx);
    }

    let n = names.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut has_self_loop: Vec<bool> = vec![false; n];

    for edge in &graph.edges {
        let from = edge.from_state.trim();
        let to = edge.to_state.trim();
        if let (Some(&u), Some(&v)) = (name_to_idx.get(from), name_to_idx.get(to)) {
            if u == v {
                has_self_loop[u] = true;
            }
            adj[u].push(v);
        }
    }

    for neighbors in &mut adj {
        neighbors.sort_unstable();
        neighbors.dedup();
    }

    (
        DenseGraph {
            names,
            adj,
            has_self_loop,
        },
        name_to_idx,
    )
}

/// Iterative Tarjan SCC decomposition over dense `0..n` vertices in strict `O(V + E)` time.
/// Returns SCCs in reverse topological order (sinks first), each sorted by vertex index.
fn tarjan_scc_iterative(adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = adj.len();
    const UNVISITED: u32 = u32::MAX;

    let mut index = vec![UNVISITED; n];
    let mut lowlink = vec![0u32; n];
    let mut on_stack = vec![false; n];
    let mut tarjan_stack: Vec<usize> = Vec::with_capacity(n);
    let mut call_stack: Vec<(usize, usize)> = Vec::with_capacity(n);
    let mut next_index: u32 = 0;
    let mut sccs: Vec<Vec<usize>> = Vec::new();

    for start in 0..n {
        if index[start] != UNVISITED {
            continue;
        }

        index[start] = next_index;
        lowlink[start] = next_index;
        next_index = next_index.saturating_add(1);
        tarjan_stack.push(start);
        on_stack[start] = true;
        call_stack.push((start, 0));

        while let Some((u, cursor)) = call_stack.pop() {
            if cursor < adj[u].len() {
                let v = adj[u][cursor];
                call_stack.push((u, cursor + 1));

                if index[v] == UNVISITED {
                    index[v] = next_index;
                    lowlink[v] = next_index;
                    next_index = next_index.saturating_add(1);
                    tarjan_stack.push(v);
                    on_stack[v] = true;
                    call_stack.push((v, 0));
                } else if on_stack[v] && index[v] < lowlink[u] {
                    lowlink[u] = index[v];
                }
            } else {
                // Propagate lowlink back to parent frame if present.
                if let Some(&(parent, _)) = call_stack.last()
                    && lowlink[u] < lowlink[parent]
                {
                    lowlink[parent] = lowlink[u];
                }

                // Root of an SCC: pop all members until `u`.
                if lowlink[u] == index[u] {
                    let mut comp = Vec::new();
                    while let Some(member) = tarjan_stack.pop() {
                        on_stack[member] = false;
                        comp.push(member);
                        if member == u {
                            break;
                        }
                    }
                    comp.sort_unstable();
                    sccs.push(comp);
                }
            }
        }
    }

    sccs
}

/// Performs full `O(V + E)` graph analysis of `graph` rooted at `initial_state`:
/// 1. BFS reachability pruning from `initial_state` (`reachable_states`, `unreachable_states`)
/// 2. Dead-end trap detection (reachable states with out-degree 0)
/// 3. Iterative Tarjan SCC decomposition separating `acyclic_prefix_states` from `cyclic_core_states`
/// 4. Minimal discriminant width (`u8` for `<= 256`, `u16` otherwise) and transition-table format.
#[must_use]
pub fn analyze_state_graph_scc_and_reachability(
    graph: &DesignTransitionGraph,
    initial_state: &str,
) -> StateGraphAnalysis {
    let (dense, name_to_idx) = build_dense_graph(graph);
    let trimmed_init = initial_state.trim();

    let Some(&init_idx) = name_to_idx.get(trimmed_init) else {
        return StateGraphAnalysis {
            initial_state: trimmed_init.to_owned(),
            reachable_states: Vec::new(),
            unreachable_states: dense.names,
            dead_end_trap_states: Vec::new(),
            sccs: Vec::new(),
            cyclic_sccs: Vec::new(),
            acyclic_prefix_states: Vec::new(),
            cyclic_core_states: Vec::new(),
            state_discriminant_width: DiscriminantWidth::U8,
            event_discriminant_width: DiscriminantWidth::U8,
            table_kind: TransitionTableKind::DenseLut,
        };
    };

    // 1. O(V + E) BFS reachability pruning from `initial_state`.
    let n = dense.names.len();
    let mut visited = vec![false; n];
    let mut queue: VecDeque<usize> = VecDeque::with_capacity(n);
    let mut reachable_orig_indices: Vec<usize> = Vec::with_capacity(n);

    visited[init_idx] = true;
    queue.push_back(init_idx);
    while let Some(u) = queue.pop_front() {
        reachable_orig_indices.push(u);
        for &v in &dense.adj[u] {
            if !visited[v] {
                visited[v] = true;
                queue.push_back(v);
            }
        }
    }

    let mut unreachable_states: Vec<String> = Vec::new();
    for (idx, name) in dense.names.iter().enumerate() {
        if !visited[idx] {
            unreachable_states.push(name.clone());
        }
    }

    // Build compact dense induced subgraph G_reach = (V_r, E_r) indexed 0..v_r.
    let v_r = reachable_orig_indices.len();
    let mut orig_to_reach = vec![usize::MAX; n];
    let mut reachable_states: Vec<String> = Vec::with_capacity(v_r);
    for (r_idx, &orig_idx) in reachable_orig_indices.iter().enumerate() {
        orig_to_reach[orig_idx] = r_idx;
        reachable_states.push(dense.names[orig_idx].clone());
    }

    let mut reach_adj: Vec<Vec<usize>> = vec![Vec::new(); v_r];
    let mut reach_self_loop: Vec<bool> = vec![false; v_r];
    for (r_u, &orig_u) in reachable_orig_indices.iter().enumerate() {
        reach_self_loop[r_u] = dense.has_self_loop[orig_u];
        for &orig_v in &dense.adj[orig_u] {
            let r_v = orig_to_reach[orig_v];
            if r_v != usize::MAX {
                reach_adj[r_u].push(r_v);
            }
        }
    }

    // 2. O(V_r + E_r) dead-end trap detection (reachable states with out-degree 0).
    let mut dead_end_trap_states: Vec<String> = Vec::new();
    for r_u in 0..v_r {
        if reach_adj[r_u].is_empty() {
            dead_end_trap_states.push(reachable_states[r_u].clone());
        }
    }

    // 3. O(V_r + E_r) iterative Tarjan SCC decomposition on G_reach.
    let raw_sccs = tarjan_scc_iterative(&reach_adj);
    let mut in_cyclic_scc = vec![false; v_r];
    let mut sccs: Vec<Vec<String>> = Vec::with_capacity(raw_sccs.len());
    let mut cyclic_sccs: Vec<Vec<String>> = Vec::new();

    for comp in &raw_sccs {
        let is_cyclic = comp.len() > 1 || (comp.len() == 1 && reach_self_loop[comp[0]]);
        let named: Vec<String> = comp
            .iter()
            .map(|&r_u| reachable_states[r_u].clone())
            .collect();
        if is_cyclic {
            for &r_u in comp {
                in_cyclic_scc[r_u] = true;
            }
            cyclic_sccs.push(named.clone());
        }
        sccs.push(named);
    }

    // Separate acyclic prefix (states reachable from initial without entering any cyclic SCC)
    // from cyclic core (cyclic SCC members and any state reachable from a cyclic SCC).
    let mut is_cyclic_core = in_cyclic_scc.clone();
    let mut core_queue: VecDeque<usize> = VecDeque::new();
    for (r_u, &flag) in is_cyclic_core.iter().enumerate() {
        if flag {
            core_queue.push_back(r_u);
        }
    }
    while let Some(u) = core_queue.pop_front() {
        for &v in &reach_adj[u] {
            if !is_cyclic_core[v] {
                is_cyclic_core[v] = true;
                core_queue.push_back(v);
            }
        }
    }

    let mut acyclic_prefix_states: Vec<String> = Vec::new();
    let mut cyclic_core_states: Vec<String> = Vec::new();
    for r_u in 0..v_r {
        if is_cyclic_core[r_u] {
            cyclic_core_states.push(reachable_states[r_u].clone());
        } else {
            acyclic_prefix_states.push(reachable_states[r_u].clone());
        }
    }

    // 4. Count distinct events on reachable edges & select minimal discriminant width.
    let mut reachable_events: BTreeSet<String> = BTreeSet::new();
    for edge in &graph.edges {
        let from = edge.from_state.trim();
        let to = edge.to_state.trim();
        if let (Some(&u), Some(&v)) = (name_to_idx.get(from), name_to_idx.get(to))
            && visited[u]
            && visited[v]
        {
            reachable_events.insert(to_pascal_ident(&edge.event));
        }
    }
    let event_count = reachable_events.len().max(1);
    let state_discriminant_width = DiscriminantWidth::for_count(v_r.max(1));
    let event_discriminant_width = DiscriminantWidth::for_count(event_count);
    let table_kind = if v_r.saturating_mul(event_count) <= DENSE_TABLE_MAX_CELLS {
        TransitionTableKind::DenseLut
    } else {
        TransitionTableKind::CompressedCsr
    };

    StateGraphAnalysis {
        initial_state: trimmed_init.to_owned(),
        reachable_states,
        unreachable_states,
        dead_end_trap_states,
        sccs,
        cyclic_sccs,
        acyclic_prefix_states,
        cyclic_core_states,
        state_discriminant_width,
        event_discriminant_width,
        table_kind,
    }
}

/// Detects whether `graph` contains any directed cycle or self-loop using `O(V + E)`
/// dense integer-indexed iterative Tarjan SCC decomposition.
#[must_use]
pub fn has_transition_cycle(graph: &DesignTransitionGraph) -> bool {
    let (dense, _) = build_dense_graph(graph);
    if dense.has_self_loop.iter().any(|&flag| flag) {
        return true;
    }
    let sccs = tarjan_scc_iterative(&dense.adj);
    sccs.iter().any(|comp| comp.len() > 1)
}

/// Selects `TypestatePhantomData` iff the reachable transition subgraph rooted at the
/// initial state is acyclic, non-empty, and within `limits.typestate_max_states`;
/// otherwise selects `EventDrivenStepInPlace`.
#[must_use]
pub fn select_state_machine_strategy(
    graph: &DesignTransitionGraph,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> StateMachineStrategy {
    let ordered = collect_ordered_states(graph);
    let Some(initial) = ordered.first() else {
        return StateMachineStrategy::EventDrivenStepInPlace;
    };
    let analysis = analyze_state_graph_scc_and_reachability(graph, initial);
    if analysis.cyclic_sccs.is_empty()
        && !analysis.reachable_states.is_empty()
        && analysis.reachable_states.len() <= limits.typestate_max_states
    {
        StateMachineStrategy::TypestatePhantomData
    } else {
        StateMachineStrategy::EventDrivenStepInPlace
    }
}

/// Synthesizes deterministic Rust-0 state-machine source code for `graph` using
/// `O(V + E)` reachability pruning, Tarjan SCC classification, minimal discriminant
/// width (`#[repr(u8)]` / `#[repr(u16)]`), and compressed transition tables.
#[must_use]
pub fn emit_state_machine_rust0(
    graph: &DesignTransitionGraph,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> (StateMachineStrategy, String) {
    let ordered = collect_ordered_states(graph);
    let initial = ordered.first().map_or("", String::as_str);
    let analysis = analyze_state_graph_scc_and_reachability(graph, initial);

    let strategy = if analysis.cyclic_sccs.is_empty()
        && !analysis.reachable_states.is_empty()
        && analysis.reachable_states.len() <= limits.typestate_max_states
    {
        StateMachineStrategy::TypestatePhantomData
    } else {
        StateMachineStrategy::EventDrivenStepInPlace
    };

    let code = match strategy {
        StateMachineStrategy::TypestatePhantomData => emit_typestate_phantom_data(graph, &analysis),
        StateMachineStrategy::EventDrivenStepInPlace => {
            emit_event_driven_step_in_place(graph, &analysis)
        }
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

fn emit_typestate_phantom_data(
    graph: &DesignTransitionGraph,
    analysis: &StateGraphAnalysis,
) -> String {
    let name = if graph.name.trim().is_empty() {
        "Machine"
    } else {
        graph.name.trim()
    };
    let states = &analysis.reachable_states;
    let reachable_set: BTreeSet<&str> = states.iter().map(String::as_str).collect();

    let mut out = String::new();
    let _ = writeln!(out, "mod sealed {{");
    let _ = writeln!(out, "    pub trait Sealed {{}}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "pub trait {name}State: sealed::Sealed {{}}");

    for state in states {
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
        if from.is_empty()
            || to.is_empty()
            || !reachable_set.contains(from)
            || !reachable_set.contains(to)
        {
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

fn emit_event_driven_step_in_place(
    graph: &DesignTransitionGraph,
    analysis: &StateGraphAnalysis,
) -> String {
    let name = if graph.name.trim().is_empty() {
        "Machine"
    } else {
        graph.name.trim()
    };

    let states: Vec<String> = if analysis.reachable_states.is_empty() {
        vec!["Idle".to_owned()]
    } else {
        analysis.reachable_states.clone()
    };
    let state_to_idx: BTreeMap<&str, usize> = states
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), i))
        .collect();

    let mut events_set: BTreeSet<String> = BTreeSet::new();
    for edge in &graph.edges {
        let from = edge.from_state.trim();
        let to = edge.to_state.trim();
        if state_to_idx.contains_key(from) && state_to_idx.contains_key(to) {
            events_set.insert(to_pascal_ident(&edge.event));
        }
    }
    let events: Vec<String> = if events_set.is_empty() {
        vec!["Noop".to_owned()]
    } else {
        events_set.into_iter().collect()
    };
    let event_to_idx: BTreeMap<&str, usize> = events
        .iter()
        .enumerate()
        .map(|(i, e)| (e.as_str(), i))
        .collect();

    let state_width = DiscriminantWidth::for_count(states.len());
    let event_width = DiscriminantWidth::for_count(events.len());
    let state_repr = state_width.repr_attr();
    let state_ty = state_width.rust_ty();
    let event_repr = event_width.repr_attr();
    let event_ty = event_width.rust_ty();

    let mut out = String::new();
    let _ = writeln!(out, "{state_repr}");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {name}State {{");
    for (idx, state) in states.iter().enumerate() {
        let _ = writeln!(out, "    {state} = {idx},");
    }
    let _ = writeln!(out, "}}");

    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name}State {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    pub const fn from_discriminant(disc: {state_ty}, fallback: Self) -> Self {{"
    );
    let _ = writeln!(out, "        match disc {{");
    for (idx, state) in states.iter().enumerate() {
        let _ = writeln!(out, "            {idx} => Self::{state},");
    }
    let _ = writeln!(out, "            _ => fallback,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    let _ = writeln!(out);
    let _ = writeln!(out, "{event_repr}");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {name}Event {{");
    for (idx, ev) in events.iter().enumerate() {
        let _ = writeln!(out, "    {ev} = {idx},");
    }
    let _ = writeln!(out, "}}");

    let _ = writeln!(out);
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {name} {{");
    let _ = writeln!(out, "    pub state: {name}State,");
    let _ = writeln!(out, "}}");

    // Collect deduplicated reachable transitions keyed by `(from_idx, event_idx) -> to_idx`.
    let mut transitions: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for edge in &graph.edges {
        let from = edge.from_state.trim();
        let to = edge.to_state.trim();
        let ev = to_pascal_ident(&edge.event);
        if let (Some(&u), Some(&v), Some(&e_idx)) = (
            state_to_idx.get(from),
            state_to_idx.get(to),
            event_to_idx.get(ev.as_str()),
        ) {
            transitions.entry((u, e_idx)).or_insert(v);
        }
    }

    let num_states = states.len();
    let num_events = events.len();
    let use_dense = num_states.saturating_mul(num_events) <= DENSE_TABLE_MAX_CELLS;

    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name} {{");
    if use_dense {
        let _ = writeln!(
            out,
            "    const TRANSITION_TABLE: [[{state_ty}; {num_events}]; {num_states}] = ["
        );
        for s_idx in 0..num_states {
            let _ = write!(out, "        [");
            for e_idx in 0..num_events {
                if e_idx > 0 {
                    let _ = write!(out, ", ");
                }
                let next = transitions.get(&(s_idx, e_idx)).copied().unwrap_or(s_idx);
                let _ = write!(out, "{next}");
            }
            let _ = writeln!(out, "],");
        }
        let _ = writeln!(out, "    ];");
    } else {
        let mut row_offsets: Vec<usize> = Vec::with_capacity(num_states + 1);
        let mut col_events: Vec<usize> = Vec::with_capacity(transitions.len());
        let mut next_states: Vec<usize> = Vec::with_capacity(transitions.len());
        row_offsets.push(0);
        for s_idx in 0..num_states {
            for (&(u, e_idx), &v) in &transitions {
                if u == s_idx {
                    col_events.push(e_idx);
                    next_states.push(v);
                }
            }
            row_offsets.push(col_events.len());
        }
        let nnz = col_events.len();
        let _ = writeln!(
            out,
            "    const ROW_OFFSETS: [usize; {}] = {:?};",
            row_offsets.len(),
            row_offsets
        );
        let _ = writeln!(
            out,
            "    const COL_EVENTS: [{event_ty}; {nnz}] = {:?};",
            col_events
        );
        let _ = writeln!(
            out,
            "    const NEXT_STATES: [{state_ty}; {nnz}] = {:?};",
            next_states
        );
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(initial: {name}State) -> Self {{");
    let _ = writeln!(out, "        Self {{ state: initial }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn step_in_place(&mut self, event: {name}Event) {{"
    );
    if use_dense {
        let _ = writeln!(out, "        let s_idx = self.state as usize;");
        let _ = writeln!(out, "        let e_idx = event as usize;");
        let _ = writeln!(
            out,
            "        if let Some(row) = Self::TRANSITION_TABLE.get(s_idx) && let Some(&next_disc) = row.get(e_idx) {{"
        );
        let _ = writeln!(
            out,
            "            self.state = {name}State::from_discriminant(next_disc, self.state);"
        );
        let _ = writeln!(out, "        }}");
    } else {
        let _ = writeln!(out, "        let s_idx = self.state as usize;");
        let _ = writeln!(out, "        let target_ev = event as {event_ty};");
        let _ = writeln!(
            out,
            "        if let (Some(&start), Some(&end)) = (Self::ROW_OFFSETS.get(s_idx), Self::ROW_OFFSETS.get(s_idx + 1)) {{"
        );
        let _ = writeln!(
            out,
            "            if let Some(ev_slice) = Self::COL_EVENTS.get(start..end) && let Ok(rel) = ev_slice.binary_search(&target_ev) && let Some(&next_disc) = Self::NEXT_STATES.get(start + rel) {{"
        );
        let _ = writeln!(
            out,
            "                self.state = {name}State::from_discriminant(next_disc, self.state);"
        );
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }}");
    }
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
        let limits = crate::workspace_manifest::Rust0ArchitectureLimits {
            typestate_max_states: 8,
            ..crate::workspace_manifest::Rust0ArchitectureLimits::default()
        };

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
        let limits = crate::workspace_manifest::Rust0ArchitectureLimits {
            typestate_max_states: 2,
            ..crate::workspace_manifest::Rust0ArchitectureLimits::default()
        };

        // Exceeds typestate_max_states (3 > 2)
        let graph = linear_order_graph();
        let (strategy, code) = emit_state_machine_rust0(&graph, &limits);
        assert_eq!(strategy, StateMachineStrategy::EventDrivenStepInPlace);
        assert!(code.contains("#[repr(u8)]"));
        assert!(code.contains("#[repr(C)]"));
        assert!(code.contains("pub enum OrderState"));
        assert!(code.contains("pub enum OrderEvent"));
        assert!(code.contains("const TRANSITION_TABLE:"));
        assert!(code.contains("pub fn step_in_place(&mut self, event: OrderEvent)"));
    }

    #[test]
    fn test_bfs_reachability_prunes_unreachable_states_and_cycles() {
        let limits = crate::workspace_manifest::Rust0ArchitectureLimits {
            typestate_max_states: 8,
            ..crate::workspace_manifest::Rust0ArchitectureLimits::default()
        };

        // Reachable subgraph is acyclic (Init -> Done); unreachable subgraph has a cycle (DeadA <-> DeadB).
        let graph = DesignTransitionGraph {
            name: String::from("PrunedFlow"),
            states: vec![
                String::from("Init"),
                String::from("Done"),
                String::from("DeadA"),
                String::from("DeadB"),
            ],
            edges: vec![
                StateTransitionEdge {
                    from_state: String::from("Init"),
                    event: String::from("finish"),
                    to_state: String::from("Done"),
                },
                StateTransitionEdge {
                    from_state: String::from("DeadA"),
                    event: String::from("loop_ab"),
                    to_state: String::from("DeadB"),
                },
                StateTransitionEdge {
                    from_state: String::from("DeadB"),
                    event: String::from("loop_ba"),
                    to_state: String::from("DeadA"),
                },
            ],
        };

        let analysis = analyze_state_graph_scc_and_reachability(&graph, "Init");
        assert_eq!(analysis.reachable_states, vec!["Init", "Done"]);
        assert_eq!(analysis.unreachable_states, vec!["DeadA", "DeadB"]);
        assert_eq!(analysis.dead_end_trap_states, vec!["Done"]);
        assert!(analysis.cyclic_sccs.is_empty());

        // Reachable graph is acyclic, so strategy upgrades to TypestatePhantomData and prunes DeadA/DeadB.
        let (strategy, code) = emit_state_machine_rust0(&graph, &limits);
        assert_eq!(strategy, StateMachineStrategy::TypestatePhantomData);
        assert!(code.contains("pub struct Init;"));
        assert!(code.contains("pub struct Done;"));
        assert!(!code.contains("DeadA"));
        assert!(!code.contains("DeadB"));
    }

    #[test]
    fn test_tarjan_scc_separates_acyclic_prefix_from_cyclic_core() {
        // Init -> Authenticated -> (Active <-> Paused) -> Closed
        let graph = DesignTransitionGraph {
            name: String::from("Session"),
            states: vec![
                String::from("Init"),
                String::from("Authenticated"),
                String::from("Active"),
                String::from("Paused"),
                String::from("Closed"),
            ],
            edges: vec![
                StateTransitionEdge {
                    from_state: String::from("Init"),
                    event: String::from("login"),
                    to_state: String::from("Authenticated"),
                },
                StateTransitionEdge {
                    from_state: String::from("Authenticated"),
                    event: String::from("start"),
                    to_state: String::from("Active"),
                },
                StateTransitionEdge {
                    from_state: String::from("Active"),
                    event: String::from("pause"),
                    to_state: String::from("Paused"),
                },
                StateTransitionEdge {
                    from_state: String::from("Paused"),
                    event: String::from("resume"),
                    to_state: String::from("Active"),
                },
                StateTransitionEdge {
                    from_state: String::from("Active"),
                    event: String::from("close"),
                    to_state: String::from("Closed"),
                },
            ],
        };

        let analysis = analyze_state_graph_scc_and_reachability(&graph, "Init");
        assert_eq!(
            analysis.acyclic_prefix_states,
            vec!["Init", "Authenticated"]
        );
        assert_eq!(
            analysis.cyclic_core_states,
            vec!["Active", "Paused", "Closed"]
        );
        assert_eq!(analysis.cyclic_sccs.len(), 1);
        assert_eq!(analysis.cyclic_sccs[0], vec!["Active", "Paused"]);
        assert_eq!(analysis.dead_end_trap_states, vec!["Closed"]);
        assert_eq!(analysis.state_discriminant_width, DiscriminantWidth::U8);
    }

    #[test]
    fn test_minimal_discriminant_u16_and_csr_table_for_large_graph() {
        let mut states = Vec::with_capacity(260);
        let mut edges = Vec::with_capacity(260);
        for i in 0..260 {
            states.push(format!("S{i}"));
        }
        for i in 0..259 {
            edges.push(StateTransitionEdge {
                from_state: format!("S{i}"),
                event: String::from("next"),
                to_state: format!("S{}", i + 1),
            });
        }
        // Close cycle so EventDrivenStepInPlace is selected.
        edges.push(StateTransitionEdge {
            from_state: String::from("S259"),
            event: String::from("reset"),
            to_state: String::from("S0"),
        });

        let graph = DesignTransitionGraph {
            name: String::from("LargeFsm"),
            states,
            edges,
        };
        let analysis = analyze_state_graph_scc_and_reachability(&graph, "S0");
        assert_eq!(analysis.reachable_states.len(), 260);
        assert_eq!(analysis.state_discriminant_width, DiscriminantWidth::U16);
        assert_eq!(analysis.event_discriminant_width, DiscriminantWidth::U8);
        assert_eq!(analysis.table_kind, TransitionTableKind::CompressedCsr);

        let limits = crate::workspace_manifest::Rust0ArchitectureLimits::default();
        let (strategy, code) = emit_state_machine_rust0(&graph, &limits);
        assert_eq!(strategy, StateMachineStrategy::EventDrivenStepInPlace);
        assert!(code.contains("#[repr(u16)]"));
        assert!(code.contains("const ROW_OFFSETS:"));
        assert!(code.contains("const COL_EVENTS:"));
        assert!(code.contains("const NEXT_STATES:"));
    }
}
