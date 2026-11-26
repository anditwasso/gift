#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Multi-File `.gift` Workspace Cross-Module Compiler, Whole-Program Merger,
//! Function Inliner, Cross-Module `design` Wall 2 + Multi-Seed DST Verifier,
//! and Bit-Exact Rust-0 vs `gift-vm` Execution Spine.
//!
//! Orchestrates multi-file `.gift` workspaces end-to-end through the 6-Stage
//! Single-Spine Compiler:
//! 1. Stage 0: Zero-loss surface ergonomics desugaring (`surface_desugarer::desugar_surface_gift`)
//! 2. Stage 1-2: Lossless CST recovery, Pratt parsing, visibility lattice check, and
//!    acyclic topological DAG resolution (`spine_stage1_cst_hir::lower_sources_to_resolved`)
//! 3. Whole-Program Merge: Deterministic topological merge of exported types (records,
//!    enums), effects, designs, specs, and functions into a unified `crate::Program`
//! 4. Stages 3-5: Whole-program THIR type/effect checking (`spine_stage3_thir`),
//!    MIR/SSA optimization + CFG ownership + Maranget pattern exhaustiveness
//!    (`spine_stage4_mir`), and Wall 2 `GFC1` formal verification (`spine_stage5_verify`)
//! 5. Stage 6A: Single whole-program `#![forbid(unsafe_code)]` Rust 2024 crate emission
//!    (`spine_stage6_rust0::emit_program_rust0`) with `step_in_place` engines for `design`s
//! 6. Stage 6B: Whole-program deterministic `gift-vm` execution with cross-module helper
//!    inlining and exact `wcf_upper` fuel bounds (`spine_stage6_vm::run_program_on_vm`)
//! 7. Cross-Module `design` DST: Deterministic multi-seed `SplitMix64` simulation over
//!    all Wall 2 certified `DesignDecl` state machines across the workspace
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + existing modules in `gift-v1-frontend`
//! - Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//! - Rust 2024 edition compliant

use std::collections::{BTreeMap, BTreeSet};

use crate::{Block, DesignDecl, DesignSpecItem, Expr, Program, Stmt, Type};
use crate::real_design_dst::run_single_design_dst;
use crate::spine_design_dst_verifier::{
    DEFAULT_DST_INITIAL_SEED, STAGE_DESIGN_DST, lower_design_decl_to_dst,
};
use crate::spine_driver::{
    STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, STAGE_6_RUST0, STAGE_6_VM, SpineCheckReport,
    UnifiedDiagnostic,
};
use crate::spine_stage1_cst_hir::{
    ResolvedWorkspace, SourceFile, SpineDiagnostic, lower_sources_to_resolved,
};
use crate::spine_stage3_thir::{ThirDiagnostic, check_program_to_thir};
use crate::spine_stage4_mir::{MirDiagnostic, lower_and_optimize_mir};
use crate::spine_stage5_verify::{VerifyDiagnostic, verify_program_spine};
use crate::spine_stage6_rust0::{SpineRustArtifact, emit_program_rust0};
use crate::spine_stage6_vm::{SpineVmRun, run_program_on_vm};
use crate::surface_desugarer::desugar_surface_gift;
use crate::test_dst_runner::{DstConfig, DstSuiteReport, TestCaseResult};
use crate::vm_full_compiler::VmVal;

/// Canonical error code emitted when a workspace contains zero source files.
pub const ERR_PKG_EMPTY_WORKSPACE: &str = "E-PKG-EMPTY-WORKSPACE";

/// Canonical error code emitted when two modules declare colliding top-level symbols
/// during whole-program workspace merging.
pub const ERR_PKG_SYMBOL_COLLISION: &str = "E-PKG-SYMBOL-COLLISION";

/// Canonical error code emitted when two modules declare duplicate `design` state
/// machine names during whole-program workspace merging.
pub const ERR_MOD_DUPLICATE_DESIGN: &str = "E-MOD-DUPLICATE-DESIGN";

/// Unified output of compiling a multi-file `.gift` workspace through all 6 stages
/// into a merged whole-program AST and a Rust 2024 crate artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCompileOutput {
    pub topo_order: Vec<String>,
    pub merged_program: Program,
    pub check_report: SpineCheckReport,
    pub rust_artifact: SpineRustArtifact,
}

/// Combined cross-module Wall 2 certification, multi-seed DST simulation, and
/// optional `gift-vm` execution report for a multi-file `.gift` workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceDesignDstReport {
    pub topo_order: Vec<String>,
    pub wall2_designs_verified: usize,
    pub designs_simulated: usize,
    pub seeds_per_design: u64,
    pub total_transitions_executed: u64,
    pub all_invariants_held: bool,
    pub vm_entry_result: Option<VmVal>,
}

// ============================================================================
// Diagnostic Adapters
// ============================================================================

fn from_stage1_diag(d: SpineDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_1_2.to_string(),
        file: d.file,
        line: d.line.max(1),
        col: d.col.max(1),
        message: d.message,
        derivation: d.derivation,
        witness: d.witness,
        fix_hint: d.fix_hint,
    }
}

fn from_stage3_diag(file: &str, d: ThirDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_3.to_string(),
        file: file.to_string(),
        line: d.span.line.max(1),
        col: d.span.col.max(1),
        message: d.message,
        derivation: d.derivation,
        witness: None,
        fix_hint: d.fix_hint,
    }
}

fn from_stage4_diag(file: &str, d: MirDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_4.to_string(),
        file: file.to_string(),
        line: 1,
        col: 1,
        message: format!("[fn `{}`] {}", d.function, d.message),
        derivation: vec![format!(
            "MIR/CFG/Pattern analysis in merged workspace function `{}`",
            d.function
        )],
        witness: d.witness,
        fix_hint: d.fix_hint,
    }
}

fn from_stage5_diag(file: &str, d: VerifyDiagnostic) -> UnifiedDiagnostic {
    let witness = if d.counterexample.is_empty() {
        None
    } else {
        let pairs: Vec<String> = d
            .counterexample
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        Some(format!("{{{}}}", pairs.join(", ")))
    };
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_5.to_string(),
        file: file.to_string(),
        line: 1,
        col: 1,
        message: format!(
            "[design `{}` transition `{}`] {}",
            d.design_name, d.transition, d.reason
        ),
        derivation: vec![
            format!("WP VCGen over merged workspace design `{}`", d.design_name),
            format!(
                "Transition `{}` violated conservation/non-negativity invariant",
                d.transition
            ),
        ],
        witness,
        fix_hint: d.fix_hint,
    }
}

fn collision_diag(
    kind: &str,
    sym_name: &str,
    first_module: &str,
    first_file: &str,
    second_module: &str,
    second_file: &str,
    line: usize,
    col: usize,
) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: ERR_PKG_SYMBOL_COLLISION.to_string(),
        stage: STAGE_1_2.to_string(),
        file: second_file.to_string(),
        line: line.max(1),
        col: col.max(1),
        message: format!(
            "duplicate {kind} `{sym_name}` across workspace modules `{first_module}` and `{second_module}`"
        ),
        derivation: vec![
            "Whole-program topological workspace merge requires unique top-level symbol names"
                .to_string(),
            format!("first declared in module `{first_module}` (`{first_file}`)"),
            format!("conflicting declaration in module `{second_module}` (`{second_file}`)"),
        ],
        witness: Some(format!(
            "{kind} `{sym_name}`: `{first_module}` ({first_file}) vs `{second_module}` ({second_file})"
        )),
        fix_hint: format!(
            "Rename `{sym_name}` in `{second_module}` or deduplicate the shared {kind} into an upstream library module."
        ),
    }
}

fn duplicate_design_diag(
    design_name: &str,
    first_module: &str,
    first_file: &str,
    second_module: &str,
    second_file: &str,
    line: usize,
    col: usize,
) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: ERR_MOD_DUPLICATE_DESIGN.to_string(),
        stage: STAGE_1_2.to_string(),
        file: second_file.to_string(),
        line: line.max(1),
        col: col.max(1),
        message: format!(
            "duplicate design `{design_name}` across workspace modules `{first_module}` and `{second_module}`"
        ),
        derivation: vec![
            "Whole-program topological workspace merge requires unique `design` state machine names"
                .to_string(),
            format!("first `design {design_name}` declared in module `{first_module}` (`{first_file}`)"),
            format!("conflicting `design {design_name}` declared in module `{second_module}` (`{second_file}`)"),
        ],
        witness: Some(format!(
            "design `{design_name}`: `{first_module}` ({first_file}) vs `{second_module}` ({second_file})"
        )),
        fix_hint: format!(
            "Rename `design {design_name}` in `{second_module}` or consolidate the state machine into a single upstream module."
        ),
    }
}

// ============================================================================
// Cross-Module Generic Pre-Linker & Residual Generic Record Normalization
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WsTokKind {
    Trivia,
    StrLit,
    Ident,
    Number,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WsTok {
    kind: WsTokKind,
    start: usize,
    end: usize,
    text: String,
}

impl WsTok {
    fn is_trivia(&self) -> bool {
        self.kind == WsTokKind::Trivia
    }

    fn is_punct(&self, s: &str) -> bool {
        self.kind == WsTokKind::Punct && self.text == s
    }

    fn is_ident(&self, s: &str) -> bool {
        self.kind == WsTokKind::Ident && self.text == s
    }

    fn is_keyword(&self) -> bool {
        self.kind == WsTokKind::Ident && is_ws_keyword(&self.text)
    }
}

fn is_ws_keyword(s: &str) -> bool {
    matches!(
        s,
        "module"
            | "use"
            | "pub"
            | "type"
            | "effect"
            | "fn"
            | "handle"
            | "spec"
            | "design"
            | "let"
            | "var"
            | "if"
            | "else"
            | "match"
            | "for"
            | "in"
            | "while"
            | "loop"
            | "break"
            | "continue"
            | "return"
            | "with"
            | "on"
            | "when"
            | "must"
            | "forbid"
            | "conserves"
            | "fail"
            | "true"
            | "false"
    )
}

/// Lossless, infallible comment- and string-literal-aware scanner for workspace
/// cross-module generic pre-linking.
fn lex_ws_lossless(src: &str) -> Vec<WsTok> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut tokens = Vec::new();

    while i < len {
        let ch = bytes[i];
        let start = i;

        // Whitespace
        if ch == b' ' || ch == b'\t' || ch == b'\r' || ch == b'\n' {
            while i < len
                && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\r' || bytes[i] == b'\n')
            {
                i += 1;
            }
            tokens.push(WsTok {
                kind: WsTokKind::Trivia,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Line comment: // ...
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                let c = src[i..].chars().next().unwrap_or(' ');
                i += c.len_utf8();
            }
            tokens.push(WsTok {
                kind: WsTokKind::Trivia,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Nested block comment: /* ... */
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    let c = src[i..].chars().next().unwrap_or(' ');
                    i += c.len_utf8();
                }
            }
            tokens.push(WsTok {
                kind: WsTokKind::Trivia,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // String literal
        if ch == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\\' {
                    i += 1;
                    if i < len {
                        let esc = src[i..].chars().next().unwrap_or(' ');
                        i += esc.len_utf8();
                    }
                    continue;
                }
                let c = src[i..].chars().next().unwrap_or(' ');
                i += c.len_utf8();
            }
            tokens.push(WsTok {
                kind: WsTokKind::StrLit,
                start,
                end: i,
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
            tokens.push(WsTok {
                kind: WsTokKind::Number,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Identifier or keyword
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(WsTok {
                kind: WsTokKind::Ident,
                start,
                end: i,
                text: src[start..i].to_string(),
            });
            continue;
        }

        // Two-character punctuation
        if i + 1 < len {
            let is_two = matches!(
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
            if is_two {
                i += 2;
                tokens.push(WsTok {
                    kind: WsTokKind::Punct,
                    start,
                    end: i,
                    text: src[start..i].to_string(),
                });
                continue;
            }
        }

        let single_ch = src[i..].chars().next().unwrap_or('?');
        i += single_ch.len_utf8();
        tokens.push(WsTok {
            kind: WsTokKind::Punct,
            start,
            end: i,
            text: src[start..i].to_string(),
        });
    }

    tokens
}

fn ws_next_sig(toks: &[WsTok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn ws_find_matching(toks: &[WsTok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth: usize = 0;
    for (idx, tok) in toks.iter().enumerate().skip(open_idx) {
        if tok.is_punct(open) {
            depth += 1;
        } else if tok.is_punct(close) {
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

/// Parses `<T1, T2, ...>` (with balanced nested `<...>`) starting at `lt_idx`,
/// returning `(trimmed_arg_strings, gt_idx)`.
fn ws_parse_angle_args(toks: &[WsTok], lt_idx: usize) -> Option<(Vec<String>, usize)> {
    if !toks.get(lt_idx)?.is_punct("<") {
        return None;
    }
    let mut depth: usize = 0;
    let mut args = Vec::new();
    let mut current = String::new();
    let mut idx = lt_idx;

    while idx < toks.len() {
        let tok = &toks[idx];
        if tok.is_punct("<") {
            if depth > 0 {
                current.push_str(&tok.text);
            }
            depth += 1;
        } else if tok.is_punct(">") {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                let trimmed = current.trim().to_string();
                if trimmed.is_empty() {
                    return None;
                }
                args.push(trimmed);
                return Some((args, idx));
            }
            current.push_str(&tok.text);
        } else if depth == 1 && tok.is_punct(",") {
            let trimmed = current.trim().to_string();
            if trimmed.is_empty() {
                return None;
            }
            args.push(trimmed);
            current.clear();
        } else if depth >= 1 {
            if tok.is_punct(";") || tok.is_punct("{") || tok.is_punct("}") || tok.is_punct("(") || tok.is_punct(")") {
                return None;
            }
            if !tok.is_trivia() {
                current.push_str(&tok.text);
            } else if !current.is_empty() && !current.ends_with(' ') {
                current.push(' ');
            }
        }
        idx += 1;
    }

    None
}

fn ws_extract_module_name(file: &SourceFile, toks: &[WsTok]) -> String {
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
        } else if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        } else if brace_depth == 0 && toks[i].is_ident("module") {
            let mut segs = Vec::new();
            let mut cur = i + 1;
            while let Some(sig) = ws_next_sig(toks, cur) {
                if toks[sig].kind == WsTokKind::Ident && !toks[sig].is_keyword() {
                    segs.push(toks[sig].text.clone());
                    cur = sig + 1;
                    if let Some(after) = ws_next_sig(toks, cur) {
                        if toks[after].is_punct(".") {
                            cur = after + 1;
                            continue;
                        }
                    }
                    break;
                }
                break;
            }
            if !segs.is_empty() {
                return segs.join(".");
            }
        }
        i += 1;
    }

    // Fallback: file stem from path (matching `spine_stage1_cst_hir::resolve_module_name`)
    let file_name = file
        .path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&file.path);
    file_name
        .strip_suffix(".gift")
        .unwrap_or(file_name)
        .to_string()
}

#[derive(Debug, Clone)]
struct WsUseStmt {
    start_byte: usize,
    end_byte: usize,
    path: Vec<String>,
}

fn ws_extract_uses(toks: &[WsTok]) -> Vec<WsUseStmt> {
    let mut uses = Vec::new();
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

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
        if brace_depth == 0 && toks[i].is_ident("use") {
            let start_byte = toks[i].start;
            let mut segs = Vec::new();
            let mut cur = i + 1;
            let mut end_byte = toks[i].end;
            while let Some(sig) = ws_next_sig(toks, cur) {
                if toks[sig].kind == WsTokKind::Ident && !toks[sig].is_keyword() {
                    segs.push(toks[sig].text.clone());
                    end_byte = toks[sig].end;
                    cur = sig + 1;
                    if let Some(after) = ws_next_sig(toks, cur) {
                        if toks[after].is_punct(".") {
                            cur = after + 1;
                            continue;
                        }
                        if toks[after].is_punct(";") {
                            end_byte = toks[after].end;
                            cur = after + 1;
                        }
                    }
                    break;
                }
                break;
            }
            if !segs.is_empty() {
                uses.push(WsUseStmt {
                    start_byte,
                    end_byte,
                    path: segs,
                });
                i = cur;
                continue;
            }
        }
        i += 1;
    }

    uses
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CrossModuleGenericDecl {
    module_name: String,
    name: String,
    type_params: Vec<String>,
    raw_source: String,
    record_fields_raw: Option<String>,
}

#[derive(Debug, Default, Clone)]
struct WorkspaceGenericRegistry {
    generic_records: BTreeMap<String, CrossModuleGenericDecl>,
    generic_fns: BTreeMap<String, CrossModuleGenericDecl>,
}

impl WorkspaceGenericRegistry {
    fn is_empty(&self) -> bool {
        self.generic_records.is_empty() && self.generic_fns.is_empty()
    }

    fn is_generic_record_or_mono(&self, name: &str) -> bool {
        if self.generic_records.contains_key(name) {
            return true;
        }
        self.generic_records
            .keys()
            .any(|base| name.starts_with(base) && name[base.len()..].starts_with("Mono"))
    }

    fn is_generic_fn_or_mono(&self, name: &str) -> bool {
        if self.generic_fns.contains_key(name) {
            return true;
        }
        self.generic_fns
            .keys()
            .any(|base| name.starts_with(base) && name[base.len()..].starts_with("_mono_"))
    }
}

fn ws_pascal_ize(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut capitalize_next = true;
    for ch in ty.chars() {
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
    out
}

fn ws_mangle_generic_record_name(rec_name: &str, concrete_tys: &[String]) -> String {
    let suffix: String = concrete_tys.iter().map(|t| ws_pascal_ize(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

fn ws_split_type_args_str(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut angle: usize = 0;
    for ch in s.chars() {
        match ch {
            '<' => {
                angle += 1;
                cur.push(ch);
            }
            '>' => {
                angle = angle.saturating_sub(1);
                cur.push(ch);
            }
            ',' if angle == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let last = cur.trim().to_string();
    if !last.is_empty() {
        parts.push(last);
    }
    parts
}

fn ws_normalize_type_str(ty: &str, registry: &WorkspaceGenericRegistry) -> String {
    let trimmed = ty.trim();
    let Some(lt) = trimmed.find('<') else {
        return trimmed.to_string();
    };
    if !trimmed.ends_with('>') {
        return trimmed.to_string();
    }
    let head = trimmed[..lt].trim();
    let Some(decl) = registry.generic_records.get(head) else {
        return trimmed.to_string();
    };
    let raw_args = ws_split_type_args_str(&trimmed[lt + 1..trimmed.len() - 1]);
    if raw_args.len() != decl.type_params.len() {
        return trimmed.to_string();
    }
    let norm_args: Vec<String> = raw_args
        .iter()
        .map(|a| ws_normalize_type_str(a, registry))
        .collect();
    ws_mangle_generic_record_name(head, &norm_args)
}

fn ws_substitute_record_fields(fields_raw: &str, subst: &BTreeMap<String, String>) -> String {
    let toks = lex_ws_lossless(fields_raw);
    let mut out = String::with_capacity(fields_raw.len());
    let mut in_type = false;
    let mut angle: usize = 0;
    for tok in &toks {
        if tok.is_punct(":") && !in_type {
            in_type = true;
            out.push_str(&tok.text);
        } else if in_type && tok.is_punct("<") {
            angle += 1;
            out.push_str(&tok.text);
        } else if in_type && tok.is_punct(">") {
            angle = angle.saturating_sub(1);
            out.push_str(&tok.text);
        } else if in_type && angle == 0 && tok.is_punct(",") {
            in_type = false;
            out.push_str(&tok.text);
        } else if in_type && tok.kind == WsTokKind::Ident {
            if let Some(repl) = subst.get(&tok.text) {
                out.push_str(repl);
            } else {
                out.push_str(&tok.text);
            }
        } else {
            out.push_str(&tok.text);
        }
    }
    out
}

/// Scans a single file's top-level declarations, collecting:
/// - `local_types`: all top-level `type` names declared in this file,
/// - `local_fns`: all top-level `fn` names declared in this file,
/// - `pub_generic_records`: all `pub type Name<...>` generic record declarations,
/// - `pub_generic_fns`: all `pub fn name<...>` generic function declarations.
fn scan_file_top_level_generics(
    module_name: &str,
    src: &str,
    toks: &[WsTok],
) -> (
    BTreeSet<String>,
    BTreeSet<String>,
    Vec<CrossModuleGenericDecl>,
    Vec<CrossModuleGenericDecl>,
) {
    let mut local_types = BTreeSet::new();
    let mut local_fns = BTreeSet::new();
    let mut gen_records = Vec::new();
    let mut gen_fns = Vec::new();

    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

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

        if brace_depth == 0 {
            let (decl_start, is_pub, kw_idx) = if toks[i].is_ident("pub") {
                match ws_next_sig(toks, i + 1) {
                    Some(next_i) => (i, true, next_i),
                    None => {
                        i += 1;
                        continue;
                    }
                }
            } else {
                (i, false, i)
            };

            if toks[kw_idx].is_ident("type") {
                if let Some(name_idx) = ws_next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == WsTokKind::Ident && !toks[name_idx].is_keyword() {
                        let rec_name = toks[name_idx].text.clone();
                        local_types.insert(rec_name.clone());

                        if is_pub {
                            if let Some(lt_idx) = ws_next_sig(toks, name_idx + 1) {
                                if toks[lt_idx].is_punct("<") {
                                    if let Some((type_params, gt_idx)) =
                                        ws_parse_angle_args(toks, lt_idx)
                                    {
                                        let valid_params = type_params.iter().all(|p| {
                                            !p.is_empty()
                                                && !is_ws_keyword(p)
                                                && p.chars()
                                                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
                                        });
                                        if valid_params {
                                            if let Some(eq_idx) = ws_next_sig(toks, gt_idx + 1) {
                                                if toks[eq_idx].is_punct("=") {
                                                    if let Some(lb) = ws_next_sig(toks, eq_idx + 1) {
                                                        if toks[lb].is_punct("{") {
                                                            if let Some(rb) = ws_find_matching(
                                                                toks, lb, "{", "}",
                                                            ) {
                                                                let end_tok = ws_next_sig(
                                                                    toks,
                                                                    rb + 1,
                                                                )
                                                                .filter(|&s| {
                                                                    toks[s].is_punct(";")
                                                                })
                                                                .unwrap_or(rb);
                                                                let raw_source = src
                                                                    [toks[decl_start].start
                                                                        ..toks[end_tok].end]
                                                                    .to_string();
                                                                let fields_raw = src
                                                                    [toks[lb].end..toks[rb].start]
                                                                    .to_string();
                                                                gen_records.push(
                                                                    CrossModuleGenericDecl {
                                                                        module_name: module_name
                                                                            .to_string(),
                                                                        name: rec_name,
                                                                        type_params,
                                                                        raw_source,
                                                                        record_fields_raw: Some(
                                                                            fields_raw,
                                                                        ),
                                                                    },
                                                                );
                                                                i = end_tok + 1;
                                                                continue;
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else if toks[kw_idx].is_ident("fn") {
                if let Some(name_idx) = ws_next_sig(toks, kw_idx + 1) {
                    if toks[name_idx].kind == WsTokKind::Ident && !toks[name_idx].is_keyword() {
                        let fn_name = toks[name_idx].text.clone();
                        local_fns.insert(fn_name.clone());

                        if is_pub {
                            if let Some(lt_idx) = ws_next_sig(toks, name_idx + 1) {
                                if toks[lt_idx].is_punct("<") {
                                    if let Some((type_params, gt_idx)) =
                                        ws_parse_angle_args(toks, lt_idx)
                                    {
                                        let valid_params = type_params.iter().all(|p| {
                                            !p.is_empty()
                                                && !is_ws_keyword(p)
                                                && p.chars()
                                                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
                                        });
                                        if valid_params {
                                            if let Some(lp) = ws_next_sig(toks, gt_idx + 1) {
                                                if toks[lp].is_punct("(") {
                                                    if let Some(rp) =
                                                        ws_find_matching(toks, lp, "(", ")")
                                                    {
                                                        let mut scan = rp + 1;
                                                        let mut body_lb = None;
                                                        while scan < toks.len() {
                                                            if toks[scan].is_punct("{") {
                                                                body_lb = Some(scan);
                                                                break;
                                                            }
                                                            if toks[scan].is_punct(";") {
                                                                break;
                                                            }
                                                            scan += 1;
                                                        }
                                                        if let Some(lb) = body_lb {
                                                            if let Some(rb) = ws_find_matching(
                                                                toks, lb, "{", "}",
                                                            ) {
                                                                let raw_source = src
                                                                    [toks[decl_start].start
                                                                        ..toks[rb].end]
                                                                    .to_string();
                                                                gen_fns.push(
                                                                    CrossModuleGenericDecl {
                                                                        module_name: module_name
                                                                            .to_string(),
                                                                        name: fn_name,
                                                                        type_params,
                                                                        raw_source,
                                                                        record_fields_raw: None,
                                                                    },
                                                                );
                                                                i = rb + 1;
                                                                continue;
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    (local_types, local_fns, gen_records, gen_fns)
}

fn collect_non_header_idents(toks: &[WsTok], uses: &[WsUseStmt]) -> BTreeSet<String> {
    let mut idents = BTreeSet::new();
    for tok in toks {
        if tok.kind != WsTokKind::Ident || tok.is_keyword() {
            continue;
        }
        let inside_use = uses
            .iter()
            .any(|u| tok.start >= u.start_byte && tok.end <= u.end_byte);
        if !inside_use {
            idents.insert(tok.text.clone());
        }
    }
    idents
}

/// Deterministic workspace pre-linker that propagates cross-module `pub type Name<...>`
/// and `pub fn name<...>` generic templates into downstream importing modules before
/// per-file [`desugar_surface_gift`] monomorphization.
pub fn propagate_cross_module_generics(files: &[SourceFile]) -> Vec<SourceFile> {
    propagate_cross_module_generics_with_meta(files).0
}

fn propagate_cross_module_generics_with_meta(
    files: &[SourceFile],
) -> (Vec<SourceFile>, WorkspaceGenericRegistry) {
    struct FileScan {
        module_name: String,
        uses: Vec<WsUseStmt>,
        local_types: BTreeSet<String>,
        local_fns: BTreeSet<String>,
        referenced_idents: BTreeSet<String>,
    }

    let mut scans = Vec::with_capacity(files.len());
    let mut rec_candidates: BTreeMap<String, Vec<CrossModuleGenericDecl>> = BTreeMap::new();
    let mut fn_candidates: BTreeMap<String, Vec<CrossModuleGenericDecl>> = BTreeMap::new();

    for file in files {
        let toks = lex_ws_lossless(&file.content);
        let module_name = ws_extract_module_name(file, &toks);
        let uses = ws_extract_uses(&toks);
        let (local_types, local_fns, gen_recs, gen_fns) =
            scan_file_top_level_generics(&module_name, &file.content, &toks);
        let referenced_idents = collect_non_header_idents(&toks, &uses);

        for decl in gen_recs {
            rec_candidates
                .entry(decl.name.clone())
                .or_default()
                .push(decl);
        }
        for decl in gen_fns {
            fn_candidates
                .entry(decl.name.clone())
                .or_default()
                .push(decl);
        }

        scans.push(FileScan {
            module_name,
            uses,
            local_types,
            local_fns,
            referenced_idents,
        });
    }

    // Only register uniquely declared cross-module `pub` generics so genuine
    // duplicate declarations across modules still trigger `ERR_PKG_SYMBOL_COLLISION`.
    let mut registry = WorkspaceGenericRegistry::default();
    for (name, decls) in rec_candidates {
        if decls.len() == 1 {
            registry.generic_records.insert(name, decls.into_iter().next().unwrap());
        }
    }
    for (name, decls) in fn_candidates {
        if decls.len() == 1 {
            registry.generic_fns.insert(name, decls.into_iter().next().unwrap());
        }
    }

    if registry.is_empty() {
        return (files.to_vec(), registry);
    }

    let mut propagated = Vec::with_capacity(files.len());

    for (file, scan) in files.iter().zip(scans.iter()) {
        // Collect all modules imported by this file (either `use M;` or `use M.sym;`).
        let mut imported_modules: BTreeSet<String> = BTreeSet::new();
        let mut whole_module_uses: BTreeSet<String> = BTreeSet::new();
        for u in &scan.uses {
            let full = u.path.join(".");
            imported_modules.insert(full.clone());
            if u.path.len() == 1 {
                whole_module_uses.insert(full);
            } else if u.path.len() >= 2 {
                let prefix = u.path[..u.path.len() - 1].join(".");
                imported_modules.insert(prefix);
            }
        }

        // Seed injected generic records & functions referenced in this file from imported modules.
        let mut injected_recs: BTreeSet<String> = BTreeSet::new();
        let mut injected_fns: BTreeSet<String> = BTreeSet::new();

        for (rec_name, decl) in &registry.generic_records {
            if decl.module_name != scan.module_name
                && imported_modules.contains(&decl.module_name)
                && !scan.local_types.contains(rec_name)
                && scan.referenced_idents.contains(rec_name)
            {
                injected_recs.insert(rec_name.clone());
            }
        }
        for (fn_name, decl) in &registry.generic_fns {
            if decl.module_name != scan.module_name
                && imported_modules.contains(&decl.module_name)
                && !scan.local_fns.contains(fn_name)
                && scan.referenced_idents.contains(fn_name)
            {
                injected_fns.insert(fn_name.clone());
            }
        }

        // Fixed-point transitive closure: if an injected generic fn/record references
        // another generic record/fn (e.g. `pick_first<A, B>(p: Pair<A, B>)`), inject it too.
        loop {
            let mut added = false;
            let mut newly_referenced: BTreeSet<String> = BTreeSet::new();
            let mut active_modules: BTreeSet<String> = imported_modules.clone();

            for rname in &injected_recs {
                if let Some(decl) = registry.generic_records.get(rname) {
                    active_modules.insert(decl.module_name.clone());
                    for tok in lex_ws_lossless(&decl.raw_source) {
                        if tok.kind == WsTokKind::Ident && !tok.is_keyword() {
                            newly_referenced.insert(tok.text);
                        }
                    }
                }
            }
            for fname in &injected_fns {
                if let Some(decl) = registry.generic_fns.get(fname) {
                    active_modules.insert(decl.module_name.clone());
                    for tok in lex_ws_lossless(&decl.raw_source) {
                        if tok.kind == WsTokKind::Ident && !tok.is_keyword() {
                            newly_referenced.insert(tok.text);
                        }
                    }
                }
            }

            for ident in &newly_referenced {
                if let Some(decl) = registry.generic_records.get(ident) {
                    if decl.module_name != scan.module_name
                        && active_modules.contains(&decl.module_name)
                        && !scan.local_types.contains(ident)
                        && injected_recs.insert(ident.clone())
                    {
                        added = true;
                    }
                }
                if let Some(decl) = registry.generic_fns.get(ident) {
                    if decl.module_name != scan.module_name
                        && active_modules.contains(&decl.module_name)
                        && !scan.local_fns.contains(ident)
                        && injected_fns.insert(ident.clone())
                    {
                        added = true;
                    }
                }
            }

            if !added {
                break;
            }
        }

        // Rewrite qualified `use M.sym;` -> `use M;` (deduplicated) ONLY when `sym` is a
        // verified `pub` generic in `M`, so Stage 1-2 linking still establishes the `M -> file`
        // topological edge even when `M` specialized `sym` into mangled names.
        let mut use_rewrites: Vec<(usize, usize, String)> = Vec::new();
        let mut emitted_whole_uses = whole_module_uses;
        for u in &scan.uses {
            if u.path.len() >= 2 {
                let prefix = u.path[..u.path.len() - 1].join(".");
                let sym = &u.path[u.path.len() - 1];
                let is_pub_generic_rec = registry
                    .generic_records
                    .get(sym)
                    .is_some_and(|d| d.module_name == prefix);
                let is_pub_generic_fn = registry
                    .generic_fns
                    .get(sym)
                    .is_some_and(|d| d.module_name == prefix);
                if is_pub_generic_rec || is_pub_generic_fn {
                    let replacement = if emitted_whole_uses.insert(prefix.clone()) {
                        format!("use {prefix};")
                    } else {
                        String::new()
                    };
                    use_rewrites.push((u.start_byte, u.end_byte, replacement));
                }
            }
        }

        let mut updated = if use_rewrites.is_empty() {
            file.content.clone()
        } else {
            let mut out = String::with_capacity(file.content.len());
            let mut cursor: usize = 0;
            for (s, e, repl) in use_rewrites {
                if s >= cursor && e <= file.content.len() {
                    out.push_str(&file.content[cursor..s]);
                    out.push_str(&repl);
                    cursor = e;
                }
            }
            out.push_str(&file.content[cursor..]);
            out
        };

        if !injected_recs.is_empty() || !injected_fns.is_empty() {
            if !updated.ends_with('\n') {
                updated.push('\n');
            }
            for rname in &injected_recs {
                if let Some(decl) = registry.generic_records.get(rname) {
                    updated.push('\n');
                    updated.push_str(&decl.raw_source);
                    updated.push('\n');
                }
            }
            for fname in &injected_fns {
                if let Some(decl) = registry.generic_fns.get(fname) {
                    updated.push('\n');
                    updated.push_str(&decl.raw_source);
                    updated.push('\n');
                }
            }
        }

        propagated.push(SourceFile {
            path: file.path.clone(),
            content: updated,
        });
    }

    (propagated, registry)
}

/// Normalizes any residual `GenericRec<ConcreteArgs>` type references produced when
/// Pass 6 (`desugar_generic_functions`) specializes a generic function whose signature
/// referenced a generic record template (e.g. `pick_first<A, B>(p: Pair<A, B>)` ->
/// `pick_first_mono_int_bool(p: Pair<Int, Bool>)` -> `p: PairMonoIntBool`), synthesizing
/// any missing concrete record declaration deterministically.
fn normalize_residual_generic_record_refs(
    src: &str,
    registry: &WorkspaceGenericRegistry,
) -> String {
    if registry.generic_records.is_empty() {
        return src.to_string();
    }

    let toks = lex_ws_lossless(src);

    // Collect concrete `type Name =` declarations already present in `src`.
    let mut existing_records: BTreeSet<String> = BTreeSet::new();
    let mut idx: usize = 0;
    let mut brace_depth: usize = 0;
    while idx < toks.len() {
        if toks[idx].is_punct("{") {
            brace_depth += 1;
        } else if toks[idx].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        } else if brace_depth == 0 && toks[idx].is_ident("type") {
            if let Some(name_idx) = ws_next_sig(&toks, idx + 1) {
                if toks[name_idx].kind == WsTokKind::Ident && !toks[name_idx].is_keyword() {
                    existing_records.insert(toks[name_idx].text.clone());
                }
            }
        }
        idx += 1;
    }

    let mut out = String::with_capacity(src.len());
    let mut new_record_decls: BTreeMap<String, String> = BTreeMap::new();
    let mut changed = false;
    let mut i: usize = 0;

    while i < toks.len() {
        if toks[i].kind == WsTokKind::Ident && !toks[i].is_keyword() {
            if let Some(decl) = registry.generic_records.get(&toks[i].text) {
                if let Some(lt_idx) = ws_next_sig(&toks, i + 1) {
                    if toks[lt_idx].is_punct("<") {
                        if let Some((raw_args, gt_idx)) = ws_parse_angle_args(&toks, lt_idx) {
                            if raw_args.len() == decl.type_params.len() {
                                let norm_args: Vec<String> = raw_args
                                    .iter()
                                    .map(|a| ws_normalize_type_str(a, registry))
                                    .collect();
                                let mangled = ws_mangle_generic_record_name(&decl.name, &norm_args);
                                out.push_str(&mangled);
                                changed = true;

                                if !existing_records.contains(&mangled)
                                    && !new_record_decls.contains_key(&mangled)
                                {
                                    if let Some(fields_raw) = &decl.record_fields_raw {
                                        let mut subst = BTreeMap::new();
                                        for (tp, arg) in
                                            decl.type_params.iter().zip(norm_args.iter())
                                        {
                                            subst.insert(tp.clone(), arg.clone());
                                        }
                                        let spec_fields =
                                            ws_substitute_record_fields(fields_raw, &subst);
                                        let normalized_fields =
                                            normalize_residual_generic_record_refs(
                                                &spec_fields,
                                                registry,
                                            );
                                        new_record_decls.insert(
                                            mangled.clone(),
                                            format!(
                                                "pub type {mangled} = {{{normalized_fields}}};"
                                            ),
                                        );
                                    }
                                }

                                i = gt_idx + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    if !changed {
        return src.to_string();
    }

    if !new_record_decls.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        for decl_src in new_record_decls.values() {
            out.push('\n');
            out.push_str(decl_src);
            out.push('\n');
        }
    }

    out
}

// ============================================================================
// AST Reference Collectors (for Dead Default Generic Fallback Pruning)
// ============================================================================

fn collect_type_refs(ty: &Type, out: &mut BTreeSet<String>) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            out.insert(name.clone());
        }
        Type::Generic { name, args } => {
            out.insert(name.clone());
            for a in args {
                collect_type_refs(a, out);
            }
        }
    }
}

fn collect_expr_calls_and_types(
    expr: &Expr,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    match expr {
        Expr::IntLit(_)
        | Expr::DecimalLit { .. }
        | Expr::DurationLit { .. }
        | Expr::BoolLit(_)
        | Expr::StrLit(_)
        | Expr::Var(_)
        | Expr::EnumVariant { .. } => {}
        Expr::UnaryNeg(inner) | Expr::UnaryNot(inner) => collect_expr_calls_and_types(inner, calls, types),
        Expr::BinOp { lhs, rhs, .. } => {
            collect_expr_calls_and_types(lhs, calls, types);
            collect_expr_calls_and_types(rhs, calls, types);
        }
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            collect_expr_calls_and_types(cond, calls, types);
            collect_expr_calls_and_types(then_expr, calls, types);
            collect_expr_calls_and_types(else_expr, calls, types);
        }
        Expr::Call { name, args } => {
            calls.insert(name.clone());
            for a in args {
                collect_expr_calls_and_types(a, calls, types);
            }
        }
        Expr::Perform { args, .. } => {
            for a in args {
                collect_expr_calls_and_types(a, calls, types);
            }
        }
        Expr::RecordLit { type_name, fields } => {
            types.insert(type_name.clone());
            for (_, v) in fields {
                collect_expr_calls_and_types(v, calls, types);
            }
        }
        Expr::FieldAccess { target, .. } => collect_expr_calls_and_types(target, calls, types),
        Expr::Match { scrutinee, arms } => {
            collect_expr_calls_and_types(scrutinee, calls, types);
            for arm in arms {
                collect_expr_calls_and_types(&arm.body, calls, types);
            }
        }
        Expr::Block(block) => collect_block_calls_and_types(block, calls, types),
    }
}

fn collect_stmt_calls_and_types(
    stmt: &Stmt,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    match stmt {
        Stmt::Let { ty, value, .. } | Stmt::Var { ty, value, .. } => {
            if let Some(t) = ty {
                collect_type_refs(t, types);
            }
            collect_expr_calls_and_types(value, calls, types);
        }
        Stmt::Assign { value, .. } | Stmt::Return { value, .. } => {
            collect_expr_calls_and_types(value, calls, types);
        }
        Stmt::For {
            start, end, body, ..
        } => {
            collect_expr_calls_and_types(start, calls, types);
            collect_expr_calls_and_types(end, calls, types);
            collect_block_calls_and_types(body, calls, types);
        }
        Stmt::Expr { expr, .. } => collect_expr_calls_and_types(expr, calls, types),
    }
}

fn collect_block_calls_and_types(
    block: &Block,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    for stmt in &block.stmts {
        collect_stmt_calls_and_types(stmt, calls, types);
    }
    if let Some(tail) = &block.tail {
        collect_expr_calls_and_types(tail, calls, types);
    }
}

fn collect_design_calls_and_types(
    design: &DesignDecl,
    calls: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    for st in &design.states {
        collect_type_refs(&st.ty, types);
    }
    for tr in &design.transitions {
        collect_type_refs(&tr.param_ty, types);
        if let Some(g) = &tr.guard {
            collect_expr_calls_and_types(g, calls, types);
        }
        for (_, expr) in &tr.updates {
            collect_expr_calls_and_types(expr, calls, types);
        }
    }
    for sp in &design.specs {
        match sp {
            DesignSpecItem::Must(expr) => collect_expr_calls_and_types(expr, calls, types),
            DesignSpecItem::ConservesSingle(_) | DesignSpecItem::ConservesPair(_, _) => {}
        }
    }
}

// ============================================================================
// Stage 0 -> 2 -> Whole-Program Merge -> Stages 3..5 Core Pipeline
// ============================================================================

/// Desugars all source files via [`desugar_surface_gift`], preserving raw text on
/// desugar failure so Stage 1-2 emits canonical proof-level syntax diagnostics.
fn desugar_workspace_files(
    files: &[SourceFile],
    registry: &WorkspaceGenericRegistry,
) -> Vec<SourceFile> {
    let mut desugared = Vec::with_capacity(files.len());
    for file in files {
        let canonical = match desugar_surface_gift(&file.content) {
            Ok(report) => {
                normalize_residual_generic_record_refs(&report.canonical_source, registry)
            }
            Err(_) => file.content.clone(),
        };
        desugared.push(SourceFile {
            path: file.path.clone(),
            content: canonical,
        });
    }
    // Deduplicate cross-module monomorphized generic record declarations (`*Mono*`)
    // across files before Stage 1->2 `cross_module_linker` runs so imported and local
    // specializations of the same concrete tuple never trigger `E-PKG-AMBIGUOUS-IMPORT`.
    let mut seen_mono_records: BTreeSet<String> = BTreeSet::new();
    for file in &mut desugared {
        let mut filtered_lines = Vec::new();
        for line in file.content.lines() {
            let trimmed = line.trim();
            let rest = trimmed
                .strip_prefix("pub type ")
                .or_else(|| trimmed.strip_prefix("type "));
            let is_dup_mono = if let Some(after_kw) = rest {
                let name = after_kw
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                if !name.is_empty() && name.contains("Mono") && trimmed.contains('{') && trimmed.ends_with(';') {
                    !seen_mono_records.insert(name.to_string())
                } else {
                    false
                }
            } else {
                false
            };
            if !is_dup_mono {
                filtered_lines.push(line);
            }
        }
        file.content = filtered_lines.join("\n");
    }
    desugared
}

/// Merges all resolved modules in exact topological order (`resolved.topo_order`)
/// into a single unified whole-program [`Program`], preserving `std.*` imports,
/// `designs`, and `specs` in deterministic topological order, deduplicating
/// cross-module monomorphized generic records/functions, pruning uncalled default
/// generic fallbacks so `rustc -D warnings` emits zero `dead_code` warnings, and
/// rejecting colliding non-generic top-level symbols deterministically.
fn merge_resolved_workspace(
    resolved: &ResolvedWorkspace,
    registry: &WorkspaceGenericRegistry,
) -> Result<
    (
        Program,
        BTreeMap<String, String>,
        BTreeMap<String, String>,
        String,
    ),
    Vec<UnifiedDiagnostic>,
> {
    let mut merged_uses = Vec::new();
    let mut seen_std_uses: BTreeSet<Vec<String>> = BTreeSet::new();

    let mut merged_records = Vec::new();
    let mut merged_enums = Vec::new();
    let mut merged_specs = Vec::new();
    let mut merged_effects = Vec::new();
    let mut merged_designs = Vec::new();
    let mut merged_functions = Vec::new();

    let mut seen_types: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_specs: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_effects: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_designs: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut seen_fns: BTreeMap<String, (String, String)> = BTreeMap::new();

    let mut fn_to_file: BTreeMap<String, String> = BTreeMap::new();
    let mut design_to_file: BTreeMap<String, String> = BTreeMap::new();
    let mut collision_diags: Vec<UnifiedDiagnostic> = Vec::new();
    let mut root_module_decl = None;
    let mut root_file = "<workspace>".to_string();

    for mod_name in &resolved.topo_order {
        let Some(unit) = resolved.units.get(mod_name) else {
            continue;
        };

        root_module_decl = unit.program.module.clone();
        root_file = unit.file.clone();

        for use_decl in &unit.program.uses {
            if use_decl.path.first().map(String::as_str) == Some("std")
                && seen_std_uses.insert(use_decl.path.clone())
            {
                merged_uses.push(use_decl.clone());
            }
        }

        for rec in &unit.program.records {
            if let Some((prev_mod, prev_file)) = seen_types.get(&rec.name) {
                if registry.is_generic_record_or_mono(&rec.name) {
                    // Identically specialized cross-module generic record: deduplicate cleanly.
                    continue;
                }
                collision_diags.push(collision_diag(
                    "record type",
                    &rec.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    rec.span.line,
                    rec.span.col,
                ));
                continue;
            }
            seen_types.insert(rec.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_records.push(rec.clone());
        }

        for en in &unit.program.enums {
            if let Some((prev_mod, prev_file)) = seen_types.get(&en.name) {
                collision_diags.push(collision_diag(
                    "enum type",
                    &en.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    en.span.line,
                    en.span.col,
                ));
                continue;
            }
            seen_types.insert(en.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_enums.push(en.clone());
        }

        for spec in &unit.program.specs {
            if let Some((prev_mod, prev_file)) = seen_specs.get(&spec.name) {
                collision_diags.push(collision_diag(
                    "spec",
                    &spec.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    spec.span.line,
                    spec.span.col,
                ));
                continue;
            }
            seen_specs.insert(spec.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_specs.push(spec.clone());
        }

        for eff in &unit.program.effects {
            if let Some((prev_mod, prev_file)) = seen_effects.get(&eff.name) {
                collision_diags.push(collision_diag(
                    "effect",
                    &eff.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    eff.span.line,
                    eff.span.col,
                ));
                continue;
            }
            seen_effects.insert(eff.name.clone(), (mod_name.clone(), unit.file.clone()));
            merged_effects.push(eff.clone());
        }

        for design in &unit.program.designs {
            if let Some((prev_mod, prev_file)) = seen_designs.get(&design.name) {
                collision_diags.push(duplicate_design_diag(
                    &design.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    design.span.line,
                    design.span.col,
                ));
                continue;
            }
            seen_designs.insert(design.name.clone(), (mod_name.clone(), unit.file.clone()));
            design_to_file.insert(design.name.clone(), unit.file.clone());
            merged_designs.push(design.clone());
        }

        for func in &unit.program.functions {
            if let Some((prev_mod, prev_file)) = seen_fns.get(&func.name) {
                if registry.is_generic_fn_or_mono(&func.name) {
                    // Identically specialized cross-module generic function: deduplicate cleanly.
                    continue;
                }
                collision_diags.push(collision_diag(
                    "function",
                    &func.name,
                    prev_mod,
                    prev_file,
                    mod_name,
                    &unit.file,
                    func.span.line,
                    func.span.col,
                ));
                continue;
            }
            seen_fns.insert(func.name.clone(), (mod_name.clone(), unit.file.clone()));
            fn_to_file.insert(func.name.clone(), unit.file.clone());
            merged_functions.push(func.clone());
        }
    }

    if !collision_diags.is_empty() {
        return Err(collision_diags);
    }

    // Prune uncalled default generic fallback functions and unreferenced generic records
    // emitted by upstream library modules that had 0 local call sites, ensuring zero
    // `dead_code` warnings under `rustc -D warnings`.
    if !registry.is_empty() {
        let mut called_fns: BTreeSet<String> = BTreeSet::new();
        let mut _scratch_types: BTreeSet<String> = BTreeSet::new();

        for func in &merged_functions {
            let is_default_generic = registry.generic_fns.contains_key(&func.name);
            let mut local_calls = BTreeSet::new();
            collect_block_calls_and_types(&func.body, &mut local_calls, &mut _scratch_types);
            for callee in local_calls {
                if !is_default_generic || callee != func.name {
                    called_fns.insert(callee);
                }
            }
        }
        for design in &merged_designs {
            collect_design_calls_and_types(design, &mut called_fns, &mut _scratch_types);
        }

        merged_functions.retain(|func| {
            let is_default_fallback = registry.generic_fns.contains_key(&func.name);
            if is_default_fallback && func.name != "main" && !called_fns.contains(&func.name) {
                fn_to_file.remove(&func.name);
                return false;
            }
            true
        });

        let mut referenced_types: BTreeSet<String> = BTreeSet::new();
        let mut _scratch_calls: BTreeSet<String> = BTreeSet::new();

        for func in &merged_functions {
            for p in &func.params {
                collect_type_refs(&p.ty, &mut referenced_types);
            }
            collect_type_refs(&func.ret_ty, &mut referenced_types);
            collect_block_calls_and_types(&func.body, &mut _scratch_calls, &mut referenced_types);
        }
        for design in &merged_designs {
            collect_design_calls_and_types(design, &mut _scratch_calls, &mut referenced_types);
        }
        for eff in &merged_effects {
            for op in &eff.ops {
                for p in &op.params {
                    collect_type_refs(&p.ty, &mut referenced_types);
                }
                collect_type_refs(&op.ret_ty, &mut referenced_types);
            }
        }
        for sp in &merged_specs {
            for p in &sp.params {
                collect_type_refs(&p.ty, &mut referenced_types);
            }
        }
        for rec in &merged_records {
            if !registry.is_generic_record_or_mono(&rec.name) {
                referenced_types.insert(rec.name.clone());
            }
        }
        // Fixed-point closure over record field types so transitively referenced
        // specialized records are preserved.
        loop {
            let before = referenced_types.len();
            for rec in &merged_records {
                if referenced_types.contains(&rec.name) {
                    for f in &rec.fields {
                        collect_type_refs(&f.ty, &mut referenced_types);
                    }
                }
            }
            if referenced_types.len() == before {
                break;
            }
        }

        merged_records.retain(|rec| {
            !registry.is_generic_record_or_mono(&rec.name) || referenced_types.contains(&rec.name)
        });
    }

    let merged_program = Program {
        module: root_module_decl,
        uses: merged_uses,
        records: merged_records,
        enums: merged_enums,
        specs: merged_specs,
        effects: merged_effects,
        designs: merged_designs,
        functions: merged_functions,
    };

    Ok((merged_program, fn_to_file, design_to_file, root_file))
}

/// Runs Stages 0 through 5 across a multi-file workspace, propagating cross-module
/// generic records and functions, merging modules in topological order, and checking
/// the unified whole-program AST through THIR, MIR/CFG/Maranget, and Wall 2 formal
/// verification.
fn prepare_checked_workspace(
    files: &[SourceFile],
) -> Result<(Vec<String>, Program, SpineCheckReport, String), Vec<UnifiedDiagnostic>> {
    if files.is_empty() {
        return Err(vec![UnifiedDiagnostic {
            code: ERR_PKG_EMPTY_WORKSPACE.to_string(),
            stage: STAGE_1_2.to_string(),
            file: "<workspace>".to_string(),
            line: 1,
            col: 1,
            message: "workspace contains zero `.gift` source files".to_string(),
            derivation: vec![
                "Stage 1->2 workspace compilation requires at least one source file".to_string(),
            ],
            witness: None,
            fix_hint: "Pass at least one `SourceFile` containing a Gift module.".to_string(),
        }]);
    }

    // Step 0.5: Propagate cross-module `pub` generic records & generic functions into
    // downstream importing files prior to per-file monomorphization.
    let (propagated_files, generic_registry) = propagate_cross_module_generics_with_meta(files);

    // Step 1: Desugar surface syntax in every file deterministically.
    let desugared_files = desugar_workspace_files(&propagated_files, &generic_registry);

    // Step 2: Resolve topological build order & cross-module visibility lattice.
    let resolved = lower_sources_to_resolved(&desugared_files)
        .map_err(|diags| diags.into_iter().map(from_stage1_diag).collect::<Vec<_>>())?;

    // Step 3: Merge all exported types, effects, designs, specs, and functions in
    // topological order into a unified whole-program AST.
    let (merged_program, fn_to_file, design_to_file, root_file) =
        merge_resolved_workspace(&resolved, &generic_registry)?;

    // Step 4: Execute Stages 3, 4, and 5 across the unified whole-program AST.
    let mut all_diags: Vec<UnifiedDiagnostic> = Vec::new();
    let mut checked_expr_count = 0usize;
    let mut constants_folded = 0usize;
    let mut dead_stmts_removed = 0usize;
    let mut wall2_designs_verified = 0usize;

    match check_program_to_thir(&merged_program) {
        Ok(thir) => {
            checked_expr_count = thir.checked_expr_count;
        }
        Err(ds) => {
            all_diags.extend(ds.into_iter().map(|d| from_stage3_diag(&root_file, d)));
        }
    }

    if all_diags.is_empty() {
        match lower_and_optimize_mir(&merged_program) {
            Ok(mir) => {
                constants_folded = mir.total_constants_folded;
                dead_stmts_removed = mir.total_dead_stmts_removed;
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| {
                    let owner_file = fn_to_file
                        .get(&d.function)
                        .map(String::as_str)
                        .unwrap_or(&root_file);
                    from_stage4_diag(owner_file, d)
                }));
            }
        }
    }

    if all_diags.is_empty() {
        match verify_program_spine(&merged_program) {
            Ok(ver) => {
                wall2_designs_verified = ver
                    .design_certs
                    .iter()
                    .filter(|cert| cert.wall2_verified)
                    .count();
            }
            Err(ds) => {
                all_diags.extend(ds.into_iter().map(|d| {
                    let owner_file = design_to_file
                        .get(&d.design_name)
                        .map(String::as_str)
                        .unwrap_or(&root_file);
                    from_stage5_diag(owner_file, d)
                }));
            }
        }
    }

    if !all_diags.is_empty() {
        return Err(all_diags);
    }

    let check_report = SpineCheckReport {
        stages_passed: vec![
            STAGE_1_2.to_string(),
            STAGE_3.to_string(),
            STAGE_4.to_string(),
            STAGE_5.to_string(),
        ],
        module_count: resolved.units.len(),
        checked_expr_count,
        constants_folded,
        dead_stmts_removed,
        wall2_designs_verified,
        diagnostics: Vec::new(),
    };

    Ok((resolved.topo_order, merged_program, check_report, root_file))
}

// ============================================================================
// Public Workspace Compilation, DST Verification & Execution Entry Points
// ============================================================================

/// Compiles a multi-file `.gift` workspace through the complete 6-stage single-spine
/// pipeline:
/// 1. Desugars each file via [`desugar_surface_gift`],
/// 2. Resolves topological build order and cross-module visibility via
///    [`lower_sources_to_resolved`],
/// 3. Merges exported types (records, enums), effects, designs, specs, and functions
///    across all modules in topological order into a unified whole-program [`Program`],
/// 4. Runs full whole-program Stages 3-5 checking (THIR, MIR/CFG/Maranget, Wall 2) and
///    emits a single whole-program Rust 2024 crate via [`emit_program_rust0`].
pub fn compile_workspace_spine(
    crate_name: &str,
    files: &[SourceFile],
) -> Result<WorkspaceCompileOutput, Vec<UnifiedDiagnostic>> {
    let (topo_order, merged_program, mut check_report, root_file) =
        prepare_checked_workspace(files)?;

    let rust_artifact = emit_program_rust0(crate_name, &merged_program).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-CGN-RUST0-EMIT".to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: root_file.clone(),
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!(
                "Stage 6A whole-program Rust-0 emission for workspace crate `{crate_name}`"
            )],
            witness: None,
            fix_hint: "Check merged record/enum/function signatures for Rust 2024 compatibility."
                .to_string(),
        }]
    })?;

    check_report.stages_passed.push(STAGE_6_RUST0.to_string());

    Ok(WorkspaceCompileOutput {
        topo_order,
        merged_program,
        check_report,
        rust_artifact,
    })
}

/// Compiles a multi-file `.gift` workspace containing cross-module generic
/// functions and generic records through the complete 6-stage single-spine
/// pipeline, automatically propagating generic templates across module boundaries,
/// deduplicating identical specializations, and pruning uncalled default fallbacks.
pub fn compile_cross_module_generic_workspace(
    crate_name: &str,
    files: &[SourceFile],
) -> Result<WorkspaceCompileOutput, Vec<UnifiedDiagnostic>> {
    compile_workspace_spine(crate_name, files)
}

/// Compiles a multi-file `.gift` workspace through Stages 0-5, merges all modules in
/// topological order, and executes `entry_fn` on `gift-vm` with cross-module helper
/// function inlining and exact static `wcf_upper` fuel bounds.
pub fn run_workspace_on_vm(
    files: &[SourceFile],
    entry_fn: &str,
) -> Result<SpineVmRun, Vec<UnifiedDiagnostic>> {
    let (_topo_order, merged_program, _check_report, root_file) =
        prepare_checked_workspace(files)?;

    run_program_on_vm(&merged_program, entry_fn, None).map_err(|msg| {
        vec![UnifiedDiagnostic {
            code: "E-VM-EXEC-FAILED".to_string(),
            stage: STAGE_6_VM.to_string(),
            file: root_file,
            line: 1,
            col: 1,
            message: msg,
            derivation: vec![format!(
                "Stage 6B whole-program VM execution of entry function `{entry_fn}`"
            )],
            witness: None,
            fix_hint: "Verify entry function name, 0-parameter pure signature, and checked arithmetic bounds."
                .to_string(),
        }]
    })
}

/// Compiles a multi-file `.gift` workspace via [`compile_workspace_spine`],
/// verifies that every merged `DesignDecl` passed Stage 5 Wall 2 `GFC1` static
/// conservation/invariant certification and emitted a Rust-0 `step_in_place`
/// engine, executes deterministic multi-seed `SplitMix64` DST simulation across
/// `seeds * steps_per_seed` transitions per design, and optionally runs
/// `optional_entry_fn` on `gift-vm`.
pub fn verify_and_simulate_workspace_designs(
    crate_name: &str,
    files: &[SourceFile],
    seeds: u64,
    steps_per_seed: u64,
    optional_entry_fn: Option<&str>,
) -> Result<WorkspaceDesignDstReport, Vec<UnifiedDiagnostic>> {
    // 1. Compile the multi-file workspace through all 6 stages (including Stage 5 Wall 2).
    let compiled = compile_workspace_spine(crate_name, files)?;

    let design_count = compiled.merged_program.designs.len();
    let wall2_designs_verified = compiled.check_report.wall2_designs_verified;

    // 2. Confirm every merged `DesignDecl` passed Stage 5 Wall 2 GFC1 certification.
    if wall2_designs_verified != design_count {
        return Err(vec![UnifiedDiagnostic {
            code: "E-VER-WALL2-REJECTED".to_string(),
            stage: STAGE_5.to_string(),
            file: "<workspace>".to_string(),
            line: 1,
            col: 1,
            message: format!(
                "workspace Wall 2 verification mismatch: verified {wall2_designs_verified} of {design_count} merged designs"
            ),
            derivation: vec![
                "Cross-module workspace DST requires every merged `design` to hold a Stage 5 Wall 2 GFC1 certificate"
                    .to_string(),
            ],
            witness: Some(format!(
                "wall2_designs_verified={wall2_designs_verified}, expected={design_count}"
            )),
            fix_hint: "Ensure every `design` state machine in the workspace satisfies all Wall 2 conservation and non-negativity obligations."
                .to_string(),
        }]);
    }

    // 3. Confirm Stage 6A Rust-0 emission generated `step_in_place` engines for designs.
    if design_count > 0 && !compiled.rust_artifact.lib_rs.contains("step_in_place") {
        return Err(vec![UnifiedDiagnostic {
            code: "E-CGN-RUST0-EMIT".to_string(),
            stage: STAGE_6_RUST0.to_string(),
            file: "<workspace>".to_string(),
            line: 1,
            col: 1,
            message: format!(
                "emitted Rust-0 workspace crate `{crate_name}` is missing `step_in_place` engine code for {design_count} design(s)"
            ),
            derivation: vec![format!(
                "Stage 6A Rust-0 emission verification for workspace crate `{crate_name}`"
            )],
            witness: None,
            fix_hint: "Inspect `emit_program_rust0` lowering for workspace `design` declarations."
                .to_string(),
        }]);
    }

    // 4. Lower every merged `DesignDecl` into `real_design_dst::ParsedDesign`.
    let mut lowered_designs = Vec::with_capacity(design_count);
    for design in &compiled.merged_program.designs {
        let parsed = lower_design_decl_to_dst(design).map_err(|reason| {
            vec![UnifiedDiagnostic {
                code: "E-DST-LOWER-FAILED".to_string(),
                stage: STAGE_DESIGN_DST.to_string(),
                file: "<workspace>".to_string(),
                line: design.span.line.max(1),
                col: design.span.col.max(1),
                message: format!("[design `{}`] {reason}", design.name),
                derivation: vec![format!(
                    "Lowering merged workspace design `{}` into real_design_dst",
                    design.name
                )],
                witness: None,
                fix_hint: "Use supported arithmetic, comparison, and boolean expressions in design guards, updates, and specs."
                    .to_string(),
            }]
        })?;
        lowered_designs.push(parsed);
    }

    // 5. Execute deterministic multi-seed SplitMix64 simulation across all designs.
    let cfg = DstConfig {
        initial_seed: DEFAULT_DST_INITIAL_SEED,
        num_seeds: usize::try_from(seeds).unwrap_or(usize::MAX),
        steps_per_seed: usize::try_from(steps_per_seed).unwrap_or(usize::MAX),
        fault_rate_bps: 0,
    };

    let mut results: Vec<TestCaseResult> = Vec::with_capacity(lowered_designs.len());
    let mut total_transitions_executed: u64 = 0;

    for parsed in &lowered_designs {
        let res = run_single_design_dst(parsed, &cfg);
        let executed = (res.seeds_run as u64).saturating_mul(steps_per_seed);
        total_transitions_executed = total_transitions_executed.saturating_add(executed);
        results.push(res);
    }

    let suite_report = DstSuiteReport::from_results(results);
    let all_invariants_held = suite_report.all_passed();

    // 6. Optionally execute the workspace entry function on `gift-vm`.
    let vm_entry_result = match optional_entry_fn {
        Some(entry) => Some(run_workspace_on_vm(files, entry)?.value),
        None => None,
    };

    Ok(WorkspaceDesignDstReport {
        topo_order: compiled.topo_order,
        wall2_designs_verified,
        designs_simulated: lowered_designs.len(),
        seeds_per_design: seeds,
        total_transitions_executed,
        all_invariants_held,
        vm_entry_result,
    })
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cross_module_linker::{ERR_PKG_CYCLE, ERR_PKG_PRIVATE_ACCESS};

    fn sample_three_module_workspace() -> Vec<SourceFile> {
        // Deliberately pass files out of topological order to prove deterministic DAG sorting.
        vec![
            SourceFile {
                path: "src/settlement_app.gift".to_string(),
                content: r#"
module settlement_app;

use core_types.SettlementOrder;
use core_types.FeeTier;
use fee_math.compute_total_charge;
use fee_math.apply_discount;

pub design SettlementVault {
    state pending: Int = 5000;
    state settled: Int = 0;

    on Settle(amt: Int) when pending >= amt {
        pending = pending -? amt;
        settled = settled +? amt;
    }

    spec conserves pending + settled;
}

pub fn main() -> Int {
    let std_order = SettlementOrder {
        amount: 200,
        tier: FeeTier.Standard,
    };
    let exp_order = SettlementOrder {
        amount: 100,
        tier: FeeTier.Express,
    };
    let inst_order = SettlementOrder {
        amount: 400,
        tier: FeeTier.Institutional,
    };

    let c1 = compute_total_charge(std_order);
    let c2 = compute_total_charge(exp_order);
    let c3 = compute_total_charge(inst_order) |> apply_discount;

    var bonus: Int = 0;
    for i in 0..4 {
        bonus = bonus +? i;
    }

    c1 +? c2 +? c3 +? bonus
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/fee_math.gift".to_string(),
                content: r#"
module fee_math;

use core_types.SettlementOrder;
use core_types.FeeTier;

fn tier_multiplier(tier: FeeTier) -> Int {
    match tier {
        FeeTier.Standard => 3,
        FeeTier.Express => 5,
        FeeTier.Institutional => 2,
    }
}

pub fn compute_total_charge(order: SettlementOrder) -> Int {
    let mult = tier_multiplier(order.tier);
    let fee = order.amount *? mult;
    order.amount +? fee
}

pub fn apply_discount(total: Int) -> Int {
    if total > 500 {
        total -? 50
    } else {
        total
    }
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/core_types.gift".to_string(),
                content: r#"
module core_types;

pub type FeeTier = Standard | Express | Institutional;

pub type SettlementOrder = {
    amount: Int,
    tier: FeeTier,
};
"#
                .to_string(),
            },
        ]
    }

    #[test]
    fn three_module_workspace_compiles_in_topo_order_and_emits_rust0() {
        let files = sample_three_module_workspace();
        let output = compile_workspace_spine("settlement_ws_crate", &files)
            .expect("3-module workspace must compile cleanly through all 6 stages");

        assert_eq!(
            output.topo_order,
            vec![
                "core_types".to_string(),
                "fee_math".to_string(),
                "settlement_app".to_string(),
            ]
        );

        assert_eq!(output.check_report.module_count, 3);
        assert_eq!(output.check_report.wall2_designs_verified, 1);
        assert_eq!(
            output.check_report.stages_passed,
            vec![
                STAGE_1_2.to_string(),
                STAGE_3.to_string(),
                STAGE_4.to_string(),
                STAGE_5.to_string(),
                STAGE_6_RUST0.to_string(),
            ]
        );

        assert_eq!(output.merged_program.records.len(), 1);
        assert_eq!(output.merged_program.records[0].name, "SettlementOrder");
        assert_eq!(output.merged_program.enums.len(), 1);
        assert_eq!(output.merged_program.enums[0].name, "FeeTier");
        assert_eq!(output.merged_program.designs.len(), 1);
        assert_eq!(output.merged_program.designs[0].name, "SettlementVault");
        assert_eq!(output.merged_program.functions.len(), 4);

        assert!(output
            .rust_artifact
            .lib_rs
            .starts_with("#![forbid(unsafe_code)]"));
        assert!(output.rust_artifact.lib_rs.contains("pub struct SettlementOrder"));
        assert!(output.rust_artifact.lib_rs.contains("pub enum FeeTier"));
        assert!(output.rust_artifact.lib_rs.contains("pub fn compute_total_charge"));
        assert!(output.rust_artifact.lib_rs.contains("pub fn main"));
        assert!(output.rust_artifact.cargo_toml.contains("edition = \"2024\""));
        assert!(output.rust_artifact.hot_path_zero_alloc);
    }

    #[test]
    fn cyclic_module_dependency_rejected_with_cycle_witness() {
        let cyclic_files = vec![
            SourceFile {
                path: "src/ring_a.gift".to_string(),
                content: "module ring_a; use ring_b.fb; pub fn fa() -> Int { fb() }".to_string(),
            },
            SourceFile {
                path: "src/ring_b.gift".to_string(),
                content: "module ring_b; use ring_c.fc; pub fn fb() -> Int { fc() }".to_string(),
            },
            SourceFile {
                path: "src/ring_c.gift".to_string(),
                content: "module ring_c; use ring_a.fa; pub fn fc() -> Int { fa() }".to_string(),
            },
        ];

        let compile_errs = compile_workspace_spine("cyclic_ws", &cyclic_files)
            .expect_err("cyclic workspace must be rejected at Stage 1-2");
        let cycle_diag = compile_errs
            .iter()
            .find(|d| d.code == ERR_PKG_CYCLE)
            .expect("expected E-PKG-CYCLE diagnostic");
        assert_eq!(cycle_diag.stage, STAGE_1_2);
        let witness = cycle_diag
            .witness
            .as_deref()
            .expect("E-PKG-CYCLE must include cycle path witness");
        assert!(
            witness.contains("ring_a") && witness.contains("ring_b") && witness.contains("ring_c"),
            "cycle witness should list all participating modules, got: {witness}"
        );

        let vm_errs = run_workspace_on_vm(&cyclic_files, "fa")
            .expect_err("cyclic workspace must also be rejected before VM execution");
        assert!(vm_errs.iter().any(|d| d.code == ERR_PKG_CYCLE));
    }

    #[test]
    fn private_symbol_access_across_modules_rejected() {
        let files = vec![
            SourceFile {
                path: "src/vault_secret.gift".to_string(),
                content: r#"
module vault_secret;

pub fn public_rate(x: Int) -> Int {
    x +? 1
}

fn secret_multiplier(x: Int) -> Int {
    x *? 99
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/app_client.gift".to_string(),
                content: r#"
module app_client;

use vault_secret.secret_multiplier;

pub fn main() -> Int {
    secret_multiplier(10)
}
"#
                .to_string(),
            },
        ];

        let compile_errs = compile_workspace_spine("private_violation_ws", &files)
            .expect_err("importing a private function across modules must be rejected");
        let priv_diag = compile_errs
            .iter()
            .find(|d| d.code == ERR_PKG_PRIVATE_ACCESS)
            .expect("expected E-PKG-PRIVATE-ACCESS diagnostic");
        assert_eq!(priv_diag.stage, STAGE_1_2);
        assert!(
            priv_diag.witness.is_some(),
            "E-PKG-PRIVATE-ACCESS must include counterexample witness"
        );
        assert!(
            priv_diag.fix_hint.contains("`pub`"),
            "fix_hint should guide visibility promotion, got: {}",
            priv_diag.fix_hint
        );

        let vm_errs = run_workspace_on_vm(&files, "main")
            .expect_err("VM path must enforce the same cross-module visibility rejection");
        assert!(vm_errs.iter().any(|d| d.code == ERR_PKG_PRIVATE_ACCESS));
    }

    #[test]
    fn multi_module_vm_and_rust0_bit_exact_parity() {
        let files = sample_three_module_workspace();

        // Expected arithmetic:
        //   c1 = 200 + (200 * 3) = 800
        //   c2 = 100 + (100 * 5) = 600
        //   c3 = apply_discount(400 + (400 * 2)) = apply_discount(1200) = 1150
        //   bonus = 0 + 1 + 2 + 3 = 6
        //   total = 800 + 600 + 1150 + 6 = 2556
        let expected: i128 = 2556;

        let vm_run = run_workspace_on_vm(&files, "main")
            .expect("3-module workspace must execute cleanly on gift-vm");
        assert_eq!(vm_run.entry_fn, "main");
        assert_eq!(vm_run.value, VmVal::Int(expected));
        assert!(vm_run.fuel_used > 0);
        assert!(vm_run.fuel_used <= vm_run.wcf_upper);

        let compiled = compile_workspace_spine("settlement_parity_ws", &files)
            .expect("3-module workspace must emit clean Rust-0 crate");

        // When `rustc` is available on the host, compile the emitted Rust-0 library
        // with `--edition 2024 -C opt-level=3 -D warnings` and verify bit-exact parity
        // with `gift-vm`.
        if std::process::Command::new("rustc")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "gift_ws_parity_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).expect("create temp parity dir");

            let lib_path = tmp_dir.join("lib.rs");
            let rlib_path = tmp_dir.join("libsettlement_parity_ws.rlib");
            let driver_path = tmp_dir.join("driver.rs");
            let bin_path = tmp_dir.join("driver_bin");

            std::fs::write(&lib_path, &compiled.rust_artifact.lib_rs)
                .expect("write emitted lib.rs");
            std::fs::write(
                &driver_path,
                "fn main() { println!(\"{}\", settlement_parity_ws::main()); }\n",
            )
            .expect("write parity driver");

            let lib_compile = std::process::Command::new("rustc")
                .args([
                    "--edition",
                    "2024",
                    "--crate-type",
                    "lib",
                    "--crate-name",
                    "settlement_parity_ws",
                    "-C",
                    "opt-level=3",
                    "-D",
                    "warnings",
                ])
                .arg(&lib_path)
                .arg("-o")
                .arg(&rlib_path)
                .output()
                .expect("invoke rustc for emitted Rust-0 lib");

            let driver_compile = std::process::Command::new("rustc")
                .args(["--edition", "2024", "-C", "opt-level=3", "-D", "warnings"])
                .arg("--extern")
                .arg(format!("settlement_parity_ws={}", rlib_path.display()))
                .arg(&driver_path)
                .arg("-o")
                .arg(&bin_path)
                .output()
                .expect("invoke rustc for parity driver");

            let run_out = if lib_compile.status.success() && driver_compile.status.success() {
                Some(
                    std::process::Command::new(&bin_path)
                        .output()
                        .expect("execute compiled Rust-0 parity binary"),
                )
            } else {
                None
            };

            let _ = std::fs::remove_dir_all(&tmp_dir);

            assert!(
                lib_compile.status.success(),
                "emitted Rust-0 lib failed rustc -D warnings:\n{}",
                String::from_utf8_lossy(&lib_compile.stderr)
            );
            assert!(
                driver_compile.status.success(),
                "parity driver failed rustc:\n{}",
                String::from_utf8_lossy(&driver_compile.stderr)
            );
            let run_out = run_out.expect("parity binary output");
            assert!(
                run_out.status.success(),
                "parity binary exited non-zero: {}",
                String::from_utf8_lossy(&run_out.stderr)
            );
            let stdout = String::from_utf8_lossy(&run_out.stdout).trim().to_string();
            let rust0_val: i128 = stdout
                .parse()
                .expect("Rust-0 driver stdout must parse as i128");
            assert_eq!(
                VmVal::Int(rust0_val),
                vm_run.value,
                "Rust-0 native execution and gift-vm must be bit-exact"
            );
        }
    }

    #[test]
    fn cross_module_symbol_collision_rejected_deterministically() {
        let colliding_files = vec![
            SourceFile {
                path: "src/mod_a.gift".to_string(),
                content: "module mod_a; pub fn calc(x: Int) -> Int { x +? 1 }".to_string(),
            },
            SourceFile {
                path: "src/mod_b.gift".to_string(),
                content: "module mod_b; pub fn calc(x: Int) -> Int { x +? 2 }".to_string(),
            },
        ];

        let errs = compile_workspace_spine("collision_ws", &colliding_files)
            .expect_err("colliding top-level functions across modules must fail merge");
        assert!(
            errs.iter().any(|d| d.code == ERR_PKG_SYMBOL_COLLISION),
            "expected {ERR_PKG_SYMBOL_COLLISION}, got: {errs:?}"
        );
    }

    #[test]
    fn three_module_workspace_design_passes_wall2_5000_dst_and_vm() {
        // Deliberately pass files out of topological order to prove deterministic DAG sorting.
        let files = vec![
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module app;

use types.SettlementMode;
use types.ClearingTicket;
use vault.ClearingVault;
use vault.clearing_fee;

pub fn main() -> Int {
    let t1 = ClearingTicket {
        principal: 150,
        mode: SettlementMode.Instant,
    };
    let t2 = ClearingTicket {
        principal: 250,
        mode: SettlementMode.Deferred,
    };
    let f1 = clearing_fee(t1);
    let f2 = clearing_fee(t2);
    f1 +? f2
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/vault.gift".to_string(),
                content: r#"
module vault;

use types.SettlementMode;
use types.ClearingTicket;

pub design ClearingVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Release(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec conserves buyer + escrow + seller;
}

pub fn clearing_fee(ticket: ClearingTicket) -> Int {
    let rate = match ticket.mode {
        SettlementMode.Instant => 4,
        SettlementMode.Deferred => 2,
    };
    ticket.principal *? rate
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/types.gift".to_string(),
                content: r#"
module types;

pub type SettlementMode = Instant | Deferred;

pub type ClearingTicket = {
    principal: Int,
    mode: SettlementMode,
};
"#
                .to_string(),
            },
        ];

        let compiled = compile_workspace_spine("clearing_ws_crate", &files)
            .expect("3-module clearing workspace must compile through all 6 stages");
        assert_eq!(compiled.merged_program.designs.len(), 1);
        assert_eq!(compiled.merged_program.designs[0].name, "ClearingVault");
        assert!(
            compiled.rust_artifact.lib_rs.contains("step_in_place"),
            "emitted Rust-0 workspace crate must contain `step_in_place` engine"
        );

        let report =
            verify_and_simulate_workspace_designs("clearing_ws_crate", &files, 100, 50, Some("main"))
                .expect("3-module workspace with 3-party ClearingVault must pass Wall 2, 5,000 DST steps, and gift-vm");

        assert_eq!(
            report.topo_order,
            vec![
                "types".to_string(),
                "vault".to_string(),
                "app".to_string(),
            ]
        );
        assert_eq!(report.wall2_designs_verified, 1);
        assert_eq!(report.designs_simulated, 1);
        assert_eq!(report.seeds_per_design, 100);
        assert_eq!(report.total_transitions_executed, 5_000);
        assert!(report.all_invariants_held);
        // Expected arithmetic: (150 * 4) + (250 * 2) = 600 + 500 = 1100.
        assert_eq!(report.vm_entry_result, Some(VmVal::Int(1100)));
    }

    #[test]
    fn multi_module_leaking_design_rejected_statically_with_wall2_before_dst() {
        let files = vec![
            SourceFile {
                path: "src/types.gift".to_string(),
                content: r#"
module types;

pub type LedgerTag = {
    id: Int,
};
"#
                .to_string(),
            },
            SourceFile {
                path: "src/vault.gift".to_string(),
                content: r#"
module vault;

use types.LedgerTag;

pub design LeakingVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt +? 1;
    }

    spec conserves buyer + escrow;
}

pub fn tag_id(t: LedgerTag) -> Int {
    t.id
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module app;

use types.LedgerTag;
use vault.LeakingVault;
use vault.tag_id;

pub fn main() -> Int {
    tag_id(LedgerTag { id: 7 })
}
"#
                .to_string(),
            },
        ];

        let errs =
            verify_and_simulate_workspace_designs("leaking_ws_crate", &files, 100, 50, Some("main"))
                .expect_err("leaking design in vault.gift must be rejected statically before DST starts");

        assert!(
            errs.iter().any(|d| d.code == "E-VER-WALL2-REJECTED"),
            "expected E-VER-WALL2-REJECTED diagnostic, got: {errs:?}"
        );
    }

    #[test]
    fn duplicate_design_across_modules_rejected_with_proof_grade_diagnostic() {
        let files = vec![
            SourceFile {
                path: "src/vault_a.gift".to_string(),
                content: r#"
module vault_a;

pub design Vault {
    state a: Int = 100;
    state b: Int = 0;

    on Move(amt: Int) when a >= amt {
        a = a -? amt;
        b = b +? amt;
    }

    spec conserves a + b;
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/vault_b.gift".to_string(),
                content: r#"
module vault_b;

pub design Vault {
    state x: Int = 200;
    state y: Int = 0;

    on Shift(amt: Int) when x >= amt {
        x = x -? amt;
        y = y +? amt;
    }

    spec conserves x + y;
}
"#
                .to_string(),
            },
        ];

        let compile_errs = compile_workspace_spine("dup_design_ws", &files)
            .expect_err("duplicate design Vault across two modules must be rejected");
        let dup_diag = compile_errs
            .iter()
            .find(|d| d.code == ERR_MOD_DUPLICATE_DESIGN)
            .expect("expected E-MOD-DUPLICATE-DESIGN diagnostic");
        assert_eq!(dup_diag.stage, STAGE_1_2);
        assert!(!dup_diag.derivation.is_empty());
        assert!(!dup_diag.fix_hint.is_empty());
        let witness = dup_diag
            .witness
            .as_deref()
            .expect("E-MOD-DUPLICATE-DESIGN must include a counterexample witness");
        assert!(
            witness.contains("Vault") && witness.contains("vault_a") && witness.contains("vault_b"),
            "witness must identify duplicate design and both modules, got: {witness}"
        );

        let dst_errs =
            verify_and_simulate_workspace_designs("dup_design_ws", &files, 20, 25, None)
                .expect_err("verify_and_simulate_workspace_designs must reject duplicate designs");
        assert!(dst_errs.iter().any(|d| d.code == ERR_MOD_DUPLICATE_DESIGN));
    }

    #[test]
    fn workspace_without_designs_succeeds_with_zero_dst_and_optional_vm_entry() {
        let files = vec![
            SourceFile {
                path: "src/math_lib.gift".to_string(),
                content: r#"
module math_lib;

pub fn add_two(x: Int) -> Int {
    x +? 2
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/entry.gift".to_string(),
                content: r#"
module entry;

use math_lib.add_two;

pub fn main() -> Int {
    add_two(40)
}
"#
                .to_string(),
            },
        ];

        let with_vm =
            verify_and_simulate_workspace_designs("pure_ws", &files, 25, 20, Some("main"))
                .expect("pure workspace without designs must succeed");
        assert_eq!(with_vm.topo_order, vec!["math_lib".to_string(), "entry".to_string()]);
        assert_eq!(with_vm.wall2_designs_verified, 0);
        assert_eq!(with_vm.designs_simulated, 0);
        assert_eq!(with_vm.seeds_per_design, 25);
        assert_eq!(with_vm.total_transitions_executed, 0);
        assert!(with_vm.all_invariants_held);
        assert_eq!(with_vm.vm_entry_result, Some(VmVal::Int(42)));

        let without_vm =
            verify_and_simulate_workspace_designs("pure_ws", &files, 25, 20, None)
                .expect("pure workspace without entry_fn must succeed");
        assert_eq!(without_vm.vm_entry_result, None);
        assert!(without_vm.all_invariants_held);
    }

    #[test]
    fn cross_module_generic_records_and_functions_compile_and_execute_on_vm() {
        let files = vec![
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module app;

use generics;

pub fn main() -> Int {
    let p_ib = Pair<Int, Bool> { first: 42, second: true };
    let p_ii = Pair<Int, Int> { first: 15, second: 27 };
    let a = pick_first<Int, Bool>(p_ib);
    let b = pick_first<Int, Int>(p_ii);
    let c = id(42);
    let flag = id(true);
    if flag {
        a +? b +? c
    } else {
        0
    }
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/generics.gift".to_string(),
                content: r#"
module generics;

pub type Pair<A, B> = { first: A, second: B };

pub fn pick_first<A, B>(p: Pair<A, B>) -> A {
    p.first
}

pub fn id<T>(x: T) -> T {
    x
}
"#
                .to_string(),
            },
        ];

        let compiled = compile_cross_module_generic_workspace("cross_mod_gen_ws", &files)
            .expect("cross-module generic records and functions must compile cleanly");

        assert_eq!(
            compiled.topo_order,
            vec!["generics".to_string(), "app".to_string()]
        );

        let rec_names: BTreeSet<&str> = compiled
            .merged_program
            .records
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert!(rec_names.contains("PairMonoIntBool"));
        assert!(rec_names.contains("PairMonoIntInt"));
        assert!(
            !rec_names.contains("Pair"),
            "unused default fallback record `Pair` should be pruned, got: {rec_names:?}"
        );
        assert_eq!(
            compiled.merged_program.records.len(),
            rec_names.len(),
            "merged records must have zero duplicate names"
        );

        let fn_names: BTreeSet<&str> = compiled
            .merged_program
            .functions
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert!(fn_names.contains("pick_first_mono_int_bool"));
        assert!(fn_names.contains("pick_first_mono_int_int"));
        assert!(fn_names.contains("id_mono_int"));
        assert!(fn_names.contains("id_mono_bool"));
        assert!(fn_names.contains("main"));
        assert!(
            !fn_names.contains("pick_first") && !fn_names.contains("id"),
            "uncalled default fallback generic functions should be pruned, got: {fn_names:?}"
        );
        assert_eq!(
            compiled.merged_program.functions.len(),
            fn_names.len(),
            "merged functions must have zero duplicate names"
        );

        assert!(compiled
            .rust_artifact
            .lib_rs
            .contains("pub struct PairMonoIntBool"));
        assert!(compiled
            .rust_artifact
            .lib_rs
            .contains("pub struct PairMonoIntInt"));
        assert!(compiled
            .rust_artifact
            .lib_rs
            .contains("pub fn id_mono_int"));
        assert!(compiled
            .rust_artifact
            .lib_rs
            .contains("pub fn id_mono_bool"));

        let vm_run = run_workspace_on_vm(&files, "main")
            .expect("cross-module generic workspace must execute cleanly on gift-vm");
        // Expected: 42 + 15 + 42 = 99
        assert_eq!(vm_run.value, VmVal::Int(99));
    }

    #[test]
    fn cross_module_generic_explicit_inferred_and_diamond_dedup_on_vm() {
        let files = vec![
            SourceFile {
                path: "src/lib_generics.gift".to_string(),
                content: r#"
module lib_generics;

pub type Pair<A, B> = { first: A, second: B };

pub fn pick_left<A, B>(a: A, _b: B) -> A {
    a
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/mod_b.gift".to_string(),
                content: r#"
module mod_b;

use lib_generics.Pair;
use lib_generics.pick_left;

pub fn from_b() -> Int {
    let p = Pair<Int, Bool> { first: 10, second: true };
    let v = pick_left<Int, Bool>(p.first, p.second);
    v +? 5
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/mod_c.gift".to_string(),
                content: r#"
module mod_c;

use lib_generics;

pub fn from_c() -> Int {
    let p = Pair<Int, Bool> { first: 20, second: false };
    pick_left(p.first, p.second)
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module app;

use mod_b.from_b;
use mod_c.from_c;

pub fn main() -> Int {
    from_b() +? from_c()
}
"#
                .to_string(),
            },
        ];

        // Verify standalone pre-linker helper injects generic templates into both mod_b and mod_c.
        let propagated = propagate_cross_module_generics(&files);
        let prop_b = propagated
            .iter()
            .find(|f| f.path == "src/mod_b.gift")
            .expect("mod_b present");
        let prop_c = propagated
            .iter()
            .find(|f| f.path == "src/mod_c.gift")
            .expect("mod_c present");
        assert!(prop_b.content.contains("pub fn pick_left<A, B>"));
        assert!(prop_c.content.contains("pub type Pair<A, B>"));

        // Both mod_b and mod_c instantiate Pair<Int, Bool> and pick_left<Int, Bool>;
        // workspace merge must deduplicate both without ERR_PKG_SYMBOL_COLLISION.
        let compiled = compile_workspace_spine("diamond_gen_ws", &files)
            .expect("diamond cross-module generic workspace must compile with deduplication");

        assert_eq!(
            compiled
                .merged_program
                .records
                .iter()
                .filter(|r| r.name == "PairMonoIntBool")
                .count(),
            1
        );
        assert_eq!(
            compiled
                .merged_program
                .functions
                .iter()
                .filter(|f| f.name == "pick_left_mono_int_bool")
                .count(),
            1
        );
        assert!(
            !compiled
                .merged_program
                .functions
                .iter()
                .any(|f| f.name == "pick_left"),
            "uncalled default `pick_left` fallback must be pruned"
        );

        let vm_run = run_workspace_on_vm(&files, "main")
            .expect("diamond cross-module generic workspace must execute on gift-vm");
        // Expected: (10 + 5) + 20 = 35
        assert_eq!(vm_run.value, VmVal::Int(35));
    }

    #[test]
    fn cross_module_generic_workspace_vm_and_rust0_bit_exact_parity() {
        let files = vec![
            SourceFile {
                path: "src/generics.gift".to_string(),
                content: r#"
module generics;

pub type Pair<A, B> = { first: A, second: B };

pub fn pick_first<A, B>(p: Pair<A, B>) -> A {
    p.first
}

pub fn id<T>(x: T) -> T {
    x
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module app;

use generics;

pub fn main() -> Int {
    let p1 = Pair<Int, Bool> { first: 100, second: true };
    let p2 = Pair<Int, Int> { first: 23, second: 7 };
    let x = pick_first<Int, Bool>(p1);
    let y = pick_first<Int, Int>(p2);
    let z = id(19);
    if id(true) {
        x +? y +? z
    } else {
        0
    }
}
"#
                .to_string(),
            },
        ];

        let vm_run = run_workspace_on_vm(&files, "main")
            .expect("cross-module generic workspace must execute on gift-vm");
        // Expected: 100 + 23 + 19 = 142
        assert_eq!(vm_run.value, VmVal::Int(142));

        let compiled = compile_cross_module_generic_workspace("gen_parity_ws", &files)
            .expect("cross-module generic workspace must emit clean Rust-0 crate");

        if std::process::Command::new("rustc")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "gift_ws_gen_parity_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).expect("create temp generic parity dir");

            let lib_path = tmp_dir.join("lib.rs");
            let rlib_path = tmp_dir.join("libgen_parity_ws.rlib");
            let driver_path = tmp_dir.join("driver.rs");
            let bin_path = tmp_dir.join("driver_bin");

            std::fs::write(&lib_path, &compiled.rust_artifact.lib_rs)
                .expect("write emitted generic lib.rs");
            std::fs::write(
                &driver_path,
                r#"fn main() { println!("{}", gen_parity_ws::main()); }"#,
            )
            .expect("write generic parity driver");

            let lib_compile = std::process::Command::new("rustc")
                .args([
                    "--edition",
                    "2024",
                    "--crate-type",
                    "lib",
                    "--crate-name",
                    "gen_parity_ws",
                    "-C",
                    "opt-level=3",
                    "-D",
                    "warnings",
                ])
                .arg(&lib_path)
                .arg("-o")
                .arg(&rlib_path)
                .output()
                .expect("invoke rustc for emitted generic Rust-0 lib");

            let driver_compile = std::process::Command::new("rustc")
                .args(["--edition", "2024", "-C", "opt-level=3", "-D", "warnings"])
                .arg("--extern")
                .arg(format!("gen_parity_ws={}", rlib_path.display()))
                .arg(&driver_path)
                .arg("-o")
                .arg(&bin_path)
                .output()
                .expect("invoke rustc for generic parity driver");

            let run_out = if lib_compile.status.success() && driver_compile.status.success() {
                Some(
                    std::process::Command::new(&bin_path)
                        .output()
                        .expect("execute compiled generic Rust-0 parity binary"),
                )
            } else {
                None
            };

            let _ = std::fs::remove_dir_all(&tmp_dir);

            assert!(
                lib_compile.status.success(),
                "emitted generic Rust-0 lib failed rustc -D warnings:
{}",
                String::from_utf8_lossy(&lib_compile.stderr)
            );
            assert!(
                driver_compile.status.success(),
                "generic parity driver failed rustc:
{}",
                String::from_utf8_lossy(&driver_compile.stderr)
            );
            let run_out = run_out.expect("generic parity binary output");
            assert!(
                run_out.status.success(),
                "generic parity binary exited non-zero: {}",
                String::from_utf8_lossy(&run_out.stderr)
            );
            let stdout = String::from_utf8_lossy(&run_out.stdout).trim().to_string();
            let rust0_val: i128 = stdout
                .parse()
                .expect("Rust-0 generic driver stdout must parse as i128");
            assert_eq!(
                VmVal::Int(rust0_val),
                vm_run.value,
                "cross-module generic Rust-0 native execution and gift-vm must be bit-exact"
            );
        }
    }

    #[test]
    fn private_generic_function_not_propagated_across_modules() {
        let files = vec![
            SourceFile {
                path: "src/secret_gen.gift".to_string(),
                content: r#"
module secret_gen;

pub fn public_id<T>(x: T) -> T {
    x
}

fn secret_id<T>(x: T) -> T {
    x
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/client.gift".to_string(),
                content: r#"
module client;

use secret_gen.secret_id;

pub fn main() -> Int {
    secret_id(7)
}
"#
                .to_string(),
            },
        ];

        let errs = compile_cross_module_generic_workspace("priv_gen_ws", &files)
            .expect_err("importing a private generic function must still be rejected");
        assert!(
            errs.iter().any(|d| d.code == ERR_PKG_PRIVATE_ACCESS),
            "expected {ERR_PKG_PRIVATE_ACCESS}, got: {errs:?}"
        );
    }
}
