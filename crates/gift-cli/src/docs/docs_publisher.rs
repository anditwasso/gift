// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `docs_publisher`: World-Standard In-Repo Engineering Documentation & Diagram Publisher
//! (`giftc docs-sync`) for Pure Unified Gift v1.0.
//!
//! Organizes all 24 projected engineering diagrams, machine-readable industry standards
//! (Structurizr C4 DSL, PNML, SysML v2, PLCopen IEC 61131-3 XML, CycloneDX 1.5 SBOM,
//! W3C/SIGTERM Observability), polyglot contracts/targets, and the offline HTML5 Atlas
//! into a deterministic ISO/IEC/IEEE 42010 directory tree with clickable Markdown indexes
//! and a SHA-256 verified `engineering_manifest.json`.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + `serde`/`serde_json` + `gift_v1_frontend::graph_projector`
//! - Strictly deterministic ordering via `BTreeMap` / `BTreeSet` (zero `HashMap`/`HashSet`)
//! - Strict path-containment validation (rejects `..`, absolute paths, and backslashes)

const BUF_CAP_2K: usize = 2_048;
const BUF_CAP_4K: usize = 4_096;
use std::collections::BTreeMap;

const ERR_DOCS_JSON: &str = "E-DOCS-JSON";
const ERR_DOCS_SYMLINK: &str = "E-DOCS-SYMLINK";
const ERR_DOCS_IO: &str = "E-DOCS-IO";
const ERR_DOCS_PATH: &str = "E-DOCS-PATH";
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

use gift_v1_frontend::atlas_composer::AtlasDiagramCard;
use gift_v1_frontend::graph_projector::{ProjectedArtifacts, project_all_engineering_graphs};
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

/// Canonical default output directory for generated project engineering docs.
pub const DEFAULT_DOCS_OUT_DIR: &str = "docs/generated";

/// Canonical lowercase manifest filename under `docs_root`.
pub const MANIFEST_FILENAME: &str = "engineering_manifest.json";

/// Maximum single file size (16 MiB) permitted for bounded reads.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Canonical ISO/IEC/IEEE 42010 directory slugs under `docs_root`.
///
/// The five viewpoint folders live under `views/` and the polyglot contract projections under
/// `contracts/`. This is the layout pinned by `SPEC-CONST-00` §4, `SPEC-M6`
/// (`WORLD_STANDARD_DOCS_ARCHITECTURE.md`), the `WS-26`/`WS-09` governance matrix links, and
/// the ≥24 in-repo SVG ratchet in `scripts/check_ssot.py` (check 20), which only counts SVGs
/// under `docs/generated/views/`.
const DIR_ARCH: &str = "views/01_architecture";
const DIR_BEHAVIOR: &str = "views/02_behavior_and_protocols";
const DIR_DATA_SEC: &str = "views/03_data_security_and_proofs";
const DIR_IND_OPS: &str = "views/04_industrial_mbse_and_ops";
const DIR_ENTERPRISE: &str = "views/05_enterprise_views";
const DIR_CONTRACTS: &str = "contracts";
const DIR_ATLAS: &str = "atlas";

const ALL_CATEGORY_DIRS: [(&str, &str, &str); 6] = [
    (
        DIR_ARCH,
        "01. Architecture & Structure",
        "C4 Context/Container, Module DAG, Zone Topology, Domain Class Hierarchy, Mermaid/DOT sources, and Structurizr C4 DSL.",
    ),
    (
        DIR_BEHAVIOR,
        "02. Behavior, Protocols & Concurrency",
        "UML State Machine, Sequence Diagram, Control Flow Graph, Petri Net (PNML), and Saga 4-Way Recovery.",
    ),
    (
        DIR_DATA_SEC,
        "03. Data, Security & Formal Proofs",
        "ERD & Schema Evolution, IFC/STRIDE Threat Model, MVS-2A Borrow Lifetime, Wall 2 GFC1 Proof DAG, and Target-Derived Stack Bound (<= thread_stack/4) & Fuel Heatmap.",
    ),
    (
        DIR_IND_OPS,
        "04. Industrial MBSE, Automation & Production Ops",
        "SysML v2 MBSE, IEC 61131-3 PLCopen XML SFC/ST, CycloneDX 1.5 SLSA SBOM, and W3C Observability / SIGTERM Drain.",
    ),
    (
        DIR_ENTERPRISE,
        "05. Enterprise Engineering Views",
        "DFD Data Flow, BPMN 2.0 Swimlane, Call Graph, Fault Tree Analysis (FTA), Event Storming, and Component/Service Mesh.",
    ),
    (
        DIR_CONTRACTS,
        "06. Polyglot Contracts, Targets & Verification",
        "OpenAPI 3.1, Protobuf, TypeScript/Python SDK bindings, Wasm WIT, Embedded #![no_std] targets, Traceability, and Benchmarks.",
    ),
];

/// Summary returned by [`publish_engineering_docs`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocsSyncSummary {
    pub out_root: String,
    pub svgs_written: usize,
    pub standard_files_written: usize,
    pub markdown_pages_written: usize,
    pub manifest_path: String,
}

/// Deterministic per-file record stored inside `engineering_manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ManifestEntry {
    path: String,
    category: String,
    kind: String,
    bytes: usize,
    sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gitignored: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    regenerate_command: Option<String>,
}

/// Deterministic top-level `engineering_manifest.json` schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct EngineeringManifest {
    schema_version: String,
    standard: String,
    project_name: String,
    files_scanned: usize,
    diagram_count: usize,
    used_graphviz_wheel: bool,
    svgs_written: usize,
    standard_files_written: usize,
    markdown_pages_written: usize,
    total_files: usize,
    files: Vec<ManifestEntry>,
}

/// Internal tracking record for a written diagram artifact.
#[derive(Debug, Clone)]
struct PublishedDiagram {
    id: String,
    title: String,
    purpose: String,
    category_dir: &'static str,
    svg_rel: String,
    mmd_rel: Option<String>,
    dot_rel: Option<String>,
    node_count: usize,
    edge_count: usize,
}

/// Internal tracking record for a written standard or contract artifact.
#[derive(Debug, Clone)]
struct PublishedArtifact {
    category_dir: &'static str,
    filename: String,
    rel_path: String,
    description: String,
}

/// Publishes a complete ISO/IEC/IEEE 42010 in-repo engineering documentation tree
/// under `docs_root` from the supplied Gift source files, optional `gift.toml`,
/// and any additional contract/target documents in `extra_docs`.
///
/// By default, `atlas/engineering_graphs.html` is recorded in `engineering_manifest.json`
/// as `"status": "on-demand"` (`"gitignored": true`) without writing it to disk so it
/// does not conflict with `scripts/check_ssot.py`. Call
/// [`publish_engineering_docs_with_options`] with `emit_html_atlas = true` to materialize
/// the interactive HTML atlas on demand.
pub fn publish_engineering_docs(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
    docs_root: &Path,
    extra_docs: &BTreeMap<String, String>,
) -> Result<DocsSyncSummary, String> {
    publish_engineering_docs_with_options(
        project_name,
        gift_files,
        gift_toml,
        docs_root,
        extra_docs,
        false,
    )
}

/// Publishes the ISO/IEC/IEEE 42010 engineering documentation tree with explicit control
/// over whether the `.gitignore`-excluded `atlas/engineering_graphs.html` is written to disk.
pub fn publish_engineering_docs_with_options(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
    docs_root: &Path,
    extra_docs: &BTreeMap<String, String>,
    emit_html_atlas: bool,
) -> Result<DocsSyncSummary, String> {
    let clean_project = if project_name.trim().is_empty() {
        "GiftProject".to_string()
    } else {
        project_name.trim().to_string()
    };

    // Validate all extra_docs keys upfront before touching the filesystem.
    for key in extra_docs.keys() {
        validate_safe_rel_path(key)?;
    }

    // Create ISO/IEC/IEEE 42010 directory skeleton.
    create_directory_tree(docs_root, emit_html_atlas)?;

    // Run deterministic 24-diagram + standard artifact projection.
    let proj: ProjectedArtifacts =
        project_all_engineering_graphs(&clean_project, gift_files, gift_toml);

    let mut manifest_entries: BTreeMap<String, ManifestEntry> = BTreeMap::new();
    let mut published_diagrams: Vec<PublishedDiagram> = Vec::with_capacity(proj.cards.len());
    let mut published_standards: Vec<PublishedArtifact> = Vec::new();
    let mut svgs_written: usize = 0;
    let mut standard_files_written: usize = 0;
    let mut markdown_pages_written: usize = 0;

    // 1. Write standalone SVGs (all 5 diagram categories) plus .mmd/.dot in 01_architecture.
    for card in &proj.cards {
        let dir = route_card_dir(card);
        let safe_id = sanitize_file_stem(&card.id);

        let svg_filename = format!("{safe_id}.svg");
        let svg_rel = format!("{dir}/{svg_filename}");
        let standalone_svg = ensure_standalone_svg(&card.svg);
        write_tracked_file(
            docs_root,
            &svg_rel,
            dir,
            "svg",
            &standalone_svg,
            &mut manifest_entries,
        )?;
        svgs_written += 1;

        let mut mmd_rel = None;
        let mut dot_rel = None;
        if dir == DIR_ARCH {
            let mmd_path = format!("{dir}/{safe_id}.mmd");
            write_tracked_file(
                docs_root,
                &mmd_path,
                dir,
                "mermaid",
                card.mermaid.trim(),
                &mut manifest_entries,
            )?;
            standard_files_written += 1;
            mmd_rel = Some(mmd_path);

            let dot_path = format!("{dir}/{safe_id}.dot");
            write_tracked_file(
                docs_root,
                &dot_path,
                dir,
                "dot",
                card.dot.trim(),
                &mut manifest_entries,
            )?;
            standard_files_written += 1;
            dot_rel = Some(dot_path);
        }

        published_diagrams.push(PublishedDiagram {
            id: safe_id,
            title: card.title.clone(),
            purpose: card.purpose.clone(),
            category_dir: dir,
            svg_rel,
            mmd_rel,
            dot_rel,
            node_count: card.node_count,
            edge_count: card.edge_count,
        });
    }

    // 2. Write projected industry-standard files into their ISO/IEC/IEEE 42010 folders.
    for (filename, body) in &proj.extra_files {
        validate_safe_rel_path(filename)?;
        let dir = route_projected_extra_file(filename);
        let rel_path = format!("{dir}/{filename}");
        write_tracked_file(
            docs_root,
            &rel_path,
            dir,
            "standard",
            body,
            &mut manifest_entries,
        )?;
        standard_files_written += 1;
        published_standards.push(PublishedArtifact {
            category_dir: dir,
            filename: filename.clone(),
            rel_path,
            description: describe_standard_file(filename).to_string(),
        });
    }

    // 3. Write optional caller-supplied polyglot contracts, targets, traceability, and benchmarks.
    let mut contracts_artifacts: Vec<PublishedArtifact> = Vec::new();
    for (filename, body) in extra_docs {
        let rel_path = format!("{DIR_CONTRACTS}/{filename}");
        let is_md = filename.to_ascii_lowercase().ends_with(".md");
        let kind = if is_md { "markdown" } else { "contract" };
        write_tracked_file(
            docs_root,
            &rel_path,
            DIR_CONTRACTS,
            kind,
            body,
            &mut manifest_entries,
        )?;
        if is_md {
            markdown_pages_written += 1;
        } else {
            standard_files_written += 1;
        }
        contracts_artifacts.push(PublishedArtifact {
            category_dir: DIR_CONTRACTS,
            filename: filename.clone(),
            rel_path,
            description: describe_standard_file(filename).to_string(),
        });
    }

    // 4. Record offline HTML5 Engineering Atlas as on-demand (.gitignore-excluded);
    // only materialize atlas/engineering_graphs.html on disk when explicitly requested.
    let atlas_rel = format!("{DIR_ATLAS}/engineering_graphs.html");
    let normalized_atlas = if proj.html_atlas.ends_with('\n') {
        proj.html_atlas.clone()
    } else {
        format!("{}\n", proj.html_atlas)
    };
    if emit_html_atlas {
        write_tracked_file(
            docs_root,
            &atlas_rel,
            DIR_ATLAS,
            "html",
            &normalized_atlas,
            &mut manifest_entries,
        )?;
        if let Some(entry) = manifest_entries.get_mut(&atlas_rel) {
            entry.status = Some("on-demand".to_string());
            entry.gitignored = Some(true);
            entry.regenerate_command = Some("giftc docs-sync".to_string());
        }
    } else {
        manifest_entries.insert(
            atlas_rel.clone(),
            ManifestEntry {
                path: atlas_rel,
                category: DIR_ATLAS.to_string(),
                kind: "html".to_string(),
                bytes: normalized_atlas.len(),
                sha256: sha256_hex(normalized_atlas.as_bytes()),
                status: Some("on-demand".to_string()),
                gitignored: Some(true),
                regenerate_command: Some("giftc docs-sync".to_string()),
            },
        );
    }

    // 5. Write category INDEX.md pages for all 6 ISO/IEC/IEEE 42010 folders.
    for &(dir, heading, overview) in &ALL_CATEGORY_DIRS {
        let dir_diagrams: Vec<&PublishedDiagram> = published_diagrams
            .iter()
            .filter(|d| d.category_dir == dir)
            .collect();
        let dir_artifacts: Vec<&PublishedArtifact> = if dir == DIR_CONTRACTS {
            contracts_artifacts.iter().collect()
        } else {
            published_standards
                .iter()
                .filter(|a| a.category_dir == dir)
                .collect()
        };

        let index_md = render_category_index_md(
            &clean_project,
            dir,
            heading,
            overview,
            &dir_diagrams,
            &dir_artifacts,
            emit_html_atlas,
        );
        let index_rel = format!("{dir}/INDEX.md");
        write_tracked_file(
            docs_root,
            &index_rel,
            dir,
            "markdown",
            &index_md,
            &mut manifest_entries,
        )?;
        markdown_pages_written += 1;
    }

    // 6. Write Master Engineering Index (README.md) at docs_root.
    let readme_md = render_master_readme_md(
        &clean_project,
        proj.bundle.files_scanned,
        proj.used_graphviz_wheel,
        &published_diagrams,
        &published_standards,
        &contracts_artifacts,
        emit_html_atlas,
    );
    write_tracked_file(
        docs_root,
        "README.md",
        "root",
        "markdown",
        &readme_md,
        &mut manifest_entries,
    )?;
    markdown_pages_written += 1;

    // 7. Write deterministic engineering_manifest.json.
    let files_vec: Vec<ManifestEntry> = manifest_entries.into_values().collect();
    let manifest = EngineeringManifest {
        schema_version: "1.0".to_string(),
        standard: "ISO/IEC/IEEE 42010".to_string(),
        project_name: clean_project,
        files_scanned: proj.bundle.files_scanned,
        diagram_count: published_diagrams.len(),
        used_graphviz_wheel: proj.used_graphviz_wheel,
        svgs_written,
        standard_files_written,
        markdown_pages_written,
        total_files: files_vec.len(),
        files: files_vec,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|err| {
        format!(
            "{code}: failed to serialize manifest: {err}",
            code = ERR_DOCS_JSON
        )
    })?;
    let manifest_full_path = docs_root.join(MANIFEST_FILENAME);
    write_file_atomic(&manifest_full_path, &(manifest_json + "\n"))?;

    Ok(DocsSyncSummary {
        out_root: docs_root.display().to_string(),
        svgs_written,
        standard_files_written,
        markdown_pages_written,
        manifest_path: manifest_full_path.display().to_string(),
    })
}

// ---------------------------------------------------------------------------
// Directory Routing & Path Safety
// ---------------------------------------------------------------------------

fn reject_symlink_target(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "{}: refusing to overwrite or traverse symlink `{}`",
            ERR_DOCS_SYMLINK,
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!(
            "{}: failed to inspect metadata for `{}`: {err}",
            ERR_DOCS_IO,
            path.display()
        )),
    }
}

fn create_directory_tree(docs_root: &Path, emit_html_atlas: bool) -> Result<(), String> {
    reject_symlink_target(docs_root)?;
    fs::create_dir_all(docs_root).map_err(|err| {
        format!(
            "{}: failed to create docs root `{}`: {err}",
            ERR_DOCS_IO,
            docs_root.display()
        )
    })?;
    for &(dir, _, _) in &ALL_CATEGORY_DIRS {
        let p = docs_root.join(dir);
        reject_symlink_target(&p)?;
        fs::create_dir_all(&p).map_err(|err| {
            format!(
                "{}: failed to create directory `{}`: {err}",
                ERR_DOCS_IO,
                p.display()
            )
        })?;
    }
    if emit_html_atlas {
        let atlas_dir = docs_root.join(DIR_ATLAS);
        reject_symlink_target(&atlas_dir)?;
        fs::create_dir_all(&atlas_dir).map_err(|err| {
            format!(
                "{}: failed to create directory `{}`: {err}",
                ERR_DOCS_IO,
                atlas_dir.display()
            )
        })?;
    }
    Ok(())
}

fn route_card_dir(card: &AtlasDiagramCard) -> &'static str {
    let cat = card.category.trim();
    if cat.starts_with("1.") {
        DIR_ARCH
    } else if cat.starts_with("2.") {
        DIR_BEHAVIOR
    } else if cat.starts_with("3.") {
        DIR_DATA_SEC
    } else if cat.starts_with("4.") || cat.starts_with("5.") {
        DIR_IND_OPS
    } else {
        DIR_ENTERPRISE
    }
}

fn route_projected_extra_file(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower == "c4_workspace.dsl" || lower.ends_with(".dsl") {
        DIR_ARCH
    } else if lower == "petri_net.pnml" || lower.ends_with(".pnml") {
        DIR_BEHAVIOR
    } else {
        DIR_IND_OPS
    }
}

fn sanitize_file_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "diagram".to_string()
    } else {
        trimmed.to_string()
    }
}

fn validate_safe_rel_path(rel: &str) -> Result<(), String> {
    if rel.trim().is_empty() {
        return Err(format!(
            "{code}: empty relative artifact path is not permitted",
            code = ERR_DOCS_PATH
        ));
    }
    if rel.contains('\\') || rel.starts_with('/') {
        return Err(format!(
            "{code}: absolute or backslash path `{rel}` is not permitted",
            code = ERR_DOCS_PATH
        ));
    }
    let path = Path::new(rel);
    let mut has_normal = false;
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                if seg.is_empty() {
                    return Err(format!(
                        "{code}: empty path segment in `{rel}`",
                        code = ERR_DOCS_PATH
                    ));
                }
                has_normal = true;
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "{code}: path traversal component in `{rel}` is forbidden",
                    code = ERR_DOCS_PATH
                ));
            }
            Component::CurDir => {}
        }
    }
    if !has_normal {
        return Err(format!(
            "{code}: invalid relative path `{rel}`",
            code = ERR_DOCS_PATH
        ));
    }
    Ok(())
}

fn ensure_standalone_svg(raw_svg: &str) -> String {
    let trimmed = raw_svg.trim();
    if trimmed.starts_with("<?xml") {
        format!("{trimmed}\n")
    } else if let Some(rest) = trimmed.strip_prefix("<svg") {
        let with_ns = if rest.contains("xmlns=") {
            trimmed.to_string()
        } else {
            format!("<svg xmlns=\"http://www.w3.org/2000/svg\"{rest}")
        };
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{with_ns}\n")
    } else {
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 120\">\n  <text x=\"16\" y=\"64\" font-family=\"monospace\" font-size=\"14\">Empty SVG payload</text>\n</svg>\n".to_string()
    }
}

fn write_tracked_file(
    docs_root: &Path,
    rel_path: &str,
    category: &str,
    kind: &str,
    content: &str,
    manifest_entries: &mut BTreeMap<String, ManifestEntry>,
) -> Result<(), String> {
    validate_safe_rel_path(rel_path)?;
    reject_symlink_target(docs_root)?;
    let mut full_path = PathBuf::from(docs_root);
    for seg in rel_path.split('/') {
        if !seg.is_empty() {
            full_path.push(seg);
            reject_symlink_target(&full_path)?;
        }
    }
    if let Some(parent) = full_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "{}: failed to create parent directory `{}`: {err}",
                ERR_DOCS_IO,
                parent.display()
            )
        })?;
    }
    let normalized = if content.ends_with('\n') {
        content.to_string()
    } else {
        format!("{content}\n")
    };
    write_file_atomic(&full_path, &normalized)?;
    let bytes = normalized.len();
    let sha256 = sha256_hex(normalized.as_bytes());
    manifest_entries.insert(
        rel_path.to_string(),
        ManifestEntry {
            path: rel_path.to_string(),
            category: category.to_string(),
            kind: kind.to_string(),
            bytes,
            sha256,
            status: None,
            gitignored: None,
            regenerate_command: None,
        },
    );
    Ok(())
}

fn write_file_atomic(path: &Path, content: &str) -> Result<(), String> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!(
            "{}: path traversal component in `{}` is forbidden",
            ERR_DOCS_PATH,
            path.display()
        ));
    }
    reject_symlink_target(path)?;
    fs::write(path, content.as_bytes()).map_err(|err| {
        format!(
            "{}: failed to write `{}`: {err}",
            ERR_DOCS_IO,
            path.display()
        )
    })
}

// ---------------------------------------------------------------------------
// Markdown Index Generators (ISO/IEC/IEEE 42010)
// ---------------------------------------------------------------------------

fn render_master_readme_md(
    project_name: &str,
    files_scanned: usize,
    used_graphviz_wheel: bool,
    diagrams: &[PublishedDiagram],
    standards: &[PublishedArtifact],
    contracts: &[PublishedArtifact],
    emit_html_atlas: bool,
) -> String {
    let mut md = String::with_capacity(BUF_CAP_4K);
    let _ = writeln!(
        md,
        "# {project_name} — Engineering Documentation & Diagram Atlas"
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "Structured per **ISO/IEC/IEEE 42010** (Architecture Description) and generated deterministically by `giftc docs-sync`."
    );
    let _ = writeln!(md);
    let _ = writeln!(md, "- **Source files scanned**: `{files_scanned}`");
    let _ = writeln!(md, "- **Standalone SVG diagrams**: `{}`", diagrams.len());
    let _ = writeln!(
        md,
        "- **SVG layout engine**: `{}`",
        if used_graphviz_wheel {
            "Graphviz dot + Built-in deterministic fallback"
        } else {
            "Built-in deterministic pure-Rust SVG engine"
        }
    );
    if emit_html_atlas {
        let _ = writeln!(
            md,
            "- **Interactive Offline Atlas**: [atlas/engineering_graphs.html](atlas/engineering_graphs.html) (on-demand, `.gitignore`-excluded)"
        );
    } else {
        let _ = writeln!(
            md,
            "- **Interactive Offline Atlas**: `atlas/engineering_graphs.html` (on-demand, `.gitignore`-excluded)"
        );
    }
    let _ = writeln!(
        md,
        "- **Deterministic Inventory**: [{MANIFEST_FILENAME}]({MANIFEST_FILENAME})"
    );
    let _ = writeln!(md);

    let _ = writeln!(md, "## ISO/IEC/IEEE 42010 Viewpoint Categories");
    let _ = writeln!(md);
    let _ = writeln!(md, "| Category | Index | Scope |");
    let _ = writeln!(md, "| --- | --- | --- |");
    for &(dir, heading, overview) in &ALL_CATEGORY_DIRS {
        let _ = writeln!(
            md,
            "| **{heading}** | [{dir}/INDEX.md]({dir}/INDEX.md) | {overview} |"
        );
    }
    let _ = writeln!(md);

    let _ = writeln!(md, "## All Projected Engineering Diagrams");
    let _ = writeln!(md);
    let _ = writeln!(md, "| Category | Diagram | SVG | Nodes / Edges | Purpose |");
    let _ = writeln!(md, "| --- | --- | --- | --- | --- |");
    for d in diagrams {
        let mut extras = String::new();
        if let Some(mmd) = &d.mmd_rel {
            let _ = write!(extras, " ([mmd]({mmd}))");
        }
        if let Some(dot) = &d.dot_rel {
            let _ = write!(extras, " ([dot]({dot}))");
        }
        let _ = writeln!(
            md,
            "| `{}` | **{}** | [{}.svg]({}){} | {} / {} | {} |",
            d.category_dir,
            escape_md_cell(&d.title),
            d.id,
            d.svg_rel,
            extras,
            d.node_count,
            d.edge_count,
            escape_md_cell(&d.purpose)
        );
    }
    let _ = writeln!(md);

    let _ = writeln!(md, "## Standard Machine-Readable Exports");
    let _ = writeln!(md);
    if standards.is_empty() {
        let _ = writeln!(md, "_No standard exports projected._");
    } else {
        let _ = writeln!(md, "| Category | Artifact | Description |");
        let _ = writeln!(md, "| --- | --- | --- |");
        for a in standards {
            let _ = writeln!(
                md,
                "| `{}` | [{}]({}) | {} |",
                a.category_dir,
                a.filename,
                a.rel_path,
                escape_md_cell(&a.description)
            );
        }
    }
    let _ = writeln!(md);

    let _ = writeln!(
        md,
        "## Polyglot Contracts, Targets & Verification Artifacts"
    );
    let _ = writeln!(md);
    if contracts.is_empty() {
        let _ = writeln!(
            md,
            "_No extra contract or target artifacts supplied in this sync._"
        );
    } else {
        let _ = writeln!(md, "| Artifact | Description |");
        let _ = writeln!(md, "| --- | --- |");
        for c in contracts {
            let _ = writeln!(
                md,
                "| [{}]({}) | {} |",
                c.filename,
                c.rel_path,
                escape_md_cell(&c.description)
            );
        }
    }

    md
}

fn render_category_index_md(
    project_name: &str,
    dir: &str,
    heading: &str,
    overview: &str,
    diagrams: &[&PublishedDiagram],
    artifacts: &[&PublishedArtifact],
    emit_html_atlas: bool,
) -> String {
    let mut md = String::with_capacity(BUF_CAP_2K);
    let _ = writeln!(md, "# {heading} — {project_name}");
    let _ = writeln!(md);
    // `dir` may be nested (`views/01_architecture`), so the relative path back to
    // `docs_root` must be derived from its depth rather than hardcoded to one level.
    let up = "../".repeat(dir.matches('/').count() + 1);
    if emit_html_atlas {
        let _ = writeln!(
            md,
            "[Master Engineering Index]({up}README.md) · [Offline HTML Atlas]({up}{DIR_ATLAS}/engineering_graphs.html) · [Manifest]({up}{MANIFEST_FILENAME})"
        );
    } else {
        let _ = writeln!(
            md,
            "[Master Engineering Index]({up}README.md) · Offline HTML Atlas (`on-demand`, `.gitignore`-excluded) · [Manifest]({up}{MANIFEST_FILENAME})"
        );
    }
    let _ = writeln!(md);
    let _ = writeln!(md, "{overview}");
    let _ = writeln!(md);

    if !diagrams.is_empty() {
        let _ = writeln!(md, "## Diagrams");
        let _ = writeln!(md);
        let _ = writeln!(md, "| Diagram | Files | Nodes / Edges | Purpose |");
        let _ = writeln!(md, "| --- | --- | --- | --- |");
        for d in diagrams {
            let svg_local = format!("{}.svg", d.id);
            let mut file_links = format!("[SVG]({svg_local})");
            if d.mmd_rel.is_some() {
                let _ = write!(file_links, " · [Mermaid]({}.mmd)", d.id);
            }
            if d.dot_rel.is_some() {
                let _ = write!(file_links, " · [DOT]({}.dot)", d.id);
            }
            let _ = writeln!(
                md,
                "| **{}** | {} | {} / {} | {} |",
                escape_md_cell(&d.title),
                file_links,
                d.node_count,
                d.edge_count,
                escape_md_cell(&d.purpose)
            );
        }
        let _ = writeln!(md);

        for d in diagrams {
            let svg_local = format!("{}.svg", d.id);
            let _ = writeln!(md, "### {}", d.title);
            let _ = writeln!(md);
            let _ = writeln!(md, "{}", d.purpose);
            let _ = writeln!(md);
            let _ = writeln!(md, "![{}]({})", escape_md_cell(&d.title), svg_local);
            let _ = writeln!(md);
        }
    }

    if !artifacts.is_empty() {
        let _ = writeln!(md, "## Artifacts in `{dir}/`");
        let _ = writeln!(md);
        let _ = writeln!(md, "| File | Description |");
        let _ = writeln!(md, "| --- | --- |");
        for a in artifacts {
            let _ = writeln!(
                md,
                "| [{}]({}) | {} |",
                a.filename,
                a.filename,
                escape_md_cell(&a.description)
            );
        }
        let _ = writeln!(md);
    } else if diagrams.is_empty() {
        let _ = writeln!(
            md,
            "_No artifacts were emitted into `{dir}/` during this sync._"
        );
    }

    md
}

fn escape_md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn describe_standard_file(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower == "c4_workspace.dsl" || lower.ends_with(".dsl") {
        "Structurizr C4 Architecture Workspace DSL"
    } else if lower == "petri_net.pnml" || lower.ends_with(".pnml") {
        "ISO/IEC 15909 Petri Net Markup Language (PNML)"
    } else if lower.ends_with(".sysml") {
        "OMG SysML v2 Textual Model (MBSE)"
    } else if lower.contains("plcopen") || lower.ends_with(".xml") {
        "IEC 61131-3 PLCopen XML (SFC / Structured Text)"
    } else if lower.ends_with(".cdx.json") || lower.contains("cyclonedx") {
        "CycloneDX 1.5 SBOM & SLSA Provenance"
    } else if lower.ends_with(".obs.json") || lower.contains("observability") {
        "OpenTelemetry W3C TraceContext & SIGTERM Graceful-Drain Runbook"
    } else if lower.contains("openapi") {
        "OpenAPI 3.1 REST Contract Specification"
    } else if lower.ends_with(".proto") {
        "Protocol Buffers (proto3) Service Contract"
    } else if lower.ends_with(".d.ts") || lower.ends_with(".ts") {
        "TypeScript Polyglot Client Contract Definitions"
    } else if lower.ends_with(".py") {
        "Python Polyglot Client SDK Bindings"
    } else if lower.ends_with(".wit") {
        "WebAssembly Component Model (WIT) Interface"
    } else if lower.contains("no_std") || lower.ends_with(".rs") {
        "Embedded #![no_std] Zero-Alloc Rust Target"
    } else if lower.contains("traceability") {
        "Source-Map & Artifact Bidirectional Traceability Index"
    } else if lower.contains("perf") || lower.contains("bench") {
        "In-Process Zero-Alloc Performance Parity Report"
    } else {
        "Generated Engineering Artifact"
    }
}

// ---------------------------------------------------------------------------
// Pure Safe Rust Deterministic SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

/// Single-monorepo SSOT knowledge graph sync entry point (delegates to `crate::ssot_sync::sync_monorepo_ssot` for `blake3` and YAML verification).
pub fn sync_monorepo_ssot(repo_root: &Path, verify_only: bool) -> Result<String, String> {
    crate::ssot_sync::sync_monorepo_ssot(repo_root, verify_only)
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = sha2::Sha256::digest(data);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

// ---------------------------------------------------------------------------
// Comprehensive Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_docs_dir(label: &str) -> PathBuf {
        let seq = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("gift_docs_publisher_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn sample_gift_project() -> (BTreeMap<String, String>, String) {
        let mut files = BTreeMap::new();
        files.insert(
            "src/vault.gift".to_string(),
            concat!(
                "module vault;\n",
                "use std.collections;\n",
                "design Vault {\n",
                "    state balance: i64;\n",
                "    on Deposit(amt: i64) when amt > 0 { balance = balance + amt; }\n",
                "    on Withdraw(amt: i64) when amt > 0 { balance = balance - amt; }\n",
                "    spec conserves balance >= 0;\n",
                "}\n",
                "fn compute(x: i64) -> i64 { return x + 1; }\n",
            )
            .to_string(),
        );
        files.insert(
            "src/ledger.gift".to_string(),
            concat!(
                "module ledger;\n",
                "use vault;\n",
                "fn settle(a: i64, b: i64) -> i64 { return a + b; }\n",
            )
            .to_string(),
        );
        let toml = concat!(
            "[package]\n",
            "name = \"treasury\"\n",
            "version = \"1.0.0\"\n\n",
            "[workspace]\n",
            "members = [\"vault\", \"ledger\"]\n",
        )
        .to_string();
        (files, toml)
    }

    fn sample_extra_docs() -> BTreeMap<String, String> {
        let mut extra = BTreeMap::new();
        extra.insert(
            "openapi_3_1.json".to_string(),
            "{\"openapi\":\"3.1.0\",\"info\":{\"title\":\"treasury\",\"version\":\"1.0.0\"}}"
                .to_string(),
        );
        extra.insert(
            "service.proto".to_string(),
            "syntax = \"proto3\";\npackage treasury;\n".to_string(),
        );
        extra.insert(
            "client.d.ts".to_string(),
            "export interface VaultState { balance: bigint; }\n".to_string(),
        );
        extra.insert(
            "client.py".to_string(),
            "class VaultClient:\n    pass\n".to_string(),
        );
        extra.insert(
            "component.wit".to_string(),
            "package gift:treasury@1.0.0;\ninterface vault {}\n".to_string(),
        );
        extra.insert(
            "embedded_no_std.rs".to_string(),
            "#![no_std]\npub fn step() -> i64 { 0 }\n".to_string(),
        );
        extra.insert(
            "traceability_index.json".to_string(),
            "{\"mappings\":[]}\n".to_string(),
        );
        extra.insert(
            "perf_parity.md".to_string(),
            "# Performance Parity\n\nZero-alloc verified.\n".to_string(),
        );
        extra
    }

    #[test]
    fn publishes_complete_iso_42010_tree_and_all_24_svgs() {
        let out_dir = temp_docs_dir("full_tree");
        let (files, toml) = sample_gift_project();
        let extra = sample_extra_docs();

        let summary = publish_engineering_docs("treasury", &files, Some(&toml), &out_dir, &extra)
            .expect("publish_engineering_docs should succeed");

        assert_eq!(summary.svgs_written, 24);
        // 1 README.md + 6 category INDEX.md + 1 perf_parity.md = 8 markdown pages
        assert_eq!(summary.markdown_pages_written, 8);
        // 4 arch (.mmd + .dot = 8) + 6 standard exports (c4, pnml, sysml, xml, cdx, obs) + 7 non-md extra_docs = 21
        assert_eq!(summary.standard_files_written, 21);

        // Verify required ISO/IEC/IEEE 42010 structure
        assert!(out_dir.join("README.md").is_file());
        assert!(out_dir.join(MANIFEST_FILENAME).is_file());
        assert!(
            !out_dir.join("atlas/engineering_graphs.html").exists(),
            "on-demand HTML atlas must not be written by default"
        );

        for &(dir, _, _) in &ALL_CATEGORY_DIRS {
            assert!(out_dir.join(dir).is_dir(), "missing dir {dir}");
            assert!(
                out_dir.join(dir).join("INDEX.md").is_file(),
                "missing {dir}/INDEX.md"
            );
        }

        // Verify all required standard exports in their target folders. Paths are built from
        // the category constants so the layout cannot drift away from the implementation.
        assert!(out_dir.join(DIR_ARCH).join("c4_workspace.dsl").is_file());
        assert!(out_dir.join(DIR_BEHAVIOR).join("petri_net.pnml").is_file());
        assert!(
            out_dir
                .join(DIR_IND_OPS)
                .join("sysml_v2_mbse.sysml")
                .is_file()
        );
        assert!(
            out_dir
                .join(DIR_IND_OPS)
                .join("plcopen_iec61131_sfc.xml")
                .is_file()
        );
        assert!(
            out_dir
                .join(DIR_IND_OPS)
                .join("cyclonedx_slsa_sbom.cdx.json")
                .is_file()
        );
        assert!(
            out_dir
                .join(DIR_IND_OPS)
                .join("prod_observability_sigterm.obs.json")
                .is_file()
        );

        // Verify extra_docs written into the contract projections folder
        for key in extra.keys() {
            assert!(
                out_dir.join(DIR_CONTRACTS).join(key).is_file(),
                "missing extra doc {key}"
            );
        }

        // Verify manifest JSON parses and contains all tracked files with valid 64-hex SHA-256
        let manifest_raw =
            fs::read_to_string(&summary.manifest_path).expect("manifest should be readable");
        let manifest: EngineeringManifest =
            serde_json::from_str(&manifest_raw).expect("manifest should be valid JSON");
        assert_eq!(manifest.project_name, "treasury");
        assert_eq!(manifest.diagram_count, 24);
        assert_eq!(manifest.svgs_written, 24);
        assert_eq!(manifest.files.len(), manifest.total_files);
        for entry in &manifest.files {
            assert_eq!(entry.sha256.len(), 64);
            assert!(
                entry.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                "non-hex sha256 in manifest"
            );
            if entry.status.as_deref() == Some("on-demand") {
                assert_eq!(entry.gitignored, Some(true));
                assert!(!out_dir.join(&entry.path).exists());
            } else {
                assert!(
                    out_dir.join(&entry.path).is_file(),
                    "manifest path `{}` missing on disk",
                    entry.path
                );
            }
        }

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn master_readme_links_all_resolve_on_disk() {
        let out_dir = temp_docs_dir("links_check");
        let (files, toml) = sample_gift_project();
        let extra = sample_extra_docs();

        publish_engineering_docs("treasury", &files, Some(&toml), &out_dir, &extra)
            .expect("publish should succeed");

        let readme = fs::read_to_string(out_dir.join("README.md")).expect("README readable");
        let mut checked_links = 0usize;
        let mut cursor = readme.as_str();
        while let Some(open) = cursor.find("](") {
            let after = &cursor[open + 2..];
            if let Some(close) = after.find(')') {
                let target = &after[..close];
                if !target.starts_with("http") && !target.starts_with('#') {
                    assert!(
                        out_dir.join(target).is_file(),
                        "broken relative link in README.md: {target}"
                    );
                    checked_links += 1;
                }
                cursor = &after[close + 1..];
            } else {
                break;
            }
        }
        assert!(
            checked_links >= 40,
            "expected at least 40 relative links in README.md, found {checked_links}"
        );

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn publishing_is_strictly_deterministic() {
        let dir_a = temp_docs_dir("det_a");
        let dir_b = temp_docs_dir("det_b");
        let (files, toml) = sample_gift_project();
        let extra = sample_extra_docs();

        publish_engineering_docs("treasury", &files, Some(&toml), &dir_a, &extra)
            .expect("first publish should succeed");
        publish_engineering_docs("treasury", &files, Some(&toml), &dir_b, &extra)
            .expect("second publish should succeed");

        let manifest_a = fs::read_to_string(dir_a.join(MANIFEST_FILENAME)).unwrap();
        let manifest_b = fs::read_to_string(dir_b.join(MANIFEST_FILENAME)).unwrap();
        assert_eq!(manifest_a, manifest_b);

        let readme_a = fs::read_to_string(dir_a.join("README.md")).unwrap();
        let readme_b = fs::read_to_string(dir_b.join("README.md")).unwrap();
        assert_eq!(readme_a, readme_b);

        let _ = fs::remove_dir_all(&dir_a);
        let _ = fs::remove_dir_all(&dir_b);
    }

    #[test]
    fn rejects_path_traversal_in_extra_docs() {
        let out_dir = temp_docs_dir("traversal");
        let (files, toml) = sample_gift_project();

        let mut bad_parent = BTreeMap::new();
        bad_parent.insert("../escape.txt".to_string(), "bad".to_string());
        let err = publish_engineering_docs("treasury", &files, Some(&toml), &out_dir, &bad_parent)
            .expect_err("must reject parent dir traversal");
        assert!(err.contains(ERR_DOCS_PATH));

        let mut bad_abs = BTreeMap::new();
        bad_abs.insert("/etc/passwd".to_string(), "bad".to_string());
        let err_abs = publish_engineering_docs("treasury", &files, Some(&toml), &out_dir, &bad_abs)
            .expect_err("must reject absolute paths");
        assert!(err_abs.contains(ERR_DOCS_PATH));

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn handles_empty_project_and_empty_extra_docs() {
        let out_dir = temp_docs_dir("empty_proj");
        let empty_files = BTreeMap::new();
        let empty_extra = BTreeMap::new();

        let summary = publish_engineering_docs("", &empty_files, None, &out_dir, &empty_extra)
            .expect("empty project should still publish cleanly");

        assert_eq!(summary.svgs_written, 24);
        assert_eq!(summary.markdown_pages_written, 7);
        assert!(out_dir.join("README.md").is_file());
        assert!(out_dir.join(MANIFEST_FILENAME).is_file());

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn emits_on_demand_html_atlas_only_when_explicitly_requested() {
        let out_dir = temp_docs_dir("on_demand_atlas");
        let (files, toml) = sample_gift_project();
        let extra = sample_extra_docs();

        let summary = publish_engineering_docs_with_options(
            "treasury",
            &files,
            Some(&toml),
            &out_dir,
            &extra,
            true,
        )
        .expect("explicit atlas publish should succeed");

        assert!(out_dir.join(MANIFEST_FILENAME).is_file());
        assert!(out_dir.join("atlas/engineering_graphs.html").is_file());
        let manifest_raw = fs::read_to_string(&summary.manifest_path).unwrap();
        assert!(manifest_raw.contains("\"status\": \"on-demand\""));
        assert!(manifest_raw.contains("\"gitignored\": true"));

        let _ = fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn default_docs_out_dir_is_docs_generated() {
        assert_eq!(DEFAULT_DOCS_OUT_DIR, "docs/generated");
    }

    #[test]
    fn sha256_matches_nist_empty_and_abc_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
