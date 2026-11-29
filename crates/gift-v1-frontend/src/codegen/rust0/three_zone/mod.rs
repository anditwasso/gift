// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Unified Rust-0 codegen spine from the Stage 6 partition through zone routing,
//! slot emission, topology projection, and safe write-if-changed persistence.

pub mod topology_projector;
pub mod zone_router;
pub use zone_router::{ProjectionTopology, TargetProfile};

#[cfg(test)]
mod tests;

use crate::diagnostic_catalog_ssot::ERR_E_EFF_UNHANDLED_EFFECT;
use crate::rust0_semantic_outliner::{self, OutlineProgramResult};
use crate::spine_stage6_rust0::emit_partitioned_rust0_items;
use crate::{FnDecl, Program};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use topology_projector::{ProjectedArtifacts, TopologyProjector, write_projected_artifacts};
use zone_router::{SlotEmitter, ZoneRouter, ZoneRouterInput};

/// Entrypoint selection and its effect requirements for Rust-0 projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntrypointDescriptor {
    /// Pure entrypoint with no effect evidence parameter.
    PureSync { name: String, ret_ty: String },
    /// Effectful entrypoint whose host adapter provides the listed effect evidence.
    EffectfulGeneric {
        name: String,
        effect_bounds: std::collections::BTreeSet<String>,
        ret_ty: String,
    },
    /// Project the program as a library, with any effects supplied by downstream implementations of its port traits.
    LibraryOnly,
}

impl EntrypointDescriptor {
    fn name(&self) -> Option<&str> {
        match self {
            Self::PureSync { name, .. } | Self::EffectfulGeneric { name, .. } => Some(name),
            Self::LibraryOnly => None,
        }
    }

    fn validate_standalone_entrypoint(&self) -> Result<(), String> {
        if let Self::EffectfulGeneric {
            name,
            effect_bounds,
            ..
        } = self
        {
            let ports = effect_bounds
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "{ERR_E_EFF_UNHANDLED_EFFECT}: entrypoint `{name}` requires an explicit host provider for `{ports}`. Project as a library, implement its generated port traits, and pass the provider to the workflow."
            ));
        }
        Ok(())
    }
}

/// Completed architecture projection together with the semantic-outlining integration artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramProjection {
    pub artifacts: ProjectedArtifacts,
    pub outlining: OutlineProgramResult,
}

/// Runs the canonical partition, outlining hook, zone router, slot emitter, and topology projector.
pub fn project_program(
    crate_name: &str,
    program: &Program,
    topology: ProjectionTopology,
    profile: TargetProfile,
) -> Result<ProgramProjection, String> {
    project_program_with_entrypoint(crate_name, program, topology, profile, None)
}

/// Projects a program with an optional explicit entrypoint policy.
pub fn project_program_with_entrypoint(
    crate_name: &str,
    program: &Program,
    topology: ProjectionTopology,
    profile: TargetProfile,
    entrypoint_override: Option<EntrypointDescriptor>,
) -> Result<ProgramProjection, String> {
    let entrypoint = resolve_entrypoint(program, entrypoint_override)?;
    entrypoint.validate_standalone_entrypoint()?;
    let entry_roots = entrypoint.name().into_iter().collect::<Vec<_>>();
    let dce = crate::spine_stage6_rust0::run_three_layer_dce(program, &entry_roots);
    let outlining = rust0_semantic_outliner::outline_program(&dce.program);
    if outlining.max_stack_depth_delta > 1 {
        return Err(format!(
            "{}: outlining stack depth delta {} exceeded flat +1 bound",
            rust0_semantic_outliner::ERR_OUTLINE_STACK_DEPTH_EXCEEDED,
            outlining.max_stack_depth_delta
        ));
    }
    let partitioned = emit_partitioned_rust0_items(crate_name, &outlining.outlined_program)?;
    let slug_map = outlining
        .fn_results
        .iter()
        .map(|result| {
            (
                result.parent_fn.clone(),
                rust0_semantic_outliner::sanitize_segment(&result.parent_fn, "core"),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let router_input = ZoneRouterInput {
        crate_name,
        slug_map: &slug_map,
        gated_proof_helpers: &dce.gated_proof_helpers,
        entrypoint: &entrypoint,
    };
    let routed = ZoneRouter::route(&router_input, &partitioned)?;
    let slots = SlotEmitter::emit_slots(topology, profile, &routed)?;
    let artifacts = TopologyProjector::project(&routed, &slots, topology, profile)?;

    Ok(ProgramProjection {
        artifacts,
        outlining,
    })
}

/// Projects `program` and persists its files using validated paths and content-aware writes.
pub fn emit_program(
    crate_name: &str,
    program: &Program,
    topology: ProjectionTopology,
    profile: TargetProfile,
    out_dir: &Path,
) -> Result<(ProgramProjection, Vec<PathBuf>), String> {
    let projection = project_program(crate_name, program, topology, profile)?;
    let paths = write_projected_artifacts(out_dir, &projection.artifacts)?;
    Ok((projection, paths))
}

fn resolve_entrypoint(
    program: &Program,
    entrypoint_override: Option<EntrypointDescriptor>,
) -> Result<EntrypointDescriptor, String> {
    let find = |name: &str| {
        program
            .functions
            .iter()
            .find(|function| function.name == name)
    };
    let entry = match &entrypoint_override {
        Some(EntrypointDescriptor::LibraryOnly) => return Ok(EntrypointDescriptor::LibraryOnly),
        Some(descriptor) => descriptor
            .name()
            .map(|name| {
                find(name).ok_or_else(|| format!("projection entrypoint `{name}` is not defined"))
            })
            .transpose()?,
        None => find("main").or_else(|| find("gift_main")),
    };
    let Some(function) = entry else {
        return Ok(EntrypointDescriptor::LibraryOnly);
    };
    let descriptor = describe_entrypoint(function);
    if let Some(requested) = entrypoint_override
        && requested != descriptor
    {
        return Err(format!(
            "projection entrypoint descriptor disagrees with the signature of `{}`",
            function.name
        ));
    }
    if !function.params.is_empty() || !function.type_params.is_empty() {
        return Err(format!(
            "projection entrypoint `{}` must have zero parameters and zero type parameters",
            function.name
        ));
    }
    Ok(descriptor)
}

fn describe_entrypoint(function: &FnDecl) -> EntrypointDescriptor {
    let ret_ty = function.ret_ty.to_rust_string();
    if function.effects.is_empty() {
        EntrypointDescriptor::PureSync {
            name: function.name.clone(),
            ret_ty,
        }
    } else {
        EntrypointDescriptor::EffectfulGeneric {
            name: function.name.clone(),
            effect_bounds: function.effects.clone(),
            ret_ty,
        }
    }
}
