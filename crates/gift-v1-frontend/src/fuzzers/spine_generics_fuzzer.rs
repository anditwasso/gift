#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Deterministic `SplitMix64`-Driven Polymorphic & Generic `.gift` Program Fuzzer,
//! Idempotent Generic Call Pre-Normalizer, 3-Way Single-Spine Oracle, and Live
//! `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Batch Differential
//! Verifier.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing `gift-v1-frontend` modules (`combinatorial_fuzzer`,
//!   `spine_driver`, `surface_desugarer`, `vm_full_compiler`)
//! - Strictly deterministic `SplitMix64` PRNG and `BTreeMap`/`BTreeSet` collections
//! - Zero `gen` keyword usage (Rust 2024 compliant)
//! - Zero `unused_variables` or `dead_code` warnings under live `rustc -O3 -D warnings`

use crate::combinatorial_fuzzer::{FuzzOracleReport, LiveRustcDiffReport, SplitMix64};
use crate::rust_codegen_quality_auditor::audit_emitted_rust_artifact;
use crate::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use crate::surface_desugarer::desugar_surface_gift;
use crate::vm_full_compiler::VmVal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-local monotonic counter to guarantee collision-free temp directories
/// when multiple live `rustc` differential batches execute concurrently.
static LIVE_GENERICS_DIFF_COUNTER: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Public Types
// ============================================================================

/// A single deterministically generated polymorphic/generic `.gift` test case
/// with its validity expectation and exact analytical `i128` oracle value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenericFuzzCase {
    pub seed: u64,
    pub expect_valid: bool,
    pub source: String,
    pub expected_int_result: Option<i128>,
}

// ============================================================================
// Identifier Pools (Guaranteed Keyword-Free & Rust-2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "alpha", "beta", "gamma", "delta", "ledger", "quota", "margin", "tally", "vault", "epoch",
    "nonce", "flux",
];

const UPPER_STEMS: [&str; 10] = [
    "Ledger", "Vault", "Escrow", "Order", "Clearing", "Custody", "Coupon", "Batch", "Pocket",
    "Relay",
];

const VARIANT_STEMS: [&str; 8] = [
    "Credit", "Debit", "Fee", "Rebate", "Settle", "Hold", "Sweep", "Mint",
];

fn fresh_lower(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&LOWER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}_{stem}_{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn fresh_upper(rng: &mut SplitMix64, used: &mut BTreeSet<String>, prefix: &str) -> String {
    loop {
        let stem = *rng.choose(&UPPER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}{stem}{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

fn eval_cmp(cmp_idx: usize, lhs: i128, rhs: i128) -> (&'static str, bool) {
    match cmp_idx % 6 {
        0 => ("==", lhs == rhs),
        1 => ("!=", lhs != rhs),
        2 => ("<", lhs < rhs),
        3 => ("<=", lhs <= rhs),
        4 => (">", lhs > rhs),
        _ => (">=", lhs >= rhs),
    }
}

// ============================================================================
// Lightweight Lossless Tokenizer & Idempotent Generic Call Pre-Normalizer
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokKind {
    Trivia,
    StrLit,
    Number,
    Ident,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tok {
    kind: TokKind,
    text: String,
}

impl Tok {
    fn is_trivia(&self) -> bool {
        self.kind == TokKind::Trivia
    }

    fn is_ident(&self, s: &str) -> bool {
        self.kind == TokKind::Ident && self.text == s
    }

    fn is_punct(&self, s: &str) -> bool {
        self.kind == TokKind::Punct && self.text == s
    }
}

fn lex_simple(src: &str) -> Vec<Tok> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < len {
        let ch = bytes[i];
        let start = i;

        // Whitespace
        if ch.is_ascii_whitespace() {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Line comment
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Nested block comment
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(Tok {
                kind: TokKind::Trivia,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // String literal
        if ch == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::StrLit,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Number
        if ch.is_ascii_digit() {
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Number,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Identifier / keyword
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Ident,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Two-char punctuation
        if i + 1 < len {
            let two = matches!(
                (ch, bytes[i + 1]),
                (b'+', b'?')
                    | (b'-', b'?')
                    | (b'*', b'?')
                    | (b'-', b'>')
                    | (b'=', b'>')
                    | (b'=', b'=')
                    | (b'!', b'=')
                    | (b'<', b'=')
                    | (b'>', b'=')
                    | (b':', b':')
                    | (b'.', b'.')
                    | (b'|', b'>')
            );
            if two {
                i += 2;
                out.push(Tok {
                    kind: TokKind::Punct,
                    text: src[start..i].to_string(),
                });
                continue;
            }
        }

        let c = src[i..].chars().next().unwrap_or('?');
        i += c.len_utf8();
        out.push(Tok {
            kind: TokKind::Punct,
            text: src[start..i].to_string(),
        });
    }

    out
}

fn next_sig(toks: &[Tok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn prev_sig(toks: &[Tok], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !toks[i].is_trivia() {
            return Some(i);
        }
    }
    None
}

fn find_matching(toks: &[Tok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, t) in toks.iter().enumerate().skip(open_idx) {
        if t.is_punct(open) {
            depth += 1;
        } else if t.is_punct(close) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn render_toks(toks: &[Tok]) -> String {
    let mut out = String::new();
    for t in toks {
        out.push_str(&t.text);
    }
    out
}

fn split_top_level_args(toks: &[Tok]) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;

    while i < toks.len() {
        if toks[i].is_punct("(") {
            paren += 1;
        } else if toks[i].is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if toks[i].is_punct("{") {
            brace += 1;
        } else if toks[i].is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if toks[i].is_punct("<") {
            if let Some(p) = prev_sig(toks, i) {
                if toks[p].kind == TokKind::Ident {
                    angle += 1;
                }
            }
        } else if toks[i].is_punct(">") && angle > 0 {
            angle -= 1;
        } else if toks[i].is_punct(",") && paren == 0 && brace == 0 && angle == 0 {
            parts.push((start, i));
            start = i + 1;
        }
        i += 1;
    }
    if next_sig(&toks[start..], 0).is_some() {
        parts.push((start, toks.len()));
    }
    parts
}

#[derive(Debug, Clone)]
struct GenericRecordTemplate {
    name: String,
    is_pub: bool,
    type_params: Vec<String>,
    fields: Vec<(String, String)>,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct GenericFnTemplate {
    name: String,
    type_params: Vec<String>,
    params: Vec<(String, String)>,
    ret_ty: String,
    body_start: usize,
    body_end: usize,
    decl_start: usize,
    decl_end: usize,
}

#[derive(Debug, Clone)]
struct MonoFnSpan {
    params: Vec<(String, String)>,
    sig_start: usize,
    sig_end: usize,
    body_start: usize,
    body_end: usize,
}

#[derive(Debug, Default)]
struct SpineModuleInfo {
    records: BTreeMap<String, Vec<(String, String)>>,
    generic_records: BTreeMap<String, GenericRecordTemplate>,
    enums: BTreeMap<String, Vec<String>>,
    generic_fns: BTreeMap<String, GenericFnTemplate>,
    mono_fn_rets: BTreeMap<String, String>,
    mono_fns: Vec<MonoFnSpan>,
}

fn parse_param_list_toks(inner: &[Tok]) -> Vec<(String, String)> {
    let mut params = Vec::new();
    for (s, e) in split_top_level_args(inner) {
        let slice = &inner[s..e];
        let Some(name_idx) = next_sig(slice, 0) else {
            continue;
        };
        if slice[name_idx].kind != TokKind::Ident {
            continue;
        }
        let Some(colon_idx) = next_sig(slice, name_idx + 1) else {
            continue;
        };
        if !slice[colon_idx].is_punct(":") {
            continue;
        }
        let ty_str = render_toks(&slice[colon_idx + 1..]).trim().to_string();
        params.push((slice[name_idx].text.clone(), ty_str));
    }
    params
}

fn collect_spine_module_info(toks: &[Tok]) -> SpineModuleInfo {
    let mut info = SpineModuleInfo::default();
    let mut i = 0usize;
    let mut brace_depth = 0usize;

    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 && toks[i].is_ident("type") {
            let decl_start = match prev_sig(toks, i) {
                Some(p) if toks[p].is_ident("pub") => p,
                _ => i,
            };
            let is_pub = decl_start != i;
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == TokKind::Ident {
                    let type_name = toks[name_idx].text.clone();
                    if let Some(after_name) = next_sig(toks, name_idx + 1) {
                        // Generic record declaration: `type Pair<A, B> = { first: A, second: B };`
                        if toks[after_name].is_punct("<") {
                            if let Some(gt_idx) = find_matching(toks, after_name, "<", ">") {
                                let type_params: Vec<String> = toks[after_name + 1..gt_idx]
                                    .iter()
                                    .filter(|t| t.kind == TokKind::Ident)
                                    .map(|t| t.text.clone())
                                    .collect();
                                if !type_params.is_empty() {
                                    if let Some(eq_idx) = next_sig(toks, gt_idx + 1) {
                                        if toks[eq_idx].is_punct("=") {
                                            if let Some(rhs_idx) = next_sig(toks, eq_idx + 1) {
                                                if toks[rhs_idx].is_punct("{") {
                                                    if let Some(rb) =
                                                        find_matching(toks, rhs_idx, "{", "}")
                                                    {
                                                        let fields = parse_param_list_toks(
                                                            &toks[rhs_idx + 1..rb],
                                                        );
                                                        let decl_end =
                                                            match next_sig(toks, rb + 1) {
                                                                Some(semi)
                                                                    if toks[semi].is_punct(";") =>
                                                                {
                                                                    semi
                                                                }
                                                                _ => rb,
                                                            };
                                                        info.generic_records.insert(
                                                            type_name.clone(),
                                                            GenericRecordTemplate {
                                                                name: type_name,
                                                                is_pub,
                                                                type_params,
                                                                fields,
                                                                decl_start,
                                                                decl_end,
                                                            },
                                                        );
                                                        i = decl_end + 1;
                                                        continue;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        } else if toks[after_name].is_punct("=") {
                            if let Some(rhs_idx) = next_sig(toks, after_name + 1) {
                                if toks[rhs_idx].is_punct("{") {
                                    if let Some(rb) = find_matching(toks, rhs_idx, "{", "}") {
                                        let fields =
                                            parse_param_list_toks(&toks[rhs_idx + 1..rb]);
                                        info.records.insert(type_name, fields);
                                        i = rb + 1;
                                        continue;
                                    }
                                } else if toks[rhs_idx].kind == TokKind::Ident {
                                    let mut variants = Vec::new();
                                    let mut cur = rhs_idx;
                                    loop {
                                        if toks[cur].kind == TokKind::Ident {
                                            variants.push(toks[cur].text.clone());
                                        }
                                        let Some(nxt) = next_sig(toks, cur + 1) else {
                                            break;
                                        };
                                        if toks[nxt].is_punct("|") {
                                            if let Some(v) = next_sig(toks, nxt + 1) {
                                                cur = v;
                                                continue;
                                            }
                                            break;
                                        }
                                        cur = nxt;
                                        break;
                                    }
                                    if !variants.is_empty() {
                                        info.enums.insert(type_name, variants);
                                    }
                                    i = cur + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        if brace_depth == 0 && toks[i].is_ident("fn") {
            let decl_start = match prev_sig(toks, i) {
                Some(p) if toks[p].is_ident("pub") => p,
                _ => i,
            };
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == TokKind::Ident {
                    let fn_name = toks[name_idx].text.clone();
                    let Some(after_name) = next_sig(toks, name_idx + 1) else {
                        i += 1;
                        continue;
                    };

                    let mut type_params = Vec::new();
                    let lp_idx = if toks[after_name].is_punct("<") {
                        let Some(gt_idx) = find_matching(toks, after_name, "<", ">") else {
                            i += 1;
                            continue;
                        };
                        for t in &toks[after_name + 1..gt_idx] {
                            if t.kind == TokKind::Ident {
                                type_params.push(t.text.clone());
                            }
                        }
                        let Some(lp) = next_sig(toks, gt_idx + 1) else {
                            i += 1;
                            continue;
                        };
                        lp
                    } else {
                        after_name
                    };

                    if !toks[lp_idx].is_punct("(") {
                        i += 1;
                        continue;
                    }
                    let Some(rp_idx) = find_matching(toks, lp_idx, "(", ")") else {
                        i += 1;
                        continue;
                    };
                    let params = parse_param_list_toks(&toks[lp_idx + 1..rp_idx]);

                    let Some(arrow_idx) = next_sig(toks, rp_idx + 1) else {
                        i += 1;
                        continue;
                    };
                    if !toks[arrow_idx].is_punct("->") {
                        i += 1;
                        continue;
                    }
                    let Some(ret_start) = next_sig(toks, arrow_idx + 1) else {
                        i += 1;
                        continue;
                    };

                    let mut scan = ret_start;
                    let mut lb_opt = None;
                    while scan < toks.len() {
                        if toks[scan].is_punct("{") {
                            lb_opt = Some(scan);
                            break;
                        }
                        scan += 1;
                    }
                    let Some(lb_idx) = lb_opt else {
                        i += 1;
                        continue;
                    };
                    let Some(rb_idx) = find_matching(toks, lb_idx, "{", "}") else {
                        i += 1;
                        continue;
                    };

                    let mut ret_end = lb_idx;
                    for (k, tok) in toks.iter().enumerate().take(lb_idx).skip(ret_start) {
                        if tok.is_ident("with") {
                            ret_end = k;
                            break;
                        }
                    }
                    let ret_ty = render_toks(&toks[ret_start..ret_end]).trim().to_string();

                    if !type_params.is_empty() {
                        info.generic_fns.insert(
                            fn_name.clone(),
                            GenericFnTemplate {
                                name: fn_name,
                                type_params,
                                params,
                                ret_ty,
                                body_start: lb_idx + 1,
                                body_end: rb_idx,
                                decl_start,
                                decl_end: rb_idx,
                            },
                        );
                    } else {
                        info.mono_fn_rets.insert(fn_name, ret_ty);
                        info.mono_fns.push(MonoFnSpan {
                            params,
                            sig_start: lp_idx,
                            sig_end: lb_idx,
                            body_start: lb_idx + 1,
                            body_end: rb_idx,
                        });
                    }
                    i = rb_idx + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    info
}

fn to_pascal_segment(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut cap_next = true;
    for ch in ty.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    out
}

/// PascalCase mangler for monomorphized generic record types
/// (e.g., `Pair<Int, Bool>` -> `PairMonoIntBool`), guaranteeing zero
/// `non_camel_case_types` warnings under `rustc -D warnings`.
fn mangle_generic_record(rec_name: &str, type_args: &[String]) -> String {
    let suffix: String = type_args.iter().map(|t| to_pascal_segment(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

/// snake_case mangler for monomorphized generic functions
/// (e.g., `select_left<Int, Bool>` -> `select_left_mono_int_bool`),
/// guaranteeing zero `non_snake_case` warnings under `rustc -D warnings`.
fn mangle_generic_fn(fn_name: &str, type_args: &[String]) -> String {
    let suffix = type_args
        .iter()
        .map(|t| {
            t.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("_");
    format!("{fn_name}_mono_{suffix}")
}

fn subst_type_name(ty: &str, subst: &BTreeMap<String, String>) -> String {
    let trimmed = ty.trim();
    if subst.is_empty() {
        return trimmed.to_string();
    }
    if let Some(direct) = subst.get(trimmed) {
        return direct.clone();
    }
    let toks = lex_simple(trimmed);
    let mut out = String::with_capacity(trimmed.len());
    for t in &toks {
        if t.kind == TokKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
                continue;
            }
        }
        out.push_str(&t.text);
    }
    out
}

struct RecordMonoWorklist {
    ordered: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    concrete_fields: BTreeMap<String, Vec<(String, String)>>,
    mangled_origin: BTreeMap<String, (String, Vec<String>)>,
}

impl RecordMonoWorklist {
    fn new() -> Self {
        Self {
            ordered: Vec::new(),
            seen: BTreeSet::new(),
            concrete_fields: BTreeMap::new(),
            mangled_origin: BTreeMap::new(),
        }
    }

    fn request(
        &mut self,
        tmpl: &GenericRecordTemplate,
        type_args: Vec<String>,
        info: &SpineModuleInfo,
    ) -> String {
        let mangled = mangle_generic_record(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let mut resolved_fields = Vec::with_capacity(tmpl.fields.len());
            for (fname, fty) in &tmpl.fields {
                let sub_ty = subst_type_name(fty, &subst);
                let concrete_ty = resolve_type_expr(&sub_ty, info, self);
                resolved_fields.push((fname.clone(), concrete_ty));
            }
            self.concrete_fields.insert(mangled.clone(), resolved_fields);
            self.mangled_origin
                .insert(mangled.clone(), (tmpl.name.clone(), type_args.clone()));
            self.ordered.push((tmpl.name.clone(), type_args));
        }
        mangled
    }
}

fn split_type_args_top_level(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut angle = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            ',' if angle == 0 => {
                let seg = inner[start..idx].trim();
                if !seg.is_empty() {
                    parts.push(seg.to_string());
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

/// Resolves generic record type applications such as `Pair<Int, Bool>` or
/// `Boxed<Pair<Int, Bool>>` into their PascalCase monomorphized names
/// (`PairMonoIntBool`, `BoxedMonoPairMonoIntBool`), registering each
/// specialization in `rec_worklist`.
fn resolve_type_expr(
    ty_str: &str,
    info: &SpineModuleInfo,
    rec_worklist: &mut RecordMonoWorklist,
) -> String {
    let trimmed = ty_str.trim();
    if let Some(lt) = trimmed.find('<') {
        if trimmed.ends_with('>') {
            let head = trimmed[..lt].trim();
            if let Some(rec_tmpl) = info.generic_records.get(head) {
                let inner = &trimmed[lt + 1..trimmed.len() - 1];
                let mut resolved_args: Vec<String> = split_type_args_top_level(inner)
                    .into_iter()
                    .map(|arg| resolve_type_expr(&arg, info, rec_worklist))
                    .collect();
                while resolved_args.len() < rec_tmpl.type_params.len() {
                    resolved_args.push("Int".to_string());
                }
                resolved_args.truncate(rec_tmpl.type_params.len());
                return rec_worklist.request(rec_tmpl, resolved_args, info);
            }
        }
    }
    trimmed.to_string()
}

fn bind_type_pattern(
    param_ty: &str,
    arg_ty: &str,
    type_params: &[String],
    subst: &mut BTreeMap<String, String>,
    rec_worklist: &RecordMonoWorklist,
) {
    let p = param_ty.trim();
    let a = arg_ty.trim();
    if p.is_empty() || a.is_empty() {
        return;
    }
    if type_params.iter().any(|tp| tp == p) {
        subst.entry(p.to_string()).or_insert_with(|| a.to_string());
        return;
    }
    if let Some(p_lt) = p.find('<') {
        if p.ends_with('>') {
            let p_head = p[..p_lt].trim();
            let p_args = split_type_args_top_level(&p[p_lt + 1..p.len() - 1]);
            if let Some((origin_name, origin_args)) = rec_worklist.mangled_origin.get(a) {
                if origin_name == p_head {
                    for (pa, aa) in p_args.iter().zip(origin_args.iter()) {
                        bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                    return;
                }
            }
            if let Some(a_lt) = a.find('<') {
                if a.ends_with('>') && a[..a_lt].trim() == p_head {
                    let a_args = split_type_args_top_level(&a[a_lt + 1..a.len() - 1]);
                    for (pa, aa) in p_args.iter().zip(a_args.iter()) {
                        bind_type_pattern(pa, aa, type_params, subst, rec_worklist);
                    }
                }
            }
        }
    }
}

fn lookup_record_fields<'a>(
    rec_name: &str,
    info: &'a SpineModuleInfo,
    rec_worklist: &'a RecordMonoWorklist,
) -> Option<&'a Vec<(String, String)>> {
    info.records
        .get(rec_name)
        .or_else(|| rec_worklist.concrete_fields.get(rec_name))
}

fn infer_expr_type(
    expr_toks: &[Tok],
    local_env: &BTreeMap<String, String>,
    info: &SpineModuleInfo,
    mono_rets: &BTreeMap<String, String>,
    rec_worklist: &RecordMonoWorklist,
) -> Option<String> {
    let first = next_sig(expr_toks, 0)?;
    let last = prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    // Strip outer parens
    if slice.first().is_some_and(|t| t.is_punct("("))
        && find_matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        return infer_expr_type(
            &slice[1..slice.len() - 1],
            local_env,
            info,
            mono_rets,
            rec_worklist,
        );
    }

    // Top-level binary operators: check comparison first, then arithmetic
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    let mut has_arith = false;
    for (idx, t) in slice.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 {
            if t.is_punct("<") {
                let is_generic_head = prev_sig(slice, idx).is_some_and(|p| {
                    slice[p].kind == TokKind::Ident
                        && (info.generic_fns.contains_key(&slice[p].text)
                            || info.generic_records.contains_key(&slice[p].text))
                });
                if is_generic_head {
                    angle += 1;
                } else if angle == 0 {
                    return Some("Bool".to_string());
                }
            } else if t.is_punct(">") {
                if angle > 0 {
                    angle -= 1;
                } else {
                    return Some("Bool".to_string());
                }
            } else if angle == 0 && matches!(t.text.as_str(), "==" | "!=" | "<=" | ">=") {
                return Some("Bool".to_string());
            } else if angle == 0
                && matches!(t.text.as_str(), "+" | "-" | "*" | "+?" | "-?" | "*?")
            {
                has_arith = true;
            }
        }
    }

    // Single token literals / variables
    if slice.len() == 1 {
        let t = &slice[0];
        if t.kind == TokKind::Number {
            return Some("Int".to_string());
        }
        if t.kind == TokKind::StrLit {
            return Some("String".to_string());
        }
        if t.is_ident("true") || t.is_ident("false") {
            return Some("Bool".to_string());
        }
        if t.kind == TokKind::Ident {
            if let Some(ty) = local_env.get(&t.text) {
                return Some(ty.clone());
            }
        }
    }

    // `if cond { then_expr } else { else_expr }`
    if slice[0].is_ident("if") {
        let mut scan = 1usize;
        while scan < slice.len() {
            if slice[scan].is_punct("{") {
                if let Some(rb) = find_matching(slice, scan, "{", "}") {
                    return infer_expr_type(
                        &slice[scan + 1..rb],
                        local_env,
                        info,
                        mono_rets,
                        rec_worklist,
                    );
                }
                break;
            }
            scan += 1;
        }
    }

    // `match scrutinee { Pat => body, ... }`
    if slice[0].is_ident("match") {
        for idx in 1..slice.len() {
            if slice[idx].is_punct("=>") {
                let mut end = idx + 1;
                let mut p = 0usize;
                let mut b = 0usize;
                while end < slice.len() {
                    if slice[end].is_punct("(") {
                        p += 1;
                    } else if slice[end].is_punct(")") {
                        p = p.saturating_sub(1);
                    } else if slice[end].is_punct("{") {
                        b += 1;
                    } else if slice[end].is_punct("}") {
                        if b == 0 {
                            break;
                        }
                        b -= 1;
                    } else if slice[end].is_punct(",") && p == 0 && b == 0 {
                        break;
                    }
                    end += 1;
                }
                return infer_expr_type(
                    &slice[idx + 1..end],
                    local_env,
                    info,
                    mono_rets,
                    rec_worklist,
                );
            }
        }
    }

    // `Enum.Variant` or `expr.field`
    if slice.len() >= 3 && slice[slice.len() - 1].kind == TokKind::Ident {
        if let Some(dot_idx) = prev_sig(slice, slice.len() - 1) {
            if slice[dot_idx].is_punct(".") {
                let field_name = &slice[slice.len() - 1].text;
                if dot_idx == 1 && slice[0].kind == TokKind::Ident {
                    if info.enums.contains_key(&slice[0].text) {
                        return Some(slice[0].text.clone());
                    }
                }
                if let Some(base_ty) =
                    infer_expr_type(&slice[..dot_idx], local_env, info, mono_rets, rec_worklist)
                {
                    if let Some(fields) = lookup_record_fields(&base_ty, info, rec_worklist) {
                        for (fname, fty) in fields {
                            if fname == field_name {
                                return Some(fty.clone());
                            }
                        }
                    }
                }
            }
        }
    }

    // Concrete record literal `RecordName { ... }`
    if slice[0].kind == TokKind::Ident
        && lookup_record_fields(&slice[0].text, info, rec_worklist).is_some()
    {
        if let Some(lb) = next_sig(slice, 1) {
            if slice[lb].is_punct("{") && find_matching(slice, lb, "{", "}") == Some(slice.len() - 1)
            {
                return Some(slice[0].text.clone());
            }
        }
    }

    // Function call `callee<...>(...)` or `callee(...)`
    if slice[0].kind == TokKind::Ident {
        let callee = &slice[0].text;
        if let Some(after_callee) = next_sig(slice, 1) {
            // Explicit type args `callee<T1, T2>(...)`
            if slice[after_callee].is_punct("<") {
                if let Some(gt) = find_matching(slice, after_callee, "<", ">") {
                    if let Some(lp) = next_sig(slice, gt + 1) {
                        if slice[lp].is_punct("(")
                            && find_matching(slice, lp, "(", ")") == Some(slice.len() - 1)
                        {
                            if let Some(tmpl) = info.generic_fns.get(callee) {
                                let targs = split_type_args_top_level(&render_toks(
                                    &slice[after_callee + 1..gt],
                                ));
                                let mut subst = BTreeMap::new();
                                for (tp, ta) in tmpl.type_params.iter().zip(targs.iter()) {
                                    subst.insert(tp.clone(), ta.clone());
                                }
                                return Some(subst_type_name(&tmpl.ret_ty, &subst));
                            }
                        }
                    }
                }
            } else if slice[after_callee].is_punct("(")
                && find_matching(slice, after_callee, "(", ")") == Some(slice.len() - 1)
            {
                if let Some(ret) = mono_rets.get(callee) {
                    return Some(ret.clone());
                }
                if let Some(tmpl) = info.generic_fns.get(callee) {
                    let inner = &slice[after_callee + 1..slice.len() - 1];
                    let arg_spans = split_top_level_args(inner);
                    let mut subst = BTreeMap::new();
                    for (idx, (as_, ae)) in arg_spans.iter().enumerate() {
                        if let Some((_, pty)) = tmpl.params.get(idx) {
                            if let Some(inferred) = infer_expr_type(
                                &inner[*as_..*ae],
                                local_env,
                                info,
                                mono_rets,
                                rec_worklist,
                            ) {
                                bind_type_pattern(
                                    pty,
                                    &inferred,
                                    &tmpl.type_params,
                                    &mut subst,
                                    rec_worklist,
                                );
                            }
                        }
                    }
                    return Some(subst_type_name(&tmpl.ret_ty, &subst));
                }
            }
        }
    }

    if has_arith {
        return Some("Int".to_string());
    }

    None
}

struct MonoWorklist {
    queue: Vec<(String, Vec<String>)>,
    seen: BTreeSet<(String, Vec<String>)>,
    mono_rets: BTreeMap<String, String>,
}

impl MonoWorklist {
    fn new(initial_mono_rets: BTreeMap<String, String>) -> Self {
        Self {
            queue: Vec::new(),
            seen: BTreeSet::new(),
            mono_rets: initial_mono_rets,
        }
    }

    fn request(
        &mut self,
        tmpl: &GenericFnTemplate,
        type_args: Vec<String>,
        info: &SpineModuleInfo,
        rec_worklist: &mut RecordMonoWorklist,
    ) -> String {
        let mangled = mangle_generic_fn(&tmpl.name, &type_args);
        if self.seen.insert((tmpl.name.clone(), type_args.clone())) {
            let mut subst = BTreeMap::new();
            for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
                subst.insert(tp.clone(), ta.clone());
            }
            let raw_ret = subst_type_name(&tmpl.ret_ty, &subst);
            let concrete_ret = resolve_type_expr(&raw_ret, info, rec_worklist);
            self.mono_rets.insert(mangled.clone(), concrete_ret);
            self.queue.push((tmpl.name.clone(), type_args));
        }
        mangled
    }
}

fn rewrite_body_tokens(
    body: &[Tok],
    initial_env: &BTreeMap<String, String>,
    type_subst: &BTreeMap<String, String>,
    info: &SpineModuleInfo,
    worklist: &mut MonoWorklist,
    rec_worklist: &mut RecordMonoWorklist,
) -> String {
    let mut env = initial_env.clone();
    let mut out = String::with_capacity(body.len() * 4);
    let mut i = 0usize;

    while i < body.len() {
        // Track `for var in ...` loop variables as `Int`
        if body[i].is_ident("for") {
            if let Some(v_idx) = next_sig(body, i + 1) {
                if body[v_idx].kind == TokKind::Ident {
                    env.insert(body[v_idx].text.clone(), "Int".to_string());
                }
            }
            out.push_str(&body[i].text);
            i += 1;
            continue;
        }

        // Track `let name [: Ty] = expr;` and `var name [: Ty] = expr;`
        if body[i].is_ident("let") || body[i].is_ident("var") {
            if let Some(name_idx) = next_sig(body, i + 1) {
                if body[name_idx].kind == TokKind::Ident {
                    let var_name = body[name_idx].text.clone();
                    if let Some(after_name) = next_sig(body, name_idx + 1) {
                        let mut explicit_ty: Option<String> = None;
                        let eq_idx_opt = if body[after_name].is_punct(":") {
                            let mut scan = after_name + 1;
                            let mut found_eq = None;
                            let mut angle = 0usize;
                            while scan < body.len() {
                                if body[scan].is_punct("<") {
                                    angle += 1;
                                } else if body[scan].is_punct(">") {
                                    angle = angle.saturating_sub(1);
                                } else if angle == 0 && body[scan].is_punct("=") {
                                    found_eq = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }
                            if let Some(eq_idx) = found_eq {
                                explicit_ty = Some(
                                    render_toks(&body[after_name + 1..eq_idx])
                                        .trim()
                                        .to_string(),
                                );
                            }
                            found_eq
                        } else if body[after_name].is_punct("=") {
                            Some(after_name)
                        } else {
                            None
                        };

                        if let Some(eq_idx) = eq_idx_opt {
                            let mut scan = eq_idx + 1;
                            let mut p = 0usize;
                            let mut b = 0usize;
                            let mut semi_idx = None;
                            while scan < body.len() {
                                if body[scan].is_punct("(") {
                                    p += 1;
                                } else if body[scan].is_punct(")") {
                                    p = p.saturating_sub(1);
                                } else if body[scan].is_punct("{") {
                                    b += 1;
                                } else if body[scan].is_punct("}") {
                                    b = b.saturating_sub(1);
                                } else if body[scan].is_punct(";") && p == 0 && b == 0 {
                                    semi_idx = Some(scan);
                                    break;
                                }
                                scan += 1;
                            }

                            if let Some(semi) = semi_idx {
                                let rhs_slice = &body[eq_idx + 1..semi];
                                let resolved_explicit = explicit_ty.map(|ty| {
                                    let sub = subst_type_name(&ty, type_subst);
                                    resolve_type_expr(&sub, info, rec_worklist)
                                });
                                let rewritten_rhs = rewrite_body_tokens(
                                    rhs_slice,
                                    &env,
                                    type_subst,
                                    info,
                                    worklist,
                                    rec_worklist,
                                );
                                let inferred = resolved_explicit.clone().or_else(|| {
                                    let rtoks = lex_simple(&rewritten_rhs);
                                    infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        infer_expr_type(
                                            rhs_slice,
                                            &env,
                                            info,
                                            &worklist.mono_rets,
                                            rec_worklist,
                                        )
                                    })
                                });
                                if let Some(ty) = inferred {
                                    env.insert(var_name.clone(), ty);
                                }
                                if let Some(ref cty) = resolved_explicit {
                                    let kw = &body[i].text;
                                    out.push_str(&format!("{kw} {var_name}: {cty} ="));
                                } else {
                                    out.push_str(&render_toks(&body[i..=eq_idx]));
                                }
                                out.push_str(&rewritten_rhs);
                                out.push(';');
                                i = semi + 1;
                                continue;
                            }
                        }
                    }
                }
            }
            out.push_str(&body[i].text);
            i += 1;
            continue;
        }

        // Check for generic record literal: `Pair<Int, Bool> { ... }` or `Pair { ... }`
        if body[i].kind == TokKind::Ident {
            if let Some(rec_tmpl) = info.generic_records.get(&body[i].text) {
                if let Some(after_name) = next_sig(body, i + 1) {
                    // Explicit type arguments: `Pair<Int, Bool> { first: 10, second: true }`
                    if body[after_name].is_punct("<") {
                        if let Some(gt_idx) = find_matching(body, after_name, "<", ">") {
                            if let Some(lb_idx) = next_sig(body, gt_idx + 1) {
                                if body[lb_idx].is_punct("{") {
                                    if let Some(rb_idx) = find_matching(body, lb_idx, "{", "}") {
                                        let raw_args = split_type_args_top_level(&render_toks(
                                            &body[after_name + 1..gt_idx],
                                        ));
                                        let mut targs: Vec<String> = raw_args
                                            .into_iter()
                                            .map(|a| {
                                                let sub = subst_type_name(&a, type_subst);
                                                resolve_type_expr(&sub, info, rec_worklist)
                                            })
                                            .collect();
                                        while targs.len() < rec_tmpl.type_params.len() {
                                            targs.push("Int".to_string());
                                        }
                                        targs.truncate(rec_tmpl.type_params.len());

                                        let mangled = rec_worklist.request(rec_tmpl, targs, info);
                                        let inner_fields = &body[lb_idx + 1..rb_idx];
                                        let rewritten_fields = rewrite_body_tokens(
                                            inner_fields,
                                            &env,
                                            type_subst,
                                            info,
                                            worklist,
                                            rec_worklist,
                                        );
                                        out.push_str(&mangled);
                                        out.push_str(" {");
                                        out.push_str(&rewritten_fields);
                                        out.push('}');
                                        i = rb_idx + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }

                    // Inferred type arguments: `Pair { first: 10, second: true }` or `Pair { ..base, first: 20 }`
                    if body[after_name].is_punct("{") {
                        if let Some(rb_idx) = find_matching(body, after_name, "{", "}") {
                            let inner_fields = &body[after_name + 1..rb_idx];
                            let field_spans = split_top_level_args(inner_fields);
                            let mut inferred_subst: BTreeMap<String, String> = BTreeMap::new();
                            let mut rewritten_fields: Vec<String> =
                                Vec::with_capacity(field_spans.len());

                            for (fs, fe) in field_spans {
                                let fslice = &inner_fields[fs..fe];
                                let Some(first_idx) = next_sig(fslice, 0) else {
                                    continue;
                                };
                                // Handle record spread `..base`
                                if fslice[first_idx].is_punct("..") {
                                    let base_slice = &fslice[first_idx + 1..];
                                    let rewritten_base = rewrite_body_tokens(
                                        base_slice,
                                        &env,
                                        type_subst,
                                        info,
                                        worklist,
                                        rec_worklist,
                                    );
                                    let rtoks = lex_simple(&rewritten_base);
                                    let base_ty = infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        infer_expr_type(
                                            base_slice,
                                            &env,
                                            info,
                                            &worklist.mono_rets,
                                            rec_worklist,
                                        )
                                    });
                                    if let Some(bty) = base_ty {
                                        if let Some((orig_name, orig_args)) =
                                            rec_worklist.mangled_origin.get(&bty)
                                        {
                                            if orig_name == &rec_tmpl.name {
                                                for (tp, oa) in rec_tmpl
                                                    .type_params
                                                    .iter()
                                                    .zip(orig_args.iter())
                                                {
                                                    inferred_subst
                                                        .entry(tp.clone())
                                                        .or_insert_with(|| oa.clone());
                                                }
                                            }
                                        }
                                    }
                                    rewritten_fields
                                        .push(format!("..{}", rewritten_base.trim()));
                                    continue;
                                }

                                if fslice[first_idx].kind == TokKind::Ident {
                                    if let Some(colon_idx) = next_sig(fslice, first_idx + 1) {
                                        if fslice[colon_idx].is_punct(":") {
                                            let fname = &fslice[first_idx].text;
                                            let val_slice = &fslice[colon_idx + 1..];
                                            let rewritten_val = rewrite_body_tokens(
                                                val_slice,
                                                &env,
                                                type_subst,
                                                info,
                                                worklist,
                                                rec_worklist,
                                            );
                                            let rtoks = lex_simple(&rewritten_val);
                                            let val_ty = infer_expr_type(
                                                &rtoks,
                                                &env,
                                                info,
                                                &worklist.mono_rets,
                                                rec_worklist,
                                            )
                                            .or_else(|| {
                                                infer_expr_type(
                                                    val_slice,
                                                    &env,
                                                    info,
                                                    &worklist.mono_rets,
                                                    rec_worklist,
                                                )
                                            });
                                            if let Some(vty) = val_ty {
                                                if let Some((_, fty_pat)) = rec_tmpl
                                                    .fields
                                                    .iter()
                                                    .find(|(n, _)| n == fname)
                                                {
                                                    bind_type_pattern(
                                                        fty_pat,
                                                        &vty,
                                                        &rec_tmpl.type_params,
                                                        &mut inferred_subst,
                                                        rec_worklist,
                                                    );
                                                }
                                            }
                                            rewritten_fields
                                                .push(format!("{fname}: {}", rewritten_val.trim()));
                                            continue;
                                        }
                                    }
                                }

                                let rewritten_other = rewrite_body_tokens(
                                    fslice,
                                    &env,
                                    type_subst,
                                    info,
                                    worklist,
                                    rec_worklist,
                                );
                                rewritten_fields.push(rewritten_other.trim().to_string());
                            }

                            let targs: Vec<String> = rec_tmpl
                                .type_params
                                .iter()
                                .map(|tp| {
                                    inferred_subst
                                        .get(tp)
                                        .cloned()
                                        .unwrap_or_else(|| "Int".to_string())
                                })
                                .collect();
                            let mangled = rec_worklist.request(rec_tmpl, targs, info);
                            out.push_str(&mangled);
                            out.push_str(" { ");
                            out.push_str(&rewritten_fields.join(", "));
                            out.push_str(" }");
                            i = rb_idx + 1;
                            continue;
                        }
                    }
                }
            }
        }

        // Check for generic function call: `gname<T1, ...>(args)` or `gname(args)`
        if body[i].kind == TokKind::Ident {
            if let Some(tmpl) = info.generic_fns.get(&body[i].text) {
                if let Some(after_name) = next_sig(body, i + 1) {
                    // Explicit type arguments: `gname<T1, T2>(...)`
                    if body[after_name].is_punct("<") {
                        if let Some(gt_idx) = find_matching(body, after_name, "<", ">") {
                            if let Some(lp_idx) = next_sig(body, gt_idx + 1) {
                                if body[lp_idx].is_punct("(") {
                                    if let Some(rp_idx) = find_matching(body, lp_idx, "(", ")") {
                                        let raw_args = split_type_args_top_level(&render_toks(
                                            &body[after_name + 1..gt_idx],
                                        ));
                                        let mut targs: Vec<String> = raw_args
                                            .into_iter()
                                            .map(|a| {
                                                let sub = subst_type_name(&a, type_subst);
                                                resolve_type_expr(&sub, info, rec_worklist)
                                            })
                                            .collect();
                                        while targs.len() < tmpl.type_params.len() {
                                            targs.push("Int".to_string());
                                        }
                                        targs.truncate(tmpl.type_params.len());

                                        let inner_args = &body[lp_idx + 1..rp_idx];
                                        let rewritten_args = rewrite_body_tokens(
                                            inner_args,
                                            &env,
                                            type_subst,
                                            info,
                                            worklist,
                                            rec_worklist,
                                        );
                                        let mangled =
                                            worklist.request(tmpl, targs, info, rec_worklist);
                                        out.push_str(&mangled);
                                        out.push('(');
                                        out.push_str(&rewritten_args);
                                        out.push(')');
                                        i = rp_idx + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }

                    // Inferred type arguments: `gname(args)` — specialize inner args FIRST
                    // so nested generic calls like `id(id(x))` and `select_left(id(x), id(b))`
                    // resolve inner return types before inferring outer type arguments.
                    if body[after_name].is_punct("(") {
                        if let Some(rp_idx) = find_matching(body, after_name, "(", ")") {
                            let inner_args = &body[after_name + 1..rp_idx];
                            let arg_spans = split_top_level_args(inner_args);
                            let mut subst: BTreeMap<String, String> = BTreeMap::new();
                            let mut rewritten_parts: Vec<String> =
                                Vec::with_capacity(arg_spans.len());

                            for (arg_idx, (as_, ae)) in arg_spans.iter().enumerate() {
                                let arg_slice = &inner_args[*as_..*ae];
                                let rewritten_arg = rewrite_body_tokens(
                                    arg_slice,
                                    &env,
                                    type_subst,
                                    info,
                                    worklist,
                                    rec_worklist,
                                );
                                if let Some((_, pty)) = tmpl.params.get(arg_idx) {
                                    let rtoks = lex_simple(&rewritten_arg);
                                    let inferred = infer_expr_type(
                                        &rtoks,
                                        &env,
                                        info,
                                        &worklist.mono_rets,
                                        rec_worklist,
                                    )
                                    .or_else(|| {
                                        infer_expr_type(
                                            arg_slice,
                                            &env,
                                            info,
                                            &worklist.mono_rets,
                                            rec_worklist,
                                        )
                                    });
                                    if let Some(ty) = inferred {
                                        bind_type_pattern(
                                            pty,
                                            &ty,
                                            &tmpl.type_params,
                                            &mut subst,
                                            rec_worklist,
                                        );
                                    }
                                }
                                rewritten_parts.push(rewritten_arg.trim().to_string());
                            }

                            let targs: Vec<String> = tmpl
                                .type_params
                                .iter()
                                .map(|tp| {
                                    subst
                                        .get(tp)
                                        .cloned()
                                        .unwrap_or_else(|| "Int".to_string())
                                })
                                .collect();
                            let mangled = worklist.request(tmpl, targs, info, rec_worklist);
                            out.push_str(&mangled);
                            out.push('(');
                            out.push_str(&rewritten_parts.join(", "));
                            out.push(')');
                            i = rp_idx + 1;
                            continue;
                        }
                    }
                }
            }
        }

        out.push_str(&body[i].text);
        i += 1;
    }

    out
}

fn find_matching_backward(toks: &[Tok], close_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut idx = close_idx;
    loop {
        if toks[idx].is_punct(close) {
            depth += 1;
        } else if toks[idx].is_punct(open) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
        if idx == 0 {
            break;
        }
        idx -= 1;
    }
    None
}

fn is_pipe_boundary_keyword(s: &str) -> bool {
    matches!(
        s,
        "let" | "var" | "if" | "else" | "match" | "return" | "for" | "in" | "while"
    )
}

fn find_pipe_lhs_start_simple(out_toks: &[Tok]) -> Option<usize> {
    let mut pos = prev_sig(out_toks, out_toks.len())?;
    let mut lhs_start: Option<usize> = None;

    loop {
        if out_toks[pos].is_punct(")") {
            let lp = find_matching_backward(out_toks, pos, "(", ")")?;
            lhs_start = Some(lp);
            let Some(p) = prev_sig(out_toks, lp) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = prev_sig(out_toks, lt) {
                        if out_toks[head].kind == TokKind::Ident
                            && !is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                            pos = head;
                            if let Some(before) = prev_sig(out_toks, pos) {
                                if out_toks[before].is_punct(".") {
                                    pos = before;
                                    continue;
                                }
                            }
                            break;
                        }
                    }
                }
                break;
            }
            if out_toks[p].kind == TokKind::Ident && !is_pipe_boundary_keyword(&out_toks[p].text) {
                lhs_start = Some(p);
                pos = p;
                if let Some(before) = prev_sig(out_toks, pos) {
                    if out_toks[before].is_punct(".") {
                        pos = before;
                        continue;
                    }
                }
                break;
            }
            break;
        } else if out_toks[pos].is_punct("}") {
            let lb = find_matching_backward(out_toks, pos, "{", "}")?;
            lhs_start = Some(lb);
            let Some(p) = prev_sig(out_toks, lb) else {
                break;
            };
            if out_toks[p].is_punct(">") {
                if let Some(lt) = find_matching_backward(out_toks, p, "<", ">") {
                    if let Some(head) = prev_sig(out_toks, lt) {
                        if out_toks[head].kind == TokKind::Ident
                            && !is_pipe_boundary_keyword(&out_toks[head].text)
                        {
                            lhs_start = Some(head);
                            break;
                        }
                    }
                }
                break;
            }
            if out_toks[p].kind == TokKind::Ident && !is_pipe_boundary_keyword(&out_toks[p].text) {
                lhs_start = Some(p);
            }
            break;
        } else if out_toks[pos].is_punct(".") {
            let Some(p) = prev_sig(out_toks, pos) else {
                break;
            };
            pos = p;
            continue;
        } else if out_toks[pos].kind == TokKind::Number || out_toks[pos].kind == TokKind::StrLit {
            lhs_start = Some(pos);
            break;
        } else if out_toks[pos].kind == TokKind::Ident
            && !is_pipe_boundary_keyword(&out_toks[pos].text)
        {
            lhs_start = Some(pos);
            let Some(p) = prev_sig(out_toks, pos) else {
                break;
            };
            if out_toks[p].is_punct(".") {
                pos = p;
                continue;
            }
            break;
        } else {
            break;
        }
    }

    lhs_start
}

/// Lightweight fallback pipe expander (`lhs |> f`, `lhs |> f(a)`, `lhs |> f<T>`)
/// used when generic record declarations have not yet been monomorphized and
/// `desugar_surface_gift` has not yet run on the concrete record names.
fn desugar_pipes_in_toks(toks: &[Tok]) -> String {
    let mut out_toks: Vec<Tok> = Vec::with_capacity(toks.len());
    let mut i = 0usize;

    while i < toks.len() {
        if toks[i].is_punct("(") {
            if let Some(rp) = find_matching(toks, i, "(", ")") {
                out_toks.push(toks[i].clone());
                let inner = desugar_pipes_in_toks(&toks[i + 1..rp]);
                out_toks.extend(lex_simple(&inner));
                out_toks.push(toks[rp].clone());
                i = rp + 1;
                continue;
            }
        }
        if toks[i].is_punct("{") {
            if let Some(rb) = find_matching(toks, i, "{", "}") {
                out_toks.push(toks[i].clone());
                let inner = desugar_pipes_in_toks(&toks[i + 1..rb]);
                out_toks.extend(lex_simple(&inner));
                out_toks.push(toks[rb].clone());
                i = rb + 1;
                continue;
            }
        }
        if toks[i].is_punct("|>") {
            if let (Some(lhs_start), Some(rhs_first)) = (
                find_pipe_lhs_start_simple(&out_toks),
                next_sig(toks, i + 1),
            ) {
                if toks[rhs_first].kind == TokKind::Ident {
                    let lhs_toks: Vec<Tok> = out_toks.drain(lhs_start..).collect();
                    let lhs_str = render_toks(&lhs_toks).trim().to_string();
                    let func_name = &toks[rhs_first].text;
                    let (callee_head, after_head) =
                        if let Some(lt) = next_sig(toks, rhs_first + 1) {
                            if toks[lt].is_punct("<") {
                                if let Some(gt) = find_matching(toks, lt, "<", ">") {
                                    (
                                        format!("{func_name}{}", render_toks(&toks[lt..=gt])),
                                        gt + 1,
                                    )
                                } else {
                                    (func_name.clone(), rhs_first + 1)
                                }
                            } else {
                                (func_name.clone(), rhs_first + 1)
                            }
                        } else {
                            (func_name.clone(), rhs_first + 1)
                        };

                    let (call_str, rhs_end) = if let Some(lp) = next_sig(toks, after_head) {
                        if toks[lp].is_punct("(") {
                            if let Some(rp) = find_matching(toks, lp, "(", ")") {
                                let args = desugar_pipes_in_toks(&toks[lp + 1..rp]);
                                let args_trimmed = args.trim();
                                let call = if args_trimmed.is_empty() {
                                    format!("{callee_head}({lhs_str})")
                                } else {
                                    format!("{callee_head}({lhs_str}, {args_trimmed})")
                                };
                                (call, rp + 1)
                            } else {
                                (format!("{callee_head}({lhs_str})"), after_head)
                            }
                        } else {
                            (format!("{callee_head}({lhs_str})"), after_head)
                        }
                    } else {
                        (format!("{callee_head}({lhs_str})"), after_head)
                    };

                    out_toks.extend(lex_simple(&call_str));
                    i = rhs_end;
                    continue;
                }
            }
        }
        out_toks.push(toks[i].clone());
        i += 1;
    }

    render_toks(&out_toks)
}

fn desugar_pipes_fallback(source: &str) -> String {
    if !source.contains("|>") {
        return source.to_string();
    }
    let toks = lex_simple(source);
    desugar_pipes_in_toks(&toks)
}

/// Rewrites generic record type applications (`Pair<Int, Bool>`) inside a
/// non-generic function's parameter/return signature (`(...) -> Ret`).
fn rewrite_signature_tokens(
    sig_toks: &[Tok],
    info: &SpineModuleInfo,
    rec_worklist: &mut RecordMonoWorklist,
) -> String {
    let mut out = String::with_capacity(sig_toks.len() * 4);
    let mut i = 0usize;
    while i < sig_toks.len() {
        if sig_toks[i].kind == TokKind::Ident
            && info.generic_records.contains_key(&sig_toks[i].text)
        {
            if let Some(lt) = next_sig(sig_toks, i + 1) {
                if sig_toks[lt].is_punct("<") {
                    if let Some(gt) = find_matching(sig_toks, lt, "<", ">") {
                        let raw_ty = render_toks(&sig_toks[i..=gt]);
                        let resolved = resolve_type_expr(&raw_ty, info, rec_worklist);
                        out.push_str(&resolved);
                        i = gt + 1;
                        continue;
                    }
                }
            }
        }
        out.push_str(&sig_toks[i].text);
        i += 1;
    }
    out
}

/// Reconstructs an owned value for a borrow-first `Record` or `Enum` parameter
/// when returned directly from a monomorphized function (e.g. `id_mono_rec(x)`),
/// guaranteeing zero `&Rec` vs `Rec` mismatches and zero `.clone()` calls under
/// `spine_stage6_rust0` and `rustc --edition 2024 -C opt-level=3 -D warnings`.
fn owned_reconstruction_for_param(
    param_name: &str,
    ret_ty: &str,
    info: &SpineModuleInfo,
    rec_worklist: &RecordMonoWorklist,
) -> Option<String> {
    if let Some(fields) = lookup_record_fields(ret_ty, info, rec_worklist) {
        let field_inits: Vec<String> = fields
            .iter()
            .map(|(fname, _)| format!("{fname}: {param_name}.{fname}"))
            .collect();
        return Some(format!("{ret_ty} {{ {} }}", field_inits.join(", ")));
    }
    if let Some(variants) = info.enums.get(ret_ty) {
        let arms: Vec<String> = variants
            .iter()
            .map(|v| format!("{ret_ty}.{v} => {ret_ty}.{v}"))
            .collect();
        return Some(format!("match {param_name} {{ {}, }}", arms.join(", ")));
    }
    None
}

/// Rewrites direct borrowed-parameter returns inside a specialized function body
/// (supporting bare `x` as well as `if cond { a } else { b }` tails) so owned
/// `Record`/`Enum` return types compile cleanly under Rust-0 borrow-first ABI.
fn ensure_owned_return_expr(
    body_str: &str,
    ret_ty: &str,
    borrowed_ret_params: &BTreeSet<String>,
    info: &SpineModuleInfo,
    rec_worklist: &RecordMonoWorklist,
) -> String {
    if borrowed_ret_params.is_empty()
        || (lookup_record_fields(ret_ty, info, rec_worklist).is_none()
            && !info.enums.contains_key(ret_ty))
    {
        return body_str.to_string();
    }

    let trimmed = body_str.trim();
    if borrowed_ret_params.contains(trimmed) {
        if let Some(recon) = owned_reconstruction_for_param(trimmed, ret_ty, info, rec_worklist) {
            return format!("\n    {recon}\n");
        }
    }

    let toks = lex_simple(body_str);
    if let Some(first) = next_sig(&toks, 0) {
        if toks[first].is_ident("if") {
            let mut out = String::with_capacity(body_str.len() + 64);
            let mut i = 0usize;
            while i < toks.len() {
                if toks[i].is_punct("{") {
                    if let Some(rb) = find_matching(&toks, i, "{", "}") {
                        let inner_str = render_toks(&toks[i + 1..rb]);
                        let inner_trimmed = inner_str.trim();
                        if borrowed_ret_params.contains(inner_trimmed) {
                            if let Some(recon) = owned_reconstruction_for_param(
                                inner_trimmed,
                                ret_ty,
                                info,
                                rec_worklist,
                            ) {
                                out.push_str("{ ");
                                out.push_str(&recon);
                                out.push_str(" }");
                                i = rb + 1;
                                continue;
                            }
                        }
                    }
                }
                out.push_str(&toks[i].text);
                i += 1;
            }
            return out;
        }
    }

    body_str.to_string()
}

fn normalize_generic_records_and_fns_round(source: &str) -> String {
    let toks = lex_simple(source);
    let info = collect_spine_module_info(&toks);
    if info.generic_fns.is_empty() && info.generic_records.is_empty() {
        return source.to_string();
    }

    let mut rec_worklist = RecordMonoWorklist::new();
    let mut worklist = MonoWorklist::new(info.mono_fn_rets.clone());
    let empty_subst: BTreeMap<String, String> = BTreeMap::new();

    // 1. Rewrite all non-generic function signatures & bodies, discovering initial
    //    generic record and generic function instantiations.
    let mut mono_sig_rewrites: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    let mut mono_body_rewrites: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for mf in &info.mono_fns {
        let rewritten_sig =
            rewrite_signature_tokens(&toks[mf.sig_start..mf.sig_end], &info, &mut rec_worklist);
        mono_sig_rewrites.insert(mf.sig_start, (mf.sig_end, rewritten_sig));

        let mut env = BTreeMap::new();
        for (pname, pty) in &mf.params {
            let resolved_ty = resolve_type_expr(pty, &info, &mut rec_worklist);
            env.insert(pname.clone(), resolved_ty);
        }
        let rewritten = rewrite_body_tokens(
            &toks[mf.body_start..mf.body_end],
            &env,
            &empty_subst,
            &info,
            &mut worklist,
            &mut rec_worklist,
        );
        mono_body_rewrites.insert(mf.body_start, (mf.body_end, rewritten));
    }

    // 2. Drain function worklist (handles transitive & nested generic calls).
    let mut emitted_specs: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    let max_specializations = 64usize;

    while cursor < worklist.queue.len() && cursor < max_specializations {
        let (fn_name, type_args) = worklist.queue[cursor].clone();
        cursor += 1;

        let Some(tmpl) = info.generic_fns.get(&fn_name) else {
            continue;
        };

        let mut subst = BTreeMap::new();
        for (tp, ta) in tmpl.type_params.iter().zip(type_args.iter()) {
            subst.insert(tp.clone(), ta.clone());
        }

        let mangled = mangle_generic_fn(&fn_name, &type_args);
        let mut concrete_params = Vec::with_capacity(tmpl.params.len());
        let mut env = BTreeMap::new();
        let raw_ret = subst_type_name(&tmpl.ret_ty, &subst);
        let concrete_ret = resolve_type_expr(&raw_ret, &info, &mut rec_worklist);
        let mut borrowed_ret_params = BTreeSet::new();

        for (pname, pty) in &tmpl.params {
            let raw_cty = subst_type_name(pty, &subst);
            let cty = resolve_type_expr(&raw_cty, &info, &mut rec_worklist);
            env.insert(pname.clone(), cty.clone());
            if cty == concrete_ret {
                borrowed_ret_params.insert(pname.clone());
            }
            concrete_params.push(format!("{pname}: {cty}"));
        }

        let raw_body = rewrite_body_tokens(
            &toks[tmpl.body_start..tmpl.body_end],
            &env,
            &subst,
            &info,
            &mut worklist,
            &mut rec_worklist,
        );
        let owned_body = ensure_owned_return_expr(
            &raw_body,
            &concrete_ret,
            &borrowed_ret_params,
            &info,
            &rec_worklist,
        );

        let spec_fn = format!(
            "fn {mangled}({}) -> {concrete_ret} {{{owned_body}}}",
            concrete_params.join(", ")
        );
        emitted_specs.push(spec_fn);
    }

    // 3. Collect specialized PascalCase record declarations in deterministic request order.
    let mut emitted_records: Vec<String> = Vec::with_capacity(rec_worklist.ordered.len());
    for (rec_name, type_args) in &rec_worklist.ordered {
        if let Some(tmpl) = info.generic_records.get(rec_name) {
            let mangled = mangle_generic_record(rec_name, type_args);
            if let Some(fields) = rec_worklist.concrete_fields.get(&mangled) {
                let field_strs: Vec<String> = fields
                    .iter()
                    .map(|(fname, fty)| format!("{fname}: {fty}"))
                    .collect();
                let vis = if tmpl.is_pub { "pub " } else { "" };
                emitted_records.push(format!(
                    "{vis}type {mangled} = {{ {} }};",
                    field_strs.join(", ")
                ));
            }
        }
    }

    // 4. Reconstruct module source: replace generic record templates with PascalCase
    //    specialized records, replace generic fn templates with snake_case specialized fns,
    //    and splice rewritten non-generic signatures & bodies.
    let mut generic_record_spans: BTreeMap<usize, usize> = BTreeMap::new();
    for tmpl in info.generic_records.values() {
        generic_record_spans.insert(tmpl.decl_start, tmpl.decl_end);
    }
    let mut generic_fn_spans: BTreeMap<usize, usize> = BTreeMap::new();
    for tmpl in info.generic_fns.values() {
        generic_fn_spans.insert(tmpl.decl_start, tmpl.decl_end);
    }

    let mut out = String::with_capacity(
        source.len() + emitted_records.len() * 96 + emitted_specs.len() * 128,
    );
    let mut records_inserted = false;
    let mut specs_inserted = false;
    let mut i = 0usize;

    while i < toks.len() {
        if let Some(&decl_end) = generic_record_spans.get(&i) {
            if !records_inserted {
                for rec_decl in &emitted_records {
                    out.push_str(rec_decl);
                    out.push('\n');
                }
                records_inserted = true;
            }
            i = decl_end + 1;
            continue;
        }
        if let Some(&decl_end) = generic_fn_spans.get(&i) {
            if !specs_inserted {
                for spec in &emitted_specs {
                    out.push_str(spec);
                    out.push_str("\n\n");
                }
                specs_inserted = true;
            }
            i = decl_end + 1;
            continue;
        }
        if let Some((sig_end, rewritten_sig)) = mono_sig_rewrites.get(&i) {
            out.push_str(rewritten_sig);
            i = *sig_end;
            continue;
        }
        if let Some((body_end, rewritten)) = mono_body_rewrites.get(&i) {
            out.push_str(rewritten);
            i = *body_end;
            continue;
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    out
}

/// Lightweight, deterministic, idempotent generic call-site & generic record
/// monomorphizer for the 6-stage single spine.
///
/// Iterates up to 4 fixed-point rounds combining:
/// - Surface desugaring (`desugar_surface_gift` plus pipe expansion fallback when
///   generic record declarations have not yet been instantiated)
/// - Generic record specialization (`type Boxed<T> = { val: T };`,
///   `type Pair<A, B> = { first: A, second: B };` with explicit `Pair<Int, Bool> { ... }`
///   or inferred `Pair { ... }` lowered into PascalCase `PairMonoIntBool`)
/// - Nested generic function specialization (`id(id(x))`, `select_left(id(x), id(b))`,
///   `v |> id |> id`) resolving inner calls first so outer calls infer concrete types.
///
/// If no generic declarations remain, returns the canonical source untouched.
pub fn normalize_generic_calls_for_spine(source: &str) -> String {
    let mut current = source.to_string();

    for _round in 0..4 {
        let toks = lex_simple(&current);
        let info = collect_spine_module_info(&toks);

        let after_surface = if !info.generic_records.is_empty() {
            // Expand pipes before generic record/function monomorphization so
            // record literals and nested calls see canonical call syntax.
            desugar_pipes_fallback(&current)
        } else {
            match desugar_surface_gift(&current) {
                Ok(rep) => rep.canonical_source,
                Err(_) => desugar_pipes_fallback(&current),
            }
        };

        let next = normalize_generic_records_and_fns_round(&after_surface);
        if next == current {
            break;
        }
        current = next;
    }

    current
}

// ============================================================================
// Valid Polymorphic & Generic `.gift` Program Generators (~65% of Corpus)
// ============================================================================

/// Template 1: Single-parameter generics (`id<T>`, `apply_twice<T>`) instantiated
/// across `Int`, `Bool`, nominal `Rec`, and nominal `Kind` using explicit type args,
/// inferred type args, pipes (`|>`), record spreads (`..base`), bounded `for` loops,
/// exhaustive `match`, and checked arithmetic (`+?`, `-?`, `*?`).
fn generate_valid_single_param_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Kind");
    let rec_name = fresh_upper(rng, &mut used, "Rec");
    let f1 = fresh_lower(rng, &mut used, "gross");
    let f2 = fresh_lower(rng, &mut used, "basis");
    let f3 = fresh_lower(rng, &mut used, "tag");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let twice_fn = fresh_lower(rng, &mut used, "apply_twice");
    let score_fn = fresh_lower(rng, &mut used, "score");
    let classify_fn = fresh_lower(rng, &mut used, "classify");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 12);
    let w1 = rng.range_i128(2, 9);
    let w2 = rng.range_i128(1, 15);

    let init_x = rng.range_i128(10, 60);
    let base_g = rng.range_i128(15, 70);
    let base_b = rng.range_i128(5, 40);
    let bump = rng.range_i128(2, 18);
    let rounds = rng.range_i128(3, 6);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, init_x, base_b);
    let bonus = rng.range_i128(3, 25);

    let score_oracle = |v_idx: usize, val: i128| -> i128 {
        match v_idx {
            0 => val + w0,
            1 => val * w1,
            _ => val - w2,
        }
    };

    let mut total = init_x;
    for i in 0..rounds {
        let v_idx = if i == 0 {
            0
        } else if i == 1 {
            1
        } else {
            2
        };
        let step_rec_f1 = base_g + i * bump;
        let step_rec_f2 = base_b + i;
        let upd_f1 = step_rec_f1 + bump;
        let s = score_oracle(v_idx, upd_f1 - step_rec_f2);
        total += s;
    }
    let flag_bonus = if cmp_holds { bonus * 2 } else { bonus };
    let tail_k0 = score_oracle(0, init_x);
    let tail_k1 = score_oracle(1, base_b);
    let tail_k2 = score_oracle(2, bump);
    let expected = total + flag_bonus + tail_k0 + tail_k1 + tail_k2;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {twice_fn}<T>(x: T) -> T {{\n\
         \x20   {id_fn}({id_fn}(x))\n\
         }}\n\n\
         fn {classify_fn}(idx: Int) -> {enum_name} {{\n\
         \x20   if idx == 0 {{\n\
         \x20       {enum_name}.{v0}\n\
         \x20   }} else if idx == 1 {{\n\
         \x20       {enum_name}.{v1}\n\
         \x20   }} else {{\n\
         \x20       {enum_name}.{v2}\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}(k: {enum_name}, val: Int) -> Int {{\n\
         \x20   match k {{\n\
         \x20       {enum_name}.{v0} => val +? {w0},\n\
         \x20       {enum_name}.{v1} => val *? {w1},\n\
         \x20       {enum_name}.{v2} => val -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let start_v = {id_fn}<Int>({init_x});\n\
         \x20   var acc: Int = start_v |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let k_cur = {classify_fn}(i);\n\
         \x20       let r_base = {rec_name} {{ {f1}: {base_g} +? (i *? {bump}), {f2}: {base_b} +? i, {f3}: k_cur }};\n\
         \x20       let r_echo = {twice_fn}<{rec_name}>(r_base);\n\
         \x20       let r_upd = {rec_name} {{ ..r_echo, {f1}: r_echo.{f1} +? {bump} }};\n\
         \x20       let diff = r_upd.{f1} -? r_upd.{f2};\n\
         \x20       let step_s = {score_fn}(r_upd.{f3}, diff);\n\
         \x20       acc = acc +? {id_fn}(step_s);\n\
         \x20   }}\n\
         \x20   let cond_flag = {id_fn}<Bool>(start_v {cmp_op} {base_b});\n\
         \x20   let flag_adj = if {twice_fn}(cond_flag) {{ {bonus} *? 2 }} else {{ {bonus} }};\n\
         \x20   let k0 = {id_fn}<{enum_name}>({enum_name}.{v0});\n\
         \x20   let k1 = {twice_fn}({enum_name}.{v1});\n\
         \x20   let k2 = {enum_name}.{v2} |> {id_fn};\n\
         \x20   let tail = {score_fn}(k0, start_v) +? {score_fn}(k1, {base_b}) +? {score_fn}(k2, {bump});\n\
         \x20   acc +? flag_adj +? tail\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Template 2: Multi-parameter generics (`select_left<A, B>`, `fold_pair<A, B>`)
/// with `_`-prefixed unused type-carrier parameters (zero `unused_variables` warnings
/// under `rustc -D warnings`), explicit & inferred type args, pipes, spreads, and match.
fn generate_valid_multi_param_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Mode");
    let rec_name = fresh_upper(rng, &mut used, "Entry");
    let f1 = fresh_lower(rng, &mut used, "amt");
    let f2 = fresh_lower(rng, &mut used, "fee");
    let f3 = fresh_lower(rng, &mut used, "mode");

    let sel_fn = fresh_lower(rng, &mut used, "select_left");
    let fold_fn = fresh_lower(rng, &mut used, "fold_pair");
    let id_fn = fresh_lower(rng, &mut used, "id");
    let eval_fn = fresh_lower(rng, &mut used, "eval_mode");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(3, 15);
    let w1 = rng.range_i128(2, 8);
    let w2 = rng.range_i128(1, 14);
    let fold_mult = rng.range_i128(2, 5);
    let fold_bias = rng.range_i128(1, 11);

    let x0 = rng.range_i128(12, 80);
    let fee0 = rng.range_i128(2, 20);
    let extra = rng.range_i128(3, 25);
    let rounds = rng.range_i128(2, 5);

    let eval_oracle = |v_idx: usize, amt: i128| -> i128 {
        match v_idx {
            0 => amt + w0,
            1 => amt * w1,
            _ => amt - w2,
        }
    };

    let mut acc = x0;
    for i in 0..rounds {
        let cur_amt = x0 + i * extra;
        let upd_fee = fee0 + i;
        let fold_v = (cur_amt - upd_fee) * fold_mult + fold_bias;
        acc += fold_v;
    }
    let m0 = eval_oracle(0, x0);
    let m1 = eval_oracle(1, fee0 + extra);
    let m2 = eval_oracle(2, x0 + extra);
    let expected = acc + m0 + m1 + m2;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn {fold_fn}<A, B>(_a: A, _b: B, weight: Int) -> Int {{\n\
         \x20   (weight *? {fold_mult}) +? {fold_bias}\n\
         }}\n\n\
         fn {eval_fn}(m: {enum_name}, v: Int) -> Int {{\n\
         \x20   match m {{\n\
         \x20       {enum_name}.{v0} => v +? {w0},\n\
         \x20       {enum_name}.{v1} => v *? {w1},\n\
         \x20       {enum_name}.{v2} => v -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let left_i = {sel_fn}<Int, Bool>({x0}, true);\n\
         \x20   var total: Int = left_i |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let r0 = {rec_name} {{ {f1}: {x0} +? (i *? {extra}), {f2}: {fee0}, {f3}: {enum_name}.{v0} }};\n\
         \x20       let r1 = {sel_fn}(r0, false);\n\
         \x20       let r2 = {rec_name} {{ ..r1, {f2}: r1.{f2} +? i }};\n\
         \x20       let net = r2.{f1} -? r2.{f2};\n\
         \x20       let fp = {fold_fn}<{rec_name}, {enum_name}>(r2, {enum_name}.{v1}, net);\n\
         \x20       total = total +? fp;\n\
         \x20   }}\n\
         \x20   let k0 = {sel_fn}<{enum_name}, Int>({enum_name}.{v0}, {x0});\n\
         \x20   let k1 = {sel_fn}({enum_name}.{v1}, true);\n\
         \x20   let k2 = {enum_name}.{v2} |> {id_fn};\n\
         \x20   let s0 = {eval_fn}(k0, left_i);\n\
         \x20   let s1 = {eval_fn}(k1, {fee0} +? {extra});\n\
         \x20   let s2 = {eval_fn}(k2, {x0} +? {extra});\n\
         \x20   total +? s0 +? s1 +? s2\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Template 3: Generic conditional selector `pick_if<T>(cond: Bool, a: T, b: T) -> T`
/// combined with `id<T>` across `Int`, `Bool`, `Rec`, and `Kind`, exercising all
/// branches, record spreads, bounded loops, and exhaustive match.
fn generate_valid_branching_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Tier");
    let rec_name = fresh_upper(rng, &mut used, "Slot");
    let f1 = fresh_lower(rng, &mut used, "hi");
    let f2 = fresh_lower(rng, &mut used, "lo");
    let f3 = fresh_lower(rng, &mut used, "tier");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let pick_fn = fresh_lower(rng, &mut used, "pick_if");
    let rate_fn = fresh_lower(rng, &mut used, "rate");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 10);
    let w1 = rng.range_i128(2, 7);
    let w2 = rng.range_i128(1, 12);

    let a_val = rng.range_i128(20, 75);
    let b_val = rng.range_i128(10, 65);
    let delta = rng.range_i128(2, 14);
    let rounds = rng.range_i128(2, 5);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, a_val, b_val);

    let rate_oracle = |v_idx: usize, x: i128| -> i128 {
        match v_idx {
            0 => x + w0,
            1 => x * w1,
            _ => x - w2,
        }
    };

    let chosen_int = if cmp_holds { a_val } else { b_val };
    let chosen_bool = cmp_holds;
    let mut acc = chosen_int;
    for i in 0..rounds {
        let is_zero = i == 0;
        let rec_hi = if is_zero { a_val + delta } else { b_val + i };
        let rec_lo = if is_zero { b_val } else { a_val };
        let rec_v = if is_zero { 0 } else { 1 };
        let upd_hi = rec_hi + delta;
        acc += rate_oracle(rec_v, upd_hi + rec_lo);
    }
    let tail_v = if chosen_bool { 0 } else { 2 };
    let expected = acc + rate_oracle(tail_v, chosen_int) + rate_oracle(2, delta);

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {pick_fn}<T>(cond: Bool, a: T, b: T) -> T {{\n\
         \x20   if cond {{\n\
         \x20       a\n\
         \x20   }} else {{\n\
         \x20       b\n\
         \x20   }}\n\
         }}\n\n\
         fn {rate_fn}(t: {enum_name}, x: Int) -> Int {{\n\
         \x20   match t {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let flag = {a_val} {cmp_op} {b_val};\n\
         \x20   let chosen_i = {pick_fn}<Int>(flag, {a_val}, {b_val});\n\
         \x20   let chosen_b = {pick_fn}<Bool>(flag, true, false);\n\
         \x20   var acc: Int = chosen_i |> {id_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let r_left = {rec_name} {{ {f1}: {a_val} +? {delta}, {f2}: {b_val}, {f3}: {enum_name}.{v0} }};\n\
         \x20       let r_right = {rec_name} {{ {f1}: {b_val} +? i, {f2}: {a_val}, {f3}: {enum_name}.{v1} }};\n\
         \x20       let r_sel = {pick_fn}<{rec_name}>(i == 0, r_left, r_right);\n\
         \x20       let r_upd = {rec_name} {{ ..r_sel, {f1}: r_sel.{f1} +? {delta} }};\n\
         \x20       acc = acc +? {rate_fn}(r_upd.{f3}, r_upd.{f1} +? r_upd.{f2});\n\
         \x20   }}\n\
         \x20   let k_sel = {pick_fn}(chosen_b, {enum_name}.{v0}, {enum_name}.{v2});\n\
         \x20   let k_tail = {id_fn}<{enum_name}>({enum_name}.{v2});\n\
         \x20   acc +? {rate_fn}(k_sel, chosen_i) +? {rate_fn}(k_tail, {delta})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Template 4: Kitchen-sink polymorphic program combining `id<T>`, `apply_twice<T>`,
/// `select_left<A, B>`, `fold_pair<A, B>`, pipes, record spreads, bounded loops,
/// and exhaustive match over all 3 enum variants.
fn generate_valid_kitchen_sink_poly(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "State");
    let rec_name = fresh_upper(rng, &mut used, "Ticket");
    let f1 = fresh_lower(rng, &mut used, "prin");
    let f2 = fresh_lower(rng, &mut used, "coupon");
    let f3 = fresh_lower(rng, &mut used, "state");

    let id_fn = fresh_lower(rng, &mut used, "id");
    let twice_fn = fresh_lower(rng, &mut used, "apply_twice");
    let sel_fn = fresh_lower(rng, &mut used, "select_left");
    let fold_fn = fresh_lower(rng, &mut used, "fold_pair");
    let score_fn = fresh_lower(rng, &mut used, "score");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(1, 12);
    let w1 = rng.range_i128(2, 6);
    let w2 = rng.range_i128(1, 10);
    let base_p = rng.range_i128(15, 60);
    let base_y = rng.range_i128(5, 30);
    let bump = rng.range_i128(2, 12);
    let rounds = rng.range_i128(2, 5);
    let fold_k = rng.range_i128(2, 4);

    let score_oracle = |v_idx: usize, x: i128| -> i128 {
        match v_idx {
            0 => x + w0,
            1 => x * w1,
            _ => x - w2,
        }
    };

    let mut total = base_p * fold_k;
    for i in 0..rounds {
        let p_i = base_p + i * bump;
        let y_i = base_y + bump;
        let s_i = score_oracle(if i == 0 { 0 } else { 1 }, p_i + y_i);
        total += s_i;
    }
    let tail = score_oracle(2, base_p - base_y) + score_oracle(0, bump);
    let expected = total + tail;

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type {rec_name} = {{ {f1}: Int, {f2}: Int, {f3}: {enum_name} }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {twice_fn}<T>(x: T) -> T {{\n\
         \x20   {id_fn}({id_fn}(x))\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn {fold_fn}<A, B>(_a: A, _b: B, weight: Int) -> Int {{\n\
         \x20   weight *? {fold_k}\n\
         }}\n\n\
         fn {score_fn}(s: {enum_name}, x: Int) -> Int {{\n\
         \x20   match s {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let seed_i = {fold_fn}<Int, Bool>({base_p}, true, {base_p});\n\
         \x20   var total: Int = seed_i |> {twice_fn};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let st = if i == 0 {{ {enum_name}.{v0} }} else {{ {enum_name}.{v1} }};\n\
         \x20       let r0 = {rec_name} {{ {f1}: {base_p} +? (i *? {bump}), {f2}: {base_y}, {f3}: st }};\n\
         \x20       let r1 = {sel_fn}<{rec_name}, Int>({twice_fn}(r0), i);\n\
         \x20       let r2 = {rec_name} {{ ..r1, {f2}: r1.{f2} +? {bump} }};\n\
         \x20       total = total +? {score_fn}(r2.{f3}, r2.{f1} +? r2.{f2});\n\
         \x20   }}\n\
         \x20   let k_end = {sel_fn}({enum_name}.{v2}, false) |> {id_fn};\n\
         \x20   let k_zero = {id_fn}<{enum_name}>({enum_name}.{v0});\n\
         \x20   total +? {score_fn}(k_end, {base_p} -? {base_y}) +? {score_fn}(k_zero, {bump})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

// ============================================================================
// Invalid Generic `.gift` Program Generators (~35% of Corpus)
// ============================================================================

/// Invalid Case 1: Conflicting type parameter instantiation
/// (`fn must_match<T>(a: T, _b: T) -> T { a }` called as `must_match(10, true)`).
fn generate_invalid_conflicting_type_param(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let fn_name = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 { "true" } else { "false" };

    let source = if rng.next_usize(2) == 0 {
        format!(
            "fn {fn_name}<T>(a: T, _b: T) -> T {{\n\
             \x20   a\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {fn_name}({n}, {b_lit})\n\
             }}\n"
        )
    } else {
        let rec_name = fresh_upper(rng, &mut used, "Box");
        let f1 = fresh_lower(rng, &mut used, "val");
        format!(
            "type {rec_name} = {{ {f1}: Int }};\n\n\
             fn {fn_name}<T>(a: T, _b: T) -> T {{\n\
             \x20   a\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   let r = {rec_name} {{ {f1}: {n} }};\n\
             \x20   let out = {fn_name}(r, {n});\n\
             \x20   out.{f1}\n\
             }}\n"
        )
    };

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Case 2: Explicit type argument mismatch (`id<Int>(true)` or `select_left<Int, Bool>(true, 10)`).
fn generate_invalid_explicit_type_arg_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 { "true" } else { "false" };

    let source = if rng.next_usize(2) == 0 {
        let id_fn = fresh_lower(rng, &mut used, "id");
        format!(
            "fn {id_fn}<T>(x: T) -> T {{\n\
             \x20   x\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {id_fn}<Int>({b_lit})\n\
             }}\n"
        )
    } else {
        let sel_fn = fresh_lower(rng, &mut used, "select_left");
        format!(
            "fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
             \x20   a\n\
             }}\n\n\
             fn main() -> Int {{\n\
             \x20   {sel_fn}<Int, Bool>({b_lit}, {n})\n\
             }}\n"
        )
    };

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Case 3: Arity mismatch on generic function call (`id(1, 2)` or `select_left<Int, Bool>(1)`).
fn generate_invalid_generic_arity_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let n1 = rng.range_i128(1, 100);
    let n2 = rng.range_i128(1, 100);

    let source = match rng.next_usize(3) {
        0 => {
            let id_fn = fresh_lower(rng, &mut used, "id");
            format!(
                "fn {id_fn}<T>(x: T) -> T {{\n\
                 \x20   x\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   {id_fn}({n1}, {n2})\n\
                 }}\n"
            )
        }
        1 => {
            let id_fn = fresh_lower(rng, &mut used, "id");
            format!(
                "fn {id_fn}<T>(x: T) -> T {{\n\
                 \x20   x\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   {id_fn}<Int>({n1}, {n2})\n\
                 }}\n"
            )
        }
        _ => {
            let sel_fn = fresh_lower(rng, &mut used, "select_left");
            format!(
                "fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
                 \x20   a\n\
                 }}\n\n\
                 fn main() -> Int {{\n\
                 \x20   {sel_fn}<Int, Bool>({n1})\n\
                 }}\n"
            )
        }
    };

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

// ============================================================================
// Public Corpus Generator & 3-Way Single-Spine Oracle
// ============================================================================

/// Deterministically generate `count` polymorphic & generic `.gift` programs
/// (~65% valid multi-type generic programs, ~35% invalid generic type/arity mutations).
pub fn generate_generics_corpus(base_seed: u64, count: usize) -> Vec<GenericFuzzCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x6E3E_71C5_A5A5_5A5A);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // 13 valid + 7 invalid per 20 cases => exact 65% valid / 35% invalid balance
        let slot = idx % 20;
        let case = if slot < 13 {
            match slot % 4 {
                0 => generate_valid_single_param_poly(case_seed, &mut case_rng),
                1 => generate_valid_multi_param_poly(case_seed, &mut case_rng),
                2 => generate_valid_branching_poly(case_seed, &mut case_rng),
                _ => generate_valid_kitchen_sink_poly(case_seed, &mut case_rng),
            }
        } else {
            match (slot - 13) % 3 {
                0 => generate_invalid_conflicting_type_param(case_seed, &mut case_rng),
                1 => generate_invalid_explicit_type_arg_mismatch(case_seed, &mut case_rng),
                _ => generate_invalid_generic_arity_mismatch(case_seed, &mut case_rng),
            }
        };
        corpus.push(case);
    }

    corpus
}

enum GenericVerdict {
    ValidPassed,
    InvalidRejected,
    Failed(String),
}

fn evaluate_single_generic_case(case: &GenericFuzzCase) -> GenericVerdict {
    let file_name = format!("gen_fuzz_{:016x}.gift", case.seed);
    let crate_name = format!("gen_fuzz_{:016x}", case.seed);
    let normalized = normalize_generic_calls_for_spine(&case.source);

    // Leg 1: Unified 6-stage check (Stages 1-5: CST/HIR, THIR, MIR/SSA, Wall 2)
    match spine_check_source(&file_name, &normalized) {
        Err(diags) => {
            if !case.expect_valid {
                let has_type_diag = diags.iter().any(|d| d.code.starts_with("E-TYP-"));
                return if has_type_diag {
                    GenericVerdict::InvalidRejected
                } else {
                    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
                    GenericVerdict::Failed(format!(
                        "invalid generic case rejected without E-TYP-* code: {codes:?}"
                    ))
                };
            }
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                .collect();
            return GenericVerdict::Failed(format!(
                "valid generic case failed spine_check_source: {}",
                rendered.join("; ")
            ));
        }
        Ok(report) => {
            if !case.expect_valid {
                return GenericVerdict::Failed(
                    "invalid generic case unexpectedly passed spine_check_source".to_string(),
                );
            }
            if report.stages_passed.len() < 4 {
                return GenericVerdict::Failed(format!(
                    "spine_check_source passed fewer than 4 stages: {:?}",
                    report.stages_passed
                ));
            }
        }
    }

    // Leg 2: Stage 6A Rust-0 codegen
    let built = match spine_build_source(&crate_name, &file_name, &normalized) {
        Ok(b) => b,
        Err(diags) => {
            let rendered: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            return GenericVerdict::Failed(format!(
                "spine_build_source failed: {}",
                rendered.join("; ")
            ));
        }
    };
    if !built.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]") {
        return GenericVerdict::Failed(
            "Rust-0 output missing `#![forbid(unsafe_code)]`".to_string(),
        );
    }
    if !built.rust_artifact.cargo_toml.contains("edition = \"2024\"") {
        return GenericVerdict::Failed(
            "Rust-0 Cargo.toml missing `edition = \"2024\"`".to_string(),
        );
    }
    if !built.rust_artifact.lib_rs.contains("pub fn main") {
        return GenericVerdict::Failed("Rust-0 output missing `pub fn main`".to_string());
    }

    // Leg 3: Stage 6B full-feature `gift-vm` execution vs analytical `i128` oracle
    if let Some(expected_val) = case.expected_int_result {
        match spine_run_source(&file_name, &normalized, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    return GenericVerdict::Failed(format!(
                        "VM fuel {} exceeded static wcf_upper {}",
                        vm_run.fuel_used, vm_run.wcf_upper
                    ));
                }
                match vm_run.value {
                    VmVal::Int(actual) if actual == expected_val => GenericVerdict::ValidPassed,
                    VmVal::Int(actual) => GenericVerdict::Failed(format!(
                        "VM result mismatch: expected {expected_val}, got {actual}"
                    )),
                    other => GenericVerdict::Failed(format!(
                        "VM returned non-Int value: expected Int({expected_val}), got {other:?}"
                    )),
                }
            }
            Err(diags) => {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                GenericVerdict::Failed(format!(
                    "spine_run_source failed: {}",
                    rendered.join("; ")
                ))
            }
        }
    } else {
        GenericVerdict::ValidPassed
    }
}

/// Runs the 3-way single-spine oracle over `count` deterministically generated
/// polymorphic/generic `.gift` programs.
pub fn run_generics_combinatorial_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_generics_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_generic_case(case)));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(GenericVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(GenericVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(GenericVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "case #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

// ============================================================================
// Live `rustc --edition 2024 -C opt-level=3 -D warnings` Batch Differential Oracle
// ============================================================================

fn strip_crate_header_for_module(lib_rs: &str) -> String {
    let mut body = String::with_capacity(lib_rs.len());
    for line in lib_rs.lines() {
        let trimmed = line.trim();
        if trimmed == "#![forbid(unsafe_code)]" || trimmed.starts_with("//!") {
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    body.replace("pub fn main(", "pub fn gift_main(")
}

/// Compiles `valid_count` valid polymorphic `.gift` programs via `spine_build_source`,
/// bundles them as `pub mod case_k { ... }` into a single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` binary, executes it, and verifies
/// 100% bit-exact parity across native `rustc -O3`, `gift-vm`, and the analytical `i128` oracle.
pub fn run_generics_live_rustc_differential_batch(
    base_seed: u64,
    valid_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed ^ 0xD1FF_6E3E_1234_5678);
    let mut bundled_rs = String::with_capacity(valid_count * 2560 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = match idx % 4 {
            0 => generate_valid_single_param_poly(case_seed, &mut case_rng),
            1 => generate_valid_multi_param_poly(case_seed, &mut case_rng),
            2 => generate_valid_branching_poly(case_seed, &mut case_rng),
            _ => generate_valid_kitchen_sink_poly(case_seed, &mut case_rng),
        };
        let file_name = format!("gen_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("gen_live_{idx}_{:016x}", case.seed);
        let normalized = normalize_generic_calls_for_spine(&case.source);

        let Some(expected_oracle) = case.expected_int_result else {
            report.parity_mismatches.push(format!(
                "case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            ));
            continue;
        };

        let vm_val = match spine_run_source(&file_name, &normalized, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "case #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
                            case.seed
                        ));
                        continue;
                    }
                }
            }
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &normalized) {
            Ok(b) => b,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !built.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]") {
            report.rustc_warnings_or_errors.push(format!(
                "case #{idx} (seed=0x{:016x}): generated Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_module(&built.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle));
    }

    if expected_cases.is_empty() {
        return report;
    }

    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = LIVE_GENERICS_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_generics_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to create temp dir {}: {err}", tmp_dir.display()));
        return report;
    }

    let rs_path = tmp_dir.join("generics_batch_driver.rs");
    let bin_path = tmp_dir.join("generics_batch_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to write bundled Rust source: {err}"));
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }

    let compile_out = match Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            report
                .rustc_warnings_or_errors
                .push(format!("failed to invoke rustc: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr).trim().to_string();
    if !compile_out.status.success() {
        report.rustc_warnings_or_errors.push(if stderr_text.is_empty() {
            format!("rustc exited with status {}", compile_out.status)
        } else {
            stderr_text
        });
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }
    if !stderr_text.is_empty() {
        report.rustc_warnings_or_errors.push(stderr_text);
    }

    report.cases_compiled = expected_cases.len();

    let run_out = match Command::new(&bin_path).output() {
        Ok(out) => out,
        Err(err) => {
            report
                .parity_mismatches
                .push(format!("failed to execute compiled batch binary: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("CASE:") {
            let mut parts = rest.splitn(2, ':');
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next()) {
                if let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>()) {
                    native_results.insert(idx, val);
                }
            }
        }
    }

    for &(idx, seed, vm_val, expected_oracle) in &expected_cases {
        match native_results.get(&idx).copied() {
            Some(native_val) if native_val == vm_val && native_val == expected_oracle => {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "case #{idx} (seed=0x{seed:016x}): missing native output line for CASE:{idx}"
                ));
            }
        }
    }

    report
}

// ============================================================================
// Nested Generics & Generic Records Corpus, 3-Way Oracle, and Live `rustc` Batch
// ============================================================================

/// Valid Nested Template A: Exercises nested generic calls (`id(id(v))`,
/// `select_left(id(v1), id(v2))`), chained pipes into generic functions
/// (`v |> id |> id`), explicit `Pair<Int, Bool> { ... }` -> `PairMonoIntBool`,
/// and inferred `Boxed { ... }` -> `BoxedMonoInt` + `Pair { ... }`.
fn generate_valid_nested_calls_and_pipes(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let sel_fn = fresh_lower(rng, &mut used, "select_left");

    let init_v = rng.range_i128(10, 60);
    let thresh = rng.range_i128(15, 55);
    let bonus = rng.range_i128(3, 25);
    let step_base = rng.range_i128(5, 40);
    let step_mul = rng.range_i128(2, 9);
    let first_mul = rng.range_i128(2, 5);
    let rest_add = rng.range_i128(1, 15);
    let rounds = rng.range_i128(2, 5);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, init_v, thresh);

    let mut acc = if cmp_holds { init_v + bonus } else { init_v };
    for i in 0..rounds {
        let step_v = step_base + i * step_mul;
        let term = if i == 0 {
            step_v * first_mul
        } else {
            step_v + rest_add
        };
        acc += term;
    }

    let source = format!(
        "type Boxed<T> = {{ val: T }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let base_v = {init_v} |> {id_fn} |> {id_fn};\n\
         \x20   let flag = {id_fn}({id_fn}(base_v {cmp_op} {thresh}));\n\
         \x20   let p_exp = Pair<Int, Bool> {{ first: {sel_fn}({id_fn}(base_v), {id_fn}(flag)), second: flag }};\n\
         \x20   let p_echo = {id_fn}({id_fn}(p_exp));\n\
         \x20   var acc: Int = if p_echo.second {{ p_echo.first +? {bonus} }} else {{ p_echo.first }};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let step_v = ({step_base} +? (i *? {step_mul})) |> {id_fn} |> {id_fn};\n\
         \x20       let b_inf = Boxed {{ val: {id_fn}({id_fn}(step_v)) }};\n\
         \x20       let b_echo = {sel_fn}({id_fn}(b_inf), {id_fn}(i));\n\
         \x20       let p_inf = Pair {{ first: b_echo.val, second: i == 0 }};\n\
         \x20       let term = if p_inf.second {{ p_inf.first *? {first_mul} }} else {{ p_inf.first +? {rest_add} }};\n\
         \x20       acc = acc +? term;\n\
         \x20   }}\n\
         \x20   acc\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(acc),
    }
}

/// Valid Nested Template B: Multi-instantiation generic records (`Pair<Int, Enum>`,
/// `Pair<Int, Bool>`, `Boxed<Bool>`, `Boxed<Int>`, `Boxed<Enum>`) with nested
/// `pick_if(flag_box.val, id(p_a), id(p_b))`, pipes, and exhaustive enum match.
fn generate_valid_generic_records_and_enum_poly(
    seed: u64,
    rng: &mut SplitMix64,
) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let enum_name = fresh_upper(rng, &mut used, "Kind");
    let id_fn = fresh_lower(rng, &mut used, "id");
    let pick_fn = fresh_lower(rng, &mut used, "pick_if");
    let score_fn = fresh_lower(rng, &mut used, "score");

    let offset = rng.next_usize(VARIANT_STEMS.len());
    let v0 = format!("{}0", VARIANT_STEMS[offset % VARIANT_STEMS.len()]);
    let v1 = format!("{}1", VARIANT_STEMS[(offset + 1) % VARIANT_STEMS.len()]);
    let v2 = format!("{}2", VARIANT_STEMS[(offset + 2) % VARIANT_STEMS.len()]);

    let w0 = rng.range_i128(2, 12);
    let w1 = rng.range_i128(2, 7);
    let w2 = rng.range_i128(1, 10);
    let a_val = rng.range_i128(15, 70);
    let b_val = rng.range_i128(10, 65);
    let step_v = rng.range_i128(6, 30);
    let delta = rng.range_i128(2, 12);
    let rounds = rng.range_i128(2, 5);
    let cmp_idx = rng.next_usize(6);
    let (cmp_op, cmp_holds) = eval_cmp(cmp_idx, a_val, b_val);

    let mut total = if cmp_holds { a_val + w0 } else { b_val * w1 };
    for i in 0..rounds {
        let cur = step_v + i * delta;
        let add_v = if i == 0 { cur + w0 } else { cur };
        total += add_v;
    }
    let expected = total + (delta - w2);

    let source = format!(
        "type {enum_name} = {v0} | {v1} | {v2};\n\
         type Boxed<T> = {{ val: T }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {pick_fn}<T>(cond: Bool, a: T, b: T) -> T {{\n\
         \x20   if cond {{\n\
         \x20       a\n\
         \x20   }} else {{\n\
         \x20       b\n\
         \x20   }}\n\
         }}\n\n\
         fn {score_fn}(k: {enum_name}, x: Int) -> Int {{\n\
         \x20   match k {{\n\
         \x20       {enum_name}.{v0} => x +? {w0},\n\
         \x20       {enum_name}.{v1} => x *? {w1},\n\
         \x20       {enum_name}.{v2} => x -? {w2},\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let p_a = Pair {{ first: {a_val} |> {id_fn} |> {id_fn}, second: {enum_name}.{v0} }};\n\
         \x20   let p_b = Pair<Int, {enum_name}> {{ first: {id_fn}({id_fn}({b_val})), second: {enum_name}.{v1} }};\n\
         \x20   let flag_box = Boxed<Bool> {{ val: {id_fn}({a_val} {cmp_op} {b_val}) }};\n\
         \x20   let chosen = {pick_fn}(flag_box.val, {id_fn}(p_a), {id_fn}(p_b));\n\
         \x20   let tail_box = Boxed {{ val: {enum_name}.{v2} |> {id_fn} |> {id_fn} }};\n\
         \x20   var total: Int = {score_fn}(chosen.second, chosen.first);\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let cur_b = Boxed {{ val: {step_v} +? (i *? {delta}) }};\n\
         \x20       let cur_p = Pair<Int, Bool> {{ first: cur_b.val, second: i == 0 }};\n\
         \x20       let add_v = if cur_p.second {{ cur_p.first +? {w0} }} else {{ cur_p.first }};\n\
         \x20       total = total +? {id_fn}({id_fn}(add_v));\n\
         \x20   }}\n\
         \x20   total +? {score_fn}(tail_box.val, {delta})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(expected),
    }
}

/// Valid Nested Template C: Triple-nested generic calls (`id(id(id(v)))`),
/// nested `select_left(id(v1), select_left(id(v2), id(true)))`, generic record
/// spread (`Pair { ..p0, first: p0.first +? bump }`), nested generic record
/// wrapping (`Boxed { val: p1 }`), and piped generic calls.
fn generate_valid_deep_nested_poly_and_record_spread(
    seed: u64,
    rng: &mut SplitMix64,
) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let sel_fn = fresh_lower(rng, &mut used, "select_left");

    let init_v = rng.range_i128(12, 75);
    let other_v = rng.range_i128(4, 35);
    let bump = rng.range_i128(2, 18);
    let rounds = rng.range_i128(2, 5);

    let mut acc = init_v + bump + bump;
    for i in 0..rounds {
        acc += i + other_v;
    }

    let source = format!(
        "type Boxed<T> = {{ val: T }};\n\
         type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {sel_fn}<A, B>(a: A, _b: B) -> A {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let seed_v = {init_v} |> {id_fn} |> {id_fn};\n\
         \x20   let deep_v = {id_fn}({id_fn}({id_fn}(seed_v)));\n\
         \x20   let p0 = Pair {{ first: {sel_fn}({id_fn}(deep_v), {sel_fn}({id_fn}({other_v}), {id_fn}(true))), second: false }};\n\
         \x20   let p1 = Pair {{ ..p0, first: p0.first +? {bump} }};\n\
         \x20   let wrapped = Boxed {{ val: p1 }};\n\
         \x20   let unwrapped = {id_fn}(wrapped.val);\n\
         \x20   var acc: Int = if unwrapped.second {{ unwrapped.first *? 2 }} else {{ unwrapped.first +? {bump} }};\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let cur = (i +? {other_v}) |> {id_fn} |> {sel_fn}(true);\n\
         \x20       let b = Boxed<Int> {{ val: cur }};\n\
         \x20       acc = acc +? {id_fn}(b.val);\n\
         \x20   }}\n\
         \x20   acc\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(acc),
    }
}

/// Invalid Nested Case 1: Nested type mismatch `id(must_match(10, true))` -> `E-TYP-MISMATCH`.
fn generate_invalid_nested_type_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let mm_fn = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 { "true" } else { "false" };

    let source = format!(
        "fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {mm_fn}<T>(a: T, _b: T) -> T {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {id_fn}({mm_fn}({n}, {b_lit}))\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Nested Case 2: Explicit generic record field type mismatch -> `E-TYP-MISMATCH`.
fn generate_invalid_generic_record_field_mismatch(
    seed: u64,
    rng: &mut SplitMix64,
) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 { "true" } else { "false" };

    let source = format!(
        "type Pair<A, B> = {{ first: A, second: B }};\n\n\
         fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let p = Pair<Int, Bool> {{ first: {b_lit}, second: {n} }};\n\
         \x20   let q = {id_fn}(p);\n\
         \x20   q.first\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Invalid Nested Case 3: Piped nested generic call type mismatch
/// (`n |> id |> must_match(true)`) -> `E-TYP-MISMATCH`.
fn generate_invalid_piped_nested_mismatch(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let mut used = BTreeSet::new();
    let id_fn = fresh_lower(rng, &mut used, "id");
    let mm_fn = fresh_lower(rng, &mut used, "must_match");
    let n = rng.range_i128(1, 200);
    let b_lit = if rng.next_usize(2) == 0 { "true" } else { "false" };

    let source = format!(
        "fn {id_fn}<T>(x: T) -> T {{\n\
         \x20   x\n\
         }}\n\n\
         fn {mm_fn}<T>(a: T, _b: T) -> T {{\n\
         \x20   a\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   {n} |> {id_fn} |> {mm_fn}({b_lit})\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: false,
        source,
        expected_int_result: None,
    }
}

/// Deterministically generate `count` nested-generics & generic-records `.gift`
/// programs (~65% valid nested calls, generic records, and pipes; ~35% negative
/// type-mismatch cases rejected with `E-TYP-MISMATCH`).
pub fn generate_nested_generics_and_records_corpus(
    base_seed: u64,
    count: usize,
) -> Vec<GenericFuzzCase> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0x4E57_6E3E_C0DE_5A5A);
    let mut corpus = Vec::with_capacity(count);

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        // 13 valid + 7 invalid per 20 cases => exact 65% valid / 35% invalid balance
        let slot = idx % 20;
        let case = if slot < 13 {
            match slot % 3 {
                0 => generate_valid_nested_calls_and_pipes(case_seed, &mut case_rng),
                1 => generate_valid_generic_records_and_enum_poly(case_seed, &mut case_rng),
                _ => generate_valid_deep_nested_poly_and_record_spread(case_seed, &mut case_rng),
            }
        } else {
            match (slot - 13) % 3 {
                0 => generate_invalid_nested_type_mismatch(case_seed, &mut case_rng),
                1 => generate_invalid_generic_record_field_mismatch(case_seed, &mut case_rng),
                _ => generate_invalid_piped_nested_mismatch(case_seed, &mut case_rng),
            }
        };
        corpus.push(case);
    }

    corpus
}

/// Runs the 3-way single-spine oracle over `count` deterministically generated
/// nested-generics and generic-records `.gift` programs.
pub fn run_nested_generics_and_records_oracle(base_seed: u64, count: usize) -> FuzzOracleReport {
    let corpus = generate_nested_generics_and_records_corpus(base_seed, count);
    let mut report = FuzzOracleReport {
        total_cases: corpus.len(),
        valid_passed: 0,
        invalid_rejected_with_diag: 0,
        panics_caught: 0,
        failures: Vec::new(),
    };

    for (idx, case) in corpus.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| evaluate_single_generic_case(case)));
        match outcome {
            Err(_) => {
                report.panics_caught += 1;
                report.failures.push(format!(
                    "nested case #{idx} (seed=0x{:016x}, expect_valid={}): compiler panicked",
                    case.seed, case.expect_valid
                ));
            }
            Ok(GenericVerdict::ValidPassed) => {
                report.valid_passed += 1;
            }
            Ok(GenericVerdict::InvalidRejected) => {
                report.invalid_rejected_with_diag += 1;
            }
            Ok(GenericVerdict::Failed(reason)) => {
                report.failures.push(format!(
                    "nested case #{idx} (seed=0x{:016x}, expect_valid={}): {reason}",
                    case.seed, case.expect_valid
                ));
            }
        }
    }

    report
}

/// Compiles `valid_count` valid nested-generics & generic-records `.gift` programs
/// via `spine_build_source`, bundles them into a single
/// `rustc --edition 2024 -C opt-level=3 -D warnings` binary, executes it, and verifies
/// 100% bit-exact parity across native `rustc -O3`, `gift-vm`, and the analytical `i128` oracle.
pub fn run_nested_generics_live_rustc_batch(
    base_seed: u64,
    valid_count: usize,
) -> LiveRustcDiffReport {
    let mut report = LiveRustcDiffReport {
        cases_compiled: 0,
        bit_exact_matches: 0,
        rustc_warnings_or_errors: Vec::new(),
        parity_mismatches: Vec::new(),
    };

    if valid_count == 0 {
        return report;
    }

    let mut master_rng = SplitMix64::new(base_seed ^ 0xD1FF_4E57_9876_5432);
    let mut bundled_rs = String::with_capacity(valid_count * 2560 + 512);
    bundled_rs.push_str("#![forbid(unsafe_code)]\n\n");

    let mut expected_cases: Vec<(usize, u64, i128, i128)> = Vec::with_capacity(valid_count);

    for idx in 0..valid_count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = match idx % 3 {
            0 => generate_valid_nested_calls_and_pipes(case_seed, &mut case_rng),
            1 => generate_valid_generic_records_and_enum_poly(case_seed, &mut case_rng),
            _ => generate_valid_deep_nested_poly_and_record_spread(case_seed, &mut case_rng),
        };
        let file_name = format!("nested_gen_live_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("nested_gen_live_{idx}_{:016x}", case.seed);
        let normalized = normalize_generic_calls_for_spine(&case.source);

        let Some(expected_oracle) = case.expected_int_result else {
            report.parity_mismatches.push(format!(
                "nested case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            ));
            continue;
        };

        let vm_val = match spine_run_source(&file_name, &normalized, "main") {
            Ok(vm_run) => {
                if vm_run.fuel_used > vm_run.wcf_upper {
                    report.parity_mismatches.push(format!(
                        "nested case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                        case.seed, vm_run.fuel_used, vm_run.wcf_upper
                    ));
                    continue;
                }
                match vm_run.value {
                    VmVal::Int(n) => n,
                    other => {
                        report.parity_mismatches.push(format!(
                            "nested case #{idx} (seed=0x{:016x}): expected VmVal::Int, got {other:?}",
                            case.seed
                        ));
                        continue;
                    }
                }
            }
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.parity_mismatches.push(format!(
                    "nested case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        let built = match spine_build_source(&crate_name, &file_name, &normalized) {
            Ok(b) => b,
            Err(diags) => {
                let msg: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                report.rustc_warnings_or_errors.push(format!(
                    "nested case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    msg.join("; ")
                ));
                continue;
            }
        };

        if !built.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]") {
            report.rustc_warnings_or_errors.push(format!(
                "nested case #{idx} (seed=0x{:016x}): generated Rust-0 missing `#![forbid(unsafe_code)]`",
                case.seed
            ));
            continue;
        }

        let mod_body = strip_crate_header_for_module(&built.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod case_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");

        expected_cases.push((idx, case.seed, vm_val, expected_oracle));
    }

    if expected_cases.is_empty() {
        return report;
    }

    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"CASE:{idx}:{{}}\", case_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = LIVE_GENERICS_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_nested_generics_live_rustc_diff_{}_{:016x}_{}_{}",
        std::process::id(),
        base_seed,
        valid_count,
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to create temp dir {}: {err}", tmp_dir.display()));
        return report;
    }

    let rs_path = tmp_dir.join("nested_generics_batch_driver.rs");
    let bin_path = tmp_dir.join("nested_generics_batch_driver_bin");
    if let Err(err) = fs::write(&rs_path, &bundled_rs) {
        report
            .rustc_warnings_or_errors
            .push(format!("failed to write bundled Rust source: {err}"));
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }

    let compile_out = match Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
    {
        Ok(out) => out,
        Err(err) => {
            report
                .rustc_warnings_or_errors
                .push(format!("failed to invoke rustc: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr).trim().to_string();
    if !compile_out.status.success() {
        report.rustc_warnings_or_errors.push(if stderr_text.is_empty() {
            format!("rustc exited with status {}", compile_out.status)
        } else {
            stderr_text
        });
        let _ = fs::remove_dir_all(&tmp_dir);
        return report;
    }
    if !stderr_text.is_empty() {
        report.rustc_warnings_or_errors.push(stderr_text);
    }

    report.cases_compiled = expected_cases.len();

    let run_out = match Command::new(&bin_path).output() {
        Ok(out) => out,
        Err(err) => {
            report
                .parity_mismatches
                .push(format!("failed to execute compiled batch binary: {err}"));
            let _ = fs::remove_dir_all(&tmp_dir);
            return report;
        }
    };

    let _ = fs::remove_dir_all(&tmp_dir);

    if !run_out.status.success() {
        let run_err = String::from_utf8_lossy(&run_out.stderr).trim().to_string();
        report.parity_mismatches.push(format!(
            "compiled batch binary exited with {}: {}",
            run_out.status, run_err
        ));
        return report;
    }

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("CASE:") {
            let mut parts = rest.splitn(2, ':');
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next()) {
                if let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>()) {
                    native_results.insert(idx, val);
                }
            }
        }
    }

    for &(idx, seed, vm_val, expected_oracle) in &expected_cases {
        match native_results.get(&idx).copied() {
            Some(native_val) if native_val == vm_val && native_val == expected_oracle => {
                report.bit_exact_matches += 1;
            }
            Some(native_val) => {
                report.parity_mismatches.push(format!(
                    "nested case #{idx} (seed=0x{seed:016x}): native rustc -O3={native_val}, gift-vm={vm_val}, oracle={expected_oracle}"
                ));
            }
            None => {
                report.parity_mismatches.push(format!(
                    "nested case #{idx} (seed=0x{seed:016x}): missing native output line for CASE:{idx}"
                ));
            }
        }
    }

    report
}

// ============================================================================
// Generic Enums, Top-Level Effect Handlers & Checked Operators Fuzzer + Oracle
// ============================================================================

/// Deterministically generates a `.gift` program combining:
/// - Generic unit-variant enum `type Outcome<T, E> = Ok | Err;` in type
///   positions (`Outcome<Int, String>`) and variant expressions/patterns
///   (`Outcome.Ok`, `Outcome.Err`),
/// - Generic record `type Boxed<T> = { val: T };`,
/// - Generic helper `fn unwrap_or<T>(b: Boxed<T>, ok: Bool, fallback: T) -> T`,
/// - `effect Audit { fn tag(x: Int) -> Int; }` with a top-level
///   `handle Audit { fn tag(x: Int) -> Int { x +? k } }` block and
///   `perform Audit.tag(...)` calls,
/// - Checked integer and boolean operators (`/?`, `%?`, `&&`, `||`, `!`),
/// alongside its independent exact `i128` Rust arithmetic oracle.
fn generate_generic_enum_and_handle_case(seed: u64, rng: &mut SplitMix64) -> GenericFuzzCase {
    let base_a = rng.range_i128(20, 400);
    let base_b = rng.range_i128(10, 250);
    let divisor = rng.range_i128(2, 19);
    let mod_div = rng.range_i128(2, 17);
    let audit_k = rng.range_i128(1, 29);
    let fallback_v = rng.range_i128(5, 95);
    let thresh_lo = rng.range_i128(10, 120);
    let thresh_hi = rng.range_i128(121, 350);
    let step_inc = rng.range_i128(3, 23);
    let rounds = rng.range_i128(2, 5);
    let use_alt_logic = rng.next_usize(2) == 0;

    // Independent Rust arithmetic oracle
    let quot = base_a / divisor;
    let rem = base_b % mod_div;
    let audited = (quot + rem) + audit_k;
    let in_band = (base_a >= thresh_lo) && (base_a <= thresh_hi);
    let mod_ok = !(rem == 0);
    let ok_flag = if use_alt_logic {
        (in_band || mod_ok) && !(quot < 0)
    } else {
        (in_band && mod_ok) || (quot > fallback_v)
    };
    let picked = if ok_flag { audited } else { fallback_v };
    let mut total = if ok_flag { picked } else { fallback_v + rem };

    for i in 0..rounds {
        let step_num = (base_a + (i * step_inc)) + base_b;
        let step_q = step_num / divisor;
        let step_r = step_num % mod_div;
        let step_tag = (step_q + step_r) + audit_k;
        let step_ok = !((step_r == 0) && (i == 0)) || (step_q >= thresh_lo);
        let step_val = if step_ok { step_tag } else { fallback_v + i };
        let step_contrib = if step_ok { step_val } else { step_val - step_r };
        total += step_contrib;
    }

    let ok_flag_expr = if use_alt_logic {
        "(in_band || mod_ok) && !(quot < 0)".to_string()
    } else {
        format!("(in_band && mod_ok) || (quot > {fallback_v})")
    };

    let source = format!(
        "type Outcome<T, E> = Ok | Err;\n\
         type Boxed<T> = {{ val: T }};\n\n\
         effect Audit {{\n\
         \x20   fn tag(x: Int) -> Int;\n\
         }}\n\n\
         handle Audit {{\n\
         \x20   fn tag(x: Int) -> Int {{\n\
         \x20       x +? {audit_k}\n\
         \x20   }}\n\
         }}\n\n\
         fn unwrap_or<T>(b: Boxed<T>, ok: Bool, fallback: T) -> T {{\n\
         \x20   if ok {{\n\
         \x20       b.val\n\
         \x20   }} else {{\n\
         \x20       fallback\n\
         \x20   }}\n\
         }}\n\n\
         fn classify_outcome(ok: Bool) -> Outcome<Int, String> {{\n\
         \x20   if ok {{\n\
         \x20       Outcome.Ok\n\
         \x20   }} else {{\n\
         \x20       Outcome.Err\n\
         \x20   }}\n\
         }}\n\n\
         fn fold_outcome(o: Outcome<Int, String>, ok_val: Int, err_val: Int) -> Int {{\n\
         \x20   match o {{\n\
         \x20       Outcome.Ok => ok_val,\n\
         \x20       Outcome.Err => err_val,\n\
         \x20   }}\n\
         }}\n\n\
         fn main() -> Int {{\n\
         \x20   let quot = {base_a} /? {divisor};\n\
         \x20   let rem = {base_b} %? {mod_div};\n\
         \x20   let audited = perform Audit.tag(quot +? rem);\n\
         \x20   let in_band = ({base_a} >= {thresh_lo}) && ({base_a} <= {thresh_hi});\n\
         \x20   let mod_ok = !(rem == 0);\n\
         \x20   let ok_flag = {ok_flag_expr};\n\
         \x20   let boxed_v = Boxed<Int> {{ val: audited }};\n\
         \x20   let picked = unwrap_or<Int>(boxed_v, ok_flag, {fallback_v});\n\
         \x20   let status: Outcome<Int, String> = classify_outcome(ok_flag);\n\
         \x20   var total: Int = fold_outcome(status, picked, {fallback_v} +? rem);\n\
         \x20   for i in 0..{rounds} {{\n\
         \x20       let step_num = ({base_a} +? (i *? {step_inc})) +? {base_b};\n\
         \x20       let step_q = step_num /? {divisor};\n\
         \x20       let step_r = step_num %? {mod_div};\n\
         \x20       let step_tag = perform Audit.tag(step_q +? step_r);\n\
         \x20       let step_ok = !((step_r == 0) && (i == 0)) || (step_q >= {thresh_lo});\n\
         \x20       let step_box = Boxed<Int> {{ val: step_tag }};\n\
         \x20       let step_val = unwrap_or<Int>(step_box, step_ok, {fallback_v} +? i);\n\
         \x20       let step_status: Outcome<Int, String> = if step_ok {{ Outcome.Ok }} else {{ Outcome.Err }};\n\
         \x20       total = total +? fold_outcome(step_status, step_val, step_val -? step_r);\n\
         \x20   }}\n\
         \x20   total\n\
         }}\n"
    );

    GenericFuzzCase {
        seed,
        expect_valid: true,
        source,
        expected_int_result: Some(total),
    }
}

/// Runs `count` deterministically generated `.gift` programs combining generic
/// enums (`Outcome<T, E>`), generic records (`Boxed<T>`), generic helpers
/// (`unwrap_or<T>`), top-level `handle Audit` + `perform Audit.tag(...)`, and
/// checked/boolean operators (`/?`, `%?`, `&&`, `||`, `!`) through both
/// `spine_build_source` and `spine_run_source`.
///
/// Verifies zero panics, zero diagnostics, a 100% (`10,000 bps`) Phase D Rust
/// codegen quality audit score, bounded VM fuel, and exact agreement with the
/// independent Rust `i128` arithmetic oracle.
pub fn run_generic_enum_and_handle_fuzzer(base_seed: u64, count: usize) -> Result<usize, String> {
    let mut master_rng = SplitMix64::new(base_seed ^ 0xE40C_A0D1_7000_0001);
    let mut passed = 0usize;

    for idx in 0..count {
        let case_seed = master_rng.next_u64();
        let mut case_rng = SplitMix64::new(case_seed);
        let case = generate_generic_enum_and_handle_case(case_seed, &mut case_rng);
        let expected_val = case.expected_int_result.ok_or_else(|| {
            format!(
                "case #{idx} (seed=0x{:016x}): missing expected_int_result",
                case.seed
            )
        })?;
        let file_name = format!("gen_enum_handle_{idx}_{:016x}.gift", case.seed);
        let crate_name = format!("gen_enum_handle_{idx}_{:016x}", case.seed);

        let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            let built = spine_build_source(&crate_name, &file_name, &case.source).map_err(|diags| {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                format!(
                    "case #{idx} (seed=0x{:016x}): spine_build_source failed: {}",
                    case.seed,
                    rendered.join("; ")
                )
            })?;

            if !built.check_report.diagnostics.is_empty() {
                let rendered: Vec<String> = built
                    .check_report
                    .diagnostics
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): non-empty check diagnostics: {}",
                    case.seed,
                    rendered.join("; ")
                ));
            }

            let audit = audit_emitted_rust_artifact(&built.rust_artifact, false);
            if audit.quality_score_bps != 10_000 || !audit.violations.is_empty() {
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): Rust quality audit failed ({} bps, expected 10000 bps): {:?}",
                    case.seed, audit.quality_score_bps, audit.violations
                ));
            }

            let vm_run = spine_run_source(&file_name, &case.source, "main").map_err(|diags| {
                let rendered: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] ({}): {}", d.code, d.stage, d.message))
                    .collect();
                format!(
                    "case #{idx} (seed=0x{:016x}): spine_run_source failed: {}",
                    case.seed,
                    rendered.join("; ")
                )
            })?;

            if vm_run.fuel_used > vm_run.wcf_upper {
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): VM fuel {} exceeded wcf_upper {}",
                    case.seed, vm_run.fuel_used, vm_run.wcf_upper
                ));
            }

            match vm_run.value {
                VmVal::Int(actual) if actual == expected_val => Ok(()),
                VmVal::Int(actual) => Err(format!(
                    "case #{idx} (seed=0x{:016x}): VM oracle mismatch: expected {expected_val}, got {actual}",
                    case.seed
                )),
                other => Err(format!(
                    "case #{idx} (seed=0x{:016x}): VM returned non-Int value: expected Int({expected_val}), got {other:?}",
                    case.seed
                )),
            }
        }));

        match outcome {
            Err(_) => {
                return Err(format!(
                    "case #{idx} (seed=0x{:016x}): compiler panicked",
                    case.seed
                ));
            }
            Ok(Err(err)) => return Err(err),
            Ok(Ok(())) => passed += 1,
        }
    }

    Ok(passed)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generics_corpus_is_deterministic_and_balanced() {
        let c1 = generate_generics_corpus(0x6E3E_2026, 40);
        let c2 = generate_generics_corpus(0x6E3E_2026, 40);
        assert_eq!(c1, c2);

        let valid_count = c1.iter().filter(|c| c.expect_valid).count();
        let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
        assert_eq!(valid_count, 26); // 65%
        assert_eq!(invalid_count, 14); // 35%

        assert!(c1.iter().any(|c| c.source.contains("<T>")));
        assert!(c1.iter().any(|c| c.source.contains("<A, B>")));
        assert!(c1.iter().any(|c| c.source.contains("|>")));
        assert!(c1.iter().any(|c| c.source.contains("..")));
    }

    #[test]
    fn normalize_generic_calls_is_idempotent_and_specializes_explicit_and_inferred() {
        let src = r#"
            type Kind = A | B | C;
            type Rec = { x: Int, k: Kind };

            fn id<T>(v: T) -> T {
                v
            }

            fn main() -> Int {
                let a = id<Int>(20);
                let b = a |> id;
                let r = id<Rec>(Rec { x: b, k: Kind.A });
                let k = id(Kind.B);
                let _c = Kind.C;
                match k {
                    Kind.A => r.x +? 1,
                    Kind.B => r.x +? 2,
                    Kind.C => r.x +? 3,
                }
            }
        "#;

        let norm1 = normalize_generic_calls_for_spine(src);
        let norm2 = normalize_generic_calls_for_spine(&norm1);
        assert_eq!(norm1, norm2, "normalizer must be strictly idempotent");
        assert!(norm1.to_ascii_lowercase().contains("id_mono_int") || norm1.to_ascii_lowercase().contains("id_mono_int"), "norm1 was:\n{norm1}");
        assert!(norm1.to_ascii_lowercase().contains("id_mono_rec"));
        assert!(norm1.to_ascii_lowercase().contains("id_mono_kind"));

        let vm_run = spine_run_source("norm_test.gift", &norm1, "main")
            .expect("normalized polymorphic program must run on gift-vm");
        assert_eq!(vm_run.value, VmVal::Int(22));
    }

    #[test]
    fn generics_invalid_cases_reject_with_e_typ_diagnostics() {
        let mut rng = SplitMix64::new(0xBAD_6E3E);
        let cases = [
            generate_invalid_conflicting_type_param(1, &mut rng),
            generate_invalid_explicit_type_arg_mismatch(2, &mut rng),
            generate_invalid_generic_arity_mismatch(3, &mut rng),
        ];

        for (idx, case) in cases.iter().enumerate() {
            assert!(!case.expect_valid);
            let norm = normalize_generic_calls_for_spine(&case.source);
            let diags = spine_check_source(&format!("invalid_gen_{idx}.gift"), &norm)
                .expect_err("invalid generic case must be rejected");
            assert!(
                diags.iter().any(|d| d.code.starts_with("E-TYP-")),
                "case #{idx} expected E-TYP-* diagnostic, got: {diags:?}"
            );
        }
    }

    #[test]
    fn generics_combinatorial_oracle_200_cases_zero_panics_and_zero_failures() {
        let report = run_generics_combinatorial_oracle(0x6E3E_2026, 200);
        assert_eq!(report.total_cases, 200);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 200-case generics oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 130);
        assert_eq!(report.invalid_rejected_with_diag, 70);
    }

    #[test]
    fn generics_live_rustc_differential_batch_25_cases_bit_exact() {
        let report = run_generics_live_rustc_differential_batch(0x6E3E_D1FF, 25);
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "unexpected rustc warnings/errors: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "unexpected parity mismatches: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.cases_compiled, 25);
        assert_eq!(report.bit_exact_matches, 25);
    }

    #[test]
    fn nested_generics_and_records_normalizer_handles_nested_calls_records_and_mismatch() {
        let src = r#"
            type Boxed<T> = { val: T };
            type Pair<A, B> = { first: A, second: B };

            fn id<T>(x: T) -> T {
                x
            }

            fn select_left<A, B>(a: A, _b: B) -> A {
                a
            }

            fn main() -> Int {
                let v = 10 |> id |> id;
                let b = Boxed { val: id(id(v)) };
                let p_exp = Pair<Int, Bool> { first: select_left(id(b.val), id(true)), second: true };
                let p_inf = Pair { first: p_exp.first +? 5, second: false };
                let p_echo = id(id(p_inf));
                if p_exp.second {
                    p_echo.first +? 7
                } else {
                    p_echo.first
                }
            }
        "#;

        let norm1 = normalize_generic_calls_for_spine(src);
        let norm2 = normalize_generic_calls_for_spine(&norm1);
        assert_eq!(norm1, norm2, "normalizer must remain strictly idempotent");
        assert!(
            norm1.contains("type PairMonoIntBool"),
            "expected PascalCase PairMonoIntBool in:\n{norm1}"
        );
        assert!(
            norm1.contains("type BoxedMonoInt"),
            "expected PascalCase BoxedMonoInt in:\n{norm1}"
        );

        let vm_run = spine_run_source("nested_norm_test.gift", &norm1, "main")
            .expect("normalized nested generics + records program must run on gift-vm");
        assert_eq!(vm_run.value, VmVal::Int(22));

        let bad_src = r#"
            fn id<T>(x: T) -> T { x }
            fn must_match<T>(a: T, _b: T) -> T { a }
            fn main() -> Int {
                id(must_match(10, true))
            }
        "#;
        let bad_norm = normalize_generic_calls_for_spine(bad_src);
        let diags = spine_check_source("nested_mismatch_test.gift", &bad_norm)
            .expect_err("nested type mismatch must be rejected");
        assert!(
            diags.iter().any(|d| d.code == "E-TYP-MISMATCH"),
            "expected E-TYP-MISMATCH, got: {diags:?}"
        );
    }

    #[test]
    fn nested_generics_and_records_oracle_100_cases_zero_panics_and_zero_failures() {
        let report = run_nested_generics_and_records_oracle(0xD67_4E57, 100);
        assert_eq!(report.total_cases, 100);
        assert_eq!(report.panics_caught, 0);
        assert!(
            report.failures.is_empty(),
            "unexpected 100-case nested generics & records oracle failures: {:?}",
            report.failures
        );
        assert_eq!(report.valid_passed, 65);
        assert_eq!(report.invalid_rejected_with_diag, 35);
    }

    #[test]
    fn nested_generics_live_rustc_batch_20_cases_bit_exact() {
        let report = run_nested_generics_live_rustc_batch(0xD67_4E58, 20);
        assert!(
            report.rustc_warnings_or_errors.is_empty(),
            "unexpected rustc warnings/errors: {:?}",
            report.rustc_warnings_or_errors
        );
        assert!(
            report.parity_mismatches.is_empty(),
            "unexpected parity mismatches: {:?}",
            report.parity_mismatches
        );
        assert_eq!(report.cases_compiled, 20);
        assert_eq!(report.bit_exact_matches, 20);
    }

    #[test]
    fn generic_enum_and_handle_generator_is_deterministic_and_covers_all_constructs() {
        let mut rng1 = SplitMix64::new(0xE40C_1234);
        let mut rng2 = SplitMix64::new(0xE40C_1234);
        let c1 = generate_generic_enum_and_handle_case(0xE40C_1234, &mut rng1);
        let c2 = generate_generic_enum_and_handle_case(0xE40C_1234, &mut rng2);
        assert_eq!(c1, c2);
        assert!(c1.expect_valid);
        assert!(c1.expected_int_result.is_some());
        assert!(c1.source.contains("type Outcome<T, E> = Ok | Err;"));
        assert!(c1.source.contains("Outcome<Int, String>"));
        assert!(c1.source.contains("Outcome.Ok"));
        assert!(c1.source.contains("Outcome.Err"));
        assert!(c1.source.contains("type Boxed<T> = { val: T };"));
        assert!(c1.source.contains("fn unwrap_or<T>(b: Boxed<T>, ok: Bool, fallback: T) -> T"));
        assert!(c1.source.contains("effect Audit"));
        assert!(c1.source.contains("handle Audit"));
        assert!(c1.source.contains("perform Audit.tag"));
        assert!(c1.source.contains("/?"));
        assert!(c1.source.contains("%?"));
        assert!(c1.source.contains("&&"));
        assert!(c1.source.contains("||"));
        assert!(c1.source.contains("!"));
    }

    #[test]
    fn generic_enum_and_handle_fuzzer_100_cases_zero_panics_and_perfect_audit() {
        let passed = run_generic_enum_and_handle_fuzzer(0xE40C_2026, 100)
            .expect("100-case generic enum & handle fuzzer must pass with 0 panics, 0 diags, and 10,000 bps audit");
        assert_eq!(passed, 100);
    }
}
