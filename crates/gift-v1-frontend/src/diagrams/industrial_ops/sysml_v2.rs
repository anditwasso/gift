//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::render_helpers::{
    escape_json, map_gift_type_to_sysml, map_to_node_vec, render_dot, render_mermaid,
    sanitize_sysml_ident, truncate_label,
};
use super::{IndustrialOpsArtifact, ParsedProject};

// ---------------------------------------------------------------------------
// Artifact 1: SysML v2 Textual Model & Block/State Graph
// ---------------------------------------------------------------------------

pub(super) fn build_sysml_v2_artifact(project: &ParsedProject) -> IndustrialOpsArtifact {
    let pkg_ident = sanitize_sysml_ident(&project.project_name);
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    let root_pkg_id = format!("pkg_{pkg_ident}");
    nodes.insert(
        root_pkg_id.clone(),
        (
            format!("<<package>> {pkg_ident}Model"),
            "package".to_string(),
            "sysml_package".to_string(),
        ),
    );

    let sys_part_id = format!("part_{pkg_ident}_System");
    nodes.insert(
        sys_part_id.clone(),
        (
            format!("<<part def>> {pkg_ident}System"),
            "part_def".to_string(),
            "sysml_part".to_string(),
        ),
    );
    edges.insert((
        root_pkg_id.clone(),
        sys_part_id.clone(),
        "contains".to_string(),
        false,
    ));

    let mut sysml = String::new();
    let _ = writeln!(
        sysml,
        "// OMG SysML v2 Textual Model generated from Pure Unified Gift v1.0"
    );
    let _ = writeln!(sysml, "package {pkg_ident}Model {{");
    let _ = writeln!(sysml, "    private import ScalarValues::*;");
    let _ = writeln!(sysml);

    // Emit requirement defs and constraint defs from design invariants
    let mut req_refs: Vec<String> = Vec::new();
    let mut req_counter: usize = 0;

    if project.designs.is_empty() {
        let default_req = "ReqDeterministicExecution".to_string();
        let default_con = "ConZeroUnsafeBoundary".to_string();
        req_refs.push(default_req.clone());

        let req_id = format!("req_{default_req}");
        let con_id = format!("con_{default_con}");
        nodes.insert(
            req_id.clone(),
            (
                format!("<<requirement def>> {default_req}"),
                "requirement_def".to_string(),
                "sysml_req".to_string(),
            ),
        );
        nodes.insert(
            con_id.clone(),
            (
                format!("<<constraint def>> {default_con}"),
                "constraint_def".to_string(),
                "sysml_constraint".to_string(),
            ),
        );
        edges.insert((
            root_pkg_id.clone(),
            req_id.clone(),
            "owns".to_string(),
            false,
        ));
        edges.insert((req_id.clone(), con_id.clone(), "requires".to_string(), true));
        edges.insert((sys_part_id.clone(), req_id, "satisfy".to_string(), true));

        let _ = writeln!(sysml, "    constraint def {default_con} {{");
        let _ = writeln!(sysml, "        in isDeterministic : Boolean;");
        let _ = writeln!(sysml, "        isDeterministic == true");
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);
        let _ = writeln!(sysml, "    requirement def {default_req} {{");
        let _ = writeln!(
            sysml,
            "        doc /* All Gift Zone A kernel transitions preserve deterministic state. */"
        );
        let _ = writeln!(sysml, "        attribute verified : Boolean = true;");
        let _ = writeln!(sysml, "        require constraint {{ verified == true }}");
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);
    }

    for design in &project.designs {
        let d_ident = sanitize_sysml_ident(&design.name);
        let part_id = format!("part_{d_ident}");
        let state_def_id = format!("statedef_{d_ident}States");

        nodes.insert(
            part_id.clone(),
            (
                format!("<<part def>> {d_ident}Controller"),
                "part_def".to_string(),
                "sysml_part".to_string(),
            ),
        );
        nodes.insert(
            state_def_id.clone(),
            (
                format!("<<state def>> {d_ident}States"),
                "state_def".to_string(),
                "sysml_state_def".to_string(),
            ),
        );
        edges.insert((
            sys_part_id.clone(),
            part_id.clone(),
            "composes".to_string(),
            false,
        ));
        edges.insert((
            part_id.clone(),
            state_def_id.clone(),
            "exhibit_state".to_string(),
            false,
        ));

        // Constraint & requirement definitions per invariant
        let invariants: Vec<String> = if design.invariants.is_empty() {
            vec![format!("{d_ident}ConservationInvariant")]
        } else {
            design.invariants.clone()
        };

        let mut design_reqs = Vec::new();
        for inv in &invariants {
            req_counter += 1;
            let req_name = format!("Req_{d_ident}_{req_counter}");
            let con_name = format!("Con_{d_ident}_{req_counter}");
            req_refs.push(req_name.clone());
            design_reqs.push((req_name.clone(), con_name.clone(), inv.clone()));

            let req_id = format!("req_{req_name}");
            let con_id = format!("con_{con_name}");
            nodes.insert(
                req_id.clone(),
                (
                    format!(
                        "<<requirement def>> {req_name}: {}",
                        truncate_label(inv, 40)
                    ),
                    "requirement_def".to_string(),
                    "sysml_req".to_string(),
                ),
            );
            nodes.insert(
                con_id.clone(),
                (
                    format!("<<constraint>> {}", truncate_label(inv, 40)),
                    "constraint".to_string(),
                    "sysml_constraint".to_string(),
                ),
            );
            edges.insert((
                root_pkg_id.clone(),
                req_id.clone(),
                "owns".to_string(),
                false,
            ));
            edges.insert((
                req_id.clone(),
                con_id,
                "require_constraint".to_string(),
                true,
            ));
            edges.insert((part_id.clone(), req_id, "satisfy".to_string(), true));
        }

        for (req_name, con_name, inv_text) in &design_reqs {
            let safe_doc = inv_text.replace("*/", "* /");
            let _ = writeln!(sysml, "    constraint def {con_name} {{");
            let _ = writeln!(sysml, "        doc /* Gift spec: {safe_doc} */");
            let _ = writeln!(sysml, "        in holds : Boolean;");
            let _ = writeln!(sysml, "        holds == true");
            let _ = writeln!(sysml, "    }}");
            let _ = writeln!(sysml);
            let _ = writeln!(sysml, "    requirement def {req_name} {{");
            let _ = writeln!(
                sysml,
                "        doc /* Invariant for design {}: {safe_doc} */",
                design.name
            );
            let _ = writeln!(sysml, "        attribute invariantHolds : Boolean = true;");
            let _ = writeln!(
                sysml,
                "        require constraint c_{req_name} : {con_name} {{ in holds = invariantHolds; }}"
            );
            let _ = writeln!(sysml, "    }}");
            let _ = writeln!(sysml);
        }

        // State definition
        let _ = writeln!(sysml, "    state def {d_ident}States {{");
        let _ = writeln!(sysml, "        entry; then Init;");
        let _ = writeln!(sysml, "        state Init;");

        let init_node = format!("st_{d_ident}_Init");
        nodes.insert(
            init_node.clone(),
            (
                format!("<<state>> {d_ident}::Init"),
                "state".to_string(),
                "sysml_state".to_string(),
            ),
        );
        edges.insert((
            state_def_id.clone(),
            init_node.clone(),
            "entry".to_string(),
            false,
        ));

        let mut state_names: Vec<String> = Vec::new();
        for (sname, _) in &design.states {
            let clean = sanitize_sysml_ident(sname);
            if !state_names.contains(&clean) && clean != "Init" {
                state_names.push(clean.clone());
                let _ = writeln!(sysml, "        state {clean};");
                let st_id = format!("st_{d_ident}_{clean}");
                nodes.insert(
                    st_id.clone(),
                    (
                        format!("<<state>> {d_ident}::{clean}"),
                        "state".to_string(),
                        "sysml_state".to_string(),
                    ),
                );
                edges.insert((state_def_id.clone(), st_id, "owns_state".to_string(), false));
            }
        }

        if state_names.is_empty() {
            state_names.push("Active".to_string());
            let _ = writeln!(sysml, "        state Active;");
            let st_id = format!("st_{d_ident}_Active");
            nodes.insert(
                st_id.clone(),
                (
                    format!("<<state>> {d_ident}::Active"),
                    "state".to_string(),
                    "sysml_state".to_string(),
                ),
            );
            edges.insert((state_def_id.clone(), st_id, "owns_state".to_string(), false));
        }

        // Transitions
        if design.events.is_empty() {
            let target = &state_names[0];
            let _ = writeln!(
                sysml,
                "        transition InitTo{target} first Init then {target};"
            );
            edges.insert((
                init_node.clone(),
                format!("st_{d_ident}_{target}"),
                "transition".to_string(),
                false,
            ));
        } else {
            for (idx, ev) in design.events.iter().enumerate() {
                let ev_ident = sanitize_sysml_ident(&ev.name);
                let src_st = ev
                    .from_state
                    .as_deref()
                    .map(sanitize_sysml_ident)
                    .unwrap_or_else(|| {
                        if idx == 0 {
                            "Init".to_string()
                        } else {
                            state_names[(idx - 1) % state_names.len()].clone()
                        }
                    });
                let dst_st = ev
                    .to_state
                    .as_deref()
                    .map(sanitize_sysml_ident)
                    .unwrap_or_else(|| state_names[idx % state_names.len()].clone());

                let src_id = format!("st_{d_ident}_{src_st}");
                let dst_id = format!("st_{d_ident}_{dst_st}");
                nodes.entry(src_id.clone()).or_insert_with(|| {
                    (
                        format!("<<state>> {d_ident}::{src_st}"),
                        "state".to_string(),
                        "sysml_state".to_string(),
                    )
                });
                nodes.entry(dst_id.clone()).or_insert_with(|| {
                    (
                        format!("<<state>> {d_ident}::{dst_st}"),
                        "state".to_string(),
                        "sysml_state".to_string(),
                    )
                });

                let edge_label = match &ev.guard {
                    Some(g) => format!("{ev_ident} [{}]", truncate_label(g, 32)),
                    None => ev_ident.clone(),
                };
                edges.insert((src_id, dst_id, edge_label, false));

                match &ev.guard {
                    Some(g) => {
                        let safe_g = g.replace(';', "");
                        let _ = writeln!(
                            sysml,
                            "        transition T_{ev_ident}_{idx} first {src_st} accept {ev_ident} if ({safe_g}) then {dst_st};"
                        );
                    }
                    None => {
                        let _ = writeln!(
                            sysml,
                            "        transition T_{ev_ident}_{idx} first {src_st} accept {ev_ident} then {dst_st};"
                        );
                    }
                }
            }
        }
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);

        // Part definition for design
        let _ = writeln!(sysml, "    part def {d_ident}Controller {{");
        let _ = writeln!(
            sysml,
            "        doc /* Projected from Gift design {} in module {} */",
            design.name, design.module_name
        );
        for (sname, stype) in &design.states {
            let attr_ident = sanitize_sysml_ident(sname);
            let sysml_ty = map_gift_type_to_sysml(stype);
            let _ = writeln!(sysml, "        attribute {attr_ident} : {sysml_ty};");
        }
        let _ = writeln!(sysml, "        exhibit state lifecycle : {d_ident}States;");
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);
    }

    // Module part definitions
    for module in &project.modules {
        let m_ident = sanitize_sysml_ident(&module.name);
        let m_id = format!("part_mod_{m_ident}");
        nodes.insert(
            m_id.clone(),
            (
                format!("<<part def>> Module_{m_ident}"),
                "part_def".to_string(),
                "sysml_module".to_string(),
            ),
        );
        edges.insert((sys_part_id.clone(), m_id, "uses_module".to_string(), false));
        let _ = writeln!(sysml, "    part def Module_{m_ident} {{");
        let _ = writeln!(
            sysml,
            "        attribute sourcePath : String = \"{}\";",
            escape_json(&module.path)
        );
        let _ = writeln!(sysml, "    }}");
    }

    // Root system part def
    let _ = writeln!(sysml);
    let _ = writeln!(sysml, "    part def {pkg_ident}System {{");
    for design in &project.designs {
        let d_ident = sanitize_sysml_ident(&design.name);
        let _ = writeln!(sysml, "        part ctrl_{d_ident} : {d_ident}Controller;");
    }
    for module in &project.modules {
        let m_ident = sanitize_sysml_ident(&module.name);
        let _ = writeln!(sysml, "        part mod_{m_ident} : Module_{m_ident};");
    }
    for req_name in &req_refs {
        let _ = writeln!(sysml, "        satisfy requirement {req_name};");
    }
    let _ = writeln!(sysml, "    }}");
    let _ = writeln!(sysml, "}}");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("TB", &node_vec, &edge_vec);
    let dot = render_dot("sysml_v2_mbse", "TB", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "sysml_v2_mbse".to_string(),
        title: "SysML v2 Textual Model & Block/State Graph".to_string(),
        purpose: "OMG SysML v2 MBSE projection mapping Gift modules, designs, states, invariants, and requirements into standard textual notation and architecture graphs.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "OMG SysML v2 Textual Notation".to_string(),
        extra_format_ext: "sysml".to_string(),
        extra_format_body: sysml,
    }
}

