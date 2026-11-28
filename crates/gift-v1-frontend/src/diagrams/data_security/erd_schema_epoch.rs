//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::parser::{ParsedProject, RecordDef, clean_ident};
use super::{DataSecDiagramArtifact, escape_dot, push_line, sanitize_erd_type, sanitize_id};

// ============================================================================
// Diagram 1: Entity-Relationship Diagram (ERD) & Schema Epoch Evolution
// ============================================================================

pub(super) fn build_erd_schema_epoch_diagram(
    project_name: &str,
    parsed: &ParsedProject,
) -> DataSecDiagramArtifact {
    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();
    let mut mmd = String::new();
    let mut dot = String::new();
    let mut dbml = String::new();

    push_line(&mut mmd, "erDiagram");
    push_line(
        &mut dot,
        &format!("digraph erd_schema_epoch_{} {{", sanitize_id(project_name)),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(&mut dot, "  node [shape=record, fontname=\"Helvetica\"];");
    push_line(
        &mut dbml,
        &format!("// Schema Epoch Evolution (DBML) for {project_name}"),
    );

    let known_records: BTreeSet<String> = parsed.records.iter().map(|r| r.name.clone()).collect();
    let known_enums: BTreeSet<String> = parsed.enums.iter().map(|e| e.name.clone()).collect();

    // If no records or designs exist, emit a canonical baseline schema entity.
    let mut records = parsed.records.clone();
    if records.is_empty() && parsed.designs.is_empty() {
        records.push(RecordDef {
            file: "baseline.gift".to_string(),
            name: "CoreState".to_string(),
            fields: vec![
                ("entity_id".to_string(), "U64".to_string()),
                ("schema_epoch".to_string(), "U32".to_string()),
                ("payload_hash".to_string(), "Bytes32".to_string()),
            ],
            epoch_v1: 1,
            epoch_v2: 2,
            tombstones: vec!["legacy_corestate_v1_slot".to_string()],
        });
    }

    // 1. Emit record entities + v1 -> v2 epoch evolution & tombstone nodes.
    for rec in &records {
        let v1_id = sanitize_id(&format!("ent_{}_v{}", rec.name, rec.epoch_v1));
        let v2_id = sanitize_id(&format!("ent_{}_v{}", rec.name, rec.epoch_v2));
        let tomb_id = sanitize_id(&format!("tomb_{}", rec.name));

        let field_summary: String = rec
            .fields
            .iter()
            .map(|(f, t)| format!("{f}: {t}"))
            .collect::<Vec<_>>()
            .join(", ");

        nodes.push((
            v1_id.clone(),
            format!("{} (epoch v{})", rec.name, rec.epoch_v1),
            "entity_v1".to_string(),
            format!("file={}; fields=[{}]", rec.file, field_summary),
        ));
        nodes.push((
            v2_id.clone(),
            format!("{} (epoch v{})", rec.name, rec.epoch_v2),
            "entity_v2".to_string(),
            format!(
                "file={}; migrated_from=v{}; tombstones={}",
                rec.file,
                rec.epoch_v1,
                rec.tombstones.join("|")
            ),
        ));
        nodes.push((
            tomb_id.clone(),
            format!("TOMBSTONE: {}", rec.tombstones.join(", ")),
            "tombstone".to_string(),
            format!("retired_in=v{}; reserved_slot=true", rec.epoch_v2),
        ));

        edges.push((
            v1_id.clone(),
            v2_id.clone(),
            format!("epoch_migrate v{}->v{}", rec.epoch_v1, rec.epoch_v2),
            true,
        ));
        edges.push((
            v2_id.clone(),
            tomb_id.clone(),
            "tombstone_retire".to_string(),
            true,
        ));

        // Mermaid ERD blocks
        push_line(&mut mmd, &format!("    {v1_id} {{"));
        push_line(&mut mmd, "        u32 schema_epoch PK \"v1\"");
        for (fname, ftype) in &rec.fields {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"v1 field\"",
                    sanitize_erd_type(ftype),
                    sanitize_id(fname)
                ),
            );
        }
        push_line(&mut mmd, "    }");

        push_line(&mut mmd, &format!("    {v2_id} {{"));
        push_line(&mut mmd, "        u32 schema_epoch PK \"v2\"");
        for (fname, ftype) in &rec.fields {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"v2 evolved\"",
                    sanitize_erd_type(ftype),
                    sanitize_id(fname)
                ),
            );
        }
        for tb in &rec.tombstones {
            push_line(
                &mut mmd,
                &format!("        tombstone {} \"TOMBSTONE\"", sanitize_id(tb)),
            );
        }
        push_line(&mut mmd, "    }");

        push_line(&mut mmd, &format!("    {tomb_id} {{"));
        for tb in &rec.tombstones {
            push_line(
                &mut mmd,
                &format!("        reserved {} \"DO_NOT_REUSE\"", sanitize_id(tb)),
            );
        }
        push_line(&mut mmd, "    }");

        push_line(
            &mut mmd,
            &format!(
                "    {v1_id} ||..|| {v2_id} : \"epoch v{}->v{}\"",
                rec.epoch_v1, rec.epoch_v2
            ),
        );
        push_line(
            &mut mmd,
            &format!("    {v2_id} ||..o| {tomb_id} : \"tombstone\""),
        );

        // DOT nodes & edges
        let dot_fields_v1 = rec
            .fields
            .iter()
            .map(|(f, t)| format!("{}: {}", escape_dot(f), escape_dot(t)))
            .collect::<Vec<_>>()
            .join("\\l");
        push_line(
            &mut dot,
            &format!(
                "  {v1_id} [label=\"{{{} v{}|{}\\l}}\", style=filled, fillcolor=\"#eef6ff\"];",
                escape_dot(&rec.name),
                rec.epoch_v1,
                dot_fields_v1
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {v2_id} [label=\"{{{} v{}|{}\\l[epoch=v{}]\\l}}\", style=filled, fillcolor=\"#e8f8ee\"];",
                escape_dot(&rec.name),
                rec.epoch_v2,
                dot_fields_v1,
                rec.epoch_v2
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {tomb_id} [label=\"{{TOMBSTONE|{}\\l}}\", style=\"filled,dashed\", fillcolor=\"#fdecec\"];",
                escape_dot(&rec.tombstones.join("\\l"))
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {v1_id} -> {v2_id} [label=\"migrate v{}->v{}\", style=dashed, color=\"#1f6feb\"];",
                rec.epoch_v1, rec.epoch_v2
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {v2_id} -> {tomb_id} [label=\"tombstone\", style=dotted, color=\"#cf222e\"];"
            ),
        );

        // DBML extra format
        push_line(
            &mut dbml,
            &format!(
                "Table {}_v{} {{ // source: {}",
                rec.name, rec.epoch_v1, rec.file
            ),
        );
        push_line(&mut dbml, "  schema_epoch u32 [pk, default: 1]");
        for (fname, ftype) in &rec.fields {
            push_line(&mut dbml, &format!("  {fname} {ftype}"));
        }
        push_line(&mut dbml, "}");
        push_line(
            &mut dbml,
            &format!(
                "Table {}_v{} {{ // migrated from v{}",
                rec.name, rec.epoch_v2, rec.epoch_v1
            ),
        );
        push_line(&mut dbml, "  schema_epoch u32 [pk, default: 2]");
        for (fname, ftype) in &rec.fields {
            push_line(&mut dbml, &format!("  {fname} {ftype}"));
        }
        for tb in &rec.tombstones {
            push_line(
                &mut dbml,
                &format!("  {tb} tombstone [note: 'RETIRED_SLOT']"),
            );
        }
        push_line(&mut dbml, "}");

        // Cross-entity foreign-type relationships
        for (fname, ftype) in &rec.fields {
            let base_type = clean_ident(ftype);
            if known_records.contains(&base_type) && base_type != rec.name {
                let target_id = sanitize_id(&format!("ent_{base_type}_v2"));
                edges.push((
                    v2_id.clone(),
                    target_id.clone(),
                    format!("field {fname}"),
                    false,
                ));
                push_line(
                    &mut mmd,
                    &format!("    {v2_id} }}o--|| {target_id} : \"{fname}\""),
                );
                push_line(
                    &mut dot,
                    &format!(
                        "  {v2_id} -> {target_id} [label=\"{}\"];",
                        escape_dot(fname)
                    ),
                );
            } else if known_enums.contains(&base_type) {
                let target_id = sanitize_id(&format!("enum_{base_type}"));
                edges.push((
                    v2_id.clone(),
                    target_id.clone(),
                    format!("enum {fname}"),
                    false,
                ));
                push_line(
                    &mut mmd,
                    &format!("    {v2_id} }}o--|| {target_id} : \"{fname}\""),
                );
                push_line(
                    &mut dot,
                    &format!(
                        "  {v2_id} -> {target_id} [label=\"{}\"];",
                        escape_dot(fname)
                    ),
                );
            }
        }
    }

    // 2. Emit enum domain entities.
    for en in &parsed.enums {
        let eid = sanitize_id(&format!("enum_{}", en.name));
        nodes.push((
            eid.clone(),
            format!("enum {}", en.name),
            "enum_domain".to_string(),
            format!("file={}; variants=[{}]", en.file, en.variants.join("|")),
        ));
        push_line(&mut mmd, &format!("    {eid} {{"));
        for var in &en.variants {
            push_line(
                &mut mmd,
                &format!("        variant {} \"tag\"", sanitize_id(var)),
            );
        }
        push_line(&mut mmd, "    }");
        push_line(
            &mut dot,
            &format!(
                "  {eid} [label=\"{{enum {}|{}\\l}}\", style=filled, fillcolor=\"#fff8e6\"];",
                escape_dot(&en.name),
                escape_dot(&en.variants.join("\\l"))
            ),
        );
        push_line(&mut dbml, &format!("Enum {} {{", en.name));
        for var in &en.variants {
            push_line(&mut dbml, &format!("  {var}"));
        }
        push_line(&mut dbml, "}");
    }

    // 3. Emit design state schemas & epoch migrations.
    for des in &parsed.designs {
        let d_v1 = sanitize_id(&format!("design_{}_v1", des.name));
        let d_v2 = sanitize_id(&format!("design_{}_v2", des.name));
        let state_summary = des
            .states
            .iter()
            .map(|(s, t)| format!("{s}: {t}"))
            .collect::<Vec<_>>()
            .join(", ");

        nodes.push((
            d_v1.clone(),
            format!("design {} (epoch v1)", des.name),
            "design_state_v1".to_string(),
            format!("file={}; state=[{}]", des.file, state_summary),
        ));
        nodes.push((
            d_v2.clone(),
            format!("design {} (epoch v2)", des.name),
            "design_state_v2".to_string(),
            format!(
                "file={}; events={}; conserves={}",
                des.file,
                des.events.len(),
                des.conserves.len()
            ),
        ));
        edges.push((
            d_v1.clone(),
            d_v2.clone(),
            "cps_schema_epoch v1->v2".to_string(),
            true,
        ));

        push_line(&mut mmd, &format!("    {d_v1} {{"));
        for (sname, stype) in &des.states {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"state v1\"",
                    sanitize_erd_type(stype),
                    sanitize_id(sname)
                ),
            );
        }
        push_line(&mut mmd, "    }");
        push_line(&mut mmd, &format!("    {d_v2} {{"));
        for (sname, stype) in &des.states {
            push_line(
                &mut mmd,
                &format!(
                    "        {} {} \"state v2\"",
                    sanitize_erd_type(stype),
                    sanitize_id(sname)
                ),
            );
        }
        push_line(
            &mut mmd,
            &format!(
                "        tombstone legacy_{}_slot \"TOMBSTONE\"",
                sanitize_id(&des.name).to_ascii_lowercase()
            ),
        );
        push_line(&mut mmd, "    }");
        push_line(
            &mut mmd,
            &format!("    {d_v1} ||..|| {d_v2} : \"epoch v1->v2\""),
        );

        push_line(
            &mut dot,
            &format!(
                "  {d_v1} [label=\"{{design {} v1|{}\\l}}\", style=filled, fillcolor=\"#eef6ff\"];",
                escape_dot(&des.name),
                escape_dot(&state_summary)
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {d_v2} [label=\"{{design {} v2|{}\\l[tombstone_reserved]\\l}}\", style=filled, fillcolor=\"#e8f8ee\"];",
                escape_dot(&des.name),
                escape_dot(&state_summary)
            ),
        );
        push_line(
            &mut dot,
            &format!("  {d_v1} -> {d_v2} [label=\"cps_epoch v1->v2\", style=dashed];"),
        );

        // Link design event params referencing enums/records
        for ev in &des.events {
            for (pname, ptype) in &ev.params {
                let base = clean_ident(ptype);
                if known_enums.contains(&base) {
                    let target = sanitize_id(&format!("enum_{base}"));
                    edges.push((
                        d_v2.clone(),
                        target.clone(),
                        format!("on {}({})", ev.name, pname),
                        false,
                    ));
                    push_line(
                        &mut mmd,
                        &format!("    {d_v2} }}o--|| {target} : \"on {}\"", ev.name),
                    );
                    push_line(
                        &mut dot,
                        &format!(
                            "  {d_v2} -> {target} [label=\"on {}\"];",
                            escape_dot(&ev.name)
                        ),
                    );
                }
            }
        }
    }

    push_line(&mut dot, "}");

    DataSecDiagramArtifact {
        id: "erd_schema_epoch".to_string(),
        title: format!("Entity-Relationship Diagram (ERD) & Schema Epoch Evolution — {project_name}"),
        purpose: "Maps typed Gift records, enum domains, design state schemas, v1->v2 zero-downtime epoch migrations, and retired tombstone slots.".to_string(),
        nodes,
        edges,
        heatmap_bars: Vec::new(),
        redline_val: 0,
        redline_label: String::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "dbml".to_string(),
        extra_format_body: dbml,
    }
}

