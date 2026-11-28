// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)

//! Pass 2.5: Generic record monomorphization (`type Pair<A, B> = { ... };`)
//! for [`crate::surface_desugarer`].

use std::collections::{BTreeMap, BTreeSet};

use super::super::desugar_types::{
    FileDecls, RawKind, RawTok, count_token_newlines, diag, find_matching_delim,
    find_top_level_punct, lex_lossless, next_sig, pad_newlines, prev_sig, render_tokens,
    split_top_level_by_punct, split_top_level_semis,
};
use super::helpers::{
    bind_type_pattern, collect_record_field_types, extract_ret_ty_str, find_stmt_eq_and_semi,
    parse_explicit_type_args, parse_fn_params, resolve_field_access_chain, split_type_args_str,
    substitute_params_tokens, substitute_type_str,
};

// ============================================================================
// Pass 2.5: Generic Record Monomorphization (`type Pair<A, B> = { ... };`)
// ============================================================================

use crate::diagnostic_catalog_ssot::ERR_E_TYP_POLY_RECURSION;

const ERR_E_TYP_GENERIC_ARITY: &str = "E-TYP-GENERIC-ARITY";
const ERR_E_TYP_GENERIC_INFER: &str = "E-TYP-GENERIC-INFER";

const MAX_MONO_INSTANTIATIONS_PER_REC: usize = 64;

#[derive(Debug, Clone)]
struct GenericRecordTemplate {
    name: String,
    is_pub: bool,
    decl_end_incl: usize,
    type_params: Vec<String>,
    fields: Vec<(String, String)>,
    fields_toks: Vec<RawTok>,
    has_trailing_semi: bool,
}

enum RecTopSegment {
    Text(String),
    Template {
        rec_name: String,
        orig_newlines: usize,
    },
}

struct RecordMonoContext<'a> {
    decls: &'a FileDecls,
    templates: &'a BTreeMap<String, GenericRecordTemplate>,
    fn_rets: BTreeMap<String, String>,
    record_field_types: BTreeMap<(String, String), String>,
    known_concrete_records: BTreeSet<String>,
    mangled_to_args: BTreeMap<String, (String, Vec<String>)>,
    instantiations: BTreeSet<(String, Vec<String>)>,
    worklist: Vec<(String, Vec<String>)>,
    specialized_records: BTreeMap<(String, Vec<String>), String>,
}

fn pascal_ize(ty: &str) -> String {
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

/// Deterministic PascalCase mangled name for generic record specializations
/// (e.g. `BoxedMonoInt`, `PairMonoIntBool`) so `rustc -D non_camel_case_types`
/// emits zero warnings.
fn mangle_generic_record_name(rec_name: &str, concrete_tys: &[String]) -> String {
    let suffix: String = concrete_tys.iter().map(|t| pascal_ize(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

fn normalize_generic_record_type_str(
    ty: &str,
    templates: &BTreeMap<String, GenericRecordTemplate>,
) -> String {
    let trimmed = ty.trim();
    let Some(lt) = trimmed.find('<') else {
        return trimmed.to_string();
    };
    if !trimmed.ends_with('>') {
        return trimmed.to_string();
    }
    let head = trimmed[..lt].trim();
    let Some(tmpl) = templates.get(head) else {
        return trimmed.to_string();
    };
    let raw_args = split_type_args_str(&trimmed[lt + 1..trimmed.len() - 1]);
    if raw_args.len() != tmpl.type_params.len() {
        return trimmed.to_string();
    }
    let norm_args: Vec<String> = raw_args
        .iter()
        .map(|a| normalize_generic_record_type_str(a, templates))
        .collect();
    mangle_generic_record_name(head, &norm_args)
}

fn type_str_mentions_any_tp(ty: &str, tps: &BTreeSet<String>) -> bool {
    if tps.is_empty() {
        return false;
    }
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    while i < len {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if tps.contains(&ty[start..i]) {
                return true;
            }
        } else {
            let c = ty[i..].chars().next().unwrap_or(' ');
            i += c.len_utf8();
        }
    }
    false
}

impl<'a> RecordMonoContext<'a> {
    fn request_instantiation(
        &mut self,
        rec_name: &str,
        concrete_tys: Vec<String>,
        line: usize,
        col: usize,
    ) -> Result<String, String> {
        let mangled = mangle_generic_record_name(rec_name, &concrete_tys);
        let key = (rec_name.to_string(), concrete_tys.clone());
        if !self.instantiations.contains(&key) {
            let count_for_rec = self
                .instantiations
                .iter()
                .filter(|(n, _)| n == rec_name)
                .count();
            if count_for_rec >= MAX_MONO_INSTANTIATIONS_PER_REC {
                return Err(diag(
                    ERR_E_TYP_POLY_RECURSION,
                    format!(
                        "monomorphization limit ({MAX_MONO_INSTANTIATIONS_PER_REC}) exceeded for generic record `{rec_name}`"
                    ),
                    line,
                    col,
                ));
            }
            self.known_concrete_records.insert(mangled.clone());
            self.mangled_to_args.insert(
                mangled.clone(),
                (rec_name.to_string(), concrete_tys.clone()),
            );
            if let Some(tmpl) = self.templates.get(rec_name) {
                let mut subst = BTreeMap::new();
                for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
                    subst.insert(tp.clone(), concrete.clone());
                }
                for (fname, fty) in &tmpl.fields {
                    let sub_fty = substitute_type_str(fty, &subst);
                    let norm_fty = normalize_generic_record_type_str(&sub_fty, self.templates);
                    self.record_field_types
                        .insert((mangled.clone(), fname.clone()), norm_fty);
                }
            }
            self.instantiations.insert(key.clone());
            self.worklist.push(key);
        }
        Ok(mangled)
    }
}

fn infer_record_expr_type(
    expr_toks: &[RawTok],
    var_types: &BTreeMap<String, String>,
    ctx: &RecordMonoContext<'_>,
) -> Option<String> {
    let first = next_sig(expr_toks, 0)?;
    let last = prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    if slice[0].is_punct("(")
        && slice[slice.len() - 1].is_punct(")")
        && let Some(rp) = find_matching_delim(slice, 0, "(", ")")
        && rp == slice.len() - 1
    {
        return infer_record_expr_type(&slice[1..rp], var_types, ctx);
    }

    let mut paren: usize = 0;
    let mut brace: usize = 0;
    let mut has_cmp = false;
    let mut has_arith = false;
    let mut idx: usize = 0;
    while idx < slice.len() {
        let t = &slice[idx];
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 && t.kind == RawKind::Punct {
            if t.is_punct("<") {
                let is_generic_args = prev_sig(slice, idx)
                    .is_some_and(|p| slice[p].kind == RawKind::Ident && !slice[p].is_keyword())
                    && parse_explicit_type_args(slice, idx).is_some_and(|(_, gt)| {
                        next_sig(slice, gt + 1).is_some_and(|after| {
                            slice[after].is_punct("(") || slice[after].is_punct("{")
                        })
                    });
                if is_generic_args && let Some((_, gt)) = parse_explicit_type_args(slice, idx) {
                    idx = gt + 1;
                    continue;
                }
                has_cmp = true;
            } else if matches!(t.text.as_str(), "==" | "!=" | "<=" | ">" | ">=") {
                has_cmp = true;
            } else if idx > 0 && matches!(t.text.as_str(), "+" | "-" | "*" | "+?" | "-?" | "*?") {
                has_arith = true;
            }
        }
        idx += 1;
    }
    if has_cmp {
        return Some("Bool".to_string());
    }
    if has_arith {
        return Some("Int".to_string());
    }

    if slice[0].is_punct("-") {
        return Some("Int".to_string());
    }

    if slice.len() == 1 {
        let t = &slice[0];
        return match t.kind {
            RawKind::Number => Some("Int".to_string()),
            RawKind::StrLit => Some("String".to_string()),
            RawKind::Ident if t.text == "true" || t.text == "false" => Some("Bool".to_string()),
            RawKind::Ident => var_types.get(&t.text).cloned(),
            _ => None,
        };
    }

    if slice[0].is_punct("{")
        && let Some(rb) = find_matching_delim(slice, 0, "{", "}")
        && rb == slice.len() - 1
    {
        let stmts = split_top_level_semis(&slice[1..rb]);
        if let Some(tail) = stmts.last() {
            return infer_record_expr_type(tail, var_types, ctx);
        }
    }

    if slice[0].is_ident("if") {
        let mut cursor: usize = 1;
        let mut p_depth: usize = 0;
        while cursor < slice.len() {
            if slice[cursor].is_punct("(") {
                p_depth += 1;
            } else if slice[cursor].is_punct(")") {
                p_depth = p_depth.saturating_sub(1);
            } else if p_depth == 0 && slice[cursor].is_punct("{") {
                if let Some(rb) = find_matching_delim(slice, cursor, "{", "}") {
                    return infer_record_expr_type(&slice[cursor..=rb], var_types, ctx);
                }
                break;
            }
            cursor += 1;
        }
    }

    if slice[0].is_ident("match") {
        let mut cursor: usize = 1;
        let mut p_depth: usize = 0;
        while cursor < slice.len() {
            if slice[cursor].is_punct("(") {
                p_depth += 1;
            } else if slice[cursor].is_punct(")") {
                p_depth = p_depth.saturating_sub(1);
            } else if p_depth == 0 && slice[cursor].is_punct("{") {
                if let Some(rb) = find_matching_delim(slice, cursor, "{", "}") {
                    let arms = split_top_level_by_punct(&slice[cursor + 1..rb], ",");
                    if let Some(&(as_, ae)) = arms.first() {
                        let arm = &slice[cursor + 1 + as_..cursor + 1 + ae];
                        if let Some(arrow) = find_top_level_punct(arm, "=>") {
                            return infer_record_expr_type(&arm[arrow + 1..], var_types, ctx);
                        }
                    }
                }
                break;
            }
            cursor += 1;
        }
    }

    if slice[0].kind == RawKind::Ident && !slice[0].is_keyword() {
        let head = &slice[0].text;
        if let Some(next) = next_sig(slice, 1) {
            if slice[next].is_punct("{") && ctx.known_concrete_records.contains(head) {
                if let Some(rb) = find_matching_delim(slice, next, "{", "}") {
                    return resolve_field_access_chain(slice, rb, head, &ctx.record_field_types);
                }
                return Some(head.clone());
            }
            if (slice[next].is_punct(".") || slice[next].is_punct("::"))
                && ctx.decls.enums.contains_key(head)
            {
                return Some(head.clone());
            }
            if slice[next].is_punct("(")
                && let Some(ret) = ctx.fn_rets.get(head)
            {
                let norm_ret = normalize_generic_record_type_str(ret, ctx.templates);
                if let Some(rp) = find_matching_delim(slice, next, "(", ")") {
                    return resolve_field_access_chain(
                        slice,
                        rp,
                        &norm_ret,
                        &ctx.record_field_types,
                    );
                }
                return Some(norm_ret);
            }
            if slice[next].is_punct(".")
                && let Some(base_ty) = var_types.get(head)
            {
                return resolve_field_access_chain(slice, 0, base_ty, &ctx.record_field_types);
            }
        }
    }

    None
}

fn rewrite_record_type_str(
    ty: &str,
    in_scope_tps: &BTreeSet<String>,
    ctx: &mut RecordMonoContext<'_>,
) -> Result<String, String> {
    let toks = lex_lossless(ty)?;
    let empty_vars = BTreeMap::new();
    let rewritten = rewrite_record_slice(&toks, &empty_vars, in_scope_tps, ctx)?;
    Ok(rewritten.trim().to_string())
}

fn rewrite_record_slice(
    toks: &[RawTok],
    outer_vars: &BTreeMap<String, String>,
    in_scope_tps: &BTreeSet<String>,
    ctx: &mut RecordMonoContext<'_>,
) -> Result<String, String> {
    let mut var_types = outer_vars.clone();
    let mut out = String::new();
    let mut i: usize = 0;

    while i < toks.len() {
        // Track `let name [: Ty] = rhs;` and `var name [: Ty] = rhs;`
        if (toks[i].is_ident("let") || toks[i].is_ident("var"))
            && let Some(name_idx) = next_sig(toks, i + 1)
            && toks[name_idx].kind == RawKind::Ident
            && !toks[name_idx].is_keyword()
            && let Some((eq_idx, semi_idx)) = find_stmt_eq_and_semi(toks, name_idx + 1)
        {
            let var_name = toks[name_idx].text.clone();
            let colon_opt = next_sig(toks, name_idx + 1)
                .filter(|&c_idx| c_idx < eq_idx && toks[c_idx].is_punct(":"));

            let (header_rewritten, explicit_ty) = if let Some(c_idx) = colon_opt {
                let ty_rewritten =
                    rewrite_record_slice(&toks[c_idx + 1..eq_idx], &var_types, in_scope_tps, ctx)?;
                let trimmed_ty = ty_rewritten.trim().to_string();
                let header = format!(
                    "{}{}{}",
                    render_tokens(&toks[i..=c_idx]),
                    ty_rewritten,
                    toks[eq_idx].text
                );
                let opt_ty = if trimmed_ty.is_empty() {
                    None
                } else {
                    Some(trimmed_ty)
                };
                (header, opt_ty)
            } else {
                (render_tokens(&toks[i..=eq_idx]), None)
            };

            let rhs_rewritten =
                rewrite_record_slice(&toks[eq_idx + 1..semi_idx], &var_types, in_scope_tps, ctx)?;

            if let Some(ty) = explicit_ty {
                var_types.insert(var_name, ty);
            } else if let Ok(rhs_toks) = lex_lossless(&rhs_rewritten)
                && let Some(inferred) = infer_record_expr_type(&rhs_toks, &var_types, ctx)
            {
                var_types.insert(var_name, inferred);
            }

            out.push_str(&header_rewritten);
            out.push_str(&rhs_rewritten);
            out.push_str(&toks[semi_idx].text);
            i = semi_idx + 1;
            continue;
        }

        // Track `for v in ...`
        if toks[i].is_ident("for") {
            if let Some(v_idx) = next_sig(toks, i + 1)
                && toks[v_idx].kind == RawKind::Ident
                && !toks[v_idx].is_keyword()
            {
                var_types.insert(toks[v_idx].text.clone(), "Int".to_string());
            }
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        // Recurse into `{ ... }` blocks with a cloned lexical scope
        if toks[i].is_punct("{")
            && let Some(rb) = find_matching_delim(toks, i, "{", "}")
        {
            out.push_str(&toks[i].text);
            let inner_out = rewrite_record_slice(&toks[i + 1..rb], &var_types, in_scope_tps, ctx)?;
            out.push_str(&inner_out);
            out.push_str(&toks[rb].text);
            i = rb + 1;
            continue;
        }

        // Generic record reference: `RecName<Arg1, ...>` (type annotation or explicit construction)
        // or inferred construction `RecName { field: expr, ... }`
        if toks[i].kind == RawKind::Ident
            && !toks[i].is_keyword()
            && ctx.templates.contains_key(&toks[i].text)
        {
            let is_member_or_decl = prev_sig(toks, i).is_some_and(|p| {
                toks[p].is_punct(".") || toks[p].is_punct("::") || toks[p].is_ident("type")
            });

            if !is_member_or_decl && let Some(next_idx) = next_sig(toks, i + 1) {
                // Explicit type arguments: `RecName<T1, T2>` (optionally followed by `{ ... }`)
                if toks[next_idx].is_punct("<")
                    && let Some((raw_args, gt_idx)) = parse_explicit_type_args(toks, next_idx)
                {
                    let tmpl = ctx.templates[&toks[i].text].clone();
                    let mut resolved_args = Vec::with_capacity(raw_args.len());
                    for raw in &raw_args {
                        resolved_args.push(rewrite_record_type_str(raw, in_scope_tps, ctx)?);
                    }

                    if resolved_args.len() != tmpl.type_params.len() {
                        return Err(diag(
                            ERR_E_TYP_GENERIC_ARITY,
                            format!(
                                "generic record `{}` expects {} type argument(s), found {}",
                                tmpl.name,
                                tmpl.type_params.len(),
                                resolved_args.len()
                            ),
                            toks[i].line,
                            toks[i].col,
                        ));
                    }

                    if resolved_args
                        .iter()
                        .any(|a| type_str_mentions_any_tp(a, in_scope_tps))
                    {
                        out.push_str(&format!("{}<{}>", tmpl.name, resolved_args.join(", ")));
                        i = gt_idx + 1;
                        continue;
                    }

                    let mangled = ctx.request_instantiation(
                        &tmpl.name,
                        resolved_args,
                        toks[i].line,
                        toks[i].col,
                    )?;
                    out.push_str(&mangled);
                    i = gt_idx + 1;
                    continue;
                }

                // Inferred record construction: `RecName { f1: e1, f2: e2 }`
                if toks[next_idx].is_punct("{")
                    && let Some(rb) = find_matching_delim(toks, next_idx, "{", "}")
                {
                    let tmpl = ctx.templates[&toks[i].text].clone();
                    let fields_inner = &toks[next_idx + 1..rb];
                    let entry_ranges = split_top_level_by_punct(fields_inner, ",");

                    let mut rewritten_entries = Vec::with_capacity(entry_ranges.len());
                    let mut inferred_map: BTreeMap<String, String> = BTreeMap::new();

                    for &(es, ee) in &entry_ranges {
                        let entry = &fields_inner[es..ee];
                        let Some(first_e) = next_sig(entry, 0) else {
                            rewritten_entries.push(render_tokens(entry));
                            continue;
                        };

                        // Spread entry `..base`
                        if entry[first_e].is_punct("..") {
                            let base_rewritten = rewrite_record_slice(
                                &entry[first_e + 1..],
                                &var_types,
                                in_scope_tps,
                                ctx,
                            )?;
                            if let Ok(base_toks) = lex_lossless(&base_rewritten)
                                && let Some(base_ty) =
                                    infer_record_expr_type(&base_toks, &var_types, ctx)
                                && let Some((orig_rec, orig_args)) =
                                    ctx.mangled_to_args.get(&base_ty)
                                && orig_rec == &tmpl.name
                            {
                                for (tp, concrete) in tmpl.type_params.iter().zip(orig_args.iter())
                                {
                                    inferred_map
                                        .entry(tp.clone())
                                        .or_insert_with(|| concrete.clone());
                                }
                            }
                            rewritten_entries.push(format!(
                                "{}{}",
                                render_tokens(&entry[..=first_e]),
                                base_rewritten
                            ));
                            continue;
                        }

                        // Named field entry `fname: val_expr`
                        if entry[first_e].kind == RawKind::Ident
                            && !entry[first_e].is_keyword()
                            && let Some(colon_idx) = next_sig(entry, first_e + 1)
                            && entry[colon_idx].is_punct(":")
                        {
                            let fname = &entry[first_e].text;
                            let val_rewritten = rewrite_record_slice(
                                &entry[colon_idx + 1..],
                                &var_types,
                                in_scope_tps,
                                ctx,
                            )?;
                            if let Some((_, declared_fty)) =
                                tmpl.fields.iter().find(|(f, _)| f == fname)
                                && let Ok(val_toks) = lex_lossless(&val_rewritten)
                                && let Some(val_ty) =
                                    infer_record_expr_type(&val_toks, &var_types, ctx)
                            {
                                bind_type_pattern(
                                    declared_fty,
                                    &val_ty,
                                    &tmpl.type_params,
                                    &mut inferred_map,
                                );
                            }
                            rewritten_entries.push(format!(
                                "{}{}",
                                render_tokens(&entry[..=colon_idx]),
                                val_rewritten
                            ));
                            continue;
                        }

                        rewritten_entries.push(rewrite_record_slice(
                            entry,
                            &var_types,
                            in_scope_tps,
                            ctx,
                        )?);
                    }

                    let mut concrete_tys = Vec::with_capacity(tmpl.type_params.len());
                    for tp in &tmpl.type_params {
                        if let Some(ty) = inferred_map.get(tp) {
                            concrete_tys.push(ty.clone());
                        } else {
                            return Err(diag(
                                ERR_E_TYP_GENERIC_INFER,
                                format!(
                                    "could not infer type parameter `{tp}` in construction of generic record `{}`",
                                    tmpl.name
                                ),
                                toks[i].line,
                                toks[i].col,
                            ));
                        }
                    }

                    let mangled = ctx.request_instantiation(
                        &tmpl.name,
                        concrete_tys,
                        toks[i].line,
                        toks[i].col,
                    )?;
                    out.push_str(&format!(
                        "{mangled}{}{{{}}}",
                        render_tokens(&toks[i + 1..next_idx]),
                        rewritten_entries.join(",")
                    ));
                    i = rb + 1;
                    continue;
                }
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok(out)
}

fn specialize_record_template(
    tmpl: &GenericRecordTemplate,
    concrete_name: &str,
    subst: &BTreeMap<String, String>,
    ctx: &mut RecordMonoContext<'_>,
) -> Result<String, String> {
    let raw_fields = substitute_params_tokens(&tmpl.fields_toks, subst);
    let field_toks = lex_lossless(&raw_fields)?;
    let empty_vars = BTreeMap::new();
    let empty_tps = BTreeSet::new();
    let spec_fields = rewrite_record_slice(&field_toks, &empty_vars, &empty_tps, ctx)?;
    let vis = if tmpl.is_pub { "pub " } else { "" };
    let semi = if tmpl.has_trailing_semi { ";" } else { "" };
    Ok(format!(
        "{vis}type {concrete_name} = {{{spec_fields}}}{semi}"
    ))
}

pub(in crate::surface_desugarer) fn collect_generic_record_names(
    toks: &[RawTok],
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut i = 0usize;
    let mut brace_depth = 0usize;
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
            && let Some(name_idx) = next_sig(toks, i + 1)
            && toks[name_idx].kind == RawKind::Ident
            && !toks[name_idx].is_keyword()
            && let Some(lt_idx) = next_sig(toks, name_idx + 1)
            && toks[lt_idx].is_punct("<")
        {
            let mut j = lt_idx + 1;
            let mut depth = 1usize;
            while j < toks.len() && depth > 0 {
                if toks[j].is_punct("<") {
                    depth += 1;
                } else if toks[j].is_punct(">") {
                    depth -= 1;
                }
                j += 1;
            }
            if depth == 0
                && let Some(eq_idx) = next_sig(toks, j)
                && toks[eq_idx].is_punct("=")
                && let Some(rhs_idx) = next_sig(toks, eq_idx + 1)
                && toks[rhs_idx].is_punct("{")
            {
                names.insert(toks[name_idx].text.clone());
            }
        }
        i += 1;
    }
    names
}

pub(in crate::surface_desugarer) fn rewrite_concrete_generic_record_refs(
    toks: &[RawTok],
    known_records: &BTreeSet<String>,
) -> (String, bool) {
    let mut out = String::new();
    let mut changed = false;
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind == RawKind::Ident
            && known_records.contains(&toks[i].text)
            && let Some(lt_idx) = next_sig(toks, i + 1)
            && toks[lt_idx].is_punct("<")
        {
            let mut j = lt_idx + 1;
            let mut depth = 1usize;
            let mut args: Vec<String> = Vec::new();
            let mut cur = String::new();
            let mut valid = true;
            while j < toks.len() && depth > 0 {
                if toks[j].is_punct("<") {
                    depth += 1;
                    cur.push('<');
                } else if toks[j].is_punct(">") {
                    depth -= 1;
                    if depth > 0 {
                        cur.push('>');
                    }
                } else if toks[j].is_punct(",") && depth == 1 {
                    let trimmed = cur.trim().to_string();
                    if trimmed.is_empty() {
                        valid = false;
                        break;
                    }
                    args.push(trimmed);
                    cur.clear();
                } else if !toks[j].is_trivia() {
                    if toks[j].is_punct(";") || toks[j].is_punct("{") || toks[j].is_punct("}") {
                        valid = false;
                        break;
                    }
                    cur.push_str(&toks[j].text);
                }
                j += 1;
            }
            if valid && depth == 0 {
                let trimmed = cur.trim().to_string();
                if !trimmed.is_empty() {
                    args.push(trimmed);
                }
                if !args.is_empty() {
                    let mangled = mangle_generic_record_name(&toks[i].text, &args);
                    out.push_str(&mangled);
                    changed = true;
                    i = j;
                    continue;
                }
            }
        }
        out.push_str(&toks[i].text);
        i += 1;
    }
    (out, changed)
}

pub(in crate::surface_desugarer) fn desugar_generic_records(
    toks: &[RawTok],
    decls: &FileDecls,
) -> Result<(String, bool), String> {
    let mut templates: BTreeMap<String, GenericRecordTemplate> = BTreeMap::new();
    let mut template_by_start: BTreeMap<usize, String> = BTreeMap::new();
    let mut fn_rets: BTreeMap<String, String> = BTreeMap::new();

    // Step A: Scan top-level generic record declarations and non-generic function return types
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
            let (decl_start, is_pub, type_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_t) = next_sig(toks, i + 1) {
                    if toks[next_t].is_ident("type") {
                        (i, true, Some(next_t))
                    } else {
                        (i, false, None)
                    }
                } else {
                    (i, false, None)
                }
            } else if toks[i].is_ident("type") {
                (i, false, Some(i))
            } else {
                (i, false, None)
            };

            if let Some(type_idx) = type_idx_opt
                && let Some(name_idx) = next_sig(toks, type_idx + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
                && let Some(lt_idx) = next_sig(toks, name_idx + 1)
                && toks[lt_idx].is_punct("<")
                && let Some((type_params, gt_idx)) = parse_explicit_type_args(toks, lt_idx)
                && let Some(eq_idx) = next_sig(toks, gt_idx + 1)
                && toks[eq_idx].is_punct("=")
                && let Some(lb) = next_sig(toks, eq_idx + 1)
                && toks[lb].is_punct("{")
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
                let (decl_end_incl, has_trailing_semi) = if let Some(semi) = next_sig(toks, rb + 1)
                {
                    if toks[semi].is_punct(";") {
                        (semi, true)
                    } else {
                        (rb, false)
                    }
                } else {
                    (rb, false)
                };
                let rec_name = toks[name_idx].text.clone();
                let fields_toks = toks[lb + 1..rb].to_vec();
                let fields = parse_fn_params(&fields_toks);
                templates.insert(
                    rec_name.clone(),
                    GenericRecordTemplate {
                        name: rec_name.clone(),
                        is_pub,
                        decl_end_incl,
                        type_params,
                        fields,
                        fields_toks,
                        has_trailing_semi,
                    },
                );
                template_by_start.insert(decl_start, rec_name);
                i = decl_end_incl + 1;
                continue;
            }

            // Record non-generic function return types for field-value expression inference
            let fn_idx_opt = if toks[i].is_ident("pub") {
                next_sig(toks, i + 1).filter(|&n| toks[n].is_ident("fn"))
            } else if toks[i].is_ident("fn") {
                Some(i)
            } else {
                None
            };
            if let Some(fn_idx) = fn_idx_opt
                && let Some(name_idx) = next_sig(toks, fn_idx + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
                && let Some(after_name) = next_sig(toks, name_idx + 1)
                && toks[after_name].is_punct("(")
                && let Some(rp) = find_matching_delim(toks, after_name, "(", ")")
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
                if let Some(lb) = body_lb {
                    let ret_ty = extract_ret_ty_str(&toks[rp + 1..lb]);
                    if !ret_ty.is_empty() {
                        fn_rets.insert(toks[name_idx].text.clone(), ret_ty);
                    }
                    if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                        i = rb + 1;
                        continue;
                    }
                }
            }
        }

        i += 1;
    }

    if templates.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    let mut known_concrete_records: BTreeSet<String> = decls.records.keys().cloned().collect();
    for tname in templates.keys() {
        known_concrete_records.remove(tname);
    }

    let mut ctx = RecordMonoContext {
        decls,
        templates: &templates,
        fn_rets,
        record_field_types: collect_record_field_types(toks),
        known_concrete_records,
        mangled_to_args: BTreeMap::new(),
        instantiations: BTreeSet::new(),
        worklist: Vec::new(),
        specialized_records: BTreeMap::new(),
    };

    // Step B: Rewrite all top-level items (functions, designs, concrete type decls)
    let mut segments: Vec<RecTopSegment> = Vec::new();
    let mut current_text = String::new();
    let mut idx: usize = 0;
    let mut top_depth: usize = 0;

    while idx < toks.len() {
        if top_depth == 0 {
            if let Some(rec_name) = template_by_start.get(&idx) {
                let tmpl = &templates[rec_name];
                if !current_text.is_empty() {
                    segments.push(RecTopSegment::Text(std::mem::take(&mut current_text)));
                }
                let orig_newlines = count_token_newlines(&toks[idx..=tmpl.decl_end_incl]);
                segments.push(RecTopSegment::Template {
                    rec_name: rec_name.clone(),
                    orig_newlines,
                });
                idx = tmpl.decl_end_incl + 1;
                continue;
            }

            // Top-level `[pub] fn name[<T, ...>](params) -> Ret { body }`
            let fn_idx_opt = if toks[idx].is_ident("pub") {
                next_sig(toks, idx + 1).filter(|&n| toks[n].is_ident("fn"))
            } else if toks[idx].is_ident("fn") {
                Some(idx)
            } else {
                None
            };
            if let Some(fn_idx) = fn_idx_opt
                && let Some(name_idx) = next_sig(toks, fn_idx + 1)
                && let Some(after_name) = next_sig(toks, name_idx + 1)
            {
                let (in_scope_tps, lp_opt) = if toks[after_name].is_punct("<") {
                    if let Some((tps, gt)) = parse_explicit_type_args(toks, after_name) {
                        let tp_set: BTreeSet<String> = tps.into_iter().collect();
                        (tp_set, next_sig(toks, gt + 1))
                    } else {
                        (BTreeSet::new(), None)
                    }
                } else {
                    (BTreeSet::new(), Some(after_name))
                };
                if let Some(lp) = lp_opt
                    && toks[lp].is_punct("(")
                    && let Some(rp) = find_matching_delim(toks, lp, "(", ")")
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
                        && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
                    {
                        let empty_vars = BTreeMap::new();
                        let params_out = rewrite_record_slice(
                            &toks[lp + 1..rp],
                            &empty_vars,
                            &in_scope_tps,
                            &mut ctx,
                        )?;
                        let after_params_out = rewrite_record_slice(
                            &toks[rp + 1..lb],
                            &empty_vars,
                            &in_scope_tps,
                            &mut ctx,
                        )?;
                        let mut fn_vars: BTreeMap<String, String> = BTreeMap::new();
                        if let Ok(p_toks) = lex_lossless(&params_out) {
                            for (pname, pty) in parse_fn_params(&p_toks) {
                                fn_vars.insert(pname, pty);
                            }
                        }
                        let body_out = rewrite_record_slice(
                            &toks[lb + 1..rb],
                            &fn_vars,
                            &in_scope_tps,
                            &mut ctx,
                        )?;
                        current_text.push_str(&render_tokens(&toks[idx..=lp]));
                        current_text.push_str(&params_out);
                        current_text.push_str(&toks[rp].text);
                        current_text.push_str(&after_params_out);
                        current_text.push_str(&toks[lb].text);
                        current_text.push_str(&body_out);
                        current_text.push_str(&toks[rb].text);
                        idx = rb + 1;
                        continue;
                    }
                }
            }

            // Top-level `design Name { ... }`
            if toks[idx].is_ident("design")
                && let Some(name_idx) = next_sig(toks, idx + 1)
                && let Some(lb) = next_sig(toks, name_idx + 1)
                && toks[lb].is_punct("{")
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
                let empty_vars = BTreeMap::new();
                let empty_tps = BTreeSet::new();
                current_text.push_str(&render_tokens(&toks[idx..=lb]));
                let body_out =
                    rewrite_record_slice(&toks[lb + 1..rb], &empty_vars, &empty_tps, &mut ctx)?;
                current_text.push_str(&body_out);
                current_text.push_str(&toks[rb].text);
                idx = rb + 1;
                continue;
            }

            // Top-level concrete record referencing a generic record in its fields
            let concrete_type_idx = if toks[idx].is_ident("pub") {
                next_sig(toks, idx + 1).filter(|&n| toks[n].is_ident("type"))
            } else if toks[idx].is_ident("type") {
                Some(idx)
            } else {
                None
            };
            if let Some(t_idx) = concrete_type_idx
                && let Some(name_idx) = next_sig(toks, t_idx + 1)
                && let Some(eq_idx) = next_sig(toks, name_idx + 1)
                && toks[eq_idx].is_punct("=")
                && let Some(lb) = next_sig(toks, eq_idx + 1)
                && toks[lb].is_punct("{")
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
                let empty_vars = BTreeMap::new();
                let empty_tps = BTreeSet::new();
                let fields_out =
                    rewrite_record_slice(&toks[lb + 1..rb], &empty_vars, &empty_tps, &mut ctx)?;
                current_text.push_str(&render_tokens(&toks[idx..=lb]));
                current_text.push_str(&fields_out);
                current_text.push_str(&toks[rb].text);
                idx = rb + 1;
                continue;
            }
        }

        if toks[idx].is_punct("{") {
            top_depth += 1;
        } else if toks[idx].is_punct("}") {
            top_depth = top_depth.saturating_sub(1);
        }
        current_text.push_str(&toks[idx].text);
        idx += 1;
    }

    if !current_text.is_empty() {
        segments.push(RecTopSegment::Text(current_text));
    }

    // Step C: Drain worklist to emit specialized concrete record declarations
    while let Some((rec_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&rec_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_record_name(&rec_name, &concrete_tys);
        let spec_src = specialize_record_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_records
            .insert((rec_name, concrete_tys), spec_src);
    }

    // Fallback for unreferenced generic records: emit a default `Int` specialization
    let mut uncalled_defaults: BTreeMap<String, String> = BTreeMap::new();
    for (rec_name, tmpl) in &templates {
        let has_inst = ctx.specialized_records.keys().any(|(n, _)| n == rec_name);
        if !has_inst {
            let mut subst = BTreeMap::new();
            for tp in &tmpl.type_params {
                subst.insert(tp.clone(), "Int".to_string());
            }
            let default_src = specialize_record_template(tmpl, rec_name, &subst, &mut ctx)?;
            uncalled_defaults.insert(rec_name.clone(), default_src);
        }
    }
    while let Some((rec_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&rec_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_record_name(&rec_name, &concrete_tys);
        let spec_src = specialize_record_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_records
            .insert((rec_name, concrete_tys), spec_src);
    }

    // Reassemble output in original declaration order
    let mut out = String::new();
    for seg in segments {
        match seg {
            RecTopSegment::Text(t) => out.push_str(&t),
            RecTopSegment::Template {
                rec_name,
                orig_newlines,
            } => {
                let specs: Vec<&str> = ctx
                    .specialized_records
                    .iter()
                    .filter(|((n, _), _)| n == &rec_name)
                    .map(|(_, s)| s.as_str())
                    .collect();
                let rendered = if !specs.is_empty() {
                    specs.join("\n")
                } else {
                    uncalled_defaults
                        .get(&rec_name)
                        .cloned()
                        .unwrap_or_default()
                };
                out.push_str(&pad_newlines(rendered, orig_newlines));
            }
        }
    }

    Ok((out, true))
}
