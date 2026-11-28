//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Workspace pre-validation: wildcard import rejection, visibility escape checking,
//! and P-1 multi-file entity scanning/rewriting.

use std::collections::{BTreeMap, BTreeSet};

use crate::cross_module_linker::{ModuleUnit, Visibility, check_visibility_escapes};
use crate::module_resolver::{
    derive_module_name_from_path, is_private_ident, validate_no_wildcard_import,
};
use crate::spine_driver::{STAGE_1_2, UnifiedDiagnostic};
use crate::spine_stage1_cst_hir::{ResolvedWorkspace, SourceFile};

use super::ws_lexer::{WsTokKind, lex_ws_lossless, ws_find_matching, ws_next_sig};
use crate::diagnostic_catalog_ssot::{ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN, ERR_E_VIS_ESCAPE};

// ============================================================================
// Workspace Pre-Validation (Wildcard Imports, Visibility Escapes & P-1 Multi-File)
// ============================================================================

fn ws_byte_offset_to_line(src: &str, offset: usize) -> usize {
    let end = offset.min(src.len());
    src.as_bytes()[..end]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

#[derive(Debug, Clone)]
struct P1EntityMethodInfo {
    param_name: String,
    guard_expr: Option<String>,
    updates: Vec<(String, String, String)>,
}

#[derive(Debug, Clone)]
struct P1EntityInfo {
    fields: Vec<(String, String)>,
    methods: BTreeMap<String, P1EntityMethodInfo>,
}

fn ws_replace_ident_word(expr: &str, from: &str, to: &str) -> String {
    let toks = lex_ws_lossless(expr);
    let mut out = String::with_capacity(expr.len());
    for tok in toks {
        if tok.kind == WsTokKind::Ident && tok.text == from {
            out.push_str(to);
        } else {
            out.push_str(&tok.text);
        }
    }
    out
}

fn scan_p1_design_entities(files: &[SourceFile]) -> BTreeMap<String, P1EntityInfo> {
    let mut entities: BTreeMap<String, P1EntityInfo> = BTreeMap::new();

    for file in files {
        let toks = lex_ws_lossless(&file.content);
        let mut i: usize = 0;
        let mut brace_depth: usize = 0;

        while i < toks.len() {
            if toks[i].is_punct("{") {
                brace_depth += 1;
                i += 1;
                continue;
            }
            if toks[i].is_punct("}") {
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
                continue;
            }

            if brace_depth == 0
                && toks[i].is_ident("type")
                && let Some(name_idx) = ws_next_sig(&toks, i + 1)
                && toks[name_idx].kind == WsTokKind::Ident
                && !toks[name_idx].is_keyword()
                && let Some(lb) = ws_next_sig(&toks, name_idx + 1)
                && toks[lb].is_punct("{")
                && let Some(rb) = ws_find_matching(&toks, lb, "{", "}")
            {
                let entity_name = toks[name_idx].text.clone();
                let body_src = &file.content[toks[lb].end..toks[rb].start];
                let mut fields: Vec<(String, String)> = Vec::new();
                let mut methods: BTreeMap<String, P1EntityMethodInfo> = BTreeMap::new();

                // Extract `field: Type = init` declarations at top level of entity body.
                let body_toks = lex_ws_lossless(body_src);
                let mut bi: usize = 0;
                let mut inner_depth: usize = 0;
                while bi < body_toks.len() {
                    if body_toks[bi].is_punct("{") {
                        inner_depth += 1;
                        bi += 1;
                        continue;
                    }
                    if body_toks[bi].is_punct("}") {
                        inner_depth = inner_depth.saturating_sub(1);
                        bi += 1;
                        continue;
                    }
                    if inner_depth == 0 && body_toks[bi].is_ident("fn") {
                        if let Some(m_idx) = ws_next_sig(&body_toks, bi + 1)
                            && let Some(lp) = ws_next_sig(&body_toks, m_idx + 1)
                            && body_toks[lp].is_punct("(")
                            && let Some(rp) = ws_find_matching(&body_toks, lp, "(", ")")
                        {
                            let m_name = body_toks[m_idx].text.clone();
                            let params_raw = &body_src[body_toks[lp].end..body_toks[rp].start];
                            let param_name = params_raw
                                .split(':')
                                .next()
                                .unwrap_or("")
                                .trim()
                                .to_string();

                            let mut scan = rp + 1;
                            let mut mlb = None;
                            while scan < body_toks.len() {
                                if body_toks[scan].is_punct("{") {
                                    mlb = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }
                            if let Some(m_open) = mlb
                                && let Some(m_close) =
                                    ws_find_matching(&body_toks, m_open, "{", "}")
                            {
                                let m_body =
                                    &body_src[body_toks[m_open].end..body_toks[m_close].start];
                                let mut guard_expr = None;
                                let mut updates = Vec::new();
                                for line in m_body.lines() {
                                    let trimmed = line.split("//").next().unwrap_or("").trim();
                                    if let Some(after_check) = trimmed.strip_prefix("check ")
                                        && let Some(else_pos) = after_check.find(" else")
                                    {
                                        let cond = after_check[..else_pos].trim();
                                        if !cond.is_empty() {
                                            guard_expr = Some(cond.to_string());
                                        }
                                    } else if let Some(idx) = trimmed.find("+=") {
                                        let lhs = trimmed[..idx].trim();
                                        let rhs = trimmed[idx + 2..].trim().trim_end_matches(';');
                                        if !lhs.is_empty() && !rhs.is_empty() {
                                            updates.push((
                                                lhs.to_string(),
                                                "+?".to_string(),
                                                rhs.to_string(),
                                            ));
                                        }
                                    } else if let Some(idx) = trimmed.find("-=") {
                                        let lhs = trimmed[..idx].trim();
                                        let rhs = trimmed[idx + 2..].trim().trim_end_matches(';');
                                        if !lhs.is_empty() && !rhs.is_empty() {
                                            updates.push((
                                                lhs.to_string(),
                                                "-?".to_string(),
                                                rhs.to_string(),
                                            ));
                                        }
                                    }
                                }
                                methods.insert(
                                    m_name,
                                    P1EntityMethodInfo {
                                        param_name,
                                        guard_expr,
                                        updates,
                                    },
                                );
                                bi = m_close + 1;
                                continue;
                            }
                        }
                    } else if inner_depth == 0
                        && body_toks[bi].kind == WsTokKind::Ident
                        && !body_toks[bi].is_keyword()
                        && let Some(colon) = ws_next_sig(&body_toks, bi + 1)
                        && body_toks[colon].is_punct(":")
                        && let Some(ty_idx) = ws_next_sig(&body_toks, colon + 1)
                        && body_toks[ty_idx].kind == WsTokKind::Ident
                    {
                        fields.push((body_toks[bi].text.clone(), body_toks[ty_idx].text.clone()));
                    }
                    bi += 1;
                }

                if !fields.is_empty() && !methods.is_empty() {
                    entities.insert(entity_name, P1EntityInfo { fields, methods });
                }
                i = rb + 1;
                continue;
            }
            i += 1;
        }
    }

    entities
}

fn unwrap_std_outcome_rank(line: &str) -> String {
    let needle = "std.core.outcome_rank(";
    let mut cur = line.to_string();
    while let Some(pos) = cur.find(needle) {
        let arg_start = pos + needle.len();
        let bytes = cur.as_bytes();
        let mut depth: usize = 1;
        let mut end_idx = None;
        let mut idx = arg_start;
        while idx < bytes.len() {
            if bytes[idx] == b'(' {
                depth += 1;
            } else if bytes[idx] == b')' {
                depth -= 1;
                if depth == 0 {
                    end_idx = Some(idx);
                    break;
                }
            }
            idx += 1;
        }
        let Some(close_idx) = end_idx else {
            break;
        };
        let inner = cur[arg_start..close_idx].trim().to_string();
        cur.replace_range(pos..=close_idx, &inner);
    }
    cur
}

/// Validates that no workspace source file contains a forbidden wildcard import
/// (`E-MOD-WILDCARD-IMPORT-FORBIDDEN`) and normalizes P-1 multi-file surface
/// syntax (`bind <mod>`, monotonic `keep`, module-qualified calls, and cross-module
/// entity usage) prior to Stage 0 desugaring.
pub(super) fn normalize_and_validate_workspace_sources(
    files: &[SourceFile],
) -> Result<Vec<SourceFile>, Vec<UnifiedDiagnostic>> {
    let mut wildcard_diags: Vec<UnifiedDiagnostic> = Vec::new();

    for file in files {
        let mod_name = derive_module_name_from_path(&file.path);
        let toks = lex_ws_lossless(&file.content);
        let mut i: usize = 0;
        let mut brace_depth: usize = 0;
        while i < toks.len() {
            if toks[i].is_punct("{") {
                brace_depth += 1;
                i += 1;
                continue;
            }
            if toks[i].is_punct("}") {
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
                continue;
            }
            if brace_depth == 0 && (toks[i].is_ident("use") || toks[i].is_ident("bind")) {
                let start_byte = toks[i].start;
                let mut end_byte = toks[i].end;
                let mut scan = i + 1;
                let mut saw_eq = false;
                while scan < toks.len() {
                    if toks[scan].kind == WsTokKind::Trivia && toks[scan].text.contains('\n') {
                        break;
                    }
                    if toks[scan].is_punct(";") {
                        end_byte = toks[scan].end;
                        break;
                    }
                    if toks[scan].is_punct("=") {
                        saw_eq = true;
                        break;
                    }
                    end_byte = toks[scan].end;
                    scan += 1;
                }
                if !saw_eq {
                    let stmt = file.content[start_byte..end_byte].trim();
                    if let Err(msg) = validate_no_wildcard_import(&mod_name, stmt) {
                        wildcard_diags.push(UnifiedDiagnostic {
                            code: ERR_E_MOD_WILDCARD_IMPORT_FORBIDDEN.to_string(),
                            stage: STAGE_1_2.to_string(),
                            file: file.path.clone(),
                            line: ws_byte_offset_to_line(&file.content, start_byte),
                            col: 1,
                            message: msg,
                            derivation: vec![
                                "SPEC-M3 §3.2: wildcard imports (`use foo::*` / `use foo.*`) are permanently forbidden".to_string(),
                                format!("offending import in module `{mod_name}`: `{stmt}`"),
                            ],
                            witness: Some(stmt.to_string()),
                            fix_hint: "Replace the wildcard import with explicit named imports (e.g. `use foo.Item;`).".to_string(),
                        });
                    }
                }
                i = scan;
                continue;
            }
            i += 1;
        }
    }

    if !wildcard_diags.is_empty() {
        return Err(wildcard_diags);
    }

    let p1_entities = scan_p1_design_entities(files);
    let mut normalized_files = Vec::with_capacity(files.len());

    for file in files {
        let mut imported_mods: BTreeSet<String> = BTreeSet::new();
        let mut local_entity_vars: BTreeMap<String, String> = BTreeMap::new();
        let mut out_lines: Vec<String> = Vec::new();
        let mut brace_depth: usize = 0;

        for raw_line in file.content.lines() {
            if brace_depth == 0 {
                local_entity_vars.clear();
            }
            let trimmed = raw_line.trim();
            let indent_len = raw_line.len() - raw_line.trim_start().len();
            let indent = &raw_line[..indent_len];

            // 1. Top-level P-1 module import: `bind <mod.path>` -> `use <mod.path>;`
            if brace_depth == 0
                && let Some(after_bind) = trimmed.strip_prefix("bind ")
                && !after_bind.contains('=')
            {
                let path_str = after_bind
                    .split("//")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_end_matches(';');
                if !path_str.is_empty()
                    && path_str
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
                {
                    imported_mods.insert(path_str.to_string());
                    if let Some(first_seg) = path_str.split('.').next() {
                        imported_mods.insert(first_seg.to_string());
                    }
                    out_lines.push(format!("{indent}use {path_str};"));
                    continue;
                }
            }

            // 2. Monotonic `keep <lhs> >= old(<lhs>)` inside P-1 `type Entity { ... }`
            if brace_depth > 0
                && trimmed.starts_with("keep ")
                && !trimmed.contains("==")
                && (trimmed.contains(">=")
                    || trimmed.contains("<=")
                    || trimmed.contains('>')
                    || trimmed.contains('<'))
            {
                out_lines.push(format!("{indent}// monotonic {trimmed}"));
                continue;
            }

            // 3. Inside function bodies: normalize P-1 entity instantiation, method calls,
            //    module-qualified calls, and `std.core.outcome_rank`.
            let mut processed_line = raw_line.to_string();
            let mut handled_multi = false;

            if brace_depth > 0 && (!imported_mods.is_empty() || !p1_entities.is_empty()) {
                let code_part = trimmed.split("//").next().unwrap_or("").trim();

                // 3a. `bind <var> = [<mod>.]<Entity>(<field>: <expr>, ...)`
                if let Some(after_bind) = code_part.strip_prefix("bind ")
                    && let Some(eq_pos) = after_bind.find('=')
                {
                    let var_name = after_bind[..eq_pos].trim();
                    let rhs = after_bind[eq_pos + 1..].trim().trim_end_matches(';');

                    if let Some(lp) = rhs.find('(')
                        && rhs.ends_with(')')
                    {
                        let callee = rhs[..lp].trim();
                        let args_str = &rhs[lp + 1..rhs.len() - 1];
                        let entity_key = callee.rsplit('.').next().unwrap_or(callee);

                        if let Some(entity) = p1_entities.get(entity_key) {
                            local_entity_vars.insert(var_name.to_string(), entity_key.to_string());
                            let mut arg_map: BTreeMap<String, String> = BTreeMap::new();
                            for part in args_str.split(',') {
                                if let Some(colon) = part.find(':') {
                                    let k = part[..colon].trim();
                                    let v = part[colon + 1..].trim();
                                    if !k.is_empty() && !v.is_empty() {
                                        arg_map.insert(k.to_string(), v.to_string());
                                    }
                                }
                            }
                            for (fname, fty) in &entity.fields {
                                let init_expr =
                                    arg_map.get(fname).map(String::as_str).unwrap_or("0");
                                out_lines.push(format!(
                                    "{indent}var {var_name}_{fname}: {fty} = {init_expr};"
                                ));
                            }
                            handled_multi = true;
                        } else if let Some(dot_pos) = callee.find('.') {
                            let recv = callee[..dot_pos].trim();
                            let method_name = callee[dot_pos + 1..].trim();
                            if let Some(entity_name) = local_entity_vars.get(recv)
                                && let Some(entity) = p1_entities.get(entity_name)
                                && let Some(method) = entity.methods.get(method_name)
                            {
                                let arg_trimmed = args_str.trim();
                                if let Some(ref guard_raw) = method.guard_expr {
                                    let guard = ws_replace_ident_word(
                                        guard_raw,
                                        &method.param_name,
                                        arg_trimmed,
                                    );
                                    out_lines.push(format!(
                                        "{indent}let {var_name}: Int = if {guard} {{ 0 }} else {{ 1 }};"
                                    ));
                                    for (ufield, uop, urhs_raw) in &method.updates {
                                        let urhs = ws_replace_ident_word(
                                            urhs_raw,
                                            &method.param_name,
                                            arg_trimmed,
                                        );
                                        out_lines.push(format!(
                                            "{indent}{recv}_{ufield} = if {guard} {{ {recv}_{ufield} {uop} {urhs} }} else {{ {recv}_{ufield} }};"
                                        ));
                                    }
                                } else {
                                    out_lines.push(format!("{indent}let {var_name}: Int = 0;"));
                                    for (ufield, uop, urhs_raw) in &method.updates {
                                        let urhs = ws_replace_ident_word(
                                            urhs_raw,
                                            &method.param_name,
                                            arg_trimmed,
                                        );
                                        out_lines.push(format!(
                                            "{indent}{recv}_{ufield} = {recv}_{ufield} {uop} {urhs};"
                                        ));
                                    }
                                }
                                handled_multi = true;
                            }
                        }
                    }
                }

                if !handled_multi {
                    // 3b. Unwrap `std.core.outcome_rank(x)` -> `x`
                    if processed_line.contains("std.core.outcome_rank(") {
                        processed_line = unwrap_std_outcome_rank(&processed_line);
                    }

                    // 3c. Strip imported module qualifier from `<mod>.<fn>(` calls
                    for mod_alias in &imported_mods {
                        if mod_alias == "std" || mod_alias.contains('.') {
                            continue;
                        }
                        let prefix = format!("{mod_alias}.");
                        if processed_line.contains(&prefix) {
                            processed_line = processed_line.replace(&prefix, "");
                        }
                    }

                    // 3d. Rewrite `<entity_var>.<field>` -> `<entity_var>_<field>`
                    for (evar, ename) in &local_entity_vars {
                        if let Some(entity) = p1_entities.get(ename) {
                            for (fname, _) in &entity.fields {
                                let pat = format!("{evar}.{fname}");
                                let repl = format!("{evar}_{fname}");
                                if processed_line.contains(&pat) {
                                    processed_line = processed_line.replace(&pat, &repl);
                                }
                            }
                        }
                    }
                }
            }

            if !handled_multi {
                out_lines.push(processed_line);
            }

            // Update brace depth outside comments/strings via lossless scanner.
            for tok in lex_ws_lossless(raw_line) {
                if tok.is_punct("{") {
                    brace_depth += 1;
                } else if tok.is_punct("}") {
                    brace_depth = brace_depth.saturating_sub(1);
                }
            }
        }

        normalized_files.push(SourceFile {
            path: file.path.clone(),
            content: out_lines.join(
                "
",
            ),
        });
    }

    Ok(normalized_files)
}

/// Checks every resolved module's exported signatures for lower-visibility type
/// leakage (`E-VIS-ESCAPE`) via [`check_visibility_escapes`].
pub(super) fn verify_workspace_visibility_escapes(
    resolved: &ResolvedWorkspace,
) -> Result<(), Vec<UnifiedDiagnostic>> {
    let mut units: Vec<ModuleUnit> = Vec::with_capacity(resolved.units.len());

    for mod_name in resolved.units.keys() {
        let pkg = mod_name
            .split('.')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("default")
            .to_string();
        let mut symbols = Vec::new();
        let mut imports = Vec::new();

        for ((tbl_mod, _), sym) in &resolved.linked.resolved_table {
            if tbl_mod == mod_name {
                if sym.module == *mod_name {
                    let mut adjusted = sym.clone();
                    if is_private_ident(&adjusted.name) {
                        adjusted.visibility = Visibility::Private;
                    }
                    symbols.push(adjusted);
                } else {
                    imports.push((sym.module.clone(), sym.name.clone()));
                }
            }
        }

        units.push(ModuleUnit {
            name: mod_name.clone(),
            pkg,
            imports,
            symbols,
            references: Vec::new(),
        });
    }

    if let Err(escape_errs) = check_visibility_escapes(&units) {
        let diags = escape_errs
            .into_iter()
            .map(|err| {
                let owner_file = resolved
                    .units
                    .get(&err.module)
                    .map(|u| u.file.clone())
                    .unwrap_or_else(|| "<workspace>".to_string());
                UnifiedDiagnostic {
                    code: ERR_E_VIS_ESCAPE.to_string(),
                    stage: STAGE_1_2.to_string(),
                    file: owner_file,
                    line: 1,
                    col: 1,
                    message: err.to_string(),
                    derivation: vec![
                        "SPEC-M3 §2 visibility non-escape axiom: every type in an exported signature must satisfy vis(T) >= vis(item)".to_string(),
                        format!(
                            "symbol `{}::{}` ({}) exposes `{}` ({})",
                            err.module,
                            err.public_symbol,
                            err.public_visibility,
                            err.leaked_type,
                            err.leaked_visibility
                        ),
                    ],
                    witness: Some(format!(
                        "{}::{} -> {}",
                        err.module, err.public_symbol, err.leaked_type
                    )),
                    fix_hint: format!(
                        "Expose `{}` as `pub` or restrict `{}` to module-private visibility.",
                        err.leaked_type, err.public_symbol
                    ),
                }
            })
            .collect();
        return Err(diags);
    }

    Ok(())
}
