// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 **Closures & Higher-Order Function (HOF) Lowering** to Zero-Cost Rust 2024 Iterators.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` only with strictly deterministic `BTreeMap`/`BTreeSet` collections
//!
//!   Capture analysis classifying free outer-scope variables into [`CaptureMode::ByRef`] or
//!   [`CaptureMode::ByValue`]
//!
//!   Strict purity enforcement (`E-EFF-PURE-VIOLATION`) forbidding side effects inside pure
//!   iterator stages
//!
//!   Zero-allocation Rust 2024 iterator chain lowering (`.iter().filter(...).map(...).fold(...)`)

use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostic_catalog_ssot::{ERR_E_EFF_LEASE_ESCAPE, ERR_E_EFF_ROW_MISMATCH};

/// Diagnostic code emitted when a side effect or impure closure appears inside a pure HOF stage.
pub const ERR_HOF_IMPURE_STAGE: &str = "E-EFF-PURE-VIOLATION";

/// Diagnostic code emitted when a pipeline source expression is empty.
pub const ERR_HOF_EMPTY_SOURCE: &str = "E-HOF-EMPTY-SOURCE";

/// Diagnostic code emitted when a closure specification is malformed for its HOF stage.
pub const ERR_HOF_INVALID_CLOSURE: &str = "E-HOF-INVALID-CLOSURE";

/// Diagnostic code emitted when an iterator stage is chained after a terminal reduction/predicate.
pub const ERR_HOF_POST_TERMINAL: &str = "E-HOF-POST-TERMINAL";

/// Diagnostic code emitted when a parameter or binder is not a valid Rust 2024 identifier.
pub const ERR_HOF_INVALID_IDENT: &str = "E-HOF-INVALID-IDENT";

/// Diagnostic code emitted when Gift v1.0 closure surface syntax (`|x: Int| expr`) is invalid.
pub const ERR_CLOSURE_SYNTAX: &str = "E-SYN-CLOSURE-INVALID";

/// How a closure captures a free variable from its enclosing lexical scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CaptureMode {
    /// Immutable borrow of the outer binding (zero-copy read access).
    ByRef,
    /// Ownership transfer (`move`) required by consuming or mutating usage.
    ByValue,
}

/// Lowerable specification of a Gift v1.0 closure (`|x: Int| expr`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClosureSpec {
    /// Ordered `(param_name, gift_type)` pairs (empty type string permits Rust type inference).
    pub params: Vec<(String, String)>,
    /// Body expression text.
    pub body_expr: String,
    /// Deterministic map of captured outer-scope variable names to their capture modes.
    pub captured_vars: BTreeMap<String, CaptureMode>,
    /// Whether the closure is statically verified pure (no effects or mutations).
    pub is_pure: bool,
}

/// Higher-Order Function (HOF) pipeline stage lowered to a Rust 2024 iterator adapter or consumer.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum HofOp {
    /// Element-wise transformation: `.map(|...| ...)`.
    Map(ClosureSpec),
    /// Predicate filtering: `.filter(|...| ...)`.
    Filter(ClosureSpec),
    /// Left fold reduction: `.fold(init, |acc, item| body)`.
    Fold {
        init: String,
        acc: String,
        item: String,
        body: String,
    },
    /// Short-circuiting existential predicate: `.any(|...| ...)`.
    Any(ClosureSpec),
    /// Short-circuiting universal predicate: `.all(|...| ...)`.
    All(ClosureSpec),
    /// Flattening transformation: `.flat_map(|...| ...)`.
    FlatMap(ClosureSpec),
}

/// Minimal expression token used for capture analysis and purity scanning.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprToken {
    Ident(String),
    Dot,
    ColonColon,
    LParen,
    RParen,
    Eq,
    CompoundAssign,
    Semi,
    Other(char),
}

/// Rust 2024 reserved/strict keywords disallowed as parameter or binder identifiers.
const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

/// Returns `true` if `ident` is a valid non-keyword Rust 2024 identifier.
fn is_valid_rust_ident(ident: &str) -> bool {
    if ident.is_empty() || ident == "g\x65n" || RUST_2024_KEYWORDS.contains(&ident) {
        return false;
    }
    let mut chars = ident.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {
            chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        }
        _ => false,
    }
}

/// Tokenizes an expression while skipping comments, string literals, and char literals.
fn tokenize_expr(src: &str) -> Vec<ExprToken> {
    let chars: Vec<(usize, char)> = src.char_indices().collect();
    let len = chars.len();
    let mut i = 0;
    let mut tokens = Vec::new();

    while i < len {
        let (byte_pos, ch) = chars[i];

        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // Line comment: // ...
        if ch == '/' && i + 1 < len && chars[i + 1].1 == '/' {
            i += 2;
            while i < len && chars[i].1 != '\n' {
                i += 1;
            }
            continue;
        }

        // Block comment: /* ... */ (supports nesting)
        if ch == '/' && i + 1 < len && chars[i + 1].1 == '*' {
            i += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if chars[i].1 == '/' && i + 1 < len && chars[i + 1].1 == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i].1 == '*' && i + 1 < len && chars[i + 1].1 == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }

        // String literal: "..."
        if ch == '"' {
            i += 1;
            while i < len {
                let c = chars[i].1;
                if c == '\\' {
                    i += 2;
                } else if c == '"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }

        // Char literal: 'a' or '\n' (avoids consuming Rust lifetimes like 'a)
        if ch == '\'' {
            if i + 3 < len && chars[i + 1].1 == '\\' && chars[i + 3].1 == '\'' {
                i += 4;
                continue;
            }
            if i + 2 < len && chars[i + 1].1 != '\'' && chars[i + 2].1 == '\'' {
                i += 3;
                continue;
            }
        }

        // Identifier
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start_byte = byte_pos;
            i += 1;
            while i < len && (chars[i].1.is_ascii_alphanumeric() || chars[i].1 == '_') {
                i += 1;
            }
            let end_byte = if i < len { chars[i].0 } else { src.len() };
            tokens.push(ExprToken::Ident(src[start_byte..end_byte].to_string()));
            continue;
        }

        // Two-character operators/punctuation
        if i + 1 < len {
            let next = chars[i + 1].1;
            match (ch, next) {
                (':', ':') => {
                    tokens.push(ExprToken::ColonColon);
                    i += 2;
                    continue;
                }
                ('+' | '-' | '*' | '/' | '%' | '&' | '|' | '^', '=') => {
                    tokens.push(ExprToken::CompoundAssign);
                    i += 2;
                    continue;
                }
                ('=' | '!' | '<' | '>', '=') | ('=' | '-', '>') => {
                    tokens.push(ExprToken::Other(ch));
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Single-character tokens
        let tok = match ch {
            '.' => ExprToken::Dot,
            '(' => ExprToken::LParen,
            ')' => ExprToken::RParen,
            '=' => ExprToken::Eq,
            ';' => ExprToken::Semi,
            other => ExprToken::Other(other),
        };
        tokens.push(tok);
        i += 1;
    }

    tokens
}

/// Returns `true` if `method` is a standard consuming method requiring by-value ownership.
fn is_consuming_method(method: &str) -> bool {
    matches!(
        method,
        "into"
            | "into_iter"
            | "into_bytes"
            | "into_string"
            | "into_boxed_slice"
            | "into_inner"
            | "into_vec"
    )
}

/// Analyzes free outer-scope variables referenced by `body_expr`, excluding `params` and
/// locally introduced `let`/`var` bindings, and classifies each capture as [`CaptureMode::ByRef`]
/// or [`CaptureMode::ByValue`].
///
/// Captures are classified as `ByValue` when the outer variable is consumed (e.g., `.into_iter()`,
/// `.into()`, `drop(v)`, `move(v)`), mutably borrowed (`&mut v`), or mutated (`v = ...`, `v += ...`);
/// read-only uses are classified as `ByRef`. If a variable is used both by reference and by value,
/// `ByValue` takes precedence.
pub fn analyze_captures(
    params: &[String],
    body_expr: &str,
    outer_scope: &BTreeSet<String>,
) -> BTreeMap<String, CaptureMode> {
    let mut bound: BTreeSet<String> = params
        .iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();

    let tokens = tokenize_expr(body_expr);
    let mut captures: BTreeMap<String, CaptureMode> = BTreeMap::new();
    let mut pending_local: Option<String> = None;
    let mut idx = 0;

    while idx < tokens.len() {
        match &tokens[idx] {
            ExprToken::Ident(kw) if kw == "let" || kw == "var" => {
                let mut next = idx + 1;
                if next < tokens.len()
                    && let ExprToken::Ident(maybe_mut) = &tokens[next]
                    && maybe_mut == "mut"
                {
                    next += 1;
                }
                if next < tokens.len()
                    && let ExprToken::Ident(local_name) = &tokens[next]
                {
                    pending_local = Some(local_name.clone());
                    idx = next + 1;
                    continue;
                }
                idx += 1;
            }
            ExprToken::Semi => {
                if let Some(local_name) = pending_local.take() {
                    bound.insert(local_name);
                }
                idx += 1;
            }
            ExprToken::Ident(name) => {
                let is_member_or_path =
                    idx > 0 && matches!(tokens[idx - 1], ExprToken::Dot | ExprToken::ColonColon);

                if !is_member_or_path && !bound.contains(name) && outer_scope.contains(name) {
                    let is_consuming_call = idx + 2 < tokens.len()
                        && matches!(tokens[idx + 1], ExprToken::Dot)
                        && matches!(&tokens[idx + 2], ExprToken::Ident(m) if is_consuming_method(m));

                    let is_mutating_assign = idx + 1 < tokens.len()
                        && matches!(tokens[idx + 1], ExprToken::Eq | ExprToken::CompoundAssign);

                    let is_explicit_move_or_drop = idx >= 2
                        && matches!(tokens[idx - 1], ExprToken::LParen)
                        && matches!(&tokens[idx - 2], ExprToken::Ident(f) if f == "drop" || f == "move");

                    let is_mut_borrow = idx >= 2
                        && matches!(&tokens[idx - 1], ExprToken::Ident(m) if m == "mut")
                        && matches!(tokens[idx - 2], ExprToken::Other('&'));

                    let mode = if is_consuming_call
                        || is_mutating_assign
                        || is_explicit_move_or_drop
                        || is_mut_borrow
                    {
                        CaptureMode::ByValue
                    } else {
                        CaptureMode::ByRef
                    };

                    captures
                        .entry(name.clone())
                        .and_modify(|existing| {
                            if mode == CaptureMode::ByValue {
                                *existing = CaptureMode::ByValue;
                            }
                        })
                        .or_insert(mode);
                }
                idx += 1;
            }
            _ => {
                idx += 1;
            }
        }
    }

    captures
}

/// Scans `expr` for forbidden side-effect markers inside pure iterator stages.
fn detect_side_effect(expr: &str) -> Option<&'static str> {
    let tokens = tokenize_expr(expr);
    let mut in_let_header = false;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok {
            ExprToken::Ident(name) => {
                if name == "let" || name == "var" {
                    in_let_header = true;
                    continue;
                }
                if name == "fail" {
                    return Some("`fail` effect");
                }
                if name == "perform" {
                    return Some("`perform` effect");
                }
                if name == "unsafe" {
                    return Some("`unsafe` block");
                }

                // Impure macro calls: println!, print!, eprintln!, eprint!, dbg!, panic!, etc.
                if idx + 1 < tokens.len()
                    && matches!(tokens[idx + 1], ExprToken::Other('!'))
                    && matches!(
                        name.as_str(),
                        "print"
                            | "println"
                            | "eprint"
                            | "eprintln"
                            | "dbg"
                            | "panic"
                            | "todo"
                            | "unimplemented"
                    )
                {
                    return Some("I/O or panic macro");
                }

                // Effectful capability or std I/O access
                let followed_by_member = idx + 1 < tokens.len()
                    && matches!(tokens[idx + 1], ExprToken::Dot | ExprToken::ColonColon);
                if followed_by_member {
                    if matches!(
                        name.as_str(),
                        "io" | "fs" | "net" | "http" | "db" | "clock" | "rand" | "process" | "env"
                    ) {
                        return Some("effectful capability access");
                    }
                    if name == "std"
                        && idx + 2 < tokens.len()
                        && matches!(tokens[idx + 1], ExprToken::ColonColon)
                        && matches!(
                            &tokens[idx + 2],
                            ExprToken::Ident(sub)
                                if matches!(
                                    sub.as_str(),
                                    "io" | "fs" | "net" | "process" | "env" | "sync"
                                )
                        )
                    {
                        return Some("effectful std module");
                    }
                }
            }
            ExprToken::CompoundAssign => {
                return Some("in-place mutation");
            }
            ExprToken::Eq => {
                if in_let_header {
                    in_let_header = false;
                } else {
                    return Some("mutation assignment");
                }
            }
            ExprToken::Semi => {
                in_let_header = false;
            }
            _ => {}
        }
    }

    None
}

/// Splits top-level comma-separated generic type arguments while respecting nested `<...>`.
fn split_top_level_args(args: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth: usize = 0;
    let mut start = 0;

    for (idx, ch) in args.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(args[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = args[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// Maps a Gift v1.0 type spelling (e.g. `Int`, `Bool`, `Vec<Int>`, `&Int`) to idiomatic Rust 2024.
pub fn map_gift_type_to_rust(gift_ty: &str) -> String {
    let ty = gift_ty.trim();
    if ty.is_empty() {
        return String::new();
    }
    if let Some(rest) = ty.strip_prefix("&mut ") {
        return format!("&mut {}", map_gift_type_to_rust(rest));
    }
    if let Some(rest) = ty.strip_prefix('&') {
        return format!("&{}", map_gift_type_to_rust(rest));
    }

    if let (Some(open), Some(close)) = (ty.find('<'), ty.rfind('>'))
        && open < close
    {
        let outer = map_gift_type_to_rust(&ty[..open]);
        let inner_args = split_top_level_args(&ty[open + 1..close])
            .into_iter()
            .map(map_gift_type_to_rust)
            .collect::<Vec<String>>()
            .join(", ");
        return format!("{outer}<{inner_args}>");
    }

    match ty {
        "Int" => "i128".to_string(),
        "Bool" => "bool".to_string(),
        "Str" => "String".to_string(),
        "Unit" => "()".to_string(),
        "U64" => "u64".to_string(),
        "I64" => "i64".to_string(),
        "Usize" => "usize".to_string(),
        other => other.to_string(),
    }
}

/// Formats a closure body, wrapping multi-statement bodies in `{ ... }` if not already braced.
fn format_closure_body(body_expr: &str) -> String {
    let trimmed = body_expr.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return trimmed.to_string();
    }
    let has_semi = tokenize_expr(trimmed)
        .iter()
        .any(|tok| matches!(tok, ExprToken::Semi));
    if has_semi {
        format!("{{ {trimmed} }}")
    } else {
        trimmed.to_string()
    }
}

/// Lowers a [`ClosureSpec`] to an idiomatic Rust 2024 closure expression.
///
/// Emits `move |...| ...` whenever any captured variable requires [`CaptureMode::ByValue`],
/// and borrows zero-copy `|...| ...` otherwise.
pub fn lower_closure_to_rust(spec: &ClosureSpec) -> String {
    let needs_move = spec
        .captured_vars
        .values()
        .any(|mode| *mode == CaptureMode::ByValue);

    let params_str = spec
        .params
        .iter()
        .map(|(name, ty)| {
            let trimmed_name = name.trim();
            let trimmed_ty = ty.trim();
            if trimmed_ty.is_empty() {
                trimmed_name.to_string()
            } else {
                format!("{trimmed_name}: {}", map_gift_type_to_rust(trimmed_ty))
            }
        })
        .collect::<Vec<String>>()
        .join(", ");

    let body = format_closure_body(&spec.body_expr);
    if needs_move {
        format!("move |{params_str}| {body}")
    } else {
        format!("|{params_str}| {body}")
    }
}

/// Parses Gift v1.0 closure surface syntax (`|x: Int| expr`, `|x: Int, y: Int| expr`, `|| expr`)
/// into a [`ClosureSpec`] with automatic capture analysis and purity classification.
pub fn parse_gift_closure(
    src: &str,
    outer_scope: &BTreeSet<String>,
) -> Result<ClosureSpec, String> {
    let trimmed = src.trim();
    if !trimmed.starts_with('|') {
        return Err(format!("{ERR_CLOSURE_SYNTAX}: closure must begin with `|`"));
    }

    let rest = &trimmed[1..];
    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut close_pipe: Option<usize> = None;

    for (idx, ch) in rest.char_indices() {
        match ch {
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '|' if angle_depth == 0 && paren_depth == 0 => {
                close_pipe = Some(idx);
                break;
            }
            _ => {}
        }
    }

    let Some(pipe_idx) = close_pipe else {
        return Err(format!(
            "{ERR_CLOSURE_SYNTAX}: missing closing `|` in closure parameter list"
        ));
    };

    let param_section = rest[..pipe_idx].trim();
    let body_section = rest[pipe_idx + 1..].trim();
    if body_section.is_empty() {
        return Err(format!(
            "{ERR_CLOSURE_SYNTAX}: closure body expression cannot be empty"
        ));
    }

    let mut params = Vec::new();
    let mut param_names = Vec::new();
    if !param_section.is_empty() {
        for raw_param in split_top_level_args(param_section) {
            let (name, ty) = match raw_param.split_once(':') {
                Some((n, t)) => (n.trim(), t.trim()),
                None => (raw_param.trim(), ""),
            };
            if !is_valid_rust_ident(name) {
                return Err(format!(
                    "{ERR_HOF_INVALID_IDENT}: invalid closure parameter `{name}`"
                ));
            }
            param_names.push(name.to_string());
            params.push((name.to_string(), ty.to_string()));
        }
    }

    let captured_vars = analyze_captures(&param_names, body_section, outer_scope);
    let is_pure = detect_side_effect(body_section).is_none();

    Ok(ClosureSpec {
        params,
        body_expr: body_section.to_string(),
        captured_vars,
        is_pure,
    })
}

/// Validates a unary HOF closure (`map`, `filter`, `any`, `all`, `flat_map`) for arity,
/// identifier validity, non-empty body, and strict purity.
fn validate_unary_hof_closure(stage: &str, spec: &ClosureSpec) -> Result<(), String> {
    if !spec.is_pure {
        return Err(format!(
            "{ERR_HOF_IMPURE_STAGE}: side effects are forbidden inside pure `{stage}` stage"
        ));
    }
    if spec.params.len() != 1 {
        return Err(format!(
            "{ERR_HOF_INVALID_CLOSURE}: `{stage}` requires exactly 1 closure parameter, found {}",
            spec.params.len()
        ));
    }
    let param_name = spec.params[0].0.trim();
    if !is_valid_rust_ident(param_name) {
        return Err(format!(
            "{ERR_HOF_INVALID_IDENT}: invalid parameter `{param_name}` in `{stage}`"
        ));
    }
    let body = spec.body_expr.trim();
    if body.is_empty() {
        return Err(format!(
            "{ERR_HOF_INVALID_CLOSURE}: `{stage}` closure body cannot be empty"
        ));
    }
    if let Some(reason) = detect_side_effect(body) {
        return Err(format!(
            "{ERR_HOF_IMPURE_STAGE}: forbidden {reason} detected inside pure `{stage}` stage"
        ));
    }
    Ok(())
}

/// Returns the human-readable stage name for diagnostics.
fn op_stage_name(op: &HofOp) -> &'static str {
    match op {
        HofOp::Map(_) => "map",
        HofOp::Filter(_) => "filter",
        HofOp::Fold { .. } => "fold",
        HofOp::Any(_) => "any",
        HofOp::All(_) => "all",
        HofOp::FlatMap(_) => "flat_map",
    }
}

/// Lowers a sequence of Gift v1.0 Higher-Order Function stages over `source_expr` into a
/// zero-allocation, idiomatic Rust 2024 iterator chain (`.iter().filter(...).map(...).fold(...)`).
///
/// Rejects impure closures, side-effectful expressions inside pure stages, malformed identifiers,
/// empty sources, and operations chained after a terminal consumer (`fold`, `any`, `all`).
pub fn lower_hof_pipeline_to_rust(source_expr: &str, ops: &[HofOp]) -> Result<String, String> {
    let src = source_expr.trim();
    if src.is_empty() {
        return Err(format!(
            "{ERR_HOF_EMPTY_SOURCE}: pipeline source expression cannot be empty"
        ));
    }

    let mut chain = if src.ends_with(".iter()")
        || src.ends_with(".into_iter()")
        || src.ends_with(".copied()")
    {
        src.to_string()
    } else {
        format!("{src}.iter()")
    };

    let mut terminal_stage: Option<&'static str> = None;

    for op in ops {
        if let Some(prev) = terminal_stage {
            return Err(format!(
                "{ERR_HOF_POST_TERMINAL}: cannot chain `{}` after terminal stage `{prev}`",
                op_stage_name(op)
            ));
        }

        match op {
            HofOp::Map(spec) => {
                validate_unary_hof_closure("map", spec)?;
                chain.push_str(&format!(".map({})", lower_closure_to_rust(spec)));
            }
            HofOp::Filter(spec) => {
                validate_unary_hof_closure("filter", spec)?;
                chain.push_str(&format!(".filter({})", lower_closure_to_rust(spec)));
            }
            HofOp::FlatMap(spec) => {
                validate_unary_hof_closure("flat_map", spec)?;
                chain.push_str(&format!(".flat_map({})", lower_closure_to_rust(spec)));
            }
            HofOp::Any(spec) => {
                validate_unary_hof_closure("any", spec)?;
                chain.push_str(&format!(".any({})", lower_closure_to_rust(spec)));
                terminal_stage = Some("any");
            }
            HofOp::All(spec) => {
                validate_unary_hof_closure("all", spec)?;
                chain.push_str(&format!(".all({})", lower_closure_to_rust(spec)));
                terminal_stage = Some("all");
            }
            HofOp::Fold {
                init,
                acc,
                item,
                body,
            } => {
                let init_trimmed = init.trim();
                let acc_trimmed = acc.trim();
                let item_trimmed = item.trim();
                let body_trimmed = body.trim();

                if init_trimmed.is_empty() {
                    return Err(format!(
                        "{ERR_HOF_INVALID_CLOSURE}: `fold` initial value cannot be empty"
                    ));
                }
                if body_trimmed.is_empty() {
                    return Err(format!(
                        "{ERR_HOF_INVALID_CLOSURE}: `fold` body expression cannot be empty"
                    ));
                }
                if !is_valid_rust_ident(acc_trimmed) {
                    return Err(format!(
                        "{ERR_HOF_INVALID_IDENT}: invalid fold accumulator `{acc_trimmed}`"
                    ));
                }
                if !is_valid_rust_ident(item_trimmed) {
                    return Err(format!(
                        "{ERR_HOF_INVALID_IDENT}: invalid fold item `{item_trimmed}`"
                    ));
                }
                if let Some(reason) = detect_side_effect(init_trimmed) {
                    return Err(format!(
                        "{ERR_HOF_IMPURE_STAGE}: forbidden {reason} detected in `fold` init"
                    ));
                }
                if let Some(reason) = detect_side_effect(body_trimmed) {
                    return Err(format!(
                        "{ERR_HOF_IMPURE_STAGE}: forbidden {reason} detected inside pure `fold` stage"
                    ));
                }

                let formatted_body = format_closure_body(body_trimmed);
                chain.push_str(&format!(
                    ".fold({init_trimmed}, |{acc_trimmed}, {item_trimmed}| {formatted_body})"
                ));
                terminal_stage = Some("fold");
            }
        }
    }

    Ok(chain)
}

/// Validates that no lexically scoped `with_lease` handle escapes via a closure.
///
/// Rejects any escaping closure that captures a variable in `scoped_leases`, as well as any
/// closure that captures a scoped lease by value (`CaptureMode::ByValue`), emitting
/// `"E-EFF-LEASE-ESCAPE"`.
pub fn validate_no_lease_escape(
    spec: &ClosureSpec,
    scoped_leases: &BTreeSet<String>,
    closure_escapes_scope: bool,
) -> Result<(), String> {
    if scoped_leases.is_empty() {
        return Ok(());
    }

    let param_names: Vec<String> = spec.params.iter().map(|(name, _)| name.clone()).collect();
    let analyzed = analyze_captures(&param_names, &spec.body_expr, scoped_leases);

    for lease in scoped_leases {
        let mode = match (spec.captured_vars.get(lease), analyzed.get(lease)) {
            (Some(CaptureMode::ByValue), _) | (_, Some(CaptureMode::ByValue)) => {
                Some(CaptureMode::ByValue)
            }
            (Some(CaptureMode::ByRef), _) | (_, Some(CaptureMode::ByRef)) => {
                Some(CaptureMode::ByRef)
            }
            (None, None) => None,
        };

        match mode {
            Some(CaptureMode::ByValue) => {
                return Err(format!(
                    "{}: scoped lease `{lease}` cannot be moved by value into closure",
                    ERR_E_EFF_LEASE_ESCAPE
                ));
            }
            Some(CaptureMode::ByRef) if closure_escapes_scope => {
                return Err(format!(
                    "{}: scoped lease `{lease}` cannot escape lexical `with_lease` region via escaping closure",
                    ERR_E_EFF_LEASE_ESCAPE
                ));
            }
            _ => {}
        }
    }

    Ok(())
}

/// Deterministic effect row representation for closure and HOF signature unification.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EffectRow {
    /// Closed set of concrete effect names (e.g. `"Audit"`, `"Clock"`, `"Db"`).
    pub effects: BTreeSet<String>,
    /// Optional row-polymorphism tail variable (e.g. `Some("e")`); `None` denotes a closed row.
    pub row_var: Option<String>,
}

/// Unifies a callee/closure effect row against the caller's permitted effect row.
///
/// Every concrete effect required by `callee_required` must be permitted by `caller_allowed`
/// (or absorbed by an open `caller_allowed.row_var`). Open row tail variables must match or
/// unify with an open caller row; otherwise emits `"E-EFF-ROW-MISMATCH"`.
pub fn unify_effect_rows(
    caller_allowed: &EffectRow,
    callee_required: &EffectRow,
) -> Result<EffectRow, String> {
    let missing: Vec<&str> = callee_required
        .effects
        .iter()
        .filter(|eff| !caller_allowed.effects.contains(*eff))
        .map(String::as_str)
        .collect();

    if !missing.is_empty() && caller_allowed.row_var.is_none() {
        return Err(format!(
            "{}: callee requires unhandled effects [{}] not permitted by closed caller effect row",
            ERR_E_EFF_ROW_MISMATCH,
            missing.join(", ")
        ));
    }

    if let Some(callee_var) = &callee_required.row_var {
        match &caller_allowed.row_var {
            None => {
                return Err(format!(
                    "{}: open callee effect row variable `{callee_var}` cannot unify with closed caller effect row",
                    ERR_E_EFF_ROW_MISMATCH
                ));
            }
            Some(caller_var) if caller_var != callee_var => {
                return Err(format!(
                    "{}: effect row tail mismatch between caller `{caller_var}` and callee `{callee_var}`",
                    ERR_E_EFF_ROW_MISMATCH
                ));
            }
            Some(_) => {}
        }
    }

    let mut unified_effects = caller_allowed.effects.clone();
    unified_effects.extend(callee_required.effects.iter().cloned());
    Ok(EffectRow {
        effects: unified_effects,
        row_var: caller_allowed.row_var.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| (*s).to_string()).collect()
    }

    fn pure_closure(param: &str, ty: &str, body: &str) -> ClosureSpec {
        ClosureSpec {
            params: vec![(param.to_string(), ty.to_string())],
            body_expr: body.to_string(),
            captured_vars: BTreeMap::new(),
            is_pure: true,
        }
    }

    #[test]
    fn capture_analysis_detects_by_ref_and_ignores_params_and_unused() {
        let params = vec!["x".to_string()];
        let outer = scope(&["x", "scale", "offset", "unused"]);
        let captures = analyze_captures(&params, "x * scale + offset", &outer);

        let mut expected = BTreeMap::new();
        expected.insert("offset".to_string(), CaptureMode::ByRef);
        expected.insert("scale".to_string(), CaptureMode::ByRef);
        assert_eq!(captures, expected);
    }

    #[test]
    fn capture_analysis_ignores_fields_paths_strings_and_comments() {
        let params = vec!["item".to_string()];
        let outer = scope(&["amount", "tag", "secret", "note", "rate"]);
        let body = r#"
            // note should not be captured
            /* secret should not be captured */
            item.amount * rate + Currency::tag("secret")
        "#;
        let captures = analyze_captures(&params, body, &outer);

        let mut expected = BTreeMap::new();
        expected.insert("rate".to_string(), CaptureMode::ByRef);
        assert_eq!(captures, expected);
    }

    #[test]
    fn capture_analysis_handles_local_let_shadowing() {
        let params = vec!["x".to_string()];
        let outer = scope(&["k", "m"]);
        let captures = analyze_captures(&params, "let k = k + x; let m = 10; k + m", &outer);

        let mut expected = BTreeMap::new();
        expected.insert("k".to_string(), CaptureMode::ByRef);
        assert_eq!(captures, expected);
    }

    #[test]
    fn capture_analysis_classifies_by_value_and_promotes_over_by_ref() {
        let params = vec!["x".to_string()];
        let outer = scope(&["buf", "owned", "counter", "readonly"]);
        let body = "readonly + buf.len() + buf.into_iter().count() + drop(owned); counter += x";
        let captures = analyze_captures(&params, body, &outer);

        assert_eq!(captures.get("readonly"), Some(&CaptureMode::ByRef));
        assert_eq!(captures.get("buf"), Some(&CaptureMode::ByValue));
        assert_eq!(captures.get("owned"), Some(&CaptureMode::ByValue));
        assert_eq!(captures.get("counter"), Some(&CaptureMode::ByValue));
    }

    #[test]
    fn lower_closure_emits_typed_borrow_and_move_closures() {
        let mut ref_caps = BTreeMap::new();
        ref_caps.insert("tax".to_string(), CaptureMode::ByRef);
        let ref_spec = ClosureSpec {
            params: vec![("x".to_string(), "Int".to_string())],
            body_expr: "x + tax".to_string(),
            captured_vars: ref_caps,
            is_pure: true,
        };
        assert_eq!(lower_closure_to_rust(&ref_spec), "|x: i128| x + tax");

        let mut val_caps = BTreeMap::new();
        val_caps.insert("prefix".to_string(), CaptureMode::ByValue);
        let val_spec = ClosureSpec {
            params: vec![
                ("xs".to_string(), "Vec<Int>".to_string()),
                ("ok".to_string(), "Bool".to_string()),
            ],
            body_expr: "let n = xs.len(); if ok { prefix.into_bytes().len() + n } else { 0 }"
                .to_string(),
            captured_vars: val_caps,
            is_pure: true,
        };
        assert_eq!(
            lower_closure_to_rust(&val_spec),
            "move |xs: Vec<i128>, ok: bool| { let n = xs.len(); if ok { prefix.into_bytes().len() + n } else { 0 } }"
        );
    }

    #[test]
    fn lower_hof_pipeline_filter_map_fold_zero_alloc_chain() {
        let ops = vec![
            HofOp::Filter(pure_closure("x", "&&Int", "**x > 0")),
            HofOp::Map(pure_closure("x", "&Int", "*x * 2")),
            HofOp::Fold {
                init: "0i128".to_string(),
                acc: "acc".to_string(),
                item: "v".to_string(),
                body: "acc + v".to_string(),
            },
        ];

        let lowered = lower_hof_pipeline_to_rust("entries", &ops).expect("pipeline should lower");
        assert_eq!(
            lowered,
            "entries.iter().filter(|x: &&i128| **x > 0).map(|x: &i128| *x * 2).fold(0i128, |acc, v| acc + v)"
        );
    }

    #[test]
    fn lower_hof_pipeline_flat_map_any_and_all() {
        let any_ops = vec![
            HofOp::FlatMap(pure_closure("row", "", "row.iter()")),
            HofOp::Any(pure_closure("v", "", "*v == 42")),
        ];
        let lowered_any =
            lower_hof_pipeline_to_rust("matrix", &any_ops).expect("flat_map+any should lower");
        assert_eq!(
            lowered_any,
            "matrix.iter().flat_map(|row| row.iter()).any(|v| *v == 42)"
        );

        let all_ops = vec![HofOp::All(pure_closure("x", "&Int", "*x >= 0"))];
        let lowered_all = lower_hof_pipeline_to_rust("balances.iter()", &all_ops)
            .expect("all on existing iter should lower without double .iter()");
        assert_eq!(lowered_all, "balances.iter().all(|x: &i128| *x >= 0)");
    }

    #[test]
    fn lower_hof_pipeline_forbids_impure_flag_and_hidden_side_effects() {
        let impure_spec = ClosureSpec {
            params: vec![("x".to_string(), "Int".to_string())],
            body_expr: "x + 1".to_string(),
            captured_vars: BTreeMap::new(),
            is_pure: false,
        };
        let err = lower_hof_pipeline_to_rust("xs", &[HofOp::Map(impure_spec)])
            .expect_err("impure closure flag must be rejected");
        assert!(err.starts_with(ERR_HOF_IMPURE_STAGE));

        let macro_side_effect = pure_closure("x", "Int", "println!(\"{}\", x); x");
        let err2 = lower_hof_pipeline_to_rust("xs", &[HofOp::Map(macro_side_effect)])
            .expect_err("println! side effect must be rejected");
        assert!(err2.starts_with(ERR_HOF_IMPURE_STAGE));

        let db_side_effect = pure_closure("x", "Int", "db.write(x)");
        let err3 = lower_hof_pipeline_to_rust("xs", &[HofOp::Filter(db_side_effect)])
            .expect_err("db capability call must be rejected");
        assert!(err3.starts_with(ERR_HOF_IMPURE_STAGE));

        let fold_mutation = HofOp::Fold {
            init: "0".to_string(),
            acc: "acc".to_string(),
            item: "x".to_string(),
            body: "fail \"boom\"".to_string(),
        };
        let err4 = lower_hof_pipeline_to_rust("xs", &[fold_mutation])
            .expect_err("fail inside fold must be rejected");
        assert!(err4.starts_with(ERR_HOF_IMPURE_STAGE));
    }

    #[test]
    fn lower_hof_pipeline_rejects_post_terminal_and_invalid_inputs() {
        let ops = vec![
            HofOp::Any(pure_closure("x", "", "*x > 0")),
            HofOp::Map(pure_closure("x", "", "x")),
        ];
        let err = lower_hof_pipeline_to_rust("xs", &ops)
            .expect_err("stage after terminal `any` must fail");
        assert!(err.starts_with(ERR_HOF_POST_TERMINAL));

        let empty_src = lower_hof_pipeline_to_rust("   ", &[]).expect_err("empty source must fail");
        assert!(empty_src.starts_with(ERR_HOF_EMPTY_SOURCE));

        let bad_arity = ClosureSpec {
            params: vec![
                ("a".to_string(), "Int".to_string()),
                ("b".to_string(), "Int".to_string()),
            ],
            body_expr: "a + b".to_string(),
            captured_vars: BTreeMap::new(),
            is_pure: true,
        };
        let err_arity = lower_hof_pipeline_to_rust("xs", &[HofOp::Map(bad_arity)])
            .expect_err("binary closure in map must fail");
        assert!(err_arity.starts_with(ERR_HOF_INVALID_CLOSURE));

        let bad_ident = HofOp::Fold {
            init: "0".to_string(),
            acc: "match".to_string(),
            item: "x".to_string(),
            body: "x".to_string(),
        };
        let err_ident = lower_hof_pipeline_to_rust("xs", &[bad_ident])
            .expect_err("keyword accumulator must fail");
        assert!(err_ident.starts_with(ERR_HOF_INVALID_IDENT));
    }

    #[test]
    fn parse_gift_closure_end_to_end() {
        let outer = scope(&["factor", "bias"]);
        let spec = parse_gift_closure("|x: Int| x * factor + bias", &outer)
            .expect("valid Gift closure should parse");
        assert!(spec.is_pure);
        assert_eq!(spec.params, vec![("x".to_string(), "Int".to_string())]);
        assert_eq!(spec.captured_vars.get("factor"), Some(&CaptureMode::ByRef));
        assert_eq!(spec.captured_vars.get("bias"), Some(&CaptureMode::ByRef));
        assert_eq!(lower_closure_to_rust(&spec), "|x: i128| x * factor + bias");

        let zero_param = parse_gift_closure("|| 42", &outer).expect("nullary closure should parse");
        assert_eq!(lower_closure_to_rust(&zero_param), "|| 42");

        let bad = parse_gift_closure("x + 1", &outer).expect_err("missing pipes must fail");
        assert!(bad.starts_with(ERR_CLOSURE_SYNTAX));
    }

    #[test]
    fn validate_no_lease_escape_rejects_escaping_and_moved_leases() {
        let leases = scope(&["db_lease"]);

        // Escaping closure borrowing a scoped lease -> E-EFF-LEASE-ESCAPE
        let escaping_ref =
            parse_gift_closure("|x: Int| db_lease.read(x)", &leases).expect("should parse");
        let err_escape = validate_no_lease_escape(&escaping_ref, &leases, true)
            .expect_err("escaping closure capturing lease must be rejected");
        assert!(err_escape.starts_with(ERR_E_EFF_LEASE_ESCAPE));

        // Non-escaping closure moving a scoped lease by value -> E-EFF-LEASE-ESCAPE
        let moved_lease =
            parse_gift_closure("|x: Int| drop(db_lease); x", &leases).expect("should parse");
        let err_move = validate_no_lease_escape(&moved_lease, &leases, false)
            .expect_err("moving lease by value must be rejected");
        assert!(err_move.starts_with(ERR_E_EFF_LEASE_ESCAPE));

        // Non-escaping lexical closure borrowing lease by ref -> Ok
        validate_no_lease_escape(&escaping_ref, &leases, false)
            .expect("non-escaping by-ref borrow of lease should pass");

        // Escaping closure that does not capture any lease -> Ok
        let clean_escaping = pure_closure("x", "Int", "x + 1");
        validate_no_lease_escape(&clean_escaping, &leases, true)
            .expect("escaping closure without lease capture should pass");
    }

    #[test]
    fn unify_effect_rows_rejects_mismatches_and_accepts_valid_rows() {
        let closed_audit = EffectRow {
            effects: scope(&["Audit"]),
            row_var: None,
        };
        let requires_db = EffectRow {
            effects: scope(&["Audit", "Db"]),
            row_var: None,
        };
        let err_missing = unify_effect_rows(&closed_audit, &requires_db)
            .expect_err("unhandled Db effect in closed caller row must fail");
        assert!(err_missing.starts_with(ERR_E_EFF_ROW_MISMATCH));

        let open_callee = EffectRow {
            effects: scope(&["Audit"]),
            row_var: Some("e".to_string()),
        };
        let err_open = unify_effect_rows(&closed_audit, &open_callee)
            .expect_err("open callee row in closed caller row must fail");
        assert!(err_open.starts_with(ERR_E_EFF_ROW_MISMATCH));

        let open_caller_other = EffectRow {
            effects: scope(&["Audit"]),
            row_var: Some("r".to_string()),
        };
        let err_tail = unify_effect_rows(&open_caller_other, &open_callee)
            .expect_err("mismatched row tail variables must fail");
        assert!(err_tail.starts_with(ERR_E_EFF_ROW_MISMATCH));

        // Clean subset unification (closed caller permits superset)
        let closed_superset = EffectRow {
            effects: scope(&["Audit", "Clock", "Db"]),
            row_var: None,
        };
        let unified_closed = unify_effect_rows(&closed_superset, &requires_db)
            .expect("subset effects must unify cleanly");
        assert_eq!(unified_closed.effects, scope(&["Audit", "Clock", "Db"]));
        assert_eq!(unified_closed.row_var, None);

        // Clean polymorphic open caller absorbing concrete callee effect
        let open_caller = EffectRow {
            effects: scope(&["Audit"]),
            row_var: Some("e".to_string()),
        };
        let unified_open = unify_effect_rows(&open_caller, &requires_db)
            .expect("open caller row must absorb concrete callee effects");
        assert_eq!(unified_open.effects, scope(&["Audit", "Db"]));
        assert_eq!(unified_open.row_var.as_deref(), Some("e"));
    }
}
