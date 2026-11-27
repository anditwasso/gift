// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! P-1 Stage 3 Static Semantics & EB-2 Three-Zone Type/Effect Checker (`p1_thir_pass`).
//!
//! Extracted from `spine_stage3_thir.rs` so the P-1 strongly-typed IR checking
//! pipeline and `EB-2` three-zone classification live in a dedicated submodule,
//! re-exported verbatim by `spine_stage3_thir`.

use std::collections::{BTreeMap, BTreeSet};

use crate::{BinOp, Block, Expr, Program, Span, Stmt, Type};

// ============================================================================
// P-1 Stage 3 Static Semantics & EB-2 Three-Zone Type/Effect Checker
// ============================================================================

/// Summary of P-1 Stage 3 static semantic verification and `EB-2` three-zone
/// classification (`ZoneACoreM0` / `ZoneBDistM2` / `ZoneCAppHost`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1ThirCheckSummary {
    pub zone: crate::v27_unified_direct_lower::Eb2ExecutionZone,
    pub loop_control_valid: bool,
    pub decide_holes: usize,
    pub effect_ports: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum P1TokKind {
    Ident(String),
    IntLit(i128),
    SuffixedNum(Option<i128>, String),
    LBrace,
    RBrace,
    LParen,
    RParen,
    Dot,
    Comma,
    Colon,
    DoubleColon,
    Eq,
    Plus,
    Minus,
    Slash,
    CmpOp,
    Star,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct P1Tok {
    kind: P1TokKind,
    line: usize,
    col: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum P1ScopeKind {
    ForLoop,
    FnBoundary,
    PortDecl,
    Block,
}

fn parse_int_digits(raw: &str) -> Option<i128> {
    if raw.as_bytes().contains(&b'_') {
        let mut cleaned = String::with_capacity(raw.len());
        for &ch in raw.as_bytes() {
            if ch != b'_' {
                cleaned.push(ch as char);
            }
        }
        cleaned.parse::<i128>().ok()
    } else {
        raw.parse::<i128>().ok()
    }
}

fn tokenize_p1_source(source: &str) -> Vec<P1Tok> {
    let mut tokens = Vec::with_capacity(source.len() / 4 + 1);
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;

    while i < len {
        let b = bytes[i];

        if b == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            col += 1;
            continue;
        }

        // Line comment `// ...`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            col += 2;
            while i < len && bytes[i] != b'\n' {
                let step = source[i..].chars().next().map_or(1, char::len_utf8);
                i += step;
                col += 1;
            }
            continue;
        }

        // Block comment `/* ... */` (supports nesting, zero-panic if unterminated)
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            col += 2;
            while i < len && depth > 0 {
                if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                    col += 2;
                } else {
                    let step = source[i..].chars().next().map_or(1, char::len_utf8);
                    i += step;
                    col += 1;
                }
            }
            continue;
        }

        // Double-quoted string literal
        if b == b'"' {
            let start_line = line;
            let start_col = col;
            i += 1;
            col += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i += 1;
                    col += 1;
                    if i < len {
                        if bytes[i] == b'\n' {
                            i += 1;
                            line += 1;
                            col = 1;
                        } else {
                            let step = source[i..].chars().next().map_or(1, char::len_utf8);
                            i += step;
                            col += 1;
                        }
                    }
                } else if bytes[i] == b'"' {
                    i += 1;
                    col += 1;
                    break;
                } else if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    let step = source[i..].chars().next().map_or(1, char::len_utf8);
                    i += step;
                    col += 1;
                }
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Other,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Single-quoted char literal
        if b == b'\'' {
            let start_line = line;
            let start_col = col;
            i += 1;
            col += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i += 1;
                    col += 1;
                    if i < len && bytes[i] != b'\n' {
                        let step = source[i..].chars().next().map_or(1, char::len_utf8);
                        i += step;
                        col += 1;
                    }
                } else if bytes[i] == b'\'' {
                    i += 1;
                    col += 1;
                    break;
                } else if bytes[i] == b'\n' {
                    break;
                } else {
                    let step = source[i..].chars().next().map_or(1, char::len_utf8);
                    i += step;
                    col += 1;
                }
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Other,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Numeric literal (including bare integers and decimal/SI/unit suffixes such as `12.50d`, `500ms`, `0USD`)
        if b.is_ascii_digit() {
            let start = i;
            let start_line = line;
            let start_col = col;
            let mut has_dot = false;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            let digits_end = i;
            if i < len
                && bytes[i] == b'.'
                && i + 1 < len
                && bytes[i + 1].is_ascii_digit()
            {
                has_dot = true;
                i += 1;
                col += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
            }
            let suffix_start = i;
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
                col += 1;
            }
            let suffix = &source[suffix_start..i];
            let kind = if !has_dot && suffix.is_empty() {
                match parse_int_digits(&source[start..digits_end]) {
                    Some(v) => P1TokKind::IntLit(v),
                    None => P1TokKind::Other,
                }
            } else if !suffix.is_empty() {
                let int_val = if !has_dot {
                    parse_int_digits(&source[start..digits_end])
                } else {
                    None
                };
                P1TokKind::SuffixedNum(int_val, suffix.to_string())
            } else {
                P1TokKind::Other
            };
            tokens.push(P1Tok {
                kind,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Identifier or keyword
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            let start_line = line;
            let start_col = col;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Ident(source[start..i].to_string()),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        let start_line = line;
        let start_col = col;
        if b == b':' && i + 1 < len && bytes[i + 1] == b':' {
            i += 2;
            col += 2;
            tokens.push(P1Tok {
                kind: P1TokKind::DoubleColon,
                line: start_line,
                col: start_col,
            });
            continue;
        }
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'>' {
            i += 2;
            col += 2;
            tokens.push(P1Tok {
                kind: P1TokKind::Other,
                line: start_line,
                col: start_col,
            });
            continue;
        }
        if (b == b'=' || b == b'!' || b == b'<' || b == b'>')
            && i + 1 < len
            && bytes[i + 1] == b'='
        {
            i += 2;
            col += 2;
            tokens.push(P1Tok {
                kind: P1TokKind::CmpOp,
                line: start_line,
                col: start_col,
            });
            continue;
        }

        let kind = match b {
            b'{' => P1TokKind::LBrace,
            b'}' => P1TokKind::RBrace,
            b'(' => P1TokKind::LParen,
            b')' => P1TokKind::RParen,
            b'.' => P1TokKind::Dot,
            b',' => P1TokKind::Comma,
            b':' => P1TokKind::Colon,
            b'=' => P1TokKind::Eq,
            b'+' => P1TokKind::Plus,
            b'-' => P1TokKind::Minus,
            b'/' => P1TokKind::Slash,
            b'<' | b'>' => P1TokKind::CmpOp,
            b'*' => P1TokKind::Star,
            _ => P1TokKind::Other,
        };
        let step = source[i..].chars().next().map_or(1, char::len_utf8);
        i += step;
        col += 1;
        tokens.push(P1Tok {
            kind,
            line: start_line,
            col: start_col,
        });
    }

    tokens
}

fn is_inside_for_loop(scopes: &[P1ScopeKind]) -> bool {
    for scope in scopes.iter().rev() {
        match scope {
            P1ScopeKind::ForLoop => return true,
            P1ScopeKind::FnBoundary | P1ScopeKind::PortDecl => return false,
            P1ScopeKind::Block => {}
        }
    }
    false
}

fn is_inside_port_decl(scopes: &[P1ScopeKind]) -> bool {
    scopes.iter().rev().any(|s| *s == P1ScopeKind::PortDecl)
}

/// Matches explicit `ffi` / `host` word segments across snake_case, kebab-case,
/// path separators, and CamelCase/PascalCase boundaries (e.g. `HostFfi`, `CFfi`,
/// `FFIAdapter`, `ffi_bridge`, `bridge_ffi`, `host_exec`, `app_host`), without
/// false-positive substring matches on identifiers such as `TrafficStats` or `GhostLedger`.
fn is_host_ffi_port_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if !bytes[i].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < len && bytes[i].is_ascii_alphanumeric() {
            let prev = bytes[i - 1];
            let curr = bytes[i];
            let next_is_lower = i + 1 < len && bytes[i + 1].is_ascii_lowercase();
            if curr.is_ascii_uppercase()
                && (prev.is_ascii_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_ascii_uppercase() && next_is_lower))
            {
                break;
            }
            i += 1;
        }
        let seg = &name[start..i];
        if seg.eq_ignore_ascii_case("ffi") || seg.eq_ignore_ascii_case("host") {
            return true;
        }
    }
    false
}

fn is_zone_b_dynamic_heap_ident(name: &str) -> bool {
    matches!(
        name,
        "Vec"
            | "List"
            | "Map"
            | "Set"
            | "BTreeMap"
            | "BTreeSet"
            | "String"
            | "Box"
            | "Arc"
            | "Rc"
            | "Heap"
            | "Channel"
            | "Queue"
            | "Stream"
            | "Pool"
            | "Saga"
            | "Workflow"
            | "Task"
            | "Spawn"
            | "Future"
            | "dist_m2"
            | "zone_b"
            | "ZoneB"
    )
}

fn is_unmediated_ffi_or_host_call(name: &str, next: Option<&P1Tok>) -> bool {
    let has_call_or_path_next = matches!(
        next.map(|t| &t.kind),
        Some(P1TokKind::LParen | P1TokKind::Dot | P1TokKind::DoubleColon)
    );
    if !has_call_or_path_next {
        return false;
    }
    matches!(
        name,
        "ffi" | "host" | "host_ffi" | "raw_ffi" | "c_ffi" | "syscall"
    ) || name.starts_with("ffi_")
        || name.starts_with("host_")
        || name.starts_with("c_ffi_")
}

struct P1ProgramScanState {
    effect_ports_set: BTreeSet<String>,
    has_port_decl: bool,
    has_dynamic_heap: bool,
    uses_host_ffi: bool,
    explicit_zone_a: bool,
    ast_decide_holes: usize,
    raw_ffi_sites: Vec<(usize, usize, String)>,
    diagnostics: Vec<String>,
}

fn is_unmediated_ffi_ident(name: &str) -> bool {
    matches!(
        name,
        "ffi" | "host" | "host_ffi" | "raw_ffi" | "c_ffi" | "syscall"
    ) || name.starts_with("ffi_")
        || name.starts_with("host_")
        || name.starts_with("c_ffi_")
}

fn inspect_p1_ir_ident(name: &str, state: &mut P1ProgramScanState) {
    if is_zone_b_dynamic_heap_ident(name) {
        state.has_dynamic_heap = true;
    }
    if matches!(
        name,
        "Untrusted" | "app_host" | "zone_c" | "ZoneC" | "HostAdapter" | "HostFfi"
    ) || is_host_ffi_port_name(name)
    {
        state.uses_host_ffi = true;
    }
    if matches!(name, "core_m0" | "zone_a" | "ZoneA") {
        state.explicit_zone_a = true;
    }
}

fn inspect_p1_ir_type(ty: &Type, state: &mut P1ProgramScanState) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            inspect_p1_ir_ident(name, state);
        }
        Type::Generic { name, args } => {
            inspect_p1_ir_ident(name, state);
            for arg in args {
                inspect_p1_ir_type(arg, state);
            }
        }
    }
}

fn inspect_p1_ir_block(
    block: &Block,
    fn_name: &str,
    fn_effects: &BTreeSet<String>,
    declared_effects: &BTreeSet<&str>,
    state: &mut P1ProgramScanState,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                ty, value, span, ..
            }
            | Stmt::Var {
                ty, value, span, ..
            } => {
                if let Some(ann) = ty {
                    inspect_p1_ir_type(ann, state);
                }
                inspect_p1_ir_expr(value, *span, fn_name, fn_effects, declared_effects, state);
            }
            Stmt::Assign { value, span, .. } | Stmt::Return { value, span } => {
                inspect_p1_ir_expr(value, *span, fn_name, fn_effects, declared_effects, state);
            }
            Stmt::For {
                start,
                end,
                body,
                span,
                ..
            } => {
                inspect_p1_ir_expr(start, *span, fn_name, fn_effects, declared_effects, state);
                inspect_p1_ir_expr(end, *span, fn_name, fn_effects, declared_effects, state);
                inspect_p1_ir_block(body, fn_name, fn_effects, declared_effects, state);
            }
            Stmt::Expr { expr, span } => {
                inspect_p1_ir_expr(expr, *span, fn_name, fn_effects, declared_effects, state);
            }
        }
    }
    if let Some(tail) = &block.tail {
        inspect_p1_ir_expr(tail, block.span, fn_name, fn_effects, declared_effects, state);
    }
}

fn inspect_p1_ir_expr(
    expr: &Expr,
    span: Span,
    fn_name: &str,
    fn_effects: &BTreeSet<String>,
    declared_effects: &BTreeSet<&str>,
    state: &mut P1ProgramScanState,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_) => {}
        Expr::Var(name) => {
            if name == "decide" {
                state.ast_decide_holes += 1;
            }
            inspect_p1_ir_ident(name, state);
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            inspect_p1_ir_expr(inner, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            inspect_p1_ir_expr(lhs, span, fn_name, fn_effects, declared_effects, state);
            inspect_p1_ir_expr(rhs, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            inspect_p1_ir_expr(cond, span, fn_name, fn_effects, declared_effects, state);
            inspect_p1_ir_expr(then_expr, span, fn_name, fn_effects, declared_effects, state);
            inspect_p1_ir_expr(else_expr, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::Call { name, args } => {
            if name == "decide" {
                state.ast_decide_holes += 1;
            }
            inspect_p1_ir_ident(name, state);
            if is_unmediated_ffi_ident(name) {
                state.uses_host_ffi = true;
                state.raw_ffi_sites.push((
                    span.line.max(1),
                    span.col.max(1),
                    format!("unmediated host/FFI call `{name}` in `{fn_name}`"),
                ));
            }
            for arg in args {
                inspect_p1_ir_expr(arg, span, fn_name, fn_effects, declared_effects, state);
            }
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            state.effect_ports_set.insert(effect_name.clone());
            if is_host_ffi_port_name(effect_name) {
                state.uses_host_ffi = true;
            } else {
                state.has_dynamic_heap = true;
            }
            if !fn_effects.contains(effect_name)
                && (declared_effects.contains(effect_name.as_str())
                    || effect_name
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase()))
            {
                state.diagnostics.push(format!(
                    "[E-EFF-UNDECLARED] line {}, col {}: function `{fn_name}` performs `{effect_name}.{op}` without declaring effect `{effect_name}`",
                    span.line.max(1),
                    span.col.max(1)
                ));
            }
            for arg in args {
                inspect_p1_ir_expr(arg, span, fn_name, fn_effects, declared_effects, state);
            }
        }
        Expr::RecordLit { type_name, fields } => {
            inspect_p1_ir_ident(type_name, state);
            for (_, val) in fields {
                inspect_p1_ir_expr(val, span, fn_name, fn_effects, declared_effects, state);
            }
        }
        Expr::FieldAccess { target, .. } => {
            inspect_p1_ir_expr(target, span, fn_name, fn_effects, declared_effects, state);
        }
        Expr::EnumVariant { enum_name, .. } => {
            inspect_p1_ir_ident(enum_name, state);
        }
        Expr::Match { scrutinee, arms } => {
            inspect_p1_ir_expr(scrutinee, span, fn_name, fn_effects, declared_effects, state);
            for arm in arms {
                inspect_p1_ir_expr(
                    &arm.body,
                    arm.span,
                    fn_name,
                    fn_effects,
                    declared_effects,
                    state,
                );
            }
        }
        Expr::Block(block) => {
            inspect_p1_ir_block(block, fn_name, fn_effects, declared_effects, state);
        }
    }
}


/// Contextual Zero-Identity Unit Inference rule:
/// when the expected type is any declared linear unit dimension `unit T`
/// (e.g., `USD`, `Meter`, `Second`), a bare integer literal `0` is uniquely
/// unambiguous as the additive zero identity and is inferred as `0T`.
/// Any non-zero bare integer literal (e.g., `5`, `-1`, `10`) is strictly
/// rejected to preserve dimensional soundness.
pub fn is_unit_zero_identity_compatible(expected_unit: &str, literal: i128) -> bool {
    !expected_unit.trim().is_empty() && literal == 0
}

fn collect_declared_unit_dimensions(
    program: &Program,
    tokens: &[P1Tok],
    source: &str,
) -> BTreeSet<String> {
    let mut units = BTreeSet::new();

    for (idx, tok) in tokens.iter().enumerate() {
        let prev_is_dot = idx > 0 && tokens[idx - 1].kind == P1TokKind::Dot;
        if prev_is_dot {
            continue;
        }
        if let P1TokKind::Ident(kw) = &tok.kind {
            if kw == "unit" {
                let mut scan = idx + 1;
                while let Some(P1Tok {
                    kind: P1TokKind::Ident(unit_name),
                    ..
                }) = tokens.get(scan)
                {
                    let is_stateful_or_record = matches!(
                        tokens.get(scan + 1).map(|t| &t.kind),
                        Some(P1TokKind::LBrace | P1TokKind::LParen)
                    );
                    if !is_stateful_or_record {
                        units.insert(unit_name.clone());
                    }
                    if matches!(
                        tokens.get(scan + 1).map(|t| &t.kind),
                        Some(P1TokKind::Comma)
                    ) {
                        scan += 2;
                    } else {
                        break;
                    }
                }
            }
        }
    }

    if source.trim().is_empty() {
        for rec in &program.records {
            if rec.fields.is_empty() {
                units.insert(rec.name.clone());
            }
        }
    }

    units
}

fn extract_bare_int_literal(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::IntLit(v) => Some(*v),
        Expr::UnaryNeg(inner) => match inner.as_ref() {
            Expr::IntLit(v) => Some(v.saturating_neg()),
            _ => None,
        },
        _ => None,
    }
}

fn is_unit_dimension_binary_op(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Add
            | BinOp::Sub
            | BinOp::CheckedAdd
            | BinOp::CheckedSub
            | BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
    )
}

fn unit_name_from_type<'a>(ty: &'a Type, declared_units: &BTreeSet<String>) -> Option<&'a str> {
    match ty {
        Type::Named(name) if declared_units.contains(name) => Some(name.as_str()),
        _ => None,
    }
}

struct P1UnitIrContext<'a, 'm, 'd> {
    declared_units: &'m BTreeSet<String>,
    record_field_units: &'m BTreeMap<(&'a str, &'a str), &'a str>,
    fn_param_units: &'m BTreeMap<&'a str, Vec<Option<&'a str>>>,
    fn_ret_units: &'m BTreeMap<&'a str, &'a str>,
    suffixed_unit_lits: &'m BTreeMap<i128, BTreeMap<String, Vec<usize>>>,
    bare_int_lits_by_line: &'m BTreeMap<usize, BTreeSet<i128>>,
    current_ret_unit: Option<&'a str>,
    diagnostics: &'d mut Vec<String>,
}

fn has_matching_unit_suffix(
    ctx: &P1UnitIrContext<'_, '_, '_>,
    span: Span,
    lit: i128,
    unit_name: &str,
) -> bool {
    let Some(lines) = ctx
        .suffixed_unit_lits
        .get(&lit)
        .and_then(|by_unit| by_unit.get(unit_name))
    else {
        return false;
    };
    let line = span.line;
    if line == 0 {
        return !lines.is_empty();
    }
    if lines.contains(&line) {
        return true;
    }
    let bare_on_span_line = ctx
        .bare_int_lits_by_line
        .get(&line)
        .is_some_and(|vals| vals.contains(&lit));
    !bare_on_span_line && lines.iter().any(|&l| l >= line)
}

fn check_ir_expr_unit<'a>(
    expr: &'a Expr,
    expected_unit: Option<&'a str>,
    var_units: &BTreeMap<&'a str, &'a str>,
    var_record_types: &BTreeMap<&'a str, &'a str>,
    span: Span,
    owner_name: &str,
    ctx: &mut P1UnitIrContext<'a, '_, '_>,
) -> Option<&'a str> {
    if let Some(lit) = extract_bare_int_literal(expr) {
        if let Some(unit_name) = expected_unit {
            if is_unit_zero_identity_compatible(unit_name, lit)
                || has_matching_unit_suffix(ctx, span, lit, unit_name)
            {
                return Some(unit_name);
            }
            ctx.diagnostics.push(format!(
                "[E-TYP-UNIT-MISMATCH] line {}, col {}: bare integer literal `{lit}` is not compatible with unit `{unit_name}` in `{owner_name}` (only zero-identity `0` is implicitly inferred as `0{unit_name}`)",
                span.line.max(1),
                span.col.max(1)
            ));
            return Some(unit_name);
        }
        return None;
    }

    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::EnumVariant { .. } => None,
        Expr::Var(name) => {
            let actual = var_units.get(name.as_str()).copied();
            if let (Some(exp), Some(act)) = (expected_unit, actual) {
                if exp != act {
                    ctx.diagnostics.push(format!(
                        "[E-TYP-UNIT-MISMATCH] line {}, col {}: expected unit `{exp}`, found `{act}` for `{name}` in `{owner_name}`",
                        span.line.max(1),
                        span.col.max(1)
                    ));
                }
            }
            actual
        }
        Expr::UnaryNeg(inner) => check_ir_expr_unit(
            inner,
            expected_unit,
            var_units,
            var_record_types,
            span,
            owner_name,
            ctx,
        ),
        Expr::UnaryNot(inner) => {
            check_ir_expr_unit(
                inner,
                None,
                var_units,
                var_record_types,
                span,
                owner_name,
                ctx,
            );
            None
        }
        Expr::BinOp { op, lhs, rhs } => {
            if is_unit_dimension_binary_op(*op) {
                let lhs_lit = extract_bare_int_literal(lhs);
                let rhs_lit = extract_bare_int_literal(rhs);
                let lhs_unit = if lhs_lit.is_some() {
                    None
                } else {
                    check_ir_expr_unit(
                        lhs,
                        None,
                        var_units,
                        var_record_types,
                        span,
                        owner_name,
                        ctx,
                    )
                };
                let rhs_unit = if rhs_lit.is_some() {
                    None
                } else {
                    check_ir_expr_unit(
                        rhs,
                        None,
                        var_units,
                        var_record_types,
                        span,
                        owner_name,
                        ctx,
                    )
                };

                let resolved_unit = match (lhs_unit, rhs_unit) {
                    (Some(u), None) => {
                        if let Some(lit) = rhs_lit {
                            if !is_unit_zero_identity_compatible(u, lit)
                                && !has_matching_unit_suffix(ctx, span, lit, u)
                            {
                                ctx.diagnostics.push(format!(
                                    "[E-TYP-UNIT-MISMATCH] line {}, col {}: cannot combine unit `{u}` with bare non-zero integer literal `{lit}` in `{owner_name}` (only `0` is inferred as `0{u}`)",
                                    span.line.max(1),
                                    span.col.max(1)
                                ));
                            }
                        }
                        Some(u)
                    }
                    (None, Some(u)) => {
                        if let Some(lit) = lhs_lit {
                            if !is_unit_zero_identity_compatible(u, lit)
                                && !has_matching_unit_suffix(ctx, span, lit, u)
                            {
                                ctx.diagnostics.push(format!(
                                    "[E-TYP-UNIT-MISMATCH] line {}, col {}: cannot combine bare non-zero integer literal `{lit}` with unit `{u}` in `{owner_name}` (only `0` is inferred as `0{u}`)",
                                    span.line.max(1),
                                    span.col.max(1)
                                ));
                            }
                        }
                        Some(u)
                    }
                    (Some(lu), Some(ru)) => {
                        if lu != ru {
                            ctx.diagnostics.push(format!(
                                "[E-TYP-UNIT-MISMATCH] line {}, col {}: incompatible unit dimensions `{lu}` and `{ru}` in `{owner_name}`",
                                span.line.max(1),
                                span.col.max(1)
                            ));
                        }
                        Some(lu)
                    }
                    (None, None) => None,
                };

                match op {
                    BinOp::Add | BinOp::Sub | BinOp::CheckedAdd | BinOp::CheckedSub => {
                        resolved_unit
                    }
                    _ => None,
                }
            } else {
                let lhs_unit = check_ir_expr_unit(
                    lhs,
                    None,
                    var_units,
                    var_record_types,
                    span,
                    owner_name,
                    ctx,
                );
                let rhs_unit = check_ir_expr_unit(
                    rhs,
                    None,
                    var_units,
                    var_record_types,
                    span,
                    owner_name,
                    ctx,
                );
                match op {
                    BinOp::Mul | BinOp::CheckedMul => match (lhs_unit, rhs_unit) {
                        (Some(u), None) | (None, Some(u)) => Some(u),
                        _ => None,
                    },
                    BinOp::CheckedDiv | BinOp::CheckedMod => match (lhs_unit, rhs_unit) {
                        (Some(u), None) => Some(u),
                        _ => None,
                    },
                    _ => None,
                }
            }
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            check_ir_expr_unit(
                cond,
                None,
                var_units,
                var_record_types,
                span,
                owner_name,
                ctx,
            );
            let then_u = check_ir_expr_unit(
                then_expr,
                expected_unit,
                var_units,
                var_record_types,
                span,
                owner_name,
                ctx,
            );
            let else_u = check_ir_expr_unit(
                else_expr,
                expected_unit,
                var_units,
                var_record_types,
                span,
                owner_name,
                ctx,
            );
            then_u.or(else_u)
        }
        Expr::Call { name, args } => {
            let fn_param_units = ctx.fn_param_units;
            let param_units = fn_param_units.get(name.as_str()).map(Vec::as_slice);
            for (idx, arg) in args.iter().enumerate() {
                let arg_exp = param_units
                    .and_then(|ps| ps.get(idx))
                    .and_then(|opt| *opt);
                check_ir_expr_unit(
                    arg,
                    arg_exp,
                    var_units,
                    var_record_types,
                    span,
                    owner_name,
                    ctx,
                );
            }
            ctx.fn_ret_units.get(name.as_str()).copied()
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                check_ir_expr_unit(
                    arg,
                    None,
                    var_units,
                    var_record_types,
                    span,
                    owner_name,
                    ctx,
                );
            }
            None
        }
        Expr::RecordLit { type_name, fields } => {
            let record_field_units = ctx.record_field_units;
            for (field_name, val) in fields {
                let field_exp = record_field_units
                    .get(&(type_name.as_str(), field_name.as_str()))
                    .copied();
                check_ir_expr_unit(
                    val,
                    field_exp,
                    var_units,
                    var_record_types,
                    span,
                    owner_name,
                    ctx,
                );
            }
            None
        }
        Expr::FieldAccess { target, field } => {
            check_ir_expr_unit(
                target,
                None,
                var_units,
                var_record_types,
                span,
                owner_name,
                ctx,
            );
            if let Expr::Var(target_name) = target.as_ref() {
                if let Some(&rec_ty) = var_record_types.get(target_name.as_str()) {
                    if let Some(&unit_name) = ctx
                        .record_field_units
                        .get(&(rec_ty, field.as_str()))
                    {
                        return Some(unit_name);
                    }
                }
            }
            None
        }
        Expr::Match { scrutinee, arms } => {
            check_ir_expr_unit(
                scrutinee,
                None,
                var_units,
                var_record_types,
                span,
                owner_name,
                ctx,
            );
            let mut arm_unit = None;
            for arm in arms {
                let u = check_ir_expr_unit(
                    &arm.body,
                    expected_unit,
                    var_units,
                    var_record_types,
                    arm.span,
                    owner_name,
                    ctx,
                );
                if arm_unit.is_none() {
                    arm_unit = u;
                }
            }
            arm_unit
        }
        Expr::Block(block) => {
            let mut local_units = var_units.clone();
            let mut local_rec_types = var_record_types.clone();
            check_ir_block_unit(
                block,
                expected_unit,
                &mut local_units,
                &mut local_rec_types,
                owner_name,
                ctx,
            )
        }
    }
}

fn check_ir_block_unit<'a>(
    block: &'a Block,
    expected_tail_unit: Option<&'a str>,
    var_units: &mut BTreeMap<&'a str, &'a str>,
    var_record_types: &mut BTreeMap<&'a str, &'a str>,
    owner_name: &str,
    ctx: &mut P1UnitIrContext<'a, '_, '_>,
) -> Option<&'a str> {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name,
                ty,
                value,
                span,
            }
            | Stmt::Var {
                name,
                ty,
                value,
                span,
            } => {
                let ann_unit = ty
                    .as_ref()
                    .and_then(|t| unit_name_from_type(t, ctx.declared_units));
                let inferred = check_ir_expr_unit(
                    value,
                    ann_unit,
                    var_units,
                    var_record_types,
                    *span,
                    owner_name,
                    ctx,
                );
                if let Some(u) = ann_unit {
                    var_units.insert(name.as_str(), u);
                } else if let Some(u) = inferred {
                    var_units.insert(name.as_str(), u);
                }
                if let Some(Type::Named(rec_name)) = ty {
                    if !ctx.declared_units.contains(rec_name) {
                        var_record_types.insert(name.as_str(), rec_name.as_str());
                    }
                }
            }
            Stmt::Assign { name, value, span } => {
                let target_unit = var_units.get(name.as_str()).copied();
                check_ir_expr_unit(
                    value,
                    target_unit,
                    var_units,
                    var_record_types,
                    *span,
                    owner_name,
                    ctx,
                );
            }
            Stmt::For {
                start,
                end,
                body,
                span,
                ..
            } => {
                check_ir_expr_unit(
                    start,
                    None,
                    var_units,
                    var_record_types,
                    *span,
                    owner_name,
                    ctx,
                );
                check_ir_expr_unit(
                    end,
                    None,
                    var_units,
                    var_record_types,
                    *span,
                    owner_name,
                    ctx,
                );
                let mut loop_units = var_units.clone();
                let mut loop_rec_types = var_record_types.clone();
                check_ir_block_unit(
                    body,
                    None,
                    &mut loop_units,
                    &mut loop_rec_types,
                    owner_name,
                    ctx,
                );
            }
            Stmt::Return { value, span } => {
                let ret_unit = ctx.current_ret_unit;
                check_ir_expr_unit(
                    value,
                    ret_unit,
                    var_units,
                    var_record_types,
                    *span,
                    owner_name,
                    ctx,
                );
            }
            Stmt::Expr { expr, span } => {
                check_ir_expr_unit(
                    expr,
                    None,
                    var_units,
                    var_record_types,
                    *span,
                    owner_name,
                    ctx,
                );
            }
        }
    }
    if let Some(tail) = &block.tail {
        check_ir_expr_unit(
            tail,
            expected_tail_unit,
            var_units,
            var_record_types,
            block.span,
            owner_name,
            ctx,
        )
    } else {
        None
    }
}

fn check_p1_ir_unit_types(
    program: &Program,
    tokens: &[P1Tok],
    declared_units: &BTreeSet<String>,
    diagnostics: &mut Vec<String>,
) {
    if declared_units.is_empty() {
        return;
    }

    let mut record_field_units: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for rec in &program.records {
        for field in &rec.fields {
            if let Some(u) = unit_name_from_type(&field.ty, declared_units) {
                record_field_units.insert((rec.name.as_str(), field.name.as_str()), u);
            }
        }
    }

    let mut fn_param_units: BTreeMap<&str, Vec<Option<&str>>> = BTreeMap::new();
    let mut fn_ret_units: BTreeMap<&str, &str> = BTreeMap::new();
    for func in &program.functions {
        let p_units = func
            .params
            .iter()
            .map(|p| unit_name_from_type(&p.ty, declared_units))
            .collect();
        fn_param_units.insert(func.name.as_str(), p_units);
        if let Some(u) = unit_name_from_type(&func.ret_ty, declared_units) {
            fn_ret_units.insert(func.name.as_str(), u);
        }
    }

    let mut suffixed_unit_lits: BTreeMap<i128, BTreeMap<String, Vec<usize>>> = BTreeMap::new();
    let mut bare_int_lits_by_line: BTreeMap<usize, BTreeSet<i128>> = BTreeMap::new();
    for (idx, tok) in tokens.iter().enumerate() {
        let preceded_by_minus = idx > 0 && tokens[idx - 1].kind == P1TokKind::Minus;
        match &tok.kind {
            P1TokKind::SuffixedNum(Some(val), suffix) => {
                if declared_units.contains(suffix) {
                    suffixed_unit_lits
                        .entry(*val)
                        .or_default()
                        .entry(suffix.clone())
                        .or_default()
                        .push(tok.line);
                    if preceded_by_minus {
                        suffixed_unit_lits
                            .entry(val.saturating_neg())
                            .or_default()
                            .entry(suffix.clone())
                            .or_default()
                            .push(tok.line);
                    }
                }
            }
            P1TokKind::IntLit(val) => {
                let entry = bare_int_lits_by_line.entry(tok.line).or_default();
                entry.insert(*val);
                if preceded_by_minus {
                    entry.insert(val.saturating_neg());
                }
            }
            _ => {}
        }
    }

    let mut ctx = P1UnitIrContext {
        declared_units,
        record_field_units: &record_field_units,
        fn_param_units: &fn_param_units,
        fn_ret_units: &fn_ret_units,
        suffixed_unit_lits: &suffixed_unit_lits,
        bare_int_lits_by_line: &bare_int_lits_by_line,
        current_ret_unit: None,
        diagnostics,
    };

    for func in &program.functions {
        let mut var_units: BTreeMap<&str, &str> = BTreeMap::new();
        let mut var_record_types: BTreeMap<&str, &str> = BTreeMap::new();
        for param in &func.params {
            if let Some(u) = unit_name_from_type(&param.ty, declared_units) {
                var_units.insert(param.name.as_str(), u);
            } else if let Type::Named(rec_name) = &param.ty {
                var_record_types.insert(param.name.as_str(), rec_name.as_str());
            }
        }
        let ret_unit = unit_name_from_type(&func.ret_ty, declared_units);
        ctx.current_ret_unit = ret_unit;
        check_ir_block_unit(
            &func.body,
            ret_unit,
            &mut var_units,
            &mut var_record_types,
            &func.name,
            &mut ctx,
        );
    }

    ctx.current_ret_unit = None;
    for design in &program.designs {
        let mut design_var_units: BTreeMap<&str, &str> = BTreeMap::new();
        let design_rec_types: BTreeMap<&str, &str> = BTreeMap::new();
        for st in &design.states {
            if let Some(u) = unit_name_from_type(&st.ty, declared_units) {
                if !is_unit_zero_identity_compatible(u, st.init)
                    && !has_matching_unit_suffix(&ctx, st.span, st.init, u)
                {
                    ctx.diagnostics.push(format!(
                        "[E-TYP-UNIT-MISMATCH] line {}, col {}: bare integer initializer `{}` is not compatible with state `{}: {u}` in `{}` (only zero-identity `0` is implicitly inferred as `0{u}`)",
                        st.span.line.max(1),
                        st.span.col.max(1),
                        st.init,
                        st.name,
                        design.name
                    ));
                }
                design_var_units.insert(st.name.as_str(), u);
            }
        }
        for tr in &design.transitions {
            let mut tr_units = design_var_units.clone();
            if let Some(u) = unit_name_from_type(&tr.param_ty, declared_units) {
                tr_units.insert(tr.param_name.as_str(), u);
            }
            if let Some(guard) = &tr.guard {
                check_ir_expr_unit(
                    guard,
                    None,
                    &tr_units,
                    &design_rec_types,
                    tr.span,
                    &design.name,
                    &mut ctx,
                );
            }
            for (field_name, val_expr) in &tr.updates {
                let target_u = design_var_units.get(field_name.as_str()).copied();
                check_ir_expr_unit(
                    val_expr,
                    target_u,
                    &tr_units,
                    &design_rec_types,
                    tr.span,
                    &design.name,
                    &mut ctx,
                );
            }
        }
        for spec_item in &design.specs {
            if let crate::DesignSpecItem::Must(expr) = spec_item {
                check_ir_expr_unit(
                    expr,
                    None,
                    &design_var_units,
                    &design_rec_types,
                    design.span,
                    &design.name,
                    &mut ctx,
                );
            }
        }
    }
}

fn is_scale_op(tok: Option<&P1Tok>) -> bool {
    matches!(tok.map(|t| &t.kind), Some(P1TokKind::Star | P1TokKind::Slash))
}

fn check_p1_source_unit_tokens(
    tokens: &[P1Tok],
    declared_units: &BTreeSet<String>,
    diagnostics: &mut Vec<String>,
) {
    if declared_units.is_empty() {
        return;
    }

    let mut var_units: BTreeMap<&str, &str> = BTreeMap::new();
    let mut reported_coords: BTreeSet<(usize, usize)> = BTreeSet::new();

    for (idx, tok) in tokens.iter().enumerate() {
        if let P1TokKind::Ident(var_name) = &tok.kind {
            if matches!(tokens.get(idx + 1).map(|t| &t.kind), Some(P1TokKind::Colon)) {
                if let Some(P1Tok {
                    kind: P1TokKind::Ident(ty_name),
                    ..
                }) = tokens.get(idx + 2)
                {
                    if declared_units.contains(ty_name) {
                        var_units.insert(var_name.as_str(), ty_name.as_str());

                        if matches!(tokens.get(idx + 3).map(|t| &t.kind), Some(P1TokKind::Eq)) {
                            match (tokens.get(idx + 4), tokens.get(idx + 5)) {
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::IntLit(lit),
                                        line,
                                        col,
                                    }),
                                    next_after,
                                ) if !is_scale_op(next_after) => {
                                    if !is_unit_zero_identity_compatible(ty_name, *lit)
                                        && reported_coords.insert((*line, *col))
                                    {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: bare integer literal `{lit}` is not compatible with unit `{ty_name}` for `{var_name}` (only zero-identity `0` is implicitly inferred as `0{ty_name}`)"
                                        ));
                                    }
                                }
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::Minus,
                                        line,
                                        col,
                                    }),
                                    Some(P1Tok {
                                        kind: P1TokKind::IntLit(lit),
                                        ..
                                    }),
                                ) if !is_scale_op(tokens.get(idx + 6)) => {
                                    let signed = lit.saturating_neg();
                                    if !is_unit_zero_identity_compatible(ty_name, signed)
                                        && reported_coords.insert((*line, *col))
                                    {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: bare integer literal `{signed}` is not compatible with unit `{ty_name}` for `{var_name}` (only zero-identity `0` is implicitly inferred as `0{ty_name}`)"
                                        ));
                                    }
                                }
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::SuffixedNum(_, suffix),
                                        line,
                                        col,
                                    }),
                                    _,
                                ) if declared_units.contains(suffix) && suffix != ty_name => {
                                    if reported_coords.insert((*line, *col)) {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: unit literal `{suffix}` is not compatible with expected unit `{ty_name}` for `{var_name}`"
                                        ));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }

    if var_units.is_empty() {
        return;
    }

    for (idx, tok) in tokens.iter().enumerate() {
        match &tok.kind {
            P1TokKind::Eq => {
                if idx > 0 {
                    if let P1TokKind::Ident(lhs_name) = &tokens[idx - 1].kind {
                        if let Some(&unit_name) = var_units.get(lhs_name.as_str()) {
                            match (tokens.get(idx + 1), tokens.get(idx + 2)) {
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::IntLit(lit),
                                        line,
                                        col,
                                    }),
                                    next_after,
                                ) if !is_scale_op(next_after) => {
                                    if !is_unit_zero_identity_compatible(unit_name, *lit)
                                        && reported_coords.insert((*line, *col))
                                    {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: bare integer literal `{lit}` cannot be assigned to `{lhs_name}: {unit_name}` (only zero-identity `0` is implicitly inferred as `0{unit_name}`)"
                                        ));
                                    }
                                }
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::Minus,
                                        line,
                                        col,
                                    }),
                                    Some(P1Tok {
                                        kind: P1TokKind::IntLit(lit),
                                        ..
                                    }),
                                ) if !is_scale_op(tokens.get(idx + 3)) => {
                                    let signed = lit.saturating_neg();
                                    if !is_unit_zero_identity_compatible(unit_name, signed)
                                        && reported_coords.insert((*line, *col))
                                    {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: bare integer literal `{signed}` cannot be assigned to `{lhs_name}: {unit_name}` (only zero-identity `0` is implicitly inferred as `0{unit_name}`)"
                                        ));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            P1TokKind::Plus | P1TokKind::Minus | P1TokKind::CmpOp => {
                if idx > 0 {
                    if let P1TokKind::Ident(lhs_name) = &tokens[idx - 1].kind {
                        if let Some(&unit_name) = var_units.get(lhs_name.as_str()) {
                            match (tokens.get(idx + 1), tokens.get(idx + 2)) {
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::IntLit(lit),
                                        line,
                                        col,
                                    }),
                                    next_after,
                                ) if !is_scale_op(next_after) => {
                                    if !is_unit_zero_identity_compatible(unit_name, *lit)
                                        && reported_coords.insert((*line, *col))
                                    {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: cannot combine `{lhs_name}: {unit_name}` with bare non-zero integer literal `{lit}` (only `0` is inferred as `0{unit_name}`)"
                                        ));
                                    }
                                }
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::Minus,
                                        line,
                                        col,
                                    }),
                                    Some(P1Tok {
                                        kind: P1TokKind::IntLit(lit),
                                        ..
                                    }),
                                ) if !is_scale_op(tokens.get(idx + 3)) => {
                                    let signed = lit.saturating_neg();
                                    if !is_unit_zero_identity_compatible(unit_name, signed)
                                        && reported_coords.insert((*line, *col))
                                    {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: cannot combine `{lhs_name}: {unit_name}` with bare non-zero integer literal `{signed}` (only `0` is inferred as `0{unit_name}`)"
                                        ));
                                    }
                                }
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::SuffixedNum(_, suffix),
                                        line,
                                        col,
                                    }),
                                    _,
                                ) if declared_units.contains(suffix) && suffix.as_str() != unit_name => {
                                    if reported_coords.insert((*line, *col)) {
                                        diagnostics.push(format!(
                                            "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: incompatible unit dimensions `{unit_name}` and `{suffix}`"
                                        ));
                                    }
                                }
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::Ident(rhs_name),
                                        line,
                                        col,
                                    }),
                                    _,
                                ) => {
                                    if let Some(&rhs_unit) = var_units.get(rhs_name.as_str()) {
                                        if rhs_unit != unit_name
                                            && reported_coords.insert((*line, *col))
                                        {
                                            diagnostics.push(format!(
                                                "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: incompatible unit dimensions `{unit_name}` and `{rhs_unit}`"
                                            ));
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }

                if idx > 0 {
                    if let P1Tok {
                        kind: P1TokKind::IntLit(lit),
                        line,
                        col,
                    } = &tokens[idx - 1]
                    {
                        let prev_is_scale = idx >= 2 && is_scale_op(tokens.get(idx - 2));
                        if !prev_is_scale {
                            if let Some(P1Tok {
                                kind: P1TokKind::Ident(rhs_name),
                                ..
                            }) = tokens.get(idx + 1)
                            {
                                let next_is_call_or_scale = matches!(
                                    tokens.get(idx + 2).map(|t| &t.kind),
                                    Some(P1TokKind::LParen | P1TokKind::Star | P1TokKind::Slash)
                                );
                                if !next_is_call_or_scale {
                                    if let Some(&unit_name) = var_units.get(rhs_name.as_str()) {
                                        let before_minus = if idx >= 3 {
                                            tokens.get(idx - 3)
                                        } else {
                                            None
                                        };
                                        let is_negated = idx >= 2
                                            && tokens[idx - 2].kind == P1TokKind::Minus
                                            && !matches!(
                                                before_minus.map(|t| &t.kind),
                                                Some(
                                                    P1TokKind::Ident(_)
                                                        | P1TokKind::IntLit(_)
                                                        | P1TokKind::SuffixedNum(_, _)
                                                        | P1TokKind::RParen
                                                )
                                            );
                                        let signed = if is_negated {
                                            lit.saturating_neg()
                                        } else {
                                            *lit
                                        };
                                        if !is_unit_zero_identity_compatible(unit_name, signed)
                                            && reported_coords.insert((*line, *col))
                                        {
                                            diagnostics.push(format!(
                                                "[E-TYP-UNIT-MISMATCH] line {line}, col {col}: cannot combine bare non-zero integer literal `{signed}` with `{rhs_name}: {unit_name}` (only `0` is inferred as `0{unit_name}`)"
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Performs P-1 Stage 3 static semantic verification and `EB-2` three-zone
/// classification directly over a lowered [`crate::Program`] IR alongside its
/// original source text.
///
/// Traverses `program.records`, `program.enums`, `program.specs`,
/// `program.effects`, `program.functions`, and `program.designs` for nominal
/// type coherence, effect/port containment, and `EB-2` three-zone analysis,
/// while enforcing P-1 loop-control scoping (`E-SEM-LOOP-CONTROL-OUTSIDE-FOR`),
/// `decide` hole counting, and Zone A FFI isolation (`E-ZONE-C-FFI-CONTAMINATION`).
pub fn check_p1_program_to_thir(
    program: &crate::Program,
    source: &str,
) -> Result<P1ThirCheckSummary, Vec<String>> {
    let mut state = P1ProgramScanState {
        effect_ports_set: BTreeSet::new(),
        has_port_decl: false,
        has_dynamic_heap: false,
        uses_host_ffi: false,
        explicit_zone_a: false,
        ast_decide_holes: 0,
        raw_ffi_sites: Vec::new(),
        diagnostics: Vec::new(),
    };

    // 1. Traverse `program.records` and `program.enums` for nominal type coherence & zone types.
    let mut nominal_types: BTreeSet<&str> = BTreeSet::new();
    for rec in &program.records {
        if !nominal_types.insert(rec.name.as_str()) {
            state.diagnostics.push(format!(
                "[E-COH-OVERLAP] line {}, col {}: duplicate nominal type declaration `{}`",
                rec.span.line.max(1),
                rec.span.col.max(1),
                rec.name
            ));
        }
        for field in &rec.fields {
            inspect_p1_ir_type(&field.ty, &mut state);
        }
    }
    for en in &program.enums {
        if !nominal_types.insert(en.name.as_str()) {
            state.diagnostics.push(format!(
                "[E-COH-OVERLAP] line {}, col {}: enum `{}` collides with an existing type declaration",
                en.span.line.max(1),
                en.span.col.max(1),
                en.name
            ));
        }
    }
    for spec in &program.specs {
        for param in &spec.params {
            inspect_p1_ir_type(&param.ty, &mut state);
        }
    }

    // 2. Traverse `program.effects` (P-1 `port` / `effect` declarations).
    let mut declared_effects: BTreeSet<&str> = BTreeSet::new();
    for eff in &program.effects {
        declared_effects.insert(eff.name.as_str());
        state.effect_ports_set.insert(eff.name.clone());
        state.has_port_decl = true;
        if is_host_ffi_port_name(&eff.name) {
            state.uses_host_ffi = true;
        } else {
            state.has_dynamic_heap = true;
        }
        for op in &eff.ops {
            for param in &op.params {
                inspect_p1_ir_type(&param.ty, &mut state);
            }
            inspect_p1_ir_type(&op.ret_ty, &mut state);
        }
    }

    // 3. Traverse `program.functions` (signatures, effect rows, and body AST).
    for func in &program.functions {
        for param in &func.params {
            inspect_p1_ir_type(&param.ty, &mut state);
        }
        inspect_p1_ir_type(&func.ret_ty, &mut state);
        for eff_name in &func.effects {
            state.effect_ports_set.insert(eff_name.clone());
            if is_host_ffi_port_name(eff_name) {
                state.uses_host_ffi = true;
            } else {
                state.has_dynamic_heap = true;
            }
        }
        inspect_p1_ir_block(
            &func.body,
            &func.name,
            &func.effects,
            &declared_effects,
            &mut state,
        );
    }

    // 4. Traverse `program.designs` (states, transitions, and `always`/`keep`/`never` specs).
    let empty_effects: BTreeSet<String> = BTreeSet::new();
    for design in &program.designs {
        for st in &design.states {
            inspect_p1_ir_type(&st.ty, &mut state);
        }
        for tr in &design.transitions {
            inspect_p1_ir_type(&tr.param_ty, &mut state);
            if let Some(guard) = &tr.guard {
                inspect_p1_ir_expr(
                    guard,
                    tr.span,
                    &design.name,
                    &empty_effects,
                    &declared_effects,
                    &mut state,
                );
            }
            for (_, val_expr) in &tr.updates {
                inspect_p1_ir_expr(
                    val_expr,
                    tr.span,
                    &design.name,
                    &empty_effects,
                    &declared_effects,
                    &mut state,
                );
            }
        }
        for spec_item in &design.specs {
            match spec_item {
                crate::DesignSpecItem::Must(expr) => {
                    inspect_p1_ir_expr(
                        expr,
                        design.span,
                        &design.name,
                        &empty_effects,
                        &declared_effects,
                        &mut state,
                    );
                }
                crate::DesignSpecItem::ConservesSingle(_)
                | crate::DesignSpecItem::ConservesPair(_, _) => {}
            }
        }
    }

    // 5. Source-level lexical pass for loop control (`break`/`continue` in `for`),
    //    `decide` hole counting, raw FFI/unsafe/pointer syntax checks, and
    //    contextual Zero-Identity Unit Inference (`0` -> `0T`, non-zero rejected).
    let tokens = tokenize_p1_source(source);
    let declared_units = collect_declared_unit_dimensions(program, &tokens, source);
    if !declared_units.is_empty() {
        if !program.functions.is_empty() || !program.designs.is_empty() {
            check_p1_ir_unit_types(program, &tokens, &declared_units, &mut state.diagnostics);
        } else {
            check_p1_source_unit_tokens(&tokens, &declared_units, &mut state.diagnostics);
        }
    }
    let mut scopes: Vec<P1ScopeKind> = Vec::with_capacity(16);
    let mut pending_scope: Option<P1ScopeKind> = None;
    let mut loop_control_valid = true;
    let mut source_decide_holes: usize = 0;
    let mut seen_ffi_coords: BTreeSet<(usize, usize)> = state
        .raw_ffi_sites
        .iter()
        .map(|(line, col, _)| (*line, *col))
        .collect();

    for (idx, tok) in tokens.iter().enumerate() {
        let prev_is_dot = idx > 0 && tokens[idx - 1].kind == P1TokKind::Dot;

        match &tok.kind {
            P1TokKind::LBrace => {
                let scope = pending_scope.take().unwrap_or(P1ScopeKind::Block);
                scopes.push(scope);
            }
            P1TokKind::RBrace => {
                scopes.pop();
                pending_scope = None;
            }
            P1TokKind::Star => {
                if let Some(P1Tok {
                    kind: P1TokKind::Ident(mutability),
                    ..
                }) = tokens.get(idx + 1)
                {
                    if matches!(mutability.as_str(), "const" | "mut") {
                        state.uses_host_ffi = true;
                        if seen_ffi_coords.insert((tok.line, tok.col)) {
                            state.raw_ffi_sites.push((
                                tok.line,
                                tok.col,
                                format!("raw pointer `*{mutability}`"),
                            ));
                        }
                    }
                }
            }
            P1TokKind::Ident(name) => {
                if !prev_is_dot {
                    match name.as_str() {
                        "for" => {
                            pending_scope = Some(P1ScopeKind::ForLoop);
                        }
                        "break" | "continue" => {
                            if !is_inside_for_loop(&scopes) {
                                loop_control_valid = false;
                                state.diagnostics.push(format!(
                                    "[E-SEM-LOOP-CONTROL-OUTSIDE-FOR] line {}, col {}: `{name}` is only allowed inside a `for` loop scope",
                                    tok.line, tok.col
                                ));
                            }
                        }
                        "fn" => {
                            if !is_inside_port_decl(&scopes) {
                                pending_scope = Some(P1ScopeKind::FnBoundary);
                            }
                        }
                        "decide" => {
                            let is_legacy_decide_fn = matches!(
                                (tokens.get(idx + 1), tokens.get(idx + 2)),
                                (
                                    Some(P1Tok {
                                        kind: P1TokKind::Ident(_),
                                        line: next_line,
                                        ..
                                    }),
                                    Some(P1Tok {
                                        kind: P1TokKind::LParen,
                                        ..
                                    }),
                                ) if *next_line == tok.line
                            );
                            if is_legacy_decide_fn {
                                pending_scope = Some(P1ScopeKind::FnBoundary);
                            } else {
                                source_decide_holes += 1;
                            }
                        }
                        "port" | "effect" => {
                            if let Some(P1Tok {
                                kind: P1TokKind::Ident(port_name),
                                ..
                            }) = tokens.get(idx + 1)
                            {
                                state.effect_ports_set.insert(port_name.clone());
                                state.has_port_decl = true;
                                pending_scope = Some(P1ScopeKind::PortDecl);
                                if is_host_ffi_port_name(port_name) {
                                    state.uses_host_ffi = true;
                                } else {
                                    state.has_dynamic_heap = true;
                                }
                            }
                        }
                        "with" => {
                            let mut scan = idx + 1;
                            while let Some(P1Tok {
                                kind: P1TokKind::Ident(eff_name),
                                ..
                            }) = tokens.get(scan)
                            {
                                if eff_name
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.is_ascii_uppercase())
                                {
                                    state.effect_ports_set.insert(eff_name.clone());
                                    if is_host_ffi_port_name(eff_name) {
                                        state.uses_host_ffi = true;
                                    } else {
                                        state.has_dynamic_heap = true;
                                    }
                                    scan += 1;
                                    if matches!(
                                        tokens.get(scan).map(|t| &t.kind),
                                        Some(P1TokKind::Comma)
                                    ) {
                                        scan += 1;
                                    } else {
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                        "bind" => {
                            state.has_dynamic_heap = true;
                            pending_scope = None;
                        }
                        "type" | "unit" | "always" | "keep" | "never" | "check" | "match"
                        | "when" | "else" => {
                            if matches!(pending_scope, Some(P1ScopeKind::PortDecl)) {
                                pending_scope = None;
                            }
                        }
                        "core_m0" | "zone_a" | "ZoneA" => {
                            state.explicit_zone_a = true;
                        }
                        "Untrusted" | "app_host" | "zone_c" | "ZoneC" | "HostAdapter"
                        | "HostFfi" => {
                            state.uses_host_ffi = true;
                        }
                        "extern" | "unsafe" => {
                            state.uses_host_ffi = true;
                            if seen_ffi_coords.insert((tok.line, tok.col)) {
                                state
                                    .raw_ffi_sites
                                    .push((tok.line, tok.col, format!("`{name}`")));
                            }
                        }
                        _ => {
                            if is_zone_b_dynamic_heap_ident(name) {
                                state.has_dynamic_heap = true;
                            }
                            if !is_inside_port_decl(&scopes)
                                && is_unmediated_ffi_or_host_call(name, tokens.get(idx + 1))
                            {
                                state.uses_host_ffi = true;
                                if seen_ffi_coords.insert((tok.line, tok.col)) {
                                    state.raw_ffi_sites.push((
                                        tok.line,
                                        tok.col,
                                        format!("unmediated host/FFI call `{name}`"),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            P1TokKind::IntLit(_)
            | P1TokKind::SuffixedNum(_, _)
            | P1TokKind::LParen
            | P1TokKind::RParen
            | P1TokKind::Dot
            | P1TokKind::Comma
            | P1TokKind::Colon
            | P1TokKind::DoubleColon
            | P1TokKind::Eq
            | P1TokKind::Plus
            | P1TokKind::Minus
            | P1TokKind::Slash
            | P1TokKind::CmpOp
            | P1TokKind::Other => {}
        }
    }

    let decide_holes = source_decide_holes.max(state.ast_decide_holes);

    let zone = if state.explicit_zone_a {
        crate::v27_unified_direct_lower::Eb2ExecutionZone::ZoneACoreM0
    } else {
        crate::v27_unified_direct_lower::classify_eb2_zone(
            state.has_dynamic_heap,
            state.uses_host_ffi,
        )
    };

    let zone_a_ffi_violation = (state.explicit_zone_a && state.uses_host_ffi)
        || (!state.has_port_decl && !state.raw_ffi_sites.is_empty())
        || state.raw_ffi_sites.iter().any(|(_, _, desc)| {
            desc.contains("`extern`")
                || desc.contains("`unsafe`")
                || desc.contains("raw pointer")
        });

    if zone_a_ffi_violation {
        if state.raw_ffi_sites.is_empty() {
            state.diagnostics.push(
                "[E-ZONE-C-FFI-CONTAMINATION] Zone A (`core_m0`) code must not invoke or depend on Zone C host/FFI boundaries"
                    .to_string(),
            );
        } else {
            for (line, col, desc) in &state.raw_ffi_sites {
                state.diagnostics.push(format!(
                    "[E-ZONE-C-FFI-CONTAMINATION] line {line}, col {col}: {desc} is forbidden in Zone A (`core_m0`); isolate host/FFI access behind a Zone C `port` and `Untrusted<T>`"
                ));
            }
        }
    }

    if state.diagnostics.is_empty() {
        Ok(P1ThirCheckSummary {
            zone,
            loop_control_valid,
            decide_holes,
            effect_ports: state.effect_ports_set.into_iter().collect(),
            diagnostics: state.diagnostics,
        })
    } else {
        Err(state.diagnostics)
    }
}

/// Performs P-1 Stage 3 static semantic verification and `EB-2` three-zone
/// classification on Gift P-1 source text by lowering via
/// [`crate::v27_unified_direct_lower::lower_p1_source_direct`] and delegating
/// to [`check_p1_program_to_thir`].
pub fn check_p1_source_to_thir(source: &str) -> Result<P1ThirCheckSummary, Vec<String>> {
    match crate::v27_unified_direct_lower::lower_p1_source_direct(source) {
        Ok(program) => check_p1_program_to_thir(&program, source),
        Err(_) => {
            let empty_program = Program {
                module: None,
                uses: Vec::new(),
                records: Vec::new(),
                enums: Vec::new(),
                specs: Vec::new(),
                effects: Vec::new(),
                designs: Vec::new(),
                functions: Vec::new(),
            };
            check_p1_program_to_thir(&empty_program, source)
        }
    }
}


#[cfg(test)]
mod p1_thir_checker_tests {
    use super::{
        P1ThirCheckSummary, check_p1_program_to_thir, check_p1_source_to_thir,
        is_unit_zero_identity_compatible,
    };
    use crate::v27_unified_direct_lower::Eb2ExecutionZone;

    #[test]
    fn test_p1_loop_control_inside_and_outside_for() {
        let valid_src = r#"
            fn sum_until_limit(limit: Int) -> Int {
                for i in 0..10 {
                    when i == 0 {
                        continue
                    } else {
                        when i == limit {
                            break
                        }
                    }
                }
                limit
            }
        "#;
        let summary =
            check_p1_source_to_thir(valid_src).expect("break/continue inside for must pass");
        assert_eq!(
            summary,
            P1ThirCheckSummary {
                zone: Eb2ExecutionZone::ZoneACoreM0,
                loop_control_valid: true,
                decide_holes: 0,
                effect_ports: Vec::new(),
                diagnostics: Vec::new(),
            }
        );

        let bad_break_src = r#"
            fn invalid_break(x: Int) -> Int {
                when x > 0 {
                    break
                }
                x
            }
        "#;
        let break_errs =
            check_p1_source_to_thir(bad_break_src).expect_err("break outside for must fail");
        assert!(
            break_errs
                .iter()
                .any(|d| d.contains("E-SEM-LOOP-CONTROL-OUTSIDE-FOR")),
            "expected E-SEM-LOOP-CONTROL-OUTSIDE-FOR, got: {break_errs:?}"
        );

        let bad_continue_src = r#"
            fn invalid_continue(x: Int) -> Int {
                for i in 0..3 {
                    continue
                }
                continue
            }
        "#;
        let cont_errs =
            check_p1_source_to_thir(bad_continue_src).expect_err("continue outside for must fail");
        assert!(
            cont_errs
                .iter()
                .any(|d| d.contains("E-SEM-LOOP-CONTROL-OUTSIDE-FOR")),
            "expected E-SEM-LOOP-CONTROL-OUTSIDE-FOR, got: {cont_errs:?}"
        );
    }

    #[test]
    fn test_p1_decide_hole_counting_ignores_comments_and_strings() {
        let src = r#"
            // decide("commented out")
            fn pricing_policy(amount: Int) -> Int {
                let note = "decide is just text here"
                when amount > 100 {
                    decide("high-tier fee")
                } else {
                    decide
                }
            }
        "#;
        let summary =
            check_p1_source_to_thir(src).expect("valid P-1 source with decide holes must pass");
        assert_eq!(summary.zone, Eb2ExecutionZone::ZoneACoreM0);
        assert!(summary.loop_control_valid);
        assert_eq!(summary.decide_holes, 2);
        assert!(summary.effect_ports.is_empty());
        assert!(summary.diagnostics.is_empty());
    }

    #[test]
    fn test_p1_port_extraction_and_eb2_three_zone_classification() {
        let zone_a_src = r#"
            unit Counter { value: Int }
            fn increment(c: Counter) -> Int {
                c.value + 1
            }
        "#;
        let zone_a = check_p1_source_to_thir(zone_a_src).expect("pure core must pass as Zone A");
        assert_eq!(zone_a.zone, Eb2ExecutionZone::ZoneACoreM0);
        assert!(zone_a.effect_ports.is_empty());

        let zone_b_src = r#"
            port Ledger {
                fn append(amount: Int) -> Bool
            }
            effect Audit {
                fn trace(code: Int) -> Bool
            }
            fn settle(entries: Vec<Int>) -> Int with Ledger, Audit {
                for item in entries {
                    when item < 0 { continue }
                }
                decide("settlement rounding")
            }
        "#;
        let zone_b =
            check_p1_source_to_thir(zone_b_src).expect("heap + effect ports must pass as Zone B");
        assert_eq!(zone_b.zone, Eb2ExecutionZone::ZoneBDistM2);
        assert!(zone_b.loop_control_valid);
        assert_eq!(zone_b.decide_holes, 1);
        assert_eq!(
            zone_b.effect_ports,
            vec!["Audit".to_string(), "Ledger".to_string()]
        );

        let zone_c_src = r#"
            port HostFfi {
                fn invoke(payload: Untrusted<Str>) -> Untrusted<Int>
            }
            fn bridge(payload: Untrusted<Str>) -> Untrusted<Int> with HostFfi {
                HostFfi.invoke(payload)
            }
        "#;
        let zone_c = check_p1_source_to_thir(zone_c_src)
            .expect("mediated port FFI boundary must classify as Zone C");
        assert_eq!(zone_c.zone, Eb2ExecutionZone::ZoneCAppHost);
        assert_eq!(zone_c.effect_ports, vec!["HostFfi".to_string()]);
    }

    #[test]
    fn test_p1_rejects_zone_a_ffi_and_host_contamination() {
        let extern_leak_src = r#"
            fn pure_kernel(x: Int) -> Int {
                extern "C" fn raw_c_add(v: Int) -> Int
                raw_c_add(x)
            }
        "#;
        let extern_errs = check_p1_source_to_thir(extern_leak_src)
            .expect_err("extern in Zone A must be rejected");
        assert!(
            extern_errs
                .iter()
                .any(|d| d.contains("E-ZONE-C-FFI-CONTAMINATION")),
            "expected E-ZONE-C-FFI-CONTAMINATION, got: {extern_errs:?}"
        );

        let host_call_leak_src = r#"
            fn pure_step(x: Int) -> Int {
                host_exec(x)
            }
        "#;
        let host_errs = check_p1_source_to_thir(host_call_leak_src)
            .expect_err("unmediated host_exec in Zone A must be rejected");
        assert!(
            host_errs
                .iter()
                .any(|d| d.contains("E-ZONE-C-FFI-CONTAMINATION")),
            "expected E-ZONE-C-FFI-CONTAMINATION, got: {host_errs:?}"
        );

        let unsafe_leak_src = r#"
            fn pure_ptr(x: Int) -> Int {
                unsafe { x }
            }
        "#;
        let unsafe_errs = check_p1_source_to_thir(unsafe_leak_src)
            .expect_err("unsafe in Zone A must be rejected");
        assert!(
            unsafe_errs
                .iter()
                .any(|d| d.contains("E-ZONE-C-FFI-CONTAMINATION")),
            "expected E-ZONE-C-FFI-CONTAMINATION, got: {unsafe_errs:?}"
        );
    }

    #[test]
    fn test_p1_program_to_thir_traverses_typed_ir_directly() {
        let src = r#"
type Order { id: Int, amount: Int }
type Status = Open | Closed
port audit_log(msg: Str) -> Unit
fn settle(o: Order) -> Int ! audit_log {
    o.amount + 1
}
always non_negative {
    1 >= 0
}
"#;
        let program = crate::v27_unified_direct_lower::lower_p1_source_direct(src)
            .expect("canonical P-1 source must lower to Program IR");
        let summary = check_p1_program_to_thir(&program, "")
            .expect("typed Program IR must pass P-1 Stage 3 THIR without relying on source text");
        assert_eq!(summary.zone, Eb2ExecutionZone::ZoneBDistM2);
        assert!(summary.loop_control_valid);
        assert_eq!(summary.effect_ports, vec!["audit_log".to_string()]);
        assert!(summary.diagnostics.is_empty());

        // Duplicate nominal type in Program IR must be caught via structured traversal.
        let mut dup_program = program.clone();
        dup_program.records.push(program.records[0].clone());
        let dup_errs = check_p1_program_to_thir(&dup_program, "")
            .expect_err("duplicate record in Program IR must fail with E-COH-OVERLAP");
        assert!(
            dup_errs.iter().any(|d| d.contains("E-COH-OVERLAP")),
            "expected E-COH-OVERLAP, got: {dup_errs:?}"
        );
    }

    #[test]
    fn test_p1_unit_zero_identity_helper_allows_zero_and_rejects_nonzero() {
        assert!(is_unit_zero_identity_compatible("USD", 0));
        assert!(is_unit_zero_identity_compatible("Meter", 0));
        assert!(is_unit_zero_identity_compatible("Second", 0));

        assert!(!is_unit_zero_identity_compatible("USD", 1));
        assert!(!is_unit_zero_identity_compatible("USD", 5));
        assert!(!is_unit_zero_identity_compatible("USD", -1));
        assert!(!is_unit_zero_identity_compatible("Meter", 10));
        assert!(!is_unit_zero_identity_compatible("Second", i128::MAX));
        assert!(!is_unit_zero_identity_compatible("", 0));
        assert!(!is_unit_zero_identity_compatible("   ", 0));
    }

    #[test]
    fn test_p1_zero_identity_unit_inference_accepts_zero_and_blocks_nonzero() {
        let valid_state_unit_src = r#"
            unit USD
            unit Escrow {
                buyer: USD = 0
                always buyer >= 0
            }
        "#;
        check_p1_source_to_thir(valid_state_unit_src)
            .expect("zero-identity `buyer: USD = 0` and `buyer >= 0` must pass");

        let valid_fn_unit_src = r#"
            unit USD
            unit Meter
            unit Second
            fn check_limits(buyer: USD, dist: Meter, elapsed: Second) -> Bool {
                buyer >= 0 && dist >= 0 && elapsed == 0
            }
            fn zero_usd() -> USD {
                0
            }
        "#;
        check_p1_source_to_thir(valid_fn_unit_src)
            .expect("zero-identity comparisons and return `0` for `unit T` must pass");

        let bad_add_src = r#"
            unit USD
            fn bad_add(buyer: USD) -> USD {
                buyer + 5
            }
        "#;
        let add_errs = check_p1_source_to_thir(bad_add_src)
            .expect_err("non-zero bare int `buyer + 5` must be rejected");
        assert!(
            add_errs.iter().any(|d| d.contains("E-TYP-UNIT-MISMATCH")),
            "expected E-TYP-UNIT-MISMATCH for `buyer + 5`, got: {add_errs:?}"
        );

        let bad_cmp_src = r#"
            unit USD
            fn bad_cmp(buyer: USD) -> Bool {
                buyer >= 10
            }
        "#;
        let cmp_errs = check_p1_source_to_thir(bad_cmp_src)
            .expect_err("non-zero bare int `buyer >= 10` must be rejected");
        assert!(
            cmp_errs.iter().any(|d| d.contains("E-TYP-UNIT-MISMATCH")),
            "expected E-TYP-UNIT-MISMATCH for `buyer >= 10`, got: {cmp_errs:?}"
        );

        let bad_init_src = r#"
            unit USD
            unit Escrow {
                buyer: USD = 5
                always buyer >= 0
            }
        "#;
        let init_errs = check_p1_source_to_thir(bad_init_src)
            .expect_err("non-zero bare int `buyer: USD = 5` must be rejected");
        assert!(
            init_errs.iter().any(|d| d.contains("E-TYP-UNIT-MISMATCH")),
            "expected E-TYP-UNIT-MISMATCH for `buyer: USD = 5`, got: {init_errs:?}"
        );
    }

    #[test]
    fn test_p1_host_ffi_port_name_segment_boundaries() {
        use super::is_host_ffi_port_name;
        assert!(!is_host_ffi_port_name("TrafficStats"));
        assert!(!is_host_ffi_port_name("GhostLedger"));
        assert!(!is_host_ffi_port_name("OfficeLedger"));
        assert!(!is_host_ffi_port_name("Localhost"));
        assert!(!is_host_ffi_port_name("traffic_stats"));
        assert!(!is_host_ffi_port_name("ghost_ledger"));

        assert!(is_host_ffi_port_name("HostFfi"));
        assert!(is_host_ffi_port_name("HostAdapter"));
        assert!(is_host_ffi_port_name("CFfi"));
        assert!(is_host_ffi_port_name("FFIAdapter"));
        assert!(is_host_ffi_port_name("ffi_bridge"));
        assert!(is_host_ffi_port_name("bridge_ffi"));
        assert!(is_host_ffi_port_name("host_exec"));
        assert!(is_host_ffi_port_name("app_host"));
        assert!(is_host_ffi_port_name("ffi"));
        assert!(is_host_ffi_port_name("host"));
    }
}
