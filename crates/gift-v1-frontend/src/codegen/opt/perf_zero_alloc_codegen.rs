// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Extreme high-performance Rust 2024 code generation, release-profile emission,
//! and static zero-allocation hot-path auditing for Gift v1.0.

const BUF_CAP_4K: usize = 4_096;
use std::fmt::Write as _;

/// Forbidden allocation and cloning patterns inside `#[inline(always)]` hot-path functions.
const FORBIDDEN_HOT_PATH_TOKENS: [&str; 6] = [
    "Box::new",
    "Vec::new",
    "String::from",
    ".to_string()",
    ".clone()",
    "format!",
];

/// Configuration for Gift v1.0 extreme-performance Rust 2024 release builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerfProfileConfig {
    pub opt_level: u8,
    pub lto_fat: bool,
    pub codegen_units: u8,
    pub zero_alloc_hot_path: bool,
    pub inline_leaf_threshold: usize,
}

impl PerfProfileConfig {
    /// Returns the canonical extreme-performance release profile configuration.
    #[must_use]
    pub const fn extreme_release() -> Self {
        Self {
            opt_level: 3,
            lto_fat: true,
            codegen_units: 1,
            zero_alloc_hot_path: true,
            inline_leaf_threshold: 12,
        }
    }
}

impl Default for PerfProfileConfig {
    fn default() -> Self {
        Self::extreme_release()
    }
}

/// Emits a `[profile.release]` Cargo configuration block tuned for extreme throughput.
#[must_use]
pub fn emit_extreme_release_cargo_profile(cfg: &PerfProfileConfig) -> String {
    let opt_level = cfg.opt_level.min(3);
    let lto_mode = if cfg.lto_fat { "fat" } else { "thin" };
    let codegen_units = cfg.codegen_units.max(1);

    let mut out = String::with_capacity(256);
    let _ = writeln!(out, "# Gift v1.0 extreme release profile");
    let _ = writeln!(
        out,
        "# zero_alloc_hot_path = {}, inline_leaf_threshold = {}",
        cfg.zero_alloc_hot_path, cfg.inline_leaf_threshold
    );
    let _ = writeln!(out, "[profile.release]");
    let _ = writeln!(out, "opt-level = {opt_level}");
    let _ = writeln!(out, "lto = \"{lto_mode}\"");
    let _ = writeln!(out, "codegen-units = {codegen_units}");
    let _ = writeln!(out, "strip = \"symbols\"");
    let _ = writeln!(out, "panic = \"abort\"");
    out
}

/// Emits a standalone, `#![forbid(unsafe_code)]`, zero-heap-allocation, single-writer
/// `#[repr(C)]` state struct and `&mut StepScratch` double-buffered `#[inline(always)]`
/// `step_in_place(&mut self, ev: Event, scratch: &mut StepScratch)` engine using unboxed
/// fixed-point `i128` arithmetic (without blind `#[repr(align(64))]`).
#[must_use]
pub fn emit_zero_alloc_step_engine(
    design_name: &str,
    state_fields: &[(String, String)],
    events: &[(String, String)],
) -> String {
    emit_zero_alloc_step_engine_with_options(design_name, state_fields, events, false)
}

/// Emits a standalone, `#![forbid(unsafe_code)]`, zero-heap-allocation `#[repr(C)]`
/// step engine. Emits `#[repr(align(64))]` ONLY when `align_cache_line` is explicitly
/// opted in for multi-core contention lines.
#[must_use]
pub fn emit_zero_alloc_step_engine_with_options(
    design_name: &str,
    state_fields: &[(String, String)],
    events: &[(String, String)],
    align_cache_line: bool,
) -> String {
    let struct_name = sanitize_pascal_ident(design_name, "GiftDesign");
    let state_ident = format!("{struct_name}State");

    let mut normalized_fields: Vec<(String, String)> =
        Vec::with_capacity(state_fields.len().max(1));
    if state_fields.is_empty() {
        normalized_fields.push(("ledger_fixed".to_owned(), "i128".to_owned()));
    } else {
        for (idx, (raw_name, raw_ty)) in state_fields.iter().enumerate() {
            let fallback = format!("field_{idx}");
            let field_name = sanitize_snake_ident(raw_name, &fallback);
            let field_ty = map_unboxed_type(raw_ty);
            normalized_fields.push((field_name, field_ty));
        }
    }

    let mut normalized_events: Vec<(String, Option<String>)> =
        Vec::with_capacity(events.len().max(1));
    if events.is_empty() {
        normalized_events.push(("Tick".to_owned(), Some("i128".to_owned())));
    } else {
        for (idx, (raw_ev, raw_payload)) in events.iter().enumerate() {
            let fallback = format!("Event{idx}");
            let ev_name = sanitize_pascal_ident(raw_ev, &fallback);
            let trimmed_payload = raw_payload.trim();
            let payload_ty = if trimmed_payload.is_empty() || trimmed_payload == "()" {
                None
            } else {
                Some(map_unboxed_type(trimmed_payload))
            };
            normalized_events.push((ev_name, payload_ty));
        }
    }

    let primary_i128_field: Option<&str> = normalized_fields
        .iter()
        .find(|(_, ty)| ty == "i128")
        .map(|(name, _)| name.as_str());

    let mut out = String::with_capacity(BUF_CAP_4K);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "// Auto-emitted Gift v1.0 zero-allocation hot-path step engine for `{struct_name}`."
    );
    let _ = writeln!(
        out,
        "// Zero-heap #[repr(C)] state + double-buffered StepScratch + unboxed i128 math."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Fixed-point nanounit scale (10^9) for unboxed i128 arithmetic."
    );
    let _ = writeln!(out, "pub const FIXED_SCALE: i128 = 1_000_000_000;");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Result status of a single in-place state transition."
    );
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum StepStatus {{");
    let _ = writeln!(out, "    Ok = 0,");
    let _ = writeln!(out, "    Overflow = 1,");
    let _ = writeln!(out, "    Rejected = 2,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Fixed-point unboxed i128 arithmetic primitives.
    let _ = writeln!(out, "#[inline(always)]");
    let _ = writeln!(
        out,
        "pub const fn fixed_add_i128(lhs: i128, rhs: i128) -> Option<i128> {{"
    );
    let _ = writeln!(out, "    lhs.checked_add(rhs)");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[inline(always)]");
    let _ = writeln!(
        out,
        "pub const fn fixed_sub_i128(lhs: i128, rhs: i128) -> Option<i128> {{"
    );
    let _ = writeln!(out, "    lhs.checked_sub(rhs)");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[inline(always)]");
    let _ = writeln!(
        out,
        "pub const fn fixed_mul_i128(lhs: i128, rhs: i128) -> Option<i128> {{"
    );
    let _ = writeln!(out, "    match lhs.checked_mul(rhs) {{");
    let _ = writeln!(out, "        Some(prod) => prod.checked_div(FIXED_SCALE),");
    let _ = writeln!(out, "        None => None,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Single-writer #[repr(C)] state struct (opt-in align(64) only for multi-core contention).
    let _ = writeln!(out, "/// Zero-heap-allocation `#[repr(C)]` state layout.");
    let _ = writeln!(out, "#[repr(C)]");
    if align_cache_line {
        let _ = writeln!(out, "#[repr(align(64))]");
    }
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {state_ident} {{");
    for (field_name, field_ty) in &normalized_fields {
        let _ = writeln!(out, "    pub {field_name}: {field_ty},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl {state_ident} {{");
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    pub const fn zeroed() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    for (field_name, field_ty) in &normalized_fields {
        let zero_expr = zero_literal_for_type(field_ty);
        let _ = writeln!(out, "            {field_name}: {zero_expr},");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl Default for {state_ident} {{");
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    fn default() -> Self {{");
    let _ = writeln!(out, "        Self::zeroed()");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Event enum.
    let _ = writeln!(out, "/// Unboxed event payload enum for hot-path dispatch.");
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum Event {{");
    for (ev_name, payload_ty) in &normalized_events {
        match payload_ty {
            Some(ty) => {
                let _ = writeln!(out, "    {ev_name}({ty}),");
            }
            None => {
                let _ = writeln!(out, "    {ev_name},");
            }
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Double-buffered StepScratch struct.
    let _ = writeln!(
        out,
        "/// Pre-allocated double-buffered scratch space for zero-allocation stepping."
    );
    let _ = writeln!(out, "#[repr(C)]");
    if align_cache_line {
        let _ = writeln!(out, "#[repr(align(64))]");
    }
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct StepScratch {{");
    let _ = writeln!(out, "    pub next_state: {state_ident},");
    let _ = writeln!(out, "    pub delta_fixed: i128,");
    let _ = writeln!(out, "    pub step_seq: u64,");
    let _ = writeln!(out, "    pub last_status: StepStatus,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl StepScratch {{");
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            next_state: {state_ident}::zeroed(),");
    let _ = writeln!(out, "            delta_fixed: 0,");
    let _ = writeln!(out, "            step_seq: 0,");
    let _ = writeln!(out, "            last_status: StepStatus::Ok,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl Default for StepScratch {{");
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(out, "    fn default() -> Self {{");
    let _ = writeln!(out, "        Self::new()");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Double-buffered step_in_place engine method.
    let _ = writeln!(out, "impl {state_ident} {{");
    let _ = writeln!(
        out,
        "    /// Executes one deterministic transition in place using double-buffered `StepScratch`."
    );
    let _ = writeln!(out, "    #[inline(always)]");
    let _ = writeln!(
        out,
        "    pub fn step_in_place(&mut self, ev: Event, scratch: &mut StepScratch) -> StepStatus {{"
    );
    let _ = writeln!(out, "        scratch.next_state = *self;");
    let _ = writeln!(out, "        scratch.delta_fixed = 0;");
    let _ = writeln!(out, "        let delta: i128 = match ev {{");
    for (ev_name, payload_ty) in &normalized_events {
        match payload_ty.as_deref() {
            Some("i128") => {
                let _ = writeln!(out, "            Event::{ev_name}(val) => val,");
            }
            Some(
                "i64" | "i32" | "i16" | "i8" | "u64" | "u32" | "u16" | "u8" | "isize" | "usize",
            ) => {
                let _ = writeln!(out, "            Event::{ev_name}(val) => val as i128,");
            }
            Some("bool") => {
                let _ = writeln!(
                    out,
                    "            Event::{ev_name}(flag) => if flag {{ FIXED_SCALE }} else {{ 0 }},"
                );
            }
            Some(_) => {
                let _ = writeln!(out, "            Event::{ev_name}(_) => FIXED_SCALE,");
            }
            None => {
                let _ = writeln!(out, "            Event::{ev_name} => FIXED_SCALE,");
            }
        }
    }
    let _ = writeln!(out, "        }};");

    if let Some(target_field) = primary_i128_field {
        let _ = writeln!(
            out,
            "        match fixed_add_i128(scratch.next_state.{target_field}, delta) {{"
        );
        let _ = writeln!(out, "            Some(updated) => {{");
        let _ = writeln!(
            out,
            "                scratch.next_state.{target_field} = updated;"
        );
        let _ = writeln!(out, "                scratch.delta_fixed = delta;");
        let _ = writeln!(out, "                *self = scratch.next_state;");
        let _ = writeln!(
            out,
            "                scratch.step_seq = scratch.step_seq.wrapping_add(1);"
        );
        let _ = writeln!(out, "                scratch.last_status = StepStatus::Ok;");
        let _ = writeln!(out, "                StepStatus::Ok");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            None => {{");
        let _ = writeln!(
            out,
            "                scratch.last_status = StepStatus::Overflow;"
        );
        let _ = writeln!(out, "                StepStatus::Overflow");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }}");
    } else {
        let _ = writeln!(out, "        scratch.delta_fixed = delta;");
        let _ = writeln!(out, "        *self = scratch.next_state;");
        let _ = writeln!(
            out,
            "        scratch.step_seq = scratch.step_seq.wrapping_add(1);"
        );
        let _ = writeln!(out, "        scratch.last_status = StepStatus::Ok;");
        let _ = writeln!(out, "        StepStatus::Ok");
    }

    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

/// Statically audits Rust source code to reject heap allocations and cloning
/// (`Box::new`, `Vec::new`, `String::from`, `.to_string()`, `.clone()`, `format!`)
/// inside any `#[inline(always)]` hot-path function body.
pub fn audit_zero_alloc_hot_path(rust_src: &str) -> Result<(), Vec<String>> {
    let sanitized_lines = strip_comments_and_string_bodies(rust_src);
    let mut violations: Vec<String> = Vec::new();

    let mut pending_hot_attr = false;
    let mut awaiting_fn_body = false;
    let mut in_hot_fn = false;
    let mut brace_depth: usize = 0;
    let mut current_fn_name = String::new();

    for (line_no, line) in &sanitized_lines {
        let mut cursor: usize = 0;
        let bytes = line.as_bytes();

        while cursor <= bytes.len() {
            if !in_hot_fn {
                let rest = &line[cursor..];
                let trimmed = rest.trim();

                if trimmed.is_empty() {
                    break;
                }

                if contains_inline_always_attr(rest) {
                    pending_hot_attr = true;
                }

                if pending_hot_attr && !awaiting_fn_body {
                    if let Some((fn_name, fn_end_offset)) = extract_fn_decl_name(rest) {
                        current_fn_name = fn_name;
                        awaiting_fn_body = true;
                        pending_hot_attr = false;
                        cursor += fn_end_offset;
                        continue;
                    } else if is_non_fn_item_start(trimmed) {
                        pending_hot_attr = false;
                    }
                }

                if awaiting_fn_body {
                    let mut found_open_brace: Option<usize> = None;
                    let mut found_semicolon: Option<usize> = None;
                    for (rel_idx, b) in rest.bytes().enumerate() {
                        if b == b'{' {
                            found_open_brace = Some(rel_idx);
                            break;
                        }
                        if b == b';' {
                            found_semicolon = Some(rel_idx);
                            break;
                        }
                    }

                    if let Some(semi_rel) = found_semicolon {
                        awaiting_fn_body = false;
                        current_fn_name.clear();
                        cursor += semi_rel + 1;
                        continue;
                    }

                    if let Some(open_rel) = found_open_brace {
                        in_hot_fn = true;
                        awaiting_fn_body = false;
                        brace_depth = 1;
                        cursor += open_rel + 1;
                        continue;
                    }
                }

                break;
            }

            // Inside a `#[inline(always)]` hot-path function body.
            let body_start = cursor;
            let mut body_end = bytes.len();
            let mut exited_fn = false;

            let mut idx = cursor;
            while idx < bytes.len() {
                match bytes[idx] {
                    b'{' => {
                        brace_depth += 1;
                    }
                    b'}' => {
                        brace_depth = brace_depth.saturating_sub(1);
                        if brace_depth == 0 {
                            body_end = idx;
                            exited_fn = true;
                            cursor = idx + 1;
                            break;
                        }
                    }
                    _ => {}
                }
                idx += 1;
            }

            let active_slice = &line[body_start..body_end];
            for token in FORBIDDEN_HOT_PATH_TOKENS {
                if active_slice.contains(token) {
                    violations.push(format!(
                        "line {line_no} in #[inline(always)] fn `{current_fn_name}`: forbidden hot-path pattern `{token}`"
                    ));
                }
            }

            if exited_fn {
                in_hot_fn = false;
                current_fn_name.clear();
            } else {
                break;
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Strips line/block comments and masks string/char literal interiors while
/// preserving 1-based line numbers so static pattern auditing avoids false positives.
fn strip_comments_and_string_bodies(src: &str) -> Vec<(usize, String)> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line_no: usize = 1;
    let mut block_comment_depth: usize = 0;
    let mut lines: Vec<(usize, String)> = Vec::new();
    let mut current = String::new();

    while i < len {
        let b = bytes[i];

        if block_comment_depth > 0 {
            if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                block_comment_depth += 1;
                i += 2;
                continue;
            }
            if b == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                block_comment_depth -= 1;
                i += 2;
                continue;
            }
            if b == b'\n' {
                lines.push((line_no, std::mem::take(&mut current)));
                line_no += 1;
            }
            i += 1;
            continue;
        }

        // Line comment: `// ...`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Block comment start: `/*`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            block_comment_depth = 1;
            i += 2;
            continue;
        }

        // Raw string literal: `r"..."`, `r#"..."#`, `br#"..."#`
        if (b == b'r' || (b == b'b' && i + 1 < len && bytes[i + 1] == b'r'))
            && is_raw_string_start(bytes, i)
        {
            let prefix_len = if b == b'b' { 2 } else { 1 };
            let mut j = i + prefix_len;
            let mut hashes: usize = 0;
            while j < len && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            // bytes[j] == b'"'
            j += 1;
            current.push('"');
            while j < len {
                if bytes[j] == b'\n' {
                    lines.push((line_no, std::mem::take(&mut current)));
                    line_no += 1;
                    j += 1;
                    continue;
                }
                if bytes[j] == b'"' {
                    let mut matched = 0;
                    while matched < hashes
                        && j + 1 + matched < len
                        && bytes[j + 1 + matched] == b'#'
                    {
                        matched += 1;
                    }
                    if matched == hashes {
                        j += 1 + hashes;
                        break;
                    }
                }
                j += 1;
            }
            current.push('"');
            i = j;
            continue;
        }

        // Normal string literal: `"..."`
        if b == b'"' {
            current.push('"');
            i += 1;
            while i < len {
                let sb = bytes[i];
                if sb == b'\\' && i + 1 < len {
                    if bytes[i + 1] == b'\n' {
                        lines.push((line_no, std::mem::take(&mut current)));
                        line_no += 1;
                    }
                    i += 2;
                    continue;
                }
                if sb == b'\n' {
                    lines.push((line_no, std::mem::take(&mut current)));
                    line_no += 1;
                    i += 1;
                    continue;
                }
                if sb == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            current.push('"');
            continue;
        }

        // Character literal (distinguished from lifetimes like `'a` or `'static`)
        if b == b'\''
            && let Some(char_lit_end) = try_consume_char_literal(bytes, i)
        {
            current.push_str("' '");
            i = char_lit_end;
            continue;
        }

        if b == b'\n' {
            lines.push((line_no, std::mem::take(&mut current)));
            line_no += 1;
            i += 1;
            continue;
        }

        current.push(b as char);
        i += 1;
    }

    if !current.is_empty() || lines.is_empty() {
        lines.push((line_no, current));
    }

    lines
}

fn is_raw_string_start(bytes: &[u8], start: usize) -> bool {
    if start > 0 {
        let prev = bytes[start - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' {
            return false;
        }
    }
    let mut j = start + if bytes[start] == b'b' { 2 } else { 1 };
    while j < bytes.len() && bytes[j] == b'#' {
        j += 1;
    }
    j < bytes.len() && bytes[j] == b'"'
}

fn try_consume_char_literal(bytes: &[u8], start: usize) -> Option<usize> {
    let len = bytes.len();
    if start + 2 >= len {
        return None;
    }
    if bytes[start + 1] == b'\\' {
        let mut j = start + 2;
        while j < len && bytes[j] != b'\n' {
            if bytes[j] == b'\'' {
                return Some(j + 1);
            }
            j += 1;
        }
        None
    } else if bytes[start + 1] != b'\'' && bytes[start + 2] == b'\'' {
        Some(start + 3)
    } else {
        None
    }
}

fn contains_inline_always_attr(slice: &str) -> bool {
    let compact: String = slice.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("#[inline(always)]")
}

fn is_non_fn_item_start(trimmed: &str) -> bool {
    if trimmed.starts_with('#') {
        return false;
    }
    let prefixes = [
        "struct ",
        "pub struct ",
        "enum ",
        "pub enum ",
        "impl ",
        "impl<",
        "trait ",
        "pub trait ",
        "mod ",
        "pub mod ",
        "type ",
        "pub type ",
        "use ",
        "pub use ",
        "static ",
        "pub static ",
    ];
    prefixes.iter().any(|p| trimmed.starts_with(p))
}

fn extract_fn_decl_name(slice: &str) -> Option<(String, usize)> {
    let bytes = slice.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i + 2 < len {
        if bytes[i] == b'f' && bytes[i + 1] == b'n' && bytes[i + 2].is_ascii_whitespace() {
            let boundary_before =
                i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if boundary_before {
                let mut j = i + 2;
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                let name_start = j;
                while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                    j += 1;
                }
                if j > name_start {
                    return Some((slice[name_start..j].to_owned(), j));
                }
            }
        }
        i += 1;
    }

    None
}

fn map_unboxed_type(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed {
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128"
        | "usize" | "bool" | "f32" | "f64" | "char" => trimmed.to_owned(),
        "Fixed" | "Fixed128" | "Decimal" | "Money" | "Int" => "i128".to_owned(),
        _ => "i128".to_owned(),
    }
}

fn zero_literal_for_type(ty: &str) -> &'static str {
    match ty {
        "bool" => "false",
        "f32" | "f64" => "0.0",
        "char" => "'\\0'",
        _ => "0",
    }
}

fn sanitize_pascal_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut capitalize_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        fallback.to_owned()
    } else {
        out
    }
}

fn sanitize_snake_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '_' || ch == '-' || ch == ' ') && !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() || is_reserved_ident(&out) {
        fallback.to_owned()
    } else {
        out
    }
}

fn is_reserved_ident(ident: &str) -> bool {
    matches!(
        ident,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
    )
}

#[cfg(test)]
mod tests {
    use super::{
        PerfProfileConfig, audit_zero_alloc_hot_path, emit_extreme_release_cargo_profile,
        emit_zero_alloc_step_engine, emit_zero_alloc_step_engine_with_options,
    };

    #[test]
    fn extreme_release_config_matches_spec() {
        let cfg = PerfProfileConfig::extreme_release();
        assert_eq!(cfg.opt_level, 3);
        assert!(cfg.lto_fat);
        assert_eq!(cfg.codegen_units, 1);
        assert!(cfg.zero_alloc_hot_path);
        assert_eq!(cfg.inline_leaf_threshold, 12);
        assert_eq!(PerfProfileConfig::default(), cfg);
    }

    #[test]
    fn emits_extreme_release_cargo_profile_with_required_flags() {
        let cfg = PerfProfileConfig::extreme_release();
        let toml = emit_extreme_release_cargo_profile(&cfg);

        assert!(toml.contains("[profile.release]"));
        assert!(toml.contains("opt-level = 3"));
        assert!(toml.contains("lto = \"fat\""));
        assert!(toml.contains("codegen-units = 1"));
        assert!(toml.contains("strip = \"symbols\""));
    }

    #[test]
    fn emits_thin_lto_when_lto_fat_is_disabled() {
        let cfg = PerfProfileConfig {
            opt_level: 2,
            lto_fat: false,
            codegen_units: 4,
            zero_alloc_hot_path: false,
            inline_leaf_threshold: 8,
        };
        let toml = emit_extreme_release_cargo_profile(&cfg);

        assert!(toml.contains("opt-level = 2"));
        assert!(toml.contains("lto = \"thin\""));
        assert!(toml.contains("codegen-units = 4"));
        assert!(toml.contains("strip = \"symbols\""));
    }

    #[test]
    fn emits_zero_alloc_step_engine_that_passes_static_audit() {
        let state_fields = vec![
            ("balance_fixed".to_owned(), "i128".to_owned()),
            ("tx_count".to_owned(), "u64".to_owned()),
            ("active".to_owned(), "bool".to_owned()),
        ];
        let events = vec![
            ("Deposit".to_owned(), "i128".to_owned()),
            ("Withdraw".to_owned(), "i128".to_owned()),
            ("Heartbeat".to_owned(), "()".to_owned()),
        ];

        let emitted = emit_zero_alloc_step_engine("LedgerCore", &state_fields, &events);

        assert!(emitted.contains("#![forbid(unsafe_code)]"));
        assert!(emitted.contains("#[repr(C)]"));
        assert!(!emitted.contains("#[repr(align(64))]"));
        assert!(emitted.contains("pub struct LedgerCoreState"));
        assert!(emitted.contains("pub struct StepScratch"));
        assert!(emitted.contains("#[inline(always)]"));
        assert!(
            emitted
                .contains("pub fn step_in_place(&mut self, ev: Event, scratch: &mut StepScratch)")
        );
        assert!(emitted.contains("pub const FIXED_SCALE: i128 = 1_000_000_000;"));
        assert!(emitted.contains("scratch.next_state = *self;"));
        assert!(emitted.contains("*self = scratch.next_state;"));

        // Emitted engine must pass the zero-alloc hot-path static auditor cleanly.
        assert_eq!(audit_zero_alloc_hot_path(&emitted), Ok(()));

        // Multi-core contention opt-in explicitly emits #[repr(align(64))].
        let aligned =
            emit_zero_alloc_step_engine_with_options("LedgerCore", &state_fields, &events, true);
        assert!(aligned.contains("#[repr(C)]"));
        assert!(aligned.contains("#[repr(align(64))]"));
        assert_eq!(audit_zero_alloc_hot_path(&aligned), Ok(()));
    }

    #[test]
    fn audit_rejects_all_forbidden_allocations_inside_inline_always_hot_path() {
        let bad_src = r#"
#[inline(always)]
pub fn hot_step(x: i128) -> i128 {
    let _boxed = Box::new(x);
    let _buf: Vec<u8> = Vec::new();
    let _owned = String::from("bad");
    let _str_val = x.to_string();
    let _cloned = _owned.clone();
    let _formatted = format!("{x}");
    x
}
"#;

        let err = audit_zero_alloc_hot_path(bad_src).expect_err("must reject hot-path allocs");
        assert_eq!(err.len(), 6);
        assert!(err.iter().any(|m| m.contains("Box::new")));
        assert!(err.iter().any(|m| m.contains("Vec::new")));
        assert!(err.iter().any(|m| m.contains("String::from")));
        assert!(err.iter().any(|m| m.contains(".to_string()")));
        assert!(err.iter().any(|m| m.contains(".clone()")));
        assert!(err.iter().any(|m| m.contains("format!")));
    }

    #[test]
    fn audit_allows_allocations_in_cold_functions_and_ignores_comments() {
        let mixed_src = r#"
pub fn cold_setup() -> Vec<String> {
    let mut items = Vec::new();
    let label = String::from("init");
    let copy = label.clone();
    items.push(format!("{}-{}", copy, 1.to_string()));
    let _b = Box::new(7_u8);
    items
}

#[inline(always)]
#[must_use]
pub fn clean_hot_step(acc: i128, delta: i128) -> i128 {
    // Comments mentioning Vec::new, Box::new, String::from, .clone(), .to_string(), format! are ignored.
    /* Block comment: Box::new(1) */
    acc.saturating_add(delta)
}
"#;

        assert_eq!(audit_zero_alloc_hot_path(mixed_src), Ok(()));
    }

    #[test]
    fn audit_catches_single_line_inline_always_violation() {
        let one_liner = "#[inline(always)] fn bad_leaf(v: &str) -> String { v.to_string() }";
        let err = audit_zero_alloc_hot_path(one_liner).expect_err("must reject single-line hot fn");
        assert_eq!(err.len(), 1);
        assert!(err[0].contains(".to_string()"));
        assert!(err[0].contains("bad_leaf"));
    }
}
