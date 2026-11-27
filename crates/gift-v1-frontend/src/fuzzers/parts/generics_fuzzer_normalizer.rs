// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

use crate::surface_desugarer::desugar_surface_gift;
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Lightweight Lossless Tokenizer & Idempotent Generic Call Pre-Normalizer
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokKind {
    Trivia,
    StrLit,
    Number,
    Ident,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tok {
    kind: TokKind,
    text: String,
}

impl Tok {
    fn is_trivia(&self) -> bool {
        self.kind == TokKind::Trivia
    }

    fn is_ident(&self, s: &str) -> bool {
        self.kind == TokKind::Ident && self.text == s
    }

    fn is_punct(&self, s: &str) -> bool {
        self.kind == TokKind::Punct && self.text == s
    }
}

fn lex_simple(src: &str) -> Vec<Tok> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < len {
        let ch = bytes[i];
        let start = i;

        // Whitespace
        if ch.is_ascii_whitespace() {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Line comment
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Nested block comment
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(Tok {
                kind: TokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // String literal
        if ch == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::StrLit,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Number
        if ch.is_ascii_digit() {
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Number,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Identifier / keyword
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Ident,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Two-char punctuation
        if i + 1 < len {
            let two = matches!(
                (ch, bytes[i + 1]),
                (b'+', b'?')
                    | (b'-', b'?')
                    | (b'*', b'?')
                    | (b'-', b'>')
                    | (b'=', b'>')
                    | (b'=', b'=')
                    | (b'!', b'=')
                    | (b'<', b'=')
                    | (b'>', b'=')
                    | (b':', b':')
                    | (b'.', b'.')
                    | (b'|', b'>')
            );
            if two {
                i += 2;
                out.push(Tok {
                    kind: TokKind::Punct,
                    text: src[start..i].to_string(),
                });
                continue;
            }
        }

        let c = src[i..].chars().next().unwrap_or('?');
        i += c.len_utf8();
        out.push(Tok {
            kind: TokKind::Punct,
            text: src[start..i].to_string(),
        });
    }

    out
}

fn next_sig(toks: &[Tok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn prev_sig(toks: &[Tok], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !toks[i].is_trivia() {
            return Some(i);
        }
    }
    None
}

fn find_matching(toks: &[Tok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, t) in toks.iter().enumerate().skip(open_idx) {
        if t.is_punct(open) {
            depth += 1;
        } else if t.is_punct(close) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn render_toks(toks: &[Tok]) -> String {
    let mut out = String::new();
    for t in toks {
        out.push_str(&t.text);
    }
    out
}

fn split_top_level_args(toks: &[Tok]) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;

    while i < toks.len() {
        if toks[i].is_punct("(") {
            paren += 1;
        } else if toks[i].is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if toks[i].is_punct("{") {
            brace += 1;
        } else if toks[i].is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if toks[i].is_punct("<") {
            if let Some(p) = prev_sig(toks, i) {
                if toks[p].kind == TokKind::Ident {
                    angle += 1;
                }
            }
        } else if toks[i].is_punct(">") && angle > 0 {
            angle -= 1;
        } else if toks[i].is_punct(",") && paren == 0 && brace == 0 && angle == 0 {
            parts.push((start, i));
            start = i + 1;
        }
        i += 1;
    }
    if next_sig(&toks[start..], 0).is_some() {
        parts.push((start, toks.len()));
    }
    parts
}

#[derive(Debug, Clone)]
struct GenericRecordTemplate {
    name: String,
    is_pub: bool,
    type_params: Vec<String>,
    fields: Vec<(String, String)>,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct GenericFnTemplate {
    name: String,
    type_params: Vec<String>,
    params: Vec<(String, String)>,
    ret_ty: String,
    body_start: usize,
    body_end: usize,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct MonoFnSpan {
    params: Vec<(String, String)>,
    sig_start: usize,
    sig_end: usize,
    body_start: usize,
    body_end: usize,
}

#[derive(Debug, Default)]
struct SpineModuleInfo {
    records: BTreeMap<String, Vec<(String, String)>>,
    generic_records: BTreeMap<String, GenericRecordTemplate>,
    enums: BTreeMap<String, Vec<String>>,
    generic_fns: BTreeMap<String, GenericFnTemplate>,
    mono_fn_rets: BTreeMap<String, String>,
    mono_fns: Vec<MonoFnSpan>,
}

fn parse_param_list_toks(inner: &[Tok]) -> Vec<(String, String)> {
    let mut params = Vec::new();
    for (s, e) in split_top_level_args(inner) {
        let slice = &inner[s..e];
        let Some(name_idx) = next_sig(slice, 0) else {
            continue;
        };
        if slice[name_idx].kind != TokKind::Ident {
            continue;
        }
        let Some(colon_idx) = next_sig(slice, name_idx + 1) else {
            continue;
        };
        if !slice[colon_idx].is_punct(":") {
            continue;
        }
        let ty_str = render_toks(&slice[colon_idx + 1..]).trim().to_string();
        params.push((slice[name_idx].text.clone(), ty_str));
    }
    params
}

fn collect_spine_module_info(toks: &[Tok]) -> SpineModuleInfo {
    let mut info = SpineModuleInfo::default();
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

        if brace_depth == 0 && toks[i].is_ident("type") {
            let decl_start = match prev_sig(toks, i) {
                Some(p) if toks[p].is_ident("pub") => p,
                _ => i,
            };
            let is_pub = decl_start != i;
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == TokKind::Ident {
                    let type_name = toks[name_idx].text.clone();
                    if let Some(after_name) = next_sig(toks, name_idx + 1) {
                        // Generic record declaration: `type Pair<A, B> = { first: A, second: B };`
                        if toks[after_name].is_punct("<") {
                            if let Some(gt_idx) = find_matching(toks, after_name, "<", ">") {
                                let type_params: Vec<String> = toks[after_name + 1..gt_idx]
                                    .iter()
                                    .filter(|t| t.kind == TokKind::Ident)
                                    .map(|t| t.text.clone())
                                    .collect();
                                if !type_params.is_empty() {
                                    if let Some(eq_idx) = next_sig(toks, gt_idx + 1) {
                                        if toks[eq_idx].is_punct("=") {
                                            if let Some(rhs_idx) = next_sig(toks, eq_idx + 1) {
                                                if toks[rhs_idx].is_punct("{") {
                                                    if let Some(rb) =
                                                        find_matching(toks, rhs_idx, "{", "}")
                                                    {
                                                        let fields = parse_param_list_toks(
                                                            &toks[rhs_idx + 1..rb],
                                                        );
                                                        let decl_end =
                                                            match next_sig(toks, rb + 1) {
                                                                Some(semi)
                                                                    if toks[semi].is_punct(";") =>
                                                                {
                                                                    semi
                                                                }
                                                                _ => rb,
                                                            };
                                                        info.generic_records.insert(
                                                            type_name.clone(),
                                                            GenericRecordTemplate {
                                                                name: type_name,
                                                                is_pub,
                                                                type_params,
                                                                fields,
                                                                decl_start,
                                                                decl_end,
                                                            },
                                                        );
                                                        i = decl_end + 1;
                                                        continue;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        } else if toks[after_name].is_punct("=") {
                            if let Some(rhs_idx) = next_sig(toks, after_name + 1) {
                                if toks[rhs_idx].is_punct("{") {
                                    if let Some(rb) = find_matching(toks, rhs_idx, "{", "}") {
                                        let fields =
                                            parse_param_list_toks(&toks[rhs_idx + 1..rb]);
                                        info.records.insert(type_name, fields);
                                        i = rb + 1;
                                        continue;
                                    }
                                } else if toks[rhs_idx].kind == TokKind::Ident {
                                    let mut variants = Vec::new();
                                    let mut cur = rhs_idx;
                                    loop {
                                        if toks[cur].kind == TokKind::Ident {
                                            variants.push(toks[cur].text.clone());
                                        }
                                        let Some(nxt) = next_sig(toks, cur + 1) else {
                                            break;
                                        };
                                        if toks[nxt].is_punct("|") {
                                            if let Some(v) = next_sig(toks, nxt + 1) {
                                                cur = v;
                                                continue;
                                            }
                                            break;
                                        }
                                        cur = nxt;
                                        break;
                                    }
                                    if !variants.is_empty() {
                                        info.enums.insert(type_name, variants);
                                    }
                                    i = cur + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        if brace_depth == 0 && toks[i].is_ident("fn") {
            let decl_start = match prev_sig(toks, i) {
                Some(p) if toks[p].is_ident("pub") => p,
                _ => i,
            };
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == TokKind::Ident {
                    let fn_name = toks[name_idx].text.clone();
                    let Some(after_name) = next_sig(toks, name_idx + 1) else {
                        i += 1;
                        continue;
                    };

                    let mut type_params = Vec::new();
                    let lp_idx = if toks[after_name].is_punct("<") {
                        let Some(gt_idx) = find_matching(toks, after_name, "<", ">") else {
                            i += 1;
                            continue;
                        };
                        for t in &toks[after_name + 1..gt_idx] {
                            if t.kind == TokKind::Ident {
                                type_params.push(t.text.clone());
                            }
                        }
                        let Some(lp) = next_sig(toks, gt_idx + 1) else {
                            i += 1;
                            continue;
                        };
                        lp
                    } else {
                        after_name
                    };

                    if !toks[lp_idx].is_punct("(") {
                        i += 1;
                        continue;
                    }
                    let Some(rp_idx) = find_matching(toks, lp_idx, "(", ")") else {
                        i += 1;
                        continue;
                    };
                    let params = parse_param_list_toks(&toks[lp_idx + 1..rp_idx]);

                    let Some(arrow_idx) = next_sig(toks, rp_idx + 1) else {
                        i += 1;
                        continue;
                    };
                    if !toks[arrow_idx].is_punct("->") {
                        i += 1;
                        continue;
                    }
                    let Some(ret_start) = next_sig(toks, arrow_idx + 1) else {
                        i += 1;
                        continue;
                    };

                    let mut scan = ret_start;
                    let mut lb_opt = None;
                    while scan < toks.len() {
                        if toks[scan].is_punct("{") {
                            lb_opt = Some(scan);
                            break;
                        }
                        scan += 1;
                    }
                    let Some(lb_idx) = lb_opt else {
                        i += 1;
                        continue;
                    };
                    let Some(rb_idx) = find_matching(toks, lb_idx, "{", "}") else {
                        i += 1;
                        continue;
                    };

                    let mut ret_end = lb_idx;
                    for (k, tok) in toks.iter().enumerate().take(lb_idx).skip(ret_start) {
                        if tok.is_ident("with") {
                            ret_end = k;
                            break;
                        }
                    }
                    let ret_ty = render_toks(&toks[ret_start..ret_end]).trim().to_string();

                    if !type_params.is_empty() {
                        info.generic_fns.insert(
                            fn_name.clone(),
                            GenericFnTemplate {
                                name: fn_name,
                                type_params,
                                params,
                                ret_ty,
                                body_start: lb_idx + 1,
                                body_end: rb_idx,
                                decl_start,
                                decl_end: rb_idx,
                            },
                        );
                    } else {
                        info.mono_fn_rets.insert(fn_name, ret_ty);
                        info.mono_fns.push(MonoFnSpan {
                            params,
                            sig_start: lp_idx,
                            sig_end: lb_idx,
                            body_start: lb_idx + 1,
                            body_end: rb_idx,
                        });
                    }
                    i = rb_idx + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    info
}

fn to_pascal_segment(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut cap_next = true;
    for ch in ty.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    out
}

/// PascalCase mangler for monomorphized generic record types
/// (e.g., `Pair<Int, Bool>` -> `PairMonoIntBool`), guaranteeing zero
/// `non_camel_case_types` warnings under `rustc -D warnings`.
fn mangle_generic_record(rec_name: &str, type_args: &[String]) -> String {
    let suffix: String = type_args.iter().map(|t| to_pascal_segment(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

/// snake_case mangler for monomorphized generic functions
/// (e.g., `select_left<Int, Bool>` -> `select_left_mono_int_bool`),
/// guaranteeing zero `non_snake_case` warnings under `rustc -D warnings`.
fn mangle_generic_fn(fn_name: &str, type_args: &[String]) -> String {
    let suffix = type_args
        .iter()
        .map(|t| {
            t.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("_");
    format!("{fn_name}_mono_{suffix}")
}

fn subst_type_name(ty: &str, subst: &BTreeMap<String, String>) -> String {
    let trimmed = ty.trim();
    if subst.is_empty() {
        return trimmed.to_string();
    }
    if let Some(direct) = subst.get(trimmed) {
        return direct.clone();
    }
    let toks = lex_simple(trimmed);
    let mut out = String::with_capacity(trimmed.len());
    for t in &toks {
        if t.kind == TokKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
                continue;
            }
        }
        out.push_str(&t.text);
    }
    out
}

struct RecordMonoWorklist {
    ordered: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    concrete_fields: BTreeMap<String, Vec<(String, String)>>,
    mangled_origin: BTreeMap<String, (String, Vec<String>)>,
}

impl RecordMonoWorklist {
    fn new() -> Self {
        Self {
            ordered: Vec::new(),
            seen: BTreeSet::new(),
            concrete_fields: BTreeMap::new(),
            mangled_origin: BTreeMap::new(),
        }
    }

    fn request(
        &mut self,
        tmpl: &GenericRecordTemplate,
        type_args: Vec<String>,
        info: &SpineModuleInfo,
    ) -> String {
        let mangled = mangle_generic_record(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let mut resolved_fields = Vec::with_capacity(tmpl.fields.len());
            for (fname, fty) in &tmpl.fields {
                let sub_ty = subst_type_name(fty, &subst);
                let concrete_ty = resolve_type_expr(&sub_ty, info, self);
                resolved_fields.push((fname.clone(), concrete_ty));
            }
            self.concrete_fields.insert(mangled.clone(), resolved_fields);
            self.mangled_origin
                .insert(mangled.clone(), (tmpl.name.clone(), type_args.clone()));
            self.ordered.push((tmpl.name.clone(), type_args));
        }
        mangled
    }
}

fn split_type_args_top_level(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut angle = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            ',' if angle == 0 => {
                let seg = inner[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg.to_string());
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

/// Resolves generic record type applications such as `Pair<Int, Bool>` or
/// `Boxed<Pair<Int, Bool>>` into their PascalCase monomorphized names
/// (`PairMonoIntBool`, `BoxedMonoPairMonoIntBool`), registering each
/// specialization in `rec_worklist`.
fn resolve_type_expr(
    ty_str: &str,
    info: &SpineModuleInfo,
    rec_worklist: &mut RecordMonoWorklist,
) -> String {
    let trimmed = ty_str.trim();
    if let Some(lt) = trimmed.find('<') {
        if trimmed.ends_with('>') {
            let head = trimmed[..lt].trim();
            if let Some(rec_tmpl) = info.generic_records.get(head) {
                let inner = &trimmed[lt + 1..trimmed.len() - 1];
                let mut resolved_args: Vec<String> = split_type_args_top_level(inner)
                    .into_iter()
                    .map(|arg| resolve_type_expr(&arg, info, rec_worklist))
                    .collect();
                while resolved_args.len() < rec_tmpl.type_params.len() {
                    resolved_args.push("Int".to_string());
                }
                resolved_args.truncate(rec_tmpl.type_params.len());
                return rec_worklist.request(rec_tmpl, resolved_args, info);
            }
        }
    }
    trimmed.to_string()
}

fn bind_type_pattern(
    param_ty: &str,
    arg_ty: &str,
    type_params: &[String],
    subst: &mut BTreeMap<String, String>,
    rec_worklist: &RecordMonoWorklist,
) {
    let p = param_ty.trim();
    let a = arg_ty.trim();
    if p.is_empty() || a.is_empty() {
        return;
    }
    if type_params.iter().any(|tp| tp == p) {
        subst.entry(p.to_string()).or_insert_with(|| a.to_string());
        return;
    }
    if let Some(p_lt) = p.find('<') {
        if p.ends_with('>') {
            let p_head = p[..p_lt].trim();
            let p_args = split_type_args_top_level(&p[p_lt + 1..p.len() - 1]);
            if let Some((origin_name, origin_args)) = rec_worklist.mangled_origin.get(a) {
                if origin_name == p_head {
                    for (pa, aa) in p_args.iter().zip(origin_args.iter()) {
                        bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                    return;
                }
            }
            if let Some(a_lt) = a.find('<') {
                if a.ends_with('>') && a[..a_lt].trim() == p_head {
                    let a_args = split_type_args_top_level(&a[a_lt + 1..a.len() - 1]);
                    for (pa, aa) in p_args.iter().zip(a_args.iter()) {
                        bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                }
            }
        }
    }
}

fn lookup_record_fields<'a>(
    rec_name: &str,
    info: &'a SpineModuleInfo,
    rec_worklist: &'a RecordMonoWorklist,
) -> Option<&'a Vec<(String, String)>> {
    info.records
        .get(rec_name)
        .or_else(|| rec_worklist.concrete_fields.get(rec_name))
}

fn infer_expr_type(
    expr_toks: &[Tok],
    local_env: &BTreeMap<String, String>,
    info: &SpineModuleInfo,
    mono_rets: &BTreeMap<String, String>,
    rec_worklist: &RecordMonoWorklist,
) -> Option<String> {
    let first = next_sig(expr_toks, 0)?;
    let last = prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    // Strip outer parens
    if slice.first().is_some_and(|t| t.is_punct("("))
        && find_matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        return infer_expr_type(
            &slice[1..slice.len() - 1],
            local_env,
            info,
            mono_rets,
            rec_worklist,
        );
    }

    // Top-level binary operators: check comparison first, then arithmetic
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    let mut has_arith = false;
    for (idx, t) in slice.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 {
            if t.is_punct("<") {
                let is_generic_head = prev_sig(slice, idx).is_some_and(|p| {
                    slice[p].kind == TokKind::Ident
                        && (info.generic_fns.contains_key(&slice[p].text)
                            || info.generic_records.contains_key(&slice[p].text))
                });
                if is_generic_head {
                    angle += 1;
                } else if angle == 0 {
                    return Some("Bool".to_string());
                }
            } else if t.is_punct(">") {
                if angle > 0 {
                    angle -= 1;
                } else {
                    return Some("Bool".to_string());
                }
            } else if angle == 0 && matches!(t.text.as_str(), "==" | "!=" | "<=" | ">=") {
                return Some("Bool".to_string());
            } else if angle == 0
                && matches!(t.text.as_str(), "+" | "-" | "*" | "+?" | "-?" | "*?")
            {
                has_arith = true;
            }
        }
    }

    // Single token literals / variables
    if slice.len() == 1 {
        let t = &slice[0];
        if t.kind == TokKind::Number {
            return Some("Int".to_string());
        }
        if t.kind == TokKind::StrLit {
            return Some("String".to_string());
        }
        if t.is_ident("true") || t.is_ident("false") {
            return Some("Bool".to_string());
        }
        if t.kind == TokKind::Ident {
            if let Some(ty) = local_env.get(&t.text) {
                return Some(ty.clone());
            }
        }
    }

    // `if cond { then_expr } else { else_expr }`
    if slice[0].is_ident("if") {
        let mut scan = 1usize;
        while scan < slice.len() {
            if slice[scan].is_punct("{") {
                if let Some(rb) = find_matching(slice, scan, "{", "}") {
                    return infer_expr_type(
                        &slice[scan + 1..rb],
                        local_env,
                        info,
                        mono_rets,
                        rec_worklist,
                    );
                }
                break;
            }
            scan += 1;
        }
    }

    // `match scrutinee { Pat => body, ... }`
    if slice[0].is_ident("match") {
        for idx in 1..slice.len() {
            if slice[idx].is_punct("=>") {
                let mut end = idx + 1;
                let mut p = 0usize;
                let mut b = 0usize;
                while end < slice.len() {
                    if slice[end].is_punct("(") {
                        p += 1;
                    } else if slice[end].is_punct(")") {
                        p = p.saturating_sub(1);
                    } else if slice[end].is_punct("{") {
                        b += 1;
                    } else if slice[end].is_punct("}") {
                        if b == 0 {
                            break;
                        }
                        b -= 1;
                    } else if slice[end].is_punct(",") && p == 0 && b == 0 {
                        break;
                    }
                    end += 1;
                }
                return infer_expr_type(
                    &slice[idx + 1..end],
                    local_env,
                    info,
                    mono_rets,
                    rec_worklist,
                );
            }
        }
    }

    // `Enum.Variant` or `expr.field`
    if slice.len() >= 3 && slice[slice.len() - 1].kind == TokKind::Ident {
        if let Some(dot_idx) = prev_sig(slice, slice.len() - 1) {
            if slice[dot_idx].is_punct(".") {
                let field_name = &slice[slice.len() - 1].text;
                if dot_idx == 1 && slice[0].kind == TokKind::Ident {
                    if info.enums.contains_key(&slice[0].text) {
                        return Some(slice[0].text.clone());
                    }
                }
                if let Some(base_ty) =
                    infer_expr_type(&slice[..dot_idx], local_env, info, mono_rets, rec_worklist)
                {
                    if let Some(fields) = lookup_record_fields(&base_ty, info, rec_worklist) {
                        for (fname, fty) in fields {
                            if fname == field_name {
                                return Some(fty.clone());
                            }
                        }
                    }
                }
            }
        }
    }

    // Concrete record literal `RecordName { ... }`
    if slice[0].kind == TokKind::Ident
        && lookup_record_fields(&slice[0].text, info, rec_worklist).is_some()
    {
        if let Some(lb) = next_sig(slice, 1) {
            if slice[lb].is_punct("{") && find_matching(slice, lb, "{", "}") == Some(slice.len() - 1)
            {
                return Some(slice[0].text.clone());
            }
        }
    }

    // Function call `callee<...>(...)` or `callee(...)`
    if slice[0].kind == TokKind::Ident {
        let callee = &slice[0].text;
        if let Some(after_callee) = next_sig(slice, 1) {
            // Explicit type args `callee<T1, T2>(...)`
            if slice[after_callee].is_punct("<") {
                if let Some(gt) = find_matching(slice, after_callee, "<", ">") {
                    if let Some(lp) = next_sig(slice, gt + 1) {
                        if slice[lp].is_punct("(")
                            && find_matching(slice, lp, "(", ")") == Some(slice.len() - 1)
                        {
                            if let Some(tmpl) = info.generic_fns.get(callee) {
                                let targs = split_type_args_top_level(&render_toks(
                                    &slice[after_callee + 1..gt],
                                ));
                                let mut subst = BTreeMap::new();
                                for (tp, ta) in tmpl.type_params.iter().zip(targs.iter()) {
                                    subst.insert(tp.clone(), ta.clone());
                                }
                                return Some(subst_type_name(&tmpl.ret_ty, &subst));
                            }
                        }
                    }
                }
            } else if slice[after_callee].is_punct("(")
                && find_matching(slice, after_callee, "(", ")") == Some(slice.len() - 1)
            {
                if let Some(ret) = mono_rets.get(callee) {
                    return Some(ret.clone());
                }
                if let Some(tmpl) = info.generic_fns.get(callee) {
                    let inner = &slice[after_callee + 1..slice.len() - 1];
                    let arg_spans = split_top_level_args(inner);
                    let mut subst = BTreeMap::new();
                    for (idx, (as_, ae)) in arg_spans.iter().enumerate() {
                        if let Some((_, pty)) = tmpl.params.get(idx) {
                            if let Some(inferred) = infer_expr_type(
                                &inner[*as_..*ae],
                                local_env,
                                info,
                                mono_rets,
                                rec_worklist,
                            ) {
                                bind_type_pattern(
                                    pty,
                                    &inferred,
                                    &tmpl.type_params,
                                    &mut subst,
                                    rec_worklist,
                                );
                            }
                        }
                    }
                    return Some(subst_type_name(&tmpl.ret_ty, &subst));
                }
            }
        }
    }

    if has_arith {
        return Some("Int".to_string());
    }

    None
}

struct MonoWorklist {
    queue: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    mono_rets: BTreeMap<String, String>,
}

impl MonoWorklist {
    fn new(initial_mono_rets: BTreeMap<String, String>) -> Self {
        Self {
            queue: Vec::new(),
            seen: BTreeSet::new(),
            mono_rets: initial_mono_rets,
        }
    }

    fn request(
        &mut self,
        tmpl: &GenericFnTemplate,
        type_args: Vec<String>,
        info: &SpineModuleInfo,
        rec_worklist: &mut RecordMonoWorklist,
    ) -> String {
        let mangled = mangle_generic_fn(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let raw_ret = subst_type_name(&tmpl.ret_ty, &subst);
            let concrete_ret = resolve_type_expr(&raw_ret, info, rec_worklist);
            self.mono_rets.insert(mangled.clone(), concrete_ret);
            self.queue.push((tmpl.name.clone(), type_args));
        }
        mangled
    }
}

fn rewrite_body_tokens(
    body: &[Tok],
    initial_env: &BTreeMap<String, String>,
    type_subst: &BTreeMap<String, String>,
    info: &SpineModuleInfo,
    worklist: &mut MonoWorklist,
    rec_worklist: &mut RecordMonoWorklist,
) -> String {
    let mut env = initial_env.clone();
    let mut out = String::with_capacity(body.len() * 4);
    let mut i = 0usize;

    while i < body.len() {
        // Track `for var in ...` loop variables as `Int`
        if body[i].is_ident("for") {
            if let Some(v_idx) = next_sig(body, i + 1) {
                if body[v_idx].kind == TokKind::Ident {
                    env.insert(body[v_idx].text.clone(), "Int".to_string());
                }
            }
            out.push_str(&body[i].text);
            i += 1;
            continue;
        }

        // Track `let name [: Ty] = expr;` and `var name [: Ty] = expr;`
        if body[i].is_ident("let") || body[i].is_ident("var") {
            if let Some(name_idx) = next_sig(body, i + 1) {
                if body[name_idx].kind == TokKind::Ident {
                    let var_name = body[name_idx].text.clone();
                    if let Some(after_name) = next_sig(body, name_idx + 1) {
                        let mut explicit_ty: Option<String> = None;
                        let eq_idx_opt = if body[after_name].is_punct(":") {
                            let mut scan = after_name + 1;
                            let mut found_eq = None;
                            let mut angle = 0usize;
                            while scan < body.len() {
                                if body[scan].is_punct("<") {
                                    angle += 1;
                                } else if body[scan].is_punct(">") {
                                    angle = angle.saturating_sub(1);
                                } else if angle == 0 && body[scan].is_punct("=") {
                                    found_eq = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }
                            if let Some(eq_idx) = found_eq {
                                explicit_ty = Some(
                                    render_toks(&body[after_name + 1..eq_idx])
                                        .trim()
                                        .to_string(),
                                );
                            }
                            found_eq
                        } else if body[after_name].is_punct("=") {
                            Some(after_name)
                        } else {
                            None
                        };

                        if let Some(eq_idx) = eq_idx_opt {
                            let mut scan = eq_idx + 1;
                            let mut p = 0usize;
                            let mut b = 0usize;
                            let mut semi_idx = None;
                            while scan < body.len() {
                                if body[scan].is_punct("(") {
                                    p += 1;
                                } else if body[scan].is_punct(")") {
                                    p = p.saturating_sub(1);
                                } else if body[scan].is_punct("{") {
                                    b += 1;
                                } else if body[scan].is_punct("}") {
                                    b = b.saturating_sub(1);
                                } else if body[scan].is_punct(";") && p == 0 && b == 0 {
                                    semi_idx = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }

                            if let Some(semi) = semi_idx {
                                let rhs_slice = &body[eq_idx + 1..semi];
                                let resolved_explicit = explicit_ty.map(|ty| {
                                    let sub = subst_type_name(&ty, type_subst);
                                    resolve_type_expr(&sub, info, rec_worklist)
                                });
                                let rewritten_rhs = rewrite_body_tokens(
                                    rhs_slice,
                                    &env,
                                    type_subst,
                                    info,
                                    worklist,
                                    rec_worklist,
                                );
                                let inferred = resolved_explicit.clone().or_else(|| {
                                    let rtoks = lex_simple(&rewritten_rhs);
                                    infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        infer_expr_type(
                                            rhs_slice,
                                            &env,
                                            info,
                                            &worklist.mono_rets,
                                            rec_worklist,
                                        )
                                    })
                                });
                                if let Some(ty) = inferred {
                                    env.insert(var_name.clone(), ty);
                                }
                                if let Some(ref cty) = resolved_explicit {
                                    let kw = &body[i].text;
                                    out.push_str(&format!("{kw} {var_name}: {cty} ="));
                                } else {
                                    out.push_str(&render_toks(&body[i..=eq_idx]));
                                }
                                out.push_str(&rewritten_rhs);
                                out.push(';');
                                i = semi + 1;
                                continue;
                            }
                        }
                    }
                }
            }
            out.push_str(&body[i].text);
            i += 1;
            continue;
        }

        // Check for generic record literal: `Pair<Int, Bool> { ... }` or `Pair { ... }`
        if body[i].kind == TokKind::Ident {
            if let Some(rec_tmpl) = info.generic_records.get(&body[i].text) {
                if let Some(after_name) = next_sig(body, i + 1) {
                    // Explicit type arguments: `Pair<Int, Bool> { first: 10, second: true }`
                    if body[after_name].is_punct("<") {
                        if let Some(gt_idx) = find_matching(body, after_name, "<", ">") {
                            if let Some(lb_idx) = next_sig(body, gt_idx + 1) {
                                if body[lb_idx].is_punct("{") {
                                    if let Some(rb_idx) = find_matching(body, lb_idx, "{", "}") {
                                        let raw_args = split_type_args_top_level(&render_toks(
                                            &body[after_name + 1..gt_idx],
                                        ));
                                        let mut targs: Vec<String> = raw_args
                                            .into_iter()
                                            .map(|a| {
                                                let sub = subst_type_name(&a, type_subst);
                                                resolve_type_expr(&sub, info, rec_worklist)
                                            })
                                            .collect();
                                        while targs.len() < rec_tmpl.type_params.len() {
                                            targs.push("Int".to_string());
                                        }
                                        targs.truncate(rec_tmpl.type_params.len());

                                        let mangled = rec_worklist.request(rec_tmpl, targs, info);
                                        let inner_fields = &body[lb_idx + 1..rb_idx];
                                        let rewritten_fields = rewrite_body_tokens(
                                            inner_fields,
                                            &env,
                                            type_subst,
                                            info,
                                            worklist,
                                            rec_worklist,
                                        );
                                        out.push_str(&mangled);
                                        out.push_str(" {");
                                        out.push_str(&rewritten_fields);
                                        out.push('}');
                                        i = rb_idx + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }

                    // Inferred type arguments: `Pair { first: 10, second: true }` or `Pair { ..base, first: 20 }`
                    if body[after_name].is_punct("{") {
                        if let Some(rb_idx) = find_matching(body, after_name, "{", "}") {
                            let inner_fields = &body[after_name + 1..rb_idx];
                            let field_spans = split_top_level_args(inner_fields);
                            let mut inferred_subst: BTreeMap<String, String> = BTreeMap::new();
                            let mut rewritten_fields: Vec<String> =
                                Vec::with_capacity(field_spans.len());

                            for (fs, fe) in field_spans {
                                let fslice = &inner_fields[fs..fe];
                                let Some(first_idx) = next_sig(fslice, 0) else {
                                    continue;
                                };
                                // Handle record spread `..base`
                                if fslice[first_idx].is_punct("..") {
                                    let base_slice = &fslice[first_idx + 1..];
                                    let rewritten_base = rewrite_body_tokens(
                                        base_slice,
                                        &env,
                                        type_subst,
                                        info,
                                        worklist,
                                        rec_worklist,
                                    );
                                    let rtoks = lex_simple(&rewritten_base);
                                    let base_ty = infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        infer_expr_type(
                                            base_slice,
                                            &env,
                                            info,
                                            &worklist.mono_rets,
                                            rec_worklist,
                                        )
                                    });
                                    if let Some(bty) = base_ty {
                                        if let Some((orig_name, orig_args)) =
                                            rec_worklist.mangled_origin.get(&bty)
                                        {
                                            if orig_name == &rec_tmpl.name {
                                                for (tp, oa) in rec_tmpl
                                                    .type_params
                                                    .iter()
                                                    .zip(orig_args.iter())
                                                {
                                                    inferred_subst
                                                        .entry(tp.clone())
                                                        .or_insert_with(|| oa.clone());
                                                }
                                            }
                                        }
                                    }
                                    rewritten_fields
                                        .push(format!("..{}", rewritten_base.trim()));
                                    continue;
                                }

                                if fslice[first_idx].kind == TokKind::Ident {
                                    if let Some(colon_idx) = next_sig(fslice, first_idx + 1) {
                                        if fslice[colon_idx].is_punct(":") {
                                            let fname = &fslice[first_idx].text;
                                            let val_slice = &fslice[colon_idx + 1..];
                                            let rewritten_val = rewrite_body_tokens(
                                                val_slice,
                                                &env,
                                                type_subst,
                                                info,
                                                worklist,
                                                rec_worklist,
                                            );
                                            let rtoks = lex_simple(&rewritten_val);
                                            let val_ty = infer_expr_type(
                                                &rtoks,
                                                &env,
                                                info,
                                                &worklist.mono_rets,
                                                rec_worklist,
                                            )
                                            .or_else(|| {
                                                infer_expr_type(
                                                    val_slice,
                                                    &env,
                                                    info,
                                                    &worklist.mono_rets,
                                                    rec_worklist,
                                                )
                                            });
                                            if let Some(vty) = val_ty {
                                                if let Some((_, fty_pat)) = rec_tmpl
                                                    .fields
                                                    .iter()
                                                    .find(|(n, _)| n == fname)
                                                {
                                                    bind_type_pattern(
                                                        fty_pat,
                                                        &vty,
                                                        &rec_tmpl.type_params,
                                                        &mut inferred_subst,
                                                        rec_worklist,
                                                    );
                                                }
                                            }
                                            rewritten_fields
                                                .push(format!("{fname}: {}", rewritten_val.trim()));
                                            continue;
                                        }
                                    }
                                }

                                let rewritten_other = rewrite_body_tokens(
                                    fslice,
                                    &env,
                                    type_subst,
                                    info,
                                    worklist,
                                    rec_worklist,
                                );
                                rewritten_fields.push(rewritten_other.trim().to_string());
                            }

                            let targs: Vec<String> = rec_tmpl
                                .type_params
                                .iter()
                                .map(|tp| {
                                    inferred_subst
                                        .get(tp)
                                        .cloned()
                                        .unwrap_or_else(|| "Int".to_string())
                                })
                                .collect();
                            let mangled = rec_worklist.request(rec_tmpl, targs, info);
                            out.push_str(&mangled);
                            out.push_str(" { ");
                            out.push_str(&rewritten_fields.join(", "));
                            out.push_str(" }");
                            i = rb_idx + 1;
                            continue;
                        }
                    }
                }
            }
        }

        // Check for generic function call: `gname<T1, ...>(args)` or `gname(args)`
        if body[i].kind == TokKind::Ident {
            if let Some(tmpl) = info.generic_fns.get(&body[i].text) {
                if let Some(after_name) = next_sig(body, i + 1) {
                    // Explicit type arguments: `gname<T1, T2>(...)`
                    if body[after_name].is_punct("<") {
                        if let Some(gt_idx) = find_matching(body, after_name, "<", ">") {
                            if let Some(lp_idx) = next_sig(body, gt_idx + 1) {
                                if body[lp_idx].is_punct("(") {
                                    if let Some(rp_idx) = find_matching(body, lp_idx, "(", ")") {
                                        let raw_args = split_type_args_top_level(&render_toks(
                                            &body[after_name + 1..gt_idx],
                                        ));
                                        let mut targs: Vec<String> = raw_args
                                            .into_iter()
                                            .map(|a| {
                                                let sub = subst_type_name(&a, type_subst);
                                                resolve_type_expr(&sub, info, rec_worklist)
                                            })
                                            .collect();
                                        while targs.len() < tmpl.type_params.len() {
                                            targs.push("Int".to_string());
                                        }
                                        targs.truncate(tmpl.type_params.len());

                                        let inner_args = &body[lp_idx + 1..rp_idx];
                                        let rewritten_args = rewrite_body_tokens(
                                            inner_args,
                                            &env,
                                            type_subst,
                                            info,
                                            worklist,
                                            rec_worklist,
                                        );
                                        let mangled =
                                            worklist.request(tmpl, targs, info, rec_worklist);
                                        out.push_str(&mangled);
                                        out.push('(');
                                        out.push_str(&rewritten_args);
                                        out.push(')');
                                        i = rp_idx + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }

                    // Inferred type arguments: `gname(args)` — specialize inner args FIRST
                    // so nested generic calls like `id(id(x))` and `select_left(id(x), id(b))`
                    // resolve inner return types before inferring outer type arguments.
                    if body[after_name].is_punct("(") {
                        if let Some(rp_idx) = find_matching(body, after_name, "(", ")") {
                            let inner_args = &body[after_name + 1..rp_idx];
                            let arg_spans = split_top_level_args(inner_args);
                            let mut subst: BTreeMap<String, String> = BTreeMap::new();
                            let mut rewritten_parts: Vec<String> =
                                Vec::with_capacity(arg_spans.len());

                            for (arg_idx, (as_, ae)) in arg_spans.iter().enumerate() {
                                let arg_slice = &inner_args[*as_..*ae];
                                let rewritten_arg = rewrite_body_tokens(
                                    arg_slice,
                                    &env,
                                    type_subst,
                                    info,
                                    worklist,
                                    rec_worklist,
                                );
                                if let Some((_, pty)) = tmpl.params.get(arg_idx) {
                                    let rtoks = lex_simple(&rewritten_arg);
                                    let inferred = infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        infer_expr_type(
                                            arg_slice,
                                            &env,
                                            info,
                                            &worklist.mono_rets,
                                            rec_worklist,
                                        )
                                    });
                                    if let Some(ty) = inferred {
                                        bind_type_pattern(
                                            pty,
                                            &ty,
                                            &tmpl.type_params,
                                            &mut subst,
                                            rec_worklist,
                                        );
                                    }
                                }
                                rewritten_parts.push(rewritten_arg.trim().to_string());
                            }

                            let targs: Vec<String> = tmpl
                                .type_params
                                .iter()
                                .map(|tp| {
                                    subst
                                        .get(tp)
                                        .cloned()
                                        .unwrap_or_else(|| "Int".to_string())
                                })
                                .collect();
                            let mangled = worklist.request(tmpl, targs, info, rec_worklist);
                            out.push_str(&mangled);
                            out.push('(');
                            out.push_str(&rewritten_parts.join(", "));
                            out.push(')');
                            i = rp_idx + 1;
                            continue;
                        }
                    }
                }
            }
        }

        out.push_str(&body[i].text);
        i += 1;
    }

    out
}

fn find_matching_backward(toks: &[Tok], close_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut idx = close_idx;
    loop {
        if toks[idx].is_punct(close) {
            depth += 1;
        } else if toks[idx].is_punct(open) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
        if idx == 0 {
            break;
        }
        idx -= 1;
    }
    None
}

fn is_pipe_boundary_keyword(s: &str) -> bool {
    matches!(
        s,
        "let" | "var" | "if" | "else" | "match" | "return" | "for" | "in" | "while"
    )
}

fn find_pipe_lhs_start_simple(out_toks: &[Tok]) -> Option<usize> {
    let mut pos = prev_sig(out_toks, out_toks.len())?;
    let mut lhs_start: Option<usize> = None;

    loop {
        if out_toks[pos].is_punct(")") {
            let lp = find_matching_backward(out_toks, pos, "(", ")")?;
            lhs_start = Some(lp);
            let Some(p) = prev_sig(out_toks, lp) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = prev_sig(out_toks, lt) {
                        if out_toks[head].kind == TokKind::Ident
                            && !is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                            pos = head;
                            if let Some(before) = prev_sig(out_toks, pos) {
                                if out_toks[before].is_punct(".") {
                                    pos = before;
                                    continue;
                                }
                            }
                            break;
                        }
                    }
                }
                break;
            }
            if out_toks[p].kind == TokKind::Ident && !is_pipe_boundary_keyword(&out_toks[p].text) {
                lhs_start = Some(p);
                pos = p;
                if let Some(before) = prev_sig(out_toks, pos) {
                    if out_toks[before].is_punct(".") {
                        pos = before;
                        continue;
                    }
                }
                break;
            }
            break;
        } else if out_toks[pos].is_punct("}") {
            let lb = find_matching_backward(out_toks, pos, "{", "}")?;
            lhs_start = Some(lb);
            let Some(p) = prev_sig(out_toks, lb) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = prev_sig(out_toks, lt) {
                        if out_toks[head].kind == TokKind::Ident
                            && !is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                            break;
                        }
                    }
                }
                break;
            }
            if out_toks[p].kind == TokKind::Ident && !is_pipe_boundary_keyword(&out_toks[p].text) {
                lhs_start = Some(p);
            }
            break;
        } else if out_toks[pos].is_punct(".") {
            let Some(p) = prev_sig(out_toks, pos) else {
                break;
            };
            pos = p;
            continue;
        } else if out_toks[pos].kind == TokKind::Number || out_toks[pos].kind == TokKind::StrLit {
            lhs_start = Some(pos);
            break;
        } else if out_toks[pos].kind == TokKind::Ident
            && !is_pipe_boundary_keyword(&out_toks[pos].text)
        {
            lhs_start = Some(pos);
            let Some(p) = prev_sig(out_toks, pos) else {
                break;
            };
            if out_toks[p].is_punct(".") {
                pos = p;
                continue;
            }
            break;
        } else {
            break;
        }
    }

    lhs_start
}

/// Lightweight fallback pipe expander (`lhs |> f`, `lhs |> f(a)`, `lhs |> f<T>`)
/// used when generic record declarations have not yet been monomorphized and
/// `desugar_surface_gift` has not yet run on the concrete record names.
fn desugar_pipes_in_toks(toks: &[Tok]) -> String {
    let mut out_toks: Vec<Tok> = Vec::with_capacity(toks.len());
    let mut i = 0usize;

    while i < toks.len() {
        if toks[i].is_punct("(") {
            if let Some(rp) = find_matching(toks, i, "(", ")") {
                out_toks.push(toks[i].clone());
                let inner = desugar_pipes_in_toks(&toks[i + 1..rp]);
                out_toks.extend(lex_simple(&inner));
                out_toks.push(toks[rp].clone());
                i = rp + 1;
                continue;
            }
        }
        if toks[i].is_punct("{") {
            if let Some(rb) = find_matching(toks, i, "{", "}") {
                out_toks.push(toks[i].clone());
                let inner = desugar_pipes_in_toks(&toks[i + 1..rb]);
                out_toks.extend(lex_simple(&inner));
                out_toks.push(toks[rb].clone());
                i = rb + 1;
                continue;
            }
        }
        if toks[i].is_punct("|>") {
            if let (Some(lhs_start), Some(rhs_first)) = (
                find_pipe_lhs_start_simple(&out_toks),
                next_sig(toks, i + 1),
            ) {
                if toks[rhs_first].kind == TokKind::Ident {
                    let lhs_toks: Vec<Tok> = out_toks.drain(lhs_start..).collect();
                    let lhs_str = render_toks(&lhs_toks).trim().to_string();
                    let func_name = &toks[rhs_first].text;
                    let (callee_head, after_head) =
                        if let Some(lt) = next_sig(toks, rhs_first + 1) {
                            if toks[lt].is_punct("<") {
                                if let Some(gt) = find_matching(toks, lt, "<", ">") {
                                    (
                                        format!("{func_name}{}", render_toks(&toks[lt..=gt])),
                                        gt + 1,
                                    )
                                } else {
                                    (func_name.clone(), rhs_first + 1)
                                }
                            } else {
                                (func_name.clone(), rhs_first + 1)
                            }
                        } else {
                            (func_name.clone(), rhs_first + 1)
                        };

                    let (call_str, rhs_end) = if let Some(lp) = next_sig(toks, after_head) {
                        if toks[lp].is_punct("(") {
                            if let Some(rp) = find_matching(toks, lp, "(", ")") {
                                let args = desugar_pipes_in_toks(&toks[lp + 1..rp]);
                                let args_trimmed = args.trim();
                                let call = if args_trimmed.is_empty() {
                                    format!("{callee_head}({lhs_str})")
                                } else {
                                    format!("{callee_head}({lhs_str}, {args_trimmed})")
                                };
                                (call, rp + 1)
                            } else {
                                (format!("{callee_head}({lhs_str})"), after_head)
                            }
                        } else {
                            (format!("{callee_head}({lhs_str})"), after_head)
                        }
                    } else {
                        (format!("{callee_head}({lhs_str})"), after_head)
                    };

                    out_toks.extend(lex_simple(&call_str));
                    i = rhs_end;
                    continue;
                }
            }
        }
        out_toks.push(toks[i].clone());
        i += 1;
    }

    render_toks(&out_toks)
}

fn desugar_pipes_fallback(source: &str) -> String {
    if !source.contains("|>") {
        return source.to_string();
    }
    let toks = lex_simple(source);
    desugar_pipes_in_toks(&toks)
}

/// Rewrites generic record type applications (`Pair<Int, Bool>`) inside a
/// non-generic function's parameter/return signature (`(...) -> Ret`).
fn rewrite_signature_tokens(
    sig_toks: &[Tok],
    info: &SpineModuleInfo,
    rec_worklist: &mut RecordMonoWorklist,
) -> String {
    let mut out = String::with_capacity(sig_toks.len() * 4);
    let mut i = 0usize;
    while i < sig_toks.len() {
        if sig_toks[i].kind == TokKind::Ident
            && info.generic_records.contains_key(&sig_toks[i].text)
        {
            if let Some(lt) = next_sig(sig_toks, i + 1) {
                if sig_toks[lt].is_punct("<") {
                    if let Some(gt) = find_matching(sig_toks, lt, "<", ">") {
                        let raw_ty = render_toks(&sig_toks[i..=gt]);
                        let resolved = resolve_type_expr(&raw_ty, info, rec_worklist);
                        out.push_str(&resolved);
                        i = gt + 1;
                        continue;
                    }
                }
            }
        }
        out.push_str(&sig_toks[i].text);
        i += 1;
    }
    out
}

/// Reconstructs an owned value for a borrow-first `Record` or `Enum` parameter
/// when returned directly from a monomorphized function (e.g. `id_mono_rec(x)`),
/// guaranteeing zero `&Rec` vs `Rec` mismatches and zero `.clone()` calls under
/// `spine_stage6_rust0` and `rustc --edition 2024 -C opt-level=3 -D warnings`.
fn owned_reconstruction_for_param(
    param_name: &str,
    ret_ty: &str,
    info: &SpineModuleInfo,
    rec_worklist: &RecordMonoWorklist,
) -> Option<String> {
    if let Some(fields) = lookup_record_fields(ret_ty, info, rec_worklist) {
        let field_inits: Vec<String> = fields
            .iter()
            .map(|(fname, _)| format!("{fname}: {param_name}.{fname}"))
            .collect();
        return Some(format!("{ret_ty} {{ {} }}", field_inits.join(", ")));
    }
    if let Some(variants) = info.enums.get(ret_ty) {
        let arms: Vec<String> = variants
            .iter()
            .map(|v| format!("{ret_ty}.{v} => {ret_ty}.{v}"))
            .collect();
        return Some(format!("match {param_name} {{ {}, }}", arms.join(", ")));
    }
    None
}

/// Rewrites direct borrowed-parameter returns inside a specialized function body
/// (supporting bare `x` as well as `if cond { a } else { b }` tails) so owned
/// `Record`/`Enum` return types compile cleanly under Rust-0 borrow-first ABI.
fn ensure_owned_return_expr(
    body_str: &str,
    ret_ty: &str,
    borrowed_ret_params: &BTreeSet<String>,
    info: &SpineModuleInfo,
    rec_worklist: &RecordMonoWorklist,
) -> String {
    if borrowed_ret_params.is_empty()
        || (lookup_record_fields(ret_ty, info, rec_worklist).is_none()
            && !info.enums.contains_key(ret_ty))
    {
        return body_str.to_string();
    }

    let trimmed = body_str.trim();
    if borrowed_ret_params.contains(trimmed) {
        if let Some(recon) = owned_reconstruction_for_param(trimmed, ret_ty, info, rec_worklist) {
            return format!("\n    {recon}\n");
        }
    }

    let toks = lex_simple(body_str);
    if let Some(first) = next_sig(&toks, 0) {
        if toks[first].is_ident("if") {
            let mut out = String::with_capacity(body_str.len() + 64);
            let mut i = 0usize;
            while i < toks.len() {
                if toks[i].is_punct("{") {
                    if let Some(rb) = find_matching(&toks, i, "{", "}") {
                        let inner_str = render_toks(&toks[i + 1..rb]);
                        let inner_trimmed = inner_str.trim();
                        if borrowed_ret_params.contains(inner_trimmed) {
                            if let Some(recon) = owned_reconstruction_for_param(
                                inner_trimmed,
                                ret_ty,
                                info,
                                rec_worklist,
                            ) {
                                out.push_str("{ ");
                                out.push_str(&recon);
                                out.push_str(" }");
                                i = rb + 1;
                                continue;
                            }
                        }
                    }
                }
                out.push_str(&toks[i].text);
                i += 1;
            }
            return out;
        }
    }

    body_str.to_string()
}

fn normalize_generic_records_and_fns_round(source: &str) -> String {
    let toks = lex_simple(source);
    let info = collect_spine_module_info(&toks);
    if info.generic_fns.is_empty() && info.generic_records.is_empty() {
        return source.to_string();
    }

    let mut rec_worklist = RecordMonoWorklist::new();
    let mut worklist = MonoWorklist::new(info.mono_fn_rets.clone());
    let empty_subst: BTreeMap<String, String> = BTreeMap::new();

    // 1. Rewrite all non-generic function signatures & bodies, discovering initial
    //    generic record and generic function instantiations.
    let mut mono_sig_rewrites: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    let mut mono_body_rewrites: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for mf in &info.mono_fns {
        let rewritten_sig =
            rewrite_signature_tokens(&toks[mf.sig_start..mf.sig_end], &info, &mut rec_worklist);
        mono_sig_rewrites.insert(mf.sig_start, (mf.sig_end, rewritten_sig));

        let mut env = BTreeMap::new();
        for (pname, pty) in &mf.params {
            let resolved_ty = resolve_type_expr(pty, &info, &mut rec_worklist);
            env.insert(pname.clone(), resolved_ty);
        }
        let rewritten = rewrite_body_tokens(
            &toks[mf.body_start..mf.body_end],
            &env,
            &empty_subst,
            &info,
            &mut worklist,
            &mut rec_worklist,
        );
        mono_body_rewrites.insert(mf.body_start, (mf.body_end, rewritten));
    }

    // 2. Drain function worklist (handles transitive & nested generic calls).
    let mut emitted_specs: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    let max_specializations = 64usize;

    while cursor < worklist.queue.len() && cursor < max_specializations {
        let (fn_name, type_args) = worklist.queue[cursor].clone();
        cursor += 1;

        let Some(tmpl) = info.generic_fns.get(&fn_name) else {
            continue;
        };

        let mut subst = BTreeMap::new();
        for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
            subst.insert(tp.clone(), ta.clone());
        }

        let mangled = mangle_generic_fn(&fn_name, &type_args);
        let mut concrete_params = Vec::with_capacity(tmpl.params.len());
        let mut env = BTreeMap::new();
        let raw_ret = subst_type_name(&tmpl.ret_ty, &subst);
        let concrete_ret = resolve_type_expr(&raw_ret, &info, &mut rec_worklist);
        let mut borrowed_ret_params = BTreeSet::new();

        for (pname, pty) in &tmpl.params {
            let raw_cty = subst_type_name(pty, &subst);
            let cty = resolve_type_expr(&raw_cty, &info, &mut rec_worklist);
            env.insert(pname.clone(), cty.clone());
            if cty == concrete_ret {
                borrowed_ret_params.insert(pname.clone());
            }
            concrete_params.push(format!("{pname}: {cty}"));
        }

        let raw_body = rewrite_body_tokens(
            &toks[tmpl.body_start..tmpl.body_end],
            &env,
            &subst,
            &info,
            &mut worklist,
            &mut rec_worklist,
        );
        let owned_body = ensure_owned_return_expr(
            &raw_body,
            &concrete_ret,
            &borrowed_ret_params,
            &info,
            &rec_worklist,
        );

        let spec_fn = format!(
            "fn {mangled}({}) -> {concrete_ret} {{{owned_body}}}",
            concrete_params.join(", ")
        );
        emitted_specs.push(spec_fn);
    }

    // 3. Collect specialized PascalCase record declarations in deterministic request order.
    let mut emitted_records: Vec<String> = Vec::with_capacity(rec_worklist.ordered.len());
    for (rec_name, type_args) in &rec_worklist.ordered {
        if let Some(tmpl) = info.generic_records.get(rec_name) {
            let mangled = mangle_generic_record(rec_name, type_args);
            if let Some(fields) = rec_worklist.concrete_fields.get(&mangled) {
                let field_strs: Vec<String> = fields
                    .iter()
                    .map(|(fname, fty)| format!("{fname}: {fty}"))
                    .collect();
                let vis = if tmpl.is_pub { "pub " } else { "" };
                emitted_records.push(format!(
                    "{vis}type {mangled} = {{ {} }};",
                    field_strs.join(", ")
                ));
            }
        }
    }

    // 4. Reconstruct module source: replace generic record templates with PascalCase
    //    specialized records, replace generic fn templates with snake_case specialized fns,
    //    and splice rewritten non-generic signatures & bodies.
    let mut generic_record_spans: BTreeMap<usize, usize> = BTreeMap::new();
    for tmpl in info.generic_records.values() {
        generic_record_spans.insert(tmpl.decl_start, tmpl.decl_end);
    }
    let mut generic_fn_spans: BTreeMap<usize, usize> = BTreeMap::new();
    for tmpl in info.generic_fns.values() {
        generic_fn_spans.insert(tmpl.decl_start, tmpl.decl_end);
    }

    let mut out = String::with_capacity(
        source.len() + emitted_records.len() * 96 + emitted_specs.len() * 128,
    );
    let mut records_inserted = false;
    let mut specs_inserted = false;
    let mut i = 0usize;

    while i < toks.len() {
        if let Some(&decl_end) = generic_record_spans.get(&i) {
            if !records_inserted {
                for rec_decl in &emitted_records {
                    out.push_str(rec_decl);
                    out.push('\n');
                }
                records_inserted = true;
            }
            i = decl_end + 1;
            continue;
        }
        if let Some(&decl_end) = generic_fn_spans.get(&i) {
            if !specs_inserted {
                for spec in &emitted_specs {
                    out.push_str(spec);
                    out.push_str("\n\n");
                }
                specs_inserted = true;
            }
            i = decl_end + 1;
            continue;
        }
        if let Some((sig_end, rewritten_sig)) = mono_sig_rewrites.get(&i) {
            out.push_str(rewritten_sig);
            i = *sig_end;
            continue;
        }
        if let Some((body_end, rewritten)) = mono_body_rewrites.get(&i) {
            out.push_str(rewritten);
            i = *body_end;
            continue;
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    out
}

/// Lightweight, deterministic, idempotent generic call-site & generic record
/// monomorphizer for the 6-stage single spine.
///
/// Iterates up to 4 fixed-point rounds combining:
/// - Surface desugaring (`desugar_surface_gift` plus pipe expansion fallback when
///   generic record declarations have not yet been instantiated)
/// - Generic record specialization (`type Boxed<T> = { val: T };`,
///   `type Pair<A, B> = { first: A, second: B };` with explicit `Pair<Int, Bool> { ... }`
///   or inferred `Pair { ... }` lowered into PascalCase `PairMonoIntBool`)
/// - Nested generic function specialization (`id(id(x))`, `select_left(id(x), id(b))`,
///   `v |> id |> id`) resolving inner calls first so outer calls infer concrete types.
///
/// If no generic declarations remain, returns the canonical source untouched.
pub fn normalize_generic_calls_for_spine(source: &str) -> String {
    let mut current = source.to_string();

    for _round in 0..4 {
        let toks = lex_simple(&current);
        let info = collect_spine_module_info(&toks);

        let after_surface = if !info.generic_records.is_empty() {
            // Expand pipes before generic record/function monomorphization so
            // record literals and nested calls see canonical call syntax.
            desugar_pipes_fallback(&current)
        } else {
            match desugar_surface_gift(&current) {
                Ok(rep) => rep.canonical_source,
                Err(_) => desugar_pipes_fallback(&current),
            }
        };

        let next = normalize_generic_records_and_fns_round(&after_surface);
        if next == current {
            break;
        }
        current = next;
    }

    current
}

