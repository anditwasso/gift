//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 0 -> 2 -> Whole-Program Merge -> Stages 3..5 core workspace pipeline
//! and AST reference collectors for dead default generic fallback pruning.

use std::collections::{BTreeMap, BTreeSet};

use crate::spine_driver::{
    STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, SpineCheckReport, UnifiedDiagnostic,
};
use crate::spine_stage1_cst_hir::{ResolvedWorkspace, SourceFile, lower_sources_to_resolved};
use crate::spine_stage3_thir::check_program_to_thir;
use crate::spine_stage4_mir::lower_and_optimize_mir;
use crate::spine_stage5_verify::verify_program_spine;
use crate::surface_desugarer::desugar_surface_gift;
use crate::{Block, DesignDecl, DesignSpecItem, Expr, Program, Stmt, Type};

use super::ERR_PKG_EMPTY_WORKSPACE;
use super::diag_adapters::{
    collision_diag, duplicate_design_diag, from_stage1_diag, from_stage3_diag, from_stage4_diag,
    from_stage5_diag,
};
use super::generic_prelinker::{
    WorkspaceGenericRegistry, normalize_residual_generic_record_refs,
    propagate_cross_module_generics_with_meta,
};
use super::prevalidation::{
    normalize_and_validate_workspace_sources, verify_workspace_visibility_escapes,
};

// ============================================================================
// AST Reference Collectors (for Dead Default Generic Fallback Pruning)
// ============================================================================

fn collect_type_refs(ty: &Type, out: &mut BTreeSet<String>) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            out.insert(name.clone());
        }
        Type::Generic { name, args } => {
            out.insert(name.clone());
            for a in args {
                collect_type_refs(a, out);
            }
        }
        Type::Fn { params, ret } => {
            for p in params {
                collect_type_refs(p, out);
            }
            collect_type_refs(ret, out);
        }
    }
}

fn collect_expr_calls_and_types(
    expr: &Expr,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_expr_calls_and_types(inner, calls, types)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_calls_and_types(lhs, calls, types);
            collect_expr_calls_and_types(rhs, calls, types);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_calls_and_types(cond, calls, types);
            collect_expr_calls_and_types(then_expr, calls, types);
            collect_expr_calls_and_types(else_expr, calls, types);
        }
        Expr::Call { name, args } => {
            calls.insert(name.clone());
            for a in args {
                collect_expr_calls_and_types(a, calls, types);
            }
        }
        Expr::Perform { args, .. } => {
            for a in args {
                collect_expr_calls_and_types(a, calls, types);
            }
        }
        Expr::RecordLit { type_name, fields } => {
            types.insert(type_name.clone());
            for (_, v) in fields {
                collect_expr_calls_and_types(v, calls, types);
            }
        }
        Expr::FieldAccess { target, .. } => collect_expr_calls_and_types(target, calls, types),
        Expr::Match { scrutinee, arms } => {
            collect_expr_calls_and_types(scrutinee, calls, types);
            for arm in arms {
                collect_expr_calls_and_types(&arm.body, calls, types);
            }
        }
        Expr::Block(block) => collect_block_calls_and_types(block, calls, types),
    }
}

fn collect_stmt_calls_and_types(
    stmt: &Stmt,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    match stmt {
        Stmt::Let { ty, value, .. } | Stmt::Var { ty, value, .. } => {
            if let Some(t) = ty {
                collect_type_refs(t, types);
            }
            collect_expr_calls_and_types(value, calls, types);
        }
        Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
            collect_expr_calls_and_types(value, calls, types);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            collect_expr_calls_and_types(start, calls, types);
            collect_expr_calls_and_types(end, calls, types);
            collect_block_calls_and_types(body, calls, types);
        }
        Stmt::Expr { expr, .. } => collect_expr_calls_and_types(expr, calls, types),
    }
}

fn collect_block_calls_and_types(
    block: &Block,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    for stmt in &block.stmts {
        collect_stmt_calls_and_types(stmt, calls, types);
    }
    if let Some(tail) = &block.tail {
        collect_expr_calls_and_types(tail, calls, types);
    }
}

fn collect_design_calls_and_types(
    design: &DesignDecl,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    for st in &design.states {
        collect_type_refs(&st.ty, types);
    }
    for tr in &design.transitions {
        collect_type_refs(&tr.param_ty, types);
        if let Some(g) = &tr.guard {
            collect_expr_calls_and_types(g, calls, types);
        }
        for (_, expr) in &tr.updates {
            collect_expr_calls_and_types(expr, calls, types);
        }
    }
    for sp in &design.specs {
        match sp {
            DesignSpecItem::Must(expr) => collect_expr_calls_and_types(expr, calls, types),
            DesignSpecItem::ConservesSingle(_) | DesignSpecItem::ConservesPair(_, _) => {}
        }
    }
}

// ============================================================================
// Stage 0 -> 2 -> Whole-Program Merge -> Stages 3..5 Core Pipeline
// ============================================================================

/// Desugars all source files via [`desugar_surface_gift`], preserving raw text on
/// desugar failure so Stage 1-2 emits canonical proof-level syntax diagnostics.
fn desugar_workspace_files(
    files: &[SourceFile],
    registry: &WorkspaceGenericRegistry,
) -> Vec<SourceFile> {
    let mut desugared = Vec::with_capacity(files.len());
    for file in files {
        let canonical = match desugar_surface_gift(&file.content) {
            Ok(report) => {
                normalize_residual_generic_record_refs(&report.canonical_source, registry)
            }
            Err(_) => file.content.clone(),
        };
        desugared.push(SourceFile {
            path: file.path.clone(),
            content: canonical,
        });
    }
    // Deduplicate cross-module monomorphized generic record declarations (`*Mono*`)
    // across files before Stage 1->2 `cross_module_linker` runs so imported and local
    // specializations of the same concrete tuple never trigger `E-PKG-AMBIGUOUS-IMPORT`.
    let mut seen_mono_records: BTreeSet<String> = BTreeSet::new();
    for file in &mut desugared {
        let mut filtered_lines = Vec::new();
        for line in file.content.lines() {
            let trimmed = line.trim();
            let rest = trimmed
                .strip_prefix("pub type ")
                .or_else(|| trimmed.strip_prefix("type "));
            let is_dup_mono = if let Some(after_kw) = rest {
                let name = after_kw
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                if !name.is_empty()
                    && name.contains("Mono")
                    && trimmed.contains('{')
                    && trimmed.ends_with(';')
                {
                    !seen_mono_records.insert(name.to_string())
                } else {
                    false
                }
            } else {
                false
            };
            if !is_dup_mono {
                filtered_lines.push(line);
            }
        }
        file.content = filtered_lines.join("\n");
    }
    desugared
}

/// Merges all resolved modules in exact topological order (`resolved.topo_order`)
/// into a single unified whole-program [`Program`], preserving `std.*` imports,
/// `designs`, and `specs` in deterministic topological order, deduplicating
/// cross-module monomorphized generic records/functions, pruning uncalled default
/// generic fallbacks so `rustc -D warnings` emits zero `dead_code` warnings, and
/// rejecting colliding non-generic top-level symbols deterministically.
fn merge_resolved_workspace(
    resolved: &ResolvedWorkspace,
    registry: &WorkspaceGenericRegistry,
) -> Result<
    (
        Program,
        BTreeMap<String, String>,
        BTreeMap<String, String>,
        String,
    ),
    Vec<UnifiedDiagnostic>,
> {
    let mut merged_uses = Vec::new();
    let mut seen_std_uses: BTreeSet<Vec<String>> = BTreeSet::new();

    let mut merged_records = Vec::new();
    let mut merged_enums = Vec::new();
    let mut merged_specs = Vec::new();
    let mut merged_effects = Vec::new();
    let mut merged_designs = Vec::new();
    let mut merged_functions = Vec::new();

    let mut seen_types: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_specs: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_effects: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_designs: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_fns: BTreeMap<String, (String, String)> = BTreeMap::new();

    let mut fn_to_file: BTreeMap<String, String> = BTreeMap::new();
    let mut design_to_file: BTreeMap<String, String> = BTreeMap::new();
    let mut collision_diags: Vec<UnifiedDiagnostic> = Vec::new();
    let mut root_module_decl = None;
    let mut root_file = "<workspace>".to_string();

    for mod_name in &resolved.topo_order {
        let Some(unit) = resolved.units.get(mod_name) else {
            continue;
        };

        root_module_decl = unit.program.module.clone();
        root_file = unit.file.clone();

        for use_decl in &unit.program.uses {
            if use_decl.path.first().map(String::as_str) == Some("std")
                && seen_std_uses.insert(use_decl.path.clone())
            {
                merged_uses.push(use_decl.clone());
            }
        }

        for rec in &unit.program.records {
            if let Some((prev_mod, prev_file)) = seen_types.get(&rec.name) {
                if registry.is_generic_record_or_mono(&rec.name) {
                    // Identically specialized cross-module generic record: deduplicate cleanly.
                    continue;
                }
                collision_diags.push(collision_diag(
                    "record type",
                    &rec.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    rec.span.line,
                    rec.span.col,
                ));
                continue;
            }
            seen_types.insert(rec.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_records.push(rec.clone());
        }

        for en in &unit.program.enums {
            if let Some((prev_mod, prev_file)) = seen_types.get(&en.name) {
                collision_diags.push(collision_diag(
                    "enum type",
                    &en.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    en.span.line,
                    en.span.col,
                ));
                continue;
            }
            seen_types.insert(en.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_enums.push(en.clone());
        }

        for spec in &unit.program.specs {
            if let Some((prev_mod, prev_file)) = seen_specs.get(&spec.name) {
                collision_diags.push(collision_diag(
                    "spec",
                    &spec.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    spec.span.line,
                    spec.span.col,
                ));
                continue;
            }
            seen_specs.insert(spec.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_specs.push(spec.clone());
        }

        for eff in &unit.program.effects {
            if let Some((prev_mod, prev_file)) = seen_effects.get(&eff.name) {
                collision_diags.push(collision_diag(
                    "effect",
                    &eff.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    eff.span.line,
                    eff.span.col,
                ));
                continue;
            }
            seen_effects.insert(eff.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_effects.push(eff.clone());
        }

        for design in &unit.program.designs {
            if let Some((prev_mod, prev_file)) = seen_designs.get(&design.name) {
                collision_diags.push(duplicate_design_diag(
                    &design.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    design.span.line,
                    design.span.col,
                ));
                continue;
            }
            seen_designs.insert(design.name.clone(), (mod_name.clone(), unit.file.clone()));
            design_to_file.insert(design.name.clone(), unit.file.clone());
            merged_designs.push(design.clone());
        }

        for func in &unit.program.functions {
            if let Some((prev_mod, prev_file)) = seen_fns.get(&func.name) {
                if registry.is_generic_fn_or_mono(&func.name) {
                    // Identically specialized cross-module generic function: deduplicate cleanly.
                    continue;
                }
                collision_diags.push(collision_diag(
                    "function",
                    &func.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    func.span.line,
                    func.span.col,
                ));
                continue;
            }
            seen_fns.insert(func.name.clone(), (mod_name.clone(), unit.file.clone()));
            fn_to_file.insert(func.name.clone(), unit.file.clone());
            merged_functions.push(func.clone());
        }
    }

    if !collision_diags.is_empty() {
        return Err(collision_diags);
    }

    // Prune uncalled default generic fallback functions and unreferenced generic records
    // emitted by upstream library modules that had 0 local call sites, ensuring zero
    // `dead_code` warnings under `rustc -D warnings`.
    if !registry.is_empty() {
        let mut called_fns: BTreeSet<String> = BTreeSet::new();
        let mut _scratch_types: BTreeSet<String> = BTreeSet::new();

        for func in &merged_functions {
            let is_default_generic = registry.generic_fns.contains_key(&func.name);
            let mut local_calls = BTreeSet::new();
            collect_block_calls_and_types(&func.body, &mut local_calls, &mut _scratch_types);
            for callee in local_calls {
                if !is_default_generic || callee != func.name {
                    called_fns.insert(callee);
                }
            }
        }
        for design in &merged_designs {
            collect_design_calls_and_types(design, &mut called_fns, &mut _scratch_types);
        }

        merged_functions.retain(|func| {
            let is_default_fallback = registry.generic_fns.contains_key(&func.name);
            if is_default_fallback && func.name != "main" && !called_fns.contains(&func.name) {
                fn_to_file.remove(&func.name);
                return false;
            }
            true
        });

        let mut referenced_types: BTreeSet<String> = BTreeSet::new();
        let mut _scratch_calls: BTreeSet<String> = BTreeSet::new();

        for func in &merged_functions {
            for p in &func.params {
                collect_type_refs(&p.ty, &mut referenced_types);
            }
            collect_type_refs(&func.ret_ty, &mut referenced_types);
            collect_block_calls_and_types(&func.body, &mut _scratch_calls, &mut referenced_types);
        }
        for design in &merged_designs {
            collect_design_calls_and_types(design, &mut _scratch_calls, &mut referenced_types);
        }
        for eff in &merged_effects {
            for op in &eff.ops {
                for p in &op.params {
                    collect_type_refs(&p.ty, &mut referenced_types);
                }
                collect_type_refs(&op.ret_ty, &mut referenced_types);
            }
        }
        for sp in &merged_specs {
            for p in &sp.params {
                collect_type_refs(&p.ty, &mut referenced_types);
            }
        }
        for rec in &merged_records {
            if !registry.is_generic_record_or_mono(&rec.name) {
                referenced_types.insert(rec.name.clone());
            }
        }
        // Fixed-point closure over record field types so transitively referenced
        // specialized records are preserved.
        loop {
            let before = referenced_types.len();
            for rec in &merged_records {
                if referenced_types.contains(&rec.name) {
                    for f in &rec.fields {
                        collect_type_refs(&f.ty, &mut referenced_types);
                    }
                }
            }
            if referenced_types.len() == before {
                break;
            }
        }

        merged_records.retain(|rec| {
            !registry.is_generic_record_or_mono(&rec.name) || referenced_types.contains(&rec.name)
        });
    }

    let merged_program = Program {
        module: root_module_decl,
        uses: merged_uses,
        records: merged_records,
        enums: merged_enums,
        specs: merged_specs,
        effects: merged_effects,
        designs: merged_designs,
        functions: merged_functions,
    };

    Ok((merged_program, fn_to_file, design_to_file, root_file))
}

/// Runs Stages 0 through 5 across a multi-file workspace, propagating cross-module
/// generic records and functions, merging modules in topological order, and checking
/// the unified whole-program AST through THIR, MIR/CFG/Maranget, and Wall 2 formal
/// verification.
pub(super) fn prepare_checked_workspace(
    files: &[SourceFile],
) -> Result<(Vec<String>, Program, SpineCheckReport, String), Vec<UnifiedDiagnostic>> {
    if files.is_empty() {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_PKG_EMPTY_WORKSPACE.to_string(),
            stage: STAGE_1_2.to_string(),
            file: "<workspace>".to_string(),
            line: 1,
            col: 1,
            message: "workspace contains zero `.gift` source files".to_string(),
            derivation: vec![
                "Stage 1->2 workspace compilation requires at least one source file".to_string(),
            ],
            witness: None,
            fix_hint: "Pass at least one `SourceFile` containing a Gift module.".to_string(),
        }]);
    }

    // Step 0: Reject wildcard imports (`E-MOD-WILDCARD-IMPORT-FORBIDDEN`) and normalize
    // P-1 multi-file surface syntax (`bind <mod>`, monotonic `keep`, qualified calls).
    let normalized_files = normalize_and_validate_workspace_sources(files)?;

    // Step 0.5: Propagate cross-module `pub` generic records & generic functions into
    // downstream importing files prior to per-file monomorphization.
    let (propagated_files, generic_registry) =
        propagate_cross_module_generics_with_meta(&normalized_files);

    // Step 1: Desugar surface syntax in every file deterministically.
    let desugared_files = desugar_workspace_files(&propagated_files, &generic_registry);

    // Step 2: Resolve topological build order & cross-module visibility lattice.
    let resolved = lower_sources_to_resolved(&desugared_files)
        .map_err(|diags| diags.into_iter().map(from_stage1_diag).collect::<Vec<_>>())?;

    // Step 2.5: Verify visibility non-escape axiom (`E-VIS-ESCAPE`) across all resolved modules.
    verify_workspace_visibility_escapes(&resolved)?;

    // Step 3: Merge all exported types, effects, designs, specs, and functions in
    // topological order into a unified whole-program AST.
    let (merged_program, fn_to_file, design_to_file, root_file) =
        merge_resolved_workspace(&resolved, &generic_registry)?;

    // Step 4: Execute Stages 3, 4, and 5 across the unified whole-program AST.
    let mut all_diags: Vec<UnifiedDiagnostic> = Vec::new();
    let mut checked_expr_count = 0usize;
    let mut constants_folded = 0usize;
    let mut dead_stmts_removed = 0usize;
    let mut wall2_designs_verified = 0usize;

    match check_program_to_thir(&merged_program) {
        Ok(thir) => {
            checked_expr_count = thir.checked_expr_count;
        }
        Err(ds) => {
            all_diags.extend(ds.into_iter().map(|d| from_stage3_diag(&root_file, d)));
        }
    }

    if all_diags.is_empty() {
        match lower_and_optimize_mir(&merged_program) {
            Ok(mir) => {
                constants_folded = mir.total_constants_folded;
                dead_stmts_removed = mir.total_dead_stmts_removed;
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| {
                    let owner_file = fn_to_file
                        .get(&d.function)
                        .map(String::as_str)
                        .unwrap_or(&root_file);
                    from_stage4_diag(owner_file, d)
                }));
            }
        }
    }

    if all_diags.is_empty() {
        match verify_program_spine(&merged_program) {
            Ok(ver) => {
                wall2_designs_verified = ver
                    .design_certs
                    .iter()
                    .filter(|cert| cert.wall2_verified)
                    .count();
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| {
                    let owner_file = design_to_file
                        .get(&d.design_name)
                        .map(String::as_str)
                        .unwrap_or(&root_file);
                    from_stage5_diag(owner_file, d)
                }));
            }
        }
    }

    if !all_diags.is_empty() {
        return Err(all_diags);
    }

    let check_report = SpineCheckReport {
        stages_passed: vec![
            STAGE_1_2.to_string(),
            STAGE_3.to_string(),
            STAGE_4.to_string(),
            STAGE_5.to_string(),
        ],
        module_count: resolved.units.len(),
        checked_expr_count,
        constants_folded,
        dead_stmts_removed,
        wall2_designs_verified,
        diagnostics: Vec::new(),
    };

    Ok((resolved.topo_order, merged_program, check_report, root_file))
}
