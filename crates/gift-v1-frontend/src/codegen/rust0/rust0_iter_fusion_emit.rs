// SPDX-License-Identifier: MPL-2.0
// @spec(RUST0-MASTERPIECE-ITER-FUSION)
#![forbid(unsafe_code)]

//! Single-Pass Iterator Fusion Emitter & Zero-Intermediate-`Vec` Rust-0 Rewriter.
//!
//! Provides two deterministic, memory-safe capabilities for Stage 6A Rust-0 codegen:
//!
//!   **Direct Fused Emission**:
//!
//!   [`emit_fused_rust0_pipeline`] lowers a [`PipeStage`] sequence plus [`PipeTerminal`]
//!      into a single-pass, zero-intermediate-`Vec` idiomatic Rust 2024 iterator chain
//!      (`.iter().copied()` for `Copy` elements, `.iter()` for borrowed elements, and
//!      `Vec::with_capacity(...)` pre-allocation when collecting with a known capacity hint).
//!
//!   [`emit_fused_imperative_loop`] lowers the same pipeline into a Zone A zero-alloc
//!      `#![no_std]` hot loop with explicit short-circuiting (`break` / `continue`).
//!
//!   **Post-Emission Rust-0 Source Rewriter**:
//!
//!   [`fuse_intermediate_vec_chains_in_rust0`] performs a comment- and string-literal-aware
//!      fixed-point pass over emitted Rust-0 source to eliminate redundant
//!      `.collect::<Vec<...>>().into_iter()` materializations and rewrite `.iter().cloned()`
//!      on verified `Copy` element collections to `.iter().copied()`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Maximum fixed-point passes executed by [`fuse_intermediate_vec_chains_in_rust0`].
const MAX_FUSION_PASSES: usize = 8;

/// Built-in Rust integer and scalar `Copy` types (strictly integer/bool/char/unit).
const BUILTIN_COPY_TYPES: &[&str] = &[
    "bool", "char", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128",
    "usize", "()",
];

// ============================================================================
// Public Pipeline IR Types
// ============================================================================

/// A single lazy transformation stage in a fused iterator pipeline.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum PipeStage {
    /// Retains elements matching the predicate closure or function path.
    Filter(String),
    /// Transforms each element using the mapping closure or function path.
    Map(String),
    /// Yields at most the given number of elements and stops immediately.
    Take(usize),
    /// Discards the given number of leading elements.
    Skip(usize),
    /// Pairs each element with its 0-based `usize` index.
    Enumerate,
}

/// Terminal consumer that drives a fused single-pass iterator pipeline.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum PipeTerminal {
    /// Left fold with an initial accumulator expression and binary folder closure/function.
    Fold { init: String, body: String },
    /// Sums all surviving elements into a scalar accumulator.
    Sum,
    /// Counts all surviving elements as `usize`.
    Count,
    /// Short-circuiting existential predicate check.
    Any(String),
    /// Short-circuiting universal predicate check.
    All(String),
    /// Collects surviving elements into a `Vec`, optionally pre-allocating with a capacity hint.
    CollectVec { capacity_hint: Option<String> },
}

/// Artifact returned by [`emit_fused_rust0_pipeline`] and [`emit_fused_imperative_loop`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FusedPipelineArtifact {
    /// Emitted zero-intermediate-`Vec` single-pass Rust 2024 expression or block.
    pub rust_expr: String,
    /// `true` for an idiomatic iterator chain, `false` for a Zone A imperative loop.
    pub is_iterator_chain: bool,
    /// `true` when the emitted code requires zero heap allocations (`#![no_std]` compatible).
    pub is_zero_alloc: bool,
    /// Number of intermediate stages fused into the single pass.
    pub fused_stage_count: usize,
    /// Number of intermediate `Vec` allocations avoided compared to eager stage-by-stage evaluation.
    pub intermediate_vecs_avoided: usize,
    /// `true` when `Vec::with_capacity(...)` pre-allocation was emitted.
    pub uses_capacity_prealloc: bool,
    /// Deterministic key-value metadata documenting fusion decisions.
    pub audit_notes: BTreeMap<String, String>,
}

// ============================================================================
// Public Rewriter Report Types
// ============================================================================

/// Category of rewrite applied by [`fuse_intermediate_vec_chains_in_rust0`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FusionRewriteKind {
    /// Eliminated a redundant `.collect::<Vec<...>>().into_iter()` chain.
    IntermediateVecIntoIterEliminated,
    /// Rewrote `.iter().cloned()` on a verified `Copy` element collection to `.iter().copied()`.
    ClonedOnCopyToCopied,
}

/// Audit entry recording a single rewrite performed on Rust-0 source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FusionRewriteSite {
    /// 1-based line number in the input source where the rewrite occurred.
    pub line: usize,
    /// Kind of rewrite applied.
    pub kind: FusionRewriteKind,
    /// Human-readable description of the rewritten pattern.
    pub detail: String,
}

/// Complete report produced by [`fuse_intermediate_vec_chains_in_rust0`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IterFusionRewriteReport {
    /// Rewritten Rust-0 source with redundant intermediate `Vec` chains and `Copy` clones removed.
    pub rewritten_source: String,
    /// Number of `.collect::<Vec<...>>().into_iter()` allocations eliminated.
    pub intermediate_vecs_eliminated: usize,
    /// Number of `.iter().cloned()` calls on `Copy` elements rewritten to `.iter().copied()`.
    pub cloned_to_copied_rewrites: usize,
    /// Number of `.iter().cloned()` calls kept because the element type was not proven `Copy`.
    pub preserved_non_copy_clones: usize,
    /// Number of fixed-point passes executed.
    pub passes_executed: usize,
    /// Nominal `Copy` types discovered via `#[derive(...Copy...)]` in the source.
    pub discovered_copy_types: BTreeSet<String>,
    /// Ordered audit trail of all rewrites performed.
    pub rewrite_sites: Vec<FusionRewriteSite>,
}

impl IterFusionRewriteReport {
    /// Returns the total number of iterator fusion and `Copy` rewrites applied.
    #[must_use]
    pub fn total_rewrites(&self) -> usize {
        self.intermediate_vecs_eliminated + self.cloned_to_copied_rewrites
    }
}

// ============================================================================
// Direct Fused Rust-0 Iterator Chain Emitter
// ============================================================================

/// Emits a zero-intermediate-`Vec`, single-pass idiomatic Rust 2024 iterator chain.
///
/// Uses `.iter().copied()` when `elem_is_copy` is `true` and `.iter()` for borrowed
/// non-`Copy` elements. When `terminal` is [`PipeTerminal::CollectVec`] with a non-empty
/// `capacity_hint`, emits a `Vec::with_capacity(...)` + `extend(...)` block to prevent
/// intermediate reallocations even when filtering or slicing stages are present.
#[must_use]
pub fn emit_fused_rust0_pipeline(
    source_expr: &str,
    elem_is_copy: bool,
    stages: &[PipeStage],
    terminal: &PipeTerminal,
) -> FusedPipelineArtifact {
    let source = source_expr.trim();
    let mut chain = String::new();
    let mut audit_notes = BTreeMap::new();

    if elem_is_copy {
        let _ = write!(chain, "{source}.iter().copied()");
        audit_notes.insert("iter_mode".to_string(), "iter().copied()".to_string());
    } else {
        let _ = write!(chain, "{source}.iter()");
        audit_notes.insert("iter_mode".to_string(), "iter()".to_string());
    }

    for (idx, stage) in stages.iter().enumerate() {
        match stage {
            PipeStage::Filter(pred) => {
                let p = pred.trim();
                let _ = write!(chain, ".filter({p})");
                audit_notes.insert(format!("stage_{idx}"), "filter".to_string());
            }
            PipeStage::Map(func) => {
                let f = func.trim();
                let _ = write!(chain, ".map({f})");
                audit_notes.insert(format!("stage_{idx}"), "map".to_string());
            }
            PipeStage::Take(limit) => {
                let _ = write!(chain, ".take({limit})");
                audit_notes.insert(format!("stage_{idx}"), format!("take({limit})"));
            }
            PipeStage::Skip(offset) => {
                let _ = write!(chain, ".skip({offset})");
                audit_notes.insert(format!("stage_{idx}"), format!("skip({offset})"));
            }
            PipeStage::Enumerate => {
                chain.push_str(".enumerate()");
                audit_notes.insert(format!("stage_{idx}"), "enumerate".to_string());
            }
        }
    }

    let mut is_zero_alloc = true;
    let mut uses_capacity_prealloc = false;

    let rust_expr = match terminal {
        PipeTerminal::Fold { init, body } => {
            let init_t = init.trim();
            let body_t = body.trim();
            let _ = write!(chain, ".fold({init_t}, {body_t})");
            audit_notes.insert("terminal".to_string(), "fold".to_string());
            chain
        }
        PipeTerminal::Sum => {
            chain.push_str(".sum()");
            audit_notes.insert("terminal".to_string(), "sum".to_string());
            chain
        }
        PipeTerminal::Count => {
            chain.push_str(".count()");
            audit_notes.insert("terminal".to_string(), "count".to_string());
            chain
        }
        PipeTerminal::Any(pred) => {
            let p = pred.trim();
            let _ = write!(chain, ".any({p})");
            audit_notes.insert("terminal".to_string(), "any".to_string());
            chain
        }
        PipeTerminal::All(pred) => {
            let p = pred.trim();
            let _ = write!(chain, ".all({p})");
            audit_notes.insert("terminal".to_string(), "all".to_string());
            chain
        }
        PipeTerminal::CollectVec { capacity_hint } => {
            is_zero_alloc = false;
            let trimmed_hint = capacity_hint
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty());
            if let Some(hint) = trimmed_hint {
                uses_capacity_prealloc = true;
                audit_notes.insert(
                    "terminal".to_string(),
                    format!("collect_vec_with_capacity({hint})"),
                );
                let mut block = String::new();
                let _ = writeln!(block, "{{");
                let _ = writeln!(
                    block,
                    "    let mut __gift_out = Vec::with_capacity({hint});"
                );
                let _ = writeln!(block, "    __gift_out.extend({chain});");
                let _ = writeln!(block, "    __gift_out");
                block.push('}');
                block
            } else {
                chain.push_str(".collect::<Vec<_>>()");
                audit_notes.insert("terminal".to_string(), "collect_vec".to_string());
                chain
            }
        }
    };

    FusedPipelineArtifact {
        rust_expr,
        is_iterator_chain: true,
        is_zero_alloc,
        fused_stage_count: stages.len(),
        intermediate_vecs_avoided: stages.len(),
        uses_capacity_prealloc,
        audit_notes,
    }
}

// ============================================================================
// Zone A Zero-Alloc `#![no_std]` Imperative Hot-Loop Emitter
// ============================================================================

/// Emits a single-pass imperative Rust 2024 loop tailored for Zone A zero-alloc `#![no_std]`
/// hot paths.
///
/// Lowers `Skip`, `Take`, `Filter`, `Map`, and `Enumerate` into flat register-friendly
/// state variables and structured `continue`/`break` control flow with zero closures
/// allocated on the heap and zero intermediate `Vec` buffers. Scalar terminals (`Fold`,
/// `Sum`, `Count`, `Any`, `All`) are strictly `#![no_std]` and zero-allocation.
#[must_use]
pub fn emit_fused_imperative_loop(
    source_expr: &str,
    elem_is_copy: bool,
    stages: &[PipeStage],
    terminal: &PipeTerminal,
) -> FusedPipelineArtifact {
    let source = source_expr.trim();
    let mut out = String::new();
    let mut audit_notes = BTreeMap::new();
    audit_notes.insert("loop_zone".to_string(), "zone_a_imperative".to_string());

    let mut is_zero_alloc = true;
    let mut uses_capacity_prealloc = false;

    let _ = writeln!(out, "{{");

    // Emit pre-loop accumulator for the terminal consumer.
    match terminal {
        PipeTerminal::Fold { init, .. } => {
            let init_t = init.trim();
            let _ = writeln!(out, "    let mut __gift_acc = {init_t};");
            audit_notes.insert("terminal".to_string(), "fold".to_string());
        }
        PipeTerminal::Sum => {
            let _ = writeln!(out, "    let mut __gift_acc = 0;");
            audit_notes.insert("terminal".to_string(), "sum".to_string());
        }
        PipeTerminal::Count => {
            let _ = writeln!(out, "    let mut __gift_acc: usize = 0;");
            audit_notes.insert("terminal".to_string(), "count".to_string());
        }
        PipeTerminal::Any(_) => {
            let _ = writeln!(out, "    let mut __gift_acc = false;");
            audit_notes.insert("terminal".to_string(), "any".to_string());
        }
        PipeTerminal::All(_) => {
            let _ = writeln!(out, "    let mut __gift_acc = true;");
            audit_notes.insert("terminal".to_string(), "all".to_string());
        }
        PipeTerminal::CollectVec { capacity_hint } => {
            is_zero_alloc = false;
            let trimmed_hint = capacity_hint
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty());
            if let Some(hint) = trimmed_hint {
                uses_capacity_prealloc = true;
                let _ = writeln!(out, "    let mut __gift_acc = Vec::with_capacity({hint});");
                audit_notes.insert(
                    "terminal".to_string(),
                    format!("collect_vec_with_capacity({hint})"),
                );
            } else {
                let _ = writeln!(out, "    let mut __gift_acc = Vec::new();");
                audit_notes.insert("terminal".to_string(), "collect_vec".to_string());
            }
        }
    }

    // Emit pre-loop counters for stateful stages (Skip, Take, Enumerate).
    for (idx, stage) in stages.iter().enumerate() {
        match stage {
            PipeStage::Skip(_) => {
                let _ = writeln!(out, "    let mut __gift_skip_{idx}: usize = 0;");
            }
            PipeStage::Take(_) => {
                let _ = writeln!(out, "    let mut __gift_take_{idx}: usize = 0;");
            }
            PipeStage::Enumerate => {
                let _ = writeln!(out, "    let mut __gift_enum_{idx}: usize = 0;");
            }
            PipeStage::Filter(_) | PipeStage::Map(_) => {}
        }
    }

    // Emit single-pass loop header.
    if elem_is_copy {
        let _ = writeln!(out, "    for __gift_item in ({source}).iter().copied() {{");
        audit_notes.insert("iter_mode".to_string(), "iter().copied()".to_string());
    } else {
        let _ = writeln!(out, "    for __gift_item in ({source}).iter() {{");
        audit_notes.insert("iter_mode".to_string(), "iter()".to_string());
    }

    let mut cur_var = String::from("__gift_item");

    for (idx, stage) in stages.iter().enumerate() {
        match stage {
            PipeStage::Skip(offset) => {
                let _ = writeln!(out, "        if __gift_skip_{idx} < {offset} {{");
                let _ = writeln!(out, "            __gift_skip_{idx} += 1;");
                let _ = writeln!(out, "            continue;");
                let _ = writeln!(out, "        }}");
                audit_notes.insert(format!("stage_{idx}"), format!("skip({offset})"));
            }
            PipeStage::Take(limit) => {
                let _ = writeln!(out, "        if __gift_take_{idx} >= {limit} {{");
                let _ = writeln!(out, "            break;");
                let _ = writeln!(out, "        }}");
                let _ = writeln!(out, "        __gift_take_{idx} += 1;");
                audit_notes.insert(format!("stage_{idx}"), format!("take({limit})"));
            }
            PipeStage::Filter(pred) => {
                let p = pred.trim();
                let _ = writeln!(out, "        if !({p})(&{cur_var}) {{");
                let _ = writeln!(out, "            continue;");
                let _ = writeln!(out, "        }}");
                audit_notes.insert(format!("stage_{idx}"), "filter".to_string());
            }
            PipeStage::Map(func) => {
                let f = func.trim();
                let next_var = format!("__gift_s{idx}");
                let _ = writeln!(out, "        let {next_var} = ({f})({cur_var});");
                cur_var = next_var;
                audit_notes.insert(format!("stage_{idx}"), "map".to_string());
            }
            PipeStage::Enumerate => {
                let next_var = format!("__gift_s{idx}");
                let _ = writeln!(
                    out,
                    "        let {next_var} = (__gift_enum_{idx}, {cur_var});"
                );
                let _ = writeln!(out, "        __gift_enum_{idx} += 1;");
                cur_var = next_var;
                audit_notes.insert(format!("stage_{idx}"), "enumerate".to_string());
            }
        }
    }

    // Emit terminal accumulation / short-circuiting body.
    match terminal {
        PipeTerminal::Fold { body, .. } => {
            let b = body.trim();
            let _ = writeln!(out, "        __gift_acc = ({b})(__gift_acc, {cur_var});");
        }
        PipeTerminal::Sum => {
            let _ = writeln!(out, "        __gift_acc += {cur_var};");
        }
        PipeTerminal::Count => {
            let _ = writeln!(out, "        __gift_acc += 1;");
        }
        PipeTerminal::Any(pred) => {
            let p = pred.trim();
            let _ = writeln!(out, "        if ({p})({cur_var}) {{");
            let _ = writeln!(out, "            __gift_acc = true;");
            let _ = writeln!(out, "            break;");
            let _ = writeln!(out, "        }}");
        }
        PipeTerminal::All(pred) => {
            let p = pred.trim();
            let _ = writeln!(out, "        if !({p})({cur_var}) {{");
            let _ = writeln!(out, "            __gift_acc = false;");
            let _ = writeln!(out, "            break;");
            let _ = writeln!(out, "        }}");
        }
        PipeTerminal::CollectVec { .. } => {
            let _ = writeln!(out, "        __gift_acc.push({cur_var});");
        }
    }

    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    __gift_acc");
    out.push('}');

    FusedPipelineArtifact {
        rust_expr: out,
        is_iterator_chain: false,
        is_zero_alloc,
        fused_stage_count: stages.len(),
        intermediate_vecs_avoided: stages.len(),
        uses_capacity_prealloc,
        audit_notes,
    }
}

// ============================================================================
// Post-Emission Rust-0 Source Rewriter
// ============================================================================

/// Scans emitted Rust-0 source and eliminates redundant intermediate `Vec` chains
/// (`.collect::<Vec<...>>().into_iter()`, including multi-line chains) and rewrites
/// `.iter().cloned()` on verified `Copy` element collections to `.iter().copied()`.
///
/// Comments (`//`, `/* ... */`) and string literals (`"..."`, `r#"..."#`) are preserved
/// verbatim. Non-`Copy` collections (such as `Vec<String>`) retain `.iter().cloned()`.
#[must_use]
pub fn fuse_intermediate_vec_chains_in_rust0(rust_source: &str) -> IterFusionRewriteReport {
    let discovered_copy_types = collect_derived_copy_types(rust_source);

    let mut current = rust_source.to_string();
    let mut intermediate_vecs_eliminated = 0usize;
    let mut cloned_to_copied_rewrites = 0usize;
    let mut preserved_non_copy_clones = 0usize;
    let mut rewrite_sites: Vec<FusionRewriteSite> = Vec::new();
    let mut passes_executed = 0usize;

    for pass in 0..MAX_FUSION_PASSES {
        passes_executed = pass + 1;
        let code_mask = build_active_code_mask(&current);
        let module_binding_copy_map =
            collect_binding_copy_elements(&current, &discovered_copy_types);
        let fn_scopes =
            collect_function_binding_scopes(&current, &code_mask, &discovered_copy_types);
        let pass_out = run_single_fusion_pass(
            &current,
            &code_mask,
            &discovered_copy_types,
            &fn_scopes,
            &module_binding_copy_map,
        );

        intermediate_vecs_eliminated += pass_out.intermediate_vecs_eliminated;
        cloned_to_copied_rewrites += pass_out.cloned_to_copied_rewrites;
        // Record preserved non-Copy clone count on the final pass only to avoid double-counting.
        if !pass_out.changed || pass + 1 == MAX_FUSION_PASSES {
            preserved_non_copy_clones = pass_out.preserved_non_copy_clones;
        }
        rewrite_sites.extend(pass_out.sites);

        if !pass_out.changed {
            break;
        }
        current = pass_out.rewritten;
    }

    IterFusionRewriteReport {
        rewritten_source: current,
        intermediate_vecs_eliminated,
        cloned_to_copied_rewrites,
        preserved_non_copy_clones,
        passes_executed,
        discovered_copy_types,
        rewrite_sites,
    }
}

struct SinglePassOutput {
    rewritten: String,
    changed: bool,
    intermediate_vecs_eliminated: usize,
    cloned_to_copied_rewrites: usize,
    preserved_non_copy_clones: usize,
    sites: Vec<FusionRewriteSite>,
}

struct FunctionBindingScope {
    start: usize,
    end: usize,
    binding_copy_map: BTreeMap<String, bool>,
}

fn binding_map_for_pos<'a>(
    pos: usize,
    fn_scopes: &'a [FunctionBindingScope],
    fallback: &'a BTreeMap<String, bool>,
) -> &'a BTreeMap<String, bool> {
    for scope in fn_scopes {
        if pos >= scope.start && pos < scope.end {
            return &scope.binding_copy_map;
        }
    }
    fallback
}

fn run_single_fusion_pass(
    src: &str,
    code_mask: &[bool],
    copy_types: &BTreeSet<String>,
    fn_scopes: &[FunctionBindingScope],
    module_binding_copy_map: &BTreeMap<String, bool>,
) -> SinglePassOutput {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut sites = Vec::new();
    let mut intermediate_vecs_eliminated = 0usize;
    let mut cloned_to_copied_rewrites = 0usize;
    let mut preserved_non_copy_clones = 0usize;
    let mut changed = false;
    let mut pos = 0usize;

    while pos < len {
        if code_mask[pos] && bytes[pos] == b'.' {
            // Pattern 1: .collect::<Vec<...>>().into_iter() (allowing whitespace/newlines)
            // D5/D6 GATED_MECHANIZE: refuse fusion when downstream contains short-circuiting
            // consumers or when upstream closures are impure / mutating.
            if let Some((end_pos, elem_ty)) = match_collect_vec_into_iter(src, code_mask, pos) {
                if downstream_has_short_circuit_consumer(src, code_mask, end_pos)
                    || upstream_has_impure_closure(src, code_mask, pos)
                {
                    out.push_str(&src[pos..end_pos]);
                    pos = end_pos;
                    continue;
                }
                let line = count_line_number(src, pos);
                intermediate_vecs_eliminated += 1;
                changed = true;
                sites.push(FusionRewriteSite {
                    line,
                    kind: FusionRewriteKind::IntermediateVecIntoIterEliminated,
                    detail: format!("eliminated .collect::<Vec<{elem_ty}>>().into_iter()"),
                });
                pos = end_pos;
                continue;
            }

            // Pattern 2: .iter().cloned() on verified Copy element collections
            if let Some(end_pos) = match_iter_cloned(src, code_mask, pos) {
                let scoped_map = binding_map_for_pos(pos, fn_scopes, module_binding_copy_map);
                let is_copy = receiver_or_suffix_is_copy(src, pos, end_pos, copy_types, scoped_map);
                if is_copy {
                    let line = count_line_number(src, pos);
                    out.push_str(".iter().copied()");
                    cloned_to_copied_rewrites += 1;
                    changed = true;
                    sites.push(FusionRewriteSite {
                        line,
                        kind: FusionRewriteKind::ClonedOnCopyToCopied,
                        detail: "rewrote .iter().cloned() to .iter().copied() on Copy elements"
                            .to_string(),
                    });
                    pos = end_pos;
                    continue;
                } else {
                    preserved_non_copy_clones += 1;
                    out.push_str(&src[pos..end_pos]);
                    pos = end_pos;
                    continue;
                }
            }
        }

        // Advance by one full UTF-8 character.
        let ch = src[pos..].chars().next().unwrap_or('\0');
        out.push(ch);
        pos += ch.len_utf8();
    }

    SinglePassOutput {
        rewritten: out,
        changed,
        intermediate_vecs_eliminated,
        cloned_to_copied_rewrites,
        preserved_non_copy_clones,
        sites,
    }
}

// ============================================================================
// Pattern Matchers (ASCII-Boundary-Safe, Whitespace-Tolerant)
// ============================================================================

/// Matches `.collect::<Vec<...>>()` followed (with optional whitespace/newlines) by
/// `.into_iter()` starting at `start` (which points at `.`).
/// Returns `(end_byte_offset, inner_type_str)` on match.
fn match_collect_vec_into_iter(
    src: &str,
    code_mask: &[bool],
    start: usize,
) -> Option<(usize, String)> {
    let mut cur = consume_literal_active(src, code_mask, start, ".collect")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, "::<")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, "Vec")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, "<")?;

    // Scan balanced angle brackets for the Vec element type.
    let inner_start = cur;
    let mut depth = 1usize;
    let bytes = src.as_bytes();
    while cur < bytes.len() && depth > 0 {
        if !code_mask[cur] {
            return None;
        }
        match bytes[cur] {
            b'<' => depth += 1,
            b'>' => depth -= 1,
            b';' | b'{' | b'}' => return None,
            _ => {}
        }
        cur += 1;
    }
    if depth != 0 {
        return None;
    }
    let inner_ty = src[inner_start..cur.saturating_sub(1)].trim().to_string();

    // Expect closing `>` of `::<Vec<...>>`, then `()`.
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, ">")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, "(")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, ")")?;

    // Expect `.into_iter()` with optional whitespace/newlines between chained calls.
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, ".into_iter")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, "(")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, ")")?;

    Some((cur, inner_ty))
}

/// Matches `.iter().cloned()` (allowing whitespace/newlines between `.iter()` and `.cloned()`).
/// Returns the end byte offset immediately after `)`.
fn match_iter_cloned(src: &str, code_mask: &[bool], start: usize) -> Option<usize> {
    let mut cur = consume_literal_active(src, code_mask, start, ".iter")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, "(")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, ")")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, ".cloned")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, "(")?;
    cur = skip_ws_active(src, code_mask, cur);
    cur = consume_literal_active(src, code_mask, cur, ")")?;
    Some(cur)
}

fn consume_literal_active(src: &str, code_mask: &[bool], start: usize, lit: &str) -> Option<usize> {
    let end = start.checked_add(lit.len())?;
    if end > src.len() || !src.as_bytes()[start..end].eq(lit.as_bytes()) {
        return None;
    }
    for &active in &code_mask[start..end] {
        if !active {
            return None;
        }
    }
    Some(end)
}

fn skip_ws_active(src: &str, code_mask: &[bool], mut pos: usize) -> usize {
    let bytes = src.as_bytes();
    while pos < bytes.len() && code_mask[pos] && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

const SHORT_CIRCUIT_METHODS: &[&str] = &[
    "take",
    "take_while",
    "any",
    "all",
    "find",
    "position",
    "try_fold",
    "try_for_each",
];

/// Returns `true` if the active downstream iterator chain starting at `start`
/// contains a short-circuiting adapter or consumer.
fn downstream_has_short_circuit_consumer(src: &str, code_mask: &[bool], start: usize) -> bool {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = start;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;

    while i < len {
        if !code_mask[i] {
            i += 1;
            continue;
        }
        let b = bytes[i];
        match b {
            b'(' => paren_depth += 1,
            b')' => {
                if paren_depth == 0 {
                    break;
                }
                paren_depth -= 1;
            }
            b'[' => bracket_depth += 1,
            b']' => {
                if bracket_depth == 0 {
                    break;
                }
                bracket_depth -= 1;
            }
            b'{' => brace_depth += 1,
            b'}' => {
                if brace_depth == 0 {
                    break;
                }
                brace_depth -= 1;
            }
            b';' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => break,
            b',' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => break,
            b'.' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                let mut cur = skip_ws_active(src, code_mask, i + 1);
                let ident_start = cur;
                while cur < len && code_mask[cur] && is_ident_byte(bytes[cur]) {
                    cur += 1;
                }
                if cur > ident_start {
                    let method = &src[ident_start..cur];
                    if SHORT_CIRCUIT_METHODS.contains(&method) {
                        let after_ws = skip_ws_active(src, code_mask, cur);
                        if after_ws < len && code_mask[after_ws] && bytes[after_ws] == b'(' {
                            return true;
                        }
                        if consume_literal_active(src, code_mask, after_ws, "::<").is_some() {
                            return true;
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

const IMPURE_UPSTREAM_TOKENS: &[&str] = &[
    "println!(",
    "eprintln!(",
    "print!(",
    "eprint!(",
    "dbg!(",
    "panic!(",
    ".push(",
    ".pop(",
    ".insert(",
    ".remove(",
    ".clear(",
    ".write(",
    ".send(",
    ".for_each(",
    ".inspect(",
    ".borrow_mut(",
    ".store(",
    ".fetch_add(",
    ".fetch_sub(",
];

/// Returns `true` if the active upstream iterator chain before `dot_pos` contains
/// an impure side-effecting call/macro or a mutating closure body.
fn upstream_has_impure_closure(src: &str, code_mask: &[bool], dot_pos: usize) -> bool {
    let bytes = src.as_bytes();
    let mut stmt_start = dot_pos;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;

    while stmt_start > 0 {
        let prev = stmt_start - 1;
        if !code_mask[prev] {
            stmt_start = prev;
            continue;
        }
        match bytes[prev] {
            b')' => paren_depth += 1,
            b'(' => {
                if paren_depth == 0 {
                    break;
                }
                paren_depth -= 1;
            }
            b']' => bracket_depth += 1,
            b'[' => {
                if bracket_depth == 0 {
                    break;
                }
                bracket_depth -= 1;
            }
            b'}' => brace_depth += 1,
            b'{' => {
                if brace_depth == 0 {
                    break;
                }
                brace_depth -= 1;
            }
            b';' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => break,
            b'=' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                let before_eq = if prev > 0 { bytes[prev - 1] } else { 0 };
                let after_eq = if prev + 1 < bytes.len() {
                    bytes[prev + 1]
                } else {
                    0
                };
                if before_eq != b'='
                    && before_eq != b'!'
                    && before_eq != b'<'
                    && before_eq != b'>'
                    && after_eq != b'='
                    && after_eq != b'>'
                {
                    break;
                }
            }
            _ => {}
        }
        stmt_start = prev;
    }

    // Extract active code only in [stmt_start..dot_pos] so comments/strings never trigger false positives.
    let mut active = String::with_capacity(dot_pos.saturating_sub(stmt_start));
    for idx in stmt_start..dot_pos {
        if code_mask[idx] {
            active.push(bytes[idx] as char);
        } else {
            active.push(' ');
        }
    }

    for token in IMPURE_UPSTREAM_TOKENS {
        if active.contains(token) {
            return true;
        }
    }

    // Detect assignments (`=`, `+=`, `-=`, etc., excluding `==`, `!=`, `<=`, `>=`, `=>`)
    // inside block closures `{ ... }` in the upstream chain.
    let act_bytes = active.as_bytes();
    let mut in_brace_depth = 0usize;
    let mut k = 0usize;
    while k < act_bytes.len() {
        match act_bytes[k] {
            b'{' => in_brace_depth += 1,
            b'}' => in_brace_depth = in_brace_depth.saturating_sub(1),
            b'=' if in_brace_depth > 0 => {
                let prev_b = if k > 0 { act_bytes[k - 1] } else { 0 };
                let next_b = if k + 1 < act_bytes.len() {
                    act_bytes[k + 1]
                } else {
                    0
                };
                if prev_b != b'='
                    && prev_b != b'!'
                    && prev_b != b'<'
                    && prev_b != b'>'
                    && next_b != b'='
                    && next_b != b'>'
                {
                    return true;
                }
            }
            _ => {}
        }
        k += 1;
    }

    false
}

// ============================================================================
// Copy-Type Discovery & Receiver Copy Verification
// ============================================================================

/// Scans `#[derive(...Copy...)]` attributes to collect nominal `Copy` struct/enum names.
fn collect_derived_copy_types(src: &str) -> BTreeSet<String> {
    let mut copy_types = BTreeSet::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut pending_copy = false;

    for raw_line in lines {
        let line = raw_line.trim();
        if line.starts_with("#[derive(") && derive_list_contains_copy(line) {
            pending_copy = true;
            continue;
        }
        if line.starts_with("#[") || line.is_empty() || line.starts_with("//") {
            continue;
        }
        if pending_copy {
            if let Some(name) = extract_type_decl_name(line) {
                copy_types.insert(name);
            }
            pending_copy = false;
        }
    }
    copy_types
}

fn derive_list_contains_copy(attr_line: &str) -> bool {
    let Some(open) = attr_line.find('(') else {
        return false;
    };
    let Some(close) = attr_line[open + 1..].find(')') else {
        return false;
    };
    let inner = &attr_line[open + 1..open + 1 + close];
    for part in inner.split(',') {
        let token = part.trim();
        if token == "Copy" || token.ends_with("::Copy") {
            return true;
        }
    }
    false
}

fn extract_type_decl_name(line: &str) -> Option<String> {
    let mut tokens = line.split_whitespace();
    while let Some(tok) = tokens.next() {
        if tok == "struct" || tok == "enum" {
            let raw_name = tokens.next()?;
            let clean: String = raw_name
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !clean.is_empty() {
                return Some(clean);
            }
        }
    }
    None
}

/// Records a binding's element `Copy` status using a conservative lattice merge:
/// if a variable name has BOTH a `Copy` and non-`Copy` binding in the same scope,
/// it is permanently marked non-`Copy` (`false`) so `.iter().cloned()` is never miscompiled.
fn record_binding_copy(map: &mut BTreeMap<String, bool>, name: String, is_copy: bool) {
    match map.get_mut(&name) {
        Some(existing) => {
            *existing = *existing && is_copy;
        }
        None => {
            map.insert(name, is_copy);
        }
    }
}

/// Partitions `src` into per-function byte ranges (`fn <ident>... { ... }`) and collects
/// isolated binding element-`Copy` maps for each function so `xs: Vec<i32>` in `fn a`
/// can never pollute `xs: Vec<String>` in `fn b`.
fn collect_function_binding_scopes(
    src: &str,
    code_mask: &[bool],
    copy_types: &BTreeSet<String>,
) -> Vec<FunctionBindingScope> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut scopes = Vec::new();
    let mut i = 0usize;

    while i + 2 < len {
        if code_mask[i]
            && code_mask[i + 1]
            && bytes[i] == b'f'
            && bytes[i + 1] == b'n'
            && (i == 0 || !is_ident_byte(bytes[i - 1]))
            && bytes[i + 2].is_ascii_whitespace()
        {
            let fn_start = i;
            // Scan forward to the function body's opening `{` (skipping `;` declarations).
            let mut cur = i + 2;
            let mut open_brace = None;
            while cur < len {
                if code_mask[cur] {
                    if bytes[cur] == b'{' {
                        open_brace = Some(cur);
                        break;
                    }
                    if bytes[cur] == b';' {
                        break;
                    }
                }
                cur += 1;
            }
            if let Some(brace_start) = open_brace {
                let mut depth = 0usize;
                let mut j = brace_start;
                let mut close_end = None;
                while j < len {
                    if code_mask[j] {
                        if bytes[j] == b'{' {
                            depth += 1;
                        } else if bytes[j] == b'}' {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                close_end = Some(j + 1);
                                break;
                            }
                        }
                    }
                    j += 1;
                }
                if let Some(fn_end) = close_end {
                    let fn_slice = &src[fn_start..fn_end];
                    let binding_copy_map = collect_binding_copy_elements(fn_slice, copy_types);
                    scopes.push(FunctionBindingScope {
                        start: fn_start,
                        end: fn_end,
                        binding_copy_map,
                    });
                    i = fn_end;
                    continue;
                }
            }
        }
        i += 1;
    }

    scopes
}

/// Extracts typed bindings (`name: &[T]`, `name: Vec<T>`, `name: &Vec<T>`, `name: [T; N]`)
/// and records whether their element type `T` is proven `Copy`.
///
/// Uses conservative intersection (`&&`) so any variable name with conflicting `Copy` and
/// non-`Copy` bindings in the scanned span is marked non-`Copy` (`false`).
fn collect_binding_copy_elements(
    src: &str,
    copy_types: &BTreeSet<String>,
) -> BTreeMap<String, bool> {
    let mut map = BTreeMap::new();
    let code_mask = build_active_code_mask(src);
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut idx = 0usize;

    while idx < len {
        if code_mask[idx] && bytes[idx] == b':' {
            // Skip `::` path separators.
            if (idx > 0 && bytes[idx - 1] == b':') || (idx + 1 < len && bytes[idx + 1] == b':') {
                idx += 1;
                continue;
            }
            if let Some(binding_name) = extract_ident_before(src, idx)
                && let Some(ty_str) = extract_type_after_colon(src, idx + 1)
                && let Some(elem_ty) = extract_collection_elem_type(&ty_str)
            {
                let is_copy = is_known_copy_type(&elem_ty, copy_types);
                record_binding_copy(&mut map, binding_name, is_copy);
            }
        }
        idx += 1;
    }

    // Also inspect `let <ident> = [lit, ...]` / `let <ident> = vec![lit, ...]` bindings.
    let mut line_start = 0usize;
    for raw_line in src.split_inclusive('\n') {
        let trimmed = raw_line.trim();
        let lead = raw_line.len() - raw_line.trim_start().len();
        let line_code_active = line_start + lead < code_mask.len() && code_mask[line_start + lead];
        line_start += raw_line.len();
        if !line_code_active {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("let ") {
            let rest = rest.strip_prefix("mut ").unwrap_or(rest).trim();
            if let Some(eq_idx) = rest.find('=') {
                let lhs = rest[..eq_idx].trim();
                let rhs = rest[eq_idx + 1..].trim();
                if is_simple_ident(lhs)
                    && let Some(is_copy) = infer_literal_collection_is_copy(rhs)
                {
                    record_binding_copy(&mut map, lhs.to_string(), is_copy);
                }
            }
        }
    }

    map
}

fn extract_ident_before(src: &str, colon_pos: usize) -> Option<String> {
    let bytes = src.as_bytes();
    let mut end = colon_pos;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    if start == end {
        return None;
    }
    let ident = &src[start..end];
    if ident == "pub" || ident == "fn" || ident == "let" || ident == "mut" || ident == "const" {
        return None;
    }
    Some(ident.to_string())
}

fn extract_type_after_colon(src: &str, start_pos: usize) -> Option<String> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut cur = start_pos;
    while cur < len && bytes[cur].is_ascii_whitespace() {
        cur += 1;
    }
    let ty_start = cur;
    let mut angle = 0usize;
    let mut bracket = 0usize;
    let mut paren = 0usize;
    while cur < len {
        let b = bytes[cur];
        match b {
            b'<' => angle += 1,
            b'>' => {
                if angle == 0 {
                    break;
                }
                angle -= 1;
            }
            b'[' => bracket += 1,
            b']' => {
                if bracket == 0 {
                    break;
                }
                bracket -= 1;
            }
            b'(' => paren += 1,
            b')' => {
                if paren == 0 {
                    break;
                }
                paren -= 1;
            }
            b',' | b'=' | b';' | b'{' if angle == 0 && bracket == 0 && paren == 0 => break,
            _ => {}
        }
        cur += 1;
    }
    let ty = src[ty_start..cur].trim();
    if ty.is_empty() {
        None
    } else {
        Some(ty.to_string())
    }
}

fn extract_collection_elem_type(raw_ty: &str) -> Option<String> {
    let mut ty = raw_ty.trim();
    // Strip leading reference qualifiers (`&`, `&mut`, `&'a`, `&'static`).
    while let Some(rest) = ty.strip_prefix('&') {
        let mut r = rest.trim_start();
        if r.starts_with('\'') {
            let mut skip = 1usize;
            let rb = r.as_bytes();
            while skip < rb.len() && is_ident_byte(rb[skip]) {
                skip += 1;
            }
            r = r[skip..].trim_start();
        }
        if let Some(after_mut) = r.strip_prefix("mut ") {
            r = after_mut.trim_start();
        }
        ty = r;
    }

    // Slice `[T]` or fixed array `[T; N]`.
    if ty.starts_with('[') && ty.ends_with(']') && ty.len() >= 2 {
        let inner = ty[1..ty.len() - 1].trim();
        let elem = match inner.find(';') {
            Some(semi) => inner[..semi].trim(),
            None => inner,
        };
        if !elem.is_empty() {
            return Some(elem.to_string());
        }
    }

    // `Vec<T>` or `std::vec::Vec<T>` or `BTreeSet<T>`.
    for prefix in &["Vec<", "std::vec::Vec<", "alloc::vec::Vec<", "BTreeSet<"] {
        if let Some(rest) = ty.strip_prefix(prefix)
            && let Some(inner) = rest.strip_suffix('>')
        {
            let elem = inner.trim();
            if !elem.is_empty() {
                return Some(elem.to_string());
            }
        }
    }

    None
}

fn is_known_copy_type(elem_ty: &str, copy_types: &BTreeSet<String>) -> bool {
    let t = elem_ty.trim();
    // Shared references `&T` are always `Copy`.
    if t.starts_with('&') && !t.starts_with("&mut ") {
        return true;
    }
    for &builtin in BUILTIN_COPY_TYPES {
        if t == builtin {
            return true;
        }
    }
    if copy_types.contains(t) {
        return true;
    }
    // Tuples of Copy types `(A, B)` are Copy.
    if t.starts_with('(') && t.ends_with(')') && t.len() >= 2 {
        let inner = t[1..t.len() - 1].trim();
        if inner.is_empty() {
            return true;
        }
        return inner
            .split(',')
            .filter(|part| !part.trim().is_empty())
            .all(|part| is_known_copy_type(part, copy_types));
    }
    false
}

fn infer_literal_collection_is_copy(rhs: &str) -> Option<bool> {
    let trimmed = rhs.trim().trim_end_matches(';').trim();
    let inner = if let Some(rest) = trimmed.strip_prefix("vec![") {
        rest.strip_suffix(']')?
    } else {
        let rest = trimmed.strip_prefix('[')?;
        rest.strip_suffix(']')?
    };
    let first = inner.split(',').next()?.trim();
    if first.is_empty() {
        return None;
    }
    if first.starts_with('"') || first.contains("String::from") || first.contains(".to_string()") {
        return Some(false);
    }
    let is_int_or_bool_lit = first == "true"
        || first == "false"
        || first.starts_with('\'')
        || first
            .trim_start_matches('-')
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);
    if is_int_or_bool_lit { Some(true) } else { None }
}

/// Determines whether `<receiver>.iter().cloned()` operates on a proven `Copy` element type
/// by checking the receiver binding/literal or an explicit downstream `Copy` consumer.
fn receiver_or_suffix_is_copy(
    src: &str,
    dot_pos: usize,
    after_cloned_pos: usize,
    copy_types: &BTreeSet<String>,
    binding_copy_map: &BTreeMap<String, bool>,
) -> bool {
    // 1. Check receiver identifier before `.iter().cloned()`.
    if let Some(ident) = extract_ident_before(src, dot_pos)
        && let Some(&is_copy) = binding_copy_map.get(&ident)
    {
        return is_copy;
    }

    // 2. Check inline literal receiver like `[1, 2, 3].iter().cloned()`.
    let prefix_trimmed = src[..dot_pos].trim_end();
    if prefix_trimmed.ends_with(']')
        && let Some(open_bracket) = prefix_trimmed.rfind('[')
    {
        let lit_slice = &prefix_trimmed[open_bracket..];
        if let Some(is_copy) = infer_literal_collection_is_copy(lit_slice) {
            return is_copy;
        }
    }

    // 3. Check immediate downstream consumer (e.g., `.sum()` or `.collect::<Vec<CopyTy>>()`).
    let suffix = src[after_cloned_pos..].trim_start();
    if suffix.starts_with(".sum()") || suffix.starts_with(".sum::<") {
        return true;
    }
    if let Some(rest) = suffix.strip_prefix(".collect::<Vec<")
        && let Some(close) = rest.find(">>()")
    {
        let elem_ty = rest[..close].trim();
        if elem_ty != "_" && is_known_copy_type(elem_ty, copy_types) {
            return true;
        }
    }

    false
}

// ============================================================================
// Comment & String-Literal Mask Builder
// ============================================================================

/// Returns a per-byte boolean mask where `true` denotes active Rust code and `false`
/// denotes comments (`//`, `/* ... */`) or string/char literals.
fn build_active_code_mask(src: &str) -> Vec<bool> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut mask = vec![true; len];
    let mut i = 0usize;

    while i < len {
        // Line comment `// ... \n`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                mask[i] = false;
                i += 1;
            }
            continue;
        }

        // Nested block comment `/* ... */`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            mask[i] = false;
            mask[i + 1] = false;
            i += 2;
            while i < len && depth > 0 {
                if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    mask[i] = false;
                    mask[i + 1] = false;
                    i += 2;
                } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    mask[i] = false;
                    mask[i + 1] = false;
                    i += 2;
                } else {
                    mask[i] = false;
                    i += 1;
                }
            }
            continue;
        }

        // Raw string literal `r"..."`, `r#"..."#`, etc.
        if bytes[i] == b'r' && (i == 0 || !is_ident_byte(bytes[i - 1])) {
            let mut j = i + 1;
            let mut hashes = 0usize;
            while j < len && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < len && bytes[j] == b'"' {
                for m in &mut mask[i..=j] {
                    *m = false;
                }
                j += 1;
                while j < len {
                    mask[j] = false;
                    if bytes[j] == b'"' {
                        let mut matched_hashes = 0usize;
                        while matched_hashes < hashes
                            && j + 1 + matched_hashes < len
                            && bytes[j + 1 + matched_hashes] == b'#'
                        {
                            matched_hashes += 1;
                        }
                        if matched_hashes == hashes {
                            for k in 1..=hashes {
                                mask[j + k] = false;
                            }
                            j += 1 + hashes;
                            break;
                        }
                    }
                    j += 1;
                }
                i = j;
                continue;
            }
        }

        // Char literal (`'a'`, `'\''`, `'\"'`, etc.) without misclassifying lifetimes (`'a`).
        if bytes[i] == b'\'' {
            if i + 3 < len && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                for m in &mut mask[i..=i + 3] {
                    *m = false;
                }
                i += 4;
                continue;
            }
            if i + 2 < len && bytes[i + 2] == b'\'' && bytes[i + 1] != b'\n' {
                for m in &mut mask[i..=i + 2] {
                    *m = false;
                }
                i += 3;
                continue;
            }
        }

        // Standard string literal `"..."`
        if bytes[i] == b'"' {
            mask[i] = false;
            i += 1;
            while i < len {
                mask[i] = false;
                if bytes[i] == b'\\' && i + 1 < len {
                    mask[i + 1] = false;
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        i += 1;
    }

    mask
}

fn count_line_number(src: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(src.len());
    src.as_bytes()[..clamped]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_simple_ident(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return false;
    }
    bytes.iter().all(|&b| is_ident_byte(b))
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_copy_single_pass_iterator_chain_with_fold() {
        let stages = vec![
            PipeStage::Filter("|&x| x > 0".to_string()),
            PipeStage::Map("|x| x * 2".to_string()),
            PipeStage::Take(10),
        ];
        let terminal = PipeTerminal::Fold {
            init: "0_i64".to_string(),
            body: "|acc, x| acc + x".to_string(),
        };

        let artifact = emit_fused_rust0_pipeline("prices", true, &stages, &terminal);
        assert_eq!(
            artifact.rust_expr,
            "prices.iter().copied().filter(|&x| x > 0).map(|x| x * 2).take(10).fold(0_i64, |acc, x| acc + x)"
        );
        assert!(artifact.is_iterator_chain);
        assert!(artifact.is_zero_alloc);
        assert_eq!(artifact.fused_stage_count, 3);
        assert_eq!(artifact.intermediate_vecs_avoided, 3);
        assert!(!artifact.uses_capacity_prealloc);
    }

    #[test]
    fn emits_borrowed_collect_vec_with_capacity_preallocation() {
        let stages = vec![
            PipeStage::Skip(2),
            PipeStage::Enumerate,
            PipeStage::Map("|(i, row)| (i, row.id)".to_string()),
        ];
        let terminal = PipeTerminal::CollectVec {
            capacity_hint: Some("rows.len()".to_string()),
        };

        let artifact = emit_fused_rust0_pipeline("rows", false, &stages, &terminal);
        assert!(
            artifact
                .rust_expr
                .contains("Vec::with_capacity(rows.len())")
        );
        assert!(artifact.rust_expr.contains(
            "__gift_out.extend(rows.iter().skip(2).enumerate().map(|(i, row)| (i, row.id)));"
        ));
        assert!(!artifact.rust_expr.contains(".iter().copied()"));
        assert!(artifact.uses_capacity_prealloc);
        assert!(!artifact.is_zero_alloc);
        assert_eq!(artifact.intermediate_vecs_avoided, 3);
    }

    #[test]
    fn emits_scalar_terminals_sum_count_any_all() {
        let stages = vec![PipeStage::Filter("|&x| x % 2 == 0".to_string())];

        let sum_art = emit_fused_rust0_pipeline("nums", true, &stages, &PipeTerminal::Sum);
        assert_eq!(
            sum_art.rust_expr,
            "nums.iter().copied().filter(|&x| x % 2 == 0).sum()"
        );
        assert!(sum_art.is_zero_alloc);

        let count_art = emit_fused_rust0_pipeline("nums", true, &stages, &PipeTerminal::Count);
        assert_eq!(
            count_art.rust_expr,
            "nums.iter().copied().filter(|&x| x % 2 == 0).count()"
        );

        let any_art = emit_fused_rust0_pipeline(
            "nums",
            true,
            &[],
            &PipeTerminal::Any("|x| x > 100".to_string()),
        );
        assert_eq!(any_art.rust_expr, "nums.iter().copied().any(|x| x > 100)");

        let all_art = emit_fused_rust0_pipeline(
            "nums",
            true,
            &[],
            &PipeTerminal::All("|x| x >= 0".to_string()),
        );
        assert_eq!(all_art.rust_expr, "nums.iter().copied().all(|x| x >= 0)");
    }

    #[test]
    fn emits_zone_a_no_std_imperative_hot_loop_for_fold() {
        let stages = vec![
            PipeStage::Skip(1),
            PipeStage::Filter("|&x| x > 10".to_string()),
            PipeStage::Map("|x| x * 3".to_string()),
            PipeStage::Take(5),
        ];
        let terminal = PipeTerminal::Fold {
            init: "0_i64".to_string(),
            body: "|acc, v| acc + v".to_string(),
        };

        let artifact = emit_fused_imperative_loop("samples", true, &stages, &terminal);
        assert!(!artifact.is_iterator_chain);
        assert!(artifact.is_zero_alloc);
        assert!(!artifact.rust_expr.contains("Vec"));
        assert!(
            artifact
                .rust_expr
                .contains("for __gift_item in (samples).iter().copied()")
        );
        assert!(artifact.rust_expr.contains("if __gift_skip_0 < 1"));
        assert!(
            artifact
                .rust_expr
                .contains("if !(|&x| x > 10)(&__gift_item)")
        );
        assert!(
            artifact
                .rust_expr
                .contains("let __gift_s2 = (|x| x * 3)(__gift_item);")
        );
        assert!(artifact.rust_expr.contains("if __gift_take_3 >= 5"));
        assert!(artifact.rust_expr.contains("break;"));
        assert!(
            artifact
                .rust_expr
                .contains("__gift_acc = (|acc, v| acc + v)(__gift_acc, __gift_s2);")
        );
    }

    #[test]
    fn emits_zone_a_imperative_loop_short_circuit_any_and_enumerate() {
        let stages = vec![PipeStage::Enumerate];
        let terminal = PipeTerminal::Any("|(idx, val)| idx > 0 && val == 42".to_string());

        let artifact = emit_fused_imperative_loop("buf", true, &stages, &terminal);
        assert!(artifact.is_zero_alloc);
        assert!(
            artifact
                .rust_expr
                .contains("let mut __gift_enum_0: usize = 0;")
        );
        assert!(
            artifact
                .rust_expr
                .contains("let __gift_s0 = (__gift_enum_0, __gift_item);")
        );
        assert!(artifact.rust_expr.contains("__gift_acc = true;"));
        assert!(artifact.rust_expr.contains("break;"));
    }

    #[test]
    fn rewriter_eliminates_single_and_multiline_intermediate_vec_chains() {
        let src = r#"
pub fn sum_scaled(xs: &[i64]) -> i64 {
    xs.iter()
        .copied()
        .filter(|&x| x > 0)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|x| x * 2)
        .collect::<Vec<i64>>().into_iter()
        .sum()
}
"#;
        let report = fuse_intermediate_vec_chains_in_rust0(src);
        assert_eq!(report.intermediate_vecs_eliminated, 2);
        assert!(
            !report
                .rewritten_source
                .contains(".collect::<Vec<_>>().into_iter()")
        );
        assert!(
            !report
                .rewritten_source
                .contains(".collect::<Vec<i64>>().into_iter()")
        );
        assert!(report.rewritten_source.contains(".filter(|&x| x > 0)"));
        assert!(report.rewritten_source.contains(".map(|x| x * 2)"));
        assert!(report.rewritten_source.contains(".sum()"));
        assert_eq!(report.rewrite_sites.len(), 2);
    }

    #[test]
    fn rewriter_converts_copy_cloned_to_copied_and_preserves_non_copy() {
        let src = r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    pub price: i64,
}

pub fn process(nums: &[i64], ticks: &Vec<Tick>, labels: &[String]) -> (Vec<i64>, Vec<Tick>, Vec<String>) {
    let a = nums.iter().cloned().collect::<Vec<_>>();
    let b = ticks.iter().cloned().collect::<Vec<_>>();
    let c = labels.iter().cloned().collect::<Vec<_>>();
    (a, b, c)
}
"#;
        let report = fuse_intermediate_vec_chains_in_rust0(src);
        assert!(report.discovered_copy_types.contains("Tick"));
        assert_eq!(report.cloned_to_copied_rewrites, 2);
        assert_eq!(report.preserved_non_copy_clones, 1);
        assert!(
            report
                .rewritten_source
                .contains("let a = nums.iter().copied().collect::<Vec<_>>();")
        );
        assert!(
            report
                .rewritten_source
                .contains("let b = ticks.iter().copied().collect::<Vec<_>>();")
        );
        assert!(
            report
                .rewritten_source
                .contains("let c = labels.iter().cloned().collect::<Vec<_>>();")
        );
    }

    #[test]
    fn rewriter_preserves_comments_and_string_literals_verbatim() {
        let src = r#"
// Example pattern: xs.collect::<Vec<_>>().into_iter() and xs.iter().cloned()
pub fn doc_example(xs: &[i64]) -> (&'static str, i64) {
    let note = "do not rewrite .collect::<Vec<_>>().into_iter() or .iter().cloned()";
    let total = xs.iter().cloned().collect::<Vec<_>>().into_iter().sum();
    (note, total)
}
"#;
        let report = fuse_intermediate_vec_chains_in_rust0(src);
        assert_eq!(report.intermediate_vecs_eliminated, 1);
        assert_eq!(report.cloned_to_copied_rewrites, 1);
        assert!(report.rewritten_source.contains(
            "// Example pattern: xs.collect::<Vec<_>>().into_iter() and xs.iter().cloned()"
        ));
        assert!(
            report.rewritten_source.contains(
                "\"do not rewrite .collect::<Vec<_>>().into_iter() or .iter().cloned()\""
            )
        );
        assert!(
            report
                .rewritten_source
                .contains("let total = xs.iter().copied().sum();")
        );
    }

    #[test]
    fn rewriter_is_idempotent_after_convergence() {
        let src = r#"
pub fn pipeline(xs: &[u64]) -> Vec<u64> {
    xs.iter().cloned().filter(|&x| x > 1).collect::<Vec<_>>().into_iter().collect::<Vec<_>>()
}
"#;
        let first = fuse_intermediate_vec_chains_in_rust0(src);
        assert_eq!(first.total_rewrites(), 2);
        let second = fuse_intermediate_vec_chains_in_rust0(&first.rewritten_source);
        assert_eq!(second.total_rewrites(), 0);
        assert_eq!(second.rewritten_source, first.rewritten_source);
    }

    #[test]
    fn rewriter_scopes_binding_copy_per_function_without_cross_fn_pollution() {
        // Test BOTH orderings: non-Copy before Copy, and Copy before non-Copy.
        let src_non_copy_first = r#"
pub fn b(xs: Vec<String>) -> Vec<String> {
    xs.iter().cloned().collect::<Vec<_>>()
}

pub fn a(xs: Vec<i32>) -> Vec<i32> {
    xs.iter().cloned().collect::<Vec<_>>()
}
"#;
        let report1 = fuse_intermediate_vec_chains_in_rust0(src_non_copy_first);
        assert_eq!(report1.cloned_to_copied_rewrites, 1);
        assert_eq!(report1.preserved_non_copy_clones, 1);
        assert!(report1
            .rewritten_source
            .contains("pub fn b(xs: Vec<String>) -> Vec<String> {\n    xs.iter().cloned().collect::<Vec<_>>()\n}"));
        assert!(report1.rewritten_source.contains(
            "pub fn a(xs: Vec<i32>) -> Vec<i32> {\n    xs.iter().copied().collect::<Vec<_>>()\n}"
        ));

        let src_copy_first = r#"
pub fn a(xs: Vec<i32>) -> Vec<i32> {
    xs.iter().cloned().collect::<Vec<_>>()
}

pub fn b(xs: Vec<String>) -> Vec<String> {
    xs.iter().cloned().collect::<Vec<_>>()
}
"#;
        let report2 = fuse_intermediate_vec_chains_in_rust0(src_copy_first);
        assert_eq!(report2.cloned_to_copied_rewrites, 1);
        assert_eq!(report2.preserved_non_copy_clones, 1);
        assert!(report2.rewritten_source.contains(
            "pub fn a(xs: Vec<i32>) -> Vec<i32> {\n    xs.iter().copied().collect::<Vec<_>>()\n}"
        ));
        assert!(report2
            .rewritten_source
            .contains("pub fn b(xs: Vec<String>) -> Vec<String> {\n    xs.iter().cloned().collect::<Vec<_>>()\n}"));
    }

    #[test]
    fn rewriter_marks_conflicting_intra_function_shadowed_binding_non_copy() {
        let src = r#"
pub fn shadowed(xs: &[i32]) -> Vec<String> {
    let _ = xs.len();
    let xs: Vec<String> = Vec::new();
    xs.iter().cloned().collect::<Vec<_>>()
}
"#;
        let report = fuse_intermediate_vec_chains_in_rust0(src);
        assert_eq!(report.cloned_to_copied_rewrites, 0);
        assert_eq!(report.preserved_non_copy_clones, 1);
        assert!(
            report
                .rewritten_source
                .contains("xs.iter().cloned().collect::<Vec<_>>()")
        );
    }

    #[test]
    fn rewriter_refuses_fusion_when_downstream_short_circuits() {
        let src = r#"
pub fn gated_short_circuit(xs: &[i64]) -> (Vec<i64>, bool, bool, Option<i64>, Result<i64, ()>) {
    let a = xs.iter().copied().map(|x| x + 1).collect::<Vec<_>>().into_iter().take(4).collect::<Vec<_>>();
    let b = xs.iter().copied().map(|x| x + 1).collect::<Vec<_>>().into_iter().any(|x| x > 10);
    let c = xs.iter().copied().map(|x| x + 1).collect::<Vec<_>>().into_iter().all(|x| x > 0);
    let d = xs.iter().copied().map(|x| x + 1).collect::<Vec<_>>().into_iter().find(|&x| x == 5);
    let e = xs.iter().copied().map(|x| x + 1).collect::<Vec<_>>().into_iter().try_fold(0_i64, |acc, x| Ok(acc + x));
    (a, b, c, d, e)
}
"#;
        let report = fuse_intermediate_vec_chains_in_rust0(src);
        assert_eq!(report.intermediate_vecs_eliminated, 0);
        assert_eq!(report.rewritten_source, src);
    }

    #[test]
    fn rewriter_refuses_fusion_when_upstream_closure_is_impure() {
        let src = r#"
pub fn gated_impure(xs: &[i64]) -> i64 {
    let mut seen = 0_i64;
    let s1: i64 = xs.iter().copied().map(|x| { seen += 1; x * 2 }).collect::<Vec<_>>().into_iter().sum();
    let s2: i64 = xs.iter().copied().inspect(|x| { let _ = x; }).collect::<Vec<_>>().into_iter().sum();
    s1 + s2 + seen
}
"#;
        let report = fuse_intermediate_vec_chains_in_rust0(src);
        assert_eq!(report.intermediate_vecs_eliminated, 0);
        assert_eq!(report.rewritten_source, src);
    }
}
