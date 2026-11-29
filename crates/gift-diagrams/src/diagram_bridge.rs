// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![forbid(unsafe_code)]

//! `p1_diagram_bridge`: Direct bridge from Gift P-1 22-keyword `Program` IR (ADR-072 / ADR-073)
//! into the repository's 24-diagram engineering graph engine and self-contained HTML5 Atlas.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (zero `HashMap` / `HashSet`)
//!
//!   Zero floating-point types or operations
//!
//!   Zero drift between P-1 `Program` IR (`type`, `unit`, `fn`, `port`, `bind`, `decide`,
//!   `always`/`keep`/`never`, and EB-2 Zone A/B/C boundaries) and the projected SVG / HTML Atlas.

const BUF_CAP_2K: usize = 2_048;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::ast_graph_extract::{
    ExtractedDesign, ExtractedFn, ExtractedModule, ExtractedProjectModel, ExtractedTransition,
    ExtractedType,
};
use crate::atlas_composer::{
    AtlasDiagramCard, compose_master_html_atlas, compose_master_json_index,
};
use gift_v1_frontend::canonical_ir::{
    CstItem, Eb2ExecutionZone, InvariantKind, P1CanonicalFrontend, classify_eb2_zone,
    lower_cst_to_program,
};
use crate::graph_projector::{
    EngineeringDiagram, EngineeringGraphBundle, GraphNode, ProjectedArtifacts,
    project_all_engineering_graphs,
};
use crate::svg_layout_engine::{SvgEdge, SvgNode, render_layered_svg, render_sequence_svg};
use gift_v1_frontend::unified_cst::{
    Block as CstBlock, Expr as CstExpr, Pattern as CstPattern, Stmt as CstStmt, TransitionOp,
};
use gift_v1_frontend::{BinOp, Block, DesignSpecItem, Expr, FnDecl, Program, Stmt};

/// Canonical alias matching `crate::ast_graph_extract::ExtractedProjectModel`.
pub type ProjectModel = ExtractedProjectModel;

/// Summary of EB-2 three-zone boundary partitioning extracted from a P-1 module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1ZoneSummary {
    /// Zone A (`core_m0`): pure deterministic kernel functions, types, units, bindings, invariants.
    pub zone_a_items: Vec<String>,
    /// Zone B (`dist_m2`): effectful orchestration and dynamic-heap functions.
    pub zone_b_items: Vec<String>,
    /// Zone C (`app_host`): `port` declarations and host/FFI boundary adapters.
    pub zone_c_items: Vec<String>,
}

/// Complete end-to-end engineering atlas bundle produced directly from P-1 source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1EngineeringAtlasBundle {
    pub module_name: String,
    pub program: Program,
    pub project_model: ProjectModel,
    pub zone_summary: P1ZoneSummary,
    /// 6 P-1-native IR projections (C4, State Machine, Sequence, ER, Trust Boundary, Saga).
    pub p1_core_cards: Vec<AtlasDiagramCard>,
    /// Full 24-diagram projection from the unified repository engineering graph engine.
    pub standard_24: ProjectedArtifacts,
    /// Combined deterministic card list rendered into `html_atlas` and `json_index`.
    pub cards: Vec<AtlasDiagramCard>,
    pub graph_bundle: EngineeringGraphBundle,
    pub html_atlas: String,
    pub json_index: String,
}

// ============================================================================
// Internal P-1 CST Sidecar Enrichment (Zero-Loss Surface Metadata)
// ============================================================================

#[derive(Debug, Default)]
struct P1CstMetadata {
    unit_names: BTreeSet<String>,
    port_names: BTreeSet<String>,
    port_within: BTreeMap<String, bool>,
    top_binds: Vec<String>,
    invariant_kinds: BTreeMap<String, InvariantKind>,
    decide_names: BTreeSet<String>,
    decide_mutations: BTreeMap<String, Vec<String>>,
    type_aliases: BTreeMap<String, String>,
    type_refinements: BTreeMap<String, String>,
}

fn collect_cst_metadata(source: &str) -> P1CstMetadata {
    let mut meta = P1CstMetadata::default();
    if source.trim().is_empty() {
        return meta;
    }

    let frontend = P1CanonicalFrontend::new();
    let Ok(cst) = frontend.parse_p1_cst(source) else {
        return meta;
    };

    for item in &cst.items {
        match item {
            CstItem::Unit(u) => {
                meta.unit_names.insert(u.name.clone());
            }
            CstItem::Port(p) => {
                meta.port_names.insert(p.name.clone());
                meta.port_within.insert(p.name.clone(), p.within.is_some());
            }
            CstItem::TopBind(b) => {
                if let CstPattern::Ident(name, _) = &b.pattern {
                    meta.top_binds.push(name.clone());
                }
            }
            CstItem::Invariant(inv) => {
                meta.invariant_kinds.insert(inv.name.clone(), inv.kind);
            }
            CstItem::Decide(d) => {
                meta.decide_names.insert(d.name.clone());
                let mut mutated = BTreeSet::new();
                collect_cst_block_mutations(&d.body, &mut mutated);
                meta.decide_mutations
                    .insert(d.name.clone(), mutated.into_iter().collect());
            }
            CstItem::Type(t) => {
                if let Some(alias) = &t.alias_target {
                    meta.type_aliases.insert(t.name.clone(), alias.clone());
                }
                if let Some(refinement) = &t.refinement {
                    meta.type_refinements
                        .insert(t.name.clone(), refinement.clone());
                }
            }
            CstItem::Fn(_) => {}
        }
    }

    meta
}

fn collect_cst_block_mutations(block: &CstBlock, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        match stmt {
            CstStmt::StateTransition { target, op, .. } => {
                let op_tag = match op {
                    TransitionOp::Assign => "<-",
                    TransitionOp::AddAssign => "+=",
                    TransitionOp::SubAssign => "-=",
                };
                if let Some(name) = cst_expr_target_name(target) {
                    out.insert(format!("{name} ({op_tag})"));
                }
            }
            CstStmt::Check { else_block, .. } => {
                collect_cst_block_mutations(else_block, out);
            }
            CstStmt::For { body, .. } => {
                collect_cst_block_mutations(body, out);
            }
            CstStmt::When(w) => {
                collect_cst_block_mutations(&w.then_block, out);
                if let Some(else_branch) = &w.else_branch {
                    collect_cst_else_mutations(else_branch, out);
                }
            }
            CstStmt::Match(m) => {
                for arm in &m.arms {
                    if let gift_v1_frontend::unified_cst::MatchArmBody::Block(b) = &arm.body {
                        collect_cst_block_mutations(b, out);
                    }
                }
            }
            CstStmt::Bind(_) | CstStmt::Expr(_) => {}
        }
    }
}

fn collect_cst_else_mutations(branch: &gift_v1_frontend::unified_cst::ElseBranch, out: &mut BTreeSet<String>) {
    match branch {
        gift_v1_frontend::unified_cst::ElseBranch::ElseBlock(b) => collect_cst_block_mutations(b, out),
        gift_v1_frontend::unified_cst::ElseBranch::ElseWhen(w) => {
            collect_cst_block_mutations(&w.then_block, out);
            if let Some(next) = &w.else_branch {
                collect_cst_else_mutations(next, out);
            }
        }
    }
}

fn cst_expr_target_name(expr: &CstExpr) -> Option<String> {
    match expr {
        CstExpr::Ident { name, .. } => Some(name.clone()),
        CstExpr::FieldAccess {
            receiver, field, ..
        } => {
            let prefix = cst_expr_target_name(receiver)?;
            Some(format!("{prefix}.{field}"))
        }
        _ => None,
    }
}

// ============================================================================
// Public Entry Point 1: P-1 Program IR -> ExtractedProjectModel
// ============================================================================

/// Extract a unified, deterministic [`ProjectModel`] (`crate::ast_graph_extract::ExtractedProjectModel`)
/// directly from a lowered P-1 [`gift_v1_frontend::Program`] IR and its original P-1 source text.
///
/// Maps P-1 `type`, `unit`, `fn`, `decide`, `port`, `bind`, `always`/`keep`/`never`, and
/// EB-2 Zone A/B/C boundaries into the canonical engineering graph model.
pub fn extract_project_model_from_p1(
    module_name: &str,
    program: &gift_v1_frontend::Program,
    source: &str,
) -> ProjectModel {
    let effective_mod = if !module_name.trim().is_empty() {
        module_name.trim().to_string()
    } else if let Some(m) = &program.module {
        m.path.join(".")
    } else {
        "p1_module".to_string()
    };

    let cst_meta = collect_cst_metadata(source);
    let mut imports_set: BTreeSet<String> = BTreeSet::new();
    for u in &program.uses {
        if !u.path.is_empty() {
            imports_set.insert(u.path.join("."));
        }
    }

    // 1. Map `type` records, `unit` stateful aggregates, `type` enums, and `port` boundaries.
    let mut types: Vec<ExtractedType> = Vec::new();
    let mut unit_state_fields: Vec<(String, String)> = Vec::new();

    for rec in &program.records {
        let is_unit = cst_meta.unit_names.contains(&rec.name);
        let is_alias = cst_meta.type_aliases.contains_key(&rec.name);
        let kind = if is_unit {
            "unit"
        } else if is_alias {
            "alias"
        } else {
            "struct"
        };

        let fields_or_variants: Vec<(String, String)> = rec
            .fields
            .iter()
            .map(|f| {
                let ty_str = f.ty.to_gift_string();
                if is_unit {
                    unit_state_fields.push((format!("{}.{}", rec.name, f.name), ty_str.clone()));
                }
                (f.name.clone(), ty_str)
            })
            .collect();

        types.push(ExtractedType {
            name: rec.name.clone(),
            kind: kind.to_string(),
            fields_or_variants,
        });
    }

    for en in &program.enums {
        let variants = en
            .variants
            .iter()
            .map(|v| (v.clone(), "Unit".to_string()))
            .collect();
        types.push(ExtractedType {
            name: en.name.clone(),
            kind: "enum".to_string(),
            fields_or_variants: variants,
        });
    }

    let mut port_names: BTreeSet<String> = cst_meta.port_names.clone();
    let mut dependencies: BTreeMap<String, String> = BTreeMap::new();
    for eff in &program.effects {
        port_names.insert(eff.name.clone());
        imports_set.insert(format!("port.{}", eff.name));
        dependencies.insert(eff.name.clone(), "zone-c-port".to_string());

        let mut port_fields = Vec::new();
        for op in &eff.ops {
            let params_sig: Vec<String> = op
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, p.ty.to_gift_string()))
                .collect();
            let sig = format!(
                "({}) -> {}",
                params_sig.join(", "),
                op.ret_ty.to_gift_string()
            );
            port_fields.push((op.name.clone(), sig));
        }
        types.push(ExtractedType {
            name: eff.name.clone(),
            kind: "port".to_string(),
            fields_or_variants: port_fields,
        });
    }

    // 2. Map `fn`, `decide`, and top-level `bind` (`__const_*`) with EB-2 Zone A/B/C classification.
    let mut functions: Vec<ExtractedFn> = Vec::new();
    let mut synthesized_transitions: Vec<ExtractedTransition> = Vec::new();

    for f in &program.functions {
        let extracted = extract_p1_fn(f, &port_names, &cst_meta);
        if !f.name.starts_with("__const_") {
            let mut mutated = cst_meta
                .decide_mutations
                .get(&f.name)
                .cloned()
                .unwrap_or_default();
            if mutated.is_empty() {
                let mut assigns = BTreeSet::new();
                collect_block_assigns(&f.body, &mut assigns);
                mutated = assigns.into_iter().collect();
            }
            if cst_meta.decide_names.contains(&f.name)
                || !mutated.is_empty()
                || !extracted.effects.is_empty()
            {
                let guard = extract_first_guard(&f.body);
                synthesized_transitions.push(ExtractedTransition {
                    event: f.name.clone(),
                    params: extracted.params.clone(),
                    guard,
                    mutated_states: mutated,
                });
            }
        }
        functions.push(extracted);
    }

    // 3. Map `always` / `keep` / `never` invariants and explicit `design` blocks into `ExtractedDesign`.
    let mut designs: Vec<ExtractedDesign> = Vec::new();
    let mut collected_invariants: Vec<String> = Vec::new();

    for spec in &program.specs {
        let params_sig: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.ty.to_gift_string()))
            .collect();
        collected_invariants.push(format!("keep {}({})", spec.name, params_sig.join(", ")));
    }

    for d in &program.designs {
        let inv_kind = cst_meta.invariant_kinds.get(&d.name).copied();
        let inv_prefix = match inv_kind {
            Some(InvariantKind::Always) => "always",
            Some(InvariantKind::Keep) => "keep",
            Some(InvariantKind::Never) => "never",
            None => "spec",
        };

        let mut d_invariants: Vec<String> = Vec::new();
        for sp in &d.specs {
            let formatted = format_design_spec(inv_prefix, &d.name, sp);
            collected_invariants.push(formatted.clone());
            d_invariants.push(formatted);
        }

        if !d.states.is_empty() || !d.transitions.is_empty() {
            let states = d
                .states
                .iter()
                .map(|s| (s.name.clone(), s.ty.to_gift_string()))
                .collect();
            let transitions = d
                .transitions
                .iter()
                .map(|tr| ExtractedTransition {
                    event: tr.cmd_name.clone(),
                    params: vec![(tr.param_name.clone(), tr.param_ty.to_gift_string())],
                    guard: tr.guard.as_ref().map(format_expr_compact),
                    mutated_states: tr.updates.iter().map(|(lhs, _)| lhs.clone()).collect(),
                })
                .collect();
            designs.push(ExtractedDesign {
                name: d.name.clone(),
                states,
                transitions,
                invariants: d_invariants,
            });
        }
    }

    // Synthesize a unified module-level state machine from P-1 `unit` fields,
    // `decide`/`fn` transitions, and `always`/`keep`/`never` invariants when present.
    if designs.is_empty()
        && (!unit_state_fields.is_empty()
            || !synthesized_transitions.is_empty()
            || !collected_invariants.is_empty())
    {
        designs.push(ExtractedDesign {
            name: format!("{effective_mod}_machine"),
            states: unit_state_fields,
            transitions: synthesized_transitions,
            invariants: collected_invariants,
        });
    } else if !designs.is_empty() && !unit_state_fields.is_empty() {
        designs.push(ExtractedDesign {
            name: format!("{effective_mod}_units"),
            states: unit_state_fields,
            transitions: synthesized_transitions,
            invariants: collected_invariants,
        });
    }

    let module_path = format!("src/{}.gift", effective_mod.replace('.', "/"));
    let module = ExtractedModule {
        path: module_path,
        module_name: effective_mod.clone(),
        imports: imports_set.into_iter().collect(),
        types,
        designs,
        functions,
    };

    ExtractedProjectModel {
        project_name: effective_mod.clone(),
        modules: vec![module],
        workspace_members: vec![effective_mod],
        dependencies,
    }
}

fn extract_p1_fn(
    f: &FnDecl,
    port_names: &BTreeSet<String>,
    cst_meta: &P1CstMetadata,
) -> ExtractedFn {
    let params: Vec<(String, String)> = f
        .params
        .iter()
        .map(|p| (p.name.clone(), p.ty.to_gift_string()))
        .collect();
    let return_ty = f.ret_ty.to_gift_string();

    let mut stats = BodyMetrics::default();
    walk_block_metrics(&f.body, &mut stats);

    let mut effects_set: BTreeSet<String> = f.effects.clone();
    for call in &stats.calls {
        if port_names.contains(call) {
            effects_set.insert(call.clone());
        }
    }
    for eff in &stats.performed_effects {
        effects_set.insert(eff.clone());
    }
    let effects: Vec<String> = effects_set.iter().cloned().collect();

    let has_dynamic_heap = params.iter().any(|(_, ty)| type_uses_dynamic_heap(ty))
        || type_uses_dynamic_heap(&return_ty)
        || !effects.is_empty()
        || stats.uses_heap_literal;

    let uses_host_ffi = effects.iter().any(|e| is_zone_c_effect(e, port_names))
        || stats.calls.iter().any(|c| is_zone_c_effect(c, port_names))
        || is_zone_c_fn_name(&f.name);

    let eb2_zone = classify_eb2_zone(has_dynamic_heap, uses_host_ffi);
    let zone = eb2_zone_label(eb2_zone).to_string();

    let est_stack_bytes = estimate_stack_bytes(
        &params,
        stats.local_bindings,
        stats.branches,
        stats.loops,
        stats.calls.len(),
    );
    let est_fuel = estimate_fuel(
        stats.op_weight,
        stats.branches,
        stats.loops,
        stats.calls.len(),
        effects.len(),
        &zone,
    );

    let mut generics = f.type_params.clone();
    if cst_meta.decide_names.contains(&f.name) && generics.is_empty() {
        generics.push("decide".to_string());
    } else if f.name.starts_with("__const_") && generics.is_empty() {
        generics.push("bind".to_string());
    }

    ExtractedFn {
        name: f.name.clone(),
        generics,
        params,
        return_ty,
        effects,
        zone,
        calls: stats.calls.into_iter().collect(),
        branches: stats.branches,
        loops: stats.loops,
        est_stack_bytes,
        est_fuel,
    }
}

fn eb2_zone_label(zone: Eb2ExecutionZone) -> &'static str {
    match zone {
        Eb2ExecutionZone::ZoneACoreM0 => "ZoneA",
        Eb2ExecutionZone::ZoneBDistM2 => "ZoneB",
        Eb2ExecutionZone::ZoneCAppHost => "ZoneC",
    }
}

fn type_uses_dynamic_heap(ty: &str) -> bool {
    let t = ty.trim();
    t == "Str"
        || t == "String"
        || t.starts_with("List<")
        || t.starts_with("Vec<")
        || t.starts_with("Map<")
        || t.starts_with("BTreeMap<")
        || t.starts_with("Set<")
        || t.starts_with("BTreeSet<")
        || t.starts_with('[')
}

fn is_zone_c_effect(name: &str, port_names: &BTreeSet<String>) -> bool {
    if port_names.contains(name) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.contains("host")
        || lower.contains("ffi")
        || lower.contains("unsafe")
        || lower.contains("extern")
        || lower.contains("zonec")
        || lower.contains("hsm")
        || lower.contains("hardware")
        || lower.contains("syscall")
        || lower.contains("tcp")
        || lower.contains("udp")
        || lower.contains("http")
        || lower.contains("fs")
}

fn is_zone_c_fn_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("ffi_") || lower.contains("host_adapter") || lower.contains("zone_c_")
}

#[derive(Debug, Default)]
struct BodyMetrics {
    calls: BTreeSet<String>,
    performed_effects: BTreeSet<String>,
    branches: usize,
    loops: usize,
    local_bindings: usize,
    op_weight: u64,
    uses_heap_literal: bool,
}

fn walk_block_metrics(block: &Block, stats: &mut BodyMetrics) {
    for stmt in &block.stmts {
        stats.op_weight = stats.op_weight.saturating_add(1);
        match stmt {
            Stmt::Let { value, .. } | Stmt::Var { value, .. } => {
                stats.local_bindings = stats.local_bindings.saturating_add(1);
                walk_expr_metrics(value, stats);
            }
            Stmt::Assign { value, .. } => {
                walk_expr_metrics(value, stats);
            }
            Stmt::For {
                start, end, body, ..
            } => {
                stats.loops = stats.loops.saturating_add(1);
                walk_expr_metrics(start, stats);
                walk_expr_metrics(end, stats);
                walk_block_metrics(body, stats);
            }
            Stmt::Return { value, .. } => {
                walk_expr_metrics(value, stats);
            }
            Stmt::Expr { expr, .. } => {
                walk_expr_metrics(expr, stats);
            }
        }
    }
    if let Some(tail) = &block.tail {
        walk_expr_metrics(tail, stats);
    }
}

fn walk_expr_metrics(expr: &Expr, stats: &mut BodyMetrics) {
    stats.op_weight = stats.op_weight.saturating_add(1);
    match expr {
        Expr::StrLit(_) => {
            stats.uses_heap_literal = true;
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            walk_expr_metrics(inner, stats);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            walk_expr_metrics(lhs, stats);
            walk_expr_metrics(rhs, stats);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            stats.branches = stats.branches.saturating_add(1);
            walk_expr_metrics(cond, stats);
            walk_expr_metrics(then_expr, stats);
            walk_expr_metrics(else_expr, stats);
        }
        Expr::Call { name, args } => {
            stats.calls.insert(name.clone());
            for a in args {
                walk_expr_metrics(a, stats);
            }
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            stats.performed_effects.insert(effect_name.clone());
            stats.calls.insert(format!("{effect_name}.{op}"));
            for a in args {
                walk_expr_metrics(a, stats);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, v) in fields {
                walk_expr_metrics(v, stats);
            }
        }
        Expr::FieldAccess { target, .. } => {
            walk_expr_metrics(target, stats);
        }
        Expr::Match { scrutinee, arms } => {
            stats.branches = stats.branches.saturating_add(arms.len().max(1));
            walk_expr_metrics(scrutinee, stats);
            for arm in arms {
                walk_expr_metrics(&arm.body, stats);
            }
        }
        Expr::Block(b) => {
            walk_block_metrics(b, stats);
        }
    }
}

fn collect_block_assigns(block: &Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Assign { name, .. } => {
                out.insert(name.clone());
            }
            Stmt::For { body, .. } => collect_block_assigns(body, out),
            Stmt::Expr {
                expr: Expr::Block(b),
                ..
            } => collect_block_assigns(b, out),
            _ => {}
        }
    }
}

fn extract_first_guard(block: &Block) -> Option<String> {
    for stmt in &block.stmts {
        if let Stmt::Expr {
            expr: Expr::If { cond, .. },
            ..
        } = stmt
        {
            return Some(format_expr_compact(cond));
        }
    }
    if let Some(tail) = &block.tail
        && let Expr::If { cond, .. } = tail.as_ref()
    {
        return Some(format_expr_compact(cond));
    }
    None
}

fn format_design_spec(prefix: &str, name: &str, spec: &DesignSpecItem) -> String {
    match spec {
        DesignSpecItem::Must(e) => format!("{prefix} {name}: {}", format_expr_compact(e)),
        DesignSpecItem::ConservesSingle(field) => format!("keep {name}: conserves {field}"),
        DesignSpecItem::ConservesPair(a, b) => format!("keep {name}: conserves {a} + {b}"),
    }
}

fn format_expr_compact(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit { raw, .. } => raw.clone(),
        Expr::DurationLit { raw, .. } => raw.clone(),
        Expr::BoolLit(b) => b.to_string(),
        Expr::StrLit(s) => format!("\"{s}\""),
        Expr::Var(v) => v.clone(),
        Expr::UnaryNeg(e) => format!("-{}", format_expr_compact(e)),
        Expr::UnaryNot(e) => format!("!{}", format_expr_compact(e)),
        Expr::BinOp { op, lhs, rhs } => {
            let sym = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
                BinOp::CheckedDiv => "/",
                BinOp::CheckedMod => "%",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!(
                "{} {} {}",
                format_expr_compact(lhs),
                sym,
                format_expr_compact(rhs)
            )
        }
        Expr::Call { name, .. } => format!("{name}(..)"),
        Expr::Perform {
            effect_name, op, ..
        } => format!("{effect_name}.{op}(..)"),
        Expr::FieldAccess { target, field } => {
            format!("{}.{field}", format_expr_compact(target))
        }
        Expr::EnumVariant { enum_name, variant } => format!("{enum_name}.{variant}"),
        Expr::RecordLit { type_name, .. } => format!("{type_name}{{..}}"),
        Expr::If { cond, .. } => format!("when {}", format_expr_compact(cond)),
        Expr::Match { scrutinee, .. } => format!("match {}", format_expr_compact(scrutinee)),
        Expr::Block(_) => "{..}".to_string(),
    }
}

fn estimate_type_bytes(ty: &str) -> u64 {
    let trimmed = ty.trim();
    match trimmed {
        "()" | "Unit" => 0,
        "Bool" | "bool" | "Int" | "i64" | "u64" | "Duration" => 8,
        "i128" | "u128" | "Decimal" => 16,
        _ if type_uses_dynamic_heap(trimmed) => 24,
        _ => 16,
    }
}

fn estimate_stack_bytes(
    params: &[(String, String)],
    local_bindings: usize,
    branches: usize,
    loops: usize,
    call_count: usize,
) -> u64 {
    let base_frame = 32u64;
    let param_bytes: u64 = params.iter().map(|(_, ty)| estimate_type_bytes(ty)).sum();
    let local_bytes = (local_bindings as u64).saturating_mul(16);
    let control_bytes = (branches as u64)
        .saturating_mul(8)
        .saturating_add((loops as u64).saturating_mul(16));
    let spill_bytes = (call_count as u64).saturating_mul(8);

    let raw = base_frame
        .saturating_add(param_bytes)
        .saturating_add(local_bytes)
        .saturating_add(control_bytes)
        .saturating_add(spill_bytes);
    (raw + 7) & !7
}

fn estimate_fuel(
    op_weight: u64,
    branches: usize,
    loops: usize,
    call_count: usize,
    effect_count: usize,
    zone: &str,
) -> u64 {
    let base = 10u64;
    let branch_fuel = (branches as u64).saturating_mul(5);
    let loop_fuel = (loops as u64).saturating_mul(50);
    let call_fuel = (call_count as u64).saturating_mul(15);
    let effect_fuel = (effect_count as u64).saturating_mul(20);
    let zone_fuel = if zone == "ZoneC" { 50u64 } else { 0u64 };

    base.saturating_add(op_weight)
        .saturating_add(branch_fuel)
        .saturating_add(loop_fuel)
        .saturating_add(call_fuel)
        .saturating_add(effect_fuel)
        .saturating_add(zone_fuel)
}

// ============================================================================
// Public Entry Point 2: P-1 Source -> Full Engineering Atlas & JSON Index
// ============================================================================

/// One-shot pipeline from P-1 22-keyword source text to:
///
///   Canonical P-1 surface validation, CST parsing, and direct `Program` lowering
///
///   Zero-drift [`ProjectModel`] extraction
///
///   Direct P-1 core engineering projections (C4, State Machine, Sequence, ER, Trust Boundary, Saga)
///
///   Complete 24-diagram repository engine projection across all 6 engineering axes
///
///   Self-contained interactive HTML5 Engineering Atlas + deterministic JSON index.
pub fn project_p1_source_to_engineering_atlas(
    module_name: &str,
    source: &str,
) -> Result<P1EngineeringAtlasBundle, Vec<String>> {
    let frontend = P1CanonicalFrontend::new();
    frontend.validate_surface(source)?;
    let cst = frontend.parse_p1_cst(source)?;
    let program = lower_cst_to_program(&cst)?;

    let effective_mod = if module_name.trim().is_empty() {
        "p1_module"
    } else {
        module_name.trim()
    };

    let project_model = extract_project_model_from_p1(effective_mod, &program, source);
    let zone_summary = summarize_p1_zones(&project_model);

    // 1. Direct P-1 IR projections (6 core views directly from ExtractedProjectModel)
    let p1_core_cards = vec![
        build_p1_c4_architecture_card(&project_model, &zone_summary),
        build_p1_state_machine_card(&project_model),
        build_p1_sequence_card(&project_model),
        build_p1_er_domain_card(&project_model),
        build_p1_trust_boundary_card(&project_model, &zone_summary),
        build_p1_saga_compensation_card(&project_model),
    ];

    // 2. Project all 24 standard engineering diagrams via `graph_projector` using a
    //    deterministic, zero-drift normalized surface derived directly from `project_model`.
    let normalized_surface = render_model_to_v1_projection_source(&project_model);
    let mut gift_files = BTreeMap::new();
    let rel_path = project_model
        .modules
        .first()
        .map(|m| m.path.clone())
        .unwrap_or_else(|| format!("src/{effective_mod}.gift"));
    gift_files.insert(rel_path, normalized_surface);

    let standard_24 = project_all_engineering_graphs(effective_mod, &gift_files, None);

    // 3. Combine cards and compose unified HTML5 Atlas + deterministic JSON Index.
    let mut cards = Vec::with_capacity(p1_core_cards.len() + standard_24.cards.len());
    cards.extend(p1_core_cards.iter().cloned());
    cards.extend(standard_24.cards.iter().cloned());

    let mut diagrams = Vec::with_capacity(p1_core_cards.len() + standard_24.bundle.diagrams.len());
    for card in &p1_core_cards {
        diagrams.push(EngineeringDiagram {
            id: card.id.clone(),
            title: card.title.clone(),
            nodes: vec![GraphNode {
                id: card.id.clone(),
                label: card.title.clone(),
                group: card.category.clone(),
            }],
            edges: Vec::new(),
        });
    }
    diagrams.extend(standard_24.bundle.diagrams.iter().cloned());

    let graph_bundle = EngineeringGraphBundle {
        project_name: effective_mod.to_string(),
        files_scanned: 1,
        diagrams,
    };

    let html_atlas = compose_master_html_atlas(effective_mod, 1, &cards);
    let json_index = compose_master_json_index(effective_mod, 1, &cards);

    Ok(P1EngineeringAtlasBundle {
        module_name: effective_mod.to_string(),
        program,
        project_model,
        zone_summary,
        p1_core_cards,
        standard_24,
        cards,
        graph_bundle,
        html_atlas,
        json_index,
    })
}

fn summarize_p1_zones(model: &ProjectModel) -> P1ZoneSummary {
    let mut zone_a = BTreeSet::new();
    let mut zone_b = BTreeSet::new();
    let mut zone_c = BTreeSet::new();

    for m in &model.modules {
        for ty in &m.types {
            if ty.kind == "port" {
                zone_c.insert(format!("port {}", ty.name));
            } else {
                zone_a.insert(format!("{} {}", ty.kind, ty.name));
            }
        }
        for d in &m.designs {
            zone_a.insert(format!("machine {}", d.name));
        }
        for f in &m.functions {
            let label = if let Some(rest) = f.name.strip_prefix("__const_") {
                format!("bind {rest}")
            } else {
                format!("fn {}", f.name)
            };
            match f.zone.as_str() {
                "ZoneC" => {
                    zone_c.insert(label);
                }
                "ZoneB" => {
                    zone_b.insert(label);
                }
                _ => {
                    zone_a.insert(label);
                }
            }
        }
    }

    P1ZoneSummary {
        zone_a_items: zone_a.into_iter().collect(),
        zone_b_items: zone_b.into_iter().collect(),
        zone_c_items: zone_c.into_iter().collect(),
    }
}

// ============================================================================
// Zero-Drift Normalized Projection Surface for the 24-Diagram Engine
// ============================================================================

/// Synthesizes a deterministic Gift v1 projection surface directly from `ProjectModel`
/// so all 24 existing diagram generators in `graph_projector` reflect every P-1 `type`,
/// `unit`, `fn`, `port`, `bind`, `always`/`keep`/`never`, and Zone A/B/C boundary with zero drift.
fn render_model_to_v1_projection_source(model: &ProjectModel) -> String {
    let mut out = String::with_capacity(BUF_CAP_2K);
    let Some(m) = model.modules.first() else {
        let _ = writeln!(out, "module {};", model.project_name);
        return out;
    };

    let _ = writeln!(out, "module {};", m.module_name);
    for imp in &m.imports {
        let _ = writeln!(out, "use {imp};");
    }
    let _ = writeln!(out);

    for ty in &m.types {
        match ty.kind.as_str() {
            "enum" => {
                let variants: Vec<&str> = ty
                    .fields_or_variants
                    .iter()
                    .map(|(v, _)| v.as_str())
                    .collect();
                let _ = writeln!(out, "type {} = {};", ty.name, variants.join(" | "));
            }
            "port" => {
                let _ = writeln!(out, "effect {} {{", ty.name);
                for (op_name, sig) in &ty.fields_or_variants {
                    let _ = writeln!(out, "    fn {op_name}{sig};");
                }
                let _ = writeln!(out, "}}");
            }
            "alias" => {
                let target = ty
                    .fields_or_variants
                    .first()
                    .map(|(_, t)| t.as_str())
                    .unwrap_or("Int");
                let _ = writeln!(out, "type {} = {target};", ty.name);
            }
            _ => {
                let fields: Vec<String> = ty
                    .fields_or_variants
                    .iter()
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect();
                let _ = writeln!(out, "type {} = {{ {} }};", ty.name, fields.join(", "));
            }
        }
    }

    for d in &m.designs {
        let _ = writeln!(out, "design {} {{", d.name);
        for (sname, sty) in &d.states {
            let clean = sname.replace('.', "_");
            let _ = writeln!(out, "    state {clean}: {sty};");
        }
        for tr in &d.transitions {
            let params: Vec<String> = tr.params.iter().map(|(k, v)| format!("{k}: {v}")).collect();
            let guard_clause = tr
                .guard
                .as_ref()
                .map(|g| format!(" when {g}"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "    on {}({}){} {{",
                tr.event,
                params.join(", "),
                guard_clause
            );
            for st in &tr.mutated_states {
                let clean = st
                    .split_whitespace()
                    .next()
                    .unwrap_or("state")
                    .replace('.', "_");
                let _ = writeln!(out, "        {clean} = {clean};");
            }
            let _ = writeln!(out, "    }}");
        }
        for inv in &d.invariants {
            let _ = writeln!(out, "    spec must {inv};");
        }
        let _ = writeln!(out, "}}");
    }

    for f in &m.functions {
        let params: Vec<String> = f.params.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        let eff_clause = if f.effects.is_empty() {
            if f.zone == "ZoneC" {
                " with HostAdapter".to_string()
            } else {
                String::new()
            }
        } else {
            format!(" with {}", f.effects.join(", "))
        };
        let _ = writeln!(
            out,
            "fn {}({}) -> {}{} {{",
            f.name,
            params.join(", "),
            f.return_ty,
            eff_clause
        );
        for call in &f.calls {
            let _ = writeln!(out, "    {call}();");
        }
        let _ = writeln!(out, "    return 0;");
        let _ = writeln!(out, "}}");
    }

    out
}

// ============================================================================
// Direct P-1 Core Engineering Diagram Builders (6 Native IR Views)
// ============================================================================

fn build_p1_c4_architecture_card(model: &ProjectModel, zones: &P1ZoneSummary) -> AtlasDiagramCard {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let proj = &model.project_name;

    nodes.push(SvgNode {
        id: "actor_client".to_string(),
        label: "Caller / Client".to_string(),
        sublabel: "External Request".to_string(),
        group: "actor".to_string(),
    });
    nodes.push(SvgNode {
        id: "zone_a_core".to_string(),
        label: format!("{proj} :: Zone A (core_m0)"),
        sublabel: format!("{} pure items", zones.zone_a_items.len()),
        group: "core".to_string(),
    });
    nodes.push(SvgNode {
        id: "zone_b_dist".to_string(),
        label: format!("{proj} :: Zone B (dist_m2)"),
        sublabel: format!("{} effectful items", zones.zone_b_items.len()),
        group: "saga".to_string(),
    });
    nodes.push(SvgNode {
        id: "zone_c_host".to_string(),
        label: format!("{proj} :: Zone C (app_host)"),
        sublabel: format!("{} port/FFI boundaries", zones.zone_c_items.len()),
        group: "effect".to_string(),
    });

    edges.push(SvgEdge {
        from: "actor_client".to_string(),
        to: "zone_b_dist".to_string(),
        label: "invokes".to_string(),
        dashed: false,
    });
    edges.push(SvgEdge {
        from: "zone_b_dist".to_string(),
        to: "zone_a_core".to_string(),
        label: "pure core call".to_string(),
        dashed: false,
    });
    edges.push(SvgEdge {
        from: "zone_c_host".to_string(),
        to: "zone_b_dist".to_string(),
        label: "inward EB-2 adapter".to_string(),
        dashed: true,
    });

    if let Some(m) = model.modules.first() {
        for ty in &m.types {
            if ty.kind == "port" {
                let pid = sanitize_id(&format!("port_{}", ty.name));
                nodes.push(SvgNode {
                    id: pid.clone(),
                    label: format!("port {}", ty.name),
                    sublabel: "Zone C Capability".to_string(),
                    group: "effect".to_string(),
                });
                edges.push(SvgEdge {
                    from: "zone_c_host".to_string(),
                    to: pid,
                    label: "hosts".to_string(),
                    dashed: false,
                });
            }
        }
    }

    let title = format!("P-1 C4 Architecture — {proj}");
    let svg = render_layered_svg(&title, &nodes, &edges);
    let mermaid = render_mermaid_flowchart(&nodes, &edges);
    let dot = render_dot_digraph("p1_c4_architecture", &nodes, &edges);
    let dsl = format!(
        "workspace \"{proj}\" {{\n  model {{\n    user = person \"Caller\"\n    sys = softwareSystem \"{proj}\" {{\n      zoneA = container \"Zone A core_m0\" \"Pure P-1 Kernel\"\n      zoneB = container \"Zone B dist_m2\" \"Effectful Orchestration\"\n      zoneC = container \"Zone C app_host\" \"Host/Port Boundary\"\n    }}\n    user -> zoneB \"Invokes\"\n    zoneB -> zoneA \"Calls pure kernel\"\n    zoneC -> zoneB \"Inward adapter\"\n  }}\n}}"
    );

    AtlasDiagramCard {
        id: "p1_c4_architecture".to_string(),
        category: "0. P-1 Direct IR Projections".to_string(),
        title,
        purpose:
            "Direct P-1 C4 container topology partitioned by EB-2 Zone A/B/C and port boundaries."
                .to_string(),
        node_count: nodes.len(),
        edge_count: edges.len(),
        svg,
        mermaid,
        dot,
        extra_format_name: "Structurizr C4 DSL".to_string(),
        extra_format_body: dsl,
    }
}

fn build_p1_state_machine_card(model: &ProjectModel) -> AtlasDiagramCard {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let proj = &model.project_name;

    nodes.push(SvgNode {
        id: "sm_init".to_string(),
        label: "Init State".to_string(),
        sublabel: "Verified Entry".to_string(),
        group: "entry".to_string(),
    });

    if let Some(m) = model.modules.first() {
        for d in &m.designs {
            let did = sanitize_id(&format!("sm_{}", d.name));
            nodes.push(SvgNode {
                id: did.clone(),
                label: d.name.clone(),
                sublabel: format!("{} states / {} invs", d.states.len(), d.invariants.len()),
                group: "state".to_string(),
            });
            edges.push(SvgEdge {
                from: "sm_init".to_string(),
                to: did.clone(),
                label: "init".to_string(),
                dashed: false,
            });

            for (idx, tr) in d.transitions.iter().enumerate() {
                let tid = sanitize_id(&format!("tr_{}_{}", d.name, idx));
                let sub = tr
                    .guard
                    .clone()
                    .unwrap_or_else(|| "total transition".to_string());
                nodes.push(SvgNode {
                    id: tid.clone(),
                    label: format!("on {}", tr.event),
                    sublabel: sub,
                    group: "fsm".to_string(),
                });
                edges.push(SvgEdge {
                    from: did.clone(),
                    to: tid.clone(),
                    label: tr.event.clone(),
                    dashed: false,
                });
                edges.push(SvgEdge {
                    from: tid,
                    to: did.clone(),
                    label: "commit".to_string(),
                    dashed: true,
                });
            }

            for (idx, inv) in d.invariants.iter().enumerate() {
                let iid = sanitize_id(&format!("inv_{}_{}", d.name, idx));
                nodes.push(SvgNode {
                    id: iid.clone(),
                    label: truncate_short(inv, 36),
                    sublabel: "P-1 Invariant".to_string(),
                    group: "verify".to_string(),
                });
                edges.push(SvgEdge {
                    from: did.clone(),
                    to: iid,
                    label: "enforces".to_string(),
                    dashed: true,
                });
            }
        }
    }

    if nodes.len() == 1 {
        nodes.push(SvgNode {
            id: "sm_pure".to_string(),
            label: format!("{proj} Pure Kernel"),
            sublabel: "Stateless Zone A".to_string(),
            group: "core".to_string(),
        });
        edges.push(SvgEdge {
            from: "sm_init".to_string(),
            to: "sm_pure".to_string(),
            label: "pure step".to_string(),
            dashed: false,
        });
    }

    let title = format!("P-1 State Machine & Invariants — {proj}");
    let svg = render_layered_svg(&title, &nodes, &edges);
    let mermaid = render_mermaid_flowchart(&nodes, &edges);
    let dot = render_dot_digraph("p1_state_machine", &nodes, &edges);

    AtlasDiagramCard {
        id: "p1_state_machine".to_string(),
        category: "0. P-1 Direct IR Projections".to_string(),
        title,
        purpose:
            "Direct P-1 unit state transitions paired with always/keep/never safety invariants."
                .to_string(),
        node_count: nodes.len(),
        edge_count: edges.len(),
        svg,
        mermaid,
        dot: dot.clone(),
        extra_format_name: "Graphviz DOT".to_string(),
        extra_format_body: dot,
    }
}

fn build_p1_sequence_card(model: &ProjectModel) -> AtlasDiagramCard {
    let proj = &model.project_name;
    let mut actors: Vec<String> = vec!["Caller".to_string(), format!("{proj}::Kernel")];
    let mut msgs: Vec<(String, String, String, bool)> = Vec::new();
    let mut seen_actors: BTreeSet<String> = actors.iter().cloned().collect();

    if let Some(m) = model.modules.first() {
        for ty in &m.types {
            if ty.kind == "port" && seen_actors.insert(ty.name.clone()) {
                actors.push(ty.name.clone());
            }
        }
        for f in &m.functions {
            if f.name.starts_with("__const_") {
                continue;
            }
            let kernel = format!("{proj}::Kernel");
            msgs.push((
                "Caller".to_string(),
                kernel.clone(),
                format!("{}() [{}]", f.name, f.zone),
                false,
            ));
            for eff in &f.effects {
                if seen_actors.insert(eff.clone()) {
                    actors.push(eff.clone());
                }
                msgs.push((kernel.clone(), eff.clone(), format!("port! {eff}"), false));
                msgs.push((eff.clone(), kernel.clone(), "ok / ack".to_string(), true));
            }
            msgs.push((
                kernel,
                "Caller".to_string(),
                format!("-> {}", f.return_ty),
                true,
            ));
        }
    }

    if msgs.is_empty() {
        let kernel = format!("{proj}::Kernel");
        msgs.push((
            "Caller".to_string(),
            kernel.clone(),
            "eval()".to_string(),
            false,
        ));
        msgs.push((kernel, "Caller".to_string(), "-> Unit".to_string(), true));
    }

    let title = format!("P-1 Execution Sequence — {proj}");
    let svg = render_sequence_svg(&title, &actors, &msgs);

    let mut mermaid = String::from("sequenceDiagram\n");
    for a in &actors {
        let _ = writeln!(mermaid, "    participant {}", sanitize_id(a));
    }
    for (from, to, label, ret) in &msgs {
        let arrow = if *ret { "-->>" } else { "->>" };
        let _ = writeln!(
            mermaid,
            "    {}{}{}: {}",
            sanitize_id(from),
            arrow,
            sanitize_id(to),
            label
        );
    }

    let dot_nodes: Vec<SvgNode> = actors
        .iter()
        .map(|a| SvgNode {
            id: sanitize_id(a),
            label: a.clone(),
            sublabel: "participant".to_string(),
            group: "actor".to_string(),
        })
        .collect();
    let dot_edges: Vec<SvgEdge> = msgs
        .iter()
        .map(|(f, t, l, r)| SvgEdge {
            from: sanitize_id(f),
            to: sanitize_id(t),
            label: l.clone(),
            dashed: *r,
        })
        .collect();
    let dot = render_dot_digraph("p1_sequence_flow", &dot_nodes, &dot_edges);

    AtlasDiagramCard {
        id: "p1_sequence_flow".to_string(),
        category: "0. P-1 Direct IR Projections".to_string(),
        title,
        purpose:
            "Direct P-1 call and port-effect interaction sequence across Caller, Kernel, and Ports."
                .to_string(),
        node_count: actors.len(),
        edge_count: msgs.len(),
        svg,
        mermaid: mermaid.clone(),
        dot,
        extra_format_name: "Mermaid Sequence".to_string(),
        extra_format_body: mermaid,
    }
}

fn build_p1_er_domain_card(model: &ProjectModel) -> AtlasDiagramCard {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let proj = &model.project_name;
    let mut declared_names = BTreeSet::new();

    if let Some(m) = model.modules.first() {
        for ty in &m.types {
            declared_names.insert(ty.name.clone());
        }
        for ty in &m.types {
            let group = match ty.kind.as_str() {
                "unit" => "db",
                "enum" => "verify",
                "port" => "effect",
                _ => "core",
            };
            nodes.push(SvgNode {
                id: sanitize_id(&format!("er_{}", ty.name)),
                label: format!("{} ({})", ty.name, ty.kind),
                sublabel: format!("{} members", ty.fields_or_variants.len()),
                group: group.to_string(),
            });
            for (fname, fty) in &ty.fields_or_variants {
                for target in &declared_names {
                    if target != &ty.name && fty.contains(target.as_str()) {
                        edges.push(SvgEdge {
                            from: sanitize_id(&format!("er_{}", ty.name)),
                            to: sanitize_id(&format!("er_{target}")),
                            label: fname.clone(),
                            dashed: false,
                        });
                    }
                }
            }
        }
    }

    if nodes.is_empty() {
        nodes.push(SvgNode {
            id: "er_empty".to_string(),
            label: format!("{proj} Schema"),
            sublabel: "Primitive types only".to_string(),
            group: "default".to_string(),
        });
    }

    let title = format!("P-1 Entity-Relationship Schema — {proj}");
    let svg = render_layered_svg(&title, &nodes, &edges);

    let mut mermaid = String::from("erDiagram\n");
    if let Some(m) = model.modules.first() {
        for ty in &m.types {
            let _ = writeln!(mermaid, "    {} {{", sanitize_id(&ty.name));
            for (fname, fty) in &ty.fields_or_variants {
                let _ = writeln!(
                    mermaid,
                    "        {} {}",
                    sanitize_id(fty),
                    sanitize_id(fname)
                );
            }
            let _ = writeln!(mermaid, "    }}");
        }
    }
    let dot = render_dot_digraph("p1_er_domain", &nodes, &edges);

    AtlasDiagramCard {
        id: "p1_er_domain".to_string(),
        category: "0. P-1 Direct IR Projections".to_string(),
        title,
        purpose:
            "Direct P-1 Entity-Relationship schema covering type records, enums, units, and ports."
                .to_string(),
        node_count: nodes.len(),
        edge_count: edges.len(),
        svg,
        mermaid: mermaid.clone(),
        dot,
        extra_format_name: "Mermaid ERD".to_string(),
        extra_format_body: mermaid,
    }
}

fn build_p1_trust_boundary_card(model: &ProjectModel, zones: &P1ZoneSummary) -> AtlasDiagramCard {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let proj = &model.project_name;

    nodes.push(SvgNode {
        id: "tb_zone_a".to_string(),
        label: "Zone A :: core_m0".to_string(),
        sublabel: "Pure / Zero-Heap / Zero-FFI".to_string(),
        group: "verify".to_string(),
    });
    nodes.push(SvgNode {
        id: "tb_zone_b".to_string(),
        label: "Zone B :: dist_m2".to_string(),
        sublabel: "Managed Heap / Effects".to_string(),
        group: "saga".to_string(),
    });
    nodes.push(SvgNode {
        id: "tb_zone_c".to_string(),
        label: "Zone C :: app_host".to_string(),
        sublabel: "Host FFI / Port Isolation".to_string(),
        group: "error".to_string(),
    });

    edges.push(SvgEdge {
        from: "tb_zone_c".to_string(),
        to: "tb_zone_b".to_string(),
        label: "allowed inward".to_string(),
        dashed: false,
    });
    edges.push(SvgEdge {
        from: "tb_zone_b".to_string(),
        to: "tb_zone_a".to_string(),
        label: "allowed inward".to_string(),
        dashed: false,
    });

    for (idx, item) in zones.zone_a_items.iter().take(6).enumerate() {
        let id = format!("za_{idx}");
        nodes.push(SvgNode {
            id: id.clone(),
            label: item.clone(),
            sublabel: "ZoneA".to_string(),
            group: "core".to_string(),
        });
        edges.push(SvgEdge {
            from: "tb_zone_a".to_string(),
            to: id,
            label: "owns".to_string(),
            dashed: true,
        });
    }
    for (idx, item) in zones.zone_b_items.iter().take(6).enumerate() {
        let id = format!("zb_{idx}");
        nodes.push(SvgNode {
            id: id.clone(),
            label: item.clone(),
            sublabel: "ZoneB".to_string(),
            group: "saga".to_string(),
        });
        edges.push(SvgEdge {
            from: "tb_zone_b".to_string(),
            to: id,
            label: "owns".to_string(),
            dashed: true,
        });
    }
    for (idx, item) in zones.zone_c_items.iter().take(6).enumerate() {
        let id = format!("zc_{idx}");
        nodes.push(SvgNode {
            id: id.clone(),
            label: item.clone(),
            sublabel: "ZoneC".to_string(),
            group: "error".to_string(),
        });
        edges.push(SvgEdge {
            from: "tb_zone_c".to_string(),
            to: id,
            label: "isolates".to_string(),
            dashed: true,
        });
    }

    let title = format!("P-1 EB-2 Trust Boundary (Zone A/B/C) — {proj}");
    let svg = render_layered_svg(&title, &nodes, &edges);
    let mermaid = render_mermaid_flowchart(&nodes, &edges);
    let dot = render_dot_digraph("p1_trust_boundary", &nodes, &edges);

    AtlasDiagramCard {
        id: "p1_trust_boundary".to_string(),
        category: "0. P-1 Direct IR Projections".to_string(),
        title,
        purpose: "ADR-073 EB-2 strict inward trust boundary enforcing Zone C -> Zone B -> Zone A isolation.".to_string(),
        node_count: nodes.len(),
        edge_count: edges.len(),
        svg,
        mermaid,
        dot: dot.clone(),
        extra_format_name: "EB-2 Policy DOT".to_string(),
        extra_format_body: dot,
    }
}

fn build_p1_saga_compensation_card(model: &ProjectModel) -> AtlasDiagramCard {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let proj = &model.project_name;

    nodes.push(SvgNode {
        id: "saga_start".to_string(),
        label: format!("{proj} Saga Entry"),
        sublabel: "4-Way Outcome Gate".to_string(),
        group: "entry".to_string(),
    });
    nodes.push(SvgNode {
        id: "outcome_ok".to_string(),
        label: "Ok (Commit)".to_string(),
        sublabel: "Invariants Preserved".to_string(),
        group: "db".to_string(),
    });
    nodes.push(SvgNode {
        id: "outcome_fail".to_string(),
        label: "Fail (Compensate)".to_string(),
        sublabel: "Reverse Idempotent".to_string(),
        group: "error".to_string(),
    });
    nodes.push(SvgNode {
        id: "outcome_cancel".to_string(),
        label: "Cancel (Drain)".to_string(),
        sublabel: "Within Deadline".to_string(),
        group: "saga".to_string(),
    });
    nodes.push(SvgNode {
        id: "outcome_halt".to_string(),
        label: "Halt (Never)".to_string(),
        sublabel: "Check Guard Fail".to_string(),
        group: "error".to_string(),
    });

    let mut last_step = "saga_start".to_string();
    if let Some(m) = model.modules.first() {
        for (idx, f) in m
            .functions
            .iter()
            .filter(|f| !f.name.starts_with("__const_"))
            .enumerate()
        {
            let sid = sanitize_id(&format!("step_{}_{}", idx, f.name));
            nodes.push(SvgNode {
                id: sid.clone(),
                label: f.name.clone(),
                sublabel: format!("{} / fuel {}", f.zone, f.est_fuel),
                group: if f.zone == "ZoneC" { "effect" } else { "core" }.to_string(),
            });
            edges.push(SvgEdge {
                from: last_step.clone(),
                to: sid.clone(),
                label: "forward".to_string(),
                dashed: false,
            });
            edges.push(SvgEdge {
                from: sid.clone(),
                to: "outcome_fail".to_string(),
                label: "compensate".to_string(),
                dashed: true,
            });
            last_step = sid;
        }
    }

    edges.push(SvgEdge {
        from: last_step.clone(),
        to: "outcome_ok".to_string(),
        label: "Ok".to_string(),
        dashed: false,
    });
    edges.push(SvgEdge {
        from: last_step.clone(),
        to: "outcome_cancel".to_string(),
        label: "Cancel".to_string(),
        dashed: true,
    });
    edges.push(SvgEdge {
        from: last_step,
        to: "outcome_halt".to_string(),
        label: "Halt".to_string(),
        dashed: true,
    });

    let title = format!("P-1 Saga 4-Way Compensation Flow — {proj}");
    let svg = render_layered_svg(&title, &nodes, &edges);
    let mermaid = render_mermaid_flowchart(&nodes, &edges);
    let dot = render_dot_digraph("p1_saga_compensation", &nodes, &edges);

    AtlasDiagramCard {
        id: "p1_saga_compensation".to_string(),
        category: "0. P-1 Direct IR Projections".to_string(),
        title,
        purpose:
            "Direct P-1 4-way outcome recovery (Ok/Fail/Cancel/Halt) and reverse compensation flow."
                .to_string(),
        node_count: nodes.len(),
        edge_count: edges.len(),
        svg,
        mermaid,
        dot: dot.clone(),
        extra_format_name: "Saga DOT".to_string(),
        extra_format_body: dot,
    }
}

// ============================================================================
// Deterministic Formatting Helpers
// ============================================================================

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out.insert(0, 'n');
    }
    out
}

fn truncate_short(raw: &str, max_chars: usize) -> String {
    let mut chars = raw.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}..")
    } else {
        collected
    }
}

fn render_mermaid_flowchart(nodes: &[SvgNode], edges: &[SvgEdge]) -> String {
    let mut out = String::from("flowchart TD\n");
    for n in nodes {
        let label = n.label.replace('"', "'");
        let _ = writeln!(out, "    {}[\"{}\"]", n.id, label);
    }
    for e in edges {
        let arrow = if e.dashed { "-.->" } else { "-->" };
        let label = e.label.replace('"', "'");
        if label.is_empty() {
            let _ = writeln!(out, "    {} {arrow} {}", e.from, e.to);
        } else {
            let _ = writeln!(out, "    {} {arrow}|\"{}\"| {}", e.from, label, e.to);
        }
    }
    out
}

fn render_dot_digraph(name: &str, nodes: &[SvgNode], edges: &[SvgEdge]) -> String {
    let mut out = format!("digraph {} {{\n    rankdir=TB;\n", sanitize_id(name));
    for n in nodes {
        let label = n.label.replace('"', "'");
        let _ = writeln!(out, "    {} [label=\"{}\"];", n.id, label);
    }
    for e in edges {
        let label = e.label.replace('"', "'");
        let style = if e.dashed { ", style=dashed" } else { "" };
        let _ = writeln!(
            out,
            "    {} -> {} [label=\"{}\"{style}];",
            e.from, e.to, label
        );
    }
    out.push('}');
    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use gift_v1_frontend::canonical_ir::lower_p1_source_direct;

    const FULL_P1_VAULT_SOURCE: &str = "\
type Account { balance: Int, active: Bool }
type Status = Pending | Settled | Failed
unit Ledger { total: Int }
port audit_log(msg: Str) -> Unit
bind max_limit = 1000
decide credit_step(x: Int) -> Int { x + 1 }
fn transfer(from: Int, to: Int) -> Int ! Ledger, Audit {
    bind total = from + to
    total
}
always non_negative { 1 >= 0 }
keep total_conserved { 1 == 1 }
never negative_balance { 1 < 0 }
";

    #[test]
    fn extracts_zero_drift_project_model_from_p1_program() {
        let program = lower_p1_source_direct(FULL_P1_VAULT_SOURCE)
            .expect("canonical P-1 source must lower cleanly");
        let model = extract_project_model_from_p1("p1_vault", &program, FULL_P1_VAULT_SOURCE);

        assert_eq!(model.project_name, "p1_vault");
        assert_eq!(model.modules.len(), 1);
        let m = &model.modules[0];
        assert_eq!(m.module_name, "p1_vault");

        // Verify type (struct + enum), unit, and port extraction
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Account" && t.kind == "struct")
        );
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Status" && t.kind == "enum")
        );
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "Ledger" && t.kind == "unit")
        );
        assert!(
            m.types
                .iter()
                .any(|t| t.name == "audit_log" && t.kind == "port")
        );

        // Verify fn, decide, bind, and Zone A/B classification
        let credit = m
            .functions
            .iter()
            .find(|f| f.name == "credit_step")
            .expect("credit_step decide must be extracted");
        assert_eq!(credit.zone, "ZoneA");

        let transfer = m
            .functions
            .iter()
            .find(|f| f.name == "transfer")
            .expect("transfer fn must be extracted");
        assert_eq!(transfer.zone, "ZoneB");
        assert!(transfer.effects.contains(&"Ledger".to_string()));
        assert!(transfer.effects.contains(&"Audit".to_string()));

        assert!(m.functions.iter().any(|f| f.name == "__const_max_limit"));

        // Verify always/keep/never invariants mapped into design model
        assert!(!m.designs.is_empty());
        let all_invs: Vec<&str> = m
            .designs
            .iter()
            .flat_map(|d| d.invariants.iter().map(String::as_str))
            .collect();
        assert!(
            all_invs
                .iter()
                .any(|inv| inv.contains("always non_negative"))
        );
        assert!(
            all_invs
                .iter()
                .any(|inv| inv.contains("keep total_conserved"))
        );
        assert!(
            all_invs
                .iter()
                .any(|inv| inv.contains("never negative_balance"))
        );
    }

    #[test]
    fn projects_p1_source_to_complete_svg_and_html_atlas_with_zero_drift() {
        let atlas = project_p1_source_to_engineering_atlas("p1_vault", FULL_P1_VAULT_SOURCE)
            .expect("P-1 engineering atlas projection must succeed");

        assert_eq!(atlas.module_name, "p1_vault");
        assert_eq!(atlas.p1_core_cards.len(), 6);
        assert_eq!(atlas.standard_24.cards.len(), 24);
        assert_eq!(atlas.cards.len(), 30);

        // Every single projected diagram card must contain live native SVG
        for card in &atlas.cards {
            assert!(
                card.svg.contains("<svg"),
                "diagram `{}` must render native SVG",
                card.id
            );
        }

        // Verify required 6 core P-1 engineering diagram IDs
        let core_ids: BTreeSet<&str> = atlas.p1_core_cards.iter().map(|c| c.id.as_str()).collect();
        for expected in [
            "p1_c4_architecture",
            "p1_state_machine",
            "p1_sequence_flow",
            "p1_er_domain",
            "p1_trust_boundary",
            "p1_saga_compensation",
        ] {
            assert!(core_ids.contains(expected), "missing core view {expected}");
        }

        // Verify Zone A/B/C boundary partitioning
        assert!(
            atlas
                .zone_summary
                .zone_a_items
                .iter()
                .any(|x| x.contains("credit_step"))
        );
        assert!(
            atlas
                .zone_summary
                .zone_b_items
                .iter()
                .any(|x| x.contains("transfer"))
        );
        assert!(
            atlas
                .zone_summary
                .zone_c_items
                .iter()
                .any(|x| x.contains("audit_log"))
        );

        // Verify interactive self-contained HTML5 Atlas and deterministic JSON index
        assert!(atlas.html_atlas.contains("<!DOCTYPE html>"));
        assert!(atlas.html_atlas.contains("<svg"));
        assert!(!atlas.html_atlas.contains("<script"));
        assert!(atlas.html_atlas.contains("p1_vault"));
        assert!(atlas.html_atlas.contains("audit_log"));

        assert!(atlas.json_index.contains("\"project_name\": \"p1_vault\""));
        assert!(atlas.json_index.contains("\"diagram_count\": 30"));
        assert!(atlas.json_index.contains("p1_c4_architecture"));
        assert!(atlas.json_index.contains("p1_saga_compensation"));
    }

    #[test]
    fn rejects_invalid_p1_surface_with_diagnostics() {
        let invalid = "@pure\nfn bad() -> Int { bind x = 1; x }\n";
        let err = project_p1_source_to_engineering_atlas("p1_bad", invalid)
            .expect_err("invalid P-1 surface must be rejected");
        assert!(!err.is_empty());
    }
}
