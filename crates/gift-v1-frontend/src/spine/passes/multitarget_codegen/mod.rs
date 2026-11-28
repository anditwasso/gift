//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! P-1 Stage 6 Multi-Target Thin Emission Backends (`p1_multitarget_codegen`).
//!
//! Deterministically lowers verified [`crate::Program`] IR (and Stage 5->6
//! [`crate::p1_proof_erasure_layout::P1ErasureAndLayoutPlan`]) into three
//! synchronized deployment targets without AST re-parsing or runtime drift:
//!
//!
//!   **Embedded `#![no_std]` (16 KiB Static Stack Budget)**:
//!    [`emit_p1_nostd_embedded`] emits standalone `#![no_std]` +
//!    `#![forbid(unsafe_code)]` Rust 2024 code with compile-time 16 KiB stack
//!    assertions (`const _: () = assert!(...)`), zero-heap `StaticDoubleBuf<T>`,
//!    atomic 2-phase `step_in_place` ABI, zero-padding struct layouts from
//!    `P1ErasureAndLayoutPlan`, and proof-erased pure helpers.
//!
//!   **Wasm Component Model (`wasm32-wasip2` WIT + Host Bridge Glue)**:
//!    [`emit_p1_wasm_wit_component`] emits standard Component Model `.wit`
//!    interfaces (`types`, per-port `port-*`, `service`, and `world`) paired
//!    with `#![forbid(unsafe_code)]` `wasm32-wasip2` host bridge glue.
//!
//!   **Zero-Drift Polyglot Client SDKs (TypeScript, Python, Go)**:
//!    [`emit_p1_polyglot_sdks`] emits synchronized `.ts` (`interface` + runtime
//!    type-guard validators), `.py` (`@dataclass(frozen=True)` + guards +
//!    `Protocol` ports), and `.go` (`struct` + `Validate() error` + port
//!    interfaces) sharing an identical FNV-1a64 schema fingerprint.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]` (zero `unsafe` in both compiler and emitted code)
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (ordered B-tree maps and sets exclusively)
//!
//!   Never emits `todo!()` or `unimplemented!()` in any generated output
//!
//!   Rust 2024 clean (no `gen` identifiers)


use crate::Program;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

mod nostd_backend;
mod polyglot_sdk_backend;
mod wasm_wit_backend;

pub use nostd_backend::emit_p1_nostd_embedded;
pub use polyglot_sdk_backend::emit_p1_polyglot_sdks;
pub use wasm_wit_backend::emit_p1_wasm_wit_component;

#[cfg(test)]
mod tests;

/// Hard 16 KiB static stack budget for `#![no_std]` embedded targets (`PTR = 4`).
pub const P1_NOSTD_STACK_BUDGET_BYTES: usize = 16_384;

/// 32-bit pointer width (`PTR = 4`) used for embedded Cortex-M / RISC-V stack analysis.
pub const P1_NOSTD_PTR_BYTES: usize = 4;

/// Fixed outbox capacity emitted in zero-heap `#![no_std]` embedded modules.
pub const P1_NOSTD_OUTBOX_CAPACITY: usize = 16;

/// Base static frame overhead (StepCtx + FixedOutbox + return registers) in bytes.
const BASE_STEP_FRAME_BYTES: usize = 320;

/// FNV-1a 64-bit offset basis for deterministic schema fingerprinting.
const FNV1A64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime for deterministic schema fingerprinting.
const FNV1A64_PRIME: u64 = 0x0100_0000_01b3;

// ============================================================================
// Public Output Artifacts
// ============================================================================

/// Artifact emitted by [`emit_p1_nostd_embedded`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1NoStdArtifact {
    /// Sanitized module identifier.
    pub module_name: String,
    /// Standalone `#![no_std]` + `#![forbid(unsafe_code)]` Rust 2024 source.
    pub rust_source: String,
    /// Conservative `PTR=4` worst-case static stack estimate in bytes.
    pub estimated_stack_bytes: usize,
    /// Hard static stack budget in bytes (`16_384`).
    pub stack_budget_bytes: usize,
    /// `true` iff `estimated_stack_bytes <= stack_budget_bytes`.
    pub fits_stack_budget: bool,
    /// Total interior padding bytes saved by `P1ErasureAndLayoutPlan`.
    pub total_padding_bytes_saved: usize,
    /// Whether Wall 2 verification certified proof erasure in `plan`.
    pub wall2_verified: bool,
    /// Wall 2 GFC1 certificate tag propagated from `plan`.
    pub wall2_gfc1_tag: String,
    /// Number of emitted embedded enums, records, and state structs.
    pub emitted_types: usize,
    /// Number of emitted embedded functions (`step_in_place` + pure helpers).
    pub emitted_fns: usize,
    /// Deterministic FNV-1a64 schema fingerprint.
    pub schema_fingerprint: u64,
}

/// Artifact emitted by [`emit_p1_wasm_wit_component`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1WasmWitArtifact {
    /// Sanitized module identifier.
    pub module_name: String,
    /// Canonical WIT package header (`gift:<pkg>@1.0.0`).
    pub wit_package: String,
    /// Canonical WIT world name (`<pkg>-component`).
    pub wit_world: String,
    /// Standard WebAssembly Component Model `.wit` interface definition.
    pub wit_source: String,
    /// `wasm32-wasip2` `#![forbid(unsafe_code)]` host bridge glue in Rust 2024.
    pub rust_host_glue: String,
    /// Exported WIT interface names.
    pub exported_interfaces: Vec<String>,
    /// Imported WIT port interface names (from P-1 `effect`/`port` declarations).
    pub imported_ports: Vec<String>,
    /// Deterministic FNV-1a64 schema fingerprint.
    pub schema_fingerprint: u64,
}

/// Synchronized zero-drift polyglot SDK bundle emitted by [`emit_p1_polyglot_sdks`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P1PolyglotSdkBundle {
    /// Sanitized module identifier.
    pub module_name: String,
    /// Shared deterministic FNV-1a64 schema fingerprint embedded in all 3 SDKs.
    pub schema_fingerprint: u64,
    /// TypeScript (`.ts`) interfaces, discriminated unions, port clients, and runtime validators.
    pub typescript_ts: String,
    /// Python 3.11+ (`.py`) `@dataclass(frozen=True)` models, `Enum`s, runtime guards, and `Protocol` ports.
    pub python_py: String,
    /// Go (`.go`) structs with JSON tags, typed enums, `Validate() error` methods, and port interfaces.
    pub go_go: String,
    /// Total number of domain types emitted (records + enums + design state/command types).
    pub type_count: usize,
    /// Total number of P-1 `port`/`effect` interfaces emitted.
    pub port_count: usize,
}

// ============================================================================
// Deterministic Fingerprinting & Identifier Sanitization Utilities
// ============================================================================

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A64_PRIME);
    }
    hash
}

fn compute_program_fingerprint(module_name: &str, program: &Program) -> u64 {
    let mut h = FNV1A64_OFFSET_BASIS;
    h = fnv1a_update(h, b"P1-MULTITARGET-V1:");
    h = fnv1a_update(h, module_name.as_bytes());
    h = fnv1a_update(h, b"|enums:");
    for en in &program.enums {
        h = fnv1a_update(h, en.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for v in &en.variants {
            h = fnv1a_update(h, v.as_bytes());
            h = fnv1a_update(h, b",");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|records:");
    for rec in &program.records {
        h = fnv1a_update(h, rec.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for f in &rec.fields {
            h = fnv1a_update(h, f.name.as_bytes());
            h = fnv1a_update(h, b":");
            h = fnv1a_update(h, f.ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b",");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|effects:");
    for eff in &program.effects {
        h = fnv1a_update(h, eff.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for op in &eff.ops {
            h = fnv1a_update(h, op.name.as_bytes());
            h = fnv1a_update(h, b"(");
            for p in &op.params {
                h = fnv1a_update(h, p.name.as_bytes());
                h = fnv1a_update(h, b":");
                h = fnv1a_update(h, p.ty.to_gift_string().as_bytes());
                h = fnv1a_update(h, b",");
            }
            h = fnv1a_update(h, b")->");
            h = fnv1a_update(h, op.ret_ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b";");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|designs:");
    for d in &program.designs {
        h = fnv1a_update(h, d.name.as_bytes());
        h = fnv1a_update(h, b"{");
        for st in &d.states {
            h = fnv1a_update(h, st.name.as_bytes());
            h = fnv1a_update(h, b":");
            h = fnv1a_update(h, st.ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b",");
        }
        for tr in &d.transitions {
            h = fnv1a_update(h, tr.cmd_name.as_bytes());
            h = fnv1a_update(h, b":");
            h = fnv1a_update(h, tr.param_ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b";");
        }
        h = fnv1a_update(h, b"}");
    }
    h = fnv1a_update(h, b"|fns:");
    for f in &program.functions {
        h = fnv1a_update(h, f.name.as_bytes());
        h = fnv1a_update(h, b"(");
        for p in &f.params {
            h = fnv1a_update(h, p.ty.to_gift_string().as_bytes());
            h = fnv1a_update(h, b",");
        }
        h = fnv1a_update(h, b")->");
        h = fnv1a_update(h, f.ret_ty.to_gift_string().as_bytes());
        h = fnv1a_update(h, b";");
    }
    h
}

fn sanitize_module_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.chars().any(|c| c.is_ascii_alphanumeric()) {
        "gift_module".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn split_words(raw: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;

    for ch in raw.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if ch.is_ascii_uppercase() && prev_lower && !cur.is_empty() {
            words.push(std::mem::take(&mut cur));
        }
        cur.push(ch.to_ascii_lowercase());
        prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

fn to_pascal(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = String::new();
    for w in words {
        let mut chars = w.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'T');
    }
    out
}

fn to_rust_pascal(raw: &str, fallback: &str) -> String {
    let candidate = to_pascal(raw, fallback);
    if is_rust_keyword(&candidate) {
        format!("{candidate}Ty")
    } else {
        candidate
    }
}

fn to_rust_snake(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("_");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'v');
        out.insert(1, '_');
    }
    if is_rust_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn to_wit_kebab(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("-");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "v-");
    }
    if is_wit_keyword(&out) {
        out.push_str("-item");
    }
    out
}

fn to_ts_ident(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("_");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "v_");
    }
    if is_ts_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn to_py_snake(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = words.join("_");
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "v_");
    }
    if is_py_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn to_go_pkg(raw: &str) -> String {
    let words = split_words(raw);
    let mut out: String = words.into_iter().collect();
    if out.is_empty() {
        out.push_str("giftsdk");
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "pkg");
    }
    if is_go_keyword(&out) {
        out.push_str("sdk");
    }
    out
}

fn to_go_param(raw: &str, fallback: &str) -> String {
    let words = split_words(raw);
    let mut out = String::new();
    for (idx, w) in words.into_iter().enumerate() {
        if idx == 0 {
            out.push_str(&w);
        } else {
            let mut chars = w.chars();
            if let Some(first) = chars.next() {
                out.push(first.to_ascii_uppercase());
                out.push_str(chars.as_str());
            }
        }
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'p');
    }
    if is_go_keyword(&out) {
        out.push_str("Val");
    }
    out
}

fn unique_ident(base: &str, sep: char, seen: &mut BTreeSet<String>) -> String {
    if seen.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut suffix: usize = 2;
    loop {
        let candidate = format!("{base}{sep}{suffix}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn clamp_i128_to_i64(v: i128) -> i64 {
    if v > i128::from(i64::MAX) {
        i64::MAX
    } else if v < i128::from(i64::MIN) {
        i64::MIN
    } else {
        v as i64
    }
}

fn escape_string_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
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
            | "gen"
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
            | "Self"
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
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    )
}

fn is_wit_keyword(s: &str) -> bool {
    matches!(
        s,
        "use"
            | "type"
            | "func"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "s8"
            | "s16"
            | "s32"
            | "s64"
            | "f32"
            | "f64"
            | "char"
            | "record"
            | "resource"
            | "own"
            | "borrow"
            | "flags"
            | "variant"
            | "enum"
            | "union"
            | "bool"
            | "string"
            | "option"
            | "result"
            | "list"
            | "tuple"
            | "interface"
            | "world"
            | "import"
            | "export"
            | "package"
            | "include"
            | "with"
            | "as"
            | "from"
            | "static"
            | "constructor"
    )
}

fn is_ts_keyword(s: &str) -> bool {
    matches!(
        s,
        "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "debugger"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "export"
            | "extends"
            | "false"
            | "finally"
            | "for"
            | "function"
            | "if"
            | "import"
            | "in"
            | "instanceof"
            | "interface"
            | "let"
            | "new"
            | "null"
            | "return"
            | "super"
            | "switch"
            | "this"
            | "throw"
            | "true"
            | "try"
            | "type"
            | "typeof"
            | "var"
            | "void"
            | "while"
            | "with"
            | "yield"
    )
}

fn is_py_keyword(s: &str) -> bool {
    matches!(
        s,
        "False"
            | "None"
            | "True"
            | "and"
            | "as"
            | "assert"
            | "async"
            | "await"
            | "break"
            | "class"
            | "continue"
            | "def"
            | "del"
            | "elif"
            | "else"
            | "except"
            | "finally"
            | "for"
            | "from"
            | "global"
            | "if"
            | "import"
            | "in"
            | "is"
            | "lambda"
            | "nonlocal"
            | "not"
            | "or"
            | "pass"
            | "raise"
            | "return"
            | "try"
            | "while"
            | "with"
            | "yield"
    )
}

fn is_go_keyword(s: &str) -> bool {
    matches!(
        s,
        "break"
            | "case"
            | "chan"
            | "const"
            | "continue"
            | "default"
            | "defer"
            | "else"
            | "fallthrough"
            | "for"
            | "func"
            | "go"
            | "goto"
            | "if"
            | "import"
            | "interface"
            | "map"
            | "package"
            | "range"
            | "return"
            | "select"
            | "struct"
            | "switch"
            | "type"
            | "var"
    )
}

