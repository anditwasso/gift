// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

use std::collections::{BTreeMap, BTreeSet};

use crate::spine_stage1_cst_hir::SourceFile;

// ============================================================================
// Cross-Module Generic & Polymorphic Workspace Pre-Normalizer, Corpus & Oracle
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WsTokKind {
    Trivia,
    StrLit,
    Number,
    Ident,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WsTok {
    kind: WsTokKind,
    text: String,
}

impl WsTok {
    fn is_trivia(&self) -> bool {
        self.kind == WsTokKind::Trivia
    }

    fn is_ident(&self, s: &str) -> bool {
        self.kind == WsTokKind::Ident && self.text == s
    }

    fn is_punct(&self, s: &str) -> bool {
        self.kind == WsTokKind::Punct && self.text == s
    }
}

fn ws_lex_simple(src: &str) -> Vec<WsTok> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < len {
        let ch = bytes[i];
        let start = i;

        if ch.is_ascii_whitespace() {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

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
            out.push(WsTok {
                kind: WsTokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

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
            out.push(WsTok {
                kind: WsTokKind::StrLit,
                text: src[start..i].to_string(),
            });
            continue;
        }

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
            out.push(WsTok {
                kind: WsTokKind::Number,
                text: src[start..i].to_string(),
            });
            continue;
        }

        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(WsTok {
                kind: WsTokKind::Ident,
                text: src[start..i].to_string(),
            });
            continue;
        }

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
                out.push(WsTok {
                    kind: WsTokKind::Punct,
                    text: src[start..i].to_string(),
                });
                continue;
            }
        }

        let c = src[i..].chars().next().unwrap_or('?');
        i += c.len_utf8();
        out.push(WsTok {
            kind: WsTokKind::Punct,
            text: src[start..i].to_string(),
        });
    }

    out
}

fn ws_next_sig(toks: &[WsTok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn ws_prev_sig(toks: &[WsTok], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !toks[i].is_trivia() {
            return Some(i);
        }
    }
    None
}

fn ws_find_matching(toks: &[WsTok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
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

fn ws_find_matching_backward(
    toks: &[WsTok],
    close_idx: usize,
    open: &str,
    close: &str,
) -> Option<usize> {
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

fn ws_render_toks(toks: &[WsTok]) -> String {
    let mut out = String::new();
    for t in toks {
        out.push_str(&t.text);
    }
    out
}

fn ws_split_top_level_args(toks: &[WsTok]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;

    for (idx, t) in toks.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if t.is_punct("<") && paren == 0 && brace == 0 {
            let looks_like_type_arg = ws_prev_sig(toks, idx)
                .is_some_and(|p| toks[p].kind == WsTokKind::Ident);
            if looks_like_type_arg {
                angle += 1;
            }
        } else if t.is_punct(">") && paren == 0 && brace == 0 && angle > 0 {
            angle -= 1;
        } else if t.is_punct(",") && paren == 0 && brace == 0 && angle == 0 {
            if ws_next_sig(&toks[start..idx], 0).is_some() {
                spans.push((start, idx));
            }
            start = idx + 1;
        }
    }
    if ws_next_sig(&toks[start..], 0).is_some() {
        spans.push((start, toks.len()));
    }
    spans
}

fn ws_split_type_args_top_level(inner: &str) -> Vec<String> {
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

fn ws_parse_params(param_toks: &[WsTok]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (s, e) in ws_split_top_level_args(param_toks) {
        let slice = &param_toks[s..e];
        let Some(name_idx) = ws_next_sig(slice, 0) else {
            continue;
        };
        if slice[name_idx].kind != WsTokKind::Ident {
            continue;
        }
        let pname = slice[name_idx].text.clone();
        let Some(colon_idx) = ws_next_sig(slice, name_idx + 1) else {
            continue;
        };
        if !slice[colon_idx].is_punct(":") {
            continue;
        }
        let pty = ws_render_toks(&slice[colon_idx + 1..]).trim().to_string();
        if !pty.is_empty() {
            out.push((pname, pty));
        }
    }
    out
}

fn ws_is_pipe_boundary_keyword(s: &str) -> bool {
    matches!(
        s,
        "let" | "var" | "if" | "else" | "match" | "return" | "for" | "in" | "while"
    )
}

fn ws_find_pipe_lhs_start(out_toks: &[WsTok]) -> Option<usize> {
    let mut pos = ws_prev_sig(out_toks, out_toks.len())?;
    let mut lhs_start: Option<usize> = None;

    loop {
        if out_toks[pos].is_punct(")") {
            let lp = ws_find_matching_backward(out_toks, pos, "(", ")")?;
            lhs_start = Some(lp);
            let Some(p) = ws_prev_sig(out_toks, lp) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = ws_find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = ws_prev_sig(out_toks, lt) {
                        if out_toks[head].kind == WsTokKind::Ident
                            && !ws_is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                            pos = head;
                            if let Some(before) = ws_prev_sig(out_toks, pos) {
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
            if out_toks[p].kind == WsTokKind::Ident
                && !ws_is_pipe_boundary_keyword(&out_toks[p].text)
            {
                lhs_start = Some(p);
                pos = p;
                if let Some(before) = ws_prev_sig(out_toks, pos) {
                    if out_toks[before].is_punct(".") {
                        pos = before;
                        continue;
                    }
                }
                break;
            }
            break;
        } else if out_toks[pos].is_punct("}") {
            let lb = ws_find_matching_backward(out_toks, pos, "{", "}")?;
            lhs_start = Some(lb);
            let Some(p) = ws_prev_sig(out_toks, lb) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = ws_find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = ws_prev_sig(out_toks, lt) {
                        if out_toks[head].kind == WsTokKind::Ident
                            && !ws_is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                        }
                    }
                }
                break;
            }
            if out_toks[p].kind == WsTokKind::Ident
                && !ws_is_pipe_boundary_keyword(&out_toks[p].text)
            {
                lhs_start = Some(p);
            }
            break;
        } else if out_toks[pos].kind == WsTokKind::Ident
            || out_toks[pos].kind == WsTokKind::Number
            || out_toks[pos].kind == WsTokKind::StrLit
        {
            if out_toks[pos].kind == WsTokKind::Ident
                && ws_is_pipe_boundary_keyword(&out_toks[pos].text)
            {
                break;
            }
            lhs_start = Some(pos);
            let Some(before) = ws_prev_sig(out_toks, pos) else {
                break;
            };
            if out_toks[before].is_punct(".") {
                if let Some(prev_obj) = ws_prev_sig(out_toks, before) {
                    pos = prev_obj;
                    continue;
                }
            }
            break;
        } else {
            break;
        }
    }

    lhs_start
}

fn ws_desugar_pipes_in_source(src: &str) -> String {
    if !src.contains("|>") {
        return src.to_string();
    }
    let toks = ws_lex_simple(src);
    let mut out_toks: Vec<WsTok> = Vec::with_capacity(toks.len());
    let mut i = 0usize;

    while i < toks.len() {
        if toks[i].is_punct("|>") {
            if let Some(lhs_start) = ws_find_pipe_lhs_start(&out_toks) {
                if let Some(rhs_idx) = ws_next_sig(&toks, i + 1) {
                    if toks[rhs_idx].kind == WsTokKind::Ident {
                        let callee_name = toks[rhs_idx].text.clone();
                        let mut cursor = rhs_idx + 1;
                        let mut type_arg_suffix = String::new();

                        if let Some(after_name) = ws_next_sig(&toks, cursor) {
                            if toks[after_name].is_punct("<") {
                                if let Some(gt_idx) =
                                    ws_find_matching(&toks, after_name, "<", ">")
                                {
                                    type_arg_suffix =
                                        ws_render_toks(&toks[after_name..=gt_idx]);
                                    cursor = gt_idx + 1;
                                }
                            }
                        }

                        let mut extra_args: Option<String> = None;
                        if let Some(after_ty) = ws_next_sig(&toks, cursor) {
                            if toks[after_ty].is_punct("(") {
                                if let Some(rp_idx) =
                                    ws_find_matching(&toks, after_ty, "(", ")")
                                {
                                    let inner =
                                        ws_render_toks(&toks[after_ty + 1..rp_idx])
                                            .trim()
                                            .to_string();
                                    extra_args = Some(inner);
                                    cursor = rp_idx + 1;
                                }
                            }
                        }

                        let lhs_slice: Vec<WsTok> = out_toks.drain(lhs_start..).collect();
                        let lhs_str = ws_render_toks(&lhs_slice).trim().to_string();
                        let call_str = match extra_args {
                            Some(args) if !args.is_empty() => {
                                format!("{callee_name}{type_arg_suffix}({lhs_str}, {args})")
                            }
                            _ => format!("{callee_name}{type_arg_suffix}({lhs_str})"),
                        };
                        out_toks.extend(ws_lex_simple(&call_str));
                        i = cursor;
                        continue;
                    }
                }
            }
        }
        out_toks.push(toks[i].clone());
        i += 1;
    }

    ws_render_toks(&out_toks)
}

#[derive(Debug, Clone)]
struct WsGenericRecordDef {
    owner_file: usize,
    owner_mod: Option<String>,
    is_pub: bool,
    name: String,
    type_params: Vec<String>,
    fields: Vec<(String, String)>,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct WsGenericFnDef {
    owner_file: usize,
    owner_mod: Option<String>,
    is_pub: bool,
    name: String,
    type_params: Vec<String>,
    params: Vec<(String, String)>,
    ret_ty: String,
    body_toks: Vec<WsTok>,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct WsMonoFnSpan {
    params: Vec<(String, String)>,
    sig_start: usize,
    sig_end: usize,
    body_start: usize,
    body_end: usize,
}

#[derive(Debug, Default)]
struct WsDeclIndex {
    file_mods: Vec<Option<String>>,
    file_imports: Vec<BTreeSet<String>>,
    enums: BTreeMap<String, Vec<String>>,
    records: BTreeMap<String, Vec<(String, String)>>,
    generic_records: BTreeMap<String, WsGenericRecordDef>,
    generic_fns: BTreeMap<String, WsGenericFnDef>,
    mono_fn_rets: BTreeMap<String, String>,
    file_mono_fns: Vec<Vec<WsMonoFnSpan>>,
}

impl WsDeclIndex {
    fn is_accessible(
        &self,
        caller_file: usize,
        owner_file: usize,
        owner_mod: Option<&str>,
        sym_name: &str,
        is_pub: bool,
    ) -> bool {
        if caller_file == owner_file {
            return true;
        }
        if !is_pub {
            return false;
        }
        let Some(omod) = owner_mod else {
            return true;
        };
        let imports = &self.file_imports[caller_file];
        let qualified = format!("{omod}.{sym_name}");
        imports.contains(omod) || imports.contains(&qualified)
    }
}

fn ws_collect_workspace_decls(file_toks: &[Vec<WsTok>]) -> WsDeclIndex {
    let mut index = WsDeclIndex {
        file_mods: vec![None; file_toks.len()],
        file_imports: vec![BTreeSet::new(); file_toks.len()],
        file_mono_fns: vec![Vec::new(); file_toks.len()],
        ..WsDeclIndex::default()
    };

    for (file_idx, toks) in file_toks.iter().enumerate() {
        let mut i = 0usize;
        while i < toks.len() {
            if toks[i].is_trivia() {
                i += 1;
                continue;
            }

            // `module pkg.types;`
            if toks[i].is_ident("module") {
                let mut scan = i + 1;
                let mut parts = Vec::new();
                while scan < toks.len() && !toks[scan].is_punct(";") {
                    if toks[scan].kind == WsTokKind::Ident {
                        parts.push(toks[scan].text.clone());
                    }
                    scan += 1;
                }
                if !parts.is_empty() {
                    index.file_mods[file_idx] = Some(parts.join("."));
                }
                i = (scan + 1).min(toks.len());
                continue;
            }

            // `use pkg.types;` or `use pkg.types.sym;`
            if toks[i].is_ident("use") {
                let mut scan = i + 1;
                let mut parts = Vec::new();
                while scan < toks.len() && !toks[scan].is_punct(";") {
                    if toks[scan].kind == WsTokKind::Ident {
                        parts.push(toks[scan].text.clone());
                    }
                    scan += 1;
                }
                if !parts.is_empty() {
                    index.file_imports[file_idx].insert(parts.join("."));
                }
                i = (scan + 1).min(toks.len());
                continue;
            }

            let is_pub = toks[i].is_ident("pub");
            let decl_start = i;
            let kw_idx = if is_pub {
                match ws_next_sig(toks, i + 1) {
                    Some(k) => k,
                    None => break,
                }
            } else {
                i
            };

            // `type ...`
            if toks[kw_idx].is_ident("type") {
                if let Some(name_idx) = ws_next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == WsTokKind::Ident {
                        let tname = toks[name_idx].text.clone();
                        if let Some(after_name) = ws_next_sig(toks, name_idx + 1) {
                            // Generic record: `pub type Pair<A, B> = { first: A, second: B };`
                            if toks[after_name].is_punct("<") {
                                if let Some(gt_idx) =
                                    ws_find_matching(toks, after_name, "<", ">")
                                {
                                    let type_params: Vec<String> = toks[after_name + 1..gt_idx]
                                        .iter()
                                        .filter(|t| t.kind == WsTokKind::Ident)
                                        .map(|t| t.text.clone())
                                        .collect();
                                    if !type_params.is_empty() {
                                        if let Some(eq_idx) = ws_next_sig(toks, gt_idx + 1) {
                                            if toks[eq_idx].is_punct("=") {
                                                if let Some(rhs_idx) =
                                                    ws_next_sig(toks, eq_idx + 1)
                                                {
                                                    if toks[rhs_idx].is_punct("{") {
                                                        if let Some(rb_idx) = ws_find_matching(
                                                            toks, rhs_idx, "{", "}",
                                                        ) {
                                                            let fields = ws_parse_params(
                                                                &toks[rhs_idx + 1..rb_idx],
                                                            );
                                                            let decl_end =
                                                                ws_next_sig(toks, rb_idx + 1)
                                                                    .filter(|&s| {
                                                                        toks[s].is_punct(";")
                                                                    })
                                                                    .unwrap_or(rb_idx);
                                                            let owner_mod =
                                                                index.file_mods[file_idx].clone();
                                                            index.generic_records.insert(
                                                                tname.clone(),
                                                                WsGenericRecordDef {
                                                                    owner_file: file_idx,
                                                                    owner_mod,
                                                                    is_pub,
                                                                    name: tname,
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
                                if let Some(rhs_idx) = ws_next_sig(toks, after_name + 1) {
                                    if toks[rhs_idx].is_punct("{") {
                                        if let Some(rb_idx) =
                                            ws_find_matching(toks, rhs_idx, "{", "}")
                                        {
                                            let fields =
                                                ws_parse_params(&toks[rhs_idx + 1..rb_idx]);
                                            index.records.insert(tname, fields);
                                            let decl_end = ws_next_sig(toks, rb_idx + 1)
                                                .filter(|&s| toks[s].is_punct(";"))
                                                .unwrap_or(rb_idx);
                                            i = decl_end + 1;
                                            continue;
                                        }
                                    } else {
                                        // Enum type: `pub type Tier = V0 | V1 | V2;`
                                        let mut scan = rhs_idx;
                                        let mut variants = Vec::new();
                                        while scan < toks.len() && !toks[scan].is_punct(";") {
                                            if toks[scan].kind == WsTokKind::Ident {
                                                variants.push(toks[scan].text.clone());
                                            }
                                            scan += 1;
                                        }
                                        if !variants.is_empty() {
                                            index.enums.insert(tname, variants);
                                        }
                                        i = (scan + 1).min(toks.len());
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // `fn ...`
            if toks[kw_idx].is_ident("fn") {
                if let Some(name_idx) = ws_next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == WsTokKind::Ident {
                        let fn_name = toks[name_idx].text.clone();
                        let mut cursor = name_idx + 1;
                        let mut type_params = Vec::new();

                        if let Some(after_name) = ws_next_sig(toks, cursor) {
                            if toks[after_name].is_punct("<") {
                                if let Some(gt_idx) =
                                    ws_find_matching(toks, after_name, "<", ">")
                                {
                                    type_params = toks[after_name + 1..gt_idx]
                                        .iter()
                                        .filter(|t| t.kind == WsTokKind::Ident)
                                        .map(|t| t.text.clone())
                                        .collect();
                                    cursor = gt_idx + 1;
                                }
                            }
                        }

                        if let Some(lp_idx) = ws_next_sig(toks, cursor) {
                            if toks[lp_idx].is_punct("(") {
                                if let Some(rp_idx) =
                                    ws_find_matching(toks, lp_idx, "(", ")")
                                {
                                    let params = ws_parse_params(&toks[lp_idx + 1..rp_idx]);
                                    if let Some(arrow_idx) = ws_next_sig(toks, rp_idx + 1) {
                                        if toks[arrow_idx].is_punct("->") {
                                            let ret_start = arrow_idx + 1;
                                            let mut scan = ret_start;
                                            let mut lb_opt = None;
                                            while scan < toks.len() {
                                                if toks[scan].is_punct("{") {
                                                    lb_opt = Some(scan);
                                                    break;
                                                }
                                                scan += 1;
                                            }
                                            if let Some(lb_idx) = lb_opt {
                                                if let Some(rb_idx) = ws_find_matching(
                                                    toks, lb_idx, "{", "}",
                                                ) {
                                                    let mut ret_end = lb_idx;
                                                    for (k, tok) in toks
                                                        .iter()
                                                        .enumerate()
                                                        .take(lb_idx)
                                                        .skip(ret_start)
                                                    {
                                                        if tok.is_ident("with") {
                                                            ret_end = k;
                                                            break;
                                                        }
                                                    }
                                                    let ret_ty =
                                                        ws_render_toks(&toks[ret_start..ret_end])
                                                            .trim()
                                                            .to_string();

                                                    if !type_params.is_empty() {
                                                        let owner_mod =
                                                            index.file_mods[file_idx].clone();
                                                        index.generic_fns.insert(
                                                            fn_name.clone(),
                                                            WsGenericFnDef {
                                                                owner_file: file_idx,
                                                                owner_mod,
                                                                is_pub,
                                                                name: fn_name,
                                                                type_params,
                                                                params,
                                                                ret_ty,
                                                                body_toks: toks
                                                                    [lb_idx + 1..rb_idx]
                                                                    .to_vec(),
                                                                decl_start,
                                                                decl_end: rb_idx,
                                                            },
                                                        );
                                                    } else {
                                                        index.mono_fn_rets.insert(fn_name, ret_ty);
                                                        index.file_mono_fns[file_idx].push(
                                                            WsMonoFnSpan {
                                                                params,
                                                                sig_start: lp_idx,
                                                                sig_end: lb_idx,
                                                                body_start: lb_idx + 1,
                                                                body_end: rb_idx,
                                                            },
                                                        );
                                                    }
                                                    i = rb_idx + 1;
                                                    continue;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            i += 1;
        }
    }

    index
}

fn ws_to_pascal_segment(ty: &str) -> String {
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

fn ws_mangle_generic_record(rec_name: &str, type_args: &[String]) -> String {
    let suffix: String = type_args.iter().map(|t| ws_to_pascal_segment(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

fn ws_mangle_generic_fn(fn_name: &str, type_args: &[String]) -> String {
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

fn ws_subst_type_name(ty: &str, subst: &BTreeMap<String, String>) -> String {
    let trimmed = ty.trim();
    if subst.is_empty() {
        return trimmed.to_string();
    }
    if let Some(direct) = subst.get(trimmed) {
        return direct.clone();
    }
    let toks = ws_lex_simple(trimmed);
    let mut out = String::with_capacity(trimmed.len());
    for t in &toks {
        if t.kind == WsTokKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
                continue;
            }
        }
        out.push_str(&t.text);
    }
    out
}

struct WsRecordMonoWorklist {
    ordered: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    concrete_fields: BTreeMap<String, Vec<(String, String)>>,
    mangled_origin: BTreeMap<String, (String, Vec<String>)>,
}

impl WsRecordMonoWorklist {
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
        tmpl: &WsGenericRecordDef,
        type_args: Vec<String>,
        info: &WsDeclIndex,
    ) -> String {
        let mangled = ws_mangle_generic_record(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let mut resolved_fields = Vec::with_capacity(tmpl.fields.len());
            for (fname, fty) in &tmpl.fields {
                let sub_ty = ws_subst_type_name(fty, &subst);
                let concrete_ty = ws_resolve_type_expr(&sub_ty, info, self);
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

fn ws_resolve_type_expr(
    ty_str: &str,
    info: &WsDeclIndex,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> String {
    let trimmed = ty_str.trim();
    if let Some(lt) = trimmed.find('<') {
        if trimmed.ends_with('>') {
            let head = trimmed[..lt].trim();
            if let Some(rec_tmpl) = info.generic_records.get(head) {
                let inner = &trimmed[lt + 1..trimmed.len() - 1];
                let mut resolved_args: Vec<String> = ws_split_type_args_top_level(inner)
                    .into_iter()
                    .map(|arg| ws_resolve_type_expr(&arg, info, rec_worklist))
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

fn ws_bind_type_pattern(
    param_ty: &str,
    arg_ty: &str,
    type_params: &[String],
    subst: &mut BTreeMap<String, String>,
    rec_worklist: &WsRecordMonoWorklist,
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
            let p_args = ws_split_type_args_top_level(&p[p_lt + 1..p.len() - 1]);
            if let Some((origin_name, origin_args)) = rec_worklist.mangled_origin.get(a) {
                if origin_name == p_head {
                    for (pa, aa) in p_args.iter().zip(origin_args.iter()) {
                        ws_bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                    return;
                }
            }
            if let Some(a_lt) = a.find('<') {
                if a.ends_with('>') && a[..a_lt].trim() == p_head {
                    let a_args = ws_split_type_args_top_level(&a[a_lt + 1..a.len() - 1]);
                    for (pa, aa) in p_args.iter().zip(a_args.iter()) {
                        ws_bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                }
            }
        }
    }
}

fn ws_lookup_record_fields<'a>(
    rec_name: &str,
    info: &'a WsDeclIndex,
    rec_worklist: &'a WsRecordMonoWorklist,
) -> Option<&'a Vec<(String, String)>> {
    info.records
        .get(rec_name)
        .or_else(|| rec_worklist.concrete_fields.get(rec_name))
}

fn ws_infer_expr_type(
    expr_toks: &[WsTok],
    local_env: &BTreeMap<String, String>,
    info: &WsDeclIndex,
    mono_rets: &BTreeMap<String, String>,
    rec_worklist: &WsRecordMonoWorklist,
) -> Option<String> {
    let first = ws_next_sig(expr_toks, 0)?;
    let last = ws_prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    if slice.first().is_some_and(|t| t.is_punct("("))
        && ws_find_matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        return ws_infer_expr_type(
            &slice[1..slice.len() - 1],
            local_env,
            info,
            mono_rets,
            rec_worklist,
        );
    }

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
                let is_generic_head = ws_prev_sig(slice, idx).is_some_and(|p| {
                    slice[p].kind == WsTokKind::Ident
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

    if slice.len() == 1 {
        let t = &slice[0];
        if t.kind == WsTokKind::Number {
            return Some("Int".to_string());
        }
        if t.kind == WsTokKind::StrLit {
            return Some("String".to_string());
        }
        if t.is_ident("true") || t.is_ident("false") {
            return Some("Bool".to_string());
        }
        if t.kind == WsTokKind::Ident {
            if let Some(ty) = local_env.get(&t.text) {
                return Some(ty.clone());
            }
        }
    }

    if slice[0].is_ident("if") {
        let mut scan = 1usize;
        while scan < slice.len() {
            if slice[scan].is_punct("{") {
                if let Some(rb) = ws_find_matching(slice, scan, "{", "}") {
                    return ws_infer_expr_type(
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
                return ws_infer_expr_type(
                    &slice[idx + 1..end],
                    local_env,
                    info,
                    mono_rets,
                    rec_worklist,
                );
            }
        }
    }

    if slice.len() >= 3 && slice[slice.len() - 1].kind == WsTokKind::Ident {
        if let Some(dot_idx) = ws_prev_sig(slice, slice.len() - 1) {
            if slice[dot_idx].is_punct(".") {
                let field_name = &slice[slice.len() - 1].text;
                if dot_idx == 1
                    && slice[0].kind == WsTokKind::Ident
                    && info.enums.contains_key(&slice[0].text)
                {
                    return Some(slice[0].text.clone());
                }
                if let Some(base_ty) = ws_infer_expr_type(
                    &slice[..dot_idx],
                    local_env,
                    info,
                    mono_rets,
                    rec_worklist,
                ) {
                    if let Some(fields) = ws_lookup_record_fields(&base_ty, info, rec_worklist) {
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

    if slice[0].kind == WsTokKind::Ident
        && ws_lookup_record_fields(&slice[0].text, info, rec_worklist).is_some()
    {
        if let Some(lb) = ws_next_sig(slice, 1) {
            if slice[lb].is_punct("{")
                && ws_find_matching(slice, lb, "{", "}") == Some(slice.len() - 1)
            {
                return Some(slice[0].text.clone());
            }
        }
    }

    if slice[0].kind == WsTokKind::Ident {
        let callee = &slice[0].text;
        if let Some(after_callee) = ws_next_sig(slice, 1) {
            if slice[after_callee].is_punct("<") {
                if let Some(gt) = ws_find_matching(slice, after_callee, "<", ">") {
                    if let Some(lp) = ws_next_sig(slice, gt + 1) {
                        if slice[lp].is_punct("(")
                            && ws_find_matching(slice, lp, "(", ")") == Some(slice.len() - 1)
                        {
                            if let Some(tmpl) = info.generic_fns.get(callee) {
                                let targs = ws_split_type_args_top_level(&ws_render_toks(
                                    &slice[after_callee + 1..gt],
                                ));
                                let mut subst = BTreeMap::new();
                                for (tp, ta) in tmpl.type_params.iter().zip(targs.iter()) {
                                    subst.insert(tp.clone(), ta.clone());
                                }
                                return Some(ws_subst_type_name(&tmpl.ret_ty, &subst));
                            }
                        }
                    }
                }
            } else if slice[after_callee].is_punct("(")
                && ws_find_matching(slice, after_callee, "(", ")") == Some(slice.len() - 1)
            {
                if let Some(ret) = mono_rets.get(callee) {
                    return Some(ret.clone());
                }
                if let Some(tmpl) = info.generic_fns.get(callee) {
                    let inner = &slice[after_callee + 1..slice.len() - 1];
                    let arg_spans = ws_split_top_level_args(inner);
                    let mut subst = BTreeMap::new();
                    for (idx, (as_, ae)) in arg_spans.iter().enumerate() {
                        if let Some((_, pty)) = tmpl.params.get(idx) {
                            if let Some(inferred) = ws_infer_expr_type(
                                &inner[*as_..*ae],
                                local_env,
                                info,
                                mono_rets,
                                rec_worklist,
                            ) {
                                ws_bind_type_pattern(
                                    pty,
                                    &inferred,
                                    &tmpl.type_params,
                                    &mut subst,
                                    rec_worklist,
                                );
                            }
                        }
                    }
                    return Some(ws_subst_type_name(&tmpl.ret_ty, &subst));
                }
            }
        }
    }

    if has_arith {
        return Some("Int".to_string());
    }

    None
}

struct WsFnMonoWorklist {
    queue: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    mono_rets: BTreeMap<String, String>,
}

impl WsFnMonoWorklist {
    fn new(initial_mono_rets: BTreeMap<String, String>) -> Self {
        Self {
            queue: Vec::new(),
            seen: BTreeSet::new(),
            mono_rets: initial_mono_rets,
        }
    }

    fn request(
        &mut self,
        tmpl: &WsGenericFnDef,
        type_args: Vec<String>,
        info: &WsDeclIndex,
        rec_worklist: &mut WsRecordMonoWorklist,
    ) -> String {
        let mangled = ws_mangle_generic_fn(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let raw_ret = ws_subst_type_name(&tmpl.ret_ty, &subst);
            let concrete_ret = ws_resolve_type_expr(&raw_ret, info, rec_worklist);
            self.mono_rets.insert(mangled.clone(), concrete_ret);
            self.queue.push((tmpl.name.clone(), type_args));
        }
        mangled
    }
}

fn ws_expand_concrete_spread_fields(
    inner_fields: &[WsTok],
    declared_fields: &[(String, String)],
    caller_file: usize,
    env: &BTreeMap<String, String>,
    type_subst: &BTreeMap<String, String>,
    info: &WsDeclIndex,
    fn_worklist: &mut WsFnMonoWorklist,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> Option<String> {
    let field_spans = ws_split_top_level_args(inner_fields);
    let mut base_expr: Option<String> = None;
    let mut explicit_fields: BTreeMap<String, String> = BTreeMap::new();

    for (fs, fe) in field_spans {
        let fslice = &inner_fields[fs..fe];
        let Some(first_idx) = ws_next_sig(fslice, 0) else {
            continue;
        };
        if fslice[first_idx].is_punct("..") {
            let rewritten_base = ws_rewrite_body_tokens(
                &fslice[first_idx + 1..],
                caller_file,
                env,
                type_subst,
                info,
                fn_worklist,
                rec_worklist,
            );
            base_expr = Some(rewritten_base.trim().to_string());
        } else if fslice[first_idx].kind == WsTokKind::Ident {
            let fname = fslice[first_idx].text.clone();
            if let Some(colon_idx) = ws_next_sig(fslice, first_idx + 1) {
                if fslice[colon_idx].is_punct(":") {
                    let rewritten_val = ws_rewrite_body_tokens(
                        &fslice[colon_idx + 1..],
                        caller_file,
                        env,
                        type_subst,
                        info,
                        fn_worklist,
                        rec_worklist,
                    );
                    explicit_fields.insert(fname, rewritten_val.trim().to_string());
                }
            }
        }
    }

    let base = base_expr?;
    let mut rendered_fields = Vec::with_capacity(declared_fields.len());
    for (fname, _) in declared_fields {
        if let Some(val) = explicit_fields.get(fname) {
            rendered_fields.push(format!("{fname}: {val}"));
        } else {
            rendered_fields.push(format!("{fname}: {base}.{fname}"));
        }
    }
    Some(rendered_fields.join(", "))
}

fn ws_rewrite_body_tokens(
    body: &[WsTok],
    caller_file: usize,
    initial_env: &BTreeMap<String, String>,
    type_subst: &BTreeMap<String, String>,
    info: &WsDeclIndex,
    fn_worklist: &mut WsFnMonoWorklist,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> String {
    let mut env = initial_env.clone();
    let mut out = String::with_capacity(body.len() * 4);
    let mut i = 0usize;

    while i < body.len() {
        // Track `for var in ...` loop variables as `Int`
        if body[i].is_ident("for") {
            if let Some(v_idx) = ws_next_sig(body, i + 1) {
                if body[v_idx].kind == WsTokKind::Ident {
                    env.insert(body[v_idx].text.clone(), "Int".to_string());
                }
            }
            out.push_str(&body[i].text);
            i += 1;
            continue;
        }

        // Track `let name [: Ty] = expr;` and `var name [: Ty] = expr;`
        if body[i].is_ident("let") || body[i].is_ident("var") {
            if let Some(name_idx) = ws_next_sig(body, i + 1) {
                if body[name_idx].kind == WsTokKind::Ident {
                    let var_name = body[name_idx].text.clone();
                    if let Some(after_name) = ws_next_sig(body, name_idx + 1) {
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
                                    ws_render_toks(&body[after_name + 1..eq_idx])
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
                                    let sub = ws_subst_type_name(&ty, type_subst);
                                    ws_resolve_type_expr(&sub, info, rec_worklist)
                                });
                                let rewritten_rhs = ws_rewrite_body_tokens(
                                    rhs_slice,
                                    caller_file,
                                    &env,
                                    type_subst,
                                    info,
                                    fn_worklist,
                                    rec_worklist,
                                );
                                let inferred = resolved_explicit.clone().or_else(|| {
                                    let rtoks = ws_lex_simple(&rewritten_rhs);
                                    ws_infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &fn_worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        ws_infer_expr_type(
                                            rhs_slice,
                                            &env,
                                            info,
                                            &fn_worklist.mono_rets,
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
                                    out.push_str(&ws_render_toks(&body[i..=eq_idx]));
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

        // Cross-module concrete record spread: `RecName { ..base, f1: v1 }`
        if body[i].kind == WsTokKind::Ident {
            if let Some(declared_fields) = info.records.get(&body[i].text) {
                if let Some(lb_idx) = ws_next_sig(body, i + 1) {
                    if body[lb_idx].is_punct("{") {
                        if let Some(rb_idx) = ws_find_matching(body, lb_idx, "{", "}") {
                            let inner_fields = &body[lb_idx + 1..rb_idx];
                            if inner_fields.iter().any(|t| t.is_punct("..")) {
                                if let Some(expanded) = ws_expand_concrete_spread_fields(
                                    inner_fields,
                                    declared_fields,
                                    caller_file,
                                    &env,
                                    type_subst,
                                    info,
                                    fn_worklist,
                                    rec_worklist,
                                ) {
                                    out.push_str(&body[i].text);
                                    out.push_str(" { ");
                                    out.push_str(&expanded);
                                    out.push_str(" }");
                                    i = rb_idx + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Generic record literal: `Pair<A, B> { ... }` or `Pair { ... }`
        if body[i].kind == WsTokKind::Ident {
            if let Some(rec_tmpl) = info.generic_records.get(&body[i].text) {
                if info.is_accessible(
                    caller_file,
                    rec_tmpl.owner_file,
                    rec_tmpl.owner_mod.as_deref(),
                    &rec_tmpl.name,
                    rec_tmpl.is_pub,
                ) {
                    if let Some(after_name) = ws_next_sig(body, i + 1) {
                        if body[after_name].is_punct("<") {
                            if let Some(gt_idx) = ws_find_matching(body, after_name, "<", ">") {
                                if let Some(lb_idx) = ws_next_sig(body, gt_idx + 1) {
                                    if body[lb_idx].is_punct("{") {
                                        if let Some(rb_idx) =
                                            ws_find_matching(body, lb_idx, "{", "}")
                                        {
                                            let raw_args = ws_split_type_args_top_level(
                                                &ws_render_toks(&body[after_name + 1..gt_idx]),
                                            );
                                            let mut targs: Vec<String> = raw_args
                                                .into_iter()
                                                .map(|a| {
                                                    let sub = ws_subst_type_name(&a, type_subst);
                                                    ws_resolve_type_expr(&sub, info, rec_worklist)
                                                })
                                                .collect();
                                            while targs.len() < rec_tmpl.type_params.len() {
                                                targs.push("Int".to_string());
                                            }
                                            targs.truncate(rec_tmpl.type_params.len());

                                            let mangled =
                                                rec_worklist.request(rec_tmpl, targs, info);
                                            let inner_fields = &body[lb_idx + 1..rb_idx];
                                            let rewritten_fields = ws_rewrite_body_tokens(
                                                inner_fields,
                                                caller_file,
                                                &env,
                                                type_subst,
                                                info,
                                                fn_worklist,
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
                        } else if body[after_name].is_punct("{") {
                            if let Some(rb_idx) = ws_find_matching(body, after_name, "{", "}") {
                                let inner_fields = &body[after_name + 1..rb_idx];
                                let field_spans = ws_split_top_level_args(inner_fields);
                                let mut inferred_subst: BTreeMap<String, String> = BTreeMap::new();
                                let mut rewritten_parts: Vec<String> =
                                    Vec::with_capacity(field_spans.len());

                                for (fs, fe) in field_spans {
                                    let fslice = &inner_fields[fs..fe];
                                    let Some(first_idx) = ws_next_sig(fslice, 0) else {
                                        continue;
                                    };
                                    if fslice[first_idx].kind == WsTokKind::Ident {
                                        let fname = fslice[first_idx].text.clone();
                                        if let Some(colon_idx) = ws_next_sig(fslice, first_idx + 1)
                                        {
                                            if fslice[colon_idx].is_punct(":") {
                                                let val_slice = &fslice[colon_idx + 1..];
                                                let rewritten_val = ws_rewrite_body_tokens(
                                                    val_slice,
                                                    caller_file,
                                                    &env,
                                                    type_subst,
                                                    info,
                                                    fn_worklist,
                                                    rec_worklist,
                                                );
                                                if let Some((_, field_ty_pat)) = rec_tmpl
                                                    .fields
                                                    .iter()
                                                    .find(|(n, _)| n == &fname)
                                                {
                                                    let rtoks = ws_lex_simple(&rewritten_val);
                                                    let val_ty = ws_infer_expr_type(
                                                        &rtoks,
                                                        &env,
                                                        info,
                                                        &fn_worklist.mono_rets,
                                                        rec_worklist,
                                                    )
                                                    .or_else(|| {
                                                        ws_infer_expr_type(
                                                            val_slice,
                                                            &env,
                                                            info,
                                                            &fn_worklist.mono_rets,
                                                            rec_worklist,
                                                        )
                                                    });
                                                    if let Some(vt) = val_ty {
                                                        ws_bind_type_pattern(
                                                            field_ty_pat,
                                                            &vt,
                                                            &rec_tmpl.type_params,
                                                            &mut inferred_subst,
                                                            rec_worklist,
                                                        );
                                                    }
                                                }
                                                rewritten_parts.push(format!(
                                                    "{fname}: {}",
                                                    rewritten_val.trim()
                                                ));
                                            }
                                        }
                                    }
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
                                out.push_str(&rewritten_parts.join(", "));
                                out.push_str(" }");
                                i = rb_idx + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        // Generic function call: `callee<T1, T2>(args...)` or `callee(args...)`
        if body[i].kind == WsTokKind::Ident {
            if let Some(tmpl) = info.generic_fns.get(&body[i].text) {
                if info.is_accessible(
                    caller_file,
                    tmpl.owner_file,
                    tmpl.owner_mod.as_deref(),
                    &tmpl.name,
                    tmpl.is_pub,
                ) {
                    if let Some(after_name) = ws_next_sig(body, i + 1) {
                        // Explicit type args `callee<T1, T2>(args...)`
                        if body[after_name].is_punct("<") {
                            if let Some(gt_idx) = ws_find_matching(body, after_name, "<", ">") {
                                if let Some(lp_idx) = ws_next_sig(body, gt_idx + 1) {
                                    if body[lp_idx].is_punct("(") {
                                        if let Some(rp_idx) =
                                            ws_find_matching(body, lp_idx, "(", ")")
                                        {
                                            let raw_targs = ws_split_type_args_top_level(
                                                &ws_render_toks(&body[after_name + 1..gt_idx]),
                                            );
                                            let mut targs: Vec<String> = raw_targs
                                                .into_iter()
                                                .map(|a| {
                                                    let sub = ws_subst_type_name(&a, type_subst);
                                                    ws_resolve_type_expr(&sub, info, rec_worklist)
                                                })
                                                .collect();
                                            while targs.len() < tmpl.type_params.len() {
                                                targs.push("Int".to_string());
                                            }
                                            targs.truncate(tmpl.type_params.len());

                                            let inner_args = &body[lp_idx + 1..rp_idx];
                                            let arg_spans = ws_split_top_level_args(inner_args);
                                            let mut rewritten_parts =
                                                Vec::with_capacity(arg_spans.len());
                                            for (as_, ae) in arg_spans {
                                                let r = ws_rewrite_body_tokens(
                                                    &inner_args[as_..ae],
                                                    caller_file,
                                                    &env,
                                                    type_subst,
                                                    info,
                                                    fn_worklist,
                                                    rec_worklist,
                                                );
                                                rewritten_parts.push(r.trim().to_string());
                                            }

                                            let mangled = fn_worklist.request(
                                                tmpl,
                                                targs,
                                                info,
                                                rec_worklist,
                                            );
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
                        } else if body[after_name].is_punct("(") {
                            if let Some(rp_idx) = ws_find_matching(body, after_name, "(", ")") {
                                let inner_args = &body[after_name + 1..rp_idx];
                                let arg_spans = ws_split_top_level_args(inner_args);
                                let mut subst: BTreeMap<String, String> = BTreeMap::new();
                                let mut rewritten_parts = Vec::with_capacity(arg_spans.len());

                                for (arg_idx, (as_, ae)) in arg_spans.iter().enumerate() {
                                    let arg_slice = &inner_args[*as_..*ae];
                                    let rewritten_arg = ws_rewrite_body_tokens(
                                        arg_slice,
                                        caller_file,
                                        &env,
                                        type_subst,
                                        info,
                                        fn_worklist,
                                        rec_worklist,
                                    );
                                    if let Some((_, pty)) = tmpl.params.get(arg_idx) {
                                        let rtoks = ws_lex_simple(&rewritten_arg);
                                        let inferred = ws_infer_expr_type(
                                            &rtoks,
                                            &env,
                                            info,
                                            &fn_worklist.mono_rets,
                                            rec_worklist,
                                        )
                                        .or_else(|| {
                                            ws_infer_expr_type(
                                                arg_slice,
                                                &env,
                                                info,
                                                &fn_worklist.mono_rets,
                                                rec_worklist,
                                            )
                                        });
                                        if let Some(ty) = inferred {
                                            ws_bind_type_pattern(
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
                                let mangled =
                                    fn_worklist.request(tmpl, targs, info, rec_worklist);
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
        }

        out.push_str(&body[i].text);
        i += 1;
    }

    out
}

fn ws_rewrite_sig_types(
    sig_toks: &[WsTok],
    info: &WsDeclIndex,
    rec_worklist: &mut WsRecordMonoWorklist,
) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < sig_toks.len() {
        if sig_toks[i].kind == WsTokKind::Ident && info.generic_records.contains_key(&sig_toks[i].text)
        {
            if let Some(lt) = ws_next_sig(sig_toks, i + 1) {
                if sig_toks[lt].is_punct("<") {
                    if let Some(gt) = ws_find_matching(sig_toks, lt, "<", ">") {
                        let full_ty = ws_render_toks(&sig_toks[i..=gt]);
                        let resolved = ws_resolve_type_expr(&full_ty, info, rec_worklist);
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

/// Idempotently normalizes cross-module generic declarations (`pub type Pair<A, B>`
/// and `pub fn id<T>`), cross-module `|>` pipe chains, and cross-module record
/// spreads (`Rec { ..base, field: val }`) across a multi-file `.gift` workspace.
///
/// Guarantees:
/// - Respects module export visibility: private (non-`pub`) generic functions are
///   never exported or monomorphized for cross-module callers.
/// - Emits each concrete monomorphized type and function exactly once in its
///   owning module so `merge_resolved_workspace` never sees symbol collisions.
/// - Idempotent: running twice produces byte-identical output.
pub fn normalize_cross_module_generics_in_workspace(files: &[SourceFile]) -> Vec<SourceFile> {
    if files.is_empty() {
        return Vec::new();
    }

    // Step 1: Desugar `|>` pipes per file so generic callees behind pipes are visible.
    let pipe_desugared: Vec<SourceFile> = files
        .iter()
        .map(|f| SourceFile {
            path: f.path.clone(),
            content: ws_desugar_pipes_in_source(&f.content),
        })
        .collect();

    let file_toks: Vec<Vec<WsTok>> = pipe_desugared
        .iter()
        .map(|f| ws_lex_simple(&f.content))
        .collect();
    let info = ws_collect_workspace_decls(&file_toks);

    let any_spread = pipe_desugared.iter().any(|f| f.content.contains(".."));
    if info.generic_records.is_empty() && info.generic_fns.is_empty() && !any_spread {
        return pipe_desugared;
    }

    let mut rec_worklist = WsRecordMonoWorklist::new();
    let mut fn_worklist = WsFnMonoWorklist::new(info.mono_fn_rets.clone());
    let empty_subst: BTreeMap<String, String> = BTreeMap::new();

    // Collect token ranges of generic declarations to omit per file.
    let mut omit_ranges: Vec<Vec<(usize, usize)>> = vec![Vec::new(); files.len()];
    for rec in info.generic_records.values() {
        omit_ranges[rec.owner_file].push((rec.decl_start, rec.decl_end));
    }
    for func in info.generic_fns.values() {
        omit_ranges[func.owner_file].push((func.decl_start, func.decl_end));
    }
    for ranges in &mut omit_ranges {
        ranges.sort_unstable();
    }

    // Step 2: Rewrite every non-generic function signature & body in every file.
    let mut base_file_sources: Vec<String> = Vec::with_capacity(files.len());
    for (file_idx, toks) in file_toks.iter().enumerate() {
        let mut replacements: BTreeMap<usize, (usize, String)> = BTreeMap::new();
        for &(s, e) in &omit_ranges[file_idx] {
            replacements.insert(s, (e + 1, String::new()));
        }

        for mono in &info.file_mono_fns[file_idx] {
            let rewritten_sig =
                ws_rewrite_sig_types(&toks[mono.sig_start..mono.sig_end], &info, &mut rec_worklist);
            let mut init_env: BTreeMap<String, String> = BTreeMap::new();
            for (pname, pty) in &mono.params {
                let resolved_pty = ws_resolve_type_expr(pty, &info, &mut rec_worklist);
                init_env.insert(pname.clone(), resolved_pty);
            }
            let rewritten_body = ws_rewrite_body_tokens(
                &toks[mono.body_start..mono.body_end],
                file_idx,
                &init_env,
                &empty_subst,
                &info,
                &mut fn_worklist,
                &mut rec_worklist,
            );
            replacements.insert(mono.sig_start, (mono.sig_end, rewritten_sig));
            replacements.insert(mono.body_start, (mono.body_end, rewritten_body));
        }

        let mut rebuilt = String::with_capacity(pipe_desugared[file_idx].content.len());
        let mut cursor = 0usize;
        while cursor < toks.len() {
            if let Some((end_idx, repl)) = replacements.get(&cursor) {
                rebuilt.push_str(repl);
                cursor = *end_idx;
            } else {
                rebuilt.push_str(&toks[cursor].text);
                cursor += 1;
            }
        }
        base_file_sources.push(rebuilt);
    }

    // Step 3: Drain monomorphized generic functions to fixed point, routing each
    // emitted specialization to its owning module file.
    let mut extra_fn_decls: Vec<Vec<String>> = vec![Vec::new(); files.len()];
    let mut q_idx = 0usize;
    while q_idx < fn_worklist.queue.len() {
        let (fn_name, type_args) = fn_worklist.queue[q_idx].clone();
        q_idx += 1;
        let Some(tmpl) = info.generic_fns.get(&fn_name) else {
            continue;
        };

        let mut subst = BTreeMap::new();
        for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
            subst.insert(tp.clone(), ta.clone());
        }

        let mangled = ws_mangle_generic_fn(&tmpl.name, &type_args);
        let mut param_strs = Vec::with_capacity(tmpl.params.len());
        let mut fn_env = BTreeMap::new();
        for (pname, pty) in &tmpl.params {
            let sub_pty = ws_subst_type_name(pty, &subst);
            let concrete_pty = ws_resolve_type_expr(&sub_pty, &info, &mut rec_worklist);
            fn_env.insert(pname.clone(), concrete_pty.clone());
            param_strs.push(format!("{pname}: {concrete_pty}"));
        }
        let raw_ret = ws_subst_type_name(&tmpl.ret_ty, &subst);
        let concrete_ret = ws_resolve_type_expr(&raw_ret, &info, &mut rec_worklist);

        let rewritten_body = ws_rewrite_body_tokens(
            &tmpl.body_toks,
            tmpl.owner_file,
            &fn_env,
            &subst,
            &info,
            &mut fn_worklist,
            &mut rec_worklist,
        );

        let vis = if tmpl.is_pub { "pub " } else { "" };
        let emitted_fn = format!(
            "\n{vis}fn {mangled}({}) -> {concrete_ret} {{{rewritten_body}}}\n",
            param_strs.join(", ")
        );
        extra_fn_decls[tmpl.owner_file].push(emitted_fn);
    }

    // Step 4: Emit each concrete monomorphized generic record once in its owning file.
    let mut extra_rec_decls: Vec<Vec<String>> = vec![Vec::new(); files.len()];
    for (rec_name, type_args) in &rec_worklist.ordered {
        let Some(tmpl) = info.generic_records.get(rec_name) else {
            continue;
        };
        let mangled = ws_mangle_generic_record(rec_name, type_args);
        let Some(fields) = rec_worklist.concrete_fields.get(&mangled) else {
            continue;
        };
        let field_strs: Vec<String> = fields.iter().map(|(n, ty)| format!("{n}: {ty}")).collect();
        let vis = if tmpl.is_pub { "pub " } else { "" };
        extra_rec_decls[tmpl.owner_file].push(format!(
            "\n{vis}type {mangled} = {{ {} }};\n",
            field_strs.join(", ")
        ));
    }

    // Step 5: Assemble final normalized workspace files.
    let mut out_files = Vec::with_capacity(files.len());
    for file_idx in 0..files.len() {
        let mut content = base_file_sources[file_idx].clone();
        for rec_decl in &extra_rec_decls[file_idx] {
            content.push_str(rec_decl);
        }
        for fn_decl in &extra_fn_decls[file_idx] {
            content.push_str(fn_decl);
        }
        out_files.push(SourceFile {
            path: files[file_idx].path.clone(),
            content,
        });
    }

    out_files
}

