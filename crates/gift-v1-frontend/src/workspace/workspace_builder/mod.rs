//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Gift v1.0 Multi-File Workspace Builder (`giftc build --workspace gift.toml`).
//!
//! Reads a `gift.toml` manifest, discovers all `src/*.gift` modules in
//! deterministic `BTreeMap` order, resolves topological module/package build
//! order, generates a SHA-256 `GiftLockfile` digest, and emits a compilable
//! pure safe Rust 2024 Cargo crate together with canonical `GFTSPAN1`
//! (`target/gift_spans.bin`) and `GFI1` (`target/<mod>.gift_iface`) binary wire
//! artifacts.

mod codegen;
mod discovery;
mod parser;
mod pipeline;
mod util;
mod validation;

#[cfg(test)]
mod tests;

pub use discovery::discover_workspace_from_manifest_dir;
pub use pipeline::build_multi_file_workspace;
pub use validation::{
    is_valid_hex_digest, validate_diamond_dependencies, validate_lockfile_integrity,
    validate_package_name, validate_safe_rel_path, verify_workspace_lockfile,
};

use crate::spine_stage1_cst_hir::SourceFile;
use crate::workspace_manifest::GiftManifest;

/// Structured output returned by [`build_multi_file_workspace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBuildOutput {
    pub package_name: String,
    pub build_order: Vec<String>,
    pub generated_files: Vec<String>,
    pub lock_digest: String,
    pub span_table_bytes: usize,
    pub iface_count: usize,
}

/// A single package dependency pin participating in diamond-conflict verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageDepPin {
    pub requester: String,
    pub dep_name: String,
    pub version: Option<String>,
    pub checksum: Option<String>,
    pub path: Option<String>,
}

/// Discovered Gift workspace manifest and file-is-module `.gift` source units ready
/// for single-spine compilation (`spine_workspace_compiler`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredWorkspace {
    pub package_name: String,
    pub package_version: String,
    pub entry_hint: Option<String>,
    pub manifest: GiftManifest,
    pub source_files: Vec<SourceFile>,
}

#[derive(Debug, Clone)]
struct DiscoveredModule {
    mod_name: String,
    rel_path: String,
    source: String,
    parsed: ParsedGiftModule,
}

#[derive(Debug, Clone, Default)]
struct ParsedGiftModule {
    declared_module: Option<String>,
    imports: Vec<String>,
    functions: Vec<GiftFunction>,
    designs: Vec<GiftDesign>,
    spans: Vec<LocalSpan>,
}

#[derive(Debug, Clone, Copy)]
struct LocalSpan {
    start_byte: u32,
    end_byte: u32,
    line: u32,
    col: u32,
}

#[derive(Debug, Clone)]
struct GiftParam {
    name: String,
    ty: String,
}

#[derive(Debug, Clone)]
struct GiftFunction {
    name: String,
    params: Vec<GiftParam>,
    ret_type: String,
    effects: Vec<String>,
    contracts: Vec<String>,
    body: String,
}

#[derive(Debug, Clone)]
struct GiftStateField {
    name: String,
    ty: String,
    default_val: Option<String>,
}

#[derive(Debug, Clone)]
struct GiftTransition {
    name: String,
    params: Vec<GiftParam>,
    body: String,
}

#[derive(Debug, Clone)]
struct GiftDesign {
    name: String,
    fields: Vec<GiftStateField>,
    invariants: Vec<String>,
    transitions: Vec<GiftTransition>,
}
