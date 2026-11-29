// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Topology projection (`SingleCrateMultiMod` & `ThreeZoneWorkspace`),
//! `TargetProfile` matrix emission (`Native`, `EmbeddedNoStd`, `Wasm32`),
//! and mtime-preserving `write_if_changed` persistence.

use super::EntrypointDescriptor;
use super::zone_router::{
    EmittedSlots, ProjectionTopology, RoutedProgram, TargetProfile, ZoneId, ZoneSlot,
};
use crate::rust0_workspace_emitter::{
    WORKSPACE_EDITION, WORKSPACE_MSRV, WORKSPACE_RESOLVER, ZONE_A_CRATE, ZONE_B_CRATE, ZONE_C_CRATE,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
const ERR_IO_META: &str = "E-IO-META";
const ERR_IO_MKDIR: &str = "E-IO-MKDIR";
const ERR_IO_PATH: &str = "E-IO-PATH";
const ERR_IO_READ: &str = "E-IO-READ";
const ERR_IO_SYMLINK: &str = "E-IO-SYMLINK";
const ERR_IO_WRITE: &str = "E-IO-WRITE";

/// Complete projected Rust 2024 file tree ready to persist via [`write_projected_artifacts`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedArtifacts {
    pub topology: ProjectionTopology,
    pub profile: TargetProfile,
    pub entrypoint: EntrypointDescriptor,
    pub files: BTreeMap<String, String>,
}

/// Projects routed and slot-emitted modules into either `SingleCrateMultiMod` or `ThreeZoneWorkspace`.
pub struct TopologyProjector;

impl TopologyProjector {
    /// Projects `routed` + `slots` under `(topology, profile)` into deterministic workspace files.
    pub fn project(
        routed: &RoutedProgram,
        slots: &EmittedSlots,
        topology: ProjectionTopology,
        profile: TargetProfile,
    ) -> Result<ProjectedArtifacts, String> {
        routed.entrypoint.validate_standalone_entrypoint()?;
        let main_rs = render_native_main_rs(routed, topology, profile)?;
        let files = match topology {
            ProjectionTopology::SingleCrateMultiMod => {
                project_single_crate_multimod(routed, slots, profile, main_rs)
            }
            ProjectionTopology::ThreeZoneWorkspace => {
                project_three_zone_workspace(routed, slots, profile, main_rs)
            }
        };

        Ok(ProjectedArtifacts {
            topology,
            profile,
            entrypoint: routed.entrypoint.clone(),
            files,
        })
    }
}

/// Writes `content` to `path` only if the file does not yet exist or its byte content differs,
/// preserving Cargo incremental build `mtime` caches while refusing symlink overwrites.
pub fn write_if_changed(path: &Path, content: &str) -> Result<bool, String> {
    reject_symlink(path)?;

    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {
            let existing = fs::read(path).map_err(|err| {
                format!(
                    "{ERR_IO_READ}: failed to read existing `{}`: {err}",
                    path.display()
                )
            })?;
            if existing == content.as_bytes() {
                return Ok(false);
            }
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(format!(
                "{ERR_IO_META}: failed to inspect `{}`: {err}",
                path.display()
            ));
        }
    }

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        reject_symlink(parent)?;
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "{ERR_IO_MKDIR}: failed to create directory `{}`: {err}",
                parent.display()
            )
        })?;
    }

    fs::write(path, content).map_err(|err| {
        format!(
            "{ERR_IO_WRITE}: failed to write `{}`: {err}",
            path.display()
        )
    })?;
    Ok(true)
}

/// Persists every file in `artifacts` under `out_dir` using [`write_if_changed`] and path validation.
pub fn write_projected_artifacts(
    out_dir: &Path,
    artifacts: &ProjectedArtifacts,
) -> Result<Vec<PathBuf>, String> {
    reject_symlink(out_dir)?;
    let mut paths = Vec::with_capacity(artifacts.files.len());
    for (rel, content) in &artifacts.files {
        let rel_path = validate_rel_path(rel)?;
        let mut cur = out_dir.to_path_buf();
        for comp in rel_path.components() {
            cur.push(comp);
            reject_symlink(&cur)?;
        }
        let _changed = write_if_changed(&cur, content)?;
        paths.push(cur);
    }
    Ok(paths)
}

fn validate_rel_path(rel: &str) -> Result<PathBuf, String> {
    if rel.trim().is_empty() || rel.contains('\\') || rel.starts_with('/') {
        return Err(format!("{ERR_IO_PATH}: invalid relative path `{rel}`"));
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(format!("{ERR_IO_PATH}: absolute path `{rel}` forbidden"));
    }
    for comp in p.components() {
        if !matches!(comp, Component::Normal(seg) if !seg.is_empty()) {
            return Err(format!(
                "{ERR_IO_PATH}: non-normal path segment in `{rel}` forbidden"
            ));
        }
    }
    Ok(p.to_path_buf())
}

fn reject_symlink(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "{ERR_IO_SYMLINK}: refusing to traverse or overwrite symlink `{}`",
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!(
            "{ERR_IO_META}: failed to inspect metadata for `{}`: {err}",
            path.display()
        )),
    }
}

/// Renders a `Cargo.toml` for a single-crate Rust 2024 build under `profile` and `entrypoint`.
fn render_single_crate_cargo_toml(
    pkg_name: &str,
    profile: TargetProfile,
    entrypoint: &EntrypointDescriptor,
) -> String {
    let lib_ident = pkg_name.replace('-', "_");
    let wasm_entrypoint = profile.has_wasm_entrypoint(entrypoint);

    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{pkg_name}\"");
    let _ = writeln!(out, "version = \"0.1.0\"");
    let _ = writeln!(out, "edition = \"{WORKSPACE_EDITION}\"");
    let _ = writeln!(out, "rust-version = \"{WORKSPACE_MSRV}\"");
    let _ = writeln!(out, "publish = false");
    let _ = writeln!(out, "autobins = false");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "name = \"{lib_ident}\"");
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    let _ = writeln!(out, "crate-type = {}", crate_types(wasm_entrypoint));

    let emit_bin = profile == TargetProfile::Native && entrypoint.name().is_some();
    if emit_bin {
        let _ = writeln!(out);
        let _ = writeln!(out, "[[bin]]");
        let _ = writeln!(out, "name = \"{pkg_name}\"");
        let _ = writeln!(out, "path = \"src/main.rs\"");
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "[features]");
    match profile {
        TargetProfile::Native => {
            let _ = writeln!(out, "default = [\"std\"]");
        }
        TargetProfile::EmbeddedNoStd | TargetProfile::Wasm32 => {
            let _ = writeln!(out, "default = []");
        }
    }
    let _ = writeln!(out, "std = []");
    let _ = writeln!(out, "gift-verify-proofs = []");

    let _ = writeln!(out);
    let _ = writeln!(out, "[lints.rust]");
    if wasm_entrypoint {
        let _ = writeln!(out, "unsafe_code = \"deny\"");
    } else {
        let _ = writeln!(out, "unsafe_code = \"forbid\"");
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints.clippy]");
    let _ = writeln!(out, "all = \"deny\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[profile.release]");
    let _ = writeln!(out, "opt-level = 3");
    let _ = writeln!(out, "lto = \"fat\"");
    let _ = writeln!(out, "codegen-units = 1");
    let _ = writeln!(out, "panic = \"abort\"");
    let _ = writeln!(out, "strip = \"symbols\"");
    out
}

fn render_native_main_rs(
    routed: &RoutedProgram,
    topology: ProjectionTopology,
    profile: TargetProfile,
) -> Result<Option<String>, String> {
    if profile != TargetProfile::Native {
        return Ok(None);
    }
    let EntrypointDescriptor::PureSync { name, ret_ty } = &routed.entrypoint else {
        return Ok(None);
    };
    let Some((ZoneId::ZoneA, ZoneSlot::Logic(slug))) = routed.symbol_slots.get(name) else {
        return Err(format!(
            "projection entrypoint `{name}` has no pure logic slot"
        ));
    };
    let lib_ident = match topology {
        ProjectionTopology::SingleCrateMultiMod => routed.crate_name.replace('-', "_"),
        ProjectionTopology::ThreeZoneWorkspace => ZONE_A_CRATE.to_owned(),
    };
    let mut out = String::from("#![forbid(unsafe_code)]\n\nfn main() {\n");
    append_main_result_dispatch(
        &format!("{lib_ident}::logic::{slug}::{name}()"),
        ret_ty,
        &mut out,
    );
    let _ = writeln!(out, "}}");
    Ok(Some(out))
}

fn append_main_result_dispatch(call_expr: &str, ret_ty: &str, out: &mut String) {
    if ret_ty.starts_with("Result<") {
        let _ = writeln!(out, "    match {call_expr} {{");
        let _ = writeln!(out, "        Ok(result) => println!(\"{{result:?}}\"),");
        let _ = writeln!(out, "        Err(err) => {{");
        let _ = writeln!(out, "            eprintln!(\"error: {{err:?}}\");");
        let _ = writeln!(out, "            std::process::exit(1);");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
    } else if ret_ty == "()" {
        let _ = writeln!(out, "    {call_expr};");
    } else {
        let _ = writeln!(out, "    let result = {call_expr};");
        let _ = writeln!(out, "    println!(\"{{result:?}}\");");
    }
}

fn project_single_crate_multimod(
    routed: &RoutedProgram,
    slots: &EmittedSlots,
    profile: TargetProfile,
    main_rs: Option<String>,
) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();

    files.insert(
        String::from(MANIFEST_CARGO_TOML),
        render_single_crate_cargo_toml(&routed.crate_name, profile, &routed.entrypoint),
    );

    files.insert(
        "src/domain/mod.rs".to_owned(),
        "//! Zone A pure domain modules.\n\npub mod error;\npub mod invariants;\npub mod state;\npub mod types;\n"
            .to_owned(),
    );
    files.insert("src/domain/error.rs".to_owned(), slots.error_rs.clone());
    files.insert("src/domain/types.rs".to_owned(), slots.types_rs.clone());
    files.insert(
        "src/domain/invariants.rs".to_owned(),
        slots.invariants_rs.clone(),
    );
    files.insert("src/domain/state.rs".to_owned(), slots.state_rs.clone());

    let mut logic_mod = String::from("//! Zone A pure domain logic modules.\n\n");
    for (slug, body) in &slots.logic_modules {
        let _ = writeln!(logic_mod, "pub mod {slug};");
        files.insert(format!("src/logic/{slug}.rs"), body.clone());
    }
    files.insert("src/logic/mod.rs".to_owned(), logic_mod);

    files.insert(
        "src/effects/mod.rs".to_owned(),
        "//! Zone B effect port definitions.\n\npub mod ports;\n".to_owned(),
    );
    files.insert("src/effects/ports.rs".to_owned(), slots.ports_rs.clone());
    files.insert("src/workflow.rs".to_owned(), slots.workflow_rs.clone());

    files.insert(
        "src/adapters/mod.rs".to_owned(),
        "//! Zone C host integration.\n\npub mod host;\n".to_owned(),
    );
    files.insert("src/adapters/host.rs".to_owned(), slots.adapters_rs.clone());

    let mut lib_rs = String::new();
    if profile != TargetProfile::Native {
        let _ = writeln!(lib_rs, "#![no_std]");
    }
    let wasm_entrypoint = profile.has_wasm_entrypoint(&routed.entrypoint);
    if wasm_entrypoint {
        let _ = writeln!(lib_rs, "#![deny(unsafe_code)]");
    } else {
        let _ = writeln!(lib_rs, "#![forbid(unsafe_code)]");
    }
    let _ = writeln!(lib_rs);
    let _ = writeln!(
        lib_rs,
        "//! Single-crate multi-module projection for `{}` ({:?}).",
        routed.crate_name, profile
    );
    if profile != TargetProfile::Native && (slots.zone_a_needs_alloc || slots.zone_b_needs_alloc) {
        let _ = writeln!(lib_rs);
        let _ = writeln!(lib_rs, "extern crate alloc;");
    }
    let _ = writeln!(lib_rs);
    let _ = writeln!(lib_rs, "pub mod adapters;");
    let _ = writeln!(lib_rs, "pub mod domain;");
    let _ = writeln!(lib_rs, "pub mod effects;");
    let _ = writeln!(lib_rs, "pub mod logic;");
    let _ = writeln!(lib_rs, "pub mod workflow;");
    if wasm_entrypoint {
        let _ = writeln!(lib_rs);
        let _ = writeln!(lib_rs, "pub use adapters::host::gift_wasm_entry;");
    }
    files.insert("src/lib.rs".to_owned(), lib_rs);

    if let Some(main_rs) = main_rs {
        files.insert("src/main.rs".to_owned(), main_rs);
    }

    files
}

fn project_three_zone_workspace(
    routed: &RoutedProgram,
    slots: &EmittedSlots,
    profile: TargetProfile,
    main_rs: Option<String>,
) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();

    files.insert(
        String::from(MANIFEST_CARGO_TOML),
        render_workspace_root_cargo_toml(routed, profile),
    );

    // Zone A: core_domain (#![no_std] + #![forbid(unsafe_code)], ZERO external deps)
    files.insert(
        format!("crates/{ZONE_A_CRATE}/{MANIFEST_CARGO_TOML}"),
        render_zone_a_cargo_toml(),
    );
    files.insert(
        format!("crates/{ZONE_A_CRATE}/src/lib.rs"),
        render_zone_a_lib_rs(&routed.crate_name, slots),
    );
    files.insert(
        format!("crates/{ZONE_A_CRATE}/src/error.rs"),
        slots.error_rs.clone(),
    );
    files.insert(
        format!("crates/{ZONE_A_CRATE}/src/types.rs"),
        slots.types_rs.clone(),
    );
    files.insert(
        format!("crates/{ZONE_A_CRATE}/src/invariants.rs"),
        slots.invariants_rs.clone(),
    );
    files.insert(
        format!("crates/{ZONE_A_CRATE}/src/state.rs"),
        slots.state_rs.clone(),
    );
    let mut logic_mod = String::from("//! Zone A pure domain logic modules.\n\n");
    for (slug, body) in &slots.logic_modules {
        let _ = writeln!(logic_mod, "pub mod {slug};");
        files.insert(
            format!("crates/{ZONE_A_CRATE}/src/logic/{slug}.rs"),
            body.clone(),
        );
    }
    files.insert(format!("crates/{ZONE_A_CRATE}/src/logic/mod.rs"), logic_mod);

    // Zone B: app_workflow (#![no_std] + #![forbid(unsafe_code)], depends ONLY on core_domain)
    files.insert(
        format!("crates/{ZONE_B_CRATE}/{MANIFEST_CARGO_TOML}"),
        render_zone_b_cargo_toml(routed),
    );
    files.insert(
        format!("crates/{ZONE_B_CRATE}/src/lib.rs"),
        render_zone_b_lib_rs(&routed.crate_name, slots),
    );
    files.insert(
        format!("crates/{ZONE_B_CRATE}/src/ports.rs"),
        slots.ports_rs.clone(),
    );
    files.insert(
        format!("crates/{ZONE_B_CRATE}/src/workflow.rs"),
        slots.workflow_rs.clone(),
    );

    files.insert(
        format!("crates/{ZONE_C_CRATE}/{MANIFEST_CARGO_TOML}"),
        render_zone_c_cargo_toml(routed, profile),
    );
    files.insert(
        format!("crates/{ZONE_C_CRATE}/src/lib.rs"),
        render_zone_c_lib_rs(routed, profile),
    );
    files.insert(
        format!("crates/{ZONE_C_CRATE}/src/adapters.rs"),
        slots.adapters_rs.clone(),
    );

    if let Some(main_rs) = main_rs {
        files.insert(format!("crates/{ZONE_C_CRATE}/src/main.rs"), main_rs);
    }

    files
}

fn render_workspace_root_cargo_toml(routed: &RoutedProgram, profile: TargetProfile) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Auto-generated 3-zone Rust 2024 workspace ({:?}).",
        profile
    );
    let _ = writeln!(out, "[workspace]");
    let _ = writeln!(out, "members = [");
    let _ = writeln!(out, "    \"crates/{ZONE_A_CRATE}\",");
    let _ = writeln!(out, "    \"crates/{ZONE_B_CRATE}\",");
    let _ = writeln!(out, "    \"crates/{ZONE_C_CRATE}\",");
    let _ = writeln!(out, "]");
    let _ = writeln!(out, "resolver = \"{WORKSPACE_RESOLVER}\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[workspace.package]");
    let _ = writeln!(out, "version = \"0.1.0\"");
    let _ = writeln!(out, "edition = \"{WORKSPACE_EDITION}\"");
    let _ = writeln!(out, "rust-version = \"{WORKSPACE_MSRV}\"");
    let _ = writeln!(out, "license = \"MPL-2.0\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[workspace.lints.rust]");
    if profile.has_wasm_entrypoint(&routed.entrypoint) {
        let _ = writeln!(out, "unsafe_code = \"deny\"");
    } else {
        let _ = writeln!(out, "unsafe_code = \"forbid\"");
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "[workspace.lints.clippy]");
    let _ = writeln!(out, "all = \"deny\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[profile.release]");
    let _ = writeln!(out, "opt-level = 3");
    let _ = writeln!(out, "lto = \"fat\"");
    let _ = writeln!(out, "codegen-units = 1");
    let _ = writeln!(out, "panic = \"abort\"");
    let _ = writeln!(out, "strip = \"symbols\"");
    let _ = writeln!(out, "# Project: {}", routed.crate_name);
    out
}

fn render_zone_a_cargo_toml() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{ZONE_A_CRATE}\"");
    let _ = writeln!(out, "version.workspace = true");
    let _ = writeln!(out, "edition.workspace = true");
    let _ = writeln!(out, "rust-version.workspace = true");
    let _ = writeln!(out, "license.workspace = true");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[features]");
    let _ = writeln!(out, "gift-verify-proofs = []");
    let _ = writeln!(out);
    let _ = writeln!(out, "[dependencies]");
    let _ = writeln!(
        out,
        "# Zone A invariant: strictly zero external dependencies."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints]");
    let _ = writeln!(out, "workspace = true");
    out
}

fn render_zone_a_lib_rs(project_name: &str, slots: &EmittedSlots) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "//! Zone A pure domain kernel for `{project_name}`.");
    if slots.zone_a_needs_alloc {
        let _ = writeln!(out);
        let _ = writeln!(out, "extern crate alloc;");
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "pub mod error;");
    let _ = writeln!(out, "pub mod invariants;");
    let _ = writeln!(out, "pub mod logic;");
    let _ = writeln!(out, "pub mod state;");
    let _ = writeln!(out, "pub mod types;");
    out
}

fn render_zone_b_cargo_toml(routed: &RoutedProgram) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{ZONE_B_CRATE}\"");
    let _ = writeln!(out, "version.workspace = true");
    let _ = writeln!(out, "edition.workspace = true");
    let _ = writeln!(out, "rust-version.workspace = true");
    let _ = writeln!(out, "license.workspace = true");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[features]");
    let _ = writeln!(out, "gift-verify-proofs = []");
    let _ = writeln!(out);
    let _ = writeln!(out, "[dependencies]");
    render_zone_dependencies(&mut out, routed.dependency_zones(ZoneId::ZoneB));
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints]");
    let _ = writeln!(out, "workspace = true");
    out
}

fn render_zone_b_lib_rs(project_name: &str, slots: &EmittedSlots) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "//! Zone B application workflow for `{project_name}`.");
    if slots.zone_b_needs_alloc {
        let _ = writeln!(out);
        let _ = writeln!(out, "extern crate alloc;");
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "pub mod ports;");
    let _ = writeln!(out, "pub mod workflow;");
    out
}

fn render_zone_c_cargo_toml(routed: &RoutedProgram, profile: TargetProfile) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{ZONE_C_CRATE}\"");
    let _ = writeln!(out, "version.workspace = true");
    let _ = writeln!(out, "edition.workspace = true");
    let _ = writeln!(out, "rust-version.workspace = true");
    let _ = writeln!(out, "license.workspace = true");
    let _ = writeln!(out, "autobins = false");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "name = \"{ZONE_C_CRATE}\"");
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    let _ = writeln!(
        out,
        "crate-type = {}",
        crate_types(profile.has_wasm_entrypoint(&routed.entrypoint))
    );

    if profile == TargetProfile::Native && routed.entrypoint.name().is_some() {
        let _ = writeln!(out);
        let _ = writeln!(out, "[[bin]]");
        let _ = writeln!(out, "name = \"{}\"", routed.crate_name);
        let _ = writeln!(out, "path = \"src/main.rs\"");
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "[features]");
    let _ = writeln!(out, "gift-verify-proofs = []");
    let _ = writeln!(out);
    let _ = writeln!(out, "[dependencies]");
    let mut dependency_zones = routed.dependency_zones(ZoneId::ZoneC);
    let has_entry_wrapper = (profile == TargetProfile::Native
        && routed.entrypoint.name().is_some())
        || profile.has_wasm_entrypoint(&routed.entrypoint);
    if has_entry_wrapper {
        dependency_zones.insert(ZoneId::ZoneA);
    }
    render_zone_dependencies(&mut out, dependency_zones);
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints]");
    let _ = writeln!(out, "workspace = true");
    out
}

fn render_zone_dependencies(out: &mut String, zones: impl IntoIterator<Item = ZoneId>) {
    for zone in zones {
        let name = match zone {
            ZoneId::ZoneA => ZONE_A_CRATE,
            ZoneId::ZoneB => ZONE_B_CRATE,
            ZoneId::ZoneC => ZONE_C_CRATE,
        };
        let _ = writeln!(out, "{name} = {{ path = \"../{name}\" }}");
    }
}

fn render_zone_c_lib_rs(routed: &RoutedProgram, profile: TargetProfile) -> String {
    let mut out = String::new();
    if profile != TargetProfile::Native {
        let _ = writeln!(out, "#![no_std]");
    }
    let wasm_entrypoint = profile.has_wasm_entrypoint(&routed.entrypoint);
    if wasm_entrypoint {
        let _ = writeln!(out, "#![deny(unsafe_code)]");
    } else {
        let _ = writeln!(out, "#![forbid(unsafe_code)]");
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Zone C host integration for `{}` ({profile:?}).",
        routed.crate_name
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "pub mod adapters;");
    if wasm_entrypoint {
        let _ = writeln!(out);
        let _ = writeln!(out, "pub use adapters::gift_wasm_entry;");
    }
    out
}

const fn crate_types(wasm_entrypoint: bool) -> &'static str {
    if wasm_entrypoint {
        "[\"cdylib\", \"rlib\"]"
    } else {
        "[\"rlib\"]"
    }
}
