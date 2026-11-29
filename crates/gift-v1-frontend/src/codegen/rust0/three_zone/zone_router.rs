// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Zone routing, dependency-driven import resolution, and slot emission for the
//! unified 3-zone Rust-0 codegen spine.

use super::EntrypointDescriptor;
use crate::spine_stage6_rust0::PartitionedRust0Items;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const ERR_ZONE_REVERSE_DEP: &str = "E-ZONE-REVERSE-DEP";
const ERR_ZONE_INVALID_TARGET_PROFILE: &str = "E-ZONE-TARGET-PROFILE";
const DEFAULT_LOGIC_SLUG: &str = "core";

/// Architectural zone identifier in the strict acyclic DAG (`ZoneA <- ZoneB <- ZoneC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ZoneId {
    ZoneA,
    ZoneB,
    ZoneC,
}

/// Canonical module slot within the 3-zone architectural layout.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ZoneSlot {
    Error,
    Types,
    Invariants,
    State,
    Logic(String),
    Ports,
    Workflow,
    Adapters,
    Entrypoint,
}

/// Output layout topology produced by [`super::TopologyProjector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProjectionTopology {
    /// Single Cargo crate with multi-module architectural directories:
    /// `src/domain/{error,types,invariants,state}.rs`, `src/logic/<slug>.rs`,
    /// `src/effects/ports.rs`, `src/adapters/host.rs`, `src/lib.rs`, optional `src/main.rs`.
    SingleCrateMultiMod,
    /// Three-crate acyclic Cargo workspace:
    /// `crates/core_domain`, `crates/app_workflow`, `crates/host_runtime`, root `Cargo.toml`.
    ThreeZoneWorkspace,
}

/// Target compilation profile matrix controlling `#![no_std]`, crate types, and FFI shims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub enum TargetProfile {
    /// Host OS target (`bin+lib` / `main.rs` gated by entrypoint).
    #[default]
    Native,
    /// Bare-metal `#![no_std]` `rlib` across all zones; never emits `main.rs` or `println!`.
    EmbeddedNoStd,
    /// `no_std` library or `cdylib+rlib` target with a pure Zone C entrypoint export.
    Wasm32,
}

impl TargetProfile {
    /// Parses a CLI/manifest target profile name into a [`TargetProfile`].
    pub fn from_str_name(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "native" | "host" | "server" => Ok(Self::Native),
            "embedded" | "embedded_nostd" | "embedded-nostd" | "nostd" | "no_std" => {
                Ok(Self::EmbeddedNoStd)
            }
            "wasm" | "wasm32" => Ok(Self::Wasm32),
            other => Err(format!(
                "{ERR_ZONE_INVALID_TARGET_PROFILE}: unknown target profile `{other}` (expected native, embedded, or wasm32)"
            )),
        }
    }

    pub(super) fn has_wasm_entrypoint(self, entrypoint: &EntrypointDescriptor) -> bool {
        self == Self::Wasm32 && matches!(entrypoint, EntrypointDescriptor::PureSync { .. })
    }
}

/// A single lowered Rust-0 item assigned to a deterministic `(ZoneId, ZoneSlot)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedItem {
    pub name: String,
    pub zone: ZoneId,
    pub slot: ZoneSlot,
    pub deps: BTreeSet<String>,
    pub rust_code: String,
}

/// Complete routed program ready for [`ImportResolver`] and [`SlotEmitter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedProgram {
    pub crate_name: String,
    pub items: Vec<RoutedItem>,
    pub entrypoint: EntrypointDescriptor,
    pub logic_slugs: Vec<String>,
    pub symbol_slots: BTreeMap<String, (ZoneId, ZoneSlot)>,
    pub needs_decimal_rescale: bool,
    pub has_proof_helpers: bool,
}

impl RoutedProgram {
    /// Dependencies implied by cross-zone imports of routed items.
    pub(super) fn dependency_zones(&self, zone: ZoneId) -> BTreeSet<ZoneId> {
        self.items
            .iter()
            .filter(|item| item.zone == zone)
            .flat_map(|item| &item.deps)
            .filter_map(|dep| self.symbol_slots.get(dep).map(|(zone, _)| *zone))
            .filter(|dep_zone| *dep_zone < zone)
            .collect()
    }
}

/// Rendered module bodies for every slot prior to topology projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedSlots {
    pub error_rs: String,
    pub types_rs: String,
    pub invariants_rs: String,
    pub state_rs: String,
    pub logic_modules: BTreeMap<String, String>,
    pub ports_rs: String,
    pub workflow_rs: String,
    pub adapters_rs: String,
    pub zone_a_needs_alloc: bool,
    pub zone_b_needs_alloc: bool,
}

/// Context passed into [`ZoneRouter::route`] (keeps parameter count `<= 4`).
pub struct ZoneRouterInput<'a> {
    pub crate_name: &'a str,
    pub slug_map: &'a BTreeMap<String, String>,
    pub gated_proof_helpers: &'a str,
    pub entrypoint: &'a EntrypointDescriptor,
}

/// Routes lowered Rust-0 items into Zones A, B, and C with strict DAG enforcement.
pub struct ZoneRouter;

impl ZoneRouter {
    /// Partitions `input.program` into deterministic [`RoutedItem`] slots and verifies
    /// zero reverse dependencies (`ZoneA` never references `ZoneB`/`ZoneC`; `ZoneB` never references `ZoneC`).
    pub fn route(
        input: &ZoneRouterInput<'_>,
        partitioned: &PartitionedRust0Items,
    ) -> Result<RoutedProgram, String> {
        let mut items: Vec<RoutedItem> = Vec::new();
        let mut symbol_slots: BTreeMap<String, (ZoneId, ZoneSlot)> = BTreeMap::new();
        let mut logic_slug_set: BTreeSet<String> = BTreeSet::new();

        for (name, src) in &partitioned.error_enums {
            symbol_slots.insert(name.clone(), (ZoneId::ZoneA, ZoneSlot::Error));
            items.push(RoutedItem {
                name: name.clone(),
                zone: ZoneId::ZoneA,
                slot: ZoneSlot::Error,
                deps: BTreeSet::new(),
                rust_code: src.clone(),
            });
        }
        if let Some((union_name, union_src)) = &partitioned.internal_error_union {
            symbol_slots.insert(union_name.clone(), (ZoneId::ZoneA, ZoneSlot::Error));
            items.push(RoutedItem {
                name: union_name.clone(),
                zone: ZoneId::ZoneA,
                slot: ZoneSlot::Error,
                deps: BTreeSet::new(),
                rust_code: union_src.trim().to_owned(),
            });
        }
        if let Some(dec_src) = &partitioned.decimal_rescale_helper {
            symbol_slots.insert("DecimalError".to_owned(), (ZoneId::ZoneA, ZoneSlot::Error));
            symbol_slots.insert(
                "gift_decimal_rescale".to_owned(),
                (ZoneId::ZoneA, ZoneSlot::Error),
            );
            let promoted =
                dec_src.replace("fn gift_decimal_rescale(", "pub fn gift_decimal_rescale(");
            items.push(RoutedItem {
                name: "gift_decimal_rescale".to_owned(),
                zone: ZoneId::ZoneA,
                slot: ZoneSlot::Error,
                deps: BTreeSet::new(),
                rust_code: promoted.trim().to_owned(),
            });
        }

        for (name, src) in &partitioned.type_decls {
            symbol_slots.insert(name.clone(), (ZoneId::ZoneA, ZoneSlot::Types));
            items.push(RoutedItem {
                name: name.clone(),
                zone: ZoneId::ZoneA,
                slot: ZoneSlot::Types,
                deps: BTreeSet::new(),
                rust_code: src.clone(),
            });
        }
        if let Some(scratch_src) = &partitioned.step_scratch {
            symbol_slots.insert("StepScratch".to_owned(), (ZoneId::ZoneA, ZoneSlot::Types));
            items.push(RoutedItem {
                name: "StepScratch".to_owned(),
                zone: ZoneId::ZoneA,
                slot: ZoneSlot::Types,
                deps: BTreeSet::new(),
                rust_code: scratch_src.clone(),
            });
        }

        for (design_name, src) in &partitioned.design_items {
            let state_name = format!("{design_name}State");
            let event_name = format!("{design_name}Event");
            symbol_slots.insert(design_name.clone(), (ZoneId::ZoneA, ZoneSlot::State));
            symbol_slots.insert(state_name, (ZoneId::ZoneA, ZoneSlot::State));
            symbol_slots.insert(event_name, (ZoneId::ZoneA, ZoneSlot::State));
            items.push(RoutedItem {
                name: design_name.clone(),
                zone: ZoneId::ZoneA,
                slot: ZoneSlot::State,
                deps: BTreeSet::new(),
                rust_code: src.clone(),
            });
        }

        let gated_src = if input.gated_proof_helpers.trim().is_empty() {
            partitioned.gated_proof_helpers.trim().to_owned()
        } else {
            input.gated_proof_helpers.trim().to_owned()
        };
        let has_proof_helpers = !gated_src.is_empty();
        if has_proof_helpers {
            symbol_slots.insert(
                "gift_proof_helpers".to_owned(),
                (ZoneId::ZoneA, ZoneSlot::Invariants),
            );
            items.push(RoutedItem {
                name: "gift_proof_helpers".to_owned(),
                zone: ZoneId::ZoneA,
                slot: ZoneSlot::Invariants,
                deps: BTreeSet::new(),
                rust_code: gated_src,
            });
        }

        for (fn_name, src) in &partitioned.pure_fns {
            let slug = input
                .slug_map
                .get(fn_name)
                .cloned()
                .unwrap_or_else(|| DEFAULT_LOGIC_SLUG.to_owned());
            let slot = ZoneSlot::Logic(slug.clone());
            logic_slug_set.insert(slug);
            symbol_slots.insert(fn_name.clone(), (ZoneId::ZoneA, slot.clone()));
            items.push(RoutedItem {
                name: fn_name.clone(),
                zone: ZoneId::ZoneA,
                slot,
                deps: BTreeSet::new(),
                rust_code: src.clone(),
            });
        }
        if logic_slug_set.is_empty() {
            logic_slug_set.insert(DEFAULT_LOGIC_SLUG.to_owned());
        }

        for (trait_name, src) in &partitioned.effect_traits {
            symbol_slots.insert(trait_name.clone(), (ZoneId::ZoneB, ZoneSlot::Ports));
            items.push(RoutedItem {
                name: trait_name.clone(),
                zone: ZoneId::ZoneB,
                slot: ZoneSlot::Ports,
                deps: BTreeSet::new(),
                rust_code: src.clone(),
            });
        }

        for (fn_name, src) in &partitioned.effectful_fns {
            symbol_slots.insert(fn_name.clone(), (ZoneId::ZoneB, ZoneSlot::Workflow));
            items.push(RoutedItem {
                name: fn_name.clone(),
                zone: ZoneId::ZoneB,
                slot: ZoneSlot::Workflow,
                deps: BTreeSet::new(),
                rust_code: src.clone(),
            });
        }

        let known_symbols: BTreeSet<String> = symbol_slots.keys().cloned().collect();
        for item in &mut items {
            let tokens = collect_ident_tokens(&item.rust_code);
            for sym in &known_symbols {
                if sym != &item.name && tokens.contains(sym.as_str()) {
                    item.deps.insert(sym.clone());
                }
            }
            for dep in &item.deps {
                if let Some((dep_zone, _)) = symbol_slots.get(dep)
                    && *dep_zone > item.zone
                {
                    return Err(format!(
                        "{ERR_ZONE_REVERSE_DEP}: `{}` in {:?} must not depend on `{dep}` in {:?}",
                        item.name, item.zone, dep_zone
                    ));
                }
            }
        }

        Ok(RoutedProgram {
            crate_name: input.crate_name.to_owned(),
            items,
            entrypoint: input.entrypoint.clone(),
            logic_slugs: logic_slug_set.into_iter().collect(),
            symbol_slots,
            needs_decimal_rescale: partitioned.needs_decimal_rescale,
            has_proof_helpers,
        })
    }
}

/// Resolves cross-slot and cross-crate `use` imports deterministically for each slot.
pub struct ImportResolver;

impl ImportResolver {
    /// Computes sorted, deduplicated `use <module>::{...};` lines required by `slot_items`
    /// under `topology`, omitting self-slot symbols and never emitting glob imports.
    #[must_use]
    pub fn resolve_imports(
        topology: ProjectionTopology,
        target_slot: &ZoneSlot,
        routed: &RoutedProgram,
        slot_items: &[&RoutedItem],
    ) -> Vec<String> {
        let target_zone = slot_zone_id(target_slot);
        let mut grouped: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for item in slot_items {
            for dep in &item.deps {
                let Some((dep_zone, dep_slot)) = routed.symbol_slots.get(dep) else {
                    continue;
                };
                if dep_slot == target_slot || *dep_zone > target_zone {
                    continue;
                }
                let path = import_module_path(topology, target_zone, dep_slot);
                grouped.entry(path).or_default().insert(dep.clone());
            }
        }

        let mut lines = Vec::with_capacity(grouped.len());
        for (mod_path, syms) in grouped {
            if syms.len() == 1 {
                if let Some(only) = syms.iter().next() {
                    lines.push(format!("use {mod_path}::{only};"));
                }
            } else {
                let joined: Vec<&str> = syms.iter().map(String::as_str).collect();
                lines.push(format!("use {mod_path}::{{{}}};", joined.join(", ")));
            }
        }
        lines
    }
}

/// Emits complete module source strings for every slot using [`ImportResolver`].
pub struct SlotEmitter;

impl SlotEmitter {
    /// Renders all Zone A, B, and C module slot bodies for `(topology, profile)`.
    pub fn emit_slots(
        topology: ProjectionTopology,
        profile: TargetProfile,
        routed: &RoutedProgram,
    ) -> Result<EmittedSlots, String> {
        let error_rs = render_slot_module(
            topology,
            &ZoneSlot::Error,
            "Zone A domain error types.",
            routed,
        );
        let types_rs = render_slot_module(
            topology,
            &ZoneSlot::Types,
            "Zone A domain value records and enums.",
            routed,
        );
        let invariants_rs = render_slot_module(
            topology,
            &ZoneSlot::Invariants,
            "Zone A proof-gated invariants and conservation witnesses.",
            routed,
        );
        let state_rs = render_slot_module(
            topology,
            &ZoneSlot::State,
            "Zone A zero-allocation state machines.",
            routed,
        );

        let mut logic_modules = BTreeMap::new();
        for slug in &routed.logic_slugs {
            let slot = ZoneSlot::Logic(slug.clone());
            let doc = format!("Zone A pure deterministic domain logic (`{slug}`).");
            let body = render_slot_module(topology, &slot, &doc, routed);
            logic_modules.insert(slug.clone(), body);
        }

        let ports_rs = render_slot_module(
            topology,
            &ZoneSlot::Ports,
            "Zone B static evidence-passing effect port traits.",
            routed,
        );
        let workflow_rs = render_slot_module(
            topology,
            &ZoneSlot::Workflow,
            "Zone B effect-polymorphic application workflows.",
            routed,
        );

        let adapters_rs = render_zone_c_adapters(topology, profile, routed)?;

        let zone_a_needs_alloc = [&error_rs, &types_rs, &invariants_rs, &state_rs]
            .into_iter()
            .chain(logic_modules.values())
            .any(|src| module_needs_alloc(src));
        let zone_b_needs_alloc = [&ports_rs, &workflow_rs]
            .into_iter()
            .any(|src| module_needs_alloc(src));

        Ok(EmittedSlots {
            error_rs,
            types_rs,
            invariants_rs,
            state_rs,
            logic_modules,
            ports_rs,
            workflow_rs,
            adapters_rs,
            zone_a_needs_alloc,
            zone_b_needs_alloc,
        })
    }
}

const fn slot_zone_id(slot: &ZoneSlot) -> ZoneId {
    match slot {
        ZoneSlot::Error
        | ZoneSlot::Types
        | ZoneSlot::Invariants
        | ZoneSlot::State
        | ZoneSlot::Logic(_) => ZoneId::ZoneA,
        ZoneSlot::Ports | ZoneSlot::Workflow => ZoneId::ZoneB,
        ZoneSlot::Adapters | ZoneSlot::Entrypoint => ZoneId::ZoneC,
    }
}

fn import_module_path(
    topology: ProjectionTopology,
    from_zone: ZoneId,
    dep_slot: &ZoneSlot,
) -> String {
    match topology {
        ProjectionTopology::SingleCrateMultiMod => match dep_slot {
            ZoneSlot::Error => "crate::domain::error".to_owned(),
            ZoneSlot::Types => "crate::domain::types".to_owned(),
            ZoneSlot::Invariants => "crate::domain::invariants".to_owned(),
            ZoneSlot::State => "crate::domain::state".to_owned(),
            ZoneSlot::Logic(slug) => format!("crate::logic::{slug}"),
            ZoneSlot::Ports => "crate::effects::ports".to_owned(),
            ZoneSlot::Workflow => "crate::workflow".to_owned(),
            ZoneSlot::Adapters => "crate::adapters::host".to_owned(),
            ZoneSlot::Entrypoint => "crate".to_owned(),
        },
        ProjectionTopology::ThreeZoneWorkspace => {
            let zone_a_prefix = if from_zone == ZoneId::ZoneA {
                "crate"
            } else {
                "core_domain"
            };
            let zone_b_prefix = if from_zone == ZoneId::ZoneB {
                "crate"
            } else {
                "app_workflow"
            };
            match dep_slot {
                ZoneSlot::Error => format!("{zone_a_prefix}::error"),
                ZoneSlot::Types => format!("{zone_a_prefix}::types"),
                ZoneSlot::Invariants => format!("{zone_a_prefix}::invariants"),
                ZoneSlot::State => format!("{zone_a_prefix}::state"),
                ZoneSlot::Logic(slug) => format!("{zone_a_prefix}::logic::{slug}"),
                ZoneSlot::Ports => format!("{zone_b_prefix}::ports"),
                ZoneSlot::Workflow => format!("{zone_b_prefix}::workflow"),
                ZoneSlot::Adapters => "crate::adapters".to_owned(),
                ZoneSlot::Entrypoint => "crate".to_owned(),
            }
        }
    }
}

fn render_slot_module(
    topology: ProjectionTopology,
    slot: &ZoneSlot,
    doc: &str,
    routed: &RoutedProgram,
) -> String {
    let slot_items: Vec<&RoutedItem> = routed
        .items
        .iter()
        .filter(|item| &item.slot == slot)
        .collect();
    let imports = ImportResolver::resolve_imports(topology, slot, routed, &slot_items);

    let mut out = String::new();
    let _ = writeln!(out, "//! {doc}");
    if !imports.is_empty() {
        let _ = writeln!(out);
        for line in imports {
            let _ = writeln!(out, "{line}");
        }
    }
    for item in slot_items {
        if !item.rust_code.trim().is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(out, "{}", item.rust_code.trim());
        }
    }
    out
}

fn render_zone_c_adapters(
    topology: ProjectionTopology,
    profile: TargetProfile,
    routed: &RoutedProgram,
) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(out, "//! Zone C host integration ({profile:?} profile).");
    if routed.items.iter().any(|item| item.slot == ZoneSlot::Ports) {
        let port_path = import_module_path(topology, ZoneId::ZoneC, &ZoneSlot::Ports);
        let _ = writeln!(out, "//!");
        let _ = writeln!(
            out,
            "//! Implement the required `{port_path}` traits on a host provider and pass it to the workflow."
        );
    }

    if profile.has_wasm_entrypoint(&routed.entrypoint)
        && let EntrypointDescriptor::PureSync { name, ret_ty } = &routed.entrypoint
    {
        let Some((ZoneId::ZoneA, slot @ ZoneSlot::Logic(_))) = routed.symbol_slots.get(name) else {
            return Err(format!(
                "projection entrypoint `{name}` has no pure logic slot"
            ));
        };
        let path = import_module_path(topology, ZoneId::ZoneC, slot);
        append_wasm32_boundary_shim(&format!("{path}::{name}"), ret_ty, &mut out)?;
    }
    Ok(out)
}

fn append_wasm32_boundary_shim(target: &str, ret_ty: &str, out: &mut String) -> Result<(), String> {
    let return_expr = match ret_ty {
        "()" | "Unit" => "let () = res;\n    0",
        "bool" | "Bool" => "i64::from(res)",
        "i128" => "i64::try_from(res).unwrap_or(-1)",
        _ if ret_ty.starts_with("Result<") => "match res { Ok(_) => 0, Err(_) => 1 }",
        _ => {
            return Err(format!(
                "wasm32 entrypoint `{target}` has no scalar ABI for return type `{ret_ty}`"
            ));
        }
    };
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "// SAFETY: Single-threaded Wasm32 C-ABI boundary export delegates strictly to safe Zone A Rust-0 logic without raw pointer dereferences."
    );
    let _ = writeln!(
        out,
        "#[allow(unsafe_code, reason = \"Wasm32 C-ABI cdylib boundary export\")]"
    );
    let _ = writeln!(out, "#[unsafe(no_mangle)]");
    let _ = writeln!(out, "pub extern \"C\" fn gift_wasm_entry() -> i64 {{");
    let _ = writeln!(out, "    let res = {target}();");
    let _ = writeln!(out, "    {return_expr}");
    let _ = writeln!(out, "}}");
    Ok(())
}

fn collect_ident_tokens(src: &str) -> BTreeSet<&str> {
    let mut tokens = BTreeSet::new();
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if let Some(tok) = src.get(start..i) {
                tokens.insert(tok);
            }
        } else {
            i += 1;
        }
    }
    tokens
}

fn module_needs_alloc(src: &str) -> bool {
    let tokens = collect_ident_tokens(src);
    tokens.contains("String") || tokens.contains("Vec") || tokens.contains("Box")
}
