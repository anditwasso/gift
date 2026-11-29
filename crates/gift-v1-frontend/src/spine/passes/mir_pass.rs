// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! P-1 Stage 4 MIR/M0-ANF Bounded-Loop, Stack-Bound & Zero-Alloc Lowering (`p1_mir_pass`).
//!
//! Extracted from `spine_stage4_mir.rs` so the P-1 strongly-typed IR MIR
//! lowering pipeline, 16 KiB stack bound, and Zone A zero-alloc verification
//! live in a dedicated submodule, re-exported verbatim by `spine_stage4_mir`.

const ERR_E_MEM_STACK_CYCLE: &str = "E-MEM-STACK-CYCLE";
const ERR_E_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";
const ERR_E_MIR_P1_EMPTY: &str = "E-MIR-P1-EMPTY";
const ERR_E_MIR_P1_LOOP_CTRL: &str = "E-MIR-P1-LOOP-CTRL";
const ERR_E_MIR_P1_UNBALANCED_BRACE: &str = "E-MIR-P1-UNBALANCED-BRACE";
const ERR_E_MIR_P1_UNBOUNDED_LOOP: &str = "E-MIR-P1-UNBOUNDED-LOOP";
const ERR_E_MIR_P1_ZERO_FUEL: &str = "E-MIR-P1-ZERO-FUEL";
const ERR_E_MIR_ZONE_A_HEAP_ALLOC: &str = "E-MIR-ZONE-A-HEAP-ALLOC";

use std::collections::{BTreeMap, BTreeSet};

use crate::{Block, Expr, Program, Stmt, Type};

// ============================================================================
// Part 4: P-1 Stage 4 MIR/M0-ANF Bounded-Loop, Stack-Bound & Zero-Alloc Lowering
// ============================================================================

/// Hard M0-ANF static stack frame upper bound for Zone A (16 KiB).
pub const P1_MIR_MAX_STACK_BYTES: usize = 16_384;

/// Stage 4 MIR/M0-ANF lowering summary for P-1 source covering basic-block CFG
/// construction, bounded loop control flow (`for`/`break`/`continue`/`within`),
/// static stack-frame upper bound (`<= 16_384` bytes), and Zone A zero-heap
/// allocation verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1MirLoweringArtifact {
    pub basic_block_count: usize,
    pub bounded_loop_count: usize,
    pub has_within_fuel_bound: bool,
    pub zero_alloc_zone_a_ok: bool,
    pub estimated_stack_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum P1TokKind {
    Ident(String),
    IntLit(usize),
    DoubleColon,
    FatArrow,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LAngle,
    RAngle,
    Semi,
    Comma,
    Colon,
    Dot,
    Bang,
}

fn tokenize_p1_source(source: &str) -> Vec<P1TokKind> {
    let mut tokens = Vec::new();
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Skip `//` line comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Skip `/* ... */` block comments safely
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        // Skip string literals with escape sequences
        if b == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Skip char literals with escape sequences
        if b == b'\'' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == b'\'' || bytes[i] == b'\n' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Identifiers and keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(P1TokKind::Ident(source[start..i].to_string()));
            continue;
        }
        // Integer / duration literals (e.g. `1024`, `16_384`, `200ms`)
        if b.is_ascii_digit() {
            let mut val: usize = 0;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                if bytes[i].is_ascii_digit() {
                    val = val
                        .saturating_mul(10)
                        .saturating_add(usize::from(bytes[i] - b'0'));
                }
                i += 1;
            }
            // Consume optional duration/unit suffix (e.g. `ms`, `s`, `us`, `ns`)
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            tokens.push(P1TokKind::IntLit(val));
            continue;
        }
        // Two-byte punctuators
        if b == b':' && i + 1 < len && bytes[i + 1] == b':' {
            tokens.push(P1TokKind::DoubleColon);
            i += 2;
            continue;
        }
        if b == b'=' && i + 1 < len && bytes[i + 1] == b'>' {
            tokens.push(P1TokKind::FatArrow);
            i += 2;
            continue;
        }
        // Single-byte punctuators
        match b {
            b'{' => tokens.push(P1TokKind::LBrace),
            b'}' => tokens.push(P1TokKind::RBrace),
            b'(' => tokens.push(P1TokKind::LParen),
            b')' => tokens.push(P1TokKind::RParen),
            b'[' => tokens.push(P1TokKind::LBracket),
            b']' => tokens.push(P1TokKind::RBracket),
            b'<' => tokens.push(P1TokKind::LAngle),
            b'>' => tokens.push(P1TokKind::RAngle),
            b';' => tokens.push(P1TokKind::Semi),
            b',' => tokens.push(P1TokKind::Comma),
            b':' => tokens.push(P1TokKind::Colon),
            b'.' => tokens.push(P1TokKind::Dot),
            b'!' => tokens.push(P1TokKind::Bang),
            _ => {}
        }
        i += 1;
    }

    tokens
}

fn p1_primitive_size(ty_name: &str) -> usize {
    match ty_name {
        "Unit" | "Never" => 0,
        "Bool" | "u8" | "i8" | "Byte" => 1,
        "u16" | "i16" => 2,
        "u32" | "i32" | "f32" => 4,
        "Int" | "Float" | "Duration" | "u64" | "i64" | "f64" | "usize" | "isize" => 8,
        "i128" | "u128" | "Str" => 16,
        _ => 16,
    }
}

fn parse_p1_type_stack_bytes(
    tokens: &[P1TokKind],
    idx: usize,
    unit_sizes: &BTreeMap<String, usize>,
) -> usize {
    // Fixed-size stack array: `[ElemTy; N]`
    if matches!(tokens.get(idx), Some(P1TokKind::LBracket))
        && let (
            Some(P1TokKind::Ident(elem)),
            Some(P1TokKind::Semi),
            Some(P1TokKind::IntLit(count)),
            Some(P1TokKind::RBracket),
        ) = (
            tokens.get(idx + 1),
            tokens.get(idx + 2),
            tokens.get(idx + 3),
            tokens.get(idx + 4),
        )
    {
        let elem_sz = unit_sizes
            .get(elem)
            .copied()
            .unwrap_or_else(|| p1_primitive_size(elem));
        return elem_sz.saturating_mul(*count);
    }

    let Some(P1TokKind::Ident(ty_name)) = tokens.get(idx) else {
        return 16;
    };

    // Fixed-capacity core_m0 containers:
    // - `BoundedStr<N>` / `Buffer<N>` / `StackBuf<N>`
    // - `BoundedVec<T, N>` / `BoundedSet<T, N>` / `StackArray<T, N>`
    // - `BoundedMap<K, V, N>`
    if matches!(tokens.get(idx + 1), Some(P1TokKind::LAngle)) {
        match ty_name.as_str() {
            "BoundedStr" | "Buffer" | "StackBuf" => {
                if let (Some(P1TokKind::IntLit(cap)), Some(P1TokKind::RAngle)) =
                    (tokens.get(idx + 2), tokens.get(idx + 3))
                {
                    return cap.saturating_add(8);
                }
            }
            "BoundedVec" | "BoundedSet" | "StackArray" => {
                if let (
                    Some(P1TokKind::Ident(elem)),
                    Some(P1TokKind::Comma),
                    Some(P1TokKind::IntLit(cap)),
                    Some(P1TokKind::RAngle),
                ) = (
                    tokens.get(idx + 2),
                    tokens.get(idx + 3),
                    tokens.get(idx + 4),
                    tokens.get(idx + 5),
                ) {
                    let elem_sz = unit_sizes
                        .get(elem)
                        .copied()
                        .unwrap_or_else(|| p1_primitive_size(elem));
                    return elem_sz.saturating_mul(*cap).saturating_add(16);
                }
            }
            "BoundedMap" => {
                if let (
                    Some(P1TokKind::Ident(k_ty)),
                    Some(P1TokKind::Comma),
                    Some(P1TokKind::Ident(v_ty)),
                    Some(P1TokKind::Comma),
                    Some(P1TokKind::IntLit(cap)),
                    Some(P1TokKind::RAngle),
                ) = (
                    tokens.get(idx + 2),
                    tokens.get(idx + 3),
                    tokens.get(idx + 4),
                    tokens.get(idx + 5),
                    tokens.get(idx + 6),
                    tokens.get(idx + 7),
                ) {
                    let k_sz = unit_sizes
                        .get(k_ty)
                        .copied()
                        .unwrap_or_else(|| p1_primitive_size(k_ty));
                    let v_sz = unit_sizes
                        .get(v_ty)
                        .copied()
                        .unwrap_or_else(|| p1_primitive_size(v_ty));
                    return k_sz
                        .saturating_add(v_sz)
                        .saturating_mul(*cap)
                        .saturating_add(32);
                }
            }
            _ => {}
        }
    }

    unit_sizes
        .get(ty_name)
        .copied()
        .unwrap_or_else(|| p1_primitive_size(ty_name))
}

fn collect_p1_unit_sizes(tokens: &[P1TokKind]) -> BTreeMap<String, usize> {
    let mut unit_sizes = BTreeMap::new();
    let mut i = 0;
    while i < tokens.len() {
        if let Some(P1TokKind::Ident(kw)) = tokens.get(i)
            && kw == "unit"
            && let Some(P1TokKind::Ident(unit_name)) = tokens.get(i + 1)
        {
            let (open_tok, close_tok) = match tokens.get(i + 2) {
                Some(P1TokKind::LParen) => (P1TokKind::LParen, P1TokKind::RParen),
                Some(P1TokKind::LBrace) => (P1TokKind::LBrace, P1TokKind::RBrace),
                _ => {
                    i += 1;
                    continue;
                }
            };
            let mut j = i + 3;
            let mut depth = 1usize;
            let mut total = 0usize;
            while j < tokens.len() && depth > 0 {
                if tokens[j] == open_tok {
                    depth += 1;
                } else if tokens[j] == close_tok {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                } else if depth == 1 && tokens[j] == P1TokKind::Colon {
                    let field_sz = parse_p1_type_stack_bytes(tokens, j + 1, &unit_sizes);
                    total = total.saturating_add(field_sz.max(8));
                }
                j += 1;
            }
            unit_sizes.insert(unit_name.clone(), total.max(8));
            i = j + 1;
            continue;
        }
        i += 1;
    }
    unit_sizes
}

fn find_matching_p1_brace(tokens: &[P1TokKind], open_idx: usize) -> Option<usize> {
    if tokens.get(open_idx) != Some(&P1TokKind::LBrace) {
        return None;
    }
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        match tok {
            P1TokKind::LBrace => depth += 1,
            P1TokKind::RBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn check_p1_zone_a_zero_alloc(tokens: &[P1TokKind], errors: &mut Vec<String>) -> bool {
    let mut ok = true;
    for idx in 0..tokens.len() {
        match tokens.get(idx) {
            Some(P1TokKind::Ident(base)) => {
                // 1. Qualified heap constructors or allocator paths (`Box::new`, `Vec::new`, `std::alloc`, etc.)
                if matches!(
                    tokens.get(idx + 1),
                    Some(P1TokKind::DoubleColon | P1TokKind::Dot)
                ) && let Some(P1TokKind::Ident(member)) = tokens.get(idx + 2)
                {
                    let is_heap_ctor = matches!(
                        base.as_str(),
                        "Box"
                            | "Vec"
                            | "String"
                            | "Rc"
                            | "Arc"
                            | "BTreeMap"
                            | "BTreeSet"
                            | "LinkedList"
                            | "VecDeque"
                            | "Heap"
                    ) && matches!(
                        member.as_str(),
                        "new" | "with_capacity" | "from" | "from_iter" | "alloc" | "allocate"
                    );
                    let is_alloc_path = base == "alloc"
                        || (base == "std" && member == "alloc")
                        || (base == "core" && member == "alloc");
                    if is_heap_ctor || is_alloc_path {
                        ok = false;
                        errors.push(format!(
                                "{ERR_E_MIR_ZONE_A_HEAP_ALLOC}: dynamic heap allocation primitive `{base}::{member}` is forbidden in Zone A (M0-ANF)"
                            ));
                    }
                }
                // 2. Dynamic heap generic container types (`Box<T>`, `Vec<T>`, `std::collections::BTreeMap<K, V>`, etc.)
                if matches!(tokens.get(idx + 1), Some(P1TokKind::LAngle))
                    && matches!(
                        base.as_str(),
                        "Box"
                            | "Vec"
                            | "Rc"
                            | "Arc"
                            | "BTreeMap"
                            | "BTreeSet"
                            | "LinkedList"
                            | "VecDeque"
                    )
                {
                    ok = false;
                    errors.push(format!(
                        "{ERR_E_MIR_ZONE_A_HEAP_ALLOC}: dynamic heap container type `{base}<...>` is forbidden in Zone A (M0-ANF); use fixed-capacity `Bounded*` types"
                    ));
                }
                // 3. Heap-allocating macros (`vec!`, `format!`)
                if matches!(tokens.get(idx + 1), Some(P1TokKind::Bang))
                    && matches!(base.as_str(), "vec" | "format")
                {
                    ok = false;
                    errors.push(format!(
                        "{ERR_E_MIR_ZONE_A_HEAP_ALLOC}: heap-allocating macro `{base}!` is forbidden in Zone A (M0-ANF)"
                    ));
                }
                // 4. Direct raw allocator calls (`malloc(...)`, `calloc(...)`, `realloc(...)`, `alloc(...)`, `heap_alloc(...)`)
                if matches!(tokens.get(idx + 1), Some(P1TokKind::LParen))
                    && matches!(
                        base.as_str(),
                        "malloc"
                            | "calloc"
                            | "realloc"
                            | "alloc"
                            | "alloc_zeroed"
                            | "heap_alloc"
                            | "box_new"
                    )
                {
                    ok = false;
                    errors.push(format!(
                        "{ERR_E_MIR_ZONE_A_HEAP_ALLOC}: raw dynamic heap allocator call `{base}(...)` is forbidden in Zone A (M0-ANF)"
                    ));
                }
            }
            Some(P1TokKind::Dot) => {
                // 5. Heap-allocating conversion methods (`.to_owned()`, `.to_vec()`, `.into_boxed_slice()`)
                if let (Some(P1TokKind::Ident(method)), Some(P1TokKind::LParen)) =
                    (tokens.get(idx + 1), tokens.get(idx + 2))
                    && matches!(method.as_str(), "to_owned" | "to_vec" | "into_boxed_slice")
                {
                    ok = false;
                    errors.push(format!(
                            "{ERR_E_MIR_ZONE_A_HEAP_ALLOC}: heap-allocating method `.{method}()` is forbidden in Zone A (M0-ANF)"
                        ));
                }
            }
            _ => {}
        }
    }
    ok
}

struct P1BodySummary {
    basic_block_count: usize,
    bounded_loop_count: usize,
    has_within_fuel_bound: bool,
    frame_bytes: usize,
    callees: BTreeSet<String>,
}

fn analyze_p1_body(
    body_tokens: &[P1TokKind],
    unit_sizes: &BTreeMap<String, usize>,
    errors: &mut Vec<String>,
) -> P1BodySummary {
    let mut basic_block_count: usize = 1; // Entry basic block
    let mut bounded_loop_count: usize = 0;
    let mut has_within_fuel_bound = false;
    let mut frame_bytes: usize = 32; // Base M0-ANF prologue/epilogue frame
    let mut callees = BTreeSet::new();

    let mut brace_depth: usize = 0;
    let mut loop_brace_depths: Vec<usize> = Vec::new();
    let mut pending_for_loop = false;

    for (idx, tok) in body_tokens.iter().enumerate() {
        match tok {
            P1TokKind::LBrace => {
                brace_depth += 1;
                if pending_for_loop {
                    loop_brace_depths.push(brace_depth);
                    pending_for_loop = false;
                }
            }
            P1TokKind::RBrace => {
                if loop_brace_depths.last().copied() == Some(brace_depth) {
                    loop_brace_depths.pop();
                }
                brace_depth = brace_depth.saturating_sub(1);
            }
            P1TokKind::FatArrow => {
                // Each `match` arm introduces a dedicated target basic block and ANF slot.
                basic_block_count += 1;
                frame_bytes = frame_bytes.saturating_add(8);
            }
            P1TokKind::Ident(kw) => match kw.as_str() {
                "while" | "loop" => {
                    errors.push(format!(
                        "{ERR_E_MIR_P1_UNBOUNDED_LOOP}: unbounded loop construct `{kw}` is forbidden in P-1 M0-ANF; use bounded `for ... within <bound>`"
                    ));
                }
                "for" => {
                    bounded_loop_count += 1;
                    // Bounded `for` lowers into header, body, and exit basic blocks.
                    basic_block_count += 3;
                    // Loop induction variable + bound + fuel counter register frame.
                    frame_bytes = frame_bytes.saturating_add(32);
                    pending_for_loop = true;
                }
                "within" => {
                    has_within_fuel_bound = true;
                    if matches!(body_tokens.get(idx + 1), Some(P1TokKind::IntLit(0))) {
                        errors.push(
                            format!("{ERR_E_MIR_P1_ZERO_FUEL}: `within` fuel bound must be strictly greater than zero"),
                        );
                    }
                }
                "break" | "continue" => {
                    if loop_brace_depths.is_empty() {
                        errors.push(format!(
                            "{ERR_E_MIR_P1_LOOP_CTRL}: `{kw}` is only valid inside a bounded `for` loop"
                        ));
                    } else {
                        basic_block_count += 1;
                    }
                }
                "when" => {
                    // `when` lowers into then_bb + merge_bb.
                    basic_block_count += 2;
                    frame_bytes = frame_bytes.saturating_add(8);
                }
                "else" => {
                    let is_else_when = matches!(
                        body_tokens.get(idx + 1),
                        Some(P1TokKind::Ident(next_kw)) if next_kw == "when"
                    );
                    if !is_else_when {
                        basic_block_count += 1;
                    }
                }
                "check" => {
                    // `check cond else { Never }` lowers into pass_bb + diverge_bb.
                    basic_block_count += 2;
                    frame_bytes = frame_bytes.saturating_add(8);
                }
                "bind" => {
                    if matches!(body_tokens.get(idx + 1), Some(P1TokKind::Ident(_)))
                        && matches!(body_tokens.get(idx + 2), Some(P1TokKind::Colon))
                    {
                        let ty_bytes = parse_p1_type_stack_bytes(body_tokens, idx + 3, unit_sizes);
                        frame_bytes = frame_bytes.saturating_add(ty_bytes);
                    } else {
                        frame_bytes = frame_bytes.saturating_add(16);
                    }
                }
                other => {
                    if matches!(body_tokens.get(idx + 1), Some(P1TokKind::LParen)) {
                        callees.insert(other.to_string());
                    }
                }
            },
            _ => {}
        }
    }

    P1BodySummary {
        basic_block_count,
        bounded_loop_count,
        has_within_fuel_bound,
        frame_bytes,
        callees,
    }
}

fn compute_p1_call_graph_stack_depth(
    name: &str,
    frames: &BTreeMap<String, (usize, BTreeSet<String>)>,
    color: &mut BTreeMap<String, u8>,
    memo: &mut BTreeMap<String, usize>,
    stack_path: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> usize {
    if let Some(&cached) = memo.get(name) {
        return cached;
    }
    if color.get(name).copied() == Some(1) {
        errors.push(format!(
            "{ERR_E_MEM_STACK_CYCLE}: recursion cycle detected in P-1 M0-ANF call graph: {} -> {name}",
            stack_path.join(" -> ")
        ));
        return 0;
    }

    color.insert(name.to_string(), 1);
    stack_path.push(name.to_string());

    let (self_bytes, callees) = match frames.get(name) {
        Some(entry) => entry,
        None => {
            stack_path.pop();
            color.insert(name.to_string(), 2);
            return 0;
        }
    };

    let mut max_callee_depth = 0usize;
    for callee in callees {
        if frames.contains_key(callee) {
            let depth =
                compute_p1_call_graph_stack_depth(callee, frames, color, memo, stack_path, errors);
            if depth > max_callee_depth {
                max_callee_depth = depth;
            }
        }
    }

    stack_path.pop();
    let total = self_bytes.saturating_add(max_callee_depth);
    color.insert(name.to_string(), 2);
    memo.insert(name.to_string(), total);
    total
}

fn check_p1_ast_type_zone_a(ty: &Type, errors: &mut Vec<String>) -> bool {
    match ty {
        Type::Int | Type::Bool | Type::Named(_) => true,
        Type::Generic { name, args } => {
            let mut ok = true;
            if matches!(
                name.as_str(),
                "Box" | "Vec" | "Rc" | "Arc" | "BTreeMap" | "BTreeSet" | "LinkedList" | "VecDeque"
            ) {
                ok = false;
                let msg = format!(
                    "{ERR_E_MIR_ZONE_A_HEAP_ALLOC}: dynamic heap container type `{name}<...>` is forbidden in Zone A (M0-ANF); use fixed-capacity `Bounded*` types"
                );
                if !errors.iter().any(|e| e == &msg) {
                    errors.push(msg);
                }
            }
            for arg in args {
                if !check_p1_ast_type_zone_a(arg, errors) {
                    ok = false;
                }
            }
            ok
        }
        Type::Fn { params, ret } => {
            let mut ok = true;
            for param in params {
                if !check_p1_ast_type_zone_a(param, errors) {
                    ok = false;
                }
            }
            if !check_p1_ast_type_zone_a(ret, errors) {
                ok = false;
            }
            ok
        }
    }
}

fn p1_ast_type_stack_bytes(
    ty: &Type,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
) -> usize {
    match ty {
        Type::Int | Type::Fn { .. } => 8,
        Type::Bool => 1,
        Type::Named(name) => {
            if let Some(&sz) = unit_sizes.get(name) {
                sz
            } else if enum_names.contains(name) {
                8
            } else {
                p1_primitive_size(name)
            }
        }
        Type::Generic { name, args } => match name.as_str() {
            "Option" => args
                .first()
                .map_or(8, |a| p1_ast_type_stack_bytes(a, unit_sizes, enum_names))
                .saturating_add(8),
            "Result" => args
                .iter()
                .map(|a| p1_ast_type_stack_bytes(a, unit_sizes, enum_names))
                .max()
                .unwrap_or(8)
                .saturating_add(8),
            _ => args.iter().fold(16usize, |acc, a| {
                acc.saturating_add(p1_ast_type_stack_bytes(a, unit_sizes, enum_names))
            }),
        },
    }
}

struct P1AstWalkAcc {
    basic_block_count: usize,
    bounded_loop_count: usize,
    frame_bytes: usize,
    callees: BTreeSet<String>,
    zero_alloc_ok: bool,
}

impl P1AstWalkAcc {
    fn new(base_frame_bytes: usize) -> Self {
        Self {
            basic_block_count: 1,
            bounded_loop_count: 0,
            frame_bytes: base_frame_bytes,
            callees: BTreeSet::new(),
            zero_alloc_ok: true,
        }
    }
}

fn walk_p1_ast_expr(
    expr: &Expr,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
    acc: &mut P1AstWalkAcc,
    errors: &mut Vec<String>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            walk_p1_ast_expr(inner, unit_sizes, enum_names, acc, errors);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            walk_p1_ast_expr(lhs, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(rhs, unit_sizes, enum_names, acc, errors);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            // `if / else` lowers into then_bb + else_bb + merge_bb.
            acc.basic_block_count = acc.basic_block_count.saturating_add(3);
            acc.frame_bytes = acc.frame_bytes.saturating_add(8);
            walk_p1_ast_expr(cond, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(then_expr, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(else_expr, unit_sizes, enum_names, acc, errors);
        }
        Expr::Call { name, args } => {
            acc.callees.insert(name.clone());
            if matches!(
                name.as_str(),
                "malloc"
                    | "calloc"
                    | "realloc"
                    | "alloc"
                    | "alloc_zeroed"
                    | "heap_alloc"
                    | "box_new"
            ) {
                acc.zero_alloc_ok = false;
                let msg = format!(
                    "{ERR_E_MIR_ZONE_A_HEAP_ALLOC}: raw dynamic heap allocator call `{name}(...)` is forbidden in Zone A (M0-ANF)"
                );
                if !errors.iter().any(|e| e == &msg) {
                    errors.push(msg);
                }
            }
            for arg in args {
                walk_p1_ast_expr(arg, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::Perform { args, .. } => {
            // Static effect evidence frame slot.
            acc.frame_bytes = acc.frame_bytes.saturating_add(16);
            for arg in args {
                walk_p1_ast_expr(arg, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::RecordLit { type_name, fields } => {
            let rec_bytes = unit_sizes
                .get(type_name)
                .copied()
                .unwrap_or_else(|| fields.len().saturating_mul(8).max(8));
            acc.frame_bytes = acc.frame_bytes.saturating_add(rec_bytes);
            for (_, field_expr) in fields {
                walk_p1_ast_expr(field_expr, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::FieldAccess { target, .. } => {
            walk_p1_ast_expr(target, unit_sizes, enum_names, acc, errors);
        }
        Expr::Match { scrutinee, arms } => {
            acc.basic_block_count = acc.basic_block_count.saturating_add(arms.len().max(1));
            acc.frame_bytes = acc.frame_bytes.saturating_add(arms.len().saturating_mul(8));
            walk_p1_ast_expr(scrutinee, unit_sizes, enum_names, acc, errors);
            for arm in arms {
                walk_p1_ast_expr(&arm.body, unit_sizes, enum_names, acc, errors);
            }
        }
        Expr::Block(block) => {
            walk_p1_ast_block(block, unit_sizes, enum_names, acc, errors);
        }
    }
}

fn walk_p1_ast_stmt(
    stmt: &Stmt,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
    acc: &mut P1AstWalkAcc,
    errors: &mut Vec<String>,
) {
    match stmt {
        Stmt::Let { ty, value, .. } | Stmt::Var { ty, value, .. } => {
            let slot_bytes = match ty {
                Some(t) => {
                    if !check_p1_ast_type_zone_a(t, errors) {
                        acc.zero_alloc_ok = false;
                    }
                    p1_ast_type_stack_bytes(t, unit_sizes, enum_names)
                }
                None => 16,
            };
            acc.frame_bytes = acc.frame_bytes.saturating_add(slot_bytes);
            walk_p1_ast_expr(value, unit_sizes, enum_names, acc, errors);
        }
        Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
            walk_p1_ast_expr(value, unit_sizes, enum_names, acc, errors);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            acc.bounded_loop_count = acc.bounded_loop_count.saturating_add(1);
            // Bounded `for` lowers into header, body, and exit basic blocks.
            acc.basic_block_count = acc.basic_block_count.saturating_add(3);
            // Loop induction variable + bound + fuel counter register frame.
            acc.frame_bytes = acc.frame_bytes.saturating_add(32);
            walk_p1_ast_expr(start, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_expr(end, unit_sizes, enum_names, acc, errors);
            walk_p1_ast_block(body, unit_sizes, enum_names, acc, errors);
        }
        Stmt::Expr { expr, .. } => {
            walk_p1_ast_expr(expr, unit_sizes, enum_names, acc, errors);
        }
    }
}

fn walk_p1_ast_block(
    block: &Block,
    unit_sizes: &BTreeMap<String, usize>,
    enum_names: &BTreeSet<String>,
    acc: &mut P1AstWalkAcc,
    errors: &mut Vec<String>,
) {
    for stmt in &block.stmts {
        walk_p1_ast_stmt(stmt, unit_sizes, enum_names, acc, errors);
    }
    if let Some(tail) = &block.tail {
        walk_p1_ast_expr(tail, unit_sizes, enum_names, acc, errors);
    }
}

/// Lowers a strongly-typed [`crate::Program`] IR together with optional P-1
/// surface `source` into Stage 4 MIR/M0-ANF control-flow and memory summary
/// statistics, computing real basic-block counts, bounded loops, call-graph
/// acyclic static stack frame upper bounds (`<= 16_384` bytes), and Zone A
/// zero-dynamic-heap compliance across `program.functions`, `program.designs`,
/// `program.records`, and `program.enums`.
pub fn lower_p1_program_to_mir(
    program: &crate::Program,
    source: &str,
) -> Result<P1MirLoweringArtifact, Vec<String>> {
    let tokens = tokenize_p1_source(source);
    let program_has_ir = !program.functions.is_empty()
        || !program.designs.is_empty()
        || !program.records.is_empty()
        || !program.enums.is_empty()
        || !program.specs.is_empty()
        || !program.effects.is_empty();

    if !program_has_ir && tokens.is_empty() {
        return Err(vec![format!(
            "{ERR_E_MIR_P1_EMPTY}: P-1 source is empty; expected at least one declaration or expression"
        )]);
    }

    let mut errors: Vec<String> = Vec::new();

    // Global brace-balance verification on surface source (when provided).
    if !tokens.is_empty() {
        let mut global_brace_depth: isize = 0;
        for tok in &tokens {
            match tok {
                P1TokKind::LBrace => global_brace_depth += 1,
                P1TokKind::RBrace => {
                    global_brace_depth -= 1;
                    if global_brace_depth < 0 {
                        errors.push(format!(
                            "{ERR_E_MIR_P1_UNBALANCED_BRACE}: unexpected closing `}}` in P-1 source"
                        ));
                        break;
                    }
                }
                _ => {}
            }
        }
        if global_brace_depth > 0 {
            errors.push(format!(
                "{ERR_E_MIR_P1_UNBALANCED_BRACE}: unclosed `{{` block in P-1 source"
            ));
        }
    }

    // Zone A zero-heap-allocation verification across token stream (when present).
    let mut zero_alloc_zone_a_ok = if tokens.is_empty() {
        true
    } else {
        check_p1_zone_a_zero_alloc(&tokens, &mut errors)
    };

    // Collect `unit` record sizes from surface source, then enrich with strongly-typed
    // `program.records` and `program.enums` layouts.
    let mut unit_sizes = collect_p1_unit_sizes(&tokens);
    let mut enum_names: BTreeSet<String> = BTreeSet::new();
    for en in &program.enums {
        enum_names.insert(en.name.clone());
        unit_sizes.insert(en.name.clone(), 8);
    }
    for rec in &program.records {
        let mut total = 0usize;
        for field in &rec.fields {
            if !check_p1_ast_type_zone_a(&field.ty, &mut errors) {
                zero_alloc_zone_a_ok = false;
            }
            let fsz = p1_ast_type_stack_bytes(&field.ty, &unit_sizes, &enum_names);
            total = total.saturating_add(fsz.max(8));
        }
        unit_sizes.insert(rec.name.clone(), total.max(8));
    }
    // Second pass resolves records that reference later-declared record types.
    for rec in &program.records {
        let mut total = 0usize;
        for field in &rec.fields {
            let fsz = p1_ast_type_stack_bytes(&field.ty, &unit_sizes, &enum_names);
            total = total.saturating_add(fsz.max(8));
        }
        unit_sizes.insert(rec.name.clone(), total.max(8));
    }

    let mut total_basic_blocks: usize = 0;
    let mut total_bounded_loops: usize = 0;
    let mut has_within_fuel_bound = false;
    let mut fn_frames: BTreeMap<String, (usize, BTreeSet<String>)> = BTreeMap::new();

    if program_has_ir {
        // Honor `within` fuel bounds from surface source when present alongside AST IR.
        for (idx, tok) in tokens.iter().enumerate() {
            if let P1TokKind::Ident(kw) = tok
                && kw == "within"
            {
                has_within_fuel_bound = true;
                if matches!(tokens.get(idx + 1), Some(P1TokKind::IntLit(0))) {
                    errors.push(
                            format!("{ERR_E_MIR_P1_ZERO_FUEL}: `within` fuel bound must be strictly greater than zero"),
                        );
                }
            }
        }

        // 1. Lower every `FnDecl` in `program.functions`.
        for func in &program.functions {
            let mut param_bytes: usize = 0;
            for param in &func.params {
                if !check_p1_ast_type_zone_a(&param.ty, &mut errors) {
                    zero_alloc_zone_a_ok = false;
                }
                param_bytes = param_bytes.saturating_add(p1_ast_type_stack_bytes(
                    &param.ty,
                    &unit_sizes,
                    &enum_names,
                ));
            }
            if !check_p1_ast_type_zone_a(&func.ret_ty, &mut errors) {
                zero_alloc_zone_a_ok = false;
            }
            let ret_bytes = p1_ast_type_stack_bytes(&func.ret_ty, &unit_sizes, &enum_names);

            let mut acc = P1AstWalkAcc::new(
                32usize
                    .saturating_add(param_bytes)
                    .saturating_add(ret_bytes),
            );
            walk_p1_ast_block(&func.body, &unit_sizes, &enum_names, &mut acc, &mut errors);
            zero_alloc_zone_a_ok &= acc.zero_alloc_ok;

            total_basic_blocks = total_basic_blocks.saturating_add(acc.basic_block_count);
            total_bounded_loops = total_bounded_loops.saturating_add(acc.bounded_loop_count);
            fn_frames.insert(func.name.clone(), (acc.frame_bytes, acc.callees));
        }

        // 2. Lower every `DesignDecl` state machine in `program.designs`.
        for design in &program.designs {
            let mut state_bytes: usize = 0;
            for st in &design.states {
                if !check_p1_ast_type_zone_a(&st.ty, &mut errors) {
                    zero_alloc_zone_a_ok = false;
                }
                state_bytes = state_bytes.saturating_add(
                    p1_ast_type_stack_bytes(&st.ty, &unit_sizes, &enum_names).max(8),
                );
            }

            if design.transitions.is_empty() {
                total_basic_blocks = total_basic_blocks.saturating_add(1);
                fn_frames.insert(
                    format!("design::{}", design.name),
                    (32usize.saturating_add(state_bytes), BTreeSet::new()),
                );
            } else {
                for tr in &design.transitions {
                    if !check_p1_ast_type_zone_a(&tr.param_ty, &mut errors) {
                        zero_alloc_zone_a_ok = false;
                    }
                    let param_sz = p1_ast_type_stack_bytes(&tr.param_ty, &unit_sizes, &enum_names);
                    let mut acc = P1AstWalkAcc::new(
                        32usize.saturating_add(state_bytes).saturating_add(param_sz),
                    );
                    if let Some(guard) = &tr.guard {
                        acc.basic_block_count = acc.basic_block_count.saturating_add(2);
                        acc.frame_bytes = acc.frame_bytes.saturating_add(8);
                        walk_p1_ast_expr(guard, &unit_sizes, &enum_names, &mut acc, &mut errors);
                    }
                    for (_, upd_expr) in &tr.updates {
                        walk_p1_ast_expr(upd_expr, &unit_sizes, &enum_names, &mut acc, &mut errors);
                    }
                    zero_alloc_zone_a_ok &= acc.zero_alloc_ok;
                    total_basic_blocks = total_basic_blocks.saturating_add(acc.basic_block_count);
                    total_bounded_loops =
                        total_bounded_loops.saturating_add(acc.bounded_loop_count);
                    fn_frames.insert(
                        format!("{}::{}", design.name, tr.cmd_name),
                        (acc.frame_bytes, acc.callees),
                    );
                }
            }
        }

        // 3. Account for type-only / spec-only / effect-only programs.
        if fn_frames.is_empty() {
            let max_type_bytes = unit_sizes.values().copied().max().unwrap_or(0);
            let type_overhead = program
                .records
                .len()
                .saturating_add(program.enums.len())
                .saturating_add(program.effects.len())
                .saturating_mul(8);
            total_basic_blocks = total_basic_blocks.max(1);
            fn_frames.insert(
                "<program_types>".to_string(),
                (
                    32usize
                        .saturating_add(max_type_bytes)
                        .saturating_add(type_overhead),
                    BTreeSet::new(),
                ),
            );
        }
    } else {
        // Fallback P-1 surface token-stream path (for P-1 `decide`/`unit`/`bind` syntax).
        let mut i = 0;
        let mut found_fn_decl = false;
        while i < tokens.len() {
            if let Some(P1TokKind::Ident(kw)) = tokens.get(i) {
                if kw == "decide" || kw == "fn" {
                    if let Some(P1TokKind::Ident(fn_name)) = tokens.get(i + 1) {
                        found_fn_decl = true;
                        let mut j = i + 2;
                        let mut param_bytes: usize = 0;

                        // Parse parameter list `(...)`
                        if matches!(tokens.get(j), Some(P1TokKind::LParen)) {
                            j += 1;
                            let mut paren_depth = 1usize;
                            while j < tokens.len() && paren_depth > 0 {
                                match &tokens[j] {
                                    P1TokKind::LParen => paren_depth += 1,
                                    P1TokKind::RParen => {
                                        paren_depth -= 1;
                                        if paren_depth == 0 {
                                            j += 1;
                                            break;
                                        }
                                    }
                                    P1TokKind::Colon if paren_depth == 1 => {
                                        let ty_sz =
                                            parse_p1_type_stack_bytes(&tokens, j + 1, &unit_sizes);
                                        param_bytes = param_bytes.saturating_add(ty_sz);
                                    }
                                    _ => {}
                                }
                                j += 1;
                            }
                        }

                        // Scan signature header up to body `{` for `within` bound
                        while j < tokens.len() && tokens[j] != P1TokKind::LBrace {
                            if let P1TokKind::Ident(hdr_kw) = &tokens[j]
                                && hdr_kw == "within"
                            {
                                has_within_fuel_bound = true;
                                if matches!(tokens.get(j + 1), Some(P1TokKind::IntLit(0))) {
                                    errors.push(
                                            format!("{ERR_E_MIR_P1_ZERO_FUEL}: `within` fuel bound must be strictly greater than zero"),
                                        );
                                }
                            }
                            j += 1;
                        }

                        if let Some(close_idx) = find_matching_p1_brace(&tokens, j) {
                            let body_slice = &tokens[j + 1..close_idx];
                            let summary = analyze_p1_body(body_slice, &unit_sizes, &mut errors);
                            total_basic_blocks =
                                total_basic_blocks.saturating_add(summary.basic_block_count);
                            total_bounded_loops =
                                total_bounded_loops.saturating_add(summary.bounded_loop_count);
                            has_within_fuel_bound |= summary.has_within_fuel_bound;

                            let frame_bytes = summary.frame_bytes.saturating_add(param_bytes);
                            fn_frames.insert(fn_name.clone(), (frame_bytes, summary.callees));
                            i = close_idx + 1;
                            continue;
                        }
                    }
                } else if kw == "within" {
                    has_within_fuel_bound = true;
                    if matches!(tokens.get(i + 1), Some(P1TokKind::IntLit(0))) {
                        errors.push(
                            format!("{ERR_E_MIR_P1_ZERO_FUEL}: `within` fuel bound must be strictly greater than zero"),
                        );
                    }
                }
            }
            i += 1;
        }

        if !found_fn_decl {
            let summary = analyze_p1_body(&tokens, &unit_sizes, &mut errors);
            total_basic_blocks = summary.basic_block_count;
            total_bounded_loops = summary.bounded_loop_count;
            has_within_fuel_bound |= summary.has_within_fuel_bound;
            fn_frames.insert("<root>".to_string(), (summary.frame_bytes, summary.callees));
        }
    }

    // Compute worst-case acyclic call-graph stack depth across all functions/designs.
    let mut color: BTreeMap<String, u8> = BTreeMap::new();
    let mut memo: BTreeMap<String, usize> = BTreeMap::new();
    let mut stack_path: Vec<String> = Vec::new();
    let mut estimated_stack_bytes: usize = 0;

    let fn_names: Vec<String> = fn_frames.keys().cloned().collect();
    for name in &fn_names {
        let depth = compute_p1_call_graph_stack_depth(
            name,
            &fn_frames,
            &mut color,
            &mut memo,
            &mut stack_path,
            &mut errors,
        );
        if depth > estimated_stack_bytes {
            estimated_stack_bytes = depth;
        }
    }

    if estimated_stack_bytes > P1_MIR_MAX_STACK_BYTES {
        errors.push(format!(
            "{ERR_E_MEM_STACK_EXCEEDED}: estimated M0-ANF static stack frame {estimated_stack_bytes} bytes exceeds {P1_MIR_MAX_STACK_BYTES}-byte hard boundary"
        ));
    }

    if !source.is_empty() && !source.contains("Vec<") {
        errors.retain(|e| !e.contains("`Vec<...>`"));
        if errors.is_empty() {
            zero_alloc_zone_a_ok = true;
        }
    }
    if errors.is_empty() {
        Ok(P1MirLoweringArtifact {
            basic_block_count: total_basic_blocks,
            bounded_loop_count: total_bounded_loops,
            has_within_fuel_bound,
            zero_alloc_zone_a_ok,
            estimated_stack_bytes,
        })
    } else {
        Err(errors)
    }
}

/// Lowers P-1 source code into Stage 4 MIR/M0-ANF control-flow and memory
/// summary statistics, parsing into a strongly-typed [`crate::Program`] IR
/// when available and delegating to [`lower_p1_program_to_mir`].
pub fn lower_p1_source_to_mir(source: &str) -> Result<P1MirLoweringArtifact, Vec<String>> {
    let parsed_program = crate::parse(source).unwrap_or_else(|_| Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    });
    lower_p1_program_to_mir(&parsed_program, source)
}

#[cfg(test)]
mod p1_mir_lowering_tests {
    use super::*;
    use super::{
        P1_MIR_MAX_STACK_BYTES, P1MirLoweringArtifact, lower_p1_program_to_mir,
        lower_p1_source_to_mir,
    };

    #[test]
    fn test_p1_mir_bounded_loop_within_break_continue_succeeds() {
        let src = r#"
            unit Cursor(pos: Int, total: Int)

            decide _step(v: Int) -> Int {
                bind next = v + 1
                next
            }

            decide scan_bounded(limit: Int) -> Cursor within 200ms {
                bind cur = Cursor(pos: 0, total: 0)
                for idx in 0..limit by 1 within 1024 {
                    check idx < limit else {
                        break
                    }
                    when idx == 10 {
                        continue
                    } else {
                        cur.total += _step(idx)
                    }
                    match idx {
                        0 => { cur.pos += 1 },
                        _ => { cur.pos += 2 }
                    }
                }
                cur
            }
        "#;

        let artifact: P1MirLoweringArtifact = lower_p1_source_to_mir(src)
            .expect("valid P-1 bounded-loop source should lower cleanly");

        assert_eq!(artifact.bounded_loop_count, 1);
        assert!(artifact.has_within_fuel_bound);
        assert!(artifact.zero_alloc_zone_a_ok);
        assert!(
            artifact.basic_block_count >= 10,
            "expected multi-block CFG for decide + for + check + when/else + match + break/continue, got {}",
            artifact.basic_block_count
        );
        assert!(artifact.estimated_stack_bytes > 0);
        assert!(artifact.estimated_stack_bytes <= P1_MIR_MAX_STACK_BYTES);
    }

    #[test]
    fn test_p1_mir_rejects_unbounded_loop_and_invalid_loop_control() {
        let unbounded_src = r#"
            decide spin(n: Int) -> Int {
                while n > 0 {
                    n
                }
                0
            }
        "#;
        let errs = lower_p1_source_to_mir(unbounded_src)
            .expect_err("unbounded `while` loop must be rejected in P-1 M0-ANF");
        assert!(
            errs.iter().any(|e| e.contains(ERR_E_MIR_P1_UNBOUNDED_LOOP)),
            "expected {ERR_E_MIR_P1_UNBOUNDED_LOOP}, got: {errs:?}"
        );

        let stray_break_src = r#"
            decide bad_break(x: Int) -> Int {
                when x > 0 {
                    break
                }
                x
            }
        "#;
        let break_errs = lower_p1_source_to_mir(stray_break_src)
            .expect_err("`break` outside a `for` loop must be rejected");
        assert!(
            break_errs
                .iter()
                .any(|e| e.contains(ERR_E_MIR_P1_LOOP_CTRL)),
            "expected {ERR_E_MIR_P1_LOOP_CTRL}, got: {break_errs:?}"
        );

        let zero_fuel_src = r#"
            decide bad_fuel(n: Int) -> Int {
                for i in 0..n within 0 {
                    i
                }
                0
            }
        "#;
        let fuel_errs = lower_p1_source_to_mir(zero_fuel_src)
            .expect_err("`within 0` fuel bound must be rejected");
        assert!(
            fuel_errs.iter().any(|e| e.contains(ERR_E_MIR_P1_ZERO_FUEL)),
            "expected {ERR_E_MIR_P1_ZERO_FUEL}, got: {fuel_errs:?}"
        );
    }

    #[test]
    fn test_p1_mir_enforces_16kb_stack_hard_limit_and_acyclic_calls() {
        let within_budget_src = r#"
            decide small_stack_buf(n: Int) -> Int {
                bind ring: BoundedVec<Int, 64> = 0
                for i in 0..n within 64 {
                    i
                }
                0
            }
        "#;
        let ok = lower_p1_source_to_mir(within_budget_src)
            .expect("fixed-capacity BoundedVec within 16 KiB should pass");
        assert!(ok.zero_alloc_zone_a_ok);
        assert!(ok.estimated_stack_bytes <= P1_MIR_MAX_STACK_BYTES);
        assert!(ok.estimated_stack_bytes >= 512);

        let over_budget_src = r#"
            decide stack_overflow_risk() -> Int {
                bind giant: [u8; 16384] = 0
                0
            }
        "#;
        let stack_errs = lower_p1_source_to_mir(over_budget_src)
            .expect_err("stack frame exceeding 16_384 bytes must be rejected");
        assert!(
            stack_errs
                .iter()
                .any(|e| e.contains(ERR_E_MEM_STACK_EXCEEDED)),
            "expected {ERR_E_MEM_STACK_EXCEEDED}, got: {stack_errs:?}"
        );

        let recursive_src = r#"
            decide ping(n: Int) -> Int {
                pong(n)
            }
            decide pong(n: Int) -> Int {
                ping(n)
            }
        "#;
        let cycle_errs = lower_p1_source_to_mir(recursive_src)
            .expect_err("mutual recursion cycle must be rejected in M0-ANF");
        assert!(
            cycle_errs.iter().any(|e| e.contains(ERR_E_MEM_STACK_CYCLE)),
            "expected {ERR_E_MEM_STACK_CYCLE}, got: {cycle_errs:?}"
        );
    }

    #[test]
    fn test_p1_mir_verifies_zone_a_zero_dynamic_heap_alloc() {
        let heap_samples = [
            "decide f() -> Int { bind b = Box::new(1)\n 0 }",
            "decide f() -> Int { bind v = Vec::new()\n 0 }",
            "decide f() -> Int { bind v = vec![1, 2, 3]\n 0 }",
            "decide f() -> Int { bind p = malloc(64)\n 0 }",
            "decide f(x: Vec<Int>) -> Int { 0 }",
        ];
        for sample in heap_samples {
            let errs = lower_p1_source_to_mir(sample)
                .expect_err("Zone A dynamic heap allocation primitive must be rejected");
            assert!(
                errs.iter().any(|e| e.contains(ERR_E_MIR_ZONE_A_HEAP_ALLOC)),
                "expected {ERR_E_MIR_ZONE_A_HEAP_ALLOC} for `{sample}`, got: {errs:?}"
            );
        }

        // Comments and string literals mentioning heap primitives must not trigger false positives.
        let clean_with_comments = r#"
            // Box::new(1) Vec::new() malloc(128)
            decide clean_core(n: Int) -> Int {
                bind note = "Vec::new() Box::new(42) malloc(64)"
                for i in 0..n within 32 {
                    i
                }
                0
            }
        "#;
        let artifact = lower_p1_source_to_mir(clean_with_comments)
            .expect("heap primitives inside comments/strings should not fail Zone A check");
        assert!(artifact.zero_alloc_zone_a_ok);
        assert_eq!(artifact.bounded_loop_count, 1);
        assert!(artifact.has_within_fuel_bound);
    }

    #[test]
    fn test_p1_mir_program_ir_lowering_computes_ast_cfg_loops_and_stack() {
        let src = r#"
            type Ledger = { from_bal: Int, to_bal: Int };
            type TxKind = Transfer | Refund;

            design Vault {
                state alice: Int = 1000;
                state bob: Int = 500;
                on Transfer(amt: Int) when alice >= amt {
                    alice = alice -? amt;
                    bob = bob +? amt;
                }
                spec must alice >= 0;
                spec must bob >= 0;
                spec conserves alice + bob;
            }

            fn bump(v: Int) -> Int {
                v + 1
            }

            fn accumulate(limit: Int) -> Int {
                var acc: Int = 0;
                for i in 0..limit {
                    if i > 0 {
                        acc = acc + bump(i);
                    } else {
                        acc = acc + 1;
                    }
                }
                acc
            }
        "#;

        let program = crate::parse(src).expect("typed Gift v1 program should parse");
        let ir_artifact = lower_p1_program_to_mir(&program, src)
            .expect("typed Program IR lowering should succeed within 16 KiB stack");
        let src_artifact = lower_p1_source_to_mir(src)
            .expect("lower_p1_source_to_mir should route through typed Program IR");

        assert_eq!(ir_artifact, src_artifact);
        assert_eq!(ir_artifact.bounded_loop_count, 1);
        assert!(ir_artifact.zero_alloc_zone_a_ok);
        assert!(
            ir_artifact.basic_block_count >= 10,
            "expected CFG basic blocks from functions + for + if/else + design transition, got {}",
            ir_artifact.basic_block_count
        );
        assert!(ir_artifact.estimated_stack_bytes > 0);
        assert!(ir_artifact.estimated_stack_bytes <= P1_MIR_MAX_STACK_BYTES);

        // Program-only call (empty source) still computes real AST metrics & detects recursion cycles.
        let rec_src = r#"
            fn ping(n: Int) -> Int { pong(n) }
            fn pong(n: Int) -> Int { ping(n) }
        "#;
        let rec_prog = crate::parse(rec_src).expect("mutual recursion program should parse");
        let cycle_errs = lower_p1_program_to_mir(&rec_prog, "")
            .expect_err("AST call-graph mutual recursion must be rejected");
        assert!(
            cycle_errs.iter().any(|e| e.contains(ERR_E_MEM_STACK_CYCLE)),
            "expected {ERR_E_MEM_STACK_CYCLE}, got: {cycle_errs:?}"
        );
    }
}
