//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Cross-module generic pre-linker, monomorphization propagation, and residual
//! generic record reference normalization.

use std::collections::{BTreeMap, BTreeSet};

use crate::spine_stage1_cst_hir::SourceFile;

use super::ws_lexer::{
    WsTok, WsTokKind, WsUseStmt, is_ws_keyword, lex_ws_lossless, ws_extract_module_name,
    ws_extract_uses, ws_find_matching, ws_next_sig, ws_parse_angle_args,
};

// ============================================================================
// Cross-Module Generic Pre-Linker & Residual Generic Record Normalization
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CrossModuleGenericDecl {
    module_name: String,
    name: String,
    type_params: Vec<String>,
    raw_source: String,
    record_fields_raw: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct WorkspaceGenericRegistry {
    pub(super) generic_records: BTreeMap<String, CrossModuleGenericDecl>,
    pub(super) generic_fns: BTreeMap<String, CrossModuleGenericDecl>,
}

impl WorkspaceGenericRegistry {
    pub(super) fn is_empty(&self) -> bool {
        self.generic_records.is_empty() && self.generic_fns.is_empty()
    }

    pub(super) fn is_generic_record_or_mono(&self, name: &str) -> bool {
        if self.generic_records.contains_key(name) {
            return true;
        }
        self.generic_records
            .keys()
            .any(|base| name.starts_with(base) && name[base.len()..].starts_with("Mono"))
    }

    pub(super) fn is_generic_fn_or_mono(&self, name: &str) -> bool {
        if self.generic_fns.contains_key(name) {
            return true;
        }
        self.generic_fns
            .keys()
            .any(|base| name.starts_with(base) && name[base.len()..].starts_with("_mono_"))
    }
}

fn ws_pascal_ize(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut capitalize_next = true;
    for ch in ty.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    out
}

fn ws_mangle_generic_record_name(rec_name: &str, concrete_tys: &[String]) -> String {
    let suffix: String = concrete_tys.iter().map(|t| ws_pascal_ize(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

fn ws_split_type_args_str(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut angle: usize = 0;
    for ch in s.chars() {
        match ch {
            '<' => {
                angle += 1;
                cur.push(ch);
            }
            '>' => {
                angle = angle.saturating_sub(1);
                cur.push(ch);
            }
            ',' if angle == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let last = cur.trim().to_string();
    if !last.is_empty() {
        parts.push(last);
    }
    parts
}

fn ws_normalize_type_str(ty: &str, registry: &WorkspaceGenericRegistry) -> String {
    let trimmed = ty.trim();
    let Some(lt) = trimmed.find('<') else {
        return trimmed.to_string();
    };
    if !trimmed.ends_with('>') {
        return trimmed.to_string();
    }
    let head = trimmed[..lt].trim();
    let Some(decl) = registry.generic_records.get(head) else {
        return trimmed.to_string();
    };
    let raw_args = ws_split_type_args_str(&trimmed[lt + 1..trimmed.len() - 1]);
    if raw_args.len() != decl.type_params.len() {
        return trimmed.to_string();
    }
    let norm_args: Vec<String> = raw_args
        .iter()
        .map(|a| ws_normalize_type_str(a, registry))
        .collect();
    ws_mangle_generic_record_name(head, &norm_args)
}

fn ws_substitute_record_fields(fields_raw: &str, subst: &BTreeMap<String, String>) -> String {
    let toks = lex_ws_lossless(fields_raw);
    let mut out = String::with_capacity(fields_raw.len());
    let mut in_type = false;
    let mut angle: usize = 0;
    for tok in &toks {
        if tok.is_punct(":") && !in_type {
            in_type = true;
            out.push_str(&tok.text);
        } else if in_type && tok.is_punct("<") {
            angle += 1;
            out.push_str(&tok.text);
        } else if in_type && tok.is_punct(">") {
            angle = angle.saturating_sub(1);
            out.push_str(&tok.text);
        } else if in_type && angle == 0 && tok.is_punct(",") {
            in_type = false;
            out.push_str(&tok.text);
        } else if in_type && tok.kind == WsTokKind::Ident {
            if let Some(repl) = subst.get(&tok.text) {
                out.push_str(repl);
            } else {
                out.push_str(&tok.text);
            }
        } else {
            out.push_str(&tok.text);
        }
    }
    out
}

/// Scans a single file's top-level declarations, collecting:
///
///   `local_types`: all top-level `type` names declared in this file,
///
///   `local_fns`: all top-level `fn` names declared in this file,
///
///   `pub_generic_records`: all `pub type Name<...>` generic record declarations,
///
///   `pub_generic_fns`: all `pub fn name<...>` generic function declarations.
fn scan_file_top_level_generics(
    module_name: &str,
    src: &str,
    toks: &[WsTok],
) -> (
    BTreeSet<String>,
    BTreeSet<String>,
    Vec<CrossModuleGenericDecl>,
    Vec<CrossModuleGenericDecl>,
) {
    let mut local_types = BTreeSet::new();
    let mut local_fns = BTreeSet::new();
    let mut gen_records = Vec::new();
    let mut gen_fns = Vec::new();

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

        if brace_depth == 0 {
            let (decl_start, is_pub, kw_idx) = if toks[i].is_ident("pub") {
                match ws_next_sig(toks, i + 1) {
                    Some(next_i) => (i, true, next_i),
                    None => {
                        i += 1;
                        continue;
                    }
                }
            } else {
                (i, false, i)
            };

            if toks[kw_idx].is_ident("type") {
                if let Some(name_idx) = ws_next_sig(toks, kw_idx + 1)
                    && toks[name_idx].kind == WsTokKind::Ident
                    && !toks[name_idx].is_keyword()
                {
                    let rec_name = toks[name_idx].text.clone();
                    local_types.insert(rec_name.clone());

                    if is_pub
                        && let Some(lt_idx) = ws_next_sig(toks, name_idx + 1)
                        && toks[lt_idx].is_punct("<")
                        && let Some((type_params, gt_idx)) = ws_parse_angle_args(toks, lt_idx)
                    {
                        let valid_params = type_params.iter().all(|p| {
                            !p.is_empty()
                                && !is_ws_keyword(p)
                                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                        });
                        if valid_params
                            && let Some(eq_idx) = ws_next_sig(toks, gt_idx + 1)
                            && toks[eq_idx].is_punct("=")
                            && let Some(lb) = ws_next_sig(toks, eq_idx + 1)
                            && toks[lb].is_punct("{")
                            && let Some(rb) = ws_find_matching(toks, lb, "{", "}")
                        {
                            let end_tok = ws_next_sig(toks, rb + 1)
                                .filter(|&s| toks[s].is_punct(";"))
                                .unwrap_or(rb);
                            let raw_source =
                                src[toks[decl_start].start..toks[end_tok].end].to_string();
                            let fields_raw = src[toks[lb].end..toks[rb].start].to_string();
                            gen_records.push(CrossModuleGenericDecl {
                                module_name: module_name.to_string(),
                                name: rec_name,
                                type_params,
                                raw_source,
                                record_fields_raw: Some(fields_raw),
                            });
                            i = end_tok + 1;
                            continue;
                        }
                    }
                }
            } else if toks[kw_idx].is_ident("fn")
                && let Some(name_idx) = ws_next_sig(toks, kw_idx + 1)
                && toks[name_idx].kind == WsTokKind::Ident
                && !toks[name_idx].is_keyword()
            {
                let fn_name = toks[name_idx].text.clone();
                local_fns.insert(fn_name.clone());

                if is_pub
                    && let Some(lt_idx) = ws_next_sig(toks, name_idx + 1)
                    && toks[lt_idx].is_punct("<")
                    && let Some((type_params, gt_idx)) = ws_parse_angle_args(toks, lt_idx)
                {
                    let valid_params = type_params.iter().all(|p| {
                        !p.is_empty()
                            && !is_ws_keyword(p)
                            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    });
                    if valid_params
                        && let Some(lp) = ws_next_sig(toks, gt_idx + 1)
                        && toks[lp].is_punct("(")
                        && let Some(rp) = ws_find_matching(toks, lp, "(", ")")
                    {
                        let mut scan = rp + 1;
                        let mut body_lb = None;
                        while scan < toks.len() {
                            if toks[scan].is_punct("{") {
                                body_lb = Some(scan);
                                break;
                            }
                            if toks[scan].is_punct(";") {
                                break;
                            }
                            scan += 1;
                        }
                        if let Some(lb) = body_lb
                            && let Some(rb) = ws_find_matching(toks, lb, "{", "}")
                        {
                            let raw_source = src[toks[decl_start].start..toks[rb].end].to_string();
                            gen_fns.push(CrossModuleGenericDecl {
                                module_name: module_name.to_string(),
                                name: fn_name,
                                type_params,
                                raw_source,
                                record_fields_raw: None,
                            });
                            i = rb + 1;
                            continue;
                        }
                    }
                }
            }
        }

        i += 1;
    }

    (local_types, local_fns, gen_records, gen_fns)
}

fn collect_non_header_idents(toks: &[WsTok], uses: &[WsUseStmt]) -> BTreeSet<String> {
    let mut idents = BTreeSet::new();
    for tok in toks {
        if tok.kind != WsTokKind::Ident || tok.is_keyword() {
            continue;
        }
        let inside_use = uses
            .iter()
            .any(|u| tok.start >= u.start_byte && tok.end <= u.end_byte);
        if !inside_use {
            idents.insert(tok.text.clone());
        }
    }
    idents
}

/// Deterministic workspace pre-linker that propagates cross-module `pub type Name<...>`
/// and `pub fn name<...>` generic templates into downstream importing modules before
/// per-file [`desugar_surface_gift`] monomorphization.
pub fn propagate_cross_module_generics(files: &[SourceFile]) -> Vec<SourceFile> {
    propagate_cross_module_generics_with_meta(files).0
}

pub(super) fn propagate_cross_module_generics_with_meta(
    files: &[SourceFile],
) -> (Vec<SourceFile>, WorkspaceGenericRegistry) {
    struct FileScan {
        module_name: String,
        uses: Vec<WsUseStmt>,
        local_types: BTreeSet<String>,
        local_fns: BTreeSet<String>,
        referenced_idents: BTreeSet<String>,
    }

    let mut scans = Vec::with_capacity(files.len());
    let mut rec_candidates: BTreeMap<String, Vec<CrossModuleGenericDecl>> = BTreeMap::new();
    let mut fn_candidates: BTreeMap<String, Vec<CrossModuleGenericDecl>> = BTreeMap::new();

    for file in files {
        let toks = lex_ws_lossless(&file.content);
        let module_name = ws_extract_module_name(file, &toks);
        let uses = ws_extract_uses(&toks);
        let (local_types, local_fns, gen_recs, gen_fns) =
            scan_file_top_level_generics(&module_name, &file.content, &toks);
        let referenced_idents = collect_non_header_idents(&toks, &uses);

        for decl in gen_recs {
            rec_candidates
                .entry(decl.name.clone())
                .or_default()
                .push(decl);
        }
        for decl in gen_fns {
            fn_candidates
                .entry(decl.name.clone())
                .or_default()
                .push(decl);
        }

        scans.push(FileScan {
            module_name,
            uses,
            local_types,
            local_fns,
            referenced_idents,
        });
    }

    // Only register uniquely declared cross-module `pub` generics so genuine
    // duplicate declarations across modules still trigger `ERR_PKG_SYMBOL_COLLISION`.
    let mut registry = WorkspaceGenericRegistry::default();
    for (name, decls) in rec_candidates {
        if decls.len() == 1
            && let Some(decl) = decls.into_iter().next()
        {
            registry.generic_records.insert(name, decl);
        }
    }
    for (name, decls) in fn_candidates {
        if decls.len() == 1
            && let Some(decl) = decls.into_iter().next()
        {
            registry.generic_fns.insert(name, decl);
        }
    }

    if registry.is_empty() {
        return (files.to_vec(), registry);
    }

    let mut propagated = Vec::with_capacity(files.len());

    for (file, scan) in files.iter().zip(scans.iter()) {
        // Collect all modules imported by this file (either `use M;` or `use M.sym;`).
        let mut imported_modules: BTreeSet<String> = BTreeSet::new();
        let mut whole_module_uses: BTreeSet<String> = BTreeSet::new();
        for u in &scan.uses {
            let full = u.path.join(".");
            imported_modules.insert(full.clone());
            if u.path.len() == 1 {
                whole_module_uses.insert(full);
            } else if u.path.len() >= 2 {
                let prefix = u.path[..u.path.len() - 1].join(".");
                imported_modules.insert(prefix);
            }
        }

        // Seed injected generic records & functions referenced in this file from imported modules.
        let mut injected_recs: BTreeSet<String> = BTreeSet::new();
        let mut injected_fns: BTreeSet<String> = BTreeSet::new();

        for (rec_name, decl) in &registry.generic_records {
            if decl.module_name != scan.module_name
                && imported_modules.contains(&decl.module_name)
                && !scan.local_types.contains(rec_name)
                && scan.referenced_idents.contains(rec_name)
            {
                injected_recs.insert(rec_name.clone());
            }
        }
        for (fn_name, decl) in &registry.generic_fns {
            if decl.module_name != scan.module_name
                && imported_modules.contains(&decl.module_name)
                && !scan.local_fns.contains(fn_name)
                && scan.referenced_idents.contains(fn_name)
            {
                injected_fns.insert(fn_name.clone());
            }
        }

        // Fixed-point transitive closure: if an injected generic fn/record references
        // another generic record/fn (e.g. `pick_first<A, B>(p: Pair<A, B>)`), inject it too.
        loop {
            let mut added = false;
            let mut newly_referenced: BTreeSet<String> = BTreeSet::new();
            let mut active_modules: BTreeSet<String> = imported_modules.clone();

            for rname in &injected_recs {
                if let Some(decl) = registry.generic_records.get(rname) {
                    active_modules.insert(decl.module_name.clone());
                    for tok in lex_ws_lossless(&decl.raw_source) {
                        if tok.kind == WsTokKind::Ident && !tok.is_keyword() {
                            newly_referenced.insert(tok.text);
                        }
                    }
                }
            }
            for fname in &injected_fns {
                if let Some(decl) = registry.generic_fns.get(fname) {
                    active_modules.insert(decl.module_name.clone());
                    for tok in lex_ws_lossless(&decl.raw_source) {
                        if tok.kind == WsTokKind::Ident && !tok.is_keyword() {
                            newly_referenced.insert(tok.text);
                        }
                    }
                }
            }

            for ident in &newly_referenced {
                if let Some(decl) = registry.generic_records.get(ident)
                    && decl.module_name != scan.module_name
                    && active_modules.contains(&decl.module_name)
                    && !scan.local_types.contains(ident)
                    && injected_recs.insert(ident.clone())
                {
                    added = true;
                }
                if let Some(decl) = registry.generic_fns.get(ident)
                    && decl.module_name != scan.module_name
                    && active_modules.contains(&decl.module_name)
                    && !scan.local_fns.contains(ident)
                    && injected_fns.insert(ident.clone())
                {
                    added = true;
                }
            }

            if !added {
                break;
            }
        }

        // Rewrite qualified `use M.sym;` -> `use M;` (deduplicated) ONLY when `sym` is a
        // verified `pub` generic in `M`, so Stage 1-2 linking still establishes the `M -> file`
        // topological edge even when `M` specialized `sym` into mangled names.
        let mut use_rewrites: Vec<(usize, usize, String)> = Vec::new();
        let mut emitted_whole_uses = whole_module_uses;
        for u in &scan.uses {
            if u.path.len() >= 2 {
                let prefix = u.path[..u.path.len() - 1].join(".");
                let sym = &u.path[u.path.len() - 1];
                let is_pub_generic_rec = registry
                    .generic_records
                    .get(sym)
                    .is_some_and(|d| d.module_name == prefix);
                let is_pub_generic_fn = registry
                    .generic_fns
                    .get(sym)
                    .is_some_and(|d| d.module_name == prefix);
                if is_pub_generic_rec || is_pub_generic_fn {
                    let replacement = if emitted_whole_uses.insert(prefix.clone()) {
                        format!("use {prefix};")
                    } else {
                        String::new()
                    };
                    use_rewrites.push((u.start_byte, u.end_byte, replacement));
                }
            }
        }

        let mut updated = if use_rewrites.is_empty() {
            file.content.clone()
        } else {
            let mut out = String::with_capacity(file.content.len());
            let mut cursor: usize = 0;
            for (s, e, repl) in use_rewrites {
                if s >= cursor && e <= file.content.len() {
                    out.push_str(&file.content[cursor..s]);
                    out.push_str(&repl);
                    cursor = e;
                }
            }
            out.push_str(&file.content[cursor..]);
            out
        };

        if !injected_recs.is_empty() || !injected_fns.is_empty() {
            if !updated.ends_with('\n') {
                updated.push('\n');
            }
            for rname in &injected_recs {
                if let Some(decl) = registry.generic_records.get(rname) {
                    updated.push('\n');
                    updated.push_str(&decl.raw_source);
                    updated.push('\n');
                }
            }
            for fname in &injected_fns {
                if let Some(decl) = registry.generic_fns.get(fname) {
                    updated.push('\n');
                    updated.push_str(&decl.raw_source);
                    updated.push('\n');
                }
            }
        }

        propagated.push(SourceFile {
            path: file.path.clone(),
            content: updated,
        });
    }

    (propagated, registry)
}

/// Normalizes any residual `GenericRec<ConcreteArgs>` type references produced when
/// Pass 6 (`desugar_generic_functions`) specializes a generic function whose signature
/// referenced a generic record template (e.g. `pick_first<A, B>(p: Pair<A, B>)` ->
/// `pick_first_mono_int_bool(p: Pair<Int, Bool>)` -> `p: PairMonoIntBool`), synthesizing
/// any missing concrete record declaration deterministically.
pub(super) fn normalize_residual_generic_record_refs(
    src: &str,
    registry: &WorkspaceGenericRegistry,
) -> String {
    if registry.generic_records.is_empty() {
        return src.to_string();
    }

    let toks = lex_ws_lossless(src);

    // Collect concrete `type Name =` declarations already present in `src`.
    let mut existing_records: BTreeSet<String> = BTreeSet::new();
    let mut idx: usize = 0;
    let mut brace_depth: usize = 0;
    while idx < toks.len() {
        if toks[idx].is_punct("{") {
            brace_depth += 1;
        } else if toks[idx].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        } else if brace_depth == 0
            && toks[idx].is_ident("type")
            && let Some(name_idx) = ws_next_sig(&toks, idx + 1)
            && toks[name_idx].kind == WsTokKind::Ident
            && !toks[name_idx].is_keyword()
        {
            existing_records.insert(toks[name_idx].text.clone());
        }
        idx += 1;
    }

    let mut out = String::with_capacity(src.len());
    let mut new_record_decls: BTreeMap<String, String> = BTreeMap::new();
    let mut changed = false;
    let mut i: usize = 0;

    while i < toks.len() {
        if toks[i].kind == WsTokKind::Ident
            && !toks[i].is_keyword()
            && let Some(decl) = registry.generic_records.get(&toks[i].text)
            && let Some(lt_idx) = ws_next_sig(&toks, i + 1)
            && toks[lt_idx].is_punct("<")
            && let Some((raw_args, gt_idx)) = ws_parse_angle_args(&toks, lt_idx)
            && raw_args.len() == decl.type_params.len()
        {
            let norm_args: Vec<String> = raw_args
                .iter()
                .map(|a| ws_normalize_type_str(a, registry))
                .collect();
            let mangled = ws_mangle_generic_record_name(&decl.name, &norm_args);
            out.push_str(&mangled);
            changed = true;

            if !existing_records.contains(&mangled)
                && !new_record_decls.contains_key(&mangled)
                && let Some(fields_raw) = &decl.record_fields_raw
            {
                let mut subst = BTreeMap::new();
                for (tp, arg) in decl.type_params.iter().zip(norm_args.iter()) {
                    subst.insert(tp.clone(), arg.clone());
                }
                let spec_fields = ws_substitute_record_fields(fields_raw, &subst);
                let normalized_fields =
                    normalize_residual_generic_record_refs(&spec_fields, registry);
                new_record_decls.insert(
                    mangled.clone(),
                    format!("pub type {mangled} = {{{normalized_fields}}};"),
                );
            }

            i = gt_idx + 1;
            continue;
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    if !changed {
        return src.to_string();
    }

    if !new_record_decls.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        for decl_src in new_record_decls.values() {
            out.push('\n');
            out.push_str(decl_src);
            out.push('\n');
        }
    }

    out
}
