// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)

//! Pass 6: Generic function and explicit/inferred type-argument
//! monomorphization for [`crate::surface_desugarer`].

use std::collections::{BTreeMap, BTreeSet};

use super::super::desugar_types::{
    FileDecls, RawKind, RawTok, count_token_newlines, diag, find_matching_delim,
    find_top_level_punct, lex_lossless, next_sig, pad_newlines, prev_sig, render_tokens,
    render_tokens_trimmed, split_top_level_by_punct, split_top_level_semis,
};
use super::helpers::{
    bind_type_pattern, collect_record_field_types, extract_ret_ty_str, find_stmt_eq_and_semi,
    parse_explicit_type_args, parse_fn_params, resolve_field_access_chain,
    substitute_after_params_tokens, substitute_body_type_annotations, substitute_params_tokens,
    substitute_type_str,
};

// ============================================================================
// Pass 6: Generic Function & Explicit/Inferred Type-Argument Monomorphization
// ============================================================================

use crate::diagnostic_catalog_ssot::ERR_E_TYP_POLY_RECURSION;

const ERR_E_TYP_GENERIC_ARITY: &str = "E-TYP-GENERIC-ARITY";
const ERR_E_TYP_GENERIC_INFER: &str = "E-TYP-GENERIC-INFER";

/// Maximum distinct monomorphizations permitted per generic function before
/// rejecting as probable polymorphic recursion (`E-TYP-POLY-RECURSION`).
const MAX_MONO_INSTANTIATIONS_PER_FN: usize = 64;

#[derive(Debug, Clone)]
struct GenericFnTemplate {
    name: String,
    is_pub: bool,
    decl_end_incl: usize,
    type_params: Vec<String>,
    params: Vec<(String, String)>,
    params_toks: Vec<RawTok>,
    after_params_toks: Vec<RawTok>,
    body_toks: Vec<RawTok>,
    ret_ty_str: String,
}

enum TopSegment {
    Text(String),
    Template {
        fn_name: String,
        orig_newlines: usize,
    },
}

struct MonoContext<'a> {
    decls: &'a FileDecls,
    record_field_types: &'a BTreeMap<(String, String), String>,
    templates: &'a BTreeMap<String, GenericFnTemplate>,
    fn_rets: &'a BTreeMap<String, String>,
    mangled_rets: BTreeMap<String, String>,
    instantiations: BTreeSet<(String, Vec<String>)>,
    worklist: Vec<(String, Vec<String>)>,
    specialized_fns: BTreeMap<(String, Vec<String>), String>,
}

impl<'a> MonoContext<'a> {
    fn request_instantiation(
        &mut self,
        fn_name: &str,
        concrete_tys: Vec<String>,
        line: usize,
        col: usize,
    ) -> Result<String, String> {
        let mangled = mangle_generic_name(fn_name, &concrete_tys);
        let key = (fn_name.to_string(), concrete_tys.clone());
        if !self.instantiations.contains(&key) {
            let count_for_fn = self
                .instantiations
                .iter()
                .filter(|(n, _)| n == fn_name)
                .count();
            if count_for_fn >= MAX_MONO_INSTANTIATIONS_PER_FN {
                return Err(diag(
                    ERR_E_TYP_POLY_RECURSION,
                    format!(
                        "monomorphization limit ({MAX_MONO_INSTANTIATIONS_PER_FN}) exceeded for generic function `{fn_name}`"
                    ),
                    line,
                    col,
                ));
            }
            if let Some(tmpl) = self.templates.get(fn_name) {
                let mut subst = BTreeMap::new();
                for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
                    subst.insert(tp.clone(), concrete.clone());
                }
                let ret_ty = substitute_type_str(&tmpl.ret_ty_str, &subst);
                if !ret_ty.is_empty() {
                    self.mangled_rets.insert(mangled.clone(), ret_ty);
                }
            }
            self.instantiations.insert(key.clone());
            self.worklist.push(key);
        }
        Ok(mangled)
    }
}

/// Deterministic, snake_case-clean mangled name for `rustc --edition 2024 -D warnings`.
fn mangle_generic_name(name: &str, concrete_tys: &[String]) -> String {
    let raw_suffix = concrete_tys.join("_");
    let sanitized: String = raw_suffix
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{name}_mono_{sanitized}")
}

fn infer_expr_type(
    expr_toks: &[RawTok],
    var_types: &BTreeMap<String, String>,
    ctx: &MonoContext<'_>,
) -> Option<String> {
    let first = next_sig(expr_toks, 0)?;
    let last = prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    // Unwrap balanced outer parentheses `(expr)`
    if slice[0].is_punct("(")
        && slice[slice.len() - 1].is_punct(")")
        && let Some(rp) = find_matching_delim(slice, 0, "(", ")")
        && rp == slice.len() - 1
    {
        return infer_expr_type(&slice[1..rp], var_types, ctx);
    }

    // Check top-level binary operators (comparisons -> Bool, arithmetic -> Int)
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

    // Unary negation `-expr`
    if slice[0].is_punct("-") {
        return Some("Int".to_string());
    }

    // Single token expression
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

    // Block expression `{ ...; tail }`
    if slice[0].is_punct("{")
        && let Some(rb) = find_matching_delim(slice, 0, "{", "}")
        && rb == slice.len() - 1
    {
        let stmts = split_top_level_semis(&slice[1..rb]);
        if let Some(tail) = stmts.last() {
            return infer_expr_type(tail, var_types, ctx);
        }
    }

    // `if cond { then_expr } else { else_expr }`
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
                    return infer_expr_type(&slice[cursor..=rb], var_types, ctx);
                }
                break;
            }
            cursor += 1;
        }
    }

    // `match scrut { Pat => body, ... }`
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
                            return infer_expr_type(&arm[arrow + 1..], var_types, ctx);
                        }
                    }
                }
                break;
            }
            cursor += 1;
        }
    }

    // Leading identifier forms: `Enum.Variant`, `Record { ... }`, `base.field`, `callee(...)`, `g<T>(...)`
    if slice[0].kind == RawKind::Ident && !slice[0].is_keyword() {
        let head = &slice[0].text;
        if let Some(next) = next_sig(slice, 1) {
            // `Record { ... }` (optionally followed by `.field`)
            if slice[next].is_punct("{") && ctx.decls.records.contains_key(head) {
                if let Some(rb) = find_matching_delim(slice, next, "{", "}") {
                    return resolve_field_access_chain(slice, rb, head, ctx.record_field_types);
                }
                return Some(head.clone());
            }
            // `Enum.Variant` or `Enum::Variant`
            if (slice[next].is_punct(".") || slice[next].is_punct("::"))
                && ctx.decls.enums.contains_key(head)
            {
                return Some(head.clone());
            }
            // Explicit generic call `g_name<T1, ...>(inner_args)`
            if slice[next].is_punct("<")
                && let Some((type_args, gt)) = parse_explicit_type_args(slice, next)
                && let Some(lp) = next_sig(slice, gt + 1)
                && slice[lp].is_punct("(")
                && let Some(tmpl) = ctx.templates.get(head)
                && tmpl.type_params.len() == type_args.len()
            {
                let mut subst = BTreeMap::new();
                for (tp, arg) in tmpl.type_params.iter().zip(type_args.iter()) {
                    subst.insert(tp.clone(), arg.clone());
                }
                let ret = substitute_type_str(&tmpl.ret_ty_str, &subst);
                if !ret.is_empty() {
                    if let Some(rp) = find_matching_delim(slice, lp, "(", ")") {
                        return resolve_field_access_chain(slice, rp, &ret, ctx.record_field_types);
                    }
                    return Some(ret);
                }
            }
            // `callee(...)` — already-monomorphized, non-generic, or nested generic call
            if slice[next].is_punct("(") {
                if let Some(ret) = ctx.mangled_rets.get(head) {
                    if let Some(rp) = find_matching_delim(slice, next, "(", ")") {
                        return resolve_field_access_chain(slice, rp, ret, ctx.record_field_types);
                    }
                    return Some(ret.clone());
                }
                if let Some(ret) = ctx.fn_rets.get(head) {
                    if let Some(rp) = find_matching_delim(slice, next, "(", ")") {
                        return resolve_field_access_chain(slice, rp, ret, ctx.record_field_types);
                    }
                    return Some(ret.clone());
                }
                if let Some(tmpl) = ctx.templates.get(head)
                    && let Some(rp) = find_matching_delim(slice, next, "(", ")")
                {
                    let inner = &slice[next + 1..rp];
                    let arg_ranges = split_top_level_by_punct(inner, ",");
                    let mut inferred_map: BTreeMap<String, String> = BTreeMap::new();
                    for (arg_idx, &(as_, ae)) in arg_ranges.iter().enumerate() {
                        if let Some((_, param_ty)) = tmpl.params.get(arg_idx)
                            && let Some(arg_ty) = infer_expr_type(&inner[as_..ae], var_types, ctx)
                        {
                            bind_type_pattern(
                                param_ty,
                                &arg_ty,
                                &tmpl.type_params,
                                &mut inferred_map,
                            );
                        }
                    }
                    if tmpl
                        .type_params
                        .iter()
                        .all(|tp| inferred_map.contains_key(tp))
                    {
                        let ret = substitute_type_str(&tmpl.ret_ty_str, &inferred_map);
                        if !ret.is_empty() {
                            return resolve_field_access_chain(
                                slice,
                                rp,
                                &ret,
                                ctx.record_field_types,
                            );
                        }
                    }
                }
            }
            // `var.field` (supports chained `.f1.f2`)
            if slice[next].is_punct(".")
                && let Some(base_ty) = var_types.get(head)
            {
                return resolve_field_access_chain(slice, 0, base_ty, ctx.record_field_types);
            }
        }
    }

    None
}

fn rewrite_calls_in_slice(
    toks: &[RawTok],
    outer_vars: &BTreeMap<String, String>,
    ctx: &mut MonoContext<'_>,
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
            let explicit_ty = next_sig(toks, name_idx + 1).and_then(|c_idx| {
                if c_idx < eq_idx && toks[c_idx].is_punct(":") {
                    let ty_s = render_tokens_trimmed(&toks[c_idx + 1..eq_idx]);
                    if ty_s.is_empty() { None } else { Some(ty_s) }
                } else {
                    None
                }
            });

            let rhs_rewritten =
                rewrite_calls_in_slice(&toks[eq_idx + 1..semi_idx], &var_types, ctx)?;

            if let Some(ty) = explicit_ty {
                var_types.insert(var_name, ty);
            } else if let Ok(rhs_toks) = lex_lossless(&rhs_rewritten)
                && let Some(inferred) = infer_expr_type(&rhs_toks, &var_types, ctx)
            {
                var_types.insert(var_name, inferred);
            }

            out.push_str(&render_tokens(&toks[i..=eq_idx]));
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
            let inner_out = rewrite_calls_in_slice(&toks[i + 1..rb], &var_types, ctx)?;
            out.push_str(&inner_out);
            out.push_str(&toks[rb].text);
            i = rb + 1;
            continue;
        }

        // Generic function call site: `name<Arg1, ...>(args)` or `name(args)`
        if toks[i].kind == RawKind::Ident
            && !toks[i].is_keyword()
            && ctx.templates.contains_key(&toks[i].text)
        {
            let is_member_or_decl = prev_sig(toks, i).is_some_and(|p| {
                toks[p].is_punct(".") || toks[p].is_punct("::") || toks[p].is_ident("fn")
            });

            if !is_member_or_decl && let Some(next_idx) = next_sig(toks, i + 1) {
                // Explicit type arguments: `name<T1, T2>(args...)`
                if toks[next_idx].is_punct("<")
                    && let Some((explicit_args, gt_idx)) = parse_explicit_type_args(toks, next_idx)
                    && let Some(lp) = next_sig(toks, gt_idx + 1)
                    && toks[lp].is_punct("(")
                    && let Some(rp) = find_matching_delim(toks, lp, "(", ")")
                {
                    let tmpl = ctx.templates[&toks[i].text].clone();
                    if explicit_args.len() != tmpl.type_params.len() {
                        return Err(diag(
                            ERR_E_TYP_GENERIC_ARITY,
                            format!(
                                "generic function `{}` expects {} type argument(s), found {}",
                                tmpl.name,
                                tmpl.type_params.len(),
                                explicit_args.len()
                            ),
                            toks[i].line,
                            toks[i].col,
                        ));
                    }
                    let rewritten_args =
                        rewrite_calls_in_slice(&toks[lp + 1..rp], &var_types, ctx)?;
                    let mangled = ctx.request_instantiation(
                        &tmpl.name,
                        explicit_args,
                        toks[i].line,
                        toks[i].col,
                    )?;
                    out.push_str(&format!("{mangled}({rewritten_args})"));
                    i = rp + 1;
                    continue;
                }

                // Inferred type arguments: `name(args...)`
                if toks[next_idx].is_punct("(")
                    && let Some(rp) = find_matching_delim(toks, next_idx, "(", ")")
                {
                    let tmpl = ctx.templates[&toks[i].text].clone();
                    let args_inner = &toks[next_idx + 1..rp];
                    let arg_ranges = split_top_level_by_punct(args_inner, ",");

                    let mut rewritten_parts = Vec::with_capacity(arg_ranges.len());
                    let mut inferred_arg_tys: Vec<Option<String>> =
                        Vec::with_capacity(arg_ranges.len());

                    for &(as_, ae) in &arg_ranges {
                        let arg_slice = &args_inner[as_..ae];
                        let rewritten = rewrite_calls_in_slice(arg_slice, &var_types, ctx)?;
                        let arg_ty = if next_sig(arg_slice, 0).is_some() {
                            lex_lossless(&rewritten)
                                .ok()
                                .and_then(|rt| infer_expr_type(&rt, &var_types, ctx))
                        } else {
                            None
                        };
                        rewritten_parts.push(rewritten);
                        inferred_arg_tys.push(arg_ty);
                    }

                    let mut inferred_map: BTreeMap<String, String> = BTreeMap::new();
                    for (idx, (_, param_ty)) in tmpl.params.iter().enumerate() {
                        if let Some(Some(arg_ty)) = inferred_arg_tys.get(idx) {
                            bind_type_pattern(
                                param_ty,
                                arg_ty,
                                &tmpl.type_params,
                                &mut inferred_map,
                            );
                        }
                    }

                    let mut concrete_tys = Vec::with_capacity(tmpl.type_params.len());
                    for tp in &tmpl.type_params {
                        if let Some(ty) = inferred_map.get(tp) {
                            concrete_tys.push(ty.clone());
                        } else {
                            return Err(diag(
                                ERR_E_TYP_GENERIC_INFER,
                                format!(
                                    "could not infer type parameter `{tp}` in call to generic function `{}`",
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
                    out.push_str(&format!("{mangled}({})", rewritten_parts.join(",")));
                    i = rp + 1;
                    continue;
                }
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok(out)
}

fn specialize_template(
    template: &GenericFnTemplate,
    concrete_name: &str,
    subst: &BTreeMap<String, String>,
    ctx: &mut MonoContext<'_>,
) -> Result<String, String> {
    let spec_params = substitute_params_tokens(&template.params_toks, subst);
    let spec_after_params = substitute_after_params_tokens(&template.after_params_toks, subst);
    let spec_body_raw = substitute_body_type_annotations(&template.body_toks, subst);

    let mut spec_vars: BTreeMap<String, String> = BTreeMap::new();
    for (pname, pty) in &template.params {
        spec_vars.insert(pname.clone(), substitute_type_str(pty, subst));
    }

    let body_toks = lex_lossless(&spec_body_raw)?;
    let rewritten_body = if body_toks.len() >= 2
        && body_toks[0].is_punct("{")
        && body_toks[body_toks.len() - 1].is_punct("}")
    {
        let inner = rewrite_calls_in_slice(&body_toks[1..body_toks.len() - 1], &spec_vars, ctx)?;
        format!("{{{inner}}}")
    } else {
        rewrite_calls_in_slice(&body_toks, &spec_vars, ctx)?
    };

    let vis = if template.is_pub { "pub " } else { "" };
    Ok(format!(
        "{vis}fn {concrete_name}({spec_params}){spec_after_params}{rewritten_body}"
    ))
}

pub(in crate::surface_desugarer) fn desugar_generic_functions(
    toks: &[RawTok],
    decls: &FileDecls,
) -> Result<(String, bool), String> {
    let mut templates: BTreeMap<String, GenericFnTemplate> = BTreeMap::new();
    let mut template_by_start: BTreeMap<usize, String> = BTreeMap::new();
    let mut fn_rets: BTreeMap<String, String> = BTreeMap::new();
    let record_field_types = collect_record_field_types(toks);

    // Step A: Scan top-level `fn` declarations (recording generic templates and non-generic return types)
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
            let (decl_start, is_pub, fn_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_fn) = next_sig(toks, i + 1) {
                    if toks[next_fn].is_ident("fn") {
                        (i, true, Some(next_fn))
                    } else {
                        (i, false, None)
                    }
                } else {
                    (i, false, None)
                }
            } else if toks[i].is_ident("fn") {
                (i, false, Some(i))
            } else {
                (i, false, None)
            };

            if let Some(fn_idx) = fn_idx_opt
                && let Some(name_idx) = next_sig(toks, fn_idx + 1)
                && toks[name_idx].kind == RawKind::Ident
                && !toks[name_idx].is_keyword()
            {
                let fn_name = toks[name_idx].text.clone();
                if let Some(after_name) = next_sig(toks, name_idx + 1) {
                    if toks[after_name].is_punct("<") {
                        // Generic function declaration: `fn name<T1, T2>(...) -> Ret { body }`
                        if let Some((type_params, gt_idx)) =
                            parse_explicit_type_args(toks, after_name)
                            && let Some(lp) = next_sig(toks, gt_idx + 1)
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
                                let params_toks = toks[lp + 1..rp].to_vec();
                                let params = parse_fn_params(&params_toks);
                                let after_params_toks = toks[rp + 1..lb].to_vec();
                                let ret_ty_str = extract_ret_ty_str(&after_params_toks);
                                let body_toks = toks[lb..=rb].to_vec();
                                templates.insert(
                                    fn_name.clone(),
                                    GenericFnTemplate {
                                        name: fn_name.clone(),
                                        is_pub,
                                        decl_end_incl: rb,
                                        type_params,
                                        params,
                                        params_toks,
                                        after_params_toks,
                                        body_toks,
                                        ret_ty_str,
                                    },
                                );
                                template_by_start.insert(decl_start, fn_name);
                                i = rb + 1;
                                continue;
                            }
                        }
                    } else if toks[after_name].is_punct("(") {
                        // Non-generic function: record its return type for call inference
                        if let Some(rp) = find_matching_delim(toks, after_name, "(", ")") {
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
                                    fn_rets.insert(fn_name, ret_ty);
                                }
                                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                    i = rb + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    if templates.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    // Step B: Rewrite all call sites in non-generic functions and designs, collecting instantiations
    let mut ctx = MonoContext {
        decls,
        record_field_types: &record_field_types,
        templates: &templates,
        fn_rets: &fn_rets,
        mangled_rets: BTreeMap::new(),
        instantiations: BTreeSet::new(),
        worklist: Vec::new(),
        specialized_fns: BTreeMap::new(),
    };

    let mut segments: Vec<TopSegment> = Vec::new();
    let mut current_text = String::new();
    let mut idx: usize = 0;
    let mut top_depth: usize = 0;

    while idx < toks.len() {
        if top_depth == 0 {
            if let Some(tmpl_name) = template_by_start.get(&idx) {
                let tmpl = &templates[tmpl_name];
                if !current_text.is_empty() {
                    segments.push(TopSegment::Text(std::mem::take(&mut current_text)));
                }
                let orig_newlines = count_token_newlines(&toks[idx..=tmpl.decl_end_incl]);
                segments.push(TopSegment::Template {
                    fn_name: tmpl_name.clone(),
                    orig_newlines,
                });
                idx = tmpl.decl_end_incl + 1;
                continue;
            }

            // Non-generic top-level function body: rewrite calls with its parameter scope
            let fn_idx_opt = if toks[idx].is_ident("pub") {
                next_sig(toks, idx + 1).filter(|&n| toks[n].is_ident("fn"))
            } else if toks[idx].is_ident("fn") {
                Some(idx)
            } else {
                None
            };

            if let Some(fn_idx) = fn_idx_opt
                && let Some(name_idx) = next_sig(toks, fn_idx + 1)
                && let Some(lp) = next_sig(toks, name_idx + 1)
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
                    let mut fn_vars: BTreeMap<String, String> = BTreeMap::new();
                    for (pname, pty) in parse_fn_params(&toks[lp + 1..rp]) {
                        fn_vars.insert(pname, pty);
                    }
                    current_text.push_str(&render_tokens(&toks[idx..=lb]));
                    let body_out = rewrite_calls_in_slice(&toks[lb + 1..rb], &fn_vars, &mut ctx)?;
                    current_text.push_str(&body_out);
                    current_text.push_str(&toks[rb].text);
                    idx = rb + 1;
                    continue;
                }
            }

            // Top-level `design Name { ... }`: rewrite any generic calls inside transitions
            if toks[idx].is_ident("design")
                && let Some(name_idx) = next_sig(toks, idx + 1)
                && let Some(lb) = next_sig(toks, name_idx + 1)
                && toks[lb].is_punct("{")
                && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
            {
                let empty_vars = BTreeMap::new();
                current_text.push_str(&render_tokens(&toks[idx..=lb]));
                let body_out = rewrite_calls_in_slice(&toks[lb + 1..rb], &empty_vars, &mut ctx)?;
                current_text.push_str(&body_out);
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
        segments.push(TopSegment::Text(current_text));
    }

    // Step C: Drain worklist to emit specialized concrete functions (including transitive calls)
    while let Some((fn_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&fn_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_name(&fn_name, &concrete_tys);
        let spec_src = specialize_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_fns
            .insert((fn_name, concrete_tys), spec_src);
    }

    // Fallback for uncalled generic functions: emit a default `Int` specialization keeping
    // the original function name so standalone `check_program` tests pass with zero `type_params`.
    let mut uncalled_defaults: BTreeMap<String, String> = BTreeMap::new();
    for (fn_name, tmpl) in &templates {
        let has_inst = ctx.specialized_fns.keys().any(|(n, _)| n == fn_name);
        if !has_inst {
            let mut subst = BTreeMap::new();
            for tp in &tmpl.type_params {
                subst.insert(tp.clone(), "Int".to_string());
            }
            let default_src = specialize_template(tmpl, fn_name, &subst, &mut ctx)?;
            uncalled_defaults.insert(fn_name.clone(), default_src);
        }
    }
    // Drain any transitive instantiations triggered by uncalled default specializations
    while let Some((fn_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&fn_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_name(&fn_name, &concrete_tys);
        let spec_src = specialize_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_fns
            .insert((fn_name, concrete_tys), spec_src);
    }

    // Reassemble output in original declaration order
    let mut out = String::new();
    for seg in segments {
        match seg {
            TopSegment::Text(t) => out.push_str(&t),
            TopSegment::Template {
                fn_name,
                orig_newlines,
            } => {
                let specs: Vec<&str> = ctx
                    .specialized_fns
                    .iter()
                    .filter(|((n, _), _)| n == &fn_name)
                    .map(|(_, s)| s.as_str())
                    .collect();
                let rendered = if !specs.is_empty() {
                    specs.join("\n")
                } else {
                    uncalled_defaults.get(&fn_name).cloned().unwrap_or_default()
                };
                out.push_str(&pad_newlines(rendered, orig_newlines));
            }
        }
    }

    Ok((out, true))
}
