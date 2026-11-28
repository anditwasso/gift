//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::render_helpers::{
    escape_xml, map_gift_type_to_iec, map_to_node_vec, render_dot, render_mermaid,
    sanitize_sysml_ident, translate_guard_to_st, truncate_label,
};
use super::{IndustrialOpsArtifact, ParsedDesign, ParsedEvent, ParsedProject};

// ---------------------------------------------------------------------------
// Artifact 2: PLCopen XML (IEC 61131-3 SFC & ST)
// ---------------------------------------------------------------------------

pub(super) fn build_plcopen_xml_artifact(project: &ParsedProject) -> IndustrialOpsArtifact {
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    let effective_designs: Vec<ParsedDesign> = if project.designs.is_empty() {
        vec![ParsedDesign {
            name: format!(
                "{}MainController",
                sanitize_sysml_ident(&project.project_name)
            ),
            module_name: "main".to_string(),
            states: vec![
                ("Idle".to_string(), "bool".to_string()),
                ("Running".to_string(), "bool".to_string()),
                ("SafeStop".to_string(), "bool".to_string()),
            ],
            events: vec![
                ParsedEvent {
                    name: "StartCmd".to_string(),
                    from_state: Some("Idle".to_string()),
                    to_state: Some("Running".to_string()),
                    guard: Some("interlock_ok && !fault_active".to_string()),
                },
                ParsedEvent {
                    name: "FaultTrip".to_string(),
                    from_state: Some("Running".to_string()),
                    to_state: Some("SafeStop".to_string()),
                    guard: Some("fault_active || temp_c >= 85".to_string()),
                },
            ],
            invariants: vec!["interlock_ok || !running".to_string()],
        }]
    } else {
        project.designs.clone()
    };

    let mut xml = String::new();
    let _ = writeln!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(
        xml,
        "<project xmlns=\"http://www.plcopen.org/xml/tc6_0201\">"
    );
    let _ = writeln!(
        xml,
        "  <fileHeader companyName=\"Pure Unified Gift\" productName=\"giftc-plcopen\" productVersion=\"1.0\" creationDateTime=\"2026-01-01T00:00:00Z\"/>"
    );
    let _ = writeln!(
        xml,
        "  <contentHeader name=\"{}\" modificationDateTime=\"2026-01-01T00:00:00Z\">",
        escape_xml(&project.project_name)
    );
    let _ = writeln!(xml, "    <coordinateInfo>");
    let _ = writeln!(xml, "      <fbd><scaling x=\"1\" y=\"1\"/></fbd>");
    let _ = writeln!(xml, "      <ld><scaling x=\"1\" y=\"1\"/></ld>");
    let _ = writeln!(xml, "      <sfc><scaling x=\"1\" y=\"1\"/></sfc>");
    let _ = writeln!(xml, "    </coordinateInfo>");
    let _ = writeln!(xml, "  </contentHeader>");
    let _ = writeln!(xml, "  <types>");
    let _ = writeln!(xml, "    <dataTypes/>");
    let _ = writeln!(xml, "    <pous>");

    for design in &effective_designs {
        let fb_name = format!("FB_{}", sanitize_sysml_ident(&design.name));
        let pou_node = format!("pou_{fb_name}");
        nodes.insert(
            pou_node.clone(),
            (
                format!("POU {fb_name} (IEC 61131-3 SFC)"),
                "pou".to_string(),
                "plc_pou".to_string(),
            ),
        );

        let _ = writeln!(
            xml,
            "      <pou name=\"{}\" pouType=\"functionBlock\">",
            escape_xml(&fb_name)
        );
        let _ = writeln!(xml, "        <interface>");
        let _ = writeln!(xml, "          <inputVars>");
        let _ = writeln!(
            xml,
            "            <variable name=\"bEnable\"><type><BOOL/></type></variable>"
        );
        for ev in &design.events {
            let ev_var = format!("bEv_{}", sanitize_sysml_ident(&ev.name));
            let _ = writeln!(
                xml,
                "            <variable name=\"{ev_var}\"><type><BOOL/></type></variable>"
            );
        }
        let _ = writeln!(xml, "          </inputVars>");
        let _ = writeln!(xml, "          <outputVars>");
        let _ = writeln!(
            xml,
            "            <variable name=\"bHealthy\"><type><BOOL/></type></variable>"
        );
        let _ = writeln!(xml, "          </outputVars>");
        let _ = writeln!(xml, "          <localVars>");
        for (sname, stype) in &design.states {
            let vname = sanitize_sysml_ident(sname);
            let iec_ty = map_gift_type_to_iec(stype);
            let _ = writeln!(
                xml,
                "            <variable name=\"{vname}\"><type><{iec_ty}/></type></variable>"
            );
        }
        let _ = writeln!(xml, "          </localVars>");
        let _ = writeln!(xml, "        </interface>");
        let _ = writeln!(xml, "        <body>");
        let _ = writeln!(xml, "          <sfc>");

        // Build step table: localId 1 = INIT, followed by each design state
        let mut step_ids: BTreeMap<String, usize> = BTreeMap::new();
        let mut next_local_id: usize = 1;

        let init_local = next_local_id;
        next_local_id += 1;
        step_ids.insert("INIT".to_string(), init_local);

        let init_graph_id = format!("step_{fb_name}_INIT");
        nodes.insert(
            init_graph_id.clone(),
            (
                format!("[INIT] {fb_name}::INIT"),
                "initial_step".to_string(),
                "sfc_init".to_string(),
            ),
        );
        edges.insert((
            pou_node.clone(),
            init_graph_id.clone(),
            "entry_step".to_string(),
            false,
        ));

        let _ = writeln!(
            xml,
            "            <step localId=\"{init_local}\" name=\"INIT\" initialStep=\"true\">"
        );
        let _ = writeln!(xml, "              <position x=\"100\" y=\"40\"/>");
        let _ = writeln!(
            xml,
            "              <connectionPointOut formalParameter=\"sfc\"/>"
        );
        let _ = writeln!(xml, "            </step>");

        let mut ordered_steps: Vec<String> = Vec::new();
        for (sname, _) in &design.states {
            let clean = sanitize_sysml_ident(sname);
            if !step_ids.contains_key(&clean) {
                let lid = next_local_id;
                next_local_id += 1;
                step_ids.insert(clean.clone(), lid);
                ordered_steps.push(clean.clone());

                let st_graph_id = format!("step_{fb_name}_{clean}");
                nodes.insert(
                    st_graph_id,
                    (
                        format!("[STEP] {fb_name}::{clean}"),
                        "step".to_string(),
                        "sfc_step".to_string(),
                    ),
                );

                let y_pos = 40 + (lid * 80);
                let _ = writeln!(
                    xml,
                    "            <step localId=\"{lid}\" name=\"{clean}\" initialStep=\"false\">"
                );
                let _ = writeln!(xml, "              <position x=\"100\" y=\"{y_pos}\"/>");
                let _ = writeln!(xml, "              <connectionPointIn/>");
                let _ = writeln!(
                    xml,
                    "              <connectionPointOut formalParameter=\"sfc\"/>"
                );
                let _ = writeln!(xml, "            </step>");
            }
        }

        if ordered_steps.is_empty() {
            let lid = next_local_id;
            next_local_id += 1;
            step_ids.insert("ACTIVE".to_string(), lid);
            ordered_steps.push("ACTIVE".to_string());

            let st_graph_id = format!("step_{fb_name}_ACTIVE");
            nodes.insert(
                st_graph_id,
                (
                    format!("[STEP] {fb_name}::ACTIVE"),
                    "step".to_string(),
                    "sfc_step".to_string(),
                ),
            );
            let _ = writeln!(
                xml,
                "            <step localId=\"{lid}\" name=\"ACTIVE\" initialStep=\"false\">"
            );
            let _ = writeln!(xml, "              <position x=\"100\" y=\"120\"/>");
            let _ = writeln!(xml, "              <connectionPointIn/>");
            let _ = writeln!(
                xml,
                "              <connectionPointOut formalParameter=\"sfc\"/>"
            );
            let _ = writeln!(xml, "            </step>");
        }

        // Transitions with ST guards
        let events_to_emit: Vec<ParsedEvent> = if design.events.is_empty() {
            vec![ParsedEvent {
                name: "EnableRun".to_string(),
                from_state: Some("INIT".to_string()),
                to_state: Some(ordered_steps[0].clone()),
                guard: Some("bEnable == true".to_string()),
            }]
        } else {
            design.events.clone()
        };

        for (idx, ev) in events_to_emit.iter().enumerate() {
            let trans_lid = next_local_id;
            next_local_id += 1;

            let src_step = ev
                .from_state
                .as_deref()
                .map(sanitize_sysml_ident)
                .filter(|s| step_ids.contains_key(s))
                .unwrap_or_else(|| {
                    if idx == 0 {
                        "INIT".to_string()
                    } else {
                        ordered_steps[(idx - 1) % ordered_steps.len()].clone()
                    }
                });
            let dst_step = ev
                .to_state
                .as_deref()
                .map(sanitize_sysml_ident)
                .filter(|s| step_ids.contains_key(s))
                .unwrap_or_else(|| ordered_steps[idx % ordered_steps.len()].clone());

            let src_ref_id = *step_ids.get(&src_step).unwrap_or(&init_local);
            let st_guard = match &ev.guard {
                Some(g) => translate_guard_to_st(g),
                None => format!("bEv_{} AND bEnable", sanitize_sysml_ident(&ev.name)),
            };

            let tr_name = format!("T_{}_{}", sanitize_sysml_ident(&ev.name), idx);
            let tr_graph_id = format!("tr_{fb_name}_{tr_name}");
            nodes.insert(
                tr_graph_id.clone(),
                (
                    format!("ST Guard: {}", truncate_label(&st_guard, 36)),
                    "transition".to_string(),
                    "sfc_transition".to_string(),
                ),
            );
            edges.insert((
                format!("step_{fb_name}_{src_step}"),
                tr_graph_id.clone(),
                ev.name.clone(),
                false,
            ));
            edges.insert((
                tr_graph_id,
                format!("step_{fb_name}_{dst_step}"),
                "activates".to_string(),
                false,
            ));

            let y_pos = 80 + (trans_lid * 40);
            let _ = writeln!(xml, "            <transition localId=\"{trans_lid}\">");
            let _ = writeln!(xml, "              <position x=\"100\" y=\"{y_pos}\"/>");
            let _ = writeln!(
                xml,
                "              <connectionPointIn><connection refLocalId=\"{src_ref_id}\"/></connectionPointIn>"
            );
            let _ = writeln!(xml, "              <condition>");
            let _ = writeln!(xml, "                <inline name=\"{tr_name}\">");
            let _ = writeln!(
                xml,
                "                  <ST><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">{}</xhtml></ST>",
                escape_xml(&st_guard)
            );
            let _ = writeln!(xml, "                </inline>");
            let _ = writeln!(xml, "              </condition>");
            let _ = writeln!(xml, "            </transition>");
        }

        // Action block for invariant / health supervision in Structured Text
        let act_lid = next_local_id;
        let inv_st = if let Some(first_inv) = design.invariants.first() {
            format!("bHealthy := ({});", translate_guard_to_st(first_inv))
        } else {
            "bHealthy := bEnable;".to_string()
        };
        let _ = writeln!(xml, "            <actionBlock localId=\"{act_lid}\">");
        let _ = writeln!(xml, "              <position x=\"260\" y=\"120\"/>");
        let _ = writeln!(
            xml,
            "              <action localId=\"{}\" qualifier=\"N\">",
            act_lid + 1
        );
        let _ = writeln!(xml, "                <inline>");
        let _ = writeln!(
            xml,
            "                  <ST><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">{}</xhtml></ST>",
            escape_xml(&inv_st)
        );
        let _ = writeln!(xml, "                </inline>");
        let _ = writeln!(xml, "              </action>");
        let _ = writeln!(xml, "            </actionBlock>");

        // Cyclic jump back to INIT
        let last_step = ordered_steps
            .last()
            .cloned()
            .unwrap_or_else(|| "INIT".to_string());
        let last_ref_id = *step_ids.get(&last_step).unwrap_or(&init_local);
        let jump_lid = act_lid + 2;
        let _ = writeln!(
            xml,
            "            <jumpStep localId=\"{jump_lid}\" targetName=\"INIT\">"
        );
        let _ = writeln!(
            xml,
            "              <connectionPointIn><connection refLocalId=\"{last_ref_id}\"/></connectionPointIn>"
        );
        let _ = writeln!(xml, "            </jumpStep>");

        edges.insert((
            format!("step_{fb_name}_{last_step}"),
            init_graph_id,
            "cyclic_scan_jump".to_string(),
            true,
        ));

        let _ = writeln!(xml, "          </sfc>");
        let _ = writeln!(xml, "        </body>");
        let _ = writeln!(xml, "      </pou>");
    }

    let _ = writeln!(xml, "    </pous>");
    let _ = writeln!(xml, "  </types>");
    let _ = writeln!(xml, "  <instances>");
    let _ = writeln!(xml, "    <configurations>");
    let _ = writeln!(xml, "      <configuration name=\"GiftPLCConfig\">");
    let _ = writeln!(xml, "        <resource name=\"PrimaryCPU\">");
    let _ = writeln!(
        xml,
        "          <task name=\"CyclicTask_10ms\" priority=\"1\" interval=\"T#10ms\">"
    );
    for design in &effective_designs {
        let fb_name = format!("FB_{}", sanitize_sysml_ident(&design.name));
        let inst_name = format!("INST_{}", sanitize_sysml_ident(&design.name));
        let _ = writeln!(
            xml,
            "            <pouInstance name=\"{inst_name}\" typeName=\"{fb_name}\"/>"
        );
    }
    let _ = writeln!(xml, "          </task>");
    let _ = writeln!(xml, "        </resource>");
    let _ = writeln!(xml, "      </configuration>");
    let _ = writeln!(xml, "    </configurations>");
    let _ = writeln!(xml, "  </instances>");
    let _ = writeln!(xml, "</project>");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("TD", &node_vec, &edge_vec);
    let dot = render_dot("plcopen_iec61131_sfc", "TD", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "plcopen_iec61131_sfc".to_string(),
        title: "PLCopen XML (IEC 61131-3 SFC & ST)".to_string(),
        purpose: "Vendor-neutral IEC 61131-3 PLCopen TC6 XML projection (TIA Portal / TwinCAT / CODESYS) mapping Gift design states to SFC steps/transitions and guards to Structured Text.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "PLCopen TC6 XML (IEC 61131-3 SFC & ST)".to_string(),
        extra_format_ext: "xml".to_string(),
        extra_format_body: xml,
    }
}

