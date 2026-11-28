//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 18 — Unified Rust-0 Architectural Synthesis Orchestrator (`codegen::arch`).
//!
//! Coordinates all six Rust-0 architectural synthesis mechanisms under
//! `crate::workspace_manifest::Rust0ArchitectureLimits`:
//! - Crate vs. 3-zone hexagonal workspace topology planning (`topology_planner`)
//! - Parse-Don't-Validate invariant struct privatization (`parse_dont_validate`)
//! - Typestate (`PhantomData`) vs. `step_in_place` state-machine synthesis (`typestate_synth`)
//! - Zero-heap static vs. stack-borrowed dynamic dispatch synthesis (`dispatch_synth`)
//! - SemVer evolution (`#[non_exhaustive]`) & sealed-trait guards (`semver_evolution`)
//! - Explicit-only macro-architecture skeletons honoring HIR-09 (`macro_skeletons`)

pub mod dispatch_synth;
pub mod macro_skeletons;
pub mod parse_dont_validate;
pub mod semver_evolution;
pub mod topology_planner;
pub mod typestate_synth;

#[cfg(test)]
mod tests;

pub use dispatch_synth::{
    DispatchScope, DispatchStrategy, emit_closed_enum_dispatch, emit_port_param_signature,
    select_dispatch_strategy,
};
pub use macro_skeletons::{
    ExplicitMacroArchitecture, MacroArchSpec, emit_macro_architecture_skeleton,
};
pub use parse_dont_validate::{
    InvariantFieldSpec, InvariantStructSpec, emit_parse_dont_validate_struct,
    should_privatize_fields,
};
pub use semver_evolution::{
    PublicEvolutionContract, emit_evolution_safe_enum, emit_sealed_trait_guard,
};
pub use topology_planner::{
    CrateTopologyInput, PlannedTopologyKind, TopologyPlan, emit_single_crate_from_plan,
    plan_rust0_crate_topology,
};
pub use typestate_synth::{
    DesignTransitionGraph, StateMachineStrategy, StateTransitionEdge, emit_state_machine_rust0,
    has_transition_cycle, select_state_machine_strategy,
};

/// Unified architectural synthesis request combining crate topology, invariant
/// domain structs, design state-transition graphs, and optional explicit
/// macro-architecture skeletons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rust0ArchSynthesisSpec {
    pub topology: topology_planner::CrateTopologyInput,
    pub invariant_structs: Vec<parse_dont_validate::InvariantStructSpec>,
    pub state_graphs: Vec<typestate_synth::DesignTransitionGraph>,
    pub macro_arch: Option<macro_skeletons::MacroArchSpec>,
}

/// Deterministic architectural synthesis report produced by
/// [`synthesize_rust0_architecture`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rust0ArchSynthesisReport {
    pub topology_plan: topology_planner::TopologyPlan,
    pub emitted_structs: Vec<String>,
    pub emitted_state_machines: Vec<(typestate_synth::StateMachineStrategy, String)>,
    pub emitted_macro_skeleton: Option<String>,
}

/// Orchestrates all Rust-0 architectural synthesis mechanisms deterministically
/// under `limits`.
///
/// # Errors
/// Returns `Err(String)` if explicit macro-architecture skeleton emission fails
/// (for example `E-ARCH-HIR09-EXPLICIT-REQUIRED` when `declared` is `None` and
/// `limits.forbid_silent_macro_architecture_guess` is `true`).
pub fn synthesize_rust0_architecture(
    spec: &Rust0ArchSynthesisSpec,
    limits: &crate::workspace_manifest::Rust0ArchitectureLimits,
) -> Result<Rust0ArchSynthesisReport, String> {
    let topology_plan = topology_planner::plan_rust0_crate_topology(&spec.topology, limits);

    let mut emitted_structs = Vec::with_capacity(spec.invariant_structs.len());
    for struct_spec in &spec.invariant_structs {
        emitted_structs.push(parse_dont_validate::emit_parse_dont_validate_struct(
            struct_spec,
            limits,
        ));
    }

    let mut emitted_state_machines = Vec::with_capacity(spec.state_graphs.len());
    for graph in &spec.state_graphs {
        emitted_state_machines.push(typestate_synth::emit_state_machine_rust0(graph, limits));
    }

    let emitted_macro_skeleton = match &spec.macro_arch {
        Some(macro_spec) => Some(macro_skeletons::emit_macro_architecture_skeleton(
            macro_spec,
            limits,
        )?),
        None => None,
    };

    Ok(Rust0ArchSynthesisReport {
        topology_plan,
        emitted_structs,
        emitted_state_machines,
        emitted_macro_skeleton,
    })
}
