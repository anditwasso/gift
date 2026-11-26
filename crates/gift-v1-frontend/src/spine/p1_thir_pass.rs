#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! P-1 Stage 3 Static Semantics & EB-2 Three-Zone Type/Effect Checker (`p1_thir_pass`).
//!
//! Extracted from `spine_stage3_thir.rs` so the P-1 strongly-typed IR checking
//! pipeline and `EB-2` three-zone classification live in a dedicated submodule,
//! re-exported verbatim by `spine_stage3_thir`.

use std::collections::BTreeSet;

use crate::{Block, Expr, Program, Span, Stmt, Type};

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
    LBrace,
    RBrace,
    LParen,
    Dot,
    Comma,
    DoubleColon,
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

fn tokenize_p1_source(source: &str) -> Vec<P1Tok> {
    let mut tokens = Vec::new();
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

        // Numeric literal (including decimal/SI suffixes such as `12.50d`, `500ms`)
        if b.is_ascii_digit() {
            let start_line = line;
            let start_col = col;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            if i < len
                && bytes[i] == b'.'
                && i + 1 < len
                && bytes[i + 1].is_ascii_digit()
            {
                i += 1;
                col += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
            }
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
                col += 1;
            }
            tokens.push(P1Tok {
                kind: P1TokKind::Other,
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

        let kind = match b {
            b'{' => P1TokKind::LBrace,
            b'}' => P1TokKind::RBrace,
            b'(' => P1TokKind::LParen,
            b'.' => P1TokKind::Dot,
            b',' => P1TokKind::Comma,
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

fn is_host_ffi_port_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("ffi") || lower.contains("host")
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
    declared_effects: &BTreeSet<String>,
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
    declared_effects: &BTreeSet<String>,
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
                && (declared_effects.contains(effect_name)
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
    let mut nominal_types: BTreeSet<String> = BTreeSet::new();
    for rec in &program.records {
        if !nominal_types.insert(rec.name.clone()) {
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
        if !nominal_types.insert(en.name.clone()) {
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
    let mut declared_effects: BTreeSet<String> = BTreeSet::new();
    for eff in &program.effects {
        declared_effects.insert(eff.name.clone());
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
    //    `decide` hole counting, and raw FFI/unsafe/pointer syntax checks.
    let tokens = tokenize_p1_source(source);
    let mut scopes: Vec<P1ScopeKind> = Vec::new();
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
            P1TokKind::LParen
            | P1TokKind::Dot
            | P1TokKind::Comma
            | P1TokKind::DoubleColon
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
    use super::{P1ThirCheckSummary, check_p1_program_to_thir, check_p1_source_to_thir};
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
}
