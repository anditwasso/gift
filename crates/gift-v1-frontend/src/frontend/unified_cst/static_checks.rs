//! @spec(SPEC-M2) @adr(ADR-072, ADR-073, ADR-074)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use crate::diagnostic_catalog_ssot::{
    ERR_E_EFF_CORE_M0_IMPURE, ERR_E_SYN_EXPECTED_ITEM, ERR_E_SYN_FORBIDDEN_BLOCK_COMMENT,
    ERR_E_SYN_FORBIDDEN_OPT_CHAIN, ERR_E_SYN_FORBIDDEN_SEMICOLON, ERR_E_SYN_LEGACY_IF,
    ERR_E_SYN_LEGACY_LET, ERR_E_SYN_LEGACY_RETURN, ERR_E_SYN_LEGACY_VAR, ERR_E_SYN_LEGACY_WHILE,
    ERR_E_SYN_NO_AT_ATTR, ERR_E_SYN_NO_SEMICOLON, ERR_E_SYN_UNEXPECTED_TOKEN,
    ERR_E_TYP_NON_EXHAUSTIVE_MATCH, ERR_E_W2_ASYNC, ERR_E_W2_LIFETIME,
};

const ERR_E_SYN_P1_FORBIDDEN_ASYNC_AWAIT: &str = "E-SYN-P1-FORBIDDEN-ASYNC-AWAIT";
const ERR_E_SYN_P1_FORBIDDEN_ATTR: &str = "E-SYN-P1-FORBIDDEN-ATTR";
const ERR_E_SYN_P1_FORBIDDEN_BLOCK_COMMENT: &str = "E-SYN-P1-FORBIDDEN-BLOCK-COMMENT";
const ERR_E_SYN_P1_FORBIDDEN_LEGACY_DECL: &str = "E-SYN-P1-FORBIDDEN-LEGACY-DECL";
const ERR_E_SYN_P1_FORBIDDEN_LIFETIME: &str = "E-SYN-P1-FORBIDDEN-LIFETIME";
const ERR_E_SYN_P1_FORBIDDEN_OPT_CHAIN: &str = "E-SYN-P1-FORBIDDEN-OPT-CHAIN";
const ERR_E_SYN_P1_FORBIDDEN_SEMICOLON: &str = "E-SYN-P1-FORBIDDEN-SEMICOLON";
const ERR_E_SYN_P1_FORBIDDEN_TURBOFISH: &str = "E-SYN-P1-FORBIDDEN-TURBOFISH";

use std::collections::{BTreeMap, BTreeSet};

use super::*;

/// P-1 CST static check context: validates sum-type `match` exhaustiveness and pure-function effect boundaries.
struct P1CstStaticContext<'a> {
    enum_variants: BTreeMap<&'a str, BTreeSet<&'a str>>,
    record_fields: BTreeMap<(&'a str, &'a str), &'a str>,
    declared_ports: BTreeSet<&'a str>,
    fn_effects: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

pub(super) fn check_p1_cst_exhaustiveness_and_effects(
    items: &[CstItem],
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    let mut ctx = P1CstStaticContext {
        enum_variants: BTreeMap::new(),
        record_fields: BTreeMap::new(),
        declared_ports: BTreeSet::new(),
        fn_effects: BTreeMap::new(),
    };

    for item in items {
        match item {
            CstItem::Type(t) => {
                if !t.variants.is_empty() {
                    let set: BTreeSet<&str> = t.variants.iter().map(String::as_str).collect();
                    ctx.enum_variants.insert(t.name.as_str(), set);
                }
                for (fname, fty) in &t.fields {
                    ctx.record_fields
                        .insert((t.name.as_str(), fname.as_str()), fty.as_str());
                }
            }
            CstItem::Port(p) => {
                ctx.declared_ports.insert(p.name.as_str());
            }
            CstItem::Fn(f) => {
                if !f.effects.is_empty() {
                    let effs: BTreeSet<&str> = f.effects.iter().map(String::as_str).collect();
                    ctx.fn_effects.insert(f.name.as_str(), effs);
                }
            }
            CstItem::Unit(_) | CstItem::Decide(_) | CstItem::Invariant(_) | CstItem::TopBind(_) => {
            }
        }
    }

    if ctx.enum_variants.is_empty() && ctx.declared_ports.is_empty() && ctx.fn_effects.is_empty() {
        return;
    }

    for item in items {
        if let CstItem::Fn(f) = item {
            let mut var_types: BTreeMap<String, String> = BTreeMap::new();
            for (pname, pty) in &f.params {
                var_types.insert(pname.clone(), pty.clone());
            }
            let allowed_effects: BTreeSet<&str> = f.effects.iter().map(String::as_str).collect();
            check_p1_block_static(
                &f.name,
                &f.body,
                &var_types,
                &allowed_effects,
                &ctx,
                diagnostics,
            );
        }
    }
}

fn effect_is_allowed(allowed: &BTreeSet<&str>, required: &str) -> bool {
    if allowed.contains(required) {
        return true;
    }
    let req_root = required.split('.').next().unwrap_or(required);
    allowed.iter().any(|eff| {
        let eff_root = eff.split('.').next().unwrap_or(eff);
        eff_root == req_root
    })
}

fn check_p1_block_static(
    fn_name: &str,
    block: &Block,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Bind(b) => {
                check_p1_expr_static(
                    fn_name,
                    &b.value,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
            }
            Stmt::Check {
                cond,
                within,
                else_block,
                ..
            } => {
                check_p1_expr_static(fn_name, cond, var_types, allowed_effects, ctx, diagnostics);
                if let Some(w) = within {
                    check_p1_expr_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
                }
                check_p1_block_static(
                    fn_name,
                    else_block,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
            }
            Stmt::For {
                iter,
                step,
                within,
                body,
                ..
            } => {
                check_p1_expr_static(fn_name, iter, var_types, allowed_effects, ctx, diagnostics);
                if let Some(s) = step {
                    check_p1_expr_static(fn_name, s, var_types, allowed_effects, ctx, diagnostics);
                }
                if let Some(w) = within {
                    check_p1_expr_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
                }
                check_p1_block_static(fn_name, body, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::When(w) => {
                check_p1_when_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::Match(m) => {
                check_p1_match_static(fn_name, m, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::StateTransition { target, value, .. } => {
                check_p1_expr_static(
                    fn_name,
                    target,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
                check_p1_expr_static(fn_name, value, var_types, allowed_effects, ctx, diagnostics);
            }
            Stmt::Expr(e) => {
                check_p1_expr_static(fn_name, e, var_types, allowed_effects, ctx, diagnostics);
            }
        }
    }
}

fn check_p1_when_static(
    fn_name: &str,
    w: &WhenExpr,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    check_p1_expr_static(
        fn_name,
        &w.cond,
        var_types,
        allowed_effects,
        ctx,
        diagnostics,
    );
    check_p1_block_static(
        fn_name,
        &w.then_block,
        var_types,
        allowed_effects,
        ctx,
        diagnostics,
    );
    if let Some(branch) = &w.else_branch {
        match branch.as_ref() {
            ElseBranch::ElseBlock(b) => {
                check_p1_block_static(fn_name, b, var_types, allowed_effects, ctx, diagnostics);
            }
            ElseBranch::ElseWhen(nested) => {
                check_p1_when_static(
                    fn_name,
                    nested,
                    var_types,
                    allowed_effects,
                    ctx,
                    diagnostics,
                );
            }
        }
    }
}

fn resolve_scrutinee_enum<'a>(
    scrutinee: &Expr,
    var_types: &BTreeMap<String, String>,
    ctx: &P1CstStaticContext<'a>,
) -> Option<&'a str> {
    match scrutinee {
        Expr::Ident { name, .. } => {
            let ty = var_types.get(name)?;
            ctx.enum_variants
                .get_key_value(ty.as_str())
                .map(|(k, _)| *k)
        }
        Expr::FieldAccess {
            receiver, field, ..
        } => {
            if let Expr::Ident { name, .. } = receiver.as_ref() {
                let rec_ty = var_types.get(name)?;
                let field_ty = ctx.record_fields.get(&(rec_ty.as_str(), field.as_str()))?;
                ctx.enum_variants.get_key_value(*field_ty).map(|(k, _)| *k)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn check_p1_match_static(
    fn_name: &str,
    m: &MatchExpr,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    check_p1_expr_static(
        fn_name,
        &m.scrutinee,
        var_types,
        allowed_effects,
        ctx,
        diagnostics,
    );

    let has_catch_all = m.arms.iter().any(|arm| match &arm.pattern {
        Pattern::Wildcard(_) => true,
        Pattern::Ident(name, _) => {
            !name.starts_with('.') && name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        }
        Pattern::Literal(_, _) | Pattern::Construct { .. } => false,
    });

    if !has_catch_all
        && let Some(enum_name) = resolve_scrutinee_enum(&m.scrutinee, var_types, ctx)
        && let Some(expected_variants) = ctx.enum_variants.get(enum_name)
    {
        let mut covered: BTreeSet<&str> = BTreeSet::new();
        for arm in &m.arms {
            match &arm.pattern {
                Pattern::Construct { name, .. } => {
                    let v = name.rsplit('.').next().unwrap_or(name.as_str());
                    covered.insert(v);
                }
                Pattern::Ident(name, _) => {
                    let v = name.rsplit('.').next().unwrap_or(name.as_str());
                    covered.insert(v);
                }
                Pattern::Wildcard(_) | Pattern::Literal(_, _) => {}
            }
        }
        let missing: Vec<&str> = expected_variants.difference(&covered).copied().collect();
        if !missing.is_empty() {
            diagnostics.push(ParseDiagnostic {
                code: ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
                message: format!(
                    "non-exhaustive `match` on `{enum_name}` in function `{fn_name}`, missing variants {}",
                    missing.join(", ")
                ),
                span: m.span,
            });
        }
    }

    for arm in &m.arms {
        match &arm.body {
            MatchArmBody::Block(b) => {
                check_p1_block_static(fn_name, b, var_types, allowed_effects, ctx, diagnostics);
            }
            MatchArmBody::Expr(e) => {
                check_p1_expr_static(fn_name, e, var_types, allowed_effects, ctx, diagnostics);
            }
        }
    }
}

fn check_p1_call_args_static(
    fn_name: &str,
    args: &[CallArg],
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    for arg in args {
        match arg {
            CallArg::Positional(e) => {
                check_p1_expr_static(fn_name, e, var_types, allowed_effects, ctx, diagnostics);
            }
            CallArg::Named { value, .. } => {
                check_p1_expr_static(fn_name, value, var_types, allowed_effects, ctx, diagnostics);
            }
        }
    }
}

fn check_p1_expr_static(
    fn_name: &str,
    expr: &Expr,
    var_types: &BTreeMap<String, String>,
    allowed_effects: &BTreeSet<&str>,
    ctx: &P1CstStaticContext<'_>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) {
    match expr {
        Expr::Literal(_, _)
        | Expr::Wildcard(_)
        | Expr::Ident { .. }
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::IncompleteLeadingDotVariant { .. } => {}
        Expr::Unary { expr: inner, .. }
        | Expr::FieldAccess {
            receiver: inner, ..
        }
        | Expr::IncompleteMemberAccess { base: inner, .. }
        | Expr::Try { expr: inner, .. } => {
            check_p1_expr_static(fn_name, inner, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Binary { lhs, rhs, .. } => {
            check_p1_expr_static(fn_name, lhs, var_types, allowed_effects, ctx, diagnostics);
            check_p1_expr_static(fn_name, rhs, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Call { callee, args, span } => {
            if let Some(req_effs) = ctx.fn_effects.get(callee.as_str()) {
                let missing: Vec<&str> = req_effs
                    .iter()
                    .copied()
                    .filter(|eff| !effect_is_allowed(allowed_effects, eff))
                    .collect();
                if !missing.is_empty() {
                    diagnostics.push(ParseDiagnostic {
                        code: ERR_E_EFF_CORE_M0_IMPURE,
                        message: format!(
                            "function `{fn_name}` does not declare effect `! {}` and cannot call effectful function `{callee}`",
                            missing.join(", ")
                        ),
                        span: *span,
                    });
                }
            }
            check_p1_call_args_static(fn_name, args, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::IndirectCall { callee, args, .. } => {
            check_p1_expr_static(
                fn_name,
                callee,
                var_types,
                allowed_effects,
                ctx,
                diagnostics,
            );
            check_p1_call_args_static(fn_name, args, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Lambda { params, body, .. } => {
            let lambda_vars: BTreeMap<String, String> = params
                .iter()
                .filter_map(|param| {
                    param
                        .ty
                        .as_ref()
                        .map(|ty| (param.name.clone(), format_cst_type(ty)))
                })
                .collect();
            check_p1_expr_static(
                fn_name,
                body,
                &lambda_vars,
                &BTreeSet::new(),
                ctx,
                diagnostics,
            );
        }
        Expr::Construct { args, .. } => {
            check_p1_call_args_static(fn_name, args, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            span,
        } => {
            if let Expr::Ident { name, .. } = receiver.as_ref()
                && ctx.declared_ports.contains(name.as_str())
                && !effect_is_allowed(allowed_effects, name.as_str())
            {
                diagnostics.push(ParseDiagnostic {
                    code: ERR_E_EFF_CORE_M0_IMPURE,
                    message: format!(
                        "pure function `{fn_name}` does not declare port effect `! {name}` and cannot call `{name}.{method}`"
                    ),
                    span: *span,
                });
            }
            check_p1_expr_static(
                fn_name,
                receiver,
                var_types,
                allowed_effects,
                ctx,
                diagnostics,
            );
            check_p1_call_args_static(fn_name, args, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Index {
            target,
            index,
            extra_indices,
            ..
        } => {
            check_p1_expr_static(
                fn_name,
                target,
                var_types,
                allowed_effects,
                ctx,
                diagnostics,
            );
            check_p1_expr_static(fn_name, index, var_types, allowed_effects, ctx, diagnostics);
            for extra in extra_indices {
                check_p1_expr_static(fn_name, extra, var_types, allowed_effects, ctx, diagnostics);
            }
        }
        Expr::ListLit { elements, .. } | Expr::SetLit { elements, .. } => {
            for el in elements {
                check_p1_expr_static(fn_name, el, var_types, allowed_effects, ctx, diagnostics);
            }
        }
        Expr::MapLit { entries, .. } => {
            for (k, v) in entries {
                check_p1_expr_static(fn_name, k, var_types, allowed_effects, ctx, diagnostics);
                check_p1_expr_static(fn_name, v, var_types, allowed_effects, ctx, diagnostics);
            }
        }
        Expr::When(w) => {
            check_p1_when_static(fn_name, w, var_types, allowed_effects, ctx, diagnostics);
        }
        Expr::Match(m) => {
            check_p1_match_static(fn_name, m, var_types, allowed_effects, ctx, diagnostics);
        }
    }
}

/// Legacy bloated top-level declaration keywords forbidden by the ADR-072 / ADR-073 P-1 zero-overload surface.
const P1_FORBIDDEN_TOP_LEVEL_KEYWORDS: [&str; 15] = [
    "pub",
    "use",
    "entity",
    "struct",
    "enum",
    "let",
    "var",
    "mut",
    "if",
    "while",
    "async",
    "unsafe",
    "decreases",
    "with_lease",
    "return",
];

/// Returns a deterministic, actionable newcomer Fix-It hint for a retired/legacy keyword.
fn p1_newcomer_fixit_hint(ident: &str) -> &'static str {
    match ident {
        "let" => "Fix-It: replace `let` with `bind`",
        "var" => {
            "Fix-It: replace `var` with `bind` (use `<-`/`+=`/`-=` inside bounded `for` for accumulators)"
        }
        "if" => "Fix-It: replace `if` with `when`",
        "while" => {
            "Fix-It: replace unbounded `while` with bounded `for <cond> by <rank>` or `for x in xs`"
        }
        "return" => {
            "Fix-It: remove `return` and use a tail expression (or `check <cond> else .Variant` for early exit)"
        }
        "pub" => "Fix-It: omit `pub` (declarations are public by default; prefix `_` for private)",
        "use" => "Fix-It: replace `use` with `bind <module.path>`",
        "struct" | "enum" | "entity" => "Fix-It: replace with unified `type` declaration",
        "mut" => "Fix-It: omit `mut` (MVS-2A infers ownership and borrowing automatically)",
        "unsafe" => {
            "Fix-It: remove `unsafe` (Zone A/B forbid unsafe; isolate FFI behind a Zone C `port`)"
        }
        "decreases" => "Fix-It: replace `decreases` with `for <cond> by <rank>`",
        "with_lease" => {
            "Fix-It: replace keyword `with_lease` with library call `std.lease.with_lease`"
        }
        _ => "Fix-It: replace with a P-1 22-keyword surface construct",
    }
}

/// Canonical diagnostic code for Rust/C `println!` / `print` newcomer mistakes.
const ERR_SYN_LEGACY_PRINTLN: &str = "E-SYN-LEGACY-PRINTLN";

/// Maps body-level retired newcomer keywords to their canonical `diagnostics.json` error code.
fn p1_newcomer_body_code(ident: &str) -> Option<&'static str> {
    match ident {
        "let" => Some(ERR_E_SYN_LEGACY_LET),
        "var" => Some(ERR_E_SYN_LEGACY_VAR),
        "if" => Some(ERR_E_SYN_LEGACY_IF),
        "while" => Some(ERR_E_SYN_LEGACY_WHILE),
        "return" => Some(ERR_E_SYN_LEGACY_RETURN),
        _ => None,
    }
}

/// Statically verifies that source code satisfies the P-1 22-keyword zero-overload
/// and zero-target-tax boundary contract locked by ADR-072 / ADR-073 and
/// `Gift68_TargetDerivedSyntaxQuotient.lean`.
///
/// Rules (skipping string literals and `//` line comments, zero `unwrap()` risk):
///
///   Forbids semicolons `;` (`E-SYN-P1-FORBIDDEN-SEMICOLON` / `[E-SYN-FORBIDDEN-SEMICOLON]`);
///
///   Forbids `@` attribute prefixes (`E-SYN-P1-FORBIDDEN-ATTR` / `[E-SYN-NO-AT-ATTR]`);
///
///   Forbids explicit lifetime annotations `'a` (`E-SYN-P1-FORBIDDEN-LIFETIME` / `[E-SYN-UNEXPECTED-TOKEN]` `[E-W2-LIFETIME]`);
///
///   Forbids turbofish `::<T>` (`E-SYN-P1-FORBIDDEN-TURBOFISH` / `[E-SYN-UNEXPECTED-TOKEN]`);
///
///   Forbids target-language async keywords `async`/`await` (`E-SYN-P1-FORBIDDEN-ASYNC-AWAIT` / `[E-SYN-UNEXPECTED-TOKEN]` `[E-W2-ASYNC]`);
///
///   Forbids `/*` block comments (`E-SYN-P1-FORBIDDEN-BLOCK-COMMENT` / `[E-SYN-FORBIDDEN-BLOCK-COMMENT]`);
///
///   Forbids `?.` optional-chaining operator (`E-SYN-P1-FORBIDDEN-OPT-CHAIN` / `[E-SYN-FORBIDDEN-OPT-CHAIN]`);
///
///   Forbids legacy bloated top-level declaration keywords (`E-SYN-P1-FORBIDDEN-LEGACY-DECL` / `[E-SYN-EXPECTED-ITEM]`).
pub fn validate_p1_zero_overload_surface(source: &str) -> Result<(), Vec<String>> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;
    let mut brace_depth: usize = 0;
    let mut at_line_start = true;
    let mut in_string = false;
    let mut in_line_comment = false;
    let mut violations: Vec<String> = Vec::new();

    while i < len {
        let b = bytes[i];

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
                line += 1;
                col = 1;
                at_line_start = true;
            } else if (b & 0xC0) != 0x80 {
                col += 1;
            }
            i += 1;
            continue;
        }

        if in_string {
            if b == b'\\' {
                if bytes.get(i + 1) == Some(&b'\n') {
                    line += 1;
                    col = 1;
                    i += 2;
                } else if bytes.get(i + 1).is_some_and(u8::is_ascii) {
                    col += 2;
                    i += 2;
                } else {
                    col += 1;
                    i += 1;
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                col += 1;
                i += 1;
                continue;
            }
            if b == b'\n' {
                line += 1;
                col = 1;
            } else if (b & 0xC0) != 0x80 {
                col += 1;
            }
            i += 1;
            continue;
        }

        match b {
            b'\n' => {
                line += 1;
                col = 1;
                at_line_start = true;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => {
                col += 1;
                i += 1;
            }
            b'"' => {
                in_string = true;
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                in_line_comment = true;
                col += 2;
                i += 2;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                violations.push(format!(
                    "{ERR_E_SYN_P1_FORBIDDEN_BLOCK_COMMENT}:{line}:{col}: [{ERR_E_SYN_FORBIDDEN_BLOCK_COMMENT}] P-1 boundary forbids `/*` block comments; only `//` line comments are allowed"
                ));
                at_line_start = false;
                col += 2;
                i += 2;
            }
            b';' => {
                violations.push(format!(
                    "{ERR_E_SYN_P1_FORBIDDEN_SEMICOLON}:{line}:{col}: [{ERR_E_SYN_FORBIDDEN_SEMICOLON}] [{ERR_E_SYN_NO_SEMICOLON}] P-1 boundary forbids semicolons `;`; separate statements with deterministic newlines (Fix-It: remove the trailing `;`)"
                ));
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'@' => {
                violations.push(format!(
                    "{ERR_E_SYN_P1_FORBIDDEN_ATTR}:{line}:{col}: [{ERR_E_SYN_NO_AT_ATTR}] P-1 boundary forbids `@` attribute prefixes"
                ));
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'\''
                if bytes
                    .get(i + 1)
                    .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'_') =>
            {
                let start = i;
                let start_col = col;
                let mut end = i + 2;
                while end < len && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                    end += 1;
                }
                if bytes.get(end) != Some(&b'\'') {
                    let lifetime = &source[start..end];
                    violations.push(format!(
                        "{ERR_E_SYN_P1_FORBIDDEN_LIFETIME}:{line}:{start_col}: [{ERR_E_SYN_UNEXPECTED_TOKEN}] [{ERR_E_W2_LIFETIME}] P-1 boundary forbids target-language explicit lifetime annotation `{lifetime}`; borrows and lifetimes are inferred by the compiler"
                    ));
                    col += end - start;
                    i = end;
                } else {
                    col += 1;
                    i += 1;
                }
                at_line_start = false;
            }
            b':' if bytes.get(i + 1) == Some(&b':') && bytes.get(i + 2) == Some(&b'<') => {
                violations.push(format!(
                    "{ERR_E_SYN_P1_FORBIDDEN_TURBOFISH}:{line}:{col}: [{ERR_E_SYN_UNEXPECTED_TOKEN}] P-1 boundary forbids target-language turbofish syntax `::<T>`; use zero-overload type arguments or target inference"
                ));
                at_line_start = false;
                col += 3;
                i += 3;
            }
            b'?' if bytes.get(i + 1) == Some(&b'.') => {
                violations.push(format!(
                    "{ERR_E_SYN_P1_FORBIDDEN_OPT_CHAIN}:{line}:{col}: [{ERR_E_SYN_FORBIDDEN_OPT_CHAIN}] P-1 boundary forbids `?.` optional chaining; use explicit pattern matching or postfix `?`"
                ));
                at_line_start = false;
                col += 2;
                i += 2;
            }
            b'{' => {
                brace_depth = brace_depth.saturating_add(1);
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                at_line_start = false;
                col += 1;
                i += 1;
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let start = i;
                let start_col = col;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                let ident = &source[start..i];
                let is_println_macro = matches!(ident, "println" | "print" | "eprintln")
                    && bytes.get(i) == Some(&b'!');
                let is_bare_print_call =
                    matches!(ident, "println" | "print") && bytes.get(i) == Some(&b'(');
                if is_println_macro {
                    violations.push(format!(
                        "{ERR_SYN_LEGACY_PRINTLN}:{line}:{start_col}: Rust/C macro `{ident}!` is not part of Gift P-1; Fix-It: replace with typed port call `Console.write_line(...)` and declare `! Console`"
                    ));
                    i += 1;
                    col += 1;
                } else if is_bare_print_call && brace_depth > 0 && at_line_start {
                    violations.push(format!(
                        "{ERR_SYN_LEGACY_PRINTLN}:{line}:{start_col}: bare `{ident}(...)` is not part of Gift P-1; Fix-It: replace with typed port call `Console.write_line(...)` and declare `! Console`"
                    ));
                } else if ident == "async" || ident == "await" {
                    violations.push(format!(
                        "{ERR_E_SYN_P1_FORBIDDEN_ASYNC_AWAIT}:{line}:{start_col}: [{ERR_E_SYN_UNEXPECTED_TOKEN}] [{ERR_E_W2_ASYNC}] P-1 boundary forbids target-language async keyword `{ident}`; use explicit effects `! Port`"
                    ));
                } else if brace_depth == 0
                    && at_line_start
                    && P1_FORBIDDEN_TOP_LEVEL_KEYWORDS.contains(&ident)
                {
                    let hint = p1_newcomer_fixit_hint(ident);
                    violations.push(format!(
                        "{ERR_E_SYN_P1_FORBIDDEN_LEGACY_DECL}:{line}:{start_col}: [{ERR_E_SYN_EXPECTED_ITEM}] P-1 22-keyword zero-overload surface forbids legacy top-level keyword `{ident}` ({hint})"
                    ));
                } else if brace_depth > 0 && at_line_start {
                    let next_non_ws = bytes
                        .get(i..)
                        .and_then(|rest| rest.iter().copied().find(|b| !matches!(b, b' ' | b'\t')));
                    if next_non_ws != Some(b':')
                        && let Some(code) = p1_newcomer_body_code(ident)
                    {
                        let hint = p1_newcomer_fixit_hint(ident);
                        violations.push(format!(
                            "{code}:{line}:{start_col}: retired keyword `{ident}` is forbidden in Gift P-1 ({hint})"
                        ));
                    }
                }
                at_line_start = false;
            }
            _ => {
                at_line_start = false;
                if (b & 0xC0) != 0x80 {
                    col += 1;
                }
                i += 1;
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Grammar slot distinguishing expression-start (prefix) tokens from binary (infix) operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrammarPosition {
    /// Prefix expression start (`Primary` position): `|| expr` or `|params| expr`.
    PrefixExprStart,
    /// Infix operator slot following a parsed operand: `lhs || rhs` or `lhs |> rhs`.
    InfixExprOp,
}

/// Disambiguated syntactic role for `|` (`TokenKind::Pipe`) and `||` (`TokenKind::OrOr`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeTokenRole {
    /// Prefix `||` opening a zero-parameter non-capturing lambda (`|| expr`).
    ZeroArgLambdaPrefix,
    /// Prefix `|` opening a parameterized non-capturing lambda (`|params| expr`).
    ParameterizedLambdaPrefix,
    /// Infix `||` logical disjunction (`lhs || rhs`).
    LogicalOrInfix,
    /// Infix `|>` pipeline application (`lhs |> rhs`), orthogonal to infix `||`.
    PipelineInfix,
}

/// Static LL(1) contextual disambiguation table entry for `||`, `|`, and `|>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ll1PipeDisambiguationRule {
    pub position: GrammarPosition,
    pub leading_token: crate::unified_lexer::TokenKind,
    pub second_token: Option<crate::unified_lexer::TokenKind>,
    pub role: PipeTokenRole,
    pub production: &'static str,
}

/// Canonical static LL(1) verification table resolving the `||` zero-arg lambda vs. logical-OR
/// homograph and proving orthogonality with infix `|>`.
pub const LL1_PIPE_DISAMBIGUATION_TABLE: [Ll1PipeDisambiguationRule; 4] = [
    Ll1PipeDisambiguationRule {
        position: GrammarPosition::PrefixExprStart,
        leading_token: crate::unified_lexer::TokenKind::OrOr,
        second_token: None,
        role: PipeTokenRole::ZeroArgLambdaPrefix,
        production: "Primary -> '||' Expr",
    },
    Ll1PipeDisambiguationRule {
        position: GrammarPosition::PrefixExprStart,
        leading_token: crate::unified_lexer::TokenKind::Pipe,
        second_token: None,
        role: PipeTokenRole::ParameterizedLambdaPrefix,
        production: "Primary -> '|' LambdaParamList? '|' Expr",
    },
    Ll1PipeDisambiguationRule {
        position: GrammarPosition::InfixExprOp,
        leading_token: crate::unified_lexer::TokenKind::OrOr,
        second_token: None,
        role: PipeTokenRole::LogicalOrInfix,
        production: "LogicOr -> LogicAnd ('||' LogicAnd)*",
    },
    Ll1PipeDisambiguationRule {
        position: GrammarPosition::InfixExprOp,
        leading_token: crate::unified_lexer::TokenKind::Pipe,
        second_token: Some(crate::unified_lexer::TokenKind::Gt),
        role: PipeTokenRole::PipelineInfix,
        production: "Expr -> LogicOr ('|>' LogicOr)*",
    },
];

/// Resolves the LL(1) contextual role of `||` / `|` / `|>` at a given grammar position.
pub fn resolve_ll1_pipe_role(
    position: GrammarPosition,
    leading_token: crate::unified_lexer::TokenKind,
    second_token: Option<crate::unified_lexer::TokenKind>,
) -> Option<PipeTokenRole> {
    for rule in LL1_PIPE_DISAMBIGUATION_TABLE {
        if rule.position == position && rule.leading_token == leading_token {
            match rule.second_token {
                None => return Some(rule.role),
                Some(req) if second_token == Some(req) => return Some(rule.role),
                Some(_) => {}
            }
        }
    }
    None
}

/// Statically verifies that `LL1_PIPE_DISAMBIGUATION_TABLE` has zero FIRST/FIRST conflicts,
/// covers both prefix lambda forms and infix operators, and keeps infix `||` strictly
/// orthogonal to infix `|>`.
pub fn verify_ll1_pipe_disambiguation_table() -> Result<(), Vec<String>> {
    use crate::unified_lexer::TokenKind;

    let mut violations = Vec::new();
    for (i, lhs) in LL1_PIPE_DISAMBIGUATION_TABLE.iter().enumerate() {
        for rhs in LL1_PIPE_DISAMBIGUATION_TABLE.iter().skip(i + 1) {
            if lhs.position == rhs.position && lhs.leading_token == rhs.leading_token {
                let overlaps = match (lhs.second_token, rhs.second_token) {
                    (None, _) | (_, None) => true,
                    (Some(a), Some(b)) => a == b,
                };
                if overlaps {
                    violations.push(format!(
                        "LL(1) FIRST/FIRST conflict at {:?} on {:?}: `{}` vs `{}`",
                        lhs.position, lhs.leading_token, lhs.production, rhs.production
                    ));
                }
            }
        }
    }

    if resolve_ll1_pipe_role(GrammarPosition::PrefixExprStart, TokenKind::OrOr, None)
        != Some(PipeTokenRole::ZeroArgLambdaPrefix)
    {
        violations.push(
            "missing prefix `||` zero-arg lambda rule in LL1_PIPE_DISAMBIGUATION_TABLE".to_string(),
        );
    }
    if resolve_ll1_pipe_role(GrammarPosition::PrefixExprStart, TokenKind::Pipe, None)
        != Some(PipeTokenRole::ParameterizedLambdaPrefix)
    {
        violations.push(
            "missing prefix `|` parameterized lambda rule in LL1_PIPE_DISAMBIGUATION_TABLE"
                .to_string(),
        );
    }
    if resolve_ll1_pipe_role(GrammarPosition::InfixExprOp, TokenKind::OrOr, None)
        != Some(PipeTokenRole::LogicalOrInfix)
    {
        violations.push(
            "missing infix `||` logical-OR rule in LL1_PIPE_DISAMBIGUATION_TABLE".to_string(),
        );
    }
    if resolve_ll1_pipe_role(
        GrammarPosition::InfixExprOp,
        TokenKind::Pipe,
        Some(TokenKind::Gt),
    ) != Some(PipeTokenRole::PipelineInfix)
    {
        violations.push(
            "missing infix `|>` pipeline rule in LL1_PIPE_DISAMBIGUATION_TABLE".to_string(),
        );
    }
    if resolve_ll1_pipe_role(GrammarPosition::InfixExprOp, TokenKind::Pipe, None).is_some() {
        violations.push(
            "bare infix `|` without `>` must remain rejected to keep `||` and `|>` orthogonal"
                .to_string(),
        );
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}
