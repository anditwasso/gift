//! @spec(SPEC-M2)
//! Symbol & reference extraction helpers for Stage 1 -> 2 lowering.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use crate::cross_module_linker::{ExportedSymbol, SymbolKind, Visibility};
use crate::{
    Block, DesignDecl, EnumDecl, Expr, FnDecl, Keyword, Program, RecordDecl, Span, Stmt,
    TokenKind, lex,
};

use super::{ResolvedUnit, SourceFile};

// ============================================================================
// Symbol & Reference Extraction Helpers
// ============================================================================

pub(super) fn resolve_module_name(file: &SourceFile, program: &Program) -> String {
    if let Some(ref mod_decl) = program.module
        && !mod_decl.path.is_empty()
    {
        return mod_decl.path.join(".");
    }
    let filename = file
        .path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(file.path.as_str());
    let stem = filename.strip_suffix(".gift").unwrap_or(filename).trim();
    if stem.is_empty() {
        "main".to_string()
    } else {
        stem.to_string()
    }
}

pub(super) fn extract_package_name(module_name: &str) -> String {
    module_name
        .split('.')
        .next()
        .filter(|seg| !seg.is_empty())
        .unwrap_or("default")
        .to_string()
}

/// Records the starting byte offset of every token immediately preceded by `pub`.
pub(super) fn collect_pub_following_offsets(src: &str) -> BTreeSet<usize> {
    let mut offsets = BTreeSet::new();
    let Ok(tokens) = lex(src) else {
        return offsets;
    };
    let mut prev_was_pub = false;
    for tok in &tokens {
        if prev_was_pub {
            offsets.insert(tok.span.start);
        }
        prev_was_pub = matches!(tok.kind, TokenKind::Keyword(Keyword::Pub));
    }
    offsets
}

pub(super) fn extract_exported_symbols(
    module_name: &str,
    program: &Program,
    pub_offsets: &BTreeSet<usize>,
    strict_visibility_audit: bool,
) -> Vec<ExportedSymbol> {
    // Under strict visibility audit, every declaration without an explicit `pub`
    // modifier is `Visibility::Private`. In standard mode, if a module explicitly
    // annotates any declaration with `pub`, enforce strict `Pub` vs `Private`
    // visibility; otherwise export top-level declarations as `Pub` so simple
    // Gift v1.0 modules without explicit `pub` modifiers link cleanly.
    let uses_explicit_pub = strict_visibility_audit
        || program
            .functions
            .iter()
            .any(|f| pub_offsets.contains(&f.span.start))
        || program
            .records
            .iter()
            .any(|r| pub_offsets.contains(&r.span.start))
        || program
            .enums
            .iter()
            .any(|e| pub_offsets.contains(&e.span.start))
        || program
            .designs
            .iter()
            .any(|d| pub_offsets.contains(&d.span.start));

    let resolve_vis = |span: Span| -> Visibility {
        if !uses_explicit_pub || pub_offsets.contains(&span.start) {
            Visibility::Pub
        } else {
            Visibility::Private
        }
    };

    let mut symbols = Vec::new();

    for rec in &program.records {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: rec.name.clone(),
            kind: SymbolKind::Struct,
            visibility: resolve_vis(rec.span),
            signature: format_record_signature(rec),
        });
    }

    for en in &program.enums {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: en.name.clone(),
            kind: SymbolKind::Enum,
            visibility: resolve_vis(en.span),
            signature: format_enum_signature(en),
        });
    }

    for design in &program.designs {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: design.name.clone(),
            kind: SymbolKind::Design,
            visibility: resolve_vis(design.span),
            signature: format_design_signature(design),
        });
    }

    for func in &program.functions {
        symbols.push(ExportedSymbol {
            module: module_name.to_string(),
            name: func.name.clone(),
            kind: SymbolKind::Function,
            visibility: resolve_vis(func.span),
            signature: format_fn_signature(func),
        });
    }

    symbols
}

fn format_record_signature(rec: &RecordDecl) -> String {
    let fields: Vec<String> = rec
        .fields
        .iter()
        .map(|f| format!("{}: {}", f.name, f.ty.to_gift_string()))
        .collect();
    format!("type {} = {{ {} }}", rec.name, fields.join(", "))
}

fn format_enum_signature(en: &EnumDecl) -> String {
    format!("type {} = {}", en.name, en.variants.join(" | "))
}

fn format_design_signature(design: &DesignDecl) -> String {
    format!("design {}", design.name)
}

fn format_fn_signature(func: &FnDecl) -> String {
    let params: Vec<String> = func.params.iter().map(|p| p.ty.to_gift_string()).collect();
    if func.effects.is_empty() {
        format!(
            "fn({}) -> {}",
            params.join(", "),
            func.ret_ty.to_gift_string()
        )
    } else {
        let effs: Vec<&str> = func.effects.iter().map(String::as_str).collect();
        format!(
            "fn({}) -> {} with {}",
            params.join(", "),
            func.ret_ty.to_gift_string(),
            effs.join(" + ")
        )
    }
}

pub(super) fn extract_references(
    module_name: &str,
    program: &Program,
    known_modules: &BTreeMap<String, ResolvedUnit>,
    local_symbols: &[ExportedSymbol],
    imports: &[(String, String)],
) -> Vec<(String, String)> {
    let local_names: BTreeSet<&str> = local_symbols.iter().map(|s| s.name.as_str()).collect();
    let imported_names: BTreeSet<&str> = imports.iter().map(|(_, s)| s.as_str()).collect();
    let local_effects: BTreeSet<&str> = program.effects.iter().map(|e| e.name.as_str()).collect();

    let mut refs: BTreeSet<(String, String)> = BTreeSet::new();

    for func in &program.functions {
        collect_block_references(
            &func.body,
            module_name,
            known_modules,
            &local_names,
            &imported_names,
            &local_effects,
            &mut refs,
        );
    }

    for design in &program.designs {
        for transition in &design.transitions {
            if let Some(ref guard) = transition.guard {
                collect_expr_references(
                    guard,
                    module_name,
                    known_modules,
                    &local_names,
                    &imported_names,
                    &local_effects,
                    &mut refs,
                );
            }
            for (_, val_expr) in &transition.updates {
                collect_expr_references(
                    val_expr,
                    module_name,
                    known_modules,
                    &local_names,
                    &imported_names,
                    &local_effects,
                    &mut refs,
                );
            }
        }
    }

    refs.into_iter().collect()
}

fn collect_block_references(
    block: &Block,
    module_name: &str,
    known_modules: &BTreeMap<String, ResolvedUnit>,
    local_names: &BTreeSet<&str>,
    imported_names: &BTreeSet<&str>,
    local_effects: &BTreeSet<&str>,
    out: &mut BTreeSet<(String, String)>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                collect_expr_references(
                    value,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
            Stmt::For {
                start, end, body, ..
            } => {
                collect_expr_references(
                    start,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
                collect_expr_references(
                    end,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
                collect_block_references(
                    body,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
            Stmt::Expr { expr, .. } => {
                collect_expr_references(
                    expr,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
    }

    if let Some(ref tail) = block.tail {
        collect_expr_references(
            tail,
            module_name,
            known_modules,
            local_names,
            imported_names,
            local_effects,
            out,
        );
    }
}

fn collect_expr_references(
    expr: &Expr,
    module_name: &str,
    known_modules: &BTreeMap<String, ResolvedUnit>,
    local_names: &BTreeSet<&str>,
    imported_names: &BTreeSet<&str>,
    local_effects: &BTreeSet<&str>,
    out: &mut BTreeSet<(String, String)>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_) => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            collect_expr_references(
                inner,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_references(
                lhs,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            collect_expr_references(
                rhs,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_references(
                cond,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            collect_expr_references(
                then_expr,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            collect_expr_references(
                else_expr,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::Call { name, args } => {
            if local_names.contains(name.as_str()) || imported_names.contains(name.as_str()) {
                out.insert((String::new(), name.clone()));
            }
            for arg in args {
                collect_expr_references(
                    arg,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            // Qualified module calls like `ledger.settled_credit(...)` parse as `Perform`.
            if !local_effects.contains(effect_name.as_str())
                && known_modules.contains_key(effect_name.as_str())
                && effect_name != module_name
            {
                out.insert((effect_name.clone(), op.clone()));
            }
            for arg in args {
                collect_expr_references(
                    arg,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::RecordLit { type_name, fields } => {
            if local_names.contains(type_name.as_str())
                || imported_names.contains(type_name.as_str())
            {
                out.insert((String::new(), type_name.clone()));
            }
            for (_, val) in fields {
                collect_expr_references(
                    val,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::FieldAccess { target, .. } => {
            collect_expr_references(
                target,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
        Expr::EnumVariant { enum_name, .. } => {
            if local_names.contains(enum_name.as_str())
                || imported_names.contains(enum_name.as_str())
            {
                out.insert((String::new(), enum_name.clone()));
            }
        }
        Expr::Match { scrutinee, arms } => {
            collect_expr_references(
                scrutinee,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
            for arm in arms {
                if local_names.contains(arm.enum_name.as_str())
                    || imported_names.contains(arm.enum_name.as_str())
                {
                    out.insert((String::new(), arm.enum_name.clone()));
                }
                collect_expr_references(
                    &arm.body,
                    module_name,
                    known_modules,
                    local_names,
                    imported_names,
                    local_effects,
                    out,
                );
            }
        }
        Expr::Block(block) => {
            collect_block_references(
                block,
                module_name,
                known_modules,
                local_names,
                imported_names,
                local_effects,
                out,
            );
        }
    }
}

pub(super) fn detect_empty_module_cycle(edges: &BTreeMap<String, BTreeSet<String>>) -> Option<Vec<String>> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        Visiting,
        Visited,
    }

    fn dfs(
        node: &str,
        edges: &BTreeMap<String, BTreeSet<String>>,
        state: &mut BTreeMap<String, State>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        state.insert(node.to_string(), State::Visiting);
        stack.push(node.to_string());

        if let Some(neighbors) = edges.get(node) {
            for next in neighbors {
                match state.get(next).copied() {
                    Some(State::Visiting) => {
                        if let Some(pos) = stack.iter().position(|item| item == next) {
                            let mut cycle = stack[pos..].to_vec();
                            cycle.push(next.clone());
                            return Some(cycle);
                        }
                    }
                    None => {
                        if let Some(cycle) = dfs(next, edges, state, stack) {
                            return Some(cycle);
                        }
                    }
                    Some(State::Visited) => {}
                }
            }
        }

        stack.pop();
        state.insert(node.to_string(), State::Visited);
        None
    }

    let mut state: BTreeMap<String, State> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    for start in edges.keys() {
        if !state.contains_key(start)
            && let Some(cycle) = dfs(start, edges, &mut state, &mut stack)
        {
            return Some(cycle);
        }
    }
    None
}

