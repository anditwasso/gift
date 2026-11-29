// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! P-1 surface-level linear conservation and semantic invariant checks.

const BUF_CAP_64K: u128 = 65_536;

/// Computes exact byte offsets and 1-based `(line, col)` for 0-based `line_idx` in `source`,
/// optionally anchoring to the first occurrence of `needle` on that line.
fn span_for_line(source: &str, line_idx: usize, needle: Option<&str>) -> crate::Span {
    let mut line_start_byte: usize = 0;
    let mut current_line: usize = 0;
    let mut line_text: &str = "";
    let mut found = false;
    for raw_line in source.split_inclusive('\n') {
        if current_line == line_idx {
            line_text = raw_line.trim_end_matches(['\r', '\n']);
            found = true;
            break;
        }
        line_start_byte += raw_line.len();
        current_line += 1;
    }
    if !found {
        return crate::Span::new(0, 0, line_idx.saturating_add(1), 1);
    }

    let (rel_start, rel_end) = if let Some(tok) = needle.filter(|t| !t.is_empty())
        && let Some(pos) = line_text.find(tok)
    {
        (pos, pos + tok.len())
    } else {
        let trimmed_start = line_text.len() - line_text.trim_start().len();
        let trimmed_end = line_text.trim_end().len();
        if trimmed_end > trimmed_start {
            (trimmed_start, trimmed_end)
        } else {
            (0, line_text.len())
        }
    };

    let col = line_text
        .get(..rel_start)
        .map_or(1, |prefix| prefix.chars().count() + 1);
    crate::Span::new(
        line_start_byte + rel_start,
        line_start_byte + rel_end,
        line_idx + 1,
        col,
    )
}

pub(super) fn check_p1_linear_conservation_breach(source: &str) -> Vec<crate::FrontendDiag> {
    let mut diags = Vec::new();
    let mut conserved_pairs: Vec<(String, String)> = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("always ")
            && let Some((lhs_part, _rhs_part)) = rest.split_once("==")
            && let Some((a, b)) = lhs_part.split_once('+')
        {
            let a = a.trim();
            let b = b.trim();
            if !a.is_empty()
                && !b.is_empty()
                && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && b.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                conserved_pairs.push((a.to_string(), b.to_string()));
            }
        }
    }
    if conserved_pairs.is_empty() {
        return diags;
    }
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let t = lines[i].trim();
        if t.starts_with("fn ") && t.contains('{') {
            let mut depth = t.matches('{').count() as isize - t.matches('}').count() as isize;
            let start = i;
            i += 1;
            while i < lines.len() && depth > 0 {
                depth +=
                    lines[i].matches('{').count() as isize - lines[i].matches('}').count() as isize;
                i += 1;
            }
            let body = lines[start..i].join("\n");
            for (a, b) in &conserved_pairs {
                let a_mut = body.contains(&format!("{a} +=")) || body.contains(&format!("{a} -="));
                let b_mut = body.contains(&format!("{b} +=")) || body.contains(&format!("{b} -="));
                if a_mut ^ b_mut {
                    diags.push(crate::FrontendDiag::new(
                        "E-INV-CONSERVATION-VIOLATED",
                        format!(
                            "unilateral mutation violates `always {a} + {b} == ...` conservation invariant"
                        ),
                        span_for_line(source, start, Some("fn ")),
                    ));
                }
            }
        } else {
            i += 1;
        }
    }
    diags
}

fn strip_p1_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
            in_str = !in_str;
        } else if !in_str && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Signed `{`/`}` balance of a code fragment (comments already stripped).
///
/// Used to decide whether a `fn` header line already opened its body or whether the
/// signature continues on following lines.
fn brace_delta(code: &str) -> isize {
    code.matches('{').count() as isize - code.matches('}').count() as isize
}

fn is_p1_builtin_type(ty: &str) -> bool {
    let base = ty
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('?')
        .split('<')
        .next()
        .unwrap_or("")
        .trim();
    if base.is_empty() || base == "()" || base.len() == 1 {
        return true;
    }
    matches!(
        base,
        "Int"
            | "I8"
            | "I16"
            | "I32"
            | "I64"
            | "I128"
            | "U8"
            | "U16"
            | "U32"
            | "U64"
            | "U128"
            | "Bool"
            | "Text"
            | "Str"
            | "Bytes"
            | "Decimal"
            | "Duration"
            | "TotalF64"
            | "Unit"
            | "Never"
            | "Option"
            | "Outcome"
            | "Result"
            | "Secret"
            | "Verified"
            | "Untrusted"
            | "StaleView"
            | "List"
            | "Vec"
            | "BTreeMap"
            | "BTreeSet"
            | "BoundedVec"
            | "BoundedMap"
            | "BoundedSet"
            | "BoundedStr"
            | "SmallLinearMap"
            | "Timestamp"
            | "Instant"
            | "SpanId"
            | "TraceId"
    )
}

fn extract_std_bind_target(bind_rest: &str) -> Option<(String, Option<String>)> {
    if bind_rest.contains('=') {
        return None;
    }
    let path = bind_rest.split_whitespace().next()?;
    let mut segs = path.split('.');
    if segs.next()? != "std" {
        return None;
    }
    let mod_seg = segs.next()?;
    if mod_seg.is_empty()
        || !mod_seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let mod_name = format!("std.{mod_seg}");
    let sym = segs.next().and_then(|s| {
        let trimmed = s.trim();
        if !trimmed.is_empty()
            && trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            Some(trimmed.to_string())
        } else {
            None
        }
    });
    Some((mod_name, sym))
}

fn register_embedded_std_types(
    mod_name: &str,
    declared_types: &mut std::collections::BTreeSet<String>,
    declared_ports: &mut std::collections::BTreeSet<String>,
    visited: &mut std::collections::BTreeSet<String>,
) {
    if !visited.insert(mod_name.to_string()) {
        return;
    }
    let Some(std_src) = crate::std_prelude_registry::embedded_std_source(mod_name) else {
        return;
    };
    if let Some(exports) = crate::std_prelude_registry::extract_std_exports(mod_name) {
        for ty in exports.types {
            declared_types.insert(ty);
        }
        for unit in exports.units {
            declared_types.insert(unit);
        }
        for port in exports.ports {
            declared_types.insert(port.clone());
            declared_ports.insert(port);
        }
    }
    for raw_line in std_src.lines() {
        let code = strip_p1_line_comment(raw_line).trim();
        if let Some(rest) = code
            .strip_prefix("bind ")
            .or_else(|| code.strip_prefix("pub bind "))
            && let Some((dep_mod, dep_sym)) = extract_std_bind_target(rest)
        {
            if let Some(sym) = dep_sym {
                declared_types.insert(sym);
            }
            register_embedded_std_types(&dep_mod, declared_types, declared_ports, visited);
        }
    }
}

pub(super) fn check_p1_surface_semantic_invariants(source: &str) -> Vec<crate::FrontendDiag> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut diags: Vec<crate::FrontendDiag> = Vec::new();
    let lines: Vec<&str> = source.lines().collect();

    // 1. Collect declared types, units, ports, and record fields.
    let mut declared_types: BTreeSet<String> = BTreeSet::new();
    let mut declared_ports: BTreeSet<String> = BTreeSet::new();
    let mut record_fields: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut visited_std_mods: BTreeSet<String> = BTreeSet::new();

    let mut i = 0usize;
    while i < lines.len() {
        let code = strip_p1_line_comment(lines[i]).trim();

        // Nondeterministic collection check (`HashMap` / `HashSet`).
        if !code.is_empty()
            && (code.contains("HashMap<")
                || code.contains("HashSet<")
                || code
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .any(|w| w == "HashMap" || w == "HashSet"))
        {
            let needle = if code.contains("HashMap") {
                Some("HashMap")
            } else {
                Some("HashSet")
            };
            diags.push(crate::FrontendDiag::new(
                "E-COL-NONDETERMINISTIC",
                "nondeterministic HashMap/HashSet is forbidden; use BTreeMap/BTreeSet",
                span_for_line(source, i, needle),
            ));
        }

        if let Some(rest) = code
            .strip_prefix("type ")
            .or_else(|| code.strip_prefix("pub type "))
        {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                declared_types.insert(name.clone());
                if code.contains('=') {
                    let mut j = i + 1;
                    while j < lines.len() {
                        let vc = strip_p1_line_comment(lines[j]).trim();
                        if vc.is_empty() {
                            j += 1;
                            continue;
                        }
                        if !vc.starts_with('|') {
                            break;
                        }
                        if vc.contains('(')
                            && vc
                                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                                .any(|w| w == name)
                        {
                            diags.push(crate::FrontendDiag::new(
                                "E-ZONEA-RECURSIVE-ADT",
                                format!(
                                    "recursive ADT `{name}` has unbounded size and is forbidden in Zone A"
                                ),
                                span_for_line(source, j, Some(name.as_str())),
                            ));
                        }
                        j += 1;
                    }
                }
                if code.ends_with('{') && !code.contains('=') {
                    let mut fields = Vec::new();
                    let mut j = i + 1;
                    let mut depth = 1isize;
                    while j < lines.len() && depth > 0 {
                        let fc = strip_p1_line_comment(lines[j]).trim();
                        if depth == 1
                            && !fc.is_empty()
                            && !fc.starts_with("always ")
                            && !fc.starts_with("keep ")
                            && !fc.starts_with("never ")
                            && !fc.starts_with("fn ")
                            && !fc.starts_with('}')
                            && let Some((fname, _)) = fc.split_once(':')
                        {
                            let f = fname.trim();
                            if !f.is_empty()
                                && f.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                            {
                                fields.push(f.to_string());
                            }
                        }
                        depth +=
                            fc.matches('{').count() as isize - fc.matches('}').count() as isize;
                        j += 1;
                    }
                    if !fields.is_empty() {
                        record_fields.insert(name, fields);
                    }
                }
            }
        } else if let Some(rest) = code
            .strip_prefix("unit ")
            .or_else(|| code.strip_prefix("pub unit "))
        {
            for part in rest.split(',') {
                let name: String = part
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    declared_types.insert(name);
                }
            }
        } else if let Some(rest) = code
            .strip_prefix("port ")
            .or_else(|| code.strip_prefix("pub port "))
        {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                declared_types.insert(name.clone());
                declared_ports.insert(name);
            }
        } else if let Some(rest) = code
            .strip_prefix("bind ")
            .or_else(|| code.strip_prefix("pub bind "))
            && let Some((mod_name, sym)) = extract_std_bind_target(rest)
        {
            if let Some(sym_name) = sym {
                declared_types.insert(sym_name);
            }
            register_embedded_std_types(
                &mod_name,
                &mut declared_types,
                &mut declared_ports,
                &mut visited_std_mods,
            );
        }
        i += 1;
    }

    // 2. Analyze each `fn` block for semantic invariants.
    let mut fn_idx = 0usize;
    while fn_idx < lines.len() {
        let raw = strip_p1_line_comment(lines[fn_idx]).trim();
        // Join signature continuation lines. Without this, a `fn` whose parameter list
        // spans several lines never satisfies `contains('{')` on its first line and its
        // whole body silently escapes every check below.
        let mut header_end = fn_idx;
        let mut joined_header: Option<String> = None;
        if (raw.starts_with("fn ") || raw.starts_with("pub fn "))
            && raw.contains('(')
            && brace_delta(raw) <= 0
        {
            let mut acc = raw.to_string();
            while brace_delta(&acc) <= 0 && header_end + 1 < lines.len() {
                let next = strip_p1_line_comment(lines[header_end + 1]).trim();
                // Never absorb the start of the following declaration. A `port` method
                // signature legitimately has no `{` at all, so without this guard the join
                // would swallow the next top-level `fn` and every check inside it.
                if next == "}"
                    || next.starts_with("fn ")
                    || next.starts_with("pub fn ")
                    || next.starts_with("port ")
                    || next.starts_with("pub port ")
                    || next.starts_with("type ")
                    || next.starts_with("pub type ")
                    || next.starts_with("unit ")
                    || next.starts_with("pub unit ")
                    || next.starts_with("decide ")
                    || next.starts_with("bind ")
                {
                    break;
                }
                header_end += 1;
                acc.push(' ');
                acc.push_str(next);
            }
            joined_header = Some(acc);
        }
        let code = joined_header.as_deref().unwrap_or(raw);
        if (code.starts_with("fn ") || code.starts_with("pub fn "))
            && code.contains('(')
            && code.contains('{')
        {
            // Collect generics declared on this fn (e.g. `fn foo<T, E>(...)`).
            let mut fn_generics: BTreeSet<String> = BTreeSet::new();
            if let Some(lt) = code.find('<')
                && let Some(paren) = code.find('(')
                && lt < paren
                && let Some(gt) = code[lt..paren].find('>')
            {
                for g in code[lt + 1..lt + gt].split(',') {
                    let gn = g.trim();
                    if !gn.is_empty() {
                        fn_generics.insert(gn.to_string());
                    }
                }
            }

            // Parse parameter list `(a: T, b: U)`.
            let mut param_types: BTreeMap<String, String> = BTreeMap::new();
            let mut secret_vars: BTreeSet<String> = BTreeSet::new();
            let mut text_params: BTreeSet<String> = BTreeSet::new();
            let mut port_params: BTreeMap<String, String> = BTreeMap::new();
            if let (Some(lp), Some(rp)) = (code.find('('), code.find(')'))
                && rp > lp
            {
                for p in code[lp + 1..rp].split(',') {
                    let pt = p.trim();
                    if let Some((pname, pty)) = pt.split_once(':') {
                        let pn = pname.trim();
                        let ty = pty.trim();
                        if !pn.is_empty() && !ty.is_empty() {
                            param_types.insert(pn.to_string(), ty.to_string());
                            if ty.starts_with("Secret<") {
                                secret_vars.insert(pn.to_string());
                            }
                            if ty == "Text" {
                                text_params.insert(pn.to_string());
                            }
                            if declared_ports.contains(ty) {
                                port_params.insert(pn.to_string(), ty.to_string());
                            }
                            // Check unknown type on parameter.
                            let base_ty = ty
                                .trim_start_matches('[')
                                .trim_end_matches(']')
                                .trim_end_matches('?')
                                .split('<')
                                .next()
                                .unwrap_or("")
                                .trim();
                            if !is_p1_builtin_type(base_ty)
                                && !declared_types.contains(base_ty)
                                && !fn_generics.contains(base_ty)
                                && !source.contains("use ")
                            {
                                diags.push(crate::FrontendDiag::new(
                                    "E-TYP-UNKNOWN-IDENT",
                                    format!("unknown parameter type `{base_ty}`"),
                                    span_for_line(source, fn_idx, Some(base_ty)),
                                ));
                            }
                        }
                    }
                }
            }

            // Parse return type and declared effects.
            let after_rp = code.split_once(')').map(|(_, r)| r).unwrap_or("");
            let ret_type: String = after_rp
                .split_once("->")
                .map(|(_, r)| r.split(['!', '{']).next().unwrap_or("").trim().to_string())
                .unwrap_or_default();
            let has_effects = after_rp.contains('!');

            // Collect fn body line range (the header may span several lines).
            let mut depth = brace_delta(code);
            let body_start = header_end + 1;
            let mut body_end = body_start;
            while body_end < lines.len() && depth > 0 {
                let lc = strip_p1_line_comment(lines[body_end]);
                depth += lc.matches('{').count() as isize - lc.matches('}').count() as isize;
                body_end += 1;
            }

            let mut last_non_empty_line: Option<(usize, &str)> = None;

            for bi in body_start..body_end.saturating_sub(1) {
                let bline = strip_p1_line_comment(lines[bi]).trim();
                if bline.is_empty() {
                    continue;
                }
                last_non_empty_line = Some((bi, bline));

                // Secret<T> interpolated inside string literal.
                if bline.contains('"') && !secret_vars.is_empty() {
                    for sv in &secret_vars {
                        let needle = format!("{{{sv}}}");
                        if bline.contains(&needle) {
                            diags.push(crate::FrontendDiag::new(
                                "E-SEC-SECRET-IN-INTERP",
                                format!(
                                    "Secret<T> variable `{sv}` cannot be interpolated into string literal"
                                ),
                                span_for_line(source, bi, Some(&needle)),
                            ));
                        }
                    }
                }

                // Unbounded Text passed as Metrics label value.
                if bline.contains("Metrics.increment(") && !text_params.is_empty() {
                    for tp in &text_params {
                        let pat1 = format!(", {tp},");
                        let pat2 = format!(", {tp})");
                        if bline.contains(&pat1) || bline.contains(&pat2) {
                            diags.push(crate::FrontendDiag::new(
                                "E-RANGE-PORT-OVERFLOW",
                                format!(
                                    "unbounded Text `{tp}` passed as metric label causes unbounded cardinality"
                                ),
                                span_for_line(source, bi, Some("Metrics.increment(")),
                            ));
                        }
                    }
                }

                // Non-idempotent retry on `.Fail(...) => port.method(...)` or undeclared port call in pure fn.
                if !port_params.is_empty() {
                    for (pname, pty) in &port_params {
                        let call_pat = format!("{pname}.");
                        if bline.contains(&call_pat) {
                            if bline.starts_with(".Fail(") && bline.contains("=>") {
                                diags.push(crate::FrontendDiag::new(
                                    "E-REC-RETRY-NON-IDEMPOTENT",
                                    format!(
                                        "retrying non-idempotent port `{pty}` inside `.Fail` arm requires idempotency proof"
                                    ),
                                    span_for_line(source, bi, Some(&call_pat)),
                                ));
                            } else if !has_effects
                                && !bline.starts_with("match ")
                                && (bline.contains(".record(")
                                    || bline.contains(".log(")
                                    || bline.contains(".write(")
                                    || bline.contains(".send(")
                                    || bline.contains(".emit(")
                                    || bline.contains(".publish(")
                                    || bline.contains(".charge("))
                            {
                                diags.push(crate::FrontendDiag::new(
                                    "E-EFF-CAPABILITY-MISSING",
                                    format!(
                                        "pure function invokes side-effecting port `{pty}` via `{pname}` without declaring `! {pty}`"
                                    ),
                                    span_for_line(source, bi, Some(&call_pat)),
                                ));
                            }
                        }
                    }
                }

                // Wall 2 unbounded loop bound `for ... in 0..N` with N > 65536.
                if bline.starts_with("for ")
                    && let Some((_, after_dots)) = bline.split_once("..")
                {
                    let bound_str: String = after_dots
                        .trim_start_matches('=')
                        .trim()
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '_')
                        .filter(|c| *c != '_')
                        .collect();
                    if let Ok(bound_val) = bound_str.parse::<u128>()
                        && bound_val > BUF_CAP_64K
                    {
                        diags.push(crate::FrontendDiag::new(
                            "E-W2-UNBOUNDED-LOOP",
                            format!(
                                "loop bound {bound_val} exceeds Zone A bounded loop ceiling 65536"
                            ),
                            span_for_line(source, bi, Some("for ")),
                        ));
                    }
                }

                // Missing required field in record constructor `TypeName(field: val)`.
                for (rname, rfields) in &record_fields {
                    let call_prefix = format!("{rname}(");
                    if let Some(pos) = bline.find(&call_prefix) {
                        let rest = &bline[pos + call_prefix.len()..];
                        if let Some(end_p) = rest.find(')') {
                            let inside = &rest[..end_p];
                            if !inside.contains("..") && inside.contains(':') {
                                for rf in rfields {
                                    let field_pat = format!("{rf}:");
                                    if !inside.contains(&field_pat) {
                                        diags.push(crate::FrontendDiag::new(
                                            "E-TYP-MISSING-FIELD",
                                            format!(
                                                "missing required field `{rf}` in `{rname}(...)` constructor"
                                            ),
                                            span_for_line(source, bi, Some(&call_prefix)),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }

                // Non-diverging `check <cond> else { <pure literal> }` in block form.
                if bline.starts_with("check ")
                    && bline.contains("else")
                    && bline.ends_with('{')
                    && bi + 2 < body_end
                {
                    let inner = strip_p1_line_comment(lines[bi + 1]).trim();
                    let close = strip_p1_line_comment(lines[bi + 2]).trim();
                    if close == "}"
                        && !inner.is_empty()
                        && inner.chars().all(|c| c.is_ascii_digit())
                    {
                        diags.push(crate::FrontendDiag::new(
                            "E-TYP-GUARD-MUST-BE-NEVER",
                            format!(
                                "`check ... else {{ ... }}` branch must diverge to Never, found value `{inner}`"
                            ),
                            span_for_line(source, bi, Some("check ")),
                        ));
                    }
                }

                // Dangling value in `when <cond> { <pure literal> }` without `else`.
                if bline.starts_with("when ")
                    && bline.ends_with('{')
                    && !bline.contains("else")
                    && bi + 2 < body_end
                {
                    let inner = strip_p1_line_comment(lines[bi + 1]).trim();
                    let close = strip_p1_line_comment(lines[bi + 2]).trim();
                    if close == "}"
                        && !inner.is_empty()
                        && inner.chars().all(|c| c.is_ascii_digit())
                    {
                        diags.push(crate::FrontendDiag::new(
                            "E-TYP-WHEN-MISSING-ELSE",
                            format!(
                                "`when` without `else` must produce Unit/Never, found value `{inner}`"
                            ),
                            span_for_line(source, bi, Some("when ")),
                        ));
                    }
                }
            }

            // Return type mismatch for direct parameter return (e.g., `fn f(flag: Bool) -> Int { flag }`).
            if let Some((ret_idx, ret_expr)) = last_non_empty_line
                && let Some(pty) = param_types.get(ret_expr)
                && !ret_type.is_empty()
                && ((ret_type == "Int" && pty == "Bool")
                    || (ret_type == "Bool" && pty == "Int")
                    || (ret_type == "Int" && pty == "Text")
                    || (ret_type == "Text" && pty == "Int"))
            {
                diags.push(crate::FrontendDiag::new(
                    "E-TYP-RET-MISMATCH",
                    format!(
                        "return expression `{ret_expr}` has type `{pty}`, expected `{ret_type}`"
                    ),
                    span_for_line(source, ret_idx, Some(ret_expr)),
                ));
            }

            fn_idx = body_end;
        } else {
            fn_idx += 1;
        }
    }

    diags
}
