// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! `@spec(DEBUG-PGO-OBS-50DIM)`
//!
//! Gift v1.0 Wave Z Track 5 — Debugging, Profiling, PGO/BOLT & Zero-Explosion Observability
//! (Orthogonal Dimensions #27–#30, `+0` language keywords, zero `unsafe`, deterministic `BTreeMap`/`BTreeSet`).
//!
//! # Locked World-SOTA Minimal Pareto-Optimal Designs
//!
//!
//!   **#27 `GFTSPAN1` -> DWARF `.debug_line` Builder & Thin DAP Proxy**
//!
//!   *Pareto frontier*: Zero custom debugger and zero runtime instrumentation. The compiler emits a
//!     canonically sorted `GFTSPAN1` table (`GftSpanEntry`) linking generated `.rs` coordinates to
//!     `.gift` file/line/column coordinates, qualified symbols, and frame roles (`UserCode`,
//!     `CpsResume`, `RuntimeGlue`, `HideFrame`). `build_dwarf_line_map` compiles that table into both
//!     DWARF v5 `.file`/`.loc` directives and a standard LEB128 `.debug_line` opcode stream, plus two
//!     `BTreeMap` bidirectional indices (`O(log N)` exact and enclosing-line lookup, zero linear scans).
//!     `translate_dap_location` implements the stateless thin DAP proxy over `lldb-dap`: IDE `.gift`
//!     breakpoints translate to `.rs` lines, while `lldb` stop events translate back to `.gift` lines
//!     with automatic step-over flags for compiler-synthesized glue frames.
//!
//!   **#28 Flamegraph Symbol Restorer & Two-Stage PGO/BOLT Driver**
//!
//!   *Pareto frontier*: Reuses universal folded-stack tooling (`perf`, `dtrace`, `inferno`) and
//!     LLVM's native PGO/BOLT toolchain instead of inventing a custom profiler or binary rewriter.
//!     `demangle_folded_stack` indexes `GFTSPAN1` symbols in a `BTreeMap` (`O(log N)` per frame),
//!     strips Rust disambiguator hashes (`::h<16hex>`), restores `gift_module::gift_fn` names with
//!     optional Zone tags, collapses `RuntimeGlue`/`HideFrame` noise, and canonically merges identical
//!     stacks. `generate_pgo_bolt_pipeline` emits a deterministic, shell-safe multi-stage `PgoBuildPlan`
//!     (instrumented build -> deterministic workload profile capture -> `llvm-profdata merge` ->
//!     PGO rebuild -> optional `perf2bolt`/`llvm-bolt` post-link layout pass).
//!
//!   **#29 Static Metric Cardinality Explosion Guard (`E-OBS-UNBOUNDED-CARDINALITY`)**
//!
//!   *Pareto frontier*: Enforces Prometheus/OpenTelemetry time-series safety purely in the type
//!     checker (`+0` keywords, zero runtime hash-table overhead on valid metrics). `check_metric_cardinality`
//!     accepts only closed finite domains (`Bool`, non-empty `ClosedEnum`, static `BoundedIntRange`,
//!     `@cardinality(max=N)` `BoundedDomain`, and `StaticLiteralSet`), statically rejects unbounded
//!     types (`UnboundedText`, `UnboundedInt`, `Float64`, `Uuid`, `Timestamp`, `Untrusted<T>`) with
//!     `E-OBS-UNBOUNDED-CARDINALITY`, rejects `Secret<T>` with `E-OBS-SECRET-LEAK` (preserving
//!     `Secret<T>: !ObsSafe` non-interference), and verifies the checked Cartesian product
//!     `Pi |D_i| <= min(requested_cap, 16_384)` (default `1_024`, else `E-OBS-CARDINALITY-PRODUCT`).
//!
//!   **#30 W3C TraceContext 24B Automatic CPS Propagation**
//!
//!   *Pareto frontier*: Zero heap allocation and zero manual context threading across suspended
//!     continuations. `W3cTraceContext` is a `Copy` 24-byte identity (`trace_id: [u8; 16]`,
//!     `span_id: [u8; 8]`) plus 1-byte `trace_flags`, with strict W3C TraceContext v00 `traceparent`
//!     parsing/formatting and SQLCommenter rendering. `inject_cps_trace_header` and
//!     `extract_cps_trace_header` frame every `PersistedCps`/`GFCP` payload with a fixed 36-byte
//!     deterministic little-endian header (`b"GFCP"` + version + flags + 24B identity + `yield_point_id`),
//!     and `resume_cps_with_child_span` mints a child span linked back to the suspended yield span.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{self, Write as _};

// ============================================================================
// Shared Constants & Diagnostic Error Codes
// ============================================================================

/// Canonical `GFTSPAN1` format identifier.
pub const GFTSPAN1_MAGIC: &[u8; 8] = b"GFTSPAN1";

/// Canonical `GFCP` (Gift CPS Trace Frame / `PersistedCps` trace envelope) magic header.
/// Distinct from `GSP2` (symbolication map / persisted state snapshot).
pub const GFCP_MAGIC: &[u8; 4] = b"GFCP";

/// Current `GFCP` binary header version.
pub const GFCP_VERSION: u8 = 1;

/// Core W3C TraceContext binary identity size (`16B trace_id + 8B span_id`).
pub const W3C_TRACE_CORE_BYTES: usize = 24;

/// Fixed byte length of the `GFCP` CPS trace header:
/// `magic(4) + version(1) + trace_flags(1) + reserved(2) + trace_id(16) + span_id(8) + yield_point_id(4)`.
pub const GFCP_CPS_HEADER_BYTES: usize = 36;

/// Canonical length of a W3C TraceContext v00 `traceparent` string:
/// `"00-" (3) + 32 hex + "-" (1) + 16 hex + "-" (1) + 2 hex = 55`.
pub const W3C_TRACEPARENT_LEN: usize = 55;

/// W3C TraceContext sampled flag bit (`0x01`).
pub const W3C_TRACE_FLAG_SAMPLED: u8 = 0x01;

/// Default maximum Cartesian product of metric label cardinalities per metric.
pub const DEFAULT_MAX_SERIES_PER_METRIC: u64 = 1_024;

/// Hard upper bound on metric label Cartesian product per metric.
pub const HARD_MAX_SERIES_PER_METRIC: u64 = 16_384;

/// Diagnostic code for unbounded metric label domains.
pub const ERR_OBS_UNBOUNDED_CARDINALITY: &str = "E-OBS-UNBOUNDED-CARDINALITY";

/// Diagnostic code when the Cartesian product of finite label domains exceeds the series cap.
pub const ERR_OBS_CARDINALITY_PRODUCT: &str = "E-OBS-CARDINALITY-PRODUCT";

/// Diagnostic code when `Secret<T>` flows into observability metadata or metric labels.
pub const ERR_OBS_SECRET_LEAK: &str = "E-OBS-SECRET-LEAK";

/// DWARF v5 standard opcode: `DW_LNS_copy`.
const DW_LNS_COPY: u8 = 0x01;
/// DWARF v5 standard opcode: `DW_LNS_advance_line`.
const DW_LNS_ADVANCE_LINE: u8 = 0x03;
/// DWARF v5 standard opcode: `DW_LNS_set_file`.
const DW_LNS_SET_FILE: u8 = 0x04;
/// DWARF v5 standard opcode: `DW_LNS_set_column`.
const DW_LNS_SET_COLUMN: u8 = 0x05;
/// DWARF v5 extended opcode prefix.
const DW_EXTENDED_PREFIX: u8 = 0x00;
/// DWARF v5 extended opcode: `DW_LNE_end_sequence`.
const DW_LNE_END_SEQUENCE: u8 = 0x01;

// ============================================================================
// Unified Error Type for Dimensions #27 & #28
// ============================================================================

/// Errors returned by DWARF/DAP translation, flamegraph demangling, or PGO/BOLT planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugObsError {
    /// Requested source or generated location had no matching `GFTSPAN1` entry.
    LocationNotFound { file: String, line: u32 },
    /// Folded stack line had a malformed sample count or syntax.
    MalformedFoldedStackLine { line_number: usize, detail: String },
    /// PGO/BOLT configuration contained an invalid or unsafe parameter.
    InvalidPgoConfig { field: String, reason: String },
}

impl fmt::Display for DebugObsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LocationNotFound { file, line } => {
                write!(f, "no GFTSPAN1 mapping found for {file}:{line}")
            }
            Self::MalformedFoldedStackLine {
                line_number,
                detail,
            } => write!(f, "malformed folded stack at line {line_number}: {detail}"),
            Self::InvalidPgoConfig { field, reason } => {
                write!(f, "invalid PGO/BOLT config field `{field}`: {reason}")
            }
        }
    }
}

impl Error for DebugObsError {}

// ============================================================================
// Dimension #27: GFTSPAN1 -> DWARF .debug_line Builder & Thin DAP Proxy
// ============================================================================

/// Execution zone tag carried on `GFTSPAN1`/`GSP2` entries for debugging and profiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ObsExecutionZone {
    /// Pure deterministic core (`core_m0`, zero allocation).
    ZoneA,
    /// Effectful orchestration & `PersistedCps` state machines.
    ZoneB,
    /// Host FFI / I/O adapter boundary.
    ZoneC,
}

impl ObsExecutionZone {
    /// Returns the concise canonical tag string used in flamegraphs and DAP frames.
    pub fn tag(self) -> &'static str {
        match self {
            Self::ZoneA => "ZoneA",
            Self::ZoneB => "ZoneB",
            Self::ZoneC => "ZoneC",
        }
    }
}

/// Semantic role of a generated Rust frame in `GFTSPAN1`/`GSP2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SpanSymbolRole {
    /// Direct user-authored Gift function or transition handler.
    UserCode,
    /// Compiler-generated `PersistedCps` continuation resume entry.
    CpsResume,
    /// Runtime glue frame (auto-stepped over by DAP proxy, collapsible in flamegraphs).
    RuntimeGlue,
    /// Internal synthetic frame hidden from user backtraces.
    HideFrame,
}

impl SpanSymbolRole {
    /// Returns `true` if the DAP proxy should auto-step over this frame and flamegraphs may collapse it.
    pub fn is_internal_glue(self) -> bool {
        matches!(self, Self::RuntimeGlue | Self::HideFrame)
    }
}

/// Canonical `GFTSPAN1` span record linking a `.gift` source location to generated Rust code.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GftSpanEntry {
    /// Original `.gift` source file path (workspace-relative POSIX path).
    pub gift_file: String,
    /// 1-based line number in the `.gift` source file.
    pub gift_line: u32,
    /// 1-based column number in the `.gift` source file.
    pub gift_col: u32,
    /// Qualified Gift symbol name (`module::fn` or `module::design::on_event`).
    pub gift_symbol: String,
    /// Generated Rust file path.
    pub rust_file: String,
    /// 1-based line number in the generated Rust file.
    pub rust_line: u32,
    /// 1-based column number in the generated Rust file.
    pub rust_col: u32,
    /// Generated Rust symbol name (unmangled path or mangled linker symbol).
    pub rust_symbol: String,
    /// Execution zone for this symbol.
    pub zone: ObsExecutionZone,
    /// Semantic role governing DAP auto-stepping and flamegraph collapsing.
    pub role: SpanSymbolRole,
}

/// Single deterministic DWARF `.debug_line` mapping entry derived from `GFTSPAN1`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DwarfLineMapping {
    /// 1-based DWARF `.file` table index for `gift_file`.
    pub dwarf_file_id: u32,
    /// Original `.gift` source file path.
    pub gift_file: String,
    /// 1-based `.gift` line number.
    pub gift_line: u32,
    /// 1-based `.gift` column number.
    pub gift_col: u32,
    /// Qualified Gift symbol name.
    pub gift_symbol: String,
    /// Generated `.rs` file path.
    pub rust_file: String,
    /// 1-based `.rs` line number.
    pub rust_line: u32,
    /// 1-based `.rs` column number.
    pub rust_col: u32,
    /// Execution zone.
    pub zone: ObsExecutionZone,
    /// Frame visibility role.
    pub role: SpanSymbolRole,
}

/// Complete bidirectional DWARF `.debug_line` artifact and `O(log N)` DAP lookup index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DwarfLineMap {
    /// Deterministic DWARF `.file` table (`gift_file -> 1-based file_id`).
    pub file_table: BTreeMap<String, u32>,
    /// Canonically sorted DWARF line mappings.
    pub mappings: Vec<DwarfLineMapping>,
    /// DWARF v5 assembly `.file` / `.loc` directives.
    pub dwarf_loc_directives: String,
    /// Compact DWARF `.debug_line` state-machine opcode byte stream.
    pub line_program_bytes: Vec<u8>,
    /// `O(log N)` index from `rust_file -> (rust_line -> (rust_col -> mapping_index))`.
    rust_to_gift: BTreeMap<String, BTreeMap<u32, BTreeMap<u32, usize>>>,
    /// `O(log N)` index from `gift_file -> (gift_line -> (gift_col -> mapping_index))`.
    gift_to_rust: BTreeMap<String, BTreeMap<u32, BTreeMap<u32, usize>>>,
}

/// Translation direction for the thin DAP proxy over `lldb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DapDirection {
    /// IDE breakpoint in `.gift` -> generated `.rs` location for `lldb`.
    GiftToRust,
    /// `lldb` stopped frame in `.rs` -> original `.gift` location for IDE.
    RustToGift,
}

/// Thin DAP proxy translation request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DapTranslateRequest {
    /// Translation direction (`GiftToRust` or `RustToGift`).
    pub direction: DapDirection,
    /// Source file path in the input coordinate system.
    pub file: String,
    /// 1-based line number in the input coordinate system.
    pub line: u32,
    /// Optional 1-based column number for sub-line disambiguation.
    pub col: Option<u32>,
}

/// Thin DAP proxy translation response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DapTranslateResponse {
    /// Translated file path in the target coordinate system.
    pub file: String,
    /// Translated 1-based line number.
    pub line: u32,
    /// Translated 1-based column number.
    pub col: u32,
    /// Qualified Gift symbol at this location.
    pub gift_symbol: String,
    /// Execution zone of this frame.
    pub zone: ObsExecutionZone,
    /// `true` if `lldb-dap` should automatically step over this frame (`RuntimeGlue`/`HideFrame`).
    pub auto_step_over: bool,
    /// `true` if the location matched an exact line; `false` if snapped to nearest enclosing line.
    pub exact_line_match: bool,
}

/// Encodes an unsigned integer as DWARF ULEB128 into `out`.
fn push_uleb128(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

/// Encodes a signed integer as DWARF SLEB128 into `out`.
fn push_sleb128(mut value: i64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        let sign_bit_set = (byte & 0x40) != 0;
        let done = (value == 0 && !sign_bit_set) || (value == -1 && sign_bit_set);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

/// Builds a deterministic DWARF `.debug_line` map and bidirectional `O(log N)` DAP index
/// from a slice of `GFTSPAN1` span entries.
pub fn build_dwarf_line_map(spans: &[GftSpanEntry]) -> DwarfLineMap {
    let mut unique_files: BTreeSet<&str> = BTreeSet::new();
    for entry in spans {
        unique_files.insert(entry.gift_file.as_str());
    }

    let mut file_table: BTreeMap<String, u32> = BTreeMap::new();
    for (idx, file) in unique_files.into_iter().enumerate() {
        file_table.insert(file.to_owned(), (idx as u32) + 1);
    }

    let mut canonical: BTreeSet<DwarfLineMapping> = BTreeSet::new();
    for entry in spans {
        let dwarf_file_id = *file_table.get(&entry.gift_file).unwrap_or(&1);
        canonical.insert(DwarfLineMapping {
            dwarf_file_id,
            gift_file: entry.gift_file.clone(),
            gift_line: entry.gift_line,
            gift_col: entry.gift_col,
            gift_symbol: entry.gift_symbol.clone(),
            rust_file: entry.rust_file.clone(),
            rust_line: entry.rust_line,
            rust_col: entry.rust_col,
            zone: entry.zone,
            role: entry.role,
        });
    }

    let mut mappings: Vec<DwarfLineMapping> = canonical.into_iter().collect();
    mappings.sort_by(|a, b| {
        a.rust_file
            .cmp(&b.rust_file)
            .then_with(|| a.rust_line.cmp(&b.rust_line))
            .then_with(|| a.rust_col.cmp(&b.rust_col))
            .then_with(|| a.gift_file.cmp(&b.gift_file))
            .then_with(|| a.gift_line.cmp(&b.gift_line))
    });

    let mut rust_to_gift: BTreeMap<String, BTreeMap<u32, BTreeMap<u32, usize>>> = BTreeMap::new();
    let mut gift_to_rust: BTreeMap<String, BTreeMap<u32, BTreeMap<u32, usize>>> = BTreeMap::new();
    let mut dwarf_loc_directives = String::new();
    let mut line_program_bytes: Vec<u8> = Vec::new();

    for (file, file_id) in &file_table {
        let _ = writeln!(dwarf_loc_directives, ".file {file_id} \"{file}\"");
    }

    let mut current_file_id: u32 = 1;
    let mut current_line: i64 = 1;
    let mut current_col: u32 = 0;

    for (idx, m) in mappings.iter().enumerate() {
        if let Some(lines) = rust_to_gift.get_mut(&m.rust_file) {
            lines
                .entry(m.rust_line)
                .or_default()
                .entry(m.rust_col)
                .or_insert(idx);
        } else {
            let mut cols = BTreeMap::new();
            cols.insert(m.rust_col, idx);
            let mut lines = BTreeMap::new();
            lines.insert(m.rust_line, cols);
            rust_to_gift.insert(m.rust_file.clone(), lines);
        }

        if let Some(lines) = gift_to_rust.get_mut(&m.gift_file) {
            lines
                .entry(m.gift_line)
                .or_default()
                .entry(m.gift_col)
                .or_insert(idx);
        } else {
            let mut cols = BTreeMap::new();
            cols.insert(m.gift_col, idx);
            let mut lines = BTreeMap::new();
            lines.insert(m.gift_line, cols);
            gift_to_rust.insert(m.gift_file.clone(), lines);
        }

        let _ = writeln!(
            dwarf_loc_directives,
            ".loc {} {} {} # {} -> {}:{}:{}",
            m.dwarf_file_id,
            m.gift_line,
            m.gift_col,
            m.gift_symbol,
            m.rust_file,
            m.rust_line,
            m.rust_col
        );

        if m.dwarf_file_id != current_file_id {
            line_program_bytes.push(DW_LNS_SET_FILE);
            push_uleb128(u64::from(m.dwarf_file_id), &mut line_program_bytes);
            current_file_id = m.dwarf_file_id;
        }
        let target_line = i64::from(m.gift_line);
        let delta_line = target_line - current_line;
        if delta_line != 0 {
            line_program_bytes.push(DW_LNS_ADVANCE_LINE);
            push_sleb128(delta_line, &mut line_program_bytes);
            current_line = target_line;
        }
        if m.gift_col != current_col {
            line_program_bytes.push(DW_LNS_SET_COLUMN);
            push_uleb128(u64::from(m.gift_col), &mut line_program_bytes);
            current_col = m.gift_col;
        }
        line_program_bytes.push(DW_LNS_COPY);
    }

    if !mappings.is_empty() {
        line_program_bytes.push(DW_EXTENDED_PREFIX);
        push_uleb128(1, &mut line_program_bytes);
        line_program_bytes.push(DW_LNE_END_SEQUENCE);
    }

    DwarfLineMap {
        file_table,
        mappings,
        dwarf_loc_directives,
        line_program_bytes,
        rust_to_gift,
        gift_to_rust,
    }
}

/// Resolves a `(file, line, col)` coordinate in `O(log N)` using a `BTreeMap` index.
fn resolve_index(
    index: &BTreeMap<String, BTreeMap<u32, BTreeMap<u32, usize>>>,
    file: &str,
    line: u32,
    col: Option<u32>,
) -> Option<(usize, bool)> {
    let lines = index.get(file)?;
    if let Some(cols) = lines.get(&line) {
        let picked = match col {
            Some(c) => cols
                .range(..=c)
                .next_back()
                .or_else(|| cols.iter().next())
                .map(|(_, &idx)| idx),
            None => cols.iter().next().map(|(_, &idx)| idx),
        };
        if let Some(idx) = picked {
            return Some((idx, true));
        }
    }

    // Nearest preceding line in the same file via O(log N) BTreeMap range scan.
    if let Some((_found_line, cols)) = lines.range(..=line).next_back()
        && let Some((_, &idx)) = cols.iter().next()
    {
        return Some((idx, false));
    }

    None
}

/// Translates a DAP breakpoint or stack frame location between `.gift` and generated `.rs`
/// coordinates in `O(log N)` time.
pub fn translate_dap_location(
    map: &DwarfLineMap,
    request: &DapTranslateRequest,
) -> Result<DapTranslateResponse, DebugObsError> {
    let (idx, exact_line_match) = match request.direction {
        DapDirection::GiftToRust => {
            resolve_index(&map.gift_to_rust, &request.file, request.line, request.col)
        }
        DapDirection::RustToGift => {
            resolve_index(&map.rust_to_gift, &request.file, request.line, request.col)
        }
    }
    .ok_or_else(|| DebugObsError::LocationNotFound {
        file: request.file.clone(),
        line: request.line,
    })?;

    let mapping = &map.mappings[idx];
    let (target_file, target_line, target_col) = match request.direction {
        DapDirection::GiftToRust => (
            mapping.rust_file.clone(),
            mapping.rust_line,
            mapping.rust_col,
        ),
        DapDirection::RustToGift => (
            mapping.gift_file.clone(),
            mapping.gift_line,
            mapping.gift_col,
        ),
    };

    Ok(DapTranslateResponse {
        file: target_file,
        line: target_line,
        col: target_col,
        gift_symbol: mapping.gift_symbol.clone(),
        zone: mapping.zone,
        auto_step_over: mapping.role.is_internal_glue(),
        exact_line_match,
    })
}

// ============================================================================
// Dimension #28: Flamegraph Symbol Restorer & Two-Stage PGO/BOLT Driver
// ============================================================================

/// Result of restoring `.gift` symbols in folded flamegraph stacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemangledFlamegraph {
    /// Deterministic sorted folded-stack output (`frame1;frame2 <samples>`).
    pub folded_output: String,
    /// Number of individual frames restored via `GFTSPAN1`.
    pub restored_frames: usize,
    /// Number of `RuntimeGlue` / `HideFrame` frames collapsed out of stacks.
    pub collapsed_glue_frames: usize,
    /// Total sample weight across all lines.
    pub total_samples: u64,
    /// Per-zone sample totals for top-of-stack leaf attribution.
    pub leaf_samples_by_zone: BTreeMap<String, u64>,
}

/// Strips trailing Rust legacy/v0 symbol hash suffix (`::h<16 lowercase hex digits>`) if present.
fn strip_rust_symbol_hash(frame: &str) -> &str {
    if let Some((prefix, suffix)) = frame.rsplit_once("::h")
        && suffix.len() == 16
        && suffix.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return prefix;
    }
    frame
}

/// Restores `.gift` `module::fn` symbol names in folded flamegraph samples (`perf`/`dtrace`/`inferno`)
/// using `GFTSPAN1` entries indexed in a `BTreeMap` (`O(log N)` lookup per frame).
///
/// Internal `RuntimeGlue` and `HideFrame` entries are collapsed when `collapse_glue` is `true`,
/// and equivalent restored stacks are merged deterministically.
pub fn demangle_folded_stack(
    folded_input: &str,
    spans: &[GftSpanEntry],
    collapse_glue: bool,
) -> Result<DemangledFlamegraph, DebugObsError> {
    let mut symbol_index: BTreeMap<&str, &GftSpanEntry> = BTreeMap::new();
    for span in spans {
        symbol_index
            .entry(span.rust_symbol.as_str())
            .or_insert(span);
        let stripped = strip_rust_symbol_hash(&span.rust_symbol);
        if stripped != span.rust_symbol {
            symbol_index.entry(stripped).or_insert(span);
        }
    }

    let mut merged_stacks: BTreeMap<String, u64> = BTreeMap::new();
    let mut leaf_samples_by_zone: BTreeMap<String, u64> = BTreeMap::new();
    let mut restored_frames: usize = 0;
    let mut collapsed_glue_frames: usize = 0;
    let mut total_samples: u64 = 0;

    for (line_idx, raw_line) in folded_input.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((stack_part, count_part)) = trimmed.rsplit_once(' ') else {
            return Err(DebugObsError::MalformedFoldedStackLine {
                line_number: line_idx + 1,
                detail: "missing space-separated sample count".to_string(),
            });
        };
        let count: u64 =
            count_part
                .trim()
                .parse()
                .map_err(|_| DebugObsError::MalformedFoldedStackLine {
                    line_number: line_idx + 1,
                    detail: format!("invalid u64 sample count `{count_part}`"),
                })?;

        let mut restored_stack: Vec<String> = Vec::new();
        let mut last_zone: Option<ObsExecutionZone> = None;

        for raw_frame in stack_part.split(';') {
            let frame = raw_frame.trim();
            if frame.is_empty() {
                continue;
            }
            let normalized = strip_rust_symbol_hash(frame);
            if let Some(entry) = symbol_index
                .get(frame)
                .or_else(|| symbol_index.get(normalized))
            {
                if collapse_glue && entry.role.is_internal_glue() {
                    collapsed_glue_frames += 1;
                    continue;
                }
                restored_frames += 1;
                last_zone = Some(entry.zone);
                restored_stack.push(format!("{} [{}]", entry.gift_symbol, entry.zone.tag()));
            } else {
                restored_stack.push(frame.to_string());
            }
        }

        if restored_stack.is_empty() {
            restored_stack.push("<gift:collapsed_runtime>".to_string());
        }

        let joined = restored_stack.join(";");
        let entry = merged_stacks.entry(joined).or_insert(0);
        *entry = entry.saturating_add(count);
        total_samples = total_samples.saturating_add(count);

        let zone_key = last_zone.map_or("External", ObsExecutionZone::tag);
        if let Some(zone_total) = leaf_samples_by_zone.get_mut(zone_key) {
            *zone_total = zone_total.saturating_add(count);
        } else {
            leaf_samples_by_zone.insert(zone_key.to_owned(), count);
        }
    }

    let mut folded_output = String::new();
    for (stack, count) in &merged_stacks {
        let _ = writeln!(folded_output, "{stack} {count}");
    }

    Ok(DemangledFlamegraph {
        folded_output,
        restored_frames,
        collapsed_glue_frames,
        total_samples,
        leaf_samples_by_zone,
    })
}

/// Configuration for generating a two-stage PGO (+ optional BOLT) build pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PgoBuildConfig {
    /// Cargo binary target name (e.g., `"gift-ledger-node"`).
    pub binary_name: String,
    /// LLVM/Rust target triple (e.g., `"x86_64-unknown-linux-gnu"`).
    pub target_triple: String,
    /// Directory for raw `.profraw` files and merged `.profdata`.
    pub profile_dir: String,
    /// Deterministic workload command arguments invoked during profile collection.
    pub workload_args: Vec<String>,
    /// Whether to append post-link LLVM BOLT basic-block/function reordering stages.
    pub enable_bolt: bool,
}

/// Single deterministic command stage in a PGO/BOLT pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PgoPipelineStage {
    /// 1-based stage ordinal.
    pub stage_index: u8,
    /// Human-readable stage identifier.
    pub name: String,
    /// Deterministic environment variables (`BTreeMap` for sorted emission).
    pub env: BTreeMap<String, String>,
    /// Executable program name.
    pub program: String,
    /// Exact argument vector (never shell-interpolated).
    pub args: Vec<String>,
}

/// Complete generated PGO/BOLT build plan ready for driver execution or CI export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PgoBuildPlan {
    /// Target binary name.
    pub binary_name: String,
    /// Target triple.
    pub target_triple: String,
    /// Path to the merged `.profdata` file.
    pub merged_profdata_path: String,
    /// Path to the final optimized binary (PGO or PGO+BOLT).
    pub final_binary_path: String,
    /// Ordered build stages.
    pub stages: Vec<PgoPipelineStage>,
}

/// Validates that a PGO/BOLT config token is non-empty and free of shell/control metacharacters.
fn validate_safe_token(field: &str, value: &str) -> Result<(), DebugObsError> {
    if value.trim().is_empty() {
        return Err(DebugObsError::InvalidPgoConfig {
            field: field.to_string(),
            reason: "must not be empty".to_string(),
        });
    }
    let forbidden = ['\n', '\r', '\0', ';', '|', '&', '$', '`'];
    if value.chars().any(|c| forbidden.contains(&c)) {
        return Err(DebugObsError::InvalidPgoConfig {
            field: field.to_string(),
            reason: "contains forbidden control or shell metacharacters".to_string(),
        });
    }
    Ok(())
}

/// Generates a deterministic two-stage PGO (`-Cprofile-generate` -> workload -> `llvm-profdata merge`
///
///   -> `-Cprofile-use`) and optional LLVM BOLT (`perf2bolt` -> `llvm-bolt`) build plan.
pub fn generate_pgo_bolt_pipeline(config: &PgoBuildConfig) -> Result<PgoBuildPlan, DebugObsError> {
    validate_safe_token("binary_name", &config.binary_name)?;
    validate_safe_token("target_triple", &config.target_triple)?;
    validate_safe_token("profile_dir", &config.profile_dir)?;

    let prof_dir = config.profile_dir.trim_end_matches('/');
    let merged_profdata = format!("{prof_dir}/merged.profdata");
    let release_bin = format!(
        "target/{}/release/{}",
        config.target_triple, config.binary_name
    );

    let mut stages: Vec<PgoPipelineStage> = Vec::new();

    // Stage 1: Instrumented PGO build.
    let mut env1 = BTreeMap::new();
    env1.insert(
        "RUSTFLAGS".to_string(),
        format!("-Cprofile-generate={prof_dir}"),
    );
    stages.push(PgoPipelineStage {
        stage_index: 1,
        name: "pgo_instrument_build".to_string(),
        env: env1,
        program: "cargo".to_string(),
        args: vec![
            "build".to_string(),
            "--release".to_string(),
            "--target".to_string(),
            config.target_triple.clone(),
            "--bin".to_string(),
            config.binary_name.clone(),
        ],
    });

    // Stage 2: Deterministic profile workload run.
    let mut env2 = BTreeMap::new();
    env2.insert(
        "LLVM_PROFILE_FILE".to_string(),
        format!("{prof_dir}/gift-%p-%m.profraw"),
    );
    stages.push(PgoPipelineStage {
        stage_index: 2,
        name: "pgo_profile_workload".to_string(),
        env: env2,
        program: release_bin.clone(),
        args: config.workload_args.clone(),
    });

    // Stage 3: Merge raw LLVM profiles into canonical `.profdata`.
    stages.push(PgoPipelineStage {
        stage_index: 3,
        name: "llvm_profdata_merge".to_string(),
        env: BTreeMap::new(),
        program: "llvm-profdata".to_string(),
        args: vec![
            "merge".to_string(),
            "-o".to_string(),
            merged_profdata.clone(),
            prof_dir.to_string(),
        ],
    });

    // Stage 4: Optimized PGO rebuild (emitting relocations if BOLT is enabled).
    let mut rustflags_pgo =
        format!("-Cprofile-use={merged_profdata} -Cllvm-args=-pgo-warn-missing-function");
    if config.enable_bolt {
        rustflags_pgo.push_str(" -Clink-arg=-Wl,--emit-relocs");
    }
    let mut env4 = BTreeMap::new();
    env4.insert("RUSTFLAGS".to_string(), rustflags_pgo);
    stages.push(PgoPipelineStage {
        stage_index: 4,
        name: "pgo_optimized_rebuild".to_string(),
        env: env4,
        program: "cargo".to_string(),
        args: vec![
            "build".to_string(),
            "--release".to_string(),
            "--target".to_string(),
            config.target_triple.clone(),
            "--bin".to_string(),
            config.binary_name.clone(),
        ],
    });

    let final_binary_path = if config.enable_bolt {
        let perf_data = format!("{prof_dir}/perf.data");
        let bolt_fdata = format!("{prof_dir}/perf.fdata");
        let bolt_bin = format!("{release_bin}.bolt");

        // Stage 5: Capture LBR branch profile on PGO-optimized binary.
        let mut perf_args = vec![
            "record".to_string(),
            "-e".to_string(),
            "cycles:u".to_string(),
            "-j".to_string(),
            "any,u".to_string(),
            "-o".to_string(),
            perf_data.clone(),
            "--".to_string(),
            release_bin.clone(),
        ];
        perf_args.extend(config.workload_args.iter().cloned());
        stages.push(PgoPipelineStage {
            stage_index: 5,
            name: "bolt_perf_record".to_string(),
            env: BTreeMap::new(),
            program: "perf".to_string(),
            args: perf_args,
        });

        // Stage 6: Convert perf LBR data to BOLT fdata.
        stages.push(PgoPipelineStage {
            stage_index: 6,
            name: "bolt_perf2bolt".to_string(),
            env: BTreeMap::new(),
            program: "perf2bolt".to_string(),
            args: vec![
                "-p".to_string(),
                perf_data,
                "-o".to_string(),
                bolt_fdata.clone(),
                release_bin.clone(),
            ],
        });

        // Stage 7: Post-link BOLT layout optimization.
        stages.push(PgoPipelineStage {
            stage_index: 7,
            name: "bolt_optimize_binary".to_string(),
            env: BTreeMap::new(),
            program: "llvm-bolt".to_string(),
            args: vec![
                release_bin,
                "-o".to_string(),
                bolt_bin.clone(),
                format!("-data={bolt_fdata}"),
                "-reorder-blocks=ext-tsp".to_string(),
                "-reorder-functions=hfsort".to_string(),
                "-split-functions".to_string(),
                "-dyno-stats".to_string(),
            ],
        });

        bolt_bin
    } else {
        release_bin
    };

    Ok(PgoBuildPlan {
        binary_name: config.binary_name.clone(),
        target_triple: config.target_triple.clone(),
        merged_profdata_path: merged_profdata,
        final_binary_path,
        stages,
    })
}

// ============================================================================
// Dimension #29: Static Metric Cardinality Explosion Guard
// ============================================================================

/// Static type of a metric label audited by the cardinality guard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetricLabelType {
    /// Boolean domain (`|D| = 2`).
    Bool,
    /// Closed unit-variant enum (`|D| = variants.len()`).
    ClosedEnum {
        name: String,
        variants: BTreeSet<String>,
    },
    /// Statically range-bounded integer (`min..=max`, `|D| = max - min + 1`).
    BoundedIntRange { min: i64, max: i64 },
    /// Explicitly capped finite domain via `@cardinality(max = N)`.
    BoundedDomain { name: String, max_values: u64 },
    /// Closed static literal set (`|D| = values.len()`).
    StaticLiteralSet { values: BTreeSet<String> },
    /// Unbounded `Text` / `String` — statically rejected (`E-OBS-UNBOUNDED-CARDINALITY`).
    UnboundedText,
    /// Unbounded `Int` / `UInt` — statically rejected (`E-OBS-UNBOUNDED-CARDINALITY`).
    UnboundedInt,
    /// Floating-point label — statically rejected (`E-OBS-UNBOUNDED-CARDINALITY`).
    Float64,
    /// UUID label — statically rejected (`E-OBS-UNBOUNDED-CARDINALITY`).
    Uuid,
    /// Timestamp label — statically rejected (`E-OBS-UNBOUNDED-CARDINALITY`).
    Timestamp,
    /// Untrusted external value — statically rejected (`E-OBS-UNBOUNDED-CARDINALITY`).
    Untrusted(Box<MetricLabelType>),
    /// `Secret<T>` — statically rejected (`E-OBS-SECRET-LEAK`, `!ObsSafe`).
    Secret(Box<MetricLabelType>),
}

/// Static schema of a metric declaration (`counter`, `gauge`, or `histogram`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricSchema {
    /// Canonical metric name (e.g., `"payments_tx_total"`).
    pub metric_name: String,
    /// Deterministic sorted map of label name -> static label type.
    pub labels: BTreeMap<String, MetricLabelType>,
    /// Optional explicit series cap (clamped to `HARD_MAX_SERIES_PER_METRIC`).
    pub max_series_cap: Option<u64>,
}

/// Compile-time proof that a metric schema has bounded time-series cardinality.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardinalityProof {
    /// Verified metric name.
    pub metric_name: String,
    /// Exact cardinality `|D_i|` of each label.
    pub label_cardinalities: BTreeMap<String, u64>,
    /// Exact Cartesian product `Pi |D_i|`.
    pub total_series: u64,
    /// Effective upper bound enforced (`<= HARD_MAX_SERIES_PER_METRIC`).
    pub effective_cap: u64,
}

/// Compile-time violation emitted when a metric label is unbounded, secret, or exceeds the series cap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardinalityViolation {
    /// Canonical Gift diagnostic code (`E-OBS-UNBOUNDED-CARDINALITY`, `E-OBS-CARDINALITY-PRODUCT`,
    /// or `E-OBS-SECRET-LEAK`).
    pub code: String,
    /// Metric name where the violation occurred.
    pub metric_name: String,
    /// Offending label name, if tied to a specific label.
    pub label_name: Option<String>,
    /// Concise diagnostic explanation.
    pub message: String,
    /// Actionable remediation hint.
    pub remediation: String,
}

impl fmt::Display for CardinalityViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.label_name {
            Some(label) => write!(
                f,
                "[{}] metric `{}` label `{}`: {} (hint: {})",
                self.code, self.metric_name, label, self.message, self.remediation
            ),
            None => write!(
                f,
                "[{}] metric `{}`: {} (hint: {})",
                self.code, self.metric_name, self.message, self.remediation
            ),
        }
    }
}

impl Error for CardinalityViolation {}

/// Evaluates the finite cardinality of a single `MetricLabelType` or returns a static violation.
fn evaluate_label_domain(
    metric_name: &str,
    label_name: &str,
    label_type: &MetricLabelType,
) -> Result<u64, CardinalityViolation> {
    match label_type {
        MetricLabelType::Bool => Ok(2),
        MetricLabelType::ClosedEnum { name, variants } => {
            if variants.is_empty() {
                Err(CardinalityViolation {
                    code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
                    metric_name: metric_name.to_string(),
                    label_name: Some(label_name.to_string()),
                    message: format!("closed enum `{name}` has zero variants"),
                    remediation: "define at least one unit variant on the metric label enum"
                        .to_string(),
                })
            } else {
                Ok(variants.len() as u64)
            }
        }
        MetricLabelType::BoundedIntRange { min, max } => {
            if min > max {
                return Err(CardinalityViolation {
                    code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
                    metric_name: metric_name.to_string(),
                    label_name: Some(label_name.to_string()),
                    message: format!("invalid integer range {min}..={max} (min > max)"),
                    remediation: "specify a valid non-empty closed integer range min <= max"
                        .to_string(),
                });
            }
            let span = i128::from(*max) - i128::from(*min) + 1;
            u64::try_from(span).map_err(|_| CardinalityViolation {
                code: ERR_OBS_CARDINALITY_PRODUCT.to_string(),
                metric_name: metric_name.to_string(),
                label_name: Some(label_name.to_string()),
                message: format!("integer range {min}..={max} exceeds u64 domain bound"),
                remediation: "bucket values into a closed enum or smaller bounded range"
                    .to_string(),
            })
        }
        MetricLabelType::BoundedDomain { name, max_values } => {
            if *max_values == 0 {
                Err(CardinalityViolation {
                    code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
                    metric_name: metric_name.to_string(),
                    label_name: Some(label_name.to_string()),
                    message: format!("@cardinality(max=0) on `{name}` is invalid"),
                    remediation: "set @cardinality(max = N) with 1 <= N <= 16384".to_string(),
                })
            } else {
                Ok(*max_values)
            }
        }
        MetricLabelType::StaticLiteralSet { values } => {
            if values.is_empty() {
                Err(CardinalityViolation {
                    code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
                    metric_name: metric_name.to_string(),
                    label_name: Some(label_name.to_string()),
                    message: "static literal label set is empty".to_string(),
                    remediation: "provide at least one static literal value".to_string(),
                })
            } else {
                Ok(values.len() as u64)
            }
        }
        MetricLabelType::Secret(_) => Err(CardinalityViolation {
            code: ERR_OBS_SECRET_LEAK.to_string(),
            metric_name: metric_name.to_string(),
            label_name: Some(label_name.to_string()),
            message: "Secret<T> is !ObsSafe and cannot be used as a metric label".to_string(),
            remediation: "remove Secret<T> from metric labels or map to a non-secret status enum"
                .to_string(),
        }),
        MetricLabelType::UnboundedText => Err(CardinalityViolation {
            code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
            metric_name: metric_name.to_string(),
            label_name: Some(label_name.to_string()),
            message: "unbounded Text is forbidden as a metric label".to_string(),
            remediation: "replace Text with a closed Enum or @cardinality(max = N) domain"
                .to_string(),
        }),
        MetricLabelType::UnboundedInt => Err(CardinalityViolation {
            code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
            metric_name: metric_name.to_string(),
            label_name: Some(label_name.to_string()),
            message: "unbounded Int is forbidden as a metric label".to_string(),
            remediation: "replace Int with a closed bucket Enum or BoundedIntRange".to_string(),
        }),
        MetricLabelType::Float64 => Err(CardinalityViolation {
            code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
            metric_name: metric_name.to_string(),
            label_name: Some(label_name.to_string()),
            message: "Float64 has unbounded cardinality and cannot be a metric label".to_string(),
            remediation: "record floats as histogram observations, not labels".to_string(),
        }),
        MetricLabelType::Uuid => Err(CardinalityViolation {
            code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
            metric_name: metric_name.to_string(),
            label_name: Some(label_name.to_string()),
            message: "Uuid has unbounded cardinality and cannot be a metric label".to_string(),
            remediation: "attach Uuid to structured trace events instead of metric labels"
                .to_string(),
        }),
        MetricLabelType::Timestamp => Err(CardinalityViolation {
            code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
            metric_name: metric_name.to_string(),
            label_name: Some(label_name.to_string()),
            message: "Timestamp has unbounded cardinality and cannot be a metric label".to_string(),
            remediation: "rely on time-series scrape timestamps rather than a Timestamp label"
                .to_string(),
        }),
        MetricLabelType::Untrusted(_) => Err(CardinalityViolation {
            code: ERR_OBS_UNBOUNDED_CARDINALITY.to_string(),
            metric_name: metric_name.to_string(),
            label_name: Some(label_name.to_string()),
            message: "Untrusted<T> cannot be used as a metric label (cardinality DoS vector)"
                .to_string(),
            remediation: "validate and classify Untrusted<T> into a closed Enum before observing"
                .to_string(),
        }),
    }
}

/// Statically verifies that all labels on `schema` belong to bounded finite non-secret domains
/// and that their Cartesian product `Pi |D_i|` fits within the configured series cap.
pub fn check_metric_cardinality(
    schema: &MetricSchema,
) -> Result<CardinalityProof, CardinalityViolation> {
    let effective_cap = schema
        .max_series_cap
        .unwrap_or(DEFAULT_MAX_SERIES_PER_METRIC)
        .min(HARD_MAX_SERIES_PER_METRIC);

    let mut label_cardinalities: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_series: u64 = 1;

    for (label_name, label_type) in &schema.labels {
        let domain_size = evaluate_label_domain(&schema.metric_name, label_name, label_type)?;
        label_cardinalities.insert(label_name.clone(), domain_size);

        let next_product = total_series.checked_mul(domain_size);
        match next_product {
            Some(prod) if prod <= effective_cap => {
                total_series = prod;
            }
            Some(prod) => {
                return Err(CardinalityViolation {
                    code: ERR_OBS_CARDINALITY_PRODUCT.to_string(),
                    metric_name: schema.metric_name.clone(),
                    label_name: Some(label_name.clone()),
                    message: format!(
                        "metric label Cartesian product {prod} exceeds cap {effective_cap}"
                    ),
                    remediation: format!(
                        "reduce label domain sizes or split metrics so Pi |D_i| <= {effective_cap}"
                    ),
                });
            }
            None => {
                return Err(CardinalityViolation {
                    code: ERR_OBS_CARDINALITY_PRODUCT.to_string(),
                    metric_name: schema.metric_name.clone(),
                    label_name: Some(label_name.clone()),
                    message: format!(
                        "metric label Cartesian product overflowed u64 (cap {effective_cap})"
                    ),
                    remediation: format!(
                        "reduce label count or domain sizes so Pi |D_i| <= {effective_cap}"
                    ),
                });
            }
        }
    }

    Ok(CardinalityProof {
        metric_name: schema.metric_name.clone(),
        label_cardinalities,
        total_series,
        effective_cap,
    })
}

// ============================================================================
// Dimension #30: W3C TraceContext 24B Automatic CPS Propagation
// ============================================================================

/// Errors returned while parsing, validating, or framing W3C TraceContext values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceContextError {
    /// `traceparent` header did not match exact 55-char W3C v00 layout.
    InvalidTraceparentFormat(String),
    /// Unsupported W3C TraceContext version (only `"00"` is accepted).
    UnsupportedVersion(String),
    /// W3C spec forbids an all-zero 128-bit `trace_id`.
    ZeroTraceId,
    /// W3C spec forbids an all-zero 64-bit `span_id`.
    ZeroSpanId,
    /// `GFCP` CPS frame buffer was shorter than `GFCP_CPS_HEADER_BYTES` (36 bytes).
    TruncatedCpsFrame,
    /// `GFCP` CPS frame did not start with `b"GFCP"`.
    InvalidCpsMagic,
    /// `GFCP` CPS frame carried an unsupported header version.
    UnsupportedCpsVersion(u8),
    /// `GFCP` CPS frame carried non-zero reserved header bytes.
    NonZeroCpsReserved(u16),
}

impl fmt::Display for TraceContextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTraceparentFormat(msg) => write!(f, "invalid W3C traceparent: {msg}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported W3C traceparent version `{v}`"),
            Self::ZeroTraceId => write!(f, "W3C trace_id must not be all zeros"),
            Self::ZeroSpanId => write!(f, "W3C span_id must not be all zeros"),
            Self::TruncatedCpsFrame => {
                write!(
                    f,
                    "CPS frame shorter than {GFCP_CPS_HEADER_BYTES}-byte GFCP header"
                )
            }
            Self::InvalidCpsMagic => write!(f, "CPS frame missing GFCP magic header"),
            Self::UnsupportedCpsVersion(v) => write!(f, "unsupported GFCP header version {v}"),
            Self::NonZeroCpsReserved(r) => {
                write!(f, "non-zero GFCP reserved header bytes: 0x{r:04x}")
            }
        }
    }
}

impl Error for TraceContextError {}

/// Pure `Copy` W3C TraceContext Level 1 representation (`24B` core identity + `1B` flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct W3cTraceContext {
    /// 128-bit W3C trace identifier (must be non-zero).
    pub trace_id: [u8; 16],
    /// 64-bit W3C parent/current span identifier (must be non-zero).
    pub span_id: [u8; 8],
    /// 8-bit W3C trace flags (`0x01` = sampled).
    pub trace_flags: u8,
}

/// Decoded trace metadata when resuming a persisted `PersistedCps`/`GFCP` continuation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpsResumedTrace {
    /// Newly active child trace context (`same trace_id`, fresh `span_id`).
    pub active_ctx: W3cTraceContext,
    /// Prior span ID captured at CPS suspension for emitting a W3C/OTel `SpanLink`.
    pub linked_yield_span_id: [u8; 8],
    /// `GFCP` yield-point identifier inside the suspended continuation.
    pub yield_point_id: u32,
}

fn decode_lower_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

fn decode_lower_hex_exact<const N: usize>(hex: &str) -> Result<[u8; N], TraceContextError> {
    let bytes = hex.as_bytes();
    if bytes.len() != N * 2 {
        return Err(TraceContextError::InvalidTraceparentFormat(format!(
            "expected {} lowercase hex chars, got {}",
            N * 2,
            bytes.len()
        )));
    }
    let mut out = [0u8; N];
    for i in 0..N {
        let hi = decode_lower_hex_nibble(bytes[i * 2]).ok_or_else(|| {
            TraceContextError::InvalidTraceparentFormat("non-lowercase-hex character".to_string())
        })?;
        let lo = decode_lower_hex_nibble(bytes[i * 2 + 1]).ok_or_else(|| {
            TraceContextError::InvalidTraceparentFormat("non-lowercase-hex character".to_string())
        })?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn encode_lower_hex(bytes: &[u8], out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
}

impl W3cTraceContext {
    /// Constructs and validates a `W3cTraceContext` (rejects all-zero `trace_id` or `span_id`).
    pub fn new(
        trace_id: [u8; 16],
        span_id: [u8; 8],
        trace_flags: u8,
    ) -> Result<Self, TraceContextError> {
        let ctx = Self {
            trace_id,
            span_id,
            trace_flags,
        };
        ctx.validate()?;
        Ok(ctx)
    }

    /// Verifies W3C non-zero invariants on `trace_id` and `span_id`.
    pub fn validate(&self) -> Result<(), TraceContextError> {
        if self.trace_id == [0u8; 16] {
            return Err(TraceContextError::ZeroTraceId);
        }
        if self.span_id == [0u8; 8] {
            return Err(TraceContextError::ZeroSpanId);
        }
        Ok(())
    }

    /// Returns `true` if the W3C sampled flag (`0x01`) is set.
    pub fn is_sampled(&self) -> bool {
        (self.trace_flags & W3C_TRACE_FLAG_SAMPLED) != 0
    }

    /// Packs the core 24-byte trace identity (`trace_id[16] || span_id[8]`).
    pub fn to_24b_core_bytes(&self) -> [u8; W3C_TRACE_CORE_BYTES] {
        let mut out = [0u8; W3C_TRACE_CORE_BYTES];
        out[..16].copy_from_slice(&self.trace_id);
        out[16..24].copy_from_slice(&self.span_id);
        out
    }

    /// Parses a strict W3C TraceContext v00 `traceparent` header:
    /// `"00-<32 lowercase hex>-<16 lowercase hex>-<2 lowercase hex>"`.
    pub fn parse_traceparent(header: &str) -> Result<Self, TraceContextError> {
        if header.len() != W3C_TRACEPARENT_LEN {
            return Err(TraceContextError::InvalidTraceparentFormat(format!(
                "expected length {W3C_TRACEPARENT_LEN}, got {}",
                header.len()
            )));
        }
        let bytes = header.as_bytes();
        if bytes[2] != b'-' || bytes[35] != b'-' || bytes[52] != b'-' {
            return Err(TraceContextError::InvalidTraceparentFormat(
                "missing '-' field delimiters".to_string(),
            ));
        }

        let version = &header[0..2];
        if version != "00" {
            return Err(TraceContextError::UnsupportedVersion(version.to_string()));
        }

        let trace_id: [u8; 16] = decode_lower_hex_exact(&header[3..35])?;
        let span_id: [u8; 8] = decode_lower_hex_exact(&header[36..52])?;
        let flags_arr: [u8; 1] = decode_lower_hex_exact(&header[53..55])?;

        Self::new(trace_id, span_id, flags_arr[0])
    }

    /// Formats this context as a canonical 55-character W3C v00 `traceparent` header.
    pub fn to_traceparent(&self) -> String {
        let mut out = String::with_capacity(W3C_TRACEPARENT_LEN);
        out.push_str("00-");
        encode_lower_hex(&self.trace_id, &mut out);
        out.push('-');
        encode_lower_hex(&self.span_id, &mut out);
        out.push('-');
        encode_lower_hex(&[self.trace_flags], &mut out);
        out
    }

    /// Formats a SQLCommenter annotation for `Db.Tx` propagation: `/*traceparent='00-...'*/`.
    pub fn to_sqlcommenter(&self) -> String {
        format!("/*traceparent='{}'*/", self.to_traceparent())
    }

    /// Derives a child span preserving `trace_id` and `trace_flags` with a fresh non-zero `span_id`.
    pub fn derive_child_span(&self, child_span_id: [u8; 8]) -> Result<Self, TraceContextError> {
        self.validate()?;
        Self::new(self.trace_id, child_span_id, self.trace_flags)
    }
}

/// Prepends the canonical 36-byte `GFCP` trace header carrying the 24-byte W3C TraceContext
/// identity (`trace_id` + `span_id`), `trace_flags`, and `yield_point_id` onto a serialized
/// `PersistedCps` payload.
pub fn inject_cps_trace_header(
    ctx: W3cTraceContext,
    yield_point_id: u32,
    cps_payload: &[u8],
) -> Result<Vec<u8>, TraceContextError> {
    ctx.validate()?;

    let mut frame = Vec::with_capacity(GFCP_CPS_HEADER_BYTES + cps_payload.len());
    frame.extend_from_slice(GFCP_MAGIC);
    frame.push(GFCP_VERSION);
    frame.push(ctx.trace_flags);
    frame.extend_from_slice(&0u16.to_le_bytes());
    frame.extend_from_slice(&ctx.to_24b_core_bytes());
    frame.extend_from_slice(&yield_point_id.to_le_bytes());
    frame.extend_from_slice(cps_payload);
    Ok(frame)
}

/// Extracts and validates the `W3cTraceContext`, `yield_point_id`, and zero-copy payload slice
/// from a `GFCP`-framed `PersistedCps` buffer.
pub fn extract_cps_trace_header(
    frame: &[u8],
) -> Result<(W3cTraceContext, u32, &[u8]), TraceContextError> {
    if frame.len() < GFCP_CPS_HEADER_BYTES {
        return Err(TraceContextError::TruncatedCpsFrame);
    }
    if &frame[0..4] != GFCP_MAGIC {
        return Err(TraceContextError::InvalidCpsMagic);
    }
    let version = frame[4];
    if version != GFCP_VERSION {
        return Err(TraceContextError::UnsupportedCpsVersion(version));
    }
    let trace_flags = frame[5];
    let reserved = u16::from_le_bytes([frame[6], frame[7]]);
    if reserved != 0 {
        return Err(TraceContextError::NonZeroCpsReserved(reserved));
    }

    let mut trace_id = [0u8; 16];
    trace_id.copy_from_slice(&frame[8..24]);
    let mut span_id = [0u8; 8];
    span_id.copy_from_slice(&frame[24..32]);

    let yield_point_id = u32::from_le_bytes([frame[32], frame[33], frame[34], frame[35]]);
    let ctx = W3cTraceContext::new(trace_id, span_id, trace_flags)?;
    let payload = &frame[GFCP_CPS_HEADER_BYTES..];

    Ok((ctx, yield_point_id, payload))
}

/// Resumes a `GFCP`-framed `PersistedCps` buffer by minting a child span linked back to the
/// suspended yield span (`SpanLink`).
pub fn resume_cps_with_child_span(
    frame: &[u8],
    new_span_id: [u8; 8],
) -> Result<(CpsResumedTrace, &[u8]), TraceContextError> {
    let (yield_ctx, yield_point_id, payload) = extract_cps_trace_header(frame)?;
    let active_ctx = yield_ctx.derive_child_span(new_span_id)?;
    Ok((
        CpsResumedTrace {
            active_ctx,
            linked_yield_span_id: yield_ctx.span_id,
            yield_point_id,
        },
        payload,
    ))
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_spans() -> Vec<GftSpanEntry> {
        vec![
            GftSpanEntry {
                gift_file: "src/ledger.gift".to_string(),
                gift_line: 14,
                gift_col: 5,
                gift_symbol: "ledger::transfer".to_string(),
                rust_file: "target/gen/ledger.rs".to_string(),
                rust_line: 102,
                rust_col: 9,
                rust_symbol: "gift_gen::ledger::transfer::h0123456789abcdef".to_string(),
                zone: ObsExecutionZone::ZoneA,
                role: SpanSymbolRole::UserCode,
            },
            GftSpanEntry {
                gift_file: "src/ledger.gift".to_string(),
                gift_line: 22,
                gift_col: 5,
                gift_symbol: "ledger::settle_cps".to_string(),
                rust_file: "target/gen/ledger.rs".to_string(),
                rust_line: 148,
                rust_col: 9,
                rust_symbol: "gift_gen::ledger::settle_cps".to_string(),
                zone: ObsExecutionZone::ZoneB,
                role: SpanSymbolRole::CpsResume,
            },
            GftSpanEntry {
                gift_file: "src/ledger.gift".to_string(),
                gift_line: 23,
                gift_col: 1,
                gift_symbol: "runtime::cps_trampoline".to_string(),
                rust_file: "target/gen/ledger.rs".to_string(),
                rust_line: 160,
                rust_col: 1,
                rust_symbol: "gift_rt::cps_trampoline".to_string(),
                zone: ObsExecutionZone::ZoneB,
                role: SpanSymbolRole::RuntimeGlue,
            },
        ]
    }

    #[test]
    fn test_dim27_dwarf_line_map_and_dap_proxy_roundtrip() {
        let spans = sample_spans();
        let line_map = build_dwarf_line_map(&spans);

        assert_eq!(line_map.file_table.get("src/ledger.gift"), Some(&1));
        assert_eq!(line_map.mappings.len(), 3);
        assert!(
            line_map
                .dwarf_loc_directives
                .contains(".file 1 \"src/ledger.gift\"")
        );
        assert!(line_map.dwarf_loc_directives.contains(".loc 1 14 5"));
        assert!(!line_map.line_program_bytes.is_empty());

        // IDE breakpoint in .gift -> generated .rs
        let bp_resp = translate_dap_location(
            &line_map,
            &DapTranslateRequest {
                direction: DapDirection::GiftToRust,
                file: "src/ledger.gift".to_string(),
                line: 14,
                col: Some(5),
            },
        )
        .expect("exact GiftToRust breakpoint translation should succeed");
        assert_eq!(bp_resp.file, "target/gen/ledger.rs");
        assert_eq!(bp_resp.line, 102);
        assert_eq!(bp_resp.gift_symbol, "ledger::transfer");
        assert!(!bp_resp.auto_step_over);
        assert!(bp_resp.exact_line_match);

        // lldb stop event on a generated glue frame -> auto_step_over = true
        let glue_resp = translate_dap_location(
            &line_map,
            &DapTranslateRequest {
                direction: DapDirection::RustToGift,
                file: "target/gen/ledger.rs".to_string(),
                line: 160,
                col: None,
            },
        )
        .expect("glue frame translation should succeed");
        assert!(glue_resp.auto_step_over);
        assert_eq!(glue_resp.gift_symbol, "runtime::cps_trampoline");

        // Nearest enclosing line fallback when lldb stops mid-statement
        let nearest = translate_dap_location(
            &line_map,
            &DapTranslateRequest {
                direction: DapDirection::RustToGift,
                file: "target/gen/ledger.rs".to_string(),
                line: 110,
                col: None,
            },
        )
        .expect("enclosing line lookup should succeed");
        assert_eq!(nearest.line, 14);
        assert!(!nearest.exact_line_match);
    }

    #[test]
    fn test_dim28_flamegraph_demangler_and_glue_collapse() {
        let spans = sample_spans();
        let folded = "\
main;gift_rt::cps_trampoline;gift_gen::ledger::transfer::h0123456789abcdef 42
main;gift_gen::ledger::transfer::hdeadbeefcafebabe 8
main;gift_gen::ledger::settle_cps 15
";

        let out = demangle_folded_stack(folded, &spans, true)
            .expect("valid folded stack should demangle");
        assert_eq!(out.total_samples, 65);
        assert_eq!(out.collapsed_glue_frames, 1);
        assert_eq!(out.restored_frames, 3);
        assert!(
            out.folded_output
                .contains("main;ledger::transfer [ZoneA] 50\n")
        );
        assert!(
            out.folded_output
                .contains("main;ledger::settle_cps [ZoneB] 15\n")
        );
        assert_eq!(out.leaf_samples_by_zone.get("ZoneA"), Some(&50));
        assert_eq!(out.leaf_samples_by_zone.get("ZoneB"), Some(&15));
    }

    #[test]
    fn test_dim28_pgo_bolt_pipeline_generation() {
        let cfg = PgoBuildConfig {
            binary_name: "gift-node".to_string(),
            target_triple: "x86_64-unknown-linux-gnu".to_string(),
            profile_dir: "target/pgo-data".to_string(),
            workload_args: vec!["--bench-replay".to_string(), "1000".to_string()],
            enable_bolt: true,
        };

        let plan = generate_pgo_bolt_pipeline(&cfg).expect("valid PGO+BOLT config should succeed");
        assert_eq!(plan.stages.len(), 7);
        assert_eq!(plan.stages[0].name, "pgo_instrument_build");
        assert_eq!(plan.stages[2].program, "llvm-profdata");
        assert!(
            plan.stages[3]
                .env
                .get("RUSTFLAGS")
                .expect("RUSTFLAGS present")
                .contains("-Wl,--emit-relocs")
        );
        assert_eq!(plan.stages[6].program, "llvm-bolt");
        assert!(plan.final_binary_path.ends_with(".bolt"));

        // Reject shell injection metacharacters
        let bad_cfg = PgoBuildConfig {
            binary_name: "gift;rm -rf /".to_string(),
            ..cfg
        };
        assert!(matches!(
            generate_pgo_bolt_pipeline(&bad_cfg),
            Err(DebugObsError::InvalidPgoConfig { .. })
        ));
    }

    #[test]
    fn test_dim29_metric_cardinality_guard_accepts_bounded_and_rejects_unbounded_or_secret() {
        let mut ok_labels = BTreeMap::new();
        ok_labels.insert("is_retry".to_string(), MetricLabelType::Bool);
        ok_labels.insert(
            "status".to_string(),
            MetricLabelType::ClosedEnum {
                name: "TxStatus".to_string(),
                variants: BTreeSet::from([
                    "Ok".to_string(),
                    "Declined".to_string(),
                    "Timeout".to_string(),
                ]),
            },
        );
        ok_labels.insert(
            "http_class".to_string(),
            MetricLabelType::BoundedIntRange { min: 1, max: 5 },
        );

        let ok_schema = MetricSchema {
            metric_name: "ledger_tx_total".to_string(),
            labels: ok_labels,
            max_series_cap: None,
        };
        let proof = check_metric_cardinality(&ok_schema).expect("bounded schema must pass");
        assert_eq!(proof.total_series, 2 * 3 * 5);
        assert_eq!(proof.effective_cap, DEFAULT_MAX_SERIES_PER_METRIC);

        // Reject UnboundedText
        let mut text_labels = BTreeMap::new();
        text_labels.insert("account_id".to_string(), MetricLabelType::UnboundedText);
        let text_err = check_metric_cardinality(&MetricSchema {
            metric_name: "bad_text_metric".to_string(),
            labels: text_labels,
            max_series_cap: None,
        })
        .expect_err("UnboundedText must fail");
        assert_eq!(text_err.code, ERR_OBS_UNBOUNDED_CARDINALITY);

        // Reject UnboundedInt
        let mut int_labels = BTreeMap::new();
        int_labels.insert("user_seq".to_string(), MetricLabelType::UnboundedInt);
        let int_err = check_metric_cardinality(&MetricSchema {
            metric_name: "bad_int_metric".to_string(),
            labels: int_labels,
            max_series_cap: None,
        })
        .expect_err("UnboundedInt must fail");
        assert_eq!(int_err.code, ERR_OBS_UNBOUNDED_CARDINALITY);

        // Reject Secret<Bool> even though inner Bool is finite
        let mut secret_labels = BTreeMap::new();
        secret_labels.insert(
            "api_flag".to_string(),
            MetricLabelType::Secret(Box::new(MetricLabelType::Bool)),
        );
        let secret_err = check_metric_cardinality(&MetricSchema {
            metric_name: "bad_secret_metric".to_string(),
            labels: secret_labels,
            max_series_cap: None,
        })
        .expect_err("Secret<T> must fail with E-OBS-SECRET-LEAK");
        assert_eq!(secret_err.code, ERR_OBS_SECRET_LEAK);

        // Reject Cartesian product explosion across finite domains
        let mut prod_labels = BTreeMap::new();
        prod_labels.insert(
            "region".to_string(),
            MetricLabelType::BoundedDomain {
                name: "Region".to_string(),
                max_values: 64,
            },
        );
        prod_labels.insert(
            "shard".to_string(),
            MetricLabelType::BoundedIntRange { min: 0, max: 31 },
        );
        let prod_err = check_metric_cardinality(&MetricSchema {
            metric_name: "exploded_product".to_string(),
            labels: prod_labels,
            max_series_cap: Some(1_024),
        })
        .expect_err("64 * 32 = 2048 > 1024 must fail");
        assert_eq!(prod_err.code, ERR_OBS_CARDINALITY_PRODUCT);
    }

    #[test]
    fn test_dim30_w3c_traceparent_and_gfcp_cps_propagation() {
        let header = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        let ctx = W3cTraceContext::parse_traceparent(header)
            .expect("canonical W3C traceparent should parse");
        assert_eq!(ctx.to_traceparent(), header);
        assert!(ctx.is_sampled());
        assert_eq!(ctx.to_24b_core_bytes().len(), W3C_TRACE_CORE_BYTES);
        assert_eq!(
            ctx.to_sqlcommenter(),
            "/*traceparent='00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01'*/"
        );

        // Reject all-zero trace_id and span_id per W3C spec
        assert_eq!(
            W3cTraceContext::parse_traceparent(
                "00-00000000000000000000000000000000-00f067aa0ba902b7-01"
            ),
            Err(TraceContextError::ZeroTraceId)
        );
        assert_eq!(
            W3cTraceContext::parse_traceparent(
                "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01"
            ),
            Err(TraceContextError::ZeroSpanId)
        );

        // Inject into PersistedCps / GFCP frame and resume with child span
        let payload = b"persisted_cps_state_cbor_bytes";
        let framed =
            inject_cps_trace_header(ctx, 7, payload).expect("GFCP header injection should succeed");
        assert_eq!(framed.len(), GFCP_CPS_HEADER_BYTES + payload.len());
        assert_eq!(&framed[0..4], GFCP_MAGIC);

        let (extracted_ctx, yield_id, extracted_payload) =
            extract_cps_trace_header(&framed).expect("GFCP header extraction should succeed");
        assert_eq!(extracted_ctx, ctx);
        assert_eq!(yield_id, 7);
        assert_eq!(extracted_payload, payload);

        let child_span = [0xaa, 0xbb, 0xcc, 0xdd, 0x11, 0x22, 0x33, 0x44];
        let (resumed, resumed_payload) =
            resume_cps_with_child_span(&framed, child_span).expect("CPS resume should succeed");
        assert_eq!(resumed.active_ctx.trace_id, ctx.trace_id);
        assert_eq!(resumed.active_ctx.span_id, child_span);
        assert_eq!(resumed.linked_yield_span_id, ctx.span_id);
        assert_eq!(resumed.yield_point_id, 7);
        assert_eq!(resumed_payload, payload);
    }
}
