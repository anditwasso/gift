// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4) @adr(ADR-072, ADR-073)

//! Gift v1.0 Unified Deep-Check Static Analysis Pipeline (Gap #2; aligned with ADR-072 / ADR-073).
//!
//! Wires all Gift v1.0 static analyzers into a single deterministic, pure-safe
//! Rust 2024 entry point (`run_full_deep_check`):
//!
//!   Syntax & Zero-`@` (`E-SYN-NO-AT-ATTR`, `crate::parse`)
//!
//!   Type & Effect Containment (`crate::check_program`, `E-TYP-*`, `E-EFF-*`)
//!
//!   Determinism Ban (`HashMap`/`HashSet` -> `E-COL-NONDETERMINISTIC`,
//!    day duration `1d` -> `E-LIT-DURATION-NO-DAYS`)
//!
//!   Zone C FFI Zero-Contamination (`extern`/`unsafe`/raw pointers in Zone A/B
//!    -> `E-EFF-*` / `E-OWN-*`, backed by `crate::zone_c_ffi_gate`)
//!
//!   Stack-Depth & Unbounded-Loop Guard (`while true` / `loop` without
//!    `max_iters`/`decreases` -> `E-VER-TERMINATION-UNPROVEN`, unbounded
//!    recursion / excessive static call depth -> `E-OWN-STACK-OVERFLOW-BOUND`)
//!
//!   Exhaustiveness & Conservation Spec Check (`E-TYP-NON-EXHAUSTIVE-MATCH`,
//!    `E-TYP-UNREACHABLE-ARM`, `E-VER-CONSERVATION-FAIL`)
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero `HashMap`/`HashSet` (strict `BTreeMap`/`BTreeSet` determinism)
//!
//!   Canonical 65-code `diagnostics_constitution` lookup + human & SARIF 2.1.0 output

use std::collections::{BTreeMap, BTreeSet};

use crate::diagnostics_constitution::{RenderedDiagnostic, lookup_code};
use crate::zone_c_ffi_gate::{
    ExecutionZone, ZoneCViolation, scan_surface_source_for_zone_c_violations,
};
use crate::{
    BinOp, Block, DesignDecl, DesignSpecItem, Expr, FnDecl, Program, Stmt, check_program, parse,
};

/// Maximum statically allowed call-chain depth for Zone A stack-bound safety.
pub const MAX_STATIC_STACK_FRAMES: usize = 32;

/// Canonical ordered pass identifiers executed by [`run_full_deep_check`].
pub const PASS_SYNTAX_AND_ZERO_AT: &str = "syntax_and_zero_at";
pub const PASS_TYPE_AND_EFFECT_CONTAINMENT: &str = "type_and_effect_containment";
pub const PASS_DETERMINISM_BAN: &str = "determinism_ban";
pub const PASS_ZONE_C_FFI_ZERO_CONTAMINATION: &str = "zone_c_ffi_zero_contamination";
pub const PASS_STACK_DEPTH_AND_UNBOUNDED_LOOP_GUARD: &str = "stack_depth_and_unbounded_loop_guard";
pub const PASS_EXHAUSTIVENESS_AND_CONSERVATION_SPEC: &str = "exhaustiveness_and_conservation_spec";

/// A single unified deep-check diagnostic finding enriched from the
/// Gift v1.0 65-code diagnostic constitution.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeepCheckFinding {
    pub code: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub plain_explanation: String,
    pub fix_hint: String,
}

/// Complete deterministic output of [`run_full_deep_check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepCheckReport {
    pub file: String,
    pub passed: bool,
    pub passes_executed: Vec<String>,
    pub findings: Vec<DeepCheckFinding>,
    pub human_report: String,
    pub sarif_json: String,
}

/// Run all 6 Gift v1.0 static analysis passes over `src` and return a unified
/// [`DeepCheckReport`] with deduplicated, deterministically sorted findings,
/// human-readable caret diagnostics, and a SARIF 2.1.0 JSON payload.
pub fn run_full_deep_check(file: &str, src: &str) -> DeepCheckReport {
    let passes_executed = vec![
        PASS_SYNTAX_AND_ZERO_AT.to_string(),
        PASS_TYPE_AND_EFFECT_CONTAINMENT.to_string(),
        PASS_DETERMINISM_BAN.to_string(),
        PASS_ZONE_C_FFI_ZERO_CONTAMINATION.to_string(),
        PASS_STACK_DEPTH_AND_UNBOUNDED_LOOP_GUARD.to_string(),
        PASS_EXHAUSTIVENESS_AND_CONSERVATION_SPEC.to_string(),
    ];

    let masked = mask_comments_and_strings(src);
    let mut collector = FindingCollector::new();

    // Pass 1: Syntax & Zero-`@`
    scan_zero_at_attributes(&masked, &mut collector);
    let parsed_program = match parse(src) {
        Ok(prog) => Some(prog),
        Err(diag) => {
            let normalized = normalize_diagnostic_code(&diag.code);
            collector.push(
                normalized,
                diag.span.line.max(1),
                diag.span.col.max(1),
                diag.message,
            );
            None
        }
    };

    // Pass 2: Type & Effect Containment
    scan_forbidden_float_types(src, &masked, &mut collector);
    scan_runtime_type_inspect(&masked, &mut collector);
    scan_boundary_signature_required(&masked, &mut collector);
    if let Some(ref prog) = parsed_program {
        if let Err(diags) = check_program(prog) {
            for diag in diags {
                let normalized = normalize_diagnostic_code(&diag.code);
                let line = diag.span.line.max(1);
                let col = diag.span.col.max(1);
                collector.push(normalized, line, col, diag.message.as_str());
                if normalized == "E-TYP-MISMATCH" {
                    collector.push("E-CHK-TYPE-MISMATCH", line, col, diag.message.as_str());
                } else if normalized == "E-TYP-UNKNOWN-TYPE" {
                    collector.push("E-CHK-UNKNOWN-TYPE", line, col, diag.message.as_str());
                }
            }
        }
        check_external_param_mutation(prog, &mut collector);
        check_entity_field_shadowing(prog, &mut collector);
        scan_ambiguous_dot_variants(&masked, prog, &mut collector);
        #[cfg(any(test, feature = "fuzz-harness"))]
        run_final_paradigm_bridge(file, prog, &mut collector);
    }

    // Pass 3: Determinism Ban (`HashMap`/`HashSet`, `1d` day duration)
    scan_determinism_ban(&masked, &mut collector);

    // Pass 4: Zone C FFI Zero-Contamination (`extern`/`unsafe`/raw pointers in Zone A/B)
    scan_zone_c_zero_contamination(src, &masked, &mut collector);

    // Pass 5: Stack-Depth & Unbounded-Loop Guard
    scan_unbounded_loops(src, &masked, &mut collector);
    scan_loop_control_outside_loop(&masked, &mut collector);
    if let Some(ref prog) = parsed_program {
        check_static_stack_depth(prog, &mut collector);
    }

    // Pass 6: Exhaustiveness & Conservation Spec Check
    if let Some(ref prog) = parsed_program {
        check_exhaustiveness_and_conservation(prog, &mut collector);
    }

    let findings = collector.into_sorted_findings();
    let passed = findings.is_empty();
    let human_report = render_human_report(file, src, &passes_executed, &findings);
    let sarif_json = render_multi_sarif_json(file, src, &findings);

    DeepCheckReport {
        file: file.to_string(),
        passed,
        passes_executed,
        findings,
        human_report,
        sarif_json,
    }
}

// ============================================================================
// Finding Collector & Constitutional Normalization
// ============================================================================

struct FindingCollector {
    seen: BTreeSet<(String, usize, usize)>,
    items: Vec<DeepCheckFinding>,
}

impl FindingCollector {
    fn new() -> Self {
        Self {
            seen: BTreeSet::new(),
            items: Vec::new(),
        }
    }

    fn push(&mut self, code: &str, line: usize, col: usize, message: impl Into<String>) {
        let safe_line = line.max(1);
        let safe_col = col.max(1);
        let key = (code.to_string(), safe_line, safe_col);
        if !self.seen.insert(key) {
            return;
        }
        let (plain_explanation, fix_hint) = resolve_constitution_guidance(code);
        self.items.push(DeepCheckFinding {
            code: code.to_string(),
            line: safe_line,
            col: safe_col,
            message: message.into(),
            plain_explanation,
            fix_hint,
        });
    }

    fn into_sorted_findings(mut self) -> Vec<DeepCheckFinding> {
        self.items.sort_by(|a, b| {
            a.line
                .cmp(&b.line)
                .then_with(|| a.col.cmp(&b.col))
                .then_with(|| a.code.cmp(&b.code))
                .then_with(|| a.message.cmp(&b.message))
        });
        self.items
    }
}

/// Map frontend-internal diagnostic aliases onto canonical Gift v1.0 65-code
/// catalog identifiers when an exact canonical counterpart exists.
fn normalize_diagnostic_code(raw: &str) -> &str {
    if lookup_code(raw).is_some() {
        return raw;
    }
    match raw {
        "E-PAT-NON-EXHAUSTIVE" => "E-TYP-NON-EXHAUSTIVE-MATCH",
        "E-EFF-PURE-VIOLATION" => "E-EFF-CONTAINMENT",
        "E-MOD-UNKNOWN-STD" | "E-MOD-UNKNOWN-SYMBOL" => "E-PKG-UNKNOWN-MODULE",
        "E-LEX-UNEXPECTED" => "E-SYN-UNEXPECTED-CHAR",
        "E-PAR-UNEXPECTED" => "E-SYN-UNEXPECTED-TOKEN",
        _ => raw,
    }
}

fn resolve_constitution_guidance(code: &str) -> (String, String) {
    if let Some(spec) = lookup_code(code) {
        return (
            spec.plain_explanation.to_string(),
            spec.fix_hint.to_string(),
        );
    }
    let (explanation, hint) = if code.starts_with("E-SYN-") {
        (
            "The source code violates Gift v1.0 syntax rules.",
            "Fix the highlighted token or punctuation so it matches Gift v1.0 grammar.",
        )
    } else if code.starts_with("E-TYP-") {
        (
            "The expression or declaration does not satisfy Gift v1.0 static type rules.",
            "Align the expression type, variant, or field name with its declared type.",
        )
    } else if code.starts_with("E-PAR-") {
        (
            "The construct violates Gift v1.0 pure-value (MVS-2A) or structured loop-control paradigm rules.",
            "Keep mutable slots and `break`/`continue` inside bounded `for` loops and use pure value receivers.",
        )
    } else if code.starts_with("E-EFF-") {
        (
            "An effectful operation crossed a boundary that does not permit that effect.",
            "Declare the effect in a `with` clause, handle it locally, or isolate it in Zone C.",
        )
    } else if code.starts_with("E-OWN-") {
        (
            "The operation violates Gift v1.0 ownership, memory-safety, or stack-bound guarantees.",
            "Keep data safely owned, remove raw pointers or unsafe blocks, and bound call depth.",
        )
    } else if code.starts_with("E-VER-") {
        (
            "A static verification, termination, or conservation requirement could not be proven.",
            "Add explicit bounds or balance state updates so the specification holds on all paths.",
        )
    } else if code.starts_with("E-COL-") {
        (
            "The collection usage violates Gift v1.0 determinism or bounds rules.",
            "Use deterministic ordered collections such as `BTreeMap` or `BTreeSet`.",
        )
    } else if code.starts_with("E-LIT-") {
        (
            "The literal format is invalid or ambiguous under Gift v1.0 rules.",
            "Use exact SI duration suffixes (`ms`, `s`, `m`, `h`) or fixed-scale decimals (`10.50d`).",
        )
    } else if code.starts_with("E-CHK-") {
        (
            "Static type, symbol, or match-exhaustiveness checking failed.",
            "Resolve undefined type names, align expression types, or cover all enum variants.",
        )
    } else if code.starts_with("E-MUT-") {
        (
            "Mutating external function parameters violates Gift v1.0 value-purity rules.",
            "Copy into a local `var` slot or return a new value instead of mutating a parameter.",
        )
    } else if code.starts_with("E-SCOPE-") {
        (
            "A parameter or local binding shadows an owning entity/design state field (FE-03).",
            "Rename the parameter or local variable so it does not collide with any state field.",
        )
    } else if code.starts_with("E-TYPE-") {
        (
            "A boundary declaration omits an explicit parameter or return type signature (FE-04).",
            "Annotate every parameter with `: Type` and declare an explicit `-> ReturnType`.",
        )
    } else {
        (
            "A Gift v1.0 static check rejected this construct.",
            "Review the diagnostic message and update the highlighted line.",
        )
    };
    (explanation.to_string(), hint.to_string())
}

// ============================================================================
// Comment & String Masking (Preserves Exact 1-Based Line & Column Coordinates)
// ============================================================================

/// Replace the interior of string literals (`"..."`), line comments (`//...`),
/// and block comments (`/* ... */`) with ASCII spaces while preserving every
/// `\n` and character count so 1-based `(line, col)` coordinates match `src`.
fn mask_comments_and_strings(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;

    while i < len {
        let ch = chars[i];
        // Line comment `// ...`
        if ch == '/' && i + 1 < len && chars[i + 1] == '/' {
            out.push(' ');
            out.push(' ');
            i += 2;
            while i < len && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        // Block comment `/* ... */` (supports nesting)
        if ch == '/' && i + 1 < len && chars[i + 1] == '*' {
            let mut depth = 1usize;
            out.push(' ');
            out.push(' ');
            i += 2;
            while i < len && depth > 0 {
                if chars[i] == '/' && i + 1 < len && chars[i + 1] == '*' {
                    depth += 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if chars[i] == '*' && i + 1 < len && chars[i + 1] == '/' {
                    depth -= 1;
                    out.push(' ');
                    out.push(' ');
                    i += 2;
                } else if chars[i] == '\n' {
                    out.push('\n');
                    i += 1;
                } else {
                    out.push(' ');
                    i += 1;
                }
            }
            continue;
        }
        // Double-quoted string literal `"..."`
        if ch == '"' {
            out.push(' ');
            i += 1;
            while i < len {
                let c = chars[i];
                if c == '\\' && i + 1 < len {
                    out.push(' ');
                    if chars[i + 1] == '\n' {
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                    i += 2;
                } else if c == '"' {
                    out.push(' ');
                    i += 1;
                    break;
                } else if c == '\n' {
                    out.push('\n');
                    i += 1;
                } else {
                    out.push(' ');
                    i += 1;
                }
            }
            continue;
        }

        out.push(ch);
        i += 1;
    }

    out
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Find every standalone occurrence of identifier `word` in `masked`, returning
/// 1-based `(line, col)` coordinates in source order.
fn find_ident_occurrences(masked: &str, word: &str) -> Vec<(usize, usize)> {
    let mut hits = Vec::new();
    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if is_ident_start(chars[i]) {
                let start = i;
                while i < chars.len() && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let token: String = chars[start..i].iter().collect();
                if token == word {
                    hits.push((line_idx + 1, start + 1));
                }
            } else {
                i += 1;
            }
        }
    }
    hits
}

/// Find every substring occurrence of `needle` in `masked`, returning 1-based
/// `(line, col)` coordinates in source order.
fn find_substring_occurrences(masked: &str, needle: &str) -> Vec<(usize, usize)> {
    let mut hits = Vec::new();
    if needle.is_empty() {
        return hits;
    }
    for (line_idx, line_text) in masked.lines().enumerate() {
        let mut search_start = 0usize;
        while let Some(rel) = line_text[search_start..].find(needle) {
            let byte_pos = search_start + rel;
            let col = line_text[..byte_pos].chars().count() + 1;
            hits.push((line_idx + 1, col));
            search_start = byte_pos + needle.len();
        }
    }
    hits
}

// ============================================================================
// Pass 1: Syntax & Zero-`@`
// ============================================================================

fn scan_zero_at_attributes(masked: &str, collector: &mut FindingCollector) {
    for (line_idx, line_text) in masked.lines().enumerate() {
        for (col_idx, ch) in line_text.chars().enumerate() {
            if ch == '@' {
                collector.push(
                    "E-SYN-NO-AT-ATTR",
                    line_idx + 1,
                    col_idx + 1,
                    "`@` attribute syntax is forbidden in Gift v1.0",
                );
            }
        }
    }
}

// ============================================================================
// Pass 2 Supplement: Forbidden Floating-Point Types
// ============================================================================

fn scan_forbidden_float_types(src: &str, masked: &str, collector: &mut FindingCollector) {
    let zone = infer_execution_zone(src);
    for float_ty in ["f32", "f64"] {
        for (line, col) in find_ident_occurrences(masked, float_ty) {
            collector.push(
                "E-TYP-NO-FLOAT",
                line,
                col,
                format!("floating-point type `{float_ty}` is forbidden in Gift v1.0"),
            );
            if zone == ExecutionZone::ZoneACoreM0 {
                collector.push(
                    "E-TYP-ZONE-A-FLOAT",
                    line,
                    col,
                    format!(
                        "raw IEEE-754 float `{float_ty}` is forbidden in Zone A; use exact `Decimal` or `std.float.TotalF64` in Zone C"
                    ),
                );
            }
        }
    }

    if zone == ExecutionZone::ZoneACoreM0 {
        for (line_idx, line_text) in masked.lines().enumerate() {
            let chars: Vec<char> = line_text.chars().collect();
            let len = chars.len();
            let mut i = 0usize;
            while i < len {
                if chars[i].is_ascii_digit() {
                    let prev_is_ident_or_dot =
                        i > 0 && (is_ident_continue(chars[i - 1]) || chars[i - 1] == '.');
                    let start = i;
                    while i < len && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                    if !prev_is_ident_or_dot
                        && i + 1 < len
                        && chars[i] == '.'
                        && chars[i + 1].is_ascii_digit()
                    {
                        i += 1;
                        while i < len && chars[i].is_ascii_digit() {
                            i += 1;
                        }
                        let has_decimal_or_ident_suffix =
                            i < len && (chars[i] == 'd' || is_ident_continue(chars[i]));
                        let followed_by_dot = i < len && chars[i] == '.';
                        if !has_decimal_or_ident_suffix && !followed_by_dot {
                            let raw: String = chars[start..i].iter().collect();
                            collector.push(
                                "E-TYP-ZONE-A-FLOAT",
                                line_idx + 1,
                                start + 1,
                                format!(
                                    "raw IEEE-754 float literal `{raw}` is forbidden in Zone A; use fixed-scale decimal `{raw}d`"
                                ),
                            );
                        }
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
}

enum SurfaceTokKind {
    Ident(String),
    Arrow,
    Punct(char),
}

struct SurfaceTok {
    kind: SurfaceTokKind,
    line: usize,
    col: usize,
}

fn tokenize_surface_for_boundaries(masked: &str) -> Vec<SurfaceTok> {
    let mut toks = Vec::new();
    for (line_idx, line_text) in masked.lines().enumerate() {
        let line = line_idx + 1;
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            let ch = chars[i];
            if ch.is_ascii_whitespace() {
                i += 1;
            } else if is_ident_start(ch) {
                let start = i;
                while i < len && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect();
                toks.push(SurfaceTok {
                    kind: SurfaceTokKind::Ident(ident),
                    line,
                    col: start + 1,
                });
            } else if ch == '-' && i + 1 < len && chars[i + 1] == '>' {
                toks.push(SurfaceTok {
                    kind: SurfaceTokKind::Arrow,
                    line,
                    col: i + 1,
                });
                i += 2;
            } else {
                toks.push(SurfaceTok {
                    kind: SurfaceTokKind::Punct(ch),
                    line,
                    col: i + 1,
                });
                i += 1;
            }
        }
    }
    toks
}

/// FE-04: Enforce explicit parameter types and return types on `port` members
/// and non-private boundary `fn`/`decide` declarations.
fn scan_boundary_signature_required(masked: &str, collector: &mut FindingCollector) {
    let toks = tokenize_surface_for_boundaries(masked);
    let len = toks.len();
    let mut brace_depth = 0usize;
    let mut pending_boundary_block = false;
    let mut boundary_block_depths: Vec<usize> = Vec::new();

    for idx in 0..len {
        match &toks[idx].kind {
            SurfaceTokKind::Punct('{') => {
                brace_depth += 1;
                if pending_boundary_block {
                    boundary_block_depths.push(brace_depth);
                    pending_boundary_block = false;
                }
            }
            SurfaceTokKind::Punct('}') => {
                if boundary_block_depths.last() == Some(&brace_depth) {
                    boundary_block_depths.pop();
                }
                brace_depth = brace_depth.saturating_sub(1);
            }
            SurfaceTokKind::Punct(';') => {
                pending_boundary_block = false;
            }
            SurfaceTokKind::Ident(kw) if kw == "entity" => {
                if brace_depth == 0 {
                    pending_boundary_block = true;
                }
            }
            SurfaceTokKind::Ident(kw) if matches!(kw.as_str(), "fn" | "port" | "decide") => {
                let in_boundary_block = !boundary_block_depths.is_empty();
                let at_top_level = brace_depth == 0;
                let prev_is_export = idx > 0
                    && matches!(
                        &toks[idx - 1].kind,
                        SurfaceTokKind::Ident(prev) if prev == "pub" || prev == "export"
                    );
                if !(at_top_level || in_boundary_block || prev_is_export) {
                    continue;
                }

                let Some(SurfaceTokKind::Ident(decl_name)) =
                    toks.get(idx + 1).map(|t| &t.kind)
                else {
                    continue;
                };

                let mut cursor = idx + 2;
                // Skip optional generic parameter list `<T, U>`
                if matches!(
                    toks.get(cursor).map(|t| &t.kind),
                    Some(SurfaceTokKind::Punct('<'))
                ) {
                    let mut angle_depth = 0usize;
                    while cursor < len {
                        match toks[cursor].kind {
                            SurfaceTokKind::Punct('<') => angle_depth += 1,
                            SurfaceTokKind::Punct('>') => {
                                angle_depth = angle_depth.saturating_sub(1);
                                if angle_depth == 0 {
                                    cursor += 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        cursor += 1;
                    }
                }

                // `port Name { ... }` is a port block header, not a function signature.
                if kw == "port"
                    && matches!(
                        toks.get(cursor).map(|t| &t.kind),
                        Some(SurfaceTokKind::Punct('{'))
                    )
                {
                    pending_boundary_block = true;
                    continue;
                }

                if !matches!(
                    toks.get(cursor).map(|t| &t.kind),
                    Some(SurfaceTokKind::Punct('('))
                ) {
                    continue;
                }

                // Private top-level helpers starting with `_` are internal.
                if kw != "port"
                    && !in_boundary_block
                    && !prev_is_export
                    && decl_name.starts_with('_')
                {
                    continue;
                }

                let param_start = cursor + 1;
                let mut paren_depth = 1usize;
                let mut angle_depth = 0usize;
                let mut scan = param_start;
                let mut param_slices: Vec<(usize, usize)> = Vec::new();
                let mut seg_start = param_start;

                while scan < len && paren_depth > 0 {
                    match toks[scan].kind {
                        SurfaceTokKind::Punct('(') => paren_depth += 1,
                        SurfaceTokKind::Punct(')') => {
                            paren_depth -= 1;
                            if paren_depth == 0 {
                                param_slices.push((seg_start, scan));
                                break;
                            }
                        }
                        SurfaceTokKind::Punct('<') if paren_depth == 1 => angle_depth += 1,
                        SurfaceTokKind::Punct('>') if paren_depth == 1 => {
                            angle_depth = angle_depth.saturating_sub(1);
                        }
                        SurfaceTokKind::Punct(',') if paren_depth == 1 && angle_depth == 0 => {
                            param_slices.push((seg_start, scan));
                            seg_start = scan + 1;
                        }
                        _ => {}
                    }
                    scan += 1;
                }

                if paren_depth != 0 {
                    continue;
                }

                for (p_start, p_end) in param_slices {
                    if p_start >= p_end {
                        continue;
                    }
                    if p_end - p_start == 1
                        && matches!(&toks[p_start].kind, SurfaceTokKind::Ident(s) if s == "self")
                    {
                        continue;
                    }
                    let colon_pos = (p_start..p_end)
                        .find(|&k| matches!(toks[k].kind, SurfaceTokKind::Punct(':')));
                    let has_explicit_type = matches!(colon_pos, Some(c) if c + 1 < p_end);
                    if !has_explicit_type {
                        let param_label = match &toks[p_start].kind {
                            SurfaceTokKind::Ident(s) => s.as_str(),
                            _ => "_",
                        };
                        collector.push(
                            "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED",
                            toks[idx].line,
                            toks[idx].col,
                            format!(
                                "boundary declaration `{decl_name}` parameter `{param_label}` requires an explicit type annotation (FE-04)"
                            ),
                        );
                    }
                }

                let after_rparen = scan + 1;
                let has_explicit_return = matches!(
                    toks.get(after_rparen).map(|t| &t.kind),
                    Some(SurfaceTokKind::Arrow)
                ) && matches!(
                    toks.get(after_rparen + 1).map(|t| &t.kind),
                    Some(SurfaceTokKind::Ident(_))
                );
                if !has_explicit_return {
                    collector.push(
                        "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED",
                        toks[idx].line,
                        toks[idx].col,
                        format!(
                            "boundary declaration `{decl_name}` requires an explicit return type signature `-> Type` (FE-04)"
                        ),
                    );
                }
            }
            _ => {}
        }
    }
}

/// SPEC-M3 / SH-1: Reject mutating external function parameters while allowing
/// local `var` slots inside pure functions.
fn check_external_param_mutation(prog: &Program, collector: &mut FindingCollector) {
    for func in &prog.functions {
        let param_names: BTreeSet<&str> = func.params.iter().map(|p| p.name.as_str()).collect();
        if param_names.is_empty() {
            continue;
        }
        let shadowed_locals: BTreeSet<String> = BTreeSet::new();
        check_block_external_param_mutation(
            &func.body,
            &func.name,
            &param_names,
            &shadowed_locals,
            collector,
        );
    }
}

fn check_block_external_param_mutation(
    block: &Block,
    fn_name: &str,
    param_names: &BTreeSet<&str>,
    shadowed_locals: &BTreeSet<String>,
    collector: &mut FindingCollector,
) {
    let mut local_scope = shadowed_locals.clone();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                check_expr_external_param_mutation(
                    value,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                local_scope.insert(name.clone());
            }
            Stmt::Assign { name, value, span } => {
                check_expr_external_param_mutation(
                    value,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                if param_names.contains(name.as_str()) && !local_scope.contains(name) {
                    collector.push(
                        "E-MUT-EXTERNAL-PARAM-FORBIDDEN",
                        span.line.max(1),
                        span.col.max(1),
                        format!(
                            "mutating external parameter `{name}` in `{fn_name}` is forbidden; use a local `var` slot or return a new value"
                        ),
                    );
                }
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                check_expr_external_param_mutation(
                    start,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                check_expr_external_param_mutation(
                    end,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
                let mut loop_scope = local_scope.clone();
                loop_scope.insert(var.clone());
                check_block_external_param_mutation(
                    body,
                    fn_name,
                    param_names,
                    &loop_scope,
                    collector,
                );
            }
            Stmt::Return { value, .. } => {
                check_expr_external_param_mutation(
                    value,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
            }
            Stmt::Expr { expr, .. } => {
                check_expr_external_param_mutation(
                    expr,
                    fn_name,
                    param_names,
                    &local_scope,
                    collector,
                );
            }
        }
    }
    if let Some(ref tail) = block.tail {
        check_expr_external_param_mutation(tail, fn_name, param_names, &local_scope, collector);
    }
}

fn check_expr_external_param_mutation(
    expr: &Expr,
    fn_name: &str,
    param_names: &BTreeSet<&str>,
    shadowed_locals: &BTreeSet<String>,
    collector: &mut FindingCollector,
) {
    match expr {
        Expr::Block(block) => {
            check_block_external_param_mutation(
                block,
                fn_name,
                param_names,
                shadowed_locals,
                collector,
            );
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            check_expr_external_param_mutation(inner, fn_name, param_names, shadowed_locals, collector);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            check_expr_external_param_mutation(lhs, fn_name, param_names, shadowed_locals, collector);
            check_expr_external_param_mutation(rhs, fn_name, param_names, shadowed_locals, collector);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            check_expr_external_param_mutation(cond, fn_name, param_names, shadowed_locals, collector);
            check_expr_external_param_mutation(then_expr, fn_name, param_names, shadowed_locals, collector);
            check_expr_external_param_mutation(else_expr, fn_name, param_names, shadowed_locals, collector);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                check_expr_external_param_mutation(arg, fn_name, param_names, shadowed_locals, collector);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                check_expr_external_param_mutation(val, fn_name, param_names, shadowed_locals, collector);
            }
        }
        Expr::FieldAccess { target, .. } => {
            check_expr_external_param_mutation(target, fn_name, param_names, shadowed_locals, collector);
        }
        Expr::Match { scrutinee, arms } => {
            check_expr_external_param_mutation(scrutinee, fn_name, param_names, shadowed_locals, collector);
            for arm in arms {
                check_expr_external_param_mutation(&arm.body, fn_name, param_names, shadowed_locals, collector);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

/// FE-03: Reject transition parameters or local bindings inside a `design`
/// entity that shadow any of the owning entity's state fields.
fn check_entity_field_shadowing(prog: &Program, collector: &mut FindingCollector) {
    for design in &prog.designs {
        let state_names: BTreeSet<&str> = design.states.iter().map(|s| s.name.as_str()).collect();
        if state_names.is_empty() {
            continue;
        }
        for tr in &design.transitions {
            if state_names.contains(tr.param_name.as_str()) {
                collector.push(
                    "E-SCOPE-FIELD-SHADOW",
                    tr.span.line.max(1),
                    tr.span.col.max(1),
                    format!(
                        "transition `{}` parameter `{}` shadows state field `{}` of `{}` (FE-03)",
                        tr.cmd_name, tr.param_name, tr.param_name, design.name
                    ),
                );
            }
            if let Some(ref guard) = tr.guard {
                check_expr_field_shadow(guard, &design.name, &state_names, collector);
            }
            for (_, rhs) in &tr.updates {
                check_expr_field_shadow(rhs, &design.name, &state_names, collector);
            }
        }
    }
}

fn check_block_field_shadow(
    block: &Block,
    design_name: &str,
    state_names: &BTreeSet<&str>,
    collector: &mut FindingCollector,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let {
                name, value, span, ..
            }
            | Stmt::Var {
                name, value, span, ..
            } => {
                if state_names.contains(name.as_str()) {
                    collector.push(
                        "E-SCOPE-FIELD-SHADOW",
                        span.line.max(1),
                        span.col.max(1),
                        format!(
                            "local binding `{name}` shadows state field `{name}` of `{design_name}` (FE-03)"
                        ),
                    );
                }
                check_expr_field_shadow(value, design_name, state_names, collector);
            }
            Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
                check_expr_field_shadow(value, design_name, state_names, collector);
            }
            Stmt::Expr { expr, .. } => {
                check_expr_field_shadow(expr, design_name, state_names, collector);
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                span,
            } => {
                if state_names.contains(var.as_str()) {
                    collector.push(
                        "E-SCOPE-FIELD-SHADOW",
                        span.line.max(1),
                        span.col.max(1),
                        format!(
                            "loop binding `{var}` shadows state field `{var}` of `{design_name}` (FE-03)"
                        ),
                    );
                }
                check_expr_field_shadow(start, design_name, state_names, collector);
                check_expr_field_shadow(end, design_name, state_names, collector);
                check_block_field_shadow(body, design_name, state_names, collector);
            }
        }
    }
    if let Some(ref tail) = block.tail {
        check_expr_field_shadow(tail, design_name, state_names, collector);
    }
}

fn check_expr_field_shadow(
    expr: &Expr,
    design_name: &str,
    state_names: &BTreeSet<&str>,
    collector: &mut FindingCollector,
) {
    match expr {
        Expr::Block(block) => check_block_field_shadow(block, design_name, state_names, collector),
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            check_expr_field_shadow(inner, design_name, state_names, collector);
        }
        Expr::BinOp { lhs, rhs, .. } => {
            check_expr_field_shadow(lhs, design_name, state_names, collector);
            check_expr_field_shadow(rhs, design_name, state_names, collector);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            check_expr_field_shadow(cond, design_name, state_names, collector);
            check_expr_field_shadow(then_expr, design_name, state_names, collector);
            check_expr_field_shadow(else_expr, design_name, state_names, collector);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                check_expr_field_shadow(arg, design_name, state_names, collector);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                check_expr_field_shadow(val, design_name, state_names, collector);
            }
        }
        Expr::FieldAccess { target, .. } => {
            check_expr_field_shadow(target, design_name, state_names, collector);
        }
        Expr::Match { scrutinee, arms } => {
            check_expr_field_shadow(scrutinee, design_name, state_names, collector);
            for arm in arms {
                check_expr_field_shadow(&arm.body, design_name, state_names, collector);
            }
        }
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

fn scan_runtime_type_inspect(masked: &str, collector: &mut FindingCollector) {
    for op in ["typeof", "instanceof"] {
        for (line, col) in find_ident_occurrences(masked, op) {
            collector.push(
                "E-TYP-NO-RUNTIME-TYPE-INSPECT",
                line,
                col,
                format!("runtime type inspection `{op}` is forbidden in Gift v1.0"),
            );
        }
    }
}

fn scan_ambiguous_dot_variants(masked: &str, prog: &Program, collector: &mut FindingCollector) {
    let mut variant_owners: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for en in &prog.enums {
        for v in &en.variants {
            variant_owners
                .entry(v.as_str())
                .or_default()
                .push(en.name.as_str());
        }
    }
    let ambiguous: BTreeMap<&str, Vec<&str>> = variant_owners
        .into_iter()
        .filter(|(_, owners)| owners.len() > 1)
        .collect();
    if ambiguous.is_empty() {
        return;
    }

    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            if chars[i] == '.' && i + 1 < len && is_ident_start(chars[i + 1]) {
                let prev_non_ws = (0..i)
                    .rev()
                    .find(|&idx| !chars[idx].is_ascii_whitespace())
                    .map(|idx| chars[idx]);
                let is_shorthand = !matches!(
                    prev_non_ws,
                    Some(c) if is_ident_continue(c) || matches!(c, ')' | ']' | '}')
                );
                let ident_start = i + 1;
                let mut j = ident_start;
                while j < len && is_ident_continue(chars[j]) {
                    j += 1;
                }
                if is_shorthand {
                    let ident: String = chars[ident_start..j].iter().collect();
                    if let Some(owners) = ambiguous.get(ident.as_str()) {
                        collector.push(
                            "E-TYP-AMBIGUOUS-DOT-VARIANT",
                            line_idx + 1,
                            i + 1,
                            format!(
                                "shorthand variant `.{ident}` is ambiguous across enums: {}",
                                owners.join(", ")
                            ),
                        );
                    }
                }
                i = j;
            } else {
                i += 1;
            }
        }
    }
}

fn scan_loop_control_outside_loop(masked: &str, collector: &mut FindingCollector) {
    let mut brace_depth: usize = 0;
    let mut pending_loop_header = false;
    let mut loop_brace_depths: Vec<usize> = Vec::new();

    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            let ch = chars[i];
            if is_ident_start(ch) {
                let start = i;
                while i < len && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.as_str() {
                    "for" | "while" | "loop" => {
                        pending_loop_header = true;
                    }
                    "break" | "continue" if loop_brace_depths.is_empty() => {
                        collector.push(
                            "E-PAR-LOOP-CTRL-OUTSIDE-LOOP",
                            line_idx + 1,
                            start + 1,
                            format!(
                                "loop control `{word}` is not permitted outside an enclosing loop"
                            ),
                        );
                    }
                    _ => {}
                }
            } else {
                match ch {
                    '{' => {
                        brace_depth += 1;
                        if pending_loop_header {
                            loop_brace_depths.push(brace_depth);
                            pending_loop_header = false;
                        }
                    }
                    '}' => {
                        if loop_brace_depths.last() == Some(&brace_depth) {
                            loop_brace_depths.pop();
                        }
                        brace_depth = brace_depth.saturating_sub(1);
                    }
                    ';' => {
                        pending_loop_header = false;
                    }
                    _ => {}
                }
                i += 1;
            }
        }
    }
}

#[cfg(any(test, feature = "fuzz-harness"))]
fn run_final_paradigm_bridge(file: &str, prog: &Program, collector: &mut FindingCollector) {
    for diag in crate::v27_final_paradigm_checker::check_hir_with_final_paradigm(file, prog) {
        let code = diag.code.full_code();
        collector.push(
            &code,
            (diag.span.line as usize).max(1),
            (diag.span.col as usize).max(1),
            diag.message,
        );
    }
}

// ============================================================================
// Pass 3: Determinism Ban (`HashMap`/`HashSet`, `1d` duration)
// ============================================================================

fn scan_determinism_ban(masked: &str, collector: &mut FindingCollector) {
    for forbidden in ["HashMap", "HashSet"] {
        for (line, col) in find_ident_occurrences(masked, forbidden) {
            collector.push(
                "E-COL-NONDETERMINISTIC",
                line,
                col,
                format!(
                    "nondeterministic collection `{forbidden}` is forbidden; use `BTreeMap`/`BTreeSet`"
                ),
            );
        }
    }

    // Detect integer duration literals ending with `d` (e.g., `1d`, `30d`),
    // while allowing fixed-scale decimals such as `10.50d`.
    for (line_idx, line_text) in masked.lines().enumerate() {
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;
        while i < len {
            if chars[i].is_ascii_digit() {
                let prev_is_ident_or_dot =
                    i > 0 && (is_ident_continue(chars[i - 1]) || chars[i - 1] == '.');
                let start = i;
                while i < len && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if !prev_is_ident_or_dot && i < len && chars[i] == 'd' {
                    let next_is_ident = i + 1 < len && is_ident_continue(chars[i + 1]);
                    if !next_is_ident {
                        let raw: String = chars[start..=i].iter().collect();
                        collector.push(
                            "E-LIT-DURATION-NO-DAYS",
                            line_idx + 1,
                            start + 1,
                            format!(
                                "duration literal `{raw}` uses forbidden `d` day suffix; use hours like `24h`"
                            ),
                        );
                    }
                }
            } else {
                i += 1;
            }
        }
    }
}

// ============================================================================
// Pass 4: Zone C FFI Zero-Contamination
// ============================================================================

fn infer_execution_zone(src: &str) -> ExecutionZone {
    let lower = src.to_ascii_lowercase();
    if lower.contains("dist_m2") || lower.contains("zone_b") {
        ExecutionZone::ZoneBDistM2
    } else {
        ExecutionZone::ZoneACoreM0
    }
}

fn scan_zone_c_zero_contamination(src: &str, masked: &str, collector: &mut FindingCollector) {
    let zone = infer_execution_zone(src);
    let violations = scan_surface_source_for_zone_c_violations(zone, masked);

    for violation in violations {
        match violation {
            ZoneCViolation::DirectZoneAToFfi | ZoneCViolation::DirectZoneBToFfi => {
                let mut locs = find_ident_occurrences(masked, "extern");
                locs.extend(find_substring_occurrences(masked, "#[link"));
                if locs.is_empty() {
                    locs.push((1, 1));
                }
                for (line, col) in locs {
                    collector.push(
                        "E-EFF-CONTAINMENT",
                        line,
                        col,
                        format!("Zone C FFI contamination in {zone}: {violation}"),
                    );
                }
            }
            ZoneCViolation::ForbiddenUnsafeBlock => {
                let mut locs = find_ident_occurrences(masked, "unsafe");
                if locs.is_empty() {
                    locs.push((1, 1));
                }
                for (line, col) in locs {
                    collector.push(
                        "E-OWN-DANGLING-BORROW",
                        line,
                        col,
                        format!("forbidden `unsafe` in {zone}: {violation}"),
                    );
                }
            }
            ZoneCViolation::RawPointerInSurfaceAbi => {
                let mut locs = find_substring_occurrences(masked, "*const");
                locs.extend(find_substring_occurrences(masked, "*mut"));
                if locs.is_empty() {
                    locs.push((1, 1));
                }
                for (line, col) in locs {
                    collector.push(
                        "E-OWN-DANGLING-BORROW",
                        line,
                        col,
                        format!("raw pointer forbidden in {zone} surface ABI: {violation}"),
                    );
                }
            }
            ZoneCViolation::UnsanitizedIngressTaint => {
                collector.push("E-VER-IFC-SECRET-LEAK", 1, 1, violation.to_string());
            }
            ZoneCViolation::UncontainedPanicBoundary => {
                collector.push("E-EFF-CONTAINMENT", 1, 1, violation.to_string());
            }
        }
    }
}

// ============================================================================
// Pass 5: Stack-Depth & Unbounded-Loop Guard
// ============================================================================

fn line_has_termination_bound(raw_lines: &[&str], one_based_line: usize) -> bool {
    let idx = one_based_line.saturating_sub(1);
    let check_line = |text: &str| {
        let lower = text.to_ascii_lowercase();
        lower.contains("max_iters") || lower.contains("decreases")
    };
    if let Some(curr) = raw_lines.get(idx)
        && check_line(curr)
    {
        return true;
    }
    if idx > 0
        && let Some(prev) = raw_lines.get(idx - 1)
        && check_line(prev)
    {
        return true;
    }
    if let Some(next) = raw_lines.get(idx + 1)
        && check_line(next)
    {
        return true;
    }
    false
}

fn scan_unbounded_loops(src: &str, masked: &str, collector: &mut FindingCollector) {
    let raw_lines: Vec<&str> = src.lines().collect();

    for (line_idx, line_text) in masked.lines().enumerate() {
        let one_based_line = line_idx + 1;
        let chars: Vec<char> = line_text.chars().collect();
        let len = chars.len();
        let mut i = 0usize;

        while i < len {
            if is_ident_start(chars[i]) {
                let start = i;
                while i < len && is_ident_continue(chars[i]) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();

                if word == "while" {
                    // Check if the condition is `true` or `(true)`
                    let mut j = i;
                    while j < len && chars[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    let mut saw_lparen = false;
                    if j < len && chars[j] == '(' {
                        saw_lparen = true;
                        j += 1;
                        while j < len && chars[j].is_ascii_whitespace() {
                            j += 1;
                        }
                    }
                    if j < len && is_ident_start(chars[j]) {
                        let cond_start = j;
                        while j < len && is_ident_continue(chars[j]) {
                            j += 1;
                        }
                        let cond: String = chars[cond_start..j].iter().collect();
                        if cond == "true" {
                            while j < len && chars[j].is_ascii_whitespace() {
                                j += 1;
                            }
                            let closed_ok = !saw_lparen || (j < len && chars[j] == ')');
                            if closed_ok && !line_has_termination_bound(&raw_lines, one_based_line)
                            {
                                collector.push(
                                    "E-VER-TERMINATION-UNPROVEN",
                                    one_based_line,
                                    start + 1,
                                    "unbounded `while true` loop requires a `max_iters` or `decreases` termination bound",
                                );
                            }
                        }
                    }
                } else if word == "loop" {
                    let mut j = i;
                    while j < len && chars[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < len
                        && chars[j] == '{'
                        && !line_has_termination_bound(&raw_lines, one_based_line)
                    {
                        collector.push(
                            "E-VER-TERMINATION-UNPROVEN",
                            one_based_line,
                            start + 1,
                            "unbounded `loop` requires a `max_iters` or `decreases` termination bound",
                        );
                    }
                }
            } else {
                i += 1;
            }
        }
    }
}

fn check_static_stack_depth(prog: &Program, collector: &mut FindingCollector) {
    let mut fn_spans: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut call_graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for func in &prog.functions {
        fn_spans.insert(
            func.name.clone(),
            (func.span.line.max(1), func.span.col.max(1)),
        );
        let mut callees = BTreeSet::new();
        collect_calls_in_block(&func.body, &mut callees);
        call_graph.insert(func.name.clone(), callees);

        // Detect unconditional direct self-recursion (guaranteed stack overflow).
        if block_has_unconditional_call_to(&func.body, &func.name) {
            collector.push(
                "E-OWN-STACK-OVERFLOW-BOUND",
                func.span.line.max(1),
                func.span.col.max(1),
                format!(
                    "function `{}` performs unconditional self-recursion without a terminating base case",
                    func.name
                ),
            );
        }
    }

    // Detect mutual recursion cycles and call chains exceeding MAX_STATIC_STACK_FRAMES.
    for func in &prog.functions {
        let mut active = BTreeSet::new();
        let depth = compute_call_depth(&func.name, &call_graph, &mut active);
        match depth {
            CallDepthOutcome::Cycle(target) => {
                let (line, col) = fn_spans
                    .get(&func.name)
                    .copied()
                    .unwrap_or((func.span.line.max(1), func.span.col.max(1)));
                collector.push(
                    "E-OWN-STACK-OVERFLOW-BOUND",
                    line,
                    col,
                    format!(
                        "recursive call cycle `{}` -> `{}` has no statically provable stack bound",
                        func.name, target
                    ),
                );
            }
            CallDepthOutcome::Depth(d) if d > MAX_STATIC_STACK_FRAMES => {
                let (line, col) = fn_spans
                    .get(&func.name)
                    .copied()
                    .unwrap_or((func.span.line.max(1), func.span.col.max(1)));
                collector.push(
                    "E-OWN-STACK-OVERFLOW-BOUND",
                    line,
                    col,
                    format!(
                        "static call depth {} from `{}` exceeds maximum safe stack bound ({})",
                        d, func.name, MAX_STATIC_STACK_FRAMES
                    ),
                );
            }
            CallDepthOutcome::Depth(_) => {}
        }
    }
}

enum CallDepthOutcome {
    Depth(usize),
    Cycle(String),
}

fn compute_call_depth(
    current: &str,
    graph: &BTreeMap<String, BTreeSet<String>>,
    active: &mut BTreeSet<String>,
) -> CallDepthOutcome {
    if !active.insert(current.to_string()) {
        return CallDepthOutcome::Cycle(current.to_string());
    }
    let mut max_child = 0usize;
    if let Some(callees) = graph.get(current) {
        for callee in callees {
            if !graph.contains_key(callee) {
                continue;
            }
            match compute_call_depth(callee, graph, active) {
                CallDepthOutcome::Cycle(c) => {
                    active.remove(current);
                    return CallDepthOutcome::Cycle(c);
                }
                CallDepthOutcome::Depth(d) => {
                    if d > max_child {
                        max_child = d;
                    }
                }
            }
        }
    }
    active.remove(current);
    CallDepthOutcome::Depth(1 + max_child)
}

fn collect_calls_in_block(block: &Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        collect_calls_in_stmt(stmt, out);
    }
    if let Some(ref tail) = block.tail {
        collect_calls_in_expr(tail, out);
    }
}

fn collect_calls_in_stmt(stmt: &Stmt, out: &mut BTreeSet<String>) {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Var { value, .. } | Stmt::Assign { value, .. } => {
            collect_calls_in_expr(value, out);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            collect_calls_in_expr(start, out);
            collect_calls_in_expr(end, out);
            collect_calls_in_block(body, out);
        }
        Stmt::Return { value, .. } => collect_calls_in_expr(value, out),
        Stmt::Expr { expr, .. } => collect_calls_in_expr(expr, out),
    }
}

fn collect_calls_in_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_calls_in_expr(inner, out),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_calls_in_expr(lhs, out);
            collect_calls_in_expr(rhs, out);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_calls_in_expr(cond, out);
            collect_calls_in_expr(then_expr, out);
            collect_calls_in_expr(else_expr, out);
        }
        Expr::Call { name, args } => {
            out.insert(name.clone());
            for arg in args {
                collect_calls_in_expr(arg, out);
            }
        }
        Expr::Perform { args, .. } => {
            for arg in args {
                collect_calls_in_expr(arg, out);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                collect_calls_in_expr(val, out);
            }
        }
        Expr::FieldAccess { target, .. } => collect_calls_in_expr(target, out),
        Expr::Match { scrutinee, arms } => {
            collect_calls_in_expr(scrutinee, out);
            for arm in arms {
                collect_calls_in_expr(&arm.body, out);
            }
        }
        Expr::Block(block) => collect_calls_in_block(block, out),
    }
}

fn block_has_unconditional_call_to(block: &Block, fn_name: &str) -> bool {
    for stmt in &block.stmts {
        let hit = match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => expr_has_unconditional_call_to(value, fn_name),
            Stmt::Expr { expr, .. } => expr_has_unconditional_call_to(expr, fn_name),
            Stmt::For { start, end, .. } => {
                expr_has_unconditional_call_to(start, fn_name)
                    || expr_has_unconditional_call_to(end, fn_name)
            }
        };
        if hit {
            return true;
        }
    }
    if let Some(ref tail) = block.tail {
        return expr_has_unconditional_call_to(tail, fn_name);
    }
    false
}

fn expr_has_unconditional_call_to(expr: &Expr, fn_name: &str) -> bool {
    match expr {
        Expr::Call { name, args } => {
            name == fn_name
                || args
                    .iter()
                    .any(|arg| expr_has_unconditional_call_to(arg, fn_name))
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            expr_has_unconditional_call_to(inner, fn_name)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            expr_has_unconditional_call_to(lhs, fn_name)
                || expr_has_unconditional_call_to(rhs, fn_name)
        }
        Expr::Block(block) => block_has_unconditional_call_to(block, fn_name),
        Expr::FieldAccess { target, .. } => expr_has_unconditional_call_to(target, fn_name),
        Expr::RecordLit { fields, .. } => fields
            .iter()
            .any(|(_, val)| expr_has_unconditional_call_to(val, fn_name)),
        Expr::Perform { args, .. } => args
            .iter()
            .any(|arg| expr_has_unconditional_call_to(arg, fn_name)),
        // Branching expressions (`if`, `match`) can carry a base case.
        Expr::If { cond, .. } => expr_has_unconditional_call_to(cond, fn_name),
        Expr::Match { scrutinee, .. } => expr_has_unconditional_call_to(scrutinee, fn_name),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => false,
    }
}

// ============================================================================
// Pass 6: Exhaustiveness & Conservation Spec Check
// ============================================================================

fn check_exhaustiveness_and_conservation(prog: &Program, collector: &mut FindingCollector) {
    let mut enum_variants: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for en in &prog.enums {
        let variants: BTreeSet<String> = en.variants.iter().cloned().collect();
        enum_variants.insert(en.name.clone(), variants);
    }

    for func in &prog.functions {
        check_fn_match_exhaustiveness(func, &enum_variants, collector);
    }

    for spec in &prog.specs {
        if spec.params.len() < 3 {
            collector.push(
                "E-VER-CONSERVATION-FAIL",
                spec.span.line.max(1),
                spec.span.col.max(1),
                format!(
                    "conservation spec `{}` requires at least 3 parameters (source, target, amount)",
                    spec.name
                ),
            );
        }
    }

    for design in &prog.designs {
        check_design_conservation(design, collector);
    }
}

fn check_fn_match_exhaustiveness(
    func: &FnDecl,
    enum_variants: &BTreeMap<String, BTreeSet<String>>,
    collector: &mut FindingCollector,
) {
    check_block_matches(&func.body, enum_variants, collector);
}

fn check_block_matches(
    block: &Block,
    enum_variants: &BTreeMap<String, BTreeSet<String>>,
    collector: &mut FindingCollector,
) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Let { value, .. }
            | Stmt::Var { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return { value, .. } => {
                check_expr_matches(value, enum_variants, collector);
            }
            Stmt::Expr { expr, .. } => check_expr_matches(expr, enum_variants, collector),
            Stmt::For {
                start, end, body, ..
            } => {
                check_expr_matches(start, enum_variants, collector);
                check_expr_matches(end, enum_variants, collector);
                check_block_matches(body, enum_variants, collector);
            }
        }
    }
    if let Some(ref tail) = block.tail {
        check_expr_matches(tail, enum_variants, collector);
    }
}

fn check_expr_matches(
    expr: &Expr,
    enum_variants: &BTreeMap<String, BTreeSet<String>>,
    collector: &mut FindingCollector,
) {
    match expr {
        Expr::Match { scrutinee, arms } => {
            check_expr_matches(scrutinee, enum_variants, collector);
            let mut seen_variants = BTreeSet::new();
            let mut matched_enum: Option<&str> = None;

            for arm in arms {
                if matched_enum.is_none() {
                    matched_enum = Some(arm.enum_name.as_str());
                }
                if !seen_variants.insert(arm.variant.clone()) {
                    collector.push(
                        "E-TYP-UNREACHABLE-ARM",
                        arm.span.line.max(1),
                        arm.span.col.max(1),
                        format!(
                            "duplicate match arm `{}.{}` is unreachable",
                            arm.enum_name, arm.variant
                        ),
                    );
                }
                check_expr_matches(&arm.body, enum_variants, collector);
            }

            if let Some(enum_name) = matched_enum
                && let Some(expected_variants) = enum_variants.get(enum_name)
            {
                let missing: Vec<&str> = expected_variants
                    .difference(&seen_variants)
                    .map(String::as_str)
                    .collect();
                if !missing.is_empty() {
                    let (line, col) = arms
                        .first()
                        .map(|a| (a.span.line.max(1), a.span.col.max(1)))
                        .unwrap_or((1, 1));
                    let msg = format!(
                        "non-exhaustive match on `{enum_name}`: missing variant(s) {}",
                        missing.join(", ")
                    );
                    collector.push("E-TYP-NON-EXHAUSTIVE-MATCH", line, col, msg.clone());
                    collector.push("E-CHK-NON-EXHAUSTIVE-MATCH", line, col, msg);
                }
            }
        }
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => {
            check_expr_matches(inner, enum_variants, collector)
        }
        Expr::BinOp { lhs, rhs, .. } => {
            check_expr_matches(lhs, enum_variants, collector);
            check_expr_matches(rhs, enum_variants, collector);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            check_expr_matches(cond, enum_variants, collector);
            check_expr_matches(then_expr, enum_variants, collector);
            check_expr_matches(else_expr, enum_variants, collector);
        }
        Expr::Call { args, .. } | Expr::Perform { args, .. } => {
            for arg in args {
                check_expr_matches(arg, enum_variants, collector);
            }
        }
        Expr::RecordLit { fields, .. } => {
            for (_, val) in fields {
                check_expr_matches(val, enum_variants, collector);
            }
        }
        Expr::FieldAccess { target, .. } => check_expr_matches(target, enum_variants, collector),
        Expr::Block(block) => check_block_matches(block, enum_variants, collector),
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeltaDirection {
    Increase,
    Decrease,
    Identity,
    Unknown,
}

fn classify_state_update_direction(state_name: &str, expr: &Expr) -> DeltaDirection {
    match expr {
        Expr::Var(v) if v == state_name => DeltaDirection::Identity,
        Expr::BinOp { op, lhs, .. } => {
            let lhs_is_self = matches!(lhs.as_ref(), Expr::Var(v) if v == state_name);
            if !lhs_is_self {
                return DeltaDirection::Unknown;
            }
            match op {
                BinOp::Add | BinOp::CheckedAdd => DeltaDirection::Increase,
                BinOp::Sub | BinOp::CheckedSub => DeltaDirection::Decrease,
                _ => DeltaDirection::Unknown,
            }
        }
        _ => DeltaDirection::Unknown,
    }
}

fn check_design_conservation(design: &DesignDecl, collector: &mut FindingCollector) {
    let state_names: BTreeSet<&str> = design.states.iter().map(|s| s.name.as_str()).collect();

    for spec in &design.specs {
        match spec {
            DesignSpecItem::ConservesSingle(field) => {
                if !state_names.contains(field.as_str()) {
                    collector.push(
                        "E-VER-CONSERVATION-FAIL",
                        design.span.line.max(1),
                        design.span.col.max(1),
                        format!(
                            "design `{}` declares `conserves {field}` but `{field}` is not a state field",
                            design.name
                        ),
                    );
                    continue;
                }
                for tr in &design.transitions {
                    for (target, rhs) in &tr.updates {
                        if target == field
                            && classify_state_update_direction(field, rhs)
                                != DeltaDirection::Identity
                        {
                            collector.push(
                                "E-VER-CONSERVATION-FAIL",
                                tr.span.line.max(1),
                                tr.span.col.max(1),
                                format!(
                                    "transition `{}` in design `{}` mutates single-conserved field `{field}`",
                                    tr.cmd_name, design.name
                                ),
                            );
                        }
                    }
                }
            }
            DesignSpecItem::ConservesPair(a, b) => {
                if !state_names.contains(a.as_str()) || !state_names.contains(b.as_str()) {
                    collector.push(
                        "E-VER-CONSERVATION-FAIL",
                        design.span.line.max(1),
                        design.span.col.max(1),
                        format!(
                            "design `{}` declares `conserves {a} + {b}` referencing an undeclared state field",
                            design.name
                        ),
                    );
                    continue;
                }
                for tr in &design.transitions {
                    let update_a = tr.updates.iter().find(|(k, _)| k == a);
                    let update_b = tr.updates.iter().find(|(k, _)| k == b);
                    match (update_a, update_b) {
                        (Some((_, rhs_a)), None) => {
                            if classify_state_update_direction(a, rhs_a) != DeltaDirection::Identity
                            {
                                collector.push(
                                    "E-VER-CONSERVATION-FAIL",
                                    tr.span.line.max(1),
                                    tr.span.col.max(1),
                                    format!(
                                        "transition `{}` in design `{}` updates `{a}` without balancing `{b}`",
                                        tr.cmd_name, design.name
                                    ),
                                );
                            }
                        }
                        (None, Some((_, rhs_b))) => {
                            if classify_state_update_direction(b, rhs_b) != DeltaDirection::Identity
                            {
                                collector.push(
                                    "E-VER-CONSERVATION-FAIL",
                                    tr.span.line.max(1),
                                    tr.span.col.max(1),
                                    format!(
                                        "transition `{}` in design `{}` updates `{b}` without balancing `{a}`",
                                        tr.cmd_name, design.name
                                    ),
                                );
                            }
                        }
                        (Some((_, rhs_a)), Some((_, rhs_b))) => {
                            let dir_a = classify_state_update_direction(a, rhs_a);
                            let dir_b = classify_state_update_direction(b, rhs_b);
                            if (dir_a == DeltaDirection::Increase
                                && dir_b == DeltaDirection::Increase)
                                || (dir_a == DeltaDirection::Decrease
                                    && dir_b == DeltaDirection::Decrease)
                            {
                                collector.push(
                                    "E-VER-CONSERVATION-FAIL",
                                    tr.span.line.max(1),
                                    tr.span.col.max(1),
                                    format!(
                                        "transition `{}` in design `{}` moves `{a}` and `{b}` in the same direction, violating `{a} + {b}` conservation",
                                        tr.cmd_name, design.name
                                    ),
                                );
                            }
                        }
                        (None, None) => {}
                    }
                }
            }
            DesignSpecItem::Must(_) => {}
        }
    }
}

// ============================================================================
// Human & SARIF 2.1.0 Multi-Finding Renderers
// ============================================================================

fn render_human_report(
    file: &str,
    src: &str,
    passes_executed: &[String],
    findings: &[DeepCheckFinding],
) -> String {
    if findings.is_empty() {
        return format!(
            "ok: `{file}` passed all {} deep-check passes ({}) with 0 findings.\n",
            passes_executed.len(),
            passes_executed.join(", ")
        );
    }

    let mut out = String::new();
    for (idx, finding) in findings.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let rendered = RenderedDiagnostic::render_human(
            file,
            src,
            finding.line,
            finding.col,
            &finding.code,
            &finding.message,
        );
        out.push_str(&rendered);
    }
    out
}

fn render_multi_sarif_json(file: &str, src: &str, findings: &[DeepCheckFinding]) -> String {
    // Collect unique rules in deterministic BTreeMap order by code.
    let mut rules: BTreeMap<&str, (&str, &str, &str)> = BTreeMap::new();
    for f in findings {
        rules.entry(f.code.as_str()).or_insert_with(|| {
            if let Some(spec) = lookup_code(&f.code) {
                (spec.title, spec.plain_explanation, spec.fix_hint)
            } else {
                (
                    f.code.as_str(),
                    f.plain_explanation.as_str(),
                    f.fix_hint.as_str(),
                )
            }
        });
    }

    let mut rules_json = String::new();
    for (idx, (code, (title, explanation, fix_hint))) in rules.iter().enumerate() {
        if idx > 0 {
            rules_json.push_str(",\n");
        }
        rules_json.push_str(&format!(
            concat!(
                "            {{\n",
                "              \"id\": \"{esc_code}\",\n",
                "              \"name\": \"{esc_title}\",\n",
                "              \"shortDescription\": {{ \"text\": \"{esc_title}\" }},\n",
                "              \"fullDescription\": {{ \"text\": \"{esc_explanation}\" }},\n",
                "              \"help\": {{ \"text\": \"{esc_fix}\" }}\n",
                "            }}"
            ),
            esc_code = escape_json_str(code),
            esc_title = escape_json_str(title),
            esc_explanation = escape_json_str(explanation),
            esc_fix = escape_json_str(fix_hint),
        ));
    }

    let esc_file = escape_json_str(file);
    let mut results_json = String::new();
    for (idx, f) in findings.iter().enumerate() {
        if idx > 0 {
            results_json.push_str(",\n");
        }
        let snippet = extract_source_line(src, f.line);
        let combined_message = if f.message.is_empty() {
            f.plain_explanation.clone()
        } else {
            format!("{} — {}", f.message, f.plain_explanation)
        };
        results_json.push_str(&format!(
            concat!(
                "        {{\n",
                "          \"ruleId\": \"{esc_code}\",\n",
                "          \"level\": \"error\",\n",
                "          \"message\": {{ \"text\": \"{esc_message}\" }},\n",
                "          \"locations\": [\n",
                "            {{\n",
                "              \"physicalLocation\": {{\n",
                "                \"artifactLocation\": {{ \"uri\": \"{esc_file}\" }},\n",
                "                \"region\": {{\n",
                "                  \"startLine\": {line},\n",
                "                  \"startColumn\": {col},\n",
                "                  \"snippet\": {{ \"text\": \"{esc_snippet}\" }}\n",
                "                }}\n",
                "              }}\n",
                "            }}\n",
                "          ]\n",
                "        }}"
            ),
            esc_code = escape_json_str(&f.code),
            esc_message = escape_json_str(&combined_message),
            esc_file = esc_file,
            line = f.line,
            col = f.col,
            esc_snippet = escape_json_str(snippet),
        ));
    }

    let rules_block = if rules_json.is_empty() {
        "[]".to_string()
    } else {
        format!("[\n{rules_json}\n          ]")
    };
    let results_block = if results_json.is_empty() {
        "[]".to_string()
    } else {
        format!("[\n{results_json}\n      ]")
    };

    format!(
        concat!(
            "{{\n",
            "  \"$schema\": \"https://json.schemastore.org/sarif-2.1.0.json\",\n",
            "  \"version\": \"2.1.0\",\n",
            "  \"runs\": [\n",
            "    {{\n",
            "      \"tool\": {{\n",
            "        \"driver\": {{\n",
            "          \"name\": \"giftc\",\n",
            "          \"version\": \"1.0.0\",\n",
            "          \"rules\": {rules_block}\n",
            "        }}\n",
            "      }},\n",
            "      \"results\": {results_block}\n",
            "    }}\n",
            "  ]\n",
            "}}\n"
        ),
        rules_block = rules_block,
        results_block = results_block,
    )
}

fn extract_source_line(src: &str, one_based_line: usize) -> &str {
    src.lines()
        .nth(one_based_line.saturating_sub(1))
        .unwrap_or("")
}

fn escape_json_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_program_passes_all_six_deep_check_passes() {
        let src = r#"
            type Ledger = { from_bal: Int, to_bal: Int };
            type TxKind = Transfer | Fee | Refund;
            spec conserves ledger_total(a: Int, b: Int, amt: Int);

            fn adjust(kind: TxKind, amt: Int) -> Int {
                match kind {
                    TxKind.Transfer => amt,
                    TxKind.Fee => amt +? 5,
                    TxKind.Refund => 0 -? amt,
                }
            }

            fn apply(l: Ledger, kind: TxKind, amt: Int) -> Ledger {
                let delta = adjust(kind, amt);
                Ledger {
                    from_bal: l.from_bal -? delta,
                    to_bal: l.to_bal +? delta,
                }
            }
        "#;

        let report = run_full_deep_check("ledger.gift", src);
        assert!(
            report.passed,
            "expected clean program to pass, got findings: {:?}",
            report.findings
        );
        assert!(report.findings.is_empty());
        assert_eq!(report.file, "ledger.gift");
        assert_eq!(report.passes_executed.len(), 6);
        assert!(
            report
                .human_report
                .contains("passed all 6 deep-check passes")
        );
        assert!(report.sarif_json.contains("\"version\": \"2.1.0\""));
        assert!(report.sarif_json.contains("\"results\": []"));
    }

    #[test]
    fn rejects_at_attribute_with_canonical_e_syn_no_at_attr() {
        let src = "@inline\nfn id(x: Int) -> Int { x }\n";
        let report = run_full_deep_check("at_test.gift", src);
        assert!(!report.passed);
        let finding = report
            .findings
            .iter()
            .find(|f| f.code == "E-SYN-NO-AT-ATTR")
            .expect("expected E-SYN-NO-AT-ATTR finding");
        assert_eq!(finding.line, 1);
        assert_eq!(finding.col, 1);
        assert!(!finding.plain_explanation.is_empty());
        assert!(!finding.fix_hint.is_empty());
        assert!(report.human_report.contains("error[E-SYN-NO-AT-ATTR]"));
        assert!(
            report
                .sarif_json
                .contains("\"ruleId\": \"E-SYN-NO-AT-ATTR\"")
        );
    }

    #[test]
    fn rejects_determinism_ban_hashmap_hashset_and_day_duration() {
        let src = r#"
            fn bad() -> Int {
                let m = HashMap::new();
                let s = HashSet::new();
                let timeout = 1d;
                0
            }
        "#;
        let report = run_full_deep_check("nondet.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-COL-NONDETERMINISTIC" && f.message.contains("HashMap"))
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-COL-NONDETERMINISTIC" && f.message.contains("HashSet"))
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-LIT-DURATION-NO-DAYS")
        );
    }

    #[test]
    fn allows_fixed_scale_decimals_and_hour_durations() {
        let src = r#"
            fn pricing() -> Int {
                let price = 10.50d;
                let ttl = 24h;
                1
            }
        "#;
        let report = run_full_deep_check("valid_lits.gift", src);
        assert!(
            !report
                .findings
                .iter()
                .any(|f| f.code == "E-LIT-DURATION-NO-DAYS"),
            "valid decimal `10.50d` and duration `24h` must not trigger E-LIT-DURATION-NO-DAYS"
        );
    }

    #[test]
    fn rejects_zone_c_ffi_extern_and_unsafe_in_zone_a_and_b() {
        let src = r#"
            extern "C" fn raw_c_call() -> Int;
            fn bad_zone_a() -> Int {
                unsafe { 1 }
            }
        "#;
        let report = run_full_deep_check("ffi_leak.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code.starts_with("E-EFF-") && f.message.contains("Zone C FFI"))
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code.starts_with("E-OWN-") && f.message.contains("unsafe"))
        );
    }

    #[test]
    fn rejects_unbounded_while_true_and_allows_bounded_loop() {
        let unbounded = "fn spin() -> Int {\n    while true {\n    }\n    0\n}\n";
        let report_bad = run_full_deep_check("spin.gift", unbounded);
        assert!(!report_bad.passed);
        assert!(
            report_bad
                .findings
                .iter()
                .any(|f| f.code == "E-VER-TERMINATION-UNPROVEN")
        );

        let bounded = "// decreases remaining\nfn bounded_loop() -> Int {\n    // max_iters = 64\n    while true {\n    }\n    0\n}\n";
        let report_bounded = run_full_deep_check("bounded.gift", bounded);
        assert!(
            !report_bounded
                .findings
                .iter()
                .any(|f| f.code == "E-VER-TERMINATION-UNPROVEN"),
            "loop annotated with max_iters must not trigger E-VER-TERMINATION-UNPROVEN"
        );
    }

    #[test]
    fn rejects_unconditional_recursion_stack_bound() {
        let src = r#"
            fn diverge(n: Int) -> Int {
                diverge(n +? 1)
            }
        "#;
        let report = run_full_deep_check("recurse.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-OWN-STACK-OVERFLOW-BOUND")
        );
    }

    #[test]
    fn rejects_non_exhaustive_match_and_type_effect_violations() {
        let src = r#"
            type TxKind = Transfer | Fee | Refund;
            effect IO;

            fn log_val(x: Int) -> Int with IO {
                IO.write(x)
            }

            fn bad_match(k: TxKind, amt: Int) -> Int {
                match k {
                    TxKind.Transfer => amt,
                    TxKind.Fee => amt +? 1,
                }
            }

            fn pure_calling_io(x: Int) -> Int {
                log_val(x)
            }
        "#;
        let report = run_full_deep_check("types_eff.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-TYP-NON-EXHAUSTIVE-MATCH"),
            "expected E-TYP-NON-EXHAUSTIVE-MATCH in {:?}",
            report.findings
        );
        assert!(
            report.findings.iter().any(|f| f.code.starts_with("E-EFF-")),
            "expected E-EFF-* finding in {:?}",
            report.findings
        );
    }

    #[test]
    fn rejects_forbidden_float_type() {
        let src = "fn bad_float(x: f64) -> f64 { x }\n";
        let report = run_full_deep_check("float.gift", src);
        assert!(!report.passed);
        assert!(report.findings.iter().any(|f| f.code == "E-TYP-NO-FLOAT"));
    }

    #[test]
    fn rejects_unbalanced_design_conservation_transition() {
        let src = r#"
            design Vault {
                state hot: Int = 100;
                state cold: Int = 200;
                spec conserves hot + cold;
                on Leak(amt: Int) when amt > 0 {
                    hot = hot -? amt;
                }
            }
        "#;
        let report = run_full_deep_check("vault.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-VER-CONSERVATION-FAIL"),
            "expected E-VER-CONSERVATION-FAIL in {:?}",
            report.findings
        );
    }

    #[test]
    fn ignores_forbidden_tokens_inside_comments_and_strings() {
        let src = r#"
            // @inline HashMap HashSet 1d extern unsafe while true f64
            /* @attr HashMap 7d extern "C" unsafe *const */
            fn clean_with_comments() -> Int {
                let note = "@attr HashMap 1d extern unsafe while true";
                42
            }
        "#;
        let report = run_full_deep_check("comments.gift", src);
        assert!(
            report.passed,
            "comments and strings must not trigger false positives: {:?}",
            report.findings
        );
    }

    #[test]
    fn sarif_output_is_deterministic_and_escapes_special_chars() {
        let src = "@bad\nlet m = HashMap::new();\n";
        let r1 = run_full_deep_check("dir\\sub\"file.gift", src);
        let r2 = run_full_deep_check("dir\\sub\"file.gift", src);
        assert_eq!(r1, r2);
        assert!(
            r1.sarif_json
                .contains("\"uri\": \"dir\\\\sub\\\"file.gift\"")
        );
        assert!(r1.sarif_json.contains("\"id\": \"E-SYN-NO-AT-ATTR\""));
        assert!(r1.sarif_json.contains("\"id\": \"E-COL-NONDETERMINISTIC\""));
    }

    #[test]
    fn rejects_runtime_type_inspect_and_loop_ctrl_outside_loop_and_runs_paradigm_bridge() {
        let bad_rtti_and_loop = r#"
            fn bad(x: Int) -> Int {
                let k = typeof(x);
                break;
                x
            }
        "#;
        let report = run_full_deep_check("rtti_loop.gift", bad_rtti_and_loop);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-TYP-NO-RUNTIME-TYPE-INSPECT"),
            "expected E-TYP-NO-RUNTIME-TYPE-INSPECT in {:?}",
            report.findings
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-PAR-LOOP-CTRL-OUTSIDE-LOOP"),
            "expected E-PAR-LOOP-CTRL-OUTSIDE-LOOP in {:?}",
            report.findings
        );

        let bad_hir = r#"
            type Mode = Fast | Safe;
            fn bad_hir(m: Mode, x: Int) -> Int {
                let flag: Bool = 1;
                if x { 1 } else { true }
            }
        "#;
        let hir_report = run_full_deep_check("paradigm_bridge.gift", bad_hir);
        assert!(!hir_report.passed);
        assert!(
            hir_report
                .findings
                .iter()
                .any(|f| f.code == "E-TYP-LET-MISMATCH"),
            "expected E-TYP-LET-MISMATCH from FinalParadigmChecker bridge in {:?}",
            hir_report.findings
        );
        assert!(
            hir_report
                .findings
                .iter()
                .any(|f| f.code == "E-TYP-COND-NOT-BOOL"),
            "expected E-TYP-COND-NOT-BOOL from FinalParadigmChecker bridge in {:?}",
            hir_report.findings
        );
        assert!(
            hir_report
                .findings
                .iter()
                .any(|f| f.code == "E-TYP-WHEN-BRANCH-MISMATCH"),
            "expected E-TYP-WHEN-BRANCH-MISMATCH from FinalParadigmChecker bridge in {:?}",
            hir_report.findings
        );
    }

    #[test]
    fn allows_loop_control_inside_bounded_for_loop() {
        let valid_loop = r#"
            fn bounded(n: Int) -> Int {
                for i in 0..10 {
                    when i == n {
                        break
                    }
                }
                0
            }
        "#;
        let report = run_full_deep_check("valid_loop.gift", valid_loop);
        assert!(
            !report
                .findings
                .iter()
                .any(|f| f.code == "E-PAR-LOOP-CTRL-OUTSIDE-LOOP"),
            "break inside for loop must not trigger E-PAR-LOOP-CTRL-OUTSIDE-LOOP: {:?}",
            report.findings
        );
    }

    #[test]
    fn emits_e_chk_non_exhaustive_match_on_missing_enum_variant() {
        let src = r#"
            type Color = Red | Green | Blue;
            fn pick(c: Color) -> Int {
                match c {
                    Color.Red => 1,
                    Color.Green => 2,
                }
            }
        "#;
        let report = run_full_deep_check("match_missing.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-CHK-NON-EXHAUSTIVE-MATCH"),
            "expected E-CHK-NON-EXHAUSTIVE-MATCH in {:?}",
            report.findings
        );
    }

    #[test]
    fn emits_e_chk_type_mismatch_on_mismatched_binding() {
        let src = r#"
            fn bad_ty(x: Int) -> Bool {
                let flag: Bool = x;
                flag
            }
        "#;
        let report = run_full_deep_check("type_mismatch.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-CHK-TYPE-MISMATCH"),
            "expected E-CHK-TYPE-MISMATCH in {:?}",
            report.findings
        );
    }

    #[test]
    fn emits_e_chk_unknown_type_on_undefined_type_ref() {
        let src = r#"
            fn uses_missing(x: MissingType) -> Int {
                0
            }
        "#;
        let report = run_full_deep_check("unknown_type.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-CHK-UNKNOWN-TYPE"),
            "expected E-CHK-UNKNOWN-TYPE in {:?}",
            report.findings
        );
    }

    #[test]
    fn emits_e_mut_external_param_forbidden_and_allows_local_var() {
        let bad = r#"
            fn mutate_param(x: Int) -> Int {
                x = x +? 1;
                x
            }
        "#;
        let bad_report = run_full_deep_check("mut_param.gift", bad);
        assert!(!bad_report.passed);
        assert!(
            bad_report
                .findings
                .iter()
                .any(|f| f.code == "E-MUT-EXTERNAL-PARAM-FORBIDDEN"),
            "expected E-MUT-EXTERNAL-PARAM-FORBIDDEN in {:?}",
            bad_report.findings
        );

        let ok = r#"
            fn local_slot(x: Int) -> Int {
                var acc = x;
                acc = acc +? 1;
                acc
            }
        "#;
        let ok_report = run_full_deep_check("local_var.gift", ok);
        assert!(
            !ok_report
                .findings
                .iter()
                .any(|f| f.code == "E-MUT-EXTERNAL-PARAM-FORBIDDEN"),
            "local var mutation must not emit E-MUT-EXTERNAL-PARAM-FORBIDDEN: {:?}",
            ok_report.findings
        );
    }

    #[test]
    fn emits_e_scope_field_shadow_on_design_transition_param() {
        let src = r#"
            design Vault {
                state hot: Int = 100;
                state cold: Int = 200;
                spec conserves hot + cold;
                on Move(hot: Int) when hot > 0 {
                    hot = hot -? 1;
                    cold = cold +? 1;
                }
            }
        "#;
        let report = run_full_deep_check("field_shadow.gift", src);
        assert!(!report.passed);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.code == "E-SCOPE-FIELD-SHADOW"),
            "expected E-SCOPE-FIELD-SHADOW in {:?}",
            report.findings
        );
    }

    #[test]
    fn emits_e_typ_zone_a_float_on_float_type_and_literal() {
        let bad_ty = "fn bad_f(x: f64) -> f64 { x }\n";
        let ty_report = run_full_deep_check("zone_a_f64.gift", bad_ty);
        assert!(!ty_report.passed);
        assert!(
            ty_report
                .findings
                .iter()
                .any(|f| f.code == "E-TYP-ZONE-A-FLOAT"),
            "expected E-TYP-ZONE-A-FLOAT for f64 in {:?}",
            ty_report.findings
        );

        let bad_lit = "fn bad_lit() -> Int {\n    let pi = 3.14;\n    0\n}\n";
        let lit_report = run_full_deep_check("zone_a_lit.gift", bad_lit);
        assert!(!lit_report.passed);
        assert!(
            lit_report
                .findings
                .iter()
                .any(|f| f.code == "E-TYP-ZONE-A-FLOAT"),
            "expected E-TYP-ZONE-A-FLOAT for raw float literal in {:?}",
            lit_report.findings
        );
    }

    #[test]
    fn emits_e_type_boundary_signature_required_on_missing_annotations() {
        let missing_param = "fn missing_param_ty(x) -> Int { x }\n";
        let param_report = run_full_deep_check("missing_param.gift", missing_param);
        assert!(!param_report.passed);
        assert!(
            param_report
                .findings
                .iter()
                .any(|f| f.code == "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED"),
            "expected E-TYPE-BOUNDARY-SIGNATURE-REQUIRED for untyped param in {:?}",
            param_report.findings
        );

        let missing_ret = "fn missing_ret_ty(x: Int) { x }\n";
        let ret_report = run_full_deep_check("missing_ret.gift", missing_ret);
        assert!(!ret_report.passed);
        assert!(
            ret_report
                .findings
                .iter()
                .any(|f| f.code == "E-TYPE-BOUNDARY-SIGNATURE-REQUIRED"),
            "expected E-TYPE-BOUNDARY-SIGNATURE-REQUIRED for missing return type in {:?}",
            ret_report.findings
        );
    }
}

// ============================================================================
// ADR-072 / ADR-073 Pipeline Invariants (EB-2 Three-Zone & P-1 Surface)
// ============================================================================

/// Canonical P-1 check pipeline output produced by [`check_p1_canonical_pipeline`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P1CanonicalPipelineReport {
    pub module_name: String,
    pub lowered_program: Program,
    pub spine_report: crate::spine_driver::SpineP1FullReport,
}

/// Canonical P-1 static check pipeline entry point (ADR-072 / ADR-073).
///
/// Routes directly through `v27_unified_direct_lower::lower_p1_source_direct`
/// and `spine_driver::spine_p1_check_source`, bypassing legacy v1 surface passes.
pub fn check_p1_canonical_pipeline(
    module_name: &str,
    source: &str,
) -> Result<P1CanonicalPipelineReport, Vec<String>> {
    let lowered_program = crate::v27_unified_direct_lower::lower_p1_source_direct(source)?;
    let spine_report = crate::spine_driver::spine_p1_check_source(module_name, source)?;
    Ok(P1CanonicalPipelineReport {
        module_name: module_name.to_string(),
        lowered_program,
        spine_report,
    })
}

/// 核验 ADR-072 / ADR-073 管线核心不变量：
///
///   EB-2 三区执行域路由与单向依赖边界（`ZoneC -> ZoneB -> ZoneA`，禁止反向耦合 Zone C）；
///
///   Zone C 宿主 FFI 零污染门禁（Zone A / Zone B 拒绝 `extern` / `unsafe`）；
///
///   P-1 22 词零重载表层契约（合法源码通过，`;` / `@` / `/*` / `?.` / 遗留顶层关键字被拒绝）。
pub fn verify_adr073_pipeline_invariants() -> bool {
    use crate::v27_unified_cst::validate_p1_zero_overload_surface;
    use crate::v27_unified_direct_lower::{Eb2ExecutionZone, classify_eb2_zone};

    // 1. EB-2 三区路由与单向边界校验
    let zone_a = classify_eb2_zone(false, false);
    let zone_b = classify_eb2_zone(true, false);
    let zone_c_pure_ffi = classify_eb2_zone(false, true);
    let zone_c_heap_ffi = classify_eb2_zone(true, true);

    let routing_ok = zone_a == Eb2ExecutionZone::ZoneACoreM0
        && zone_b == Eb2ExecutionZone::ZoneBDistM2
        && zone_c_pure_ffi == Eb2ExecutionZone::ZoneCAppHost
        && zone_c_heap_ffi == Eb2ExecutionZone::ZoneCAppHost
        && !zone_a.is_zone_c_isolated()
        && !zone_b.is_zone_c_isolated()
        && zone_c_pure_ffi.is_zone_c_isolated()
        && zone_c_heap_ffi.is_zone_c_isolated();

    let unidirectional_ok = zone_a.can_depend_on(Eb2ExecutionZone::ZoneACoreM0)
        && !zone_a.can_depend_on(Eb2ExecutionZone::ZoneBDistM2)
        && !zone_a.can_depend_on(Eb2ExecutionZone::ZoneCAppHost)
        && zone_b.can_depend_on(Eb2ExecutionZone::ZoneACoreM0)
        && zone_b.can_depend_on(Eb2ExecutionZone::ZoneBDistM2)
        && !zone_b.can_depend_on(Eb2ExecutionZone::ZoneCAppHost)
        && zone_c_pure_ffi.can_depend_on(Eb2ExecutionZone::ZoneACoreM0)
        && zone_c_pure_ffi.can_depend_on(Eb2ExecutionZone::ZoneBDistM2)
        && zone_c_pure_ffi.can_depend_on(Eb2ExecutionZone::ZoneCAppHost);

    // 2. Zone C 零污染静态门禁校验
    let ffi_probe = r#"extern "C" fn raw_host_hook() { unsafe {} }"#;
    let zone_c_gate_ok =
        !scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneACoreM0, ffi_probe)
            .is_empty()
            && !scan_surface_source_for_zone_c_violations(ExecutionZone::ZoneBDistM2, ffi_probe)
                .is_empty();

    // 3. P-1 22 词零重载表层契约校验
    let p1_valid_sample = "unit Account { balance: Int }\ndecide credit(a: Account, amt: Int) -> Int {\n    a.balance + amt\n}\n";
    let p1_forbidden_samples = [
        "unit A { x: Int };\n",
        "@inline\ndecide f() -> Int { 1 }\n",
        "/* block comment */\ndecide f() -> Int { 1 }\n",
        "decide f(x: Int) -> Int { x?.y }\n",
        "pub fn legacy() -> Int { 1 }\n",
    ];
    let p1_surface_ok = validate_p1_zero_overload_surface(p1_valid_sample).is_ok()
        && p1_forbidden_samples
            .iter()
            .all(|sample| validate_p1_zero_overload_surface(sample).is_err());

    routing_ok && unidirectional_ok && zone_c_gate_ok && p1_surface_ok
}

#[cfg(test)]
mod adr073_pipeline_invariants_tests {
    use super::{check_p1_canonical_pipeline, verify_adr073_pipeline_invariants};

    #[test]
    fn adr073_three_zone_boundary_and_p1_surface_invariants_hold() {
        assert!(verify_adr073_pipeline_invariants());
    }

    #[test]
    fn p1_canonical_pipeline_checks_valid_source_and_rejects_legacy_syntax() {
        let valid = "\
type Account { balance: Int }
unit Ledger { total: Int }
fn credit(a: Int, amt: Int) -> Int {
    bind next = a + amt
    next
}
";
        let report = check_p1_canonical_pipeline("p1_pipeline_demo", valid)
            .expect("canonical P-1 pipeline must accept valid P-1 source");
        assert_eq!(report.module_name, "p1_pipeline_demo");
        assert_eq!(report.lowered_program.records.len(), 2);
        assert_eq!(report.lowered_program.functions.len(), 1);
        assert_eq!(report.spine_report.hir_types, 1);
        assert_eq!(report.spine_report.hir_units, 1);
        assert_eq!(report.spine_report.hir_fns, 1);
        assert!(report.spine_report.wall2_tag.starts_with("GFC1-V2-P1:"));

        let bad = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        assert!(check_p1_canonical_pipeline("p1_pipeline_bad", bad).is_err());
    }
}
