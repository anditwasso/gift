// SPDX-License-Identifier: MPL-2.0
// @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
#![forbid(unsafe_code)]

//! Bidirectional `.gift` <-> Rust-0 SourceMap and Production Stack-Trace / Flamegraph Remapper.
//!
//! Maintains canonically sorted [`SpanMapping`] entries linking `.gift` source locations
//! and symbols to lowered Rust-0 locations and symbols, with:
//! - Deterministic `binary_search` / `BTreeMap`-indexed bidirectional lookups;
//! - Self-contained RFC 8259 / canonical JSON serialization and deserialization using `std` only;
//! - Production Rust panic backtrace remapping (`panicked at ...` and `at file:line:col` frames);
//! - `perf` / `samply` folded flamegraph stack remapping with deterministic sample aggregation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// Canonical schema version string for serialized Gift bidirectional sourcemaps.
pub const SCHEMA_VERSION: &str = "gift-sourcemap-v1";

/// A single bidirectional mapping between a `.gift` source span/symbol and its
/// lowered Rust-0 file/line/symbol.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SpanMapping {
    pub gift_file: String,
    pub gift_line: usize,
    pub gift_col: usize,
    pub gift_symbol: String,
    pub rust_file: String,
    pub rust_line: usize,
    pub rust_symbol: String,
}

/// Deterministic bidirectional sourcemap between `.gift` sources and Rust-0 output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BidirectionalSourceMap {
    pub schema_version: String, // "gift-sourcemap-v1"
    pub mappings: Vec<SpanMapping>,
}

impl Default for BidirectionalSourceMap {
    fn default() -> Self {
        Self::new()
    }
}

impl BidirectionalSourceMap {
    /// Creates an empty [`BidirectionalSourceMap`] tagged with [`SCHEMA_VERSION`].
    pub fn new() -> Self {
        Self {
            schema_version: String::from(SCHEMA_VERSION),
            mappings: Vec::new(),
        }
    }

    /// Inserts a [`SpanMapping`] while maintaining deterministic sorted order
    /// and deduplicating identical entries via `binary_search`.
    pub fn insert(&mut self, mapping: SpanMapping) {
        match self.mappings.binary_search(&mapping) {
            Ok(_) => {}
            Err(idx) => self.mappings.insert(idx, mapping),
        }
    }

    /// Looks up the original `.gift` [`SpanMapping`] corresponding to a Rust-0
    /// `(rust_file, rust_line)` location using a `BTreeMap` index.
    pub fn lookup_gift_from_rust(&self, rust_file: &str, rust_line: usize) -> Option<&SpanMapping> {
        let index = build_rust_location_index(&self.mappings);
        lookup_rust_location_in_index(&index, rust_file, rust_line)
    }

    /// Looks up the lowered Rust-0 [`SpanMapping`] corresponding to a `.gift`
    /// `(gift_file, gift_line)` location using `binary_search` (`partition_point`)
    /// over the canonically sorted mapping vector.
    pub fn lookup_rust_from_gift(&self, gift_file: &str, gift_line: usize) -> Option<&SpanMapping> {
        let idx = self
            .mappings
            .partition_point(|m| (m.gift_file.as_str(), m.gift_line) < (gift_file, gift_line));
        if let Some(candidate) = self.mappings.get(idx) {
            if candidate.gift_file == gift_file && candidate.gift_line == gift_line {
                return Some(candidate);
            }
        }
        // Fallback for manually constructed unsorted instances via BTreeMap index.
        if !self.mappings.is_sorted() {
            let mut by_gift: BTreeMap<(&str, usize), &SpanMapping> = BTreeMap::new();
            for mapping in &self.mappings {
                by_gift
                    .entry((mapping.gift_file.as_str(), mapping.gift_line))
                    .or_insert(mapping);
            }
            return by_gift.get(&(gift_file, gift_line)).copied();
        }
        None
    }

    /// Serializes this sourcemap to deterministic canonical JSON (lexicographically
    /// sorted object keys, sorted and deduplicated mappings, RFC 8259 string escaping).
    pub fn to_canonical_json(&self) -> Result<String, String> {
        if self.schema_version.is_empty() {
            return Err(String::from("schema_version must not be empty"));
        }

        let canonical_mappings: BTreeSet<&SpanMapping> = self.mappings.iter().collect();
        let mut out = String::with_capacity(64 + canonical_mappings.len() * 160);
        out.push_str("{\"mappings\":[");

        for (idx, mapping) in canonical_mappings.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str("{\"gift_col\":");
            let _ = write!(out, "{}", mapping.gift_col);
            out.push_str(",\"gift_file\":");
            push_json_string(&mut out, &mapping.gift_file);
            out.push_str(",\"gift_line\":");
            let _ = write!(out, "{}", mapping.gift_line);
            out.push_str(",\"gift_symbol\":");
            push_json_string(&mut out, &mapping.gift_symbol);
            out.push_str(",\"rust_file\":");
            push_json_string(&mut out, &mapping.rust_file);
            out.push_str(",\"rust_line\":");
            let _ = write!(out, "{}", mapping.rust_line);
            out.push_str(",\"rust_symbol\":");
            push_json_string(&mut out, &mapping.rust_symbol);
            out.push('}');
        }

        out.push_str("],\"schema_version\":");
        push_json_string(&mut out, &self.schema_version);
        out.push('}');
        Ok(out)
    }

    /// Parses a [`BidirectionalSourceMap`] from JSON, validating the schema version
    /// and restoring canonical sorted order.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut parser = JsonParser::new(json);
        let root = parser.parse_value()?;
        parser.skip_whitespace();
        if !parser.is_eof() {
            return Err(format!(
                "unexpected trailing input at byte offset {}",
                parser.pos
            ));
        }

        let obj = match root {
            JsonValue::Object(map) => map,
            _ => return Err(String::from("sourcemap root must be a JSON object")),
        };

        let schema_version = match obj.get("schema_version") {
            Some(JsonValue::String(s)) => s.clone(),
            Some(_) => return Err(String::from("schema_version must be a JSON string")),
            None => return Err(String::from("missing required field 'schema_version'")),
        };
        if schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported schema_version '{schema_version}', expected '{SCHEMA_VERSION}'"
            ));
        }

        let raw_mappings = match obj.get("mappings") {
            Some(JsonValue::Array(items)) => items,
            Some(_) => return Err(String::from("mappings must be a JSON array")),
            None => return Err(String::from("missing required field 'mappings'")),
        };

        let mut result = Self::new();
        for (idx, item) in raw_mappings.iter().enumerate() {
            let entry = match item {
                JsonValue::Object(map) => map,
                _ => {
                    return Err(format!("mappings[{idx}] must be a JSON object"));
                }
            };
            let mapping = SpanMapping {
                gift_file: extract_string(entry, "gift_file", idx)?,
                gift_line: extract_usize(entry, "gift_line", idx)?,
                gift_col: extract_usize(entry, "gift_col", idx)?,
                gift_symbol: extract_string(entry, "gift_symbol", idx)?,
                rust_file: extract_string(entry, "rust_file", idx)?,
                rust_line: extract_usize(entry, "rust_line", idx)?,
                rust_symbol: extract_string(entry, "rust_symbol", idx)?,
            };
            result.insert(mapping);
        }

        Ok(result)
    }
}

/// Remaps a Rust panic message and stack backtrace back to original `.gift`
/// file:line:col locations and `.gift` symbol names, leaving unmapped external
/// and standard-library frames untouched.
pub fn remap_panic_backtrace(map: &BidirectionalSourceMap, raw_backtrace: &str) -> String {
    if raw_backtrace.is_empty() {
        return String::new();
    }

    let loc_index = build_rust_location_index(&map.mappings);
    let sym_index = build_rust_symbol_index(&map.mappings);

    let has_trailing_newline = raw_backtrace.ends_with('\n');
    let raw_lines: Vec<&str> = raw_backtrace.lines().collect();
    let mut out_lines: Vec<String> = Vec::with_capacity(raw_lines.len());

    for line in raw_lines {
        if let Some(remapped_panic) = remap_panicked_at_line(line, &loc_index, &sym_index) {
            out_lines.push(remapped_panic);
            continue;
        }

        if let Some((remapped_at, matched_mapping)) = remap_at_location_line(line, &loc_index) {
            if let Some(prev) = out_lines.last_mut() {
                if let Some(rewritten_prev) =
                    rewrite_numbered_frame_symbol(prev, &matched_mapping.gift_symbol)
                {
                    *prev = rewritten_prev;
                }
            }
            out_lines.push(remapped_at);
            continue;
        }

        if let Some(remapped_frame) = remap_numbered_frame_line(line, &loc_index, &sym_index) {
            out_lines.push(remapped_frame);
            continue;
        }

        out_lines.push(String::from(line));
    }

    let mut result = out_lines.join("\n");
    if has_trailing_newline {
        result.push('\n');
    }
    result
}

/// Remaps `perf` / `samply` folded flamegraph stacks (`frame_a;frame_b;rust_fn 1250`),
/// rewriting any mapped `rust_symbol` into `gift_symbol (gift_file:gift_line)` and
/// aggregating sample counts deterministically in lexicographical stack order.
pub fn remap_folded_flamegraph(map: &BidirectionalSourceMap, folded_stacks: &str) -> String {
    if folded_stacks.is_empty() {
        return String::new();
    }

    let sym_index = build_rust_symbol_index(&map.mappings);
    let mut aggregated: BTreeMap<String, u64> = BTreeMap::new();

    for raw_line in folded_stacks.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Some((stack_part, count_part)) = split_folded_line(trimmed) else {
            continue;
        };
        let Ok(count) = count_part.parse::<u64>() else {
            continue;
        };

        let mut remapped_frames = String::with_capacity(stack_part.len() + 32);
        for (idx, frame) in stack_part.split(';').enumerate() {
            if idx > 0 {
                remapped_frames.push(';');
            }
            if let Some(mapping) = resolve_rust_symbol(&sym_index, frame) {
                let _ = write!(
                    remapped_frames,
                    "{} ({}:{})",
                    mapping.gift_symbol, mapping.gift_file, mapping.gift_line
                );
            } else {
                remapped_frames.push_str(frame);
            }
        }

        let entry = aggregated.entry(remapped_frames).or_insert(0);
        *entry = entry.saturating_add(count);
    }

    let mut output = String::new();
    for (idx, (stack, total)) in aggregated.iter().enumerate() {
        if idx > 0 {
            output.push('\n');
        }
        let _ = write!(output, "{stack} {total}");
    }
    output
}

// ---------------------------------------------------------------------------
// BTreeMap Index Builders & Path / Symbol Resolution Helpers
// ---------------------------------------------------------------------------

struct RustLocationIndex<'a> {
    exact: BTreeMap<(&'a str, usize), &'a SpanMapping>,
    normalized: BTreeMap<(String, usize), &'a SpanMapping>,
    by_line: BTreeMap<usize, Vec<(String, &'a SpanMapping)>>,
}

fn build_rust_location_index(mappings: &[SpanMapping]) -> RustLocationIndex<'_> {
    let mut exact: BTreeMap<(&str, usize), &SpanMapping> = BTreeMap::new();
    let mut normalized: BTreeMap<(String, usize), &SpanMapping> = BTreeMap::new();
    let mut by_line: BTreeMap<usize, Vec<(String, &SpanMapping)>> = BTreeMap::new();

    for mapping in mappings {
        exact
            .entry((mapping.rust_file.as_str(), mapping.rust_line))
            .or_insert(mapping);
        let norm = normalize_path(&mapping.rust_file);
        normalized
            .entry((norm.clone(), mapping.rust_line))
            .or_insert(mapping);
        by_line
            .entry(mapping.rust_line)
            .or_default()
            .push((norm, mapping));
    }

    RustLocationIndex {
        exact,
        normalized,
        by_line,
    }
}

fn lookup_rust_location_in_index<'a>(
    index: &RustLocationIndex<'a>,
    rust_file: &str,
    rust_line: usize,
) -> Option<&'a SpanMapping> {
    if let Some(found) = index.exact.get(&(rust_file, rust_line)) {
        return Some(*found);
    }
    let norm = normalize_path(rust_file);
    if let Some(found) = index.normalized.get(&(norm.clone(), rust_line)) {
        return Some(*found);
    }
    // Path-boundary suffix fallback (e.g. `/workspace/src/gen_raft.rs` vs `src/gen_raft.rs`).
    if let Some(candidates) = index.by_line.get(&rust_line) {
        for (stored_norm, mapping) in candidates {
            if path_matches_suffix(&norm, stored_norm) || path_matches_suffix(stored_norm, &norm) {
                return Some(*mapping);
            }
        }
    }
    None
}

fn build_rust_symbol_index(mappings: &[SpanMapping]) -> BTreeMap<&str, &SpanMapping> {
    let mut index: BTreeMap<&str, &SpanMapping> = BTreeMap::new();
    for mapping in mappings {
        index.entry(mapping.rust_symbol.as_str()).or_insert(mapping);
    }
    index
}

fn normalize_path(path: &str) -> String {
    let replaced = path.replace('\\', "/");
    let mut current = replaced.as_str();
    while let Some(stripped) = current.strip_prefix("./") {
        current = stripped;
    }
    String::from(current)
}

fn path_matches_suffix(full: &str, suffix: &str) -> bool {
    if full == suffix {
        return true;
    }
    if let Some(prefix) = full.strip_suffix(suffix) {
        return prefix.ends_with('/');
    }
    false
}

/// Resolves a possibly mangled or path-qualified Rust symbol against the `BTreeMap`
/// symbol index without linear scanning.
fn resolve_rust_symbol<'a>(
    sym_index: &BTreeMap<&str, &'a SpanMapping>,
    raw_symbol: &str,
) -> Option<&'a SpanMapping> {
    let trimmed = raw_symbol.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(found) = sym_index.get(trimmed) {
        return Some(*found);
    }

    // Attempt Rust v0 (`_R...` / `__R...`) or legacy (`_ZN...E` / `__ZN...E`) demangling.
    let demangled = if trimmed.starts_with("_R") || trimmed.starts_with("__R") {
        demangle_v0_rust_symbol(trimmed)
    } else if trimmed.starts_with("_ZN") || trimmed.starts_with("__ZN") {
        demangle_legacy_rust_symbol(trimmed)
    } else {
        None
    };

    let candidate_owned = demangled.unwrap_or_else(|| String::from(trimmed));
    let without_hash = strip_rust_hash_suffix(&candidate_owned);

    if let Some(found) = sym_index.get(without_hash) {
        return Some(*found);
    }

    // Match the final path segment after `::` (e.g. `crate::mod::fn_name`).
    if let Some((_, tail)) = without_hash.rsplit_once("::") {
        if let Some(found) = sym_index.get(tail) {
            return Some(*found);
        }
    }

    None
}

fn strip_rust_hash_suffix(symbol: &str) -> &str {
    if let Some((prefix, suffix)) = symbol.rsplit_once("::") {
        if let Some(hex_part) = suffix.strip_prefix('h') {
            if hex_part.len() == 16 && hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
                return prefix;
            }
        }
    }
    symbol
}

/// Minimal deterministic decoder for Rust legacy mangled symbols (`_ZN<len><seg>...E`).
fn demangle_legacy_rust_symbol(symbol: &str) -> Option<String> {
    let rest = symbol
        .strip_prefix("__ZN")
        .or_else(|| symbol.strip_prefix("_ZN"))?;
    let bytes = rest.as_bytes();
    let mut pos = 0;
    let mut segments: Vec<&str> = Vec::new();

    while pos < bytes.len() {
        if bytes[pos] == b'E' {
            break;
        }
        let digit_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == digit_start {
            return None;
        }
        let seg_len = rest[digit_start..pos].parse::<usize>().ok()?;
        let seg_end = pos.checked_add(seg_len)?;
        if seg_end > bytes.len() {
            return None;
        }
        segments.push(&rest[pos..seg_end]);
        pos = seg_end;
    }

    if segments.is_empty() {
        return None;
    }
    Some(segments.join("::"))
}

const MAX_V0_DEMANGLE_DEPTH: usize = 32;

/// Deterministic decoder for Rust v0 mangled symbols (RFC 2603, `_R...` / `__R...`).
///
/// Extracts canonical `::`-separated path segments for crate roots (`C`), nested paths (`N`),
/// generic instantiations (`I...E`), inherent/trait impls (`M`/`X`/`Y`), and backward-only
/// backreferences (`B<base62>`), coexisting alongside legacy `_ZN...E` demangling.
pub fn demangle_v0_rust_symbol(symbol: &str) -> Option<String> {
    let rest = symbol
        .strip_prefix("__R")
        .or_else(|| symbol.strip_prefix("_R"))?;
    // Strip optional vendor suffix (e.g. `.llvm.12345`) if present.
    let core = match rest.find('.') {
        Some(dot_idx) => &rest[..dot_idx],
        None => rest,
    };
    if core.is_empty() {
        return None;
    }
    // RFC 2603 reserves a leading decimal encoding version after `_R` for future versions (>0).
    if core.as_bytes()[0].is_ascii_digit() {
        return None;
    }

    let mut parser = V0Demangler::new(core);
    let mut segments: Vec<String> = Vec::new();
    parser.parse_path(&mut segments, 0)?;

    if segments.is_empty() {
        return None;
    }
    Some(segments.join("::"))
}

struct V0Demangler<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> V0Demangler<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_byte(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn eat(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Parses an RFC 2603 base-62 integer (`_` => 0, `<digits>_` => `val + 1`).
    fn parse_base62(&mut self) -> Option<usize> {
        if self.eat(b'_') {
            return Some(0);
        }
        let mut acc: usize = 0;
        let mut digits = 0usize;
        while let Some(b) = self.next_byte() {
            if b == b'_' {
                if digits == 0 {
                    return None;
                }
                return acc.checked_add(1);
            }
            let val = match b {
                b'0'..=b'9' => usize::from(b - b'0'),
                b'a'..=b'z' => usize::from(b - b'a') + 10,
                b'A'..=b'Z' => usize::from(b - b'A') + 36,
                _ => return None,
            };
            acc = acc.checked_mul(62)?.checked_add(val)?;
            digits += 1;
        }
        None
    }

    /// Parses a base-10 non-negative integer without leading zeros (except `"0"`).
    fn parse_decimal_usize(&mut self) -> Option<usize> {
        let start = self.pos;
        if self.peek() == Some(b'0') {
            self.pos += 1;
            return Some(0);
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        self.input[start..self.pos].parse::<usize>().ok()
    }

    /// Parses an optional disambiguator (`s<base-62-number>`).
    fn skip_opt_disambiguator(&mut self) -> Option<()> {
        if self.eat(b's') {
            let _ = self.parse_base62()?;
        }
        Some(())
    }

    /// Parses an RFC 2603 `<identifier> = [<disambiguator>] ["u"] <decimal-len> ["_"] <bytes>`.
    fn parse_identifier(&mut self) -> Option<&'a str> {
        self.skip_opt_disambiguator()?;
        let _is_punycode = self.eat(b'u');
        let len = self.parse_decimal_usize()?;
        if len > 0 {
            let _ = self.eat(b'_');
        }
        let end = self.pos.checked_add(len)?;
        if end > self.bytes.len() {
            return None;
        }
        let ident = &self.input[self.pos..end];
        self.pos = end;
        Some(ident)
    }

    /// Parses an RFC 2603 `<path>` and appends its human-readable segments into `out`.
    fn parse_path(&mut self, out: &mut Vec<String>, depth: usize) -> Option<()> {
        if depth >= MAX_V0_DEMANGLE_DEPTH {
            return None;
        }
        let tag = self.next_byte()?;
        match tag {
            b'C' => {
                let ident = self.parse_identifier()?;
                if !ident.is_empty() {
                    out.push(String::from(ident));
                }
                Some(())
            }
            b'N' => {
                let ns = self.next_byte()?;
                if !ns.is_ascii_alphabetic() {
                    return None;
                }
                self.parse_path(out, depth + 1)?;
                let ident = self.parse_identifier()?;
                if !ident.is_empty() {
                    out.push(String::from(ident));
                } else if ns == b'C' {
                    out.push(String::from("{closure}"));
                } else if ns == b'S' {
                    out.push(String::from("{shim}"));
                }
                Some(())
            }
            b'M' => {
                // Inherent impl: `M <impl-path> <type>` where `<impl-path> = [<disambiguator>] <path>`.
                self.skip_opt_disambiguator()?;
                let mut impl_crate = Vec::new();
                self.parse_path(&mut impl_crate, depth + 1)?;
                self.parse_type_into_segments(out, depth + 1)
            }
            b'X' => {
                // Trait impl: `X <impl-path> <type> <trait-path>`.
                self.skip_opt_disambiguator()?;
                let mut impl_crate = Vec::new();
                self.parse_path(&mut impl_crate, depth + 1)?;
                self.parse_type_into_segments(out, depth + 1)?;
                let mut trait_path = Vec::new();
                self.parse_path(&mut trait_path, depth + 1)
            }
            b'Y' => {
                // Trait definition: `Y <type> <trait-path>`.
                self.parse_type_into_segments(out, depth + 1)?;
                let mut trait_path = Vec::new();
                self.parse_path(&mut trait_path, depth + 1)
            }
            b'I' => {
                // Generic args: `I <path> <generic-arg>* E`.
                self.parse_path(out, depth + 1)?;
                while !self.eat(b'E') {
                    self.skip_generic_arg(depth + 1)?;
                }
                Some(())
            }
            b'B' => {
                let tag_pos = self.pos - 1;
                let target = self.parse_base62()?;
                if target >= tag_pos {
                    return None;
                }
                let saved = self.pos;
                self.pos = target;
                let res = self.parse_path(out, depth + 1);
                self.pos = saved;
                res
            }
            _ => None,
        }
    }

    /// Parses a `<type>`, appending path segments if it resolves to a named path type.
    fn parse_type_into_segments(&mut self, out: &mut Vec<String>, depth: usize) -> Option<()> {
        if depth >= MAX_V0_DEMANGLE_DEPTH {
            return None;
        }
        let b = self.peek()?;
        match b {
            b'C' | b'N' | b'M' | b'X' | b'Y' | b'I' => self.parse_path(out, depth + 1),
            b'B' => {
                let tag_pos = self.pos;
                self.pos += 1;
                let target = self.parse_base62()?;
                if target >= tag_pos {
                    return None;
                }
                let saved = self.pos;
                self.pos = target;
                let res = self.parse_type_into_segments(out, depth + 1);
                self.pos = saved;
                res
            }
            _ => self.skip_type(depth + 1),
        }
    }

    fn skip_generic_arg(&mut self, depth: usize) -> Option<()> {
        if depth >= MAX_V0_DEMANGLE_DEPTH {
            return None;
        }
        match self.peek()? {
            b'L' => {
                self.pos += 1;
                let _ = self.parse_base62()?;
                Some(())
            }
            b'K' => {
                self.pos += 1;
                self.skip_const(depth + 1)
            }
            _ => self.skip_type(depth + 1),
        }
    }

    fn skip_const(&mut self, depth: usize) -> Option<()> {
        if depth >= MAX_V0_DEMANGLE_DEPTH {
            return None;
        }
        match self.peek()? {
            b'p' => {
                self.pos += 1;
                Some(())
            }
            b'B' => {
                let tag_pos = self.pos;
                self.pos += 1;
                let target = self.parse_base62()?;
                if target >= tag_pos {
                    return None;
                }
                Some(())
            }
            _ => {
                self.skip_type(depth + 1)?;
                let _ = self.eat(b'n');
                while let Some(ch) = self.next_byte() {
                    if ch == b'_' {
                        return Some(());
                    }
                    if !ch.is_ascii_hexdigit() {
                        return None;
                    }
                }
                None
            }
        }
    }

    fn skip_type(&mut self, depth: usize) -> Option<()> {
        if depth >= MAX_V0_DEMANGLE_DEPTH {
            return None;
        }
        let b = self.peek()?;
        match b {
            b'a' | b'b' | b'c' | b'd' | b'e' | b'f' | b'h' | b'i' | b'j' | b'l' | b'm'
            | b'n' | b'o' | b'p' | b's' | b't' | b'u' | b'v' | b'x' | b'y' | b'z' => {
                self.pos += 1;
                Some(())
            }
            b'A' => {
                self.pos += 1;
                self.skip_type(depth + 1)?;
                self.skip_const(depth + 1)
            }
            b'S' | b'P' | b'O' => {
                self.pos += 1;
                self.skip_type(depth + 1)
            }
            b'R' | b'Q' => {
                self.pos += 1;
                if self.eat(b'L') {
                    let _ = self.parse_base62()?;
                }
                self.skip_type(depth + 1)
            }
            b'T' => {
                self.pos += 1;
                while !self.eat(b'E') {
                    self.skip_type(depth + 1)?;
                }
                Some(())
            }
            b'F' => {
                self.pos += 1;
                if self.eat(b'G') {
                    let _ = self.parse_base62()?;
                }
                let _ = self.eat(b'U');
                if self.eat(b'K') && !self.eat(b'C') {
                    let _ = self.parse_identifier()?;
                }
                while !self.eat(b'E') {
                    self.skip_type(depth + 1)?;
                }
                self.skip_type(depth + 1)
            }
            b'C' | b'N' | b'M' | b'X' | b'Y' | b'I' => {
                let mut ignored = Vec::new();
                self.parse_path(&mut ignored, depth + 1)
            }
            b'B' => {
                let tag_pos = self.pos;
                self.pos += 1;
                let target = self.parse_base62()?;
                if target >= tag_pos {
                    return None;
                }
                Some(())
            }
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Backtrace & Flamegraph Parsing Helpers
// ---------------------------------------------------------------------------

struct ParsedLocation<'a> {
    file: &'a str,
    line: usize,
    has_col: bool,
    end_offset: usize,
}

/// Parses a `file:line[:col]` token starting at index 0 of `input`.
fn parse_location_prefix(input: &str) -> Option<ParsedLocation<'_>> {
    // Location token ends at whitespace or trailing punctuation that cannot belong
    // to the numeric line/col suffix (such as `,`, `)`, `]`, or a trailing `:`).
    let mut token_end = input.len();
    for (idx, ch) in input.char_indices() {
        if ch.is_ascii_whitespace() || ch == ',' || ch == ')' || ch == ']' {
            token_end = idx;
            break;
        }
    }

    let mut token = &input[..token_end];
    while token.ends_with(':') {
        token = &token[..token.len() - 1];
        token_end -= 1;
    }

    let (before_last, last_seg) = token.rsplit_once(':')?;
    let last_num = last_seg.parse::<usize>().ok()?;

    // Check whether `before_last` also ends with `:<line>` (meaning `file:line:col`).
    if let Some((file_part, line_seg)) = before_last.rsplit_once(':') {
        if let Ok(line_num) = line_seg.parse::<usize>() {
            if !file_part.is_empty() {
                return Some(ParsedLocation {
                    file: file_part,
                    line: line_num,
                    has_col: true,
                    end_offset: token_end,
                });
            }
        }
    }

    if before_last.is_empty() {
        return None;
    }

    Some(ParsedLocation {
        file: before_last,
        line: last_num,
        has_col: false,
        end_offset: token_end,
    })
}

fn format_gift_location(mapping: &SpanMapping, include_col: bool) -> String {
    if include_col {
        format!(
            "{}:{}:{}",
            mapping.gift_file, mapping.gift_line, mapping.gift_col
        )
    } else {
        format!("{}:{}", mapping.gift_file, mapping.gift_line)
    }
}

fn remap_panicked_at_line(
    line: &str,
    loc_index: &RustLocationIndex<'_>,
    sym_index: &BTreeMap<&str, &SpanMapping>,
) -> Option<String> {
    let marker = "panicked at ";
    let marker_pos = line.find(marker)?;
    let after_marker_start = marker_pos + marker.len();
    let after_marker = &line[after_marker_start..];

    // Case 1: Rust 1.73+ format: `thread 'main' panicked at src/gen_raft.rs:42:9:`
    if let Some(parsed) = parse_location_prefix(after_marker) {
        if let Some(mapping) = lookup_rust_location_in_index(loc_index, parsed.file, parsed.line) {
            let mut rewritten = String::with_capacity(line.len() + 32);
            rewritten.push_str(&line[..after_marker_start]);
            rewritten.push_str(&format_gift_location(mapping, parsed.has_col));
            let remainder = &after_marker[parsed.end_offset..];
            rewritten.push_str(&replace_symbol_tokens_in_text(remainder, sym_index));
            return Some(rewritten);
        }
    }

    // Case 2: Legacy format: `thread 'main' panicked at 'msg', src/gen_raft.rs:42:9`
    if let Some(comma_rel) = after_marker.rfind(", ") {
        let loc_start = after_marker_start + comma_rel + 2;
        let loc_slice = &line[loc_start..];
        if let Some(parsed) = parse_location_prefix(loc_slice) {
            if let Some(mapping) =
                lookup_rust_location_in_index(loc_index, parsed.file, parsed.line)
            {
                let mut rewritten = String::with_capacity(line.len() + 32);
                rewritten.push_str(&line[..loc_start]);
                rewritten.push_str(&format_gift_location(mapping, parsed.has_col));
                rewritten.push_str(&loc_slice[parsed.end_offset..]);
                return Some(rewritten);
            }
        }
    }

    None
}

fn remap_at_location_line<'a>(
    line: &str,
    loc_index: &RustLocationIndex<'a>,
) -> Option<(String, &'a SpanMapping)> {
    let trimmed_start = line.trim_start();
    let indent_len = line.len() - trimmed_start.len();
    let after_at = trimmed_start.strip_prefix("at ")?;
    let parsed = parse_location_prefix(after_at)?;
    let mapping = lookup_rust_location_in_index(loc_index, parsed.file, parsed.line)?;

    let mut rewritten = String::with_capacity(line.len() + 32);
    rewritten.push_str(&line[..indent_len]);
    rewritten.push_str("at ");
    rewritten.push_str(&format_gift_location(mapping, parsed.has_col));
    rewritten.push_str(&after_at[parsed.end_offset..]);
    Some((rewritten, mapping))
}

fn remap_numbered_frame_line(
    line: &str,
    loc_index: &RustLocationIndex<'_>,
    sym_index: &BTreeMap<&str, &SpanMapping>,
) -> Option<String> {
    let (prefix_end, rest) = split_numbered_frame_prefix(line)?;

    // Support single-line format: `   0: rust_fn at src/gen_raft.rs:42:9`
    if let Some(at_rel) = rest.find(" at ") {
        let sym_part = rest[..at_rel].trim();
        let after_at = &rest[at_rel + 4..];
        if let Some(parsed) = parse_location_prefix(after_at) {
            if let Some(mapping) =
                lookup_rust_location_in_index(loc_index, parsed.file, parsed.line)
            {
                let mut rewritten = String::with_capacity(line.len() + 32);
                rewritten.push_str(&line[..prefix_end]);
                rewritten.push_str(&mapping.gift_symbol);
                rewritten.push_str(" at ");
                rewritten.push_str(&format_gift_location(mapping, parsed.has_col));
                rewritten.push_str(&after_at[parsed.end_offset..]);
                return Some(rewritten);
            }
        }
        if let Some(mapping) = resolve_rust_symbol(sym_index, sym_part) {
            let mut rewritten = String::with_capacity(line.len() + 32);
            rewritten.push_str(&line[..prefix_end]);
            rewritten.push_str(&mapping.gift_symbol);
            rewritten.push_str(&rest[at_rel..]);
            return Some(rewritten);
        }
        return None;
    }

    let mapping = resolve_rust_symbol(sym_index, rest)?;
    let mut rewritten = String::with_capacity(prefix_end + mapping.gift_symbol.len());
    rewritten.push_str(&line[..prefix_end]);
    rewritten.push_str(&mapping.gift_symbol);
    Some(rewritten)
}

fn rewrite_numbered_frame_symbol(line: &str, gift_symbol: &str) -> Option<String> {
    let (prefix_end, _rest) = split_numbered_frame_prefix(line)?;
    let mut rewritten = String::with_capacity(prefix_end + gift_symbol.len());
    rewritten.push_str(&line[..prefix_end]);
    rewritten.push_str(gift_symbol);
    Some(rewritten)
}

/// Splits a numbered backtrace frame prefix such as `"   0: "` into `(prefix_end, remainder)`.
fn split_numbered_frame_prefix(line: &str) -> Option<(usize, &str)> {
    let trimmed = line.trim_start();
    let indent_len = line.len() - trimmed.len();
    let colon_rel = trimmed.find(": ")?;
    let num_part = &trimmed[..colon_rel];
    if num_part.is_empty() || !num_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let prefix_end = indent_len + colon_rel + 2;
    Some((prefix_end, &line[prefix_end..]))
}

fn replace_symbol_tokens_in_text(
    text: &str,
    sym_index: &BTreeMap<&str, &SpanMapping>,
) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    let mut token_start: Option<usize> = None;

    for (idx, ch) in text.char_indices() {
        let is_sym_char = ch.is_ascii_alphanumeric() || ch == '_' || ch == ':';
        match (token_start, is_sym_char) {
            (None, true) => token_start = Some(idx),
            (Some(start), false) => {
                let tok = &text[start..idx];
                if let Some(mapping) = resolve_rust_symbol(sym_index, tok) {
                    out.push_str(&mapping.gift_symbol);
                } else {
                    out.push_str(tok);
                }
                out.push(ch);
                token_start = None;
            }
            (None, false) => out.push(ch),
            (Some(_), true) => {}
        }
    }

    if let Some(start) = token_start {
        let tok = &text[start..];
        if let Some(mapping) = resolve_rust_symbol(sym_index, tok) {
            out.push_str(&mapping.gift_symbol);
        } else {
            out.push_str(tok);
        }
    }

    out
}

fn split_folded_line(line: &str) -> Option<(&str, &str)> {
    let split_idx = line.rfind(|c: char| c.is_ascii_whitespace())?;
    let stack = line[..split_idx].trim_end();
    let count = line[split_idx + 1..].trim();
    if stack.is_empty() || count.is_empty() {
        return None;
    }
    Some((stack, count))
}

// ---------------------------------------------------------------------------
// Self-Contained Canonical JSON Serializer & RFC 8259 Parser (`std` only)
// ---------------------------------------------------------------------------

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

enum JsonValue {
    Other,
    Uint(u64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

struct JsonParser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_whitespace();
        let b = self
            .peek()
            .ok_or_else(|| String::from("unexpected end of JSON input"))?;
        match b {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b'0'..=b'9' => self.parse_uint().map(JsonValue::Uint),
            b't' => self.expect_literal("true").map(|()| JsonValue::Other),
            b'f' => self.expect_literal("false").map(|()| JsonValue::Other),
            b'n' => self.expect_literal("null").map(|()| JsonValue::Other),
            other => Err(format!(
                "unexpected byte '{}' at offset {}",
                other as char, self.pos
            )),
        }
    }

    fn expect_literal(&mut self, literal: &str) -> Result<(), String> {
        if self.input[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(format!("expected '{literal}' at offset {}", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // consume '{'
        let mut map: BTreeMap<String, JsonValue> = BTreeMap::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }

        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(format!("expected object key string at offset {}", self.pos));
            }
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' after key at offset {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);

            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => {
                    return Err(format!(
                        "expected ',' or '}}' in object at offset {}",
                        self.pos
                    ));
                }
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // consume '['
        let mut items: Vec<JsonValue> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }

        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => {
                    return Err(format!(
                        "expected ',' or ']' in array at offset {}",
                        self.pos
                    ));
                }
            }
        }
    }

    fn parse_uint(&mut self) -> Result<u64, String> {
        let start = self.pos;
        if self.peek() == Some(b'0') {
            self.pos += 1;
            if matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("leading zeros are invalid JSON at offset {start}"));
            }
        } else {
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        self.input[start..self.pos]
            .parse::<u64>()
            .map_err(|_| format!("invalid unsigned integer at offset {start}"))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // consume '"'
        let mut out = String::new();

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self
                    .peek()
                    .ok_or_else(|| String::from("unterminated escape sequence in JSON string"))?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code_unit = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code_unit) {
                            if !self.input[self.pos..].starts_with("\\u") {
                                return Err(format!(
                                    "missing low surrogate after high surrogate at offset {}",
                                    self.pos
                                ));
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(format!(
                                    "invalid low surrogate at offset {}",
                                    self.pos
                                ));
                            }
                            let combined = 0x10000
                                + (((u32::from(code_unit) - 0xD800) << 10)
                                    | (u32::from(low) - 0xDC00));
                            let ch = char::from_u32(combined).ok_or_else(|| {
                                String::from("invalid unicode scalar from surrogate pair")
                            })?;
                            out.push(ch);
                        } else {
                            let ch = char::from_u32(u32::from(code_unit)).ok_or_else(|| {
                                format!("invalid unicode scalar 0x{code_unit:04x}")
                            })?;
                            out.push(ch);
                        }
                    }
                    other => {
                        return Err(format!(
                            "invalid JSON escape '\\{}' at offset {}",
                            other as char, self.pos
                        ));
                    }
                }
                continue;
            }
            if b < 0x20 {
                return Err(format!(
                    "unescaped control character in JSON string at offset {}",
                    self.pos
                ));
            }
            let ch = self.input[self.pos..]
                .chars()
                .next()
                .ok_or_else(|| String::from("unterminated JSON string"))?;
            out.push(ch);
            self.pos += ch.len_utf8();
        }

        Err(String::from("unterminated JSON string"))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let end = self
            .pos
            .checked_add(4)
            .ok_or_else(|| String::from("offset overflow in unicode escape"))?;
        if end > self.bytes.len() {
            return Err(String::from("truncated \\uXXXX escape in JSON string"));
        }
        let hex = &self.input[self.pos..end];
        self.pos = end;
        u16::from_str_radix(hex, 16)
            .map_err(|_| format!("invalid hex digits '{hex}' in unicode escape"))
    }
}

fn extract_string(
    obj: &BTreeMap<String, JsonValue>,
    field: &str,
    idx: usize,
) -> Result<String, String> {
    match obj.get(field) {
        Some(JsonValue::String(s)) => Ok(s.clone()),
        Some(_) => Err(format!("mappings[{idx}].{field} must be a JSON string")),
        None => Err(format!("mappings[{idx}] missing required field '{field}'")),
    }
}

fn extract_usize(
    obj: &BTreeMap<String, JsonValue>,
    field: &str,
    idx: usize,
) -> Result<usize, String> {
    match obj.get(field) {
        Some(JsonValue::Uint(n)) => usize::try_from(*n)
            .map_err(|_| format!("mappings[{idx}].{field} overflows usize")),
        Some(_) => Err(format!(
            "mappings[{idx}].{field} must be a non-negative JSON integer"
        )),
        None => Err(format!("mappings[{idx}] missing required field '{field}'")),
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_mappings() -> Vec<SpanMapping> {
        vec![
            SpanMapping {
                gift_file: String::from("consensus/raft.gift"),
                gift_line: 19,
                gift_col: 5,
                gift_symbol: String::from("raft_vote_step"),
                rust_file: String::from("src/gen_raft.rs"),
                rust_line: 42,
                rust_symbol: String::from("raft_vote_step"),
            },
            SpanMapping {
                gift_file: String::from("net/http_frame.gift"),
                gift_line: 64,
                gift_col: 11,
                gift_symbol: String::from("http_parse_frame"),
                rust_file: String::from("src/gen_http.rs"),
                rust_line: 108,
                rust_symbol: String::from("http_parse_frame"),
            },
            SpanMapping {
                gift_file: String::from("control/pid.gift"),
                gift_line: 31,
                gift_col: 3,
                gift_symbol: String::from("pid_update_attitude"),
                rust_file: String::from("src/gen_pid.rs"),
                rust_line: 77,
                rust_symbol: String::from("pid_update_attitude"),
            },
        ]
    }

    fn build_sample_map() -> BidirectionalSourceMap {
        let mut map = BidirectionalSourceMap::new();
        for mapping in sample_mappings() {
            map.insert(mapping);
        }
        map
    }

    #[test]
    fn test_canonical_json_roundtrip_and_determinism() {
        let mut map_a = BidirectionalSourceMap::new();
        for mapping in sample_mappings() {
            map_a.insert(mapping);
        }

        let mut map_b = BidirectionalSourceMap::new();
        for mapping in sample_mappings().into_iter().rev() {
            map_b.insert(mapping);
        }

        let json_a = map_a.to_canonical_json().expect("serialize map_a");
        let json_b = map_b.to_canonical_json().expect("serialize map_b");
        assert_eq!(json_a, json_b);
        assert!(json_a.contains("\"schema_version\":\"gift-sourcemap-v1\""));

        let decoded = BidirectionalSourceMap::from_json(&json_a).expect("deserialize map");
        assert_eq!(decoded, map_a);
        assert_eq!(decoded.schema_version, SCHEMA_VERSION);
        assert_eq!(decoded.mappings.len(), 3);
    }

    #[test]
    fn test_from_json_pretty_reordered_and_validation() {
        let pretty = r#"{
            "schema_version": "gift-sourcemap-v1",
            "mappings": [
                {
                    "rust_symbol": "http_parse_frame",
                    "rust_line": 108,
                    "rust_file": "src/gen_http.rs",
                    "gift_symbol": "http_parse_frame",
                    "gift_col": 11,
                    "gift_line": 64,
                    "gift_file": "net/http_frame.gift"
                }
            ]
        }"#;
        let parsed = BidirectionalSourceMap::from_json(pretty).expect("parse pretty json");
        assert_eq!(parsed.mappings.len(), 1);
        assert_eq!(parsed.mappings[0].gift_symbol, "http_parse_frame");

        let bad_version = r#"{"schema_version":"gift-sourcemap-v99","mappings":[]}"#;
        assert!(BidirectionalSourceMap::from_json(bad_version).is_err());

        let trailing = r#"{"schema_version":"gift-sourcemap-v1","mappings":[]} extra"#;
        assert!(BidirectionalSourceMap::from_json(trailing).is_err());
    }

    #[test]
    fn test_injective_bidirectional_lookup() {
        let mut map = build_sample_map();
        // Duplicate insertion must be idempotent.
        map.insert(sample_mappings()[0].clone());
        assert_eq!(map.mappings.len(), 3);

        for expected in sample_mappings() {
            let from_gift = map
                .lookup_rust_from_gift(&expected.gift_file, expected.gift_line)
                .expect("gift -> rust lookup");
            assert_eq!(from_gift, &expected);

            let from_rust = map
                .lookup_gift_from_rust(&expected.rust_file, expected.rust_line)
                .expect("rust -> gift lookup");
            assert_eq!(from_rust, &expected);
        }

        // Normalized `./` path lookup works cleanly.
        let dot_slash = map
            .lookup_gift_from_rust("./src/gen_raft.rs", 42)
            .expect("normalized rust path lookup");
        assert_eq!(dot_slash.gift_symbol, "raft_vote_step");

        assert!(map.lookup_rust_from_gift("unknown.gift", 1).is_none());
        assert!(map.lookup_gift_from_rust("src/unknown.rs", 99).is_none());
    }

    #[test]
    fn test_remap_panic_backtrace_standard_and_mangled() {
        let map = build_sample_map();
        let raw = "\
thread 'raft-node-0' panicked at src/gen_raft.rs:42:9:
quorum invariant violated
stack backtrace:
   0: gift_gen::raft::raft_vote_step::h0123456789abcdef
             at ./src/gen_raft.rs:42:9
   1: _ZN8gift_gen16http_parse_frame17hfedcba9876543210E
             at src/gen_http.rs:108:11
   2: std::panicking::begin_panic_handler
             at /rustc/1.85.0/library/std/src/panicking.rs:645:5
";

        let remapped = remap_panic_backtrace(&map, raw);
        let expected = "\
thread 'raft-node-0' panicked at consensus/raft.gift:19:5:
quorum invariant violated
stack backtrace:
   0: raft_vote_step
             at consensus/raft.gift:19:5
   1: http_parse_frame
             at net/http_frame.gift:64:11
   2: std::panicking::begin_panic_handler
             at /rustc/1.85.0/library/std/src/panicking.rs:645:5
";
        assert_eq!(remapped, expected);
    }

    #[test]
    fn test_remap_panic_backtrace_legacy_panicked_at_format() {
        let map = build_sample_map();
        let raw = "thread 'flight-ctrl' panicked at 'attitude divergence', src/gen_pid.rs:77:13";
        let remapped = remap_panic_backtrace(&map, raw);
        assert_eq!(
            remapped,
            "thread 'flight-ctrl' panicked at 'attitude divergence', control/pid.gift:31:3"
        );
    }

    #[test]
    fn test_remap_folded_flamegraph_remapping_and_aggregation() {
        let map = build_sample_map();
        let folded = "\
runtime_poll;gift_gen::raft::raft_vote_step::h0123456789abcdef;http_parse_frame 1250
runtime_poll;raft_vote_step;gift_gen::net::http_parse_frame::h1122334455667788 250
sensor_loop;_ZN8gift_gen19pid_update_attitude17haabbccddeeff0011E 400
epoll_wait;kernel_idle 90
";

        let remapped = remap_folded_flamegraph(&map, folded);
        let expected = "\
epoll_wait;kernel_idle 90
runtime_poll;raft_vote_step (consensus/raft.gift:19);http_parse_frame (net/http_frame.gift:64) 1500
sensor_loop;pid_update_attitude (control/pid.gift:31) 400";
        assert_eq!(remapped, expected);
    }

    #[test]
    fn test_json_escaping_and_unicode_roundtrip() {
        let mut map = BidirectionalSourceMap::new();
        map.insert(SpanMapping {
            gift_file: String::from("dir/\"quoted\"\\raft.gift"),
            gift_line: 12,
            gift_col: 4,
            gift_symbol: String::from("raft_vote_step"),
            rust_file: String::from("src/gen_raft.rs"),
            rust_line: 88,
            rust_symbol: String::from("raft_vote_step"),
        });

        let json = map.to_canonical_json().expect("serialize escaped");
        let parsed = BidirectionalSourceMap::from_json(&json).expect("deserialize escaped");
        assert_eq!(parsed, map);
    }

    #[test]
    fn test_insert_maintains_strict_sorted_order() {
        let mut map = BidirectionalSourceMap::new();
        for mapping in sample_mappings().into_iter().rev() {
            map.insert(mapping);
        }
        assert!(map.mappings.is_sorted());
        assert_eq!(map.mappings[0].gift_file, "consensus/raft.gift");
        assert_eq!(map.mappings[1].gift_file, "control/pid.gift");
        assert_eq!(map.mappings[2].gift_file, "net/http_frame.gift");
    }

    #[test]
    fn test_demangle_v0_rust_symbols_and_coexistence_with_legacy() {
        // Simple crate + function.
        assert_eq!(
            demangle_v0_rust_symbol("_RNvCs1234_8gift_gen14raft_vote_step"),
            Some(String::from("gift_gen::raft_vote_step"))
        );
        // Nested module path + function.
        assert_eq!(
            demangle_v0_rust_symbol("_RNvNtCs1234_8gift_gen4raft14raft_vote_step"),
            Some(String::from("gift_gen::raft::raft_vote_step"))
        );
        // Generic instantiation (`I <path> <generic-arg>* E`).
        assert_eq!(
            demangle_v0_rust_symbol("_RINvCsabcd_8gift_gen19pid_update_attitudeyE"),
            Some(String::from("gift_gen::pid_update_attitude"))
        );
        // Inherent impl with backward backreference (`B5_` -> offset 6 = `Csabcd_8gift_gen`).
        assert_eq!(
            demangle_v0_rust_symbol("_RNvMs0_Csabcd_8gift_genNtB5_8RaftNode14raft_vote_step"),
            Some(String::from("gift_gen::RaftNode::raft_vote_step"))
        );
        // macOS double-underscore `__R` prefix and vendor suffix `.llvm.42`.
        assert_eq!(
            demangle_v0_rust_symbol("__RNvCs9z_8gift_gen16http_parse_frame.llvm.42"),
            Some(String::from("gift_gen::http_parse_frame"))
        );
        // Leading underscore disambiguation (`15__raft_vote_step` -> `_raft_vote_step`).
        assert_eq!(
            demangle_v0_rust_symbol("_RNvCs1_8gift_gen15__raft_vote_step"),
            Some(String::from("gift_gen::_raft_vote_step"))
        );
        // Reject malformed or cyclic backreference `_R` inputs cleanly without panicking.
        assert_eq!(demangle_v0_rust_symbol("_R"), None);
        assert_eq!(demangle_v0_rust_symbol("_R1C3foo"), None);
        assert_eq!(demangle_v0_rust_symbol("_RB_"), None);
        assert_eq!(demangle_v0_rust_symbol("_RNvC99foo"), None);
    }

    #[test]
    fn test_remap_backtrace_and_flamegraph_with_v0_and_legacy_symbols() {
        let map = build_sample_map();

        let backtrace = "\
thread 'worker' panicked at src/gen_raft.rs:42:9:
state divergence
stack backtrace:
   0: _RNvNtCs1234_8gift_gen4raft14raft_vote_step
   1: _RINvCsabcd_8gift_gen19pid_update_attitudeyE
   2: _ZN8gift_gen16http_parse_frame17hfedcba9876543210E
   3: _RNvNtCs99_3std9panicking11begin_panic
";
        let remapped_bt = remap_panic_backtrace(&map, backtrace);
        let expected_bt = "\
thread 'worker' panicked at consensus/raft.gift:19:5:
state divergence
stack backtrace:
   0: raft_vote_step
   1: pid_update_attitude
   2: http_parse_frame
   3: _RNvNtCs99_3std9panicking11begin_panic
";
        assert_eq!(remapped_bt, expected_bt);

        let folded = "\
runtime_poll;_RNvNtCs1234_8gift_gen4raft14raft_vote_step;_ZN8gift_gen16http_parse_frame17h1122334455667788E 300
runtime_poll;raft_vote_step;__RNvCsabcd_8gift_gen16http_parse_frame 200
sensor_loop;_RNvMs0_Csabcd_8gift_genNtB5_7PidCtrl19pid_update_attitude 150
";
        let remapped_fg = remap_folded_flamegraph(&map, folded);
        let expected_fg = "\
runtime_poll;raft_vote_step (consensus/raft.gift:19);http_parse_frame (net/http_frame.gift:64) 500
sensor_loop;pid_update_attitude (control/pid.gift:31) 150";
        assert_eq!(remapped_fg, expected_fg);
    }
}
