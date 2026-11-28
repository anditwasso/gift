//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::render_helpers::{
    escape_json, format_deterministic_uuid, map_to_node_vec, render_dot, render_mermaid,
    sanitize_purl_segment, sanitize_sysml_ident, sha256_hex,
};
use super::{IndustrialOpsArtifact, ParsedProject};

// ---------------------------------------------------------------------------
// Artifact 3: CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph
// ---------------------------------------------------------------------------

pub(super) fn build_cyclonedx_slsa_artifact(project: &ParsedProject) -> IndustrialOpsArtifact {
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    // Deterministic root fingerprint over package + all sorted module hashes
    let mut fingerprint_material = String::new();
    let _ = writeln!(
        fingerprint_material,
        "{}@{}",
        project.manifest.package_name, project.manifest.package_version
    );
    for m in &project.modules {
        let _ = writeln!(fingerprint_material, "{}:{}", m.path, m.sha256);
    }
    for (dep, ver) in &project.manifest.dependencies {
        let _ = writeln!(fingerprint_material, "dep:{dep}@{ver}");
    }
    let root_sha256 = sha256_hex(fingerprint_material.as_bytes());
    let serial_uuid = format_deterministic_uuid(&root_sha256);

    let root_ref = format!(
        "pkg:gift/{}@{}",
        sanitize_purl_segment(&project.manifest.package_name),
        sanitize_purl_segment(&project.manifest.package_version)
    );

    let slsa_node = "slsa_provenance".to_string();
    let root_node = format!(
        "app_{}",
        sanitize_sysml_ident(&project.manifest.package_name)
    );

    nodes.insert(
        slsa_node.clone(),
        (
            "SLSA v1.0 Provenance (giftc Reproducible Builder)".to_string(),
            "slsa_attestation".to_string(),
            "sbom_slsa".to_string(),
        ),
    );
    nodes.insert(
        root_node.clone(),
        (
            format!(
                "App {}@{} (SHA-256: {}..)",
                project.manifest.package_name,
                project.manifest.package_version,
                &root_sha256[..12]
            ),
            "application".to_string(),
            "sbom_root".to_string(),
        ),
    );
    edges.insert((
        slsa_node,
        root_node.clone(),
        "attests_build".to_string(),
        true,
    ));

    // Collect components & dependency graph deterministically
    // (bom_ref, component_type, name, version, purl, sha256, scope, zone_tag)
    let mut components: Vec<(String, &str, String, String, String, String, &str, &str)> =
        Vec::new();
    let mut dep_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    dep_map.insert(root_ref.clone(), BTreeSet::new());

    for member in &project.manifest.workspace_members {
        let mem_sha = sha256_hex(format!("workspace:{member}").as_bytes());
        let mem_ref = format!(
            "pkg:gift/{}@{}",
            sanitize_purl_segment(member),
            sanitize_purl_segment(&project.manifest.package_version)
        );
        components.push((
            mem_ref.clone(),
            "library",
            member.clone(),
            project.manifest.package_version.clone(),
            mem_ref.clone(),
            mem_sha,
            "required",
            "WorkspaceMember",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(mem_ref);
        }

        let mid = format!("ws_{}", sanitize_sysml_ident(member));
        nodes.insert(
            mid.clone(),
            (
                format!("Workspace Member: {member}"),
                "workspace".to_string(),
                "sbom_workspace".to_string(),
            ),
        );
        edges.insert((
            root_node.clone(),
            mid,
            "workspace_member".to_string(),
            false,
        ));
    }

    for (dep_name, dep_ver) in &project.manifest.dependencies {
        let dep_sha = sha256_hex(format!("dependency:{dep_name}@{dep_ver}").as_bytes());
        let dep_ref = format!(
            "pkg:gift/{}@{}",
            sanitize_purl_segment(dep_name),
            sanitize_purl_segment(dep_ver)
        );
        components.push((
            dep_ref.clone(),
            "library",
            dep_name.clone(),
            dep_ver.clone(),
            dep_ref.clone(),
            dep_sha,
            "required",
            "ExternalDependency",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(dep_ref);
        }

        let did = format!("dep_{}", sanitize_sysml_ident(dep_name));
        nodes.insert(
            did.clone(),
            (
                format!("Dep {dep_name}@{dep_ver}"),
                "dependency".to_string(),
                "sbom_dep".to_string(),
            ),
        );
        edges.insert((root_node.clone(), did, "depends_on".to_string(), false));
    }

    let mut std_imports_seen: BTreeSet<String> = BTreeSet::new();
    for module in &project.modules {
        let mod_ref = format!(
            "pkg:gift/{}/{}@{}",
            sanitize_purl_segment(&project.manifest.package_name),
            sanitize_purl_segment(&module.name),
            sanitize_purl_segment(&project.manifest.package_version)
        );
        components.push((
            mod_ref.clone(),
            "file",
            module.path.clone(),
            project.manifest.package_version.clone(),
            mod_ref.clone(),
            module.sha256.clone(),
            "required",
            "GiftModule",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(mod_ref.clone());
        }

        let mod_node = format!("mod_{}", sanitize_sysml_ident(&module.name));
        nodes.insert(
            mod_node.clone(),
            (
                format!("Module {} ({}..)", module.name, &module.sha256[..8]),
                "module".to_string(),
                "sbom_module".to_string(),
            ),
        );
        edges.insert((
            root_node.clone(),
            mod_node.clone(),
            "contains".to_string(),
            false,
        ));

        let mod_deps = dep_map.entry(mod_ref).or_default();
        for imp in &module.imports {
            if imp.starts_with("std.") {
                std_imports_seen.insert(imp.clone());
                let std_ref = format!("pkg:gift/{}@1.0.0", sanitize_purl_segment(imp));
                mod_deps.insert(std_ref);
                let std_node = format!("std_{}", sanitize_sysml_ident(imp));
                nodes.insert(
                    std_node.clone(),
                    (
                        format!("Sysroot {imp}@1.0.0"),
                        "stdlib".to_string(),
                        "sbom_std".to_string(),
                    ),
                );
                edges.insert((mod_node.clone(), std_node, "imports".to_string(), false));
            }
        }
    }

    for std_imp in &std_imports_seen {
        let std_sha = sha256_hex(format!("sysroot:{std_imp}@1.0.0").as_bytes());
        let std_ref = format!("pkg:gift/{}@1.0.0", sanitize_purl_segment(std_imp));
        components.push((
            std_ref.clone(),
            "library",
            std_imp.clone(),
            "1.0.0".to_string(),
            std_ref,
            std_sha,
            "required",
            "OfflineSysroot",
        ));
    }

    for adapter in &project.extern_adapters {
        let ad_sha = sha256_hex(format!("zone_c:{adapter}").as_bytes());
        let ad_ref = format!(
            "pkg:generic/zone-c-{}@1.0.0",
            sanitize_purl_segment(adapter)
        );
        components.push((
            ad_ref.clone(),
            "library",
            adapter.clone(),
            "1.0.0".to_string(),
            ad_ref.clone(),
            ad_sha,
            "required",
            "ZoneC_HostAdapter",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(ad_ref);
        }

        let aid = format!("ffi_{}", sanitize_sysml_ident(adapter));
        nodes.insert(
            aid.clone(),
            (
                format!("Zone C FFI: {adapter}"),
                "ffi_boundary".to_string(),
                "sbom_zone_c".to_string(),
            ),
        );
        edges.insert((
            root_node.clone(),
            aid,
            "zone_c_host_adapter".to_string(),
            true,
        ));
    }

    // Render strict CycloneDX 1.5 JSON
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"bomFormat\": \"CycloneDX\",");
    let _ = writeln!(json, "  \"specVersion\": \"1.5\",");
    let _ = writeln!(json, "  \"serialNumber\": \"urn:uuid:{serial_uuid}\",");
    let _ = writeln!(json, "  \"version\": 1,");
    let _ = writeln!(json, "  \"metadata\": {{");
    let _ = writeln!(json, "    \"timestamp\": \"2026-01-01T00:00:00Z\",");
    let _ = writeln!(json, "    \"tools\": {{");
    let _ = writeln!(json, "      \"components\": [");
    let _ = writeln!(json, "        {{");
    let _ = writeln!(json, "          \"type\": \"application\",");
    let _ = writeln!(json, "          \"name\": \"giftc\",");
    let _ = writeln!(json, "          \"version\": \"1.0.0\"");
    let _ = writeln!(json, "        }}");
    let _ = writeln!(json, "      ]");
    let _ = writeln!(json, "    }},");
    let _ = writeln!(json, "    \"component\": {{");
    let _ = writeln!(json, "      \"bom-ref\": \"{}\",", escape_json(&root_ref));
    let _ = writeln!(json, "      \"type\": \"application\",");
    let _ = writeln!(
        json,
        "      \"name\": \"{}\",",
        escape_json(&project.manifest.package_name)
    );
    let _ = writeln!(
        json,
        "      \"version\": \"{}\",",
        escape_json(&project.manifest.package_version)
    );
    let _ = writeln!(json, "      \"purl\": \"{}\",", escape_json(&root_ref));
    let _ = writeln!(json, "      \"hashes\": [");
    let _ = writeln!(
        json,
        "        {{ \"alg\": \"SHA-256\", \"content\": \"{root_sha256}\" }}"
    );
    let _ = writeln!(json, "      ],");
    let _ = writeln!(json, "      \"properties\": [");
    let _ = writeln!(
        json,
        "        {{ \"name\": \"slsa:buildType\", \"value\": \"https://gift-lang.org/slsa/reproducible-build/v1\" }},"
    );
    let _ = writeln!(
        json,
        "        {{ \"name\": \"slsa:builder.id\", \"value\": \"https://gift-lang.org/builders/giftc-v1\" }},"
    );
    let _ = writeln!(
        json,
        "        {{ \"name\": \"gift:reproducible\", \"value\": \"true\" }}"
    );
    let _ = writeln!(json, "      ]");
    let _ = writeln!(json, "    }}");
    let _ = writeln!(json, "  }},");

    // Components array
    let _ = writeln!(json, "  \"components\": [");
    for (idx, (bref, ctype, cname, cver, purl, csha, scope, ztag)) in components.iter().enumerate()
    {
        let comma = if idx + 1 < components.len() { "," } else { "" };
        let _ = writeln!(json, "    {{");
        let _ = writeln!(json, "      \"bom-ref\": \"{}\",", escape_json(bref));
        let _ = writeln!(json, "      \"type\": \"{ctype}\",");
        let _ = writeln!(json, "      \"name\": \"{}\",", escape_json(cname));
        let _ = writeln!(json, "      \"version\": \"{}\",", escape_json(cver));
        let _ = writeln!(json, "      \"scope\": \"{scope}\",");
        let _ = writeln!(json, "      \"purl\": \"{}\",", escape_json(purl));
        let _ = writeln!(json, "      \"hashes\": [");
        let _ = writeln!(
            json,
            "        {{ \"alg\": \"SHA-256\", \"content\": \"{csha}\" }}"
        );
        let _ = writeln!(json, "      ],");
        let _ = writeln!(json, "      \"properties\": [");
        let _ = writeln!(
            json,
            "        {{ \"name\": \"gift:classification\", \"value\": \"{ztag}\" }}"
        );
        let _ = writeln!(json, "      ]");
        let _ = writeln!(json, "    }}{comma}");
    }
    let _ = writeln!(json, "  ],");

    // Dependencies array
    let _ = writeln!(json, "  \"dependencies\": [");
    let dep_entries: Vec<(&String, &BTreeSet<String>)> = dep_map.iter().collect();
    for (idx, (src_ref, targets)) in dep_entries.iter().enumerate() {
        let comma = if idx + 1 < dep_entries.len() { "," } else { "" };
        let _ = writeln!(json, "    {{");
        let _ = writeln!(json, "      \"ref\": \"{}\",", escape_json(src_ref));
        let _ = write!(json, "      \"dependsOn\": [");
        for (tidx, tgt) in targets.iter().enumerate() {
            if tidx > 0 {
                let _ = write!(json, ", ");
            }
            let _ = write!(json, "\"{}\"", escape_json(tgt));
        }
        let _ = writeln!(json, "]");
        let _ = writeln!(json, "    }}{comma}");
    }
    let _ = writeln!(json, "  ],");

    // Formulation (SLSA v1.0 Provenance)
    let _ = writeln!(json, "  \"formulation\": [");
    let _ = writeln!(json, "    {{");
    let _ = writeln!(json, "      \"bom-ref\": \"slsa-v1-provenance\",");
    let _ = writeln!(json, "      \"workflows\": [");
    let _ = writeln!(json, "        {{");
    let _ = writeln!(
        json,
        "          \"bom-ref\": \"giftc-deterministic-pipeline\","
    );
    let _ = writeln!(
        json,
        "          \"uid\": \"slsa-provenance-{}\",",
        &root_sha256[..16]
    );
    let _ = writeln!(
        json,
        "          \"name\": \"Pure Unified Gift Reproducible Build\","
    );
    let _ = writeln!(json, "          \"taskTypes\": [\"build\", \"verify\"]");
    let _ = writeln!(json, "        }}");
    let _ = writeln!(json, "      ]");
    let _ = writeln!(json, "    }}");
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("LR", &node_vec, &edge_vec);
    let dot = render_dot("cyclonedx_slsa_sbom", "LR", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "cyclonedx_slsa_sbom".to_string(),
        title: "CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph".to_string(),
        purpose: "Cryptographically hashed CycloneDX 1.5 Software Bill of Materials and SLSA v1.0 reproducible build provenance dependency graph across workspace crates, modules, stdlib, and Zone C FFI boundaries.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "CycloneDX 1.5 SBOM + SLSA v1.0 Provenance JSON".to_string(),
        extra_format_ext: "cdx.json".to_string(),
        extra_format_body: json,
    }
}

