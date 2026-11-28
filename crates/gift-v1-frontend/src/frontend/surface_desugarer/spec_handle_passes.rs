//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0

//! Structural `spec conserves` (Pass 5) and top-level `handle` / standalone
//! `spec` normalization (Pass 0.6) desugaring passes.

use super::*;

const ERR_E_DESUGAR_HANDLE_SYNTAX: &str = "E-DESUGAR-HANDLE-SYNTAX";
const ERR_E_DESUGAR_MALFORMED_CONSERVES: &str = "E-DESUGAR-MALFORMED-CONSERVES";
const ERR_E_DESUGAR_OVERFLOW_CONSERVES: &str = "E-DESUGAR-OVERFLOW-CONSERVES";
const ERR_E_DESUGAR_UNKNOWN_CONSERVED_STATE: &str = "E-DESUGAR-UNKNOWN-CONSERVED-STATE";
const ERR_E_EFF_DUPLICATE_HANDLER: &str = "E-EFF-DUPLICATE-HANDLER";

// ============================================================================
// Pass 5: N-ary Conservation (`spec conserves f1 + f2 + f3 [+ ...];`) in `design`
// ============================================================================

/// Deterministic symbolic linear form `constant + sum(coeff_i * var_i)` using
/// checked `i128` arithmetic and `BTreeMap` ordering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct LinearForm {
    coeffs: BTreeMap<String, i128>,
    constant: i128,
}

impl LinearForm {
    fn constant(c: i128) -> Self {
        Self {
            coeffs: BTreeMap::new(),
            constant: c,
        }
    }

    fn var(name: String) -> Self {
        let mut coeffs = BTreeMap::new();
        coeffs.insert(name, 1);
        Self {
            coeffs,
            constant: 0,
        }
    }

    fn is_zero(&self) -> bool {
        self.constant == 0 && self.coeffs.is_empty()
    }

    fn checked_add(&self, other: &Self) -> Option<Self> {
        let constant = self.constant.checked_add(other.constant)?;
        let mut coeffs = self.coeffs.clone();
        for (k, &v) in &other.coeffs {
            let next = coeffs.get(k).copied().unwrap_or(0).checked_add(v)?;
            if next == 0 {
                coeffs.remove(k);
            } else {
                coeffs.insert(k.clone(), next);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_neg(&self) -> Option<Self> {
        let constant = self.constant.checked_neg()?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let neg = v.checked_neg()?;
            if neg != 0 {
                coeffs.insert(k.clone(), neg);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_sub(&self, other: &Self) -> Option<Self> {
        let neg = other.checked_neg()?;
        self.checked_add(&neg)
    }

    fn checked_scale(&self, factor: i128) -> Option<Self> {
        if factor == 0 {
            return Some(Self::default());
        }
        let constant = self.constant.checked_mul(factor)?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let scaled = v.checked_mul(factor)?;
            if scaled != 0 {
                coeffs.insert(k.clone(), scaled);
            }
        }
        Some(Self { coeffs, constant })
    }
}

fn parse_numeric_lit_i128(raw: &str) -> Option<i128> {
    if raw.bytes().all(|b| b.is_ascii_digit() || b == b'_') {
        let cleaned: String = raw.chars().filter(|&c| c != '_').collect();
        return cleaned.parse::<i128>().ok();
    }
    if raw.contains('.') || raw.ends_with('d') {
        return crate::decimal_units_lowering::parse_decimal_literal(raw)
            .ok()
            .map(|(m, _)| m);
    }
    crate::decimal_units_lowering::parse_duration_literal(raw).ok()
}

struct LinearExprParser<'a> {
    toks: &'a [RawTok],
    pos: usize,
    state_env: &'a BTreeMap<String, LinearForm>,
}

impl<'a> LinearExprParser<'a> {
    fn new(toks: &'a [RawTok], state_env: &'a BTreeMap<String, LinearForm>) -> Self {
        Self {
            toks,
            pos: 0,
            state_env,
        }
    }

    fn skip_trivia(&mut self) {
        while self.pos < self.toks.len() && self.toks[self.pos].is_trivia() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<&'a RawTok> {
        self.skip_trivia();
        self.toks.get(self.pos)
    }

    fn parse_full(&mut self) -> Option<LinearForm> {
        let form = self.parse_add_sub()?;
        if self.peek().is_some() {
            return None;
        }
        Some(form)
    }

    fn parse_add_sub(&mut self) -> Option<LinearForm> {
        let mut lhs = self.parse_mul()?;
        while let Some(tok) = self.peek() {
            if tok.is_punct("+") || tok.is_punct("+?") {
                self.pos += 1;
                let rhs = self.parse_mul()?;
                lhs = lhs.checked_add(&rhs)?;
            } else if tok.is_punct("-") || tok.is_punct("-?") {
                self.pos += 1;
                let rhs = self.parse_mul()?;
                lhs = lhs.checked_sub(&rhs)?;
            } else {
                break;
            }
        }
        Some(lhs)
    }

    fn parse_mul(&mut self) -> Option<LinearForm> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            if tok.is_punct("*") || tok.is_punct("*?") {
                self.pos += 1;
                let rhs = self.parse_unary()?;
                lhs = if lhs.coeffs.is_empty() {
                    rhs.checked_scale(lhs.constant)?
                } else if rhs.coeffs.is_empty() {
                    lhs.checked_scale(rhs.constant)?
                } else {
                    return None;
                };
            } else {
                break;
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<LinearForm> {
        let tok = self.peek()?;
        if tok.is_punct("-") {
            self.pos += 1;
            return self.parse_unary()?.checked_neg();
        }
        if tok.is_punct("+") {
            self.pos += 1;
            return self.parse_unary();
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<LinearForm> {
        let tok = self.peek()?;
        if tok.is_punct("(") {
            self.pos += 1;
            let inner = self.parse_add_sub()?;
            let close = self.peek()?;
            if !close.is_punct(")") {
                return None;
            }
            self.pos += 1;
            return Some(inner);
        }
        if tok.kind == RawKind::Number {
            let val = parse_numeric_lit_i128(&tok.text)?;
            self.pos += 1;
            return Some(LinearForm::constant(val));
        }
        if tok.kind == RawKind::Ident && !tok.is_keyword() {
            let name = tok.text.clone();
            self.pos += 1;
            if let Some(bound) = self.state_env.get(&name) {
                return Some(bound.clone());
            }
            return Some(LinearForm::var(name));
        }
        None
    }
}

struct NaryConservesItem {
    start_idx: usize,
    end_idx_incl: usize,
    fields: Vec<String>,
    sum_field: String,
    sink_field: String,
    line: usize,
    col: usize,
}

pub(super) fn desugar_nary_conserves(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    if !toks.iter().any(|t| t.is_ident("design")) || !toks.iter().any(|t| t.is_ident("conserves")) {
        return Ok((render_tokens(toks), false));
    }

    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

    while i < toks.len() {
        if brace_depth == 0
            && toks[i].is_ident("design")
            && let Some(name_idx) = next_sig(toks, i + 1)
            && toks[name_idx].kind == RawKind::Ident
            && !toks[name_idx].is_keyword()
            && let Some(lb) = next_sig(toks, name_idx + 1)
            && toks[lb].is_punct("{")
            && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
        {
            let design_name = &toks[name_idx].text;
            let (rewritten_inner, design_changed) =
                desugar_design_nary_conserves(design_name, &toks[lb + 1..rb], stats)?;
            if design_changed {
                out.push_str(&render_tokens(&toks[i..=lb]));
                out.push_str(&rewritten_inner);
                out.push_str(&toks[rb].text);
                changed = true;
            } else {
                out.push_str(&render_tokens(&toks[i..=rb]));
            }
            i = rb + 1;
            continue;
        }

        if toks[i].is_punct("{") {
            brace_depth += 1;
        } else if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

fn desugar_design_nary_conserves(
    design_name: &str,
    inner: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut state_inits: BTreeMap<String, i128> = BTreeMap::new();
    let mut nary_items: Vec<NaryConservesItem> = Vec::new();
    let mut transition_bodies: Vec<(usize, usize)> = Vec::new();

    let mut k: usize = 0;
    while let Some(idx) = next_sig(inner, k) {
        if inner[idx].is_ident("state") {
            // `state <name>: <Type> = [-]<lit>;`
            let mut next_k = idx + 1;
            if let Some(name_idx) = next_sig(inner, idx + 1)
                && inner[name_idx].kind == RawKind::Ident
                && !inner[name_idx].is_keyword()
            {
                let field_name = inner[name_idx].text.clone();
                // Scan to `=` and `;` at depth 0
                let mut scan = name_idx + 1;
                let mut eq_idx: Option<usize> = None;
                let mut semi_idx: Option<usize> = None;
                let mut angle_depth: usize = 0;
                while scan < inner.len() {
                    if inner[scan].is_punct("<") {
                        angle_depth += 1;
                    } else if inner[scan].is_punct(">") {
                        angle_depth = angle_depth.saturating_sub(1);
                    } else if angle_depth == 0 && inner[scan].is_punct("=") && eq_idx.is_none() {
                        eq_idx = Some(scan);
                    } else if angle_depth == 0 && inner[scan].is_punct(";") {
                        semi_idx = Some(scan);
                        break;
                    }
                    scan += 1;
                }
                if let (Some(eq), Some(semi)) = (eq_idx, semi_idx) {
                    if let Some(mut val_idx) = next_sig(inner, eq + 1) {
                        let mut neg = false;
                        if val_idx < semi && inner[val_idx].is_punct("-") {
                            neg = true;
                            if let Some(after_neg) = next_sig(inner, val_idx + 1) {
                                val_idx = after_neg;
                            }
                        }
                        if val_idx < semi
                            && inner[val_idx].kind == RawKind::Number
                            && let Some(v) = parse_numeric_lit_i128(&inner[val_idx].text)
                        {
                            let init = if neg { v.checked_neg().unwrap_or(0) } else { v };
                            state_inits.insert(field_name, init);
                        }
                    }
                    next_k = semi + 1;
                }
            }
            k = next_k;
            continue;
        }

        if inner[idx].is_ident("on") {
            if let Some((body_lb, body_rb)) = scan_design_on_body(inner, idx) {
                transition_bodies.push((body_lb, body_rb));
                k = body_rb + 1;
                continue;
            }
            k = idx + 1;
            continue;
        }

        if inner[idx].is_ident("spec") {
            let spec_line = inner[idx].line;
            let spec_col = inner[idx].col;
            if let Some(kind_idx) = next_sig(inner, idx + 1)
                && inner[kind_idx].is_ident("conserves")
                && let Some(first_idx) = next_sig(inner, kind_idx + 1)
                && inner[first_idx].kind == RawKind::Ident
                && !inner[first_idx].is_keyword()
            {
                let mut fields = vec![inner[first_idx].text.clone()];
                let mut cursor = first_idx;
                let mut semi_idx: Option<usize> = None;
                while let Some(sep_idx) = next_sig(inner, cursor + 1) {
                    if inner[sep_idx].is_punct("+") || inner[sep_idx].is_punct(",") {
                        let Some(next_field_idx) = next_sig(inner, sep_idx + 1) else {
                            return Err(diag(
                                ERR_E_DESUGAR_MALFORMED_CONSERVES,
                                format!(
                                    "expected state identifier after `{}` in `spec conserves` inside `design {design_name}`",
                                    inner[sep_idx].text
                                ),
                                inner[sep_idx].line,
                                inner[sep_idx].col,
                            ));
                        };
                        if inner[next_field_idx].kind != RawKind::Ident
                            || inner[next_field_idx].is_keyword()
                        {
                            return Err(diag(
                                ERR_E_DESUGAR_MALFORMED_CONSERVES,
                                format!(
                                    "expected state identifier in `spec conserves` inside `design {design_name}`, found `{}`",
                                    inner[next_field_idx].text
                                ),
                                inner[next_field_idx].line,
                                inner[next_field_idx].col,
                            ));
                        }
                        fields.push(inner[next_field_idx].text.clone());
                        cursor = next_field_idx;
                        continue;
                    }
                    if inner[sep_idx].is_punct(";") {
                        semi_idx = Some(sep_idx);
                        break;
                    }
                    if fields.len() >= 3 {
                        return Err(diag(
                            ERR_E_DESUGAR_MALFORMED_CONSERVES,
                            format!(
                                "expected `+` or `;` in N-ary `spec conserves` inside `design {design_name}`, found `{}`",
                                inner[sep_idx].text
                            ),
                            inner[sep_idx].line,
                            inner[sep_idx].col,
                        ));
                    }
                    break;
                }

                if let Some(semi) = semi_idx {
                    // Only desugar N-ary conservation (`k >= 3`); leave 1- and 2-term untouched.
                    if fields.len() >= 3 {
                        let ordinal = nary_items.len();
                        let (sum_field, sink_field) = if ordinal == 0 {
                            (
                                "__conserved_sum".to_string(),
                                "__conserved_sink".to_string(),
                            )
                        } else {
                            (
                                format!("__conserved_sum_{ordinal}"),
                                format!("__conserved_sink_{ordinal}"),
                            )
                        };
                        nary_items.push(NaryConservesItem {
                            start_idx: idx,
                            end_idx_incl: semi,
                            fields,
                            sum_field,
                            sink_field,
                            line: spec_line,
                            col: spec_col,
                        });
                    }
                    k = semi + 1;
                    continue;
                }
            }
            // Skip past `spec must ...;` or any other spec item to its terminating `;`
            let mut scan = idx + 1;
            let mut paren: usize = 0;
            let mut brace: usize = 0;
            while scan < inner.len() {
                if inner[scan].is_punct("(") {
                    paren += 1;
                } else if inner[scan].is_punct(")") {
                    paren = paren.saturating_sub(1);
                } else if inner[scan].is_punct("{") {
                    brace += 1;
                } else if inner[scan].is_punct("}") {
                    brace = brace.saturating_sub(1);
                } else if paren == 0 && brace == 0 && inner[scan].is_punct(";") {
                    scan += 1;
                    break;
                }
                scan += 1;
            }
            k = scan;
            continue;
        }

        // Skip balanced blocks or advance past unexpected token
        if inner[idx].is_punct("{")
            && let Some(rb) = find_matching_delim(inner, idx, "{", "}")
        {
            k = rb + 1;
            continue;
        }
        k = idx + 1;
    }

    if nary_items.is_empty() {
        return Ok((render_tokens(inner), false));
    }

    // Validate all conserved fields exist and build spec replacements
    let mut replacements: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for item in &nary_items {
        let mut init_sum: i128 = 0;
        let mut non_neg_musts: Vec<String> = Vec::new();
        let mut seen_must: BTreeSet<String> = BTreeSet::new();

        for field in &item.fields {
            let Some(&init_val) = state_inits.get(field) else {
                return Err(diag(
                    ERR_E_DESUGAR_UNKNOWN_CONSERVED_STATE,
                    format!(
                        "design `{design_name}` `spec conserves` references undeclared state variable `{field}`"
                    ),
                    item.line,
                    item.col,
                ));
            };
            let Some(next_sum) = init_sum.checked_add(init_val) else {
                return Err(diag(
                    ERR_E_DESUGAR_OVERFLOW_CONSERVES,
                    format!(
                        "initial conserved sum overflow in `design {design_name}` `spec conserves {}`",
                        item.fields.join(" + ")
                    ),
                    item.line,
                    item.col,
                ));
            };
            init_sum = next_sum;
            if init_val >= 0 && seen_must.insert(field.clone()) {
                non_neg_musts.push(format!("spec must {field} >= 0;"));
            }
        }

        let mut replacement_core = format!(
            "state {}: Int = {}; state {}: Int = 0; spec conserves {} + {};",
            item.sum_field, init_sum, item.sink_field, item.sum_field, item.sink_field
        );
        for must_clause in &non_neg_musts {
            replacement_core.push(' ');
            replacement_core.push_str(must_clause);
        }

        let orig_newlines = count_token_newlines(&inner[item.start_idx..=item.end_idx_incl]);
        let replacement = pad_newlines(replacement_core, orig_newlines);
        replacements.insert(item.start_idx, (item.end_idx_incl, replacement));
    }

    // Evaluate each `on` transition symbolically against each N-ary conservation pool.
    // Balanced transitions leave `__conserved_sum` and `__conserved_sink` untouched;
    // any leaking/unbalanced transition updates `__conserved_sum` so Wall 2 GFC1 rejects it.
    let mut injections_before: BTreeMap<usize, String> = BTreeMap::new();
    for &(body_lb, body_rb) in &transition_bodies {
        let (post_env, tainted_fields) =
            evaluate_transition_states(&inner[body_lb + 1..body_rb], &state_inits);

        for item in &nary_items {
            let any_tainted = item.fields.iter().any(|f| tainted_fields.contains(f));
            let net_delta: Option<LinearForm> = if any_tainted {
                None
            } else {
                let mut post_sum = LinearForm::default();
                let mut pre_sum = LinearForm::default();
                let mut ok = true;
                for f in &item.fields {
                    let f_post = post_env
                        .get(f)
                        .cloned()
                        .unwrap_or_else(|| LinearForm::var(f.clone()));
                    let Some(next_post) = post_sum.checked_add(&f_post) else {
                        ok = false;
                        break;
                    };
                    let Some(next_pre) = pre_sum.checked_add(&LinearForm::var(f.clone())) else {
                        ok = false;
                        break;
                    };
                    post_sum = next_post;
                    pre_sum = next_pre;
                }
                if ok {
                    post_sum.checked_sub(&pre_sum)
                } else {
                    None
                }
            };

            let is_balanced = net_delta.as_ref().is_some_and(LinearForm::is_zero);
            if !is_balanced {
                let leak_stmt = match net_delta {
                    Some(d) if d.coeffs.is_empty() && d.constant > 0 => {
                        format!(
                            " {} = {} +? {}; ",
                            item.sum_field, item.sum_field, d.constant
                        )
                    }
                    Some(d) if d.coeffs.is_empty() && d.constant < 0 => {
                        if let Some(pos) = d.constant.checked_neg() {
                            format!(" {} = {} -? {}; ", item.sum_field, item.sum_field, pos)
                        } else {
                            format!(" {} = {} +? 1; ", item.sum_field, item.sum_field)
                        }
                    }
                    _ => {
                        format!(" {} = {} +? 1; ", item.sum_field, item.sum_field)
                    }
                };
                injections_before
                    .entry(body_rb)
                    .or_default()
                    .push_str(&leak_stmt);
            }
        }
    }

    // Reconstruct the `design` body preserving all untouched tokens and line numbers.
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < inner.len() {
        if let Some((end_incl, repl)) = replacements.get(&idx) {
            out.push_str(repl);
            idx = end_incl + 1;
            continue;
        }
        if let Some(inj) = injections_before.get(&idx) {
            out.push_str(inj);
        }
        out.push_str(&inner[idx].text);
        idx += 1;
    }

    stats.nary_conserves_desugared += nary_items.len();
    Ok((out, true))
}

/// Locates the `{ ... }` update body of an `on Cmd[(params)] [when guard] { updates }`
/// transition inside a `design` block, correctly skipping `{ ... }` blocks inside
/// `when if ... { ... } else { ... }` guards.
fn scan_design_on_body(inner: &[RawTok], on_idx: usize) -> Option<(usize, usize)> {
    let cmd_idx = next_sig(inner, on_idx + 1)?;
    if inner[cmd_idx].kind != RawKind::Ident || inner[cmd_idx].is_keyword() {
        return None;
    }
    let mut cursor = next_sig(inner, cmd_idx + 1)?;
    if inner[cursor].is_punct("(") {
        let rp = find_matching_delim(inner, cursor, "(", ")")?;
        cursor = next_sig(inner, rp + 1)?;
    }
    if inner[cursor].is_punct("{") {
        let rb = find_matching_delim(inner, cursor, "{", "}")?;
        return Some((cursor, rb));
    }
    if inner[cursor].is_ident("when") {
        let mut pos = cursor + 1;
        while pos < inner.len() {
            if inner[pos].is_punct("(") {
                let rp = find_matching_delim(inner, pos, "(", ")")?;
                pos = rp + 1;
            } else if inner[pos].is_punct("{") {
                let rb = find_matching_delim(inner, pos, "{", "}")?;
                match next_sig(inner, rb + 1) {
                    None => return Some((pos, rb)),
                    Some(next)
                        if inner[next].is_ident("on")
                            || inner[next].is_ident("spec")
                            || inner[next].is_ident("state") =>
                    {
                        return Some((pos, rb));
                    }
                    _ => {
                        pos = rb + 1;
                    }
                }
            } else {
                pos += 1;
            }
        }
    }
    None
}

fn evaluate_transition_states(
    body: &[RawTok],
    state_inits: &BTreeMap<String, i128>,
) -> (BTreeMap<String, LinearForm>, BTreeSet<String>) {
    let mut current_val: BTreeMap<String, LinearForm> = BTreeMap::new();
    for field in state_inits.keys() {
        current_val.insert(field.clone(), LinearForm::var(field.clone()));
    }
    let mut tainted: BTreeSet<String> = BTreeSet::new();

    for stmt in split_top_level_semis(body) {
        let Some(target_idx) = next_sig(stmt, 0) else {
            continue;
        };
        if stmt[target_idx].kind != RawKind::Ident || stmt[target_idx].is_keyword() {
            continue;
        }
        let Some(eq_idx) = next_sig(stmt, target_idx + 1) else {
            continue;
        };
        if !stmt[eq_idx].is_punct("=") {
            continue;
        }
        let target = stmt[target_idx].text.clone();
        let rhs_slice = &stmt[eq_idx + 1..];
        let mut parser = LinearExprParser::new(rhs_slice, &current_val);
        if let Some(form) = parser.parse_full() {
            current_val.insert(target, form);
        } else {
            tainted.insert(target);
        }
    }

    (current_val, tainted)
}

// ============================================================================
// Pass 0.6: Top-Level `handle` Declarations & Standalone Top-Level `spec`
// ============================================================================

struct ParsedHandleFn {
    is_pub: bool,
    mangled_name: String,
    lp_idx: usize,
    body_lb: usize,
    body_rb: usize,
}

struct ParsedHandleBlock {
    decl_end_incl: usize,
    fns: Vec<ParsedHandleFn>,
}

fn mangle_handle_fn_name(effect_name: &str, op_name: &str) -> String {
    let eff_snake: String = effect_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let op_snake: String = op_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("_handle_{eff_snake}_{op_snake}")
}

fn rewrite_performs_in_slice(
    toks: &[RawTok],
    handled_ops: &BTreeMap<(String, String), String>,
) -> String {
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < toks.len() {
        if let Some((replacement, next_idx)) = try_match_handled_perform(toks, idx, handled_ops) {
            out.push_str(&replacement);
            idx = next_idx;
            continue;
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }
    out
}

fn try_match_handled_perform(
    toks: &[RawTok],
    idx: usize,
    handled_ops: &BTreeMap<(String, String), String>,
) -> Option<(String, usize)> {
    if handled_ops.is_empty() {
        return None;
    }

    // Form 1: `perform EffectName.op` or `perform EffectName::op`
    if toks[idx].is_ident("perform") {
        let eff_idx = next_sig(toks, idx + 1)?;
        if toks[eff_idx].kind != RawKind::Ident || toks[eff_idx].is_keyword() {
            return None;
        }
        let sep_idx = next_sig(toks, eff_idx + 1)?;
        if !toks[sep_idx].is_punct(".") && !toks[sep_idx].is_punct("::") {
            return None;
        }
        let op_idx = next_sig(toks, sep_idx + 1)?;
        if toks[op_idx].kind != RawKind::Ident || toks[op_idx].is_keyword() {
            return None;
        }
        let mangled = handled_ops.get(&(toks[eff_idx].text.clone(), toks[op_idx].text.clone()))?;
        let has_parens = next_sig(toks, op_idx + 1).is_some_and(|n| toks[n].is_punct("("));
        let mut repl = if has_parens {
            mangled.clone()
        } else {
            format!("{mangled}()")
        };
        let nl = count_token_newlines(&toks[idx..=op_idx]);
        if nl > 0 {
            repl = pad_newlines(repl, nl);
        }
        return Some((repl, op_idx + 1));
    }

    // Form 2: `EffectName::op`
    if toks[idx].kind == RawKind::Ident && !toks[idx].is_keyword() {
        let sep_idx = next_sig(toks, idx + 1)?;
        if toks[sep_idx].is_punct("::") {
            let op_idx = next_sig(toks, sep_idx + 1)?;
            if toks[op_idx].kind == RawKind::Ident
                && !toks[op_idx].is_keyword()
                && let Some(mangled) =
                    handled_ops.get(&(toks[idx].text.clone(), toks[op_idx].text.clone()))
            {
                let has_parens = next_sig(toks, op_idx + 1).is_some_and(|n| toks[n].is_punct("("));
                let mut repl = if has_parens {
                    mangled.clone()
                } else {
                    format!("{mangled}()")
                };
                let nl = count_token_newlines(&toks[idx..=op_idx]);
                if nl > 0 {
                    repl = pad_newlines(repl, nl);
                }
                return Some((repl, op_idx + 1));
            }
        }
    }

    None
}

fn find_stmt_semi_at_depth0(toks: &[RawTok], start: usize) -> Option<usize> {
    let mut brace: usize = 0;
    let mut paren: usize = 0;
    let mut bracket: usize = 0;
    for (idx, t) in toks.iter().enumerate().skip(start) {
        if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("[") {
            bracket += 1;
        } else if t.is_punct("]") {
            bracket = bracket.saturating_sub(1);
        } else if brace == 0 && paren == 0 && bracket == 0 && t.is_punct(";") {
            return Some(idx);
        }
    }
    None
}

pub(super) fn desugar_top_level_handles_and_specs(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut handled_ops: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut handle_blocks_by_start: BTreeMap<usize, ParsedHandleBlock> = BTreeMap::new();
    let mut top_spec_spans_by_start: BTreeMap<usize, usize> = BTreeMap::new();

    // Step A: Scan top-level `handle EffectName { fn op(...) { ... } }` and standalone `spec` items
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
            // Check for `[pub] handle EffectName { ... } [;]`
            let (handle_start, handle_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_h) = next_sig(toks, i + 1) {
                    if toks[next_h].is_ident("handle") {
                        (i, Some(next_h))
                    } else {
                        (i, None)
                    }
                } else {
                    (i, None)
                }
            } else if toks[i].is_ident("handle") {
                (i, Some(i))
            } else {
                (i, None)
            };

            if let Some(handle_idx) = handle_idx_opt {
                let Some(eff_idx) = next_sig(toks, handle_idx + 1) else {
                    let (line, col) = token_pos_or_eof(toks, handle_idx);
                    return Err(diag(
                        ERR_E_DESUGAR_HANDLE_SYNTAX,
                        "expected effect name after `handle`",
                        line,
                        col,
                    ));
                };
                if toks[eff_idx].kind != RawKind::Ident || toks[eff_idx].is_keyword() {
                    return Err(diag(
                        ERR_E_DESUGAR_HANDLE_SYNTAX,
                        format!(
                            "expected effect name after `handle`, found `{}`",
                            toks[eff_idx].text
                        ),
                        toks[eff_idx].line,
                        toks[eff_idx].col,
                    ));
                }
                let effect_name = toks[eff_idx].text.clone();
                let Some(lb) = next_sig(toks, eff_idx + 1) else {
                    let (line, col) = token_pos_or_eof(toks, eff_idx);
                    return Err(diag(
                        ERR_E_DESUGAR_HANDLE_SYNTAX,
                        format!("expected `{{` after `handle {effect_name}`"),
                        line,
                        col,
                    ));
                };
                if !toks[lb].is_punct("{") {
                    return Err(diag(
                        ERR_E_DESUGAR_HANDLE_SYNTAX,
                        format!(
                            "expected `{{` after `handle {effect_name}`, found `{}`",
                            toks[lb].text
                        ),
                        toks[lb].line,
                        toks[lb].col,
                    ));
                }
                let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                    return Err(diag(
                        ERR_E_DESUGAR_HANDLE_SYNTAX,
                        format!("unterminated `handle {effect_name}` block"),
                        toks[lb].line,
                        toks[lb].col,
                    ));
                };
                let decl_end_incl = match next_sig(toks, rb + 1) {
                    Some(semi) if toks[semi].is_punct(";") => semi,
                    _ => rb,
                };

                let mut fns = Vec::new();
                let mut inner = lb + 1;
                while let Some(pos) = next_sig(toks, inner) {
                    if pos >= rb {
                        break;
                    }
                    let (is_fn_pub, fn_idx) = if toks[pos].is_ident("pub") {
                        match next_sig(toks, pos + 1) {
                            Some(n) if n < rb && toks[n].is_ident("fn") => (true, n),
                            _ => {
                                return Err(diag(
                                    ERR_E_DESUGAR_HANDLE_SYNTAX,
                                    format!(
                                        "expected `fn` after `pub` inside `handle {effect_name}`"
                                    ),
                                    toks[pos].line,
                                    toks[pos].col,
                                ));
                            }
                        }
                    } else if toks[pos].is_ident("fn") {
                        (false, pos)
                    } else {
                        return Err(diag(
                            ERR_E_DESUGAR_HANDLE_SYNTAX,
                            format!(
                                "unexpected token `{}` inside `handle {effect_name}` block; expected `fn`",
                                toks[pos].text
                            ),
                            toks[pos].line,
                            toks[pos].col,
                        ));
                    };

                    let Some(op_idx) = next_sig(toks, fn_idx + 1).filter(|&n| n < rb) else {
                        return Err(diag(
                            ERR_E_DESUGAR_HANDLE_SYNTAX,
                            format!(
                                "expected operation name after `fn` inside `handle {effect_name}`"
                            ),
                            toks[fn_idx].line,
                            toks[fn_idx].col,
                        ));
                    };
                    if toks[op_idx].kind != RawKind::Ident || toks[op_idx].is_keyword() {
                        return Err(diag(
                            ERR_E_DESUGAR_HANDLE_SYNTAX,
                            format!(
                                "expected operation name inside `handle {effect_name}`, found `{}`",
                                toks[op_idx].text
                            ),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    }
                    let op_name = toks[op_idx].text.clone();

                    let Some(lp_idx) =
                        next_sig(toks, op_idx + 1).filter(|&n| n < rb && toks[n].is_punct("("))
                    else {
                        return Err(diag(
                            ERR_E_DESUGAR_HANDLE_SYNTAX,
                            format!("expected `(` after `fn {op_name}` in `handle {effect_name}`"),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    };
                    let Some(rp_idx) =
                        find_matching_delim(toks, lp_idx, "(", ")").filter(|&n| n < rb)
                    else {
                        return Err(diag(
                            ERR_E_DESUGAR_HANDLE_SYNTAX,
                            format!(
                                "unterminated parameter list for `fn {op_name}` in `handle {effect_name}`"
                            ),
                            toks[lp_idx].line,
                            toks[lp_idx].col,
                        ));
                    };

                    let mut scan = rp_idx + 1;
                    let mut body_lb = None;
                    while scan < rb {
                        if toks[scan].is_punct("{") {
                            body_lb = Some(scan);
                            break;
                        }
                        if toks[scan].is_punct(";") {
                            break;
                        }
                        scan += 1;
                    }
                    let Some(body_lb) = body_lb else {
                        return Err(diag(
                            ERR_E_DESUGAR_HANDLE_SYNTAX,
                            format!(
                                "expected `{{` body for `fn {op_name}` in `handle {effect_name}`"
                            ),
                            toks[rp_idx].line,
                            toks[rp_idx].col,
                        ));
                    };
                    let Some(body_rb) =
                        find_matching_delim(toks, body_lb, "{", "}").filter(|&n| n < rb)
                    else {
                        return Err(diag(
                            ERR_E_DESUGAR_HANDLE_SYNTAX,
                            format!(
                                "unterminated body for `fn {op_name}` in `handle {effect_name}`"
                            ),
                            toks[body_lb].line,
                            toks[body_lb].col,
                        ));
                    };

                    let mangled_name = mangle_handle_fn_name(&effect_name, &op_name);
                    let key = (effect_name.clone(), op_name.clone());
                    if handled_ops.contains_key(&key) {
                        return Err(diag(
                            ERR_E_EFF_DUPLICATE_HANDLER,
                            format!("duplicate handler for `{effect_name}.{op_name}`"),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    }
                    handled_ops.insert(key, mangled_name.clone());
                    fns.push(ParsedHandleFn {
                        is_pub: is_fn_pub,
                        mangled_name,
                        lp_idx,
                        body_lb,
                        body_rb,
                    });
                    inner = body_rb + 1;
                }

                handle_blocks_by_start
                    .insert(handle_start, ParsedHandleBlock { decl_end_incl, fns });
                stats.top_level_handles_desugared += 1;
                i = decl_end_incl + 1;
                continue;
            }

            // Check for top-level standalone `spec must <expr>;`, `spec forbid <expr>;`,
            // or `spec Name { ... }` (leaving top-level `spec conserves ...;` and all
            // `design`-scoped `spec` blocks 100% untouched).
            let (spec_start, spec_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_s) = next_sig(toks, i + 1) {
                    if toks[next_s].is_ident("spec") {
                        (i, Some(next_s))
                    } else {
                        (i, None)
                    }
                } else {
                    (i, None)
                }
            } else if toks[i].is_ident("spec") {
                (i, Some(i))
            } else {
                (i, None)
            };

            if let Some(spec_idx) = spec_idx_opt
                && let Some(after_spec) = next_sig(toks, spec_idx + 1)
            {
                if toks[after_spec].is_ident("must") || toks[after_spec].is_ident("forbid") {
                    if let Some(semi_idx) = find_stmt_semi_at_depth0(toks, after_spec + 1) {
                        top_spec_spans_by_start.insert(spec_start, semi_idx);
                        stats.top_level_specs_normalized += 1;
                        i = semi_idx + 1;
                        continue;
                    }
                } else if toks[after_spec].kind == RawKind::Ident
                    && !toks[after_spec].is_keyword()
                    && let Some(lb) = next_sig(toks, after_spec + 1)
                    && toks[lb].is_punct("{")
                    && let Some(rb) = find_matching_delim(toks, lb, "{", "}")
                {
                    let end_incl = match next_sig(toks, rb + 1) {
                        Some(semi) if toks[semi].is_punct(";") => semi,
                        _ => rb,
                    };
                    top_spec_spans_by_start.insert(spec_start, end_incl);
                    stats.top_level_specs_normalized += 1;
                    i = end_incl + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    if handle_blocks_by_start.is_empty() && top_spec_spans_by_start.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    // Step B: Emit canonical helper functions for `handle` blocks, normalize standalone
    // top-level `spec` declarations, and rewrite handled `perform` sites into direct calls.
    let mut out = String::new();
    let mut idx: usize = 0;
    let mut top_depth: usize = 0;
    while idx < toks.len() {
        if top_depth == 0 {
            if let Some(hblock) = handle_blocks_by_start.get(&idx) {
                let orig_newlines = count_token_newlines(&toks[idx..=hblock.decl_end_incl]);
                let mut emitted = Vec::with_capacity(hblock.fns.len());
                for hf in &hblock.fns {
                    let vis = if hf.is_pub { "pub " } else { "" };
                    let sig = render_tokens(&toks[hf.lp_idx..=hf.body_lb]);
                    let body =
                        rewrite_performs_in_slice(&toks[hf.body_lb + 1..hf.body_rb], &handled_ops);
                    emitted.push(format!("{vis}fn {}{sig}{body}}}", hf.mangled_name));
                }
                out.push_str(&pad_newlines(emitted.join("\n"), orig_newlines));
                idx = hblock.decl_end_incl + 1;
                continue;
            }

            if let Some(&spec_end_incl) = top_spec_spans_by_start.get(&idx) {
                let orig_newlines = count_token_newlines(&toks[idx..=spec_end_incl]);
                let summary = render_tokens_single_line(&toks[idx..=spec_end_incl])
                    .replace("/*", "/ *")
                    .replace("*/", "* /");
                out.push_str(&pad_newlines(format!("/* {summary} */"), orig_newlines));
                idx = spec_end_incl + 1;
                continue;
            }
        }

        if let Some((replacement, next_idx)) = try_match_handled_perform(toks, idx, &handled_ops) {
            out.push_str(&replacement);
            idx = next_idx;
            continue;
        }

        if toks[idx].is_punct("{") {
            top_depth += 1;
        } else if toks[idx].is_punct("}") {
            top_depth = top_depth.saturating_sub(1);
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }

    Ok((out, true))
}
