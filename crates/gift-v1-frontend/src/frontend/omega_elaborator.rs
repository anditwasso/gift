#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! **DEPRECATED / 遗留前端退役公告（ADR-072 / ADR-073）**：
//! 本模块属于遗留前端实现，已被基于 **P-1 22 关键字零重载规范** 的规范前端
//! `frontend::p1_canonical`（及 `v27_unified_*` 管线）替代；保留全部既有 `pub`
//! 符号仅用于源码级向后兼容与平滑迁移。新代码请统一迁移至 `frontend::p1_canonical`。
//!
//! Gift Ω (Omega) 3-Primitive Parser & Total-Inference Elaborator.
//!
//! Elaborates high-level **Gift Ω** source code into **Canonical Gift v1.0 Core**
//! source that compiles directly through the 6-stage single spine:
//! - Stage 0-5: `crate::spine_driver::spine_check_source`
//! - Stage 6A:  `crate::spine_driver::spine_build_source`
//! - Stage 6B:  `crate::spine_driver::spine_run_source`
//! - DST:       `crate::spine_design_dst_verifier::verify_and_simulate_design_spine`
//!
//! Supported 3 Primitives (Dual-Mode: Brace-Explicit `{ ... }` + Optional Indentation `:`):
//! 1. **Unified Entity & Law** (`EntityName:` / `EntityName { ... }` designs with bare
//!    initializers, `always`/`never`/`keep` laws, causal transitions with compound `+=`/`-=`
//!    updates, pure record entities `Point: x: Int, y: Int` / `Point { x: Int, y: Int }`,
//!    and sum enums `Status = Pending | Settled | Reversed`).
//! 2. **Standalone Causal Rules** (`rule(params) = expr`, `rule(params) = { ... }`,
//!    `rule(params) { ... }`, or indented blocks with automatic type inference, chained
//!    inequality desugaring, Flow-SMT checked arithmetic `+`/`-`/`*`/`/`/`%` ->
//!    `+?`/`-?`/`*?`/`/?`/`%?`, `when`/`else when`/`else` conditionals, `match`
//!    expressions, `decide` design-decision holes, and zero `let`/`var`/`return`/`;`).
//! 3. **World Boundaries & Units** (`unit USD, EUR, kg`, `port Name:` / `port Name { ... }`,
//!    `bind Name:` / `bind Name { ... }`, and automatic `Port.op(...)` ->
//!    `perform Port.op(...)` elaboration with transitive `with Port` inference).
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap` / `BTreeSet` collections only (zero `HashMap`/`HashSet`)
//! - Zero external crate dependencies beyond `std` and `serde`

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::spine_driver::{SpineBuildOutput, UnifiedDiagnostic, spine_build_source, spine_run_source};
use crate::spine_stage6_vm::SpineVmRun;

// ============================================================================
// Public API
// ============================================================================

/// Canonical P-1 frontend module superseding this legacy frontend (`ADR-072`/`ADR-073`).
pub const LEGACY_FRONTEND_SUPERSEDED_BY: &str = "frontend::p1_canonical";

/// Structured record of an unresolved `decide` design-decision hole in Gift Ω.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmegaDecideHole {
    pub omega_line: usize,
    pub enclosing_symbol: String,
    pub detail: String,
}

/// Summary report emitted by [`elaborate_omega_to_core`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmegaElaborationReport {
    pub canonical_core_source: String,
    pub entities_elaborated: usize,
    pub rules_elaborated: usize,
    pub ports_elaborated: usize,
    pub chained_inequalities_desugared: usize,
    pub operators_auto_checked: usize,
    pub inferred_param_types: usize,
    pub units_declared: Vec<String>,
    pub field_intervals: Vec<(String, i128, i128)>,
    pub decide_holes: Vec<OmegaDecideHole>,
    pub line_map: Vec<(usize, usize)>,
}

impl OmegaElaborationReport {
    /// Maps a 1-based canonical core line number back to the original 1-based Gift Ω source line.
    pub fn map_core_line_to_omega(&self, core_line: usize) -> Option<usize> {
        if core_line == 0 || self.line_map.is_empty() {
            return None;
        }
        if let Ok(idx) = self.line_map.binary_search_by_key(&core_line, |&(c, _)| c) {
            return Some(self.line_map[idx].1);
        }
        let pos = self.line_map.partition_point(|&(c, _)| c < core_line);
        if pos > 0 {
            Some(self.line_map[pos - 1].1)
        } else {
            None
        }
    }

    /// Maps an original 1-based Gift Ω source line to all corresponding 1-based canonical core lines.
    pub fn map_omega_line_to_core(&self, omega_line: usize) -> Vec<usize> {
        self.line_map
            .iter()
            .filter_map(|&(core_l, omega_l)| (omega_l == omega_line).then_some(core_l))
            .collect()
    }
}

/// Elaborates a **Gift Ω** source program into **Canonical Gift v1.0 Core** source.
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn elaborate_omega_to_core(omega_source: &str) -> Result<OmegaElaborationReport, String> {
    let lines = preprocess_lines(omega_source);
    let mut items = parse_top_level(&lines)?;

    let mut ctx = ElaborationCtx::new();
    ctx.collect_declarations(&items)?;
    ctx.run_type_inference(&mut items);
    ctx.propagate_unbound_effects(&items);

    let canonical_core_source = ctx.emit_program(&items)?;

    Ok(OmegaElaborationReport {
        canonical_core_source,
        entities_elaborated: ctx.entities_elaborated,
        rules_elaborated: ctx.rules_elaborated,
        ports_elaborated: ctx.ports_elaborated,
        chained_inequalities_desugared: ctx.chained_inequalities_desugared,
        operators_auto_checked: ctx.operators_auto_checked,
        inferred_param_types: ctx.inferred_param_types,
        units_declared: ctx.units_declared,
        field_intervals: ctx.field_intervals,
        decide_holes: ctx.decide_holes,
        line_map: ctx.line_map,
    })
}

/// Elaborates **Gift Ω** source into Canonical Gift v1.0 Core, compiles it
/// through Stages 0–6A (`spine_build_source`), and executes `entry_rule` on
/// `gift-vm` (`spine_run_source`).
#[deprecated(note = "Legacy frontend superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn compile_and_run_omega(
    omega_source: &str,
    entry_rule: &str,
) -> Result<(OmegaElaborationReport, SpineBuildOutput, SpineVmRun), String> {
    let report = elaborate_omega_to_core(omega_source)?;
    let build_output = spine_build_source("omega_app", "main.omega.gift", &report.canonical_core_source)
        .map_err(|diags| format_diagnostics("Stage 1-6A spine build failed", &diags))?;
    let vm_run = spine_run_source("main.omega.gift", &report.canonical_core_source, entry_rule)
        .map_err(|diags| format_diagnostics("Stage 6B gift-vm run failed", &diags))?;
    Ok((report, build_output, vm_run))
}

fn format_diagnostics(prefix: &str, diags: &[UnifiedDiagnostic]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{prefix}:");
    for d in diags {
        out.push_str(&d.render_human());
    }
    out
}

// ============================================================================
// Internal AST & Types
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum OmegaTy {
    Unknown,
    Int,
    Bool,
    String,
    Named(String),
}

impl OmegaTy {
    fn from_name(name: &str) -> Self {
        match name.trim() {
            "Int" => Self::Int,
            "Bool" => Self::Bool,
            "String" | "Text" | "Str" => Self::String,
            other if !other.is_empty() => Self::Named(other.to_string()),
            _ => Self::Unknown,
        }
    }

    fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown)
    }

    fn to_core_str(&self) -> String {
        match self {
            Self::Unknown | Self::Int => "Int".to_string(),
            Self::Bool => "Bool".to_string(),
            Self::String => "String".to_string(),
            Self::Named(n) => n.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct OmegaParam {
    name: String,
    ty: OmegaTy,
    was_explicit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OmegaBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
    CheckedMod,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

impl OmegaBinOp {
    fn is_plain_arith(self) -> bool {
        matches!(self, Self::Add | Self::Sub | Self::Mul | Self::Div | Self::Mod)
    }

    fn is_arith(self) -> bool {
        matches!(
            self,
            Self::Add
                | Self::Sub
                | Self::Mul
                | Self::Div
                | Self::Mod
                | Self::CheckedAdd
                | Self::CheckedSub
                | Self::CheckedMul
                | Self::CheckedDiv
                | Self::CheckedMod
        )
    }

    fn is_ordered_cmp(self) -> bool {
        matches!(self, Self::Lt | Self::Le | Self::Gt | Self::Ge)
    }

    fn is_eq_cmp(self) -> bool {
        matches!(self, Self::Eq | Self::Ne)
    }

    fn is_logical(self) -> bool {
        matches!(self, Self::And | Self::Or)
    }

    fn to_core_str(self) -> &'static str {
        match self {
            Self::Add | Self::CheckedAdd => "+?",
            Self::Sub | Self::CheckedSub => "-?",
            Self::Mul | Self::CheckedMul => "*?",
            Self::Div | Self::CheckedDiv => "/?",
            Self::Mod | Self::CheckedMod => "%?",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::And => "&&",
            Self::Or => "||",
        }
    }

    fn precedence(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge => 3,
            Self::Add | Self::Sub | Self::CheckedAdd | Self::CheckedSub => 4,
            Self::Mul
            | Self::Div
            | Self::Mod
            | Self::CheckedMul
            | Self::CheckedDiv
            | Self::CheckedMod => 5,
        }
    }
}

#[derive(Debug, Clone)]
struct OmegaMatchArm {
    enum_name: Option<String>,
    variant: String,
    body: OmegaExpr,
    line_no: usize,
}

#[derive(Debug, Clone)]
enum OmegaExpr {
    IntLit(i128),
    BoolLit(bool),
    StrLit(String),
    Var(String),
    UnaryNeg(Box<OmegaExpr>),
    UnaryNot(Box<OmegaExpr>),
    BinOp {
        op: OmegaBinOp,
        lhs: Box<OmegaExpr>,
        rhs: Box<OmegaExpr>,
    },
    ChainedCmp {
        first: Box<OmegaExpr>,
        rest: Vec<(OmegaBinOp, OmegaExpr)>,
    },
    If {
        cond: Box<OmegaExpr>,
        then_expr: Box<OmegaExpr>,
        else_expr: Box<OmegaExpr>,
        line_no: usize,
    },
    Match {
        scrutinee: Box<OmegaExpr>,
        arms: Vec<OmegaMatchArm>,
        resolved_enum: Option<String>,
        line_no: usize,
    },
    Decide {
        line_no: usize,
        label: Option<String>,
        inferred_ty: OmegaTy,
    },
    Call {
        callee: String,
        args: Vec<OmegaExpr>,
    },
    QualCall {
        qualifier: String,
        method: String,
        args: Vec<OmegaExpr>,
    },
    QualName {
        qualifier: String,
        member: String,
    },
    RecordLit {
        name: String,
        fields: Vec<(String, OmegaExpr)>,
    },
    Block {
        stmts: Vec<(String, OmegaExpr, usize)>,
        tail: Box<OmegaExpr>,
        tail_line: usize,
    },
}

#[derive(Debug, Clone)]
struct OmegaField {
    name: String,
    ty: OmegaTy,
    init: Option<OmegaExpr>,
    line_no: usize,
}

#[derive(Debug, Clone)]
enum OmegaLaw {
    Always(OmegaExpr, usize),
    Never(OmegaExpr, usize),
    Keep(Vec<String>, usize),
}

#[derive(Debug, Clone)]
struct OmegaTransition {
    name: String,
    params: Vec<OmegaParam>,
    guard: Option<OmegaExpr>,
    updates: Vec<(String, OmegaExpr, usize)>,
    line_no: usize,
}

#[derive(Debug, Clone)]
struct OmegaEntity {
    name: String,
    fields: Vec<OmegaField>,
    laws: Vec<OmegaLaw>,
    transitions: Vec<OmegaTransition>,
    line_no: usize,
}

impl OmegaEntity {
    fn is_design(&self) -> bool {
        if !self.transitions.is_empty() || !self.laws.is_empty() {
            return true;
        }
        !self.fields.is_empty()
            && self.fields.iter().all(|f| {
                matches!(
                    f.init,
                    Some(OmegaExpr::IntLit(_)) | Some(OmegaExpr::Decide { .. })
                )
            })
    }
}

#[derive(Debug, Clone)]
struct OmegaEnum {
    name: String,
    variants: Vec<String>,
    line_no: usize,
}

#[derive(Debug, Clone)]
struct OmegaPortOp {
    name: String,
    params: Vec<OmegaParam>,
    ret_ty: OmegaTy,
    line_no: usize,
}

#[derive(Debug, Clone)]
struct OmegaPort {
    name: String,
    ops: Vec<OmegaPortOp>,
    line_no: usize,
}

#[derive(Debug, Clone)]
struct OmegaBindOp {
    name: String,
    params: Vec<OmegaParam>,
    ret_ty: OmegaTy,
    body: OmegaExpr,
    line_no: usize,
}

#[derive(Debug, Clone)]
struct OmegaBind {
    name: String,
    ops: Vec<OmegaBindOp>,
    line_no: usize,
}

#[derive(Debug, Clone)]
struct OmegaRule {
    name: String,
    params: Vec<OmegaParam>,
    ret_ty: OmegaTy,
    body: OmegaExpr,
    line_no: usize,
}

#[derive(Debug, Clone)]
enum TopItem {
    Module(String, usize),
    Use(String, usize),
    Units(Vec<String>, usize),
    Enum(OmegaEnum),
    Entity(OmegaEntity),
    Port(OmegaPort),
    Bind(OmegaBind),
    Rule(OmegaRule),
}

// ============================================================================
// Line Preprocessor (Dual-Mode: Brace-Explicit + Indentation-Aware)
// ============================================================================

#[derive(Debug, Clone)]
struct SourceLine {
    line_no: usize,
    indent: usize,
    text: String,
}

fn preprocess_lines(source: &str) -> Vec<SourceLine> {
    let mut out = Vec::new();
    for (idx, raw_line) in source.lines().enumerate() {
        let stripped = strip_line_comment(raw_line);
        let mut indent = 0usize;
        let mut content_start = 0usize;
        for (byte_i, ch) in stripped.char_indices() {
            match ch {
                ' ' => {
                    indent += 1;
                    content_start = byte_i + 1;
                }
                '\t' => {
                    indent += 2;
                    content_start = byte_i + 1;
                }
                _ => {
                    content_start = byte_i;
                    break;
                }
            }
        }
        let text = stripped[content_start..].trim_end().to_string();
        if !text.is_empty() {
            out.push(SourceLine {
                line_no: idx + 1,
                indent,
                text,
            });
        }
    }
    out
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'#' {
            return &line[..i];
        }
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Counts net `{` minus `}` outside string literals.
fn count_brace_delta(s: &str) -> isize {
    let bytes = s.as_bytes();
    let mut delta = 0isize;
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'{' => delta += 1,
            b'}' => delta -= 1,
            _ => {}
        }
        i += 1;
    }
    delta
}

/// Returns the byte index of the first top-level `{` (outside strings and parens).
fn find_first_lbrace(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut paren = 0usize;
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'{' if paren == 0 => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// Extracts a balanced `{ ... }` block starting on `lines[start_idx]`, returning:
/// `(prefix_before_lbrace, inner_lines, suffix_after_rbrace, next_line_idx)`.
/// Splits top-level `;` (at brace depth 1, outside parens/strings) into separate
/// `SourceLine` items while preserving exact original 1-based line numbers.
fn extract_brace_block_from_lines(
    lines: &[SourceLine],
    start_idx: usize,
) -> Result<(String, Vec<SourceLine>, String, usize), String> {
    let open_line = &lines[start_idx];
    let open_pos = find_first_lbrace(&open_line.text).ok_or_else(|| {
        format!(
            "line {}: expected `{{` to start brace block",
            open_line.line_no
        )
    })?;
    let prefix = open_line.text[..open_pos].to_string();

    let mut inner: Vec<SourceLine> = Vec::new();
    let mut brace_depth = 1usize;
    let mut paren_depth = 0usize;
    let mut in_str = false;

    let mut cur_buf = String::new();
    let mut cur_line_no = open_line.line_no;
    let mut cur_indent = 0usize;

    for (offset, src_line) in lines[start_idx..].iter().enumerate() {
        let slice = if offset == 0 {
            &src_line.text[open_pos + 1..]
        } else {
            cur_line_no = src_line.line_no;
            cur_indent = src_line.indent;
            &src_line.text
        };

        let bytes = slice.as_bytes();
        let mut idx = 0usize;
        while idx < bytes.len() {
            let b = bytes[idx];
            if in_str {
                if b == b'\\' && idx + 1 < bytes.len() {
                    cur_buf.push(b as char);
                    cur_buf.push(bytes[idx + 1] as char);
                    idx += 2;
                    continue;
                }
                if b == b'"' {
                    in_str = false;
                }
                let ch = slice[idx..].chars().next().unwrap_or('"');
                cur_buf.push(ch);
                idx += ch.len_utf8();
                continue;
            }

            if b == b'"' {
                in_str = true;
                cur_buf.push('"');
                idx += 1;
                continue;
            }
            if b == b'(' {
                paren_depth += 1;
                cur_buf.push('(');
                idx += 1;
                continue;
            }
            if b == b')' {
                paren_depth = paren_depth.saturating_sub(1);
                cur_buf.push(')');
                idx += 1;
                continue;
            }
            if b == b'{' {
                brace_depth += 1;
                cur_buf.push('{');
                idx += 1;
                continue;
            }
            if b == b'}' {
                brace_depth -= 1;
                if brace_depth == 0 {
                    let trimmed = cur_buf.trim();
                    if !trimmed.is_empty() {
                        inner.push(SourceLine {
                            line_no: cur_line_no,
                            indent: cur_indent,
                            text: trimmed.to_string(),
                        });
                    }
                    let suffix = slice[idx + 1..].trim().to_string();
                    return Ok((prefix, inner, suffix, start_idx + offset + 1));
                }
                cur_buf.push('}');
                idx += 1;
                continue;
            }
            if b == b';' && brace_depth == 1 && paren_depth == 0 {
                let trimmed = cur_buf.trim();
                if !trimmed.is_empty() {
                    inner.push(SourceLine {
                        line_no: cur_line_no,
                        indent: cur_indent,
                        text: trimmed.to_string(),
                    });
                }
                cur_buf.clear();
                idx += 1;
                continue;
            }

            let ch = slice[idx..].chars().next().unwrap_or(' ');
            cur_buf.push(ch);
            idx += ch.len_utf8();
        }

        // End of physical line: flush buffer as a SourceLine (preserves original line_no & indent).
        let trimmed = cur_buf.trim();
        if !trimmed.is_empty() {
            inner.push(SourceLine {
                line_no: cur_line_no,
                indent: cur_indent,
                text: trimmed.to_string(),
            });
        }
        cur_buf.clear();
    }

    Err(format!(
        "line {}: unclosed `{{` in brace block",
        open_line.line_no
    ))
}

fn line_starts_with_else(text: &str) -> bool {
    let t = text.trim_start();
    t == "else"
        || t.starts_with("else ")
        || t.starts_with("else:")
        || t.starts_with("else{")
        || t.starts_with("else\t")
}

// ============================================================================
// Top-Level Parser
// ============================================================================

fn parse_top_level(lines: &[SourceLine]) -> Result<Vec<TopItem>, String> {
    let mut items = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = &lines[i];
        let start_indent = line.indent;
        let has_brace = find_first_lbrace(&line.text).is_some();

        if start_indent != 0 && !has_brace {
            return Err(format!(
                "line {}: unexpected indentation at top level: `{}`",
                line.line_no, line.text
            ));
        }

        let start = i;
        let mut brace_depth = count_brace_delta(&line.text);
        let mut saw_brace = has_brace;
        i += 1;

        while i < lines.len() {
            if brace_depth > 0 {
                brace_depth += count_brace_delta(&lines[i].text);
                saw_brace = true;
                i += 1;
            } else if saw_brace && line_starts_with_else(&lines[i].text) {
                brace_depth += count_brace_delta(&lines[i].text);
                i += 1;
            } else if lines[i].indent > start_indent {
                let d = count_brace_delta(&lines[i].text);
                if d != 0 || find_first_lbrace(&lines[i].text).is_some() {
                    saw_brace = true;
                }
                brace_depth += d;
                i += 1;
            } else {
                break;
            }
        }

        if brace_depth != 0 {
            return Err(format!(
                "line {}: unclosed `{{` in top-level item",
                line.line_no
            ));
        }

        let item_slice = &lines[start..i];
        let children = &lines[start + 1..i];
        let text = line.text.trim();

        if let Some(rest) = strip_keyword(text, "module") {
            let clean = rest.trim_end_matches(';').trim().to_string();
            items.push(TopItem::Module(clean, line.line_no));
        } else if let Some(rest) = strip_keyword(text, "use") {
            let clean = rest.trim_end_matches(';').trim().to_string();
            items.push(TopItem::Use(clean, line.line_no));
        } else if let Some(rest) = strip_keyword(text, "unit") {
            let units = parse_unit_decl(rest, line.line_no)?;
            items.push(TopItem::Units(units, line.line_no));
        } else if let Some(rest) = strip_keyword(text, "port") {
            let port = parse_port_decl(rest, item_slice, children, line.line_no)?;
            items.push(TopItem::Port(port));
        } else if let Some(rest) = strip_keyword(text, "bind") {
            let bind = parse_bind_decl(rest, item_slice, children, line.line_no)?;
            items.push(TopItem::Bind(bind));
        } else if is_enum_header(text) {
            let en = parse_enum_decl(text, line.line_no)?;
            items.push(TopItem::Enum(en));
        } else if is_entity_header(text) {
            let entity = parse_entity_decl(text, item_slice, children, line.line_no)?;
            items.push(TopItem::Entity(entity));
        } else {
            let rule = parse_rule_decl(text, children, line.line_no)?;
            items.push(TopItem::Rule(rule));
        }
    }

    Ok(items)
}

fn strip_keyword<'a>(text: &'a str, kw: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(kw)?;
    let first = rest.chars().next()?;
    if first.is_whitespace() {
        Some(rest.trim())
    } else {
        None
    }
}

fn is_valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_reserved_omega_keyword(s: &str) -> bool {
    matches!(
        s,
        "always"
            | "keep"
            | "never"
            | "when"
            | "else"
            | "match"
            | "port"
            | "bind"
            | "unit"
            | "decide"
            | "true"
            | "false"
    )
}

fn starts_uppercase(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

fn is_enum_header(text: &str) -> bool {
    if let Some((lhs, rhs)) = split_top_level_once(text, '=') {
        let name = lhs.trim();
        let rhs_trim = rhs.trim();
        starts_uppercase(name) && is_valid_ident(name) && !rhs_trim.starts_with('=') && rhs_trim.contains('|')
    } else {
        false
    }
}

fn is_entity_header(text: &str) -> bool {
    if let Some((lhs, _)) = split_top_level_once(text, ':') {
        let name = lhs.trim();
        if starts_uppercase(name) && is_valid_ident(name) {
            return true;
        }
    }
    if let Some(brace_pos) = find_first_lbrace(text) {
        let name = text[..brace_pos].trim();
        if starts_uppercase(name) && is_valid_ident(name) {
            return true;
        }
    }
    false
}

fn parse_unit_decl(rest: &str, line_no: usize) -> Result<Vec<String>, String> {
    let cleaned = rest.trim().trim_end_matches(';').trim();
    if cleaned.is_empty() {
        return Err(format!(
            "line {line_no}: `unit` declaration requires at least one unit name"
        ));
    }
    let trimmed_trailing = cleaned.strip_suffix(',').unwrap_or(cleaned);
    let mut units = Vec::new();
    let mut seen = BTreeSet::new();
    for part in trimmed_trailing.split(',') {
        let u = part.trim();
        if u.is_empty() {
            return Err(format!(
                "line {line_no}: empty unit name in `unit` declaration"
            ));
        }
        if !is_valid_ident(u) {
            return Err(format!(
                "line {line_no}: invalid unit name `{u}` (expected ASCII identifier)"
            ));
        }
        if is_reserved_omega_keyword(u) {
            return Err(format!(
                "line {line_no}: unit name `{u}` conflicts with reserved Gift Omega keyword"
            ));
        }
        if !seen.insert(u.to_string()) {
            return Err(format!(
                "line {line_no}: duplicate unit name `{u}` in `unit` declaration"
            ));
        }
        units.push(u.to_string());
    }
    if units.is_empty() {
        return Err(format!(
            "line {line_no}: `unit` declaration requires at least one unit name"
        ));
    }
    Ok(units)
}

fn parse_enum_decl(text: &str, line_no: usize) -> Result<OmegaEnum, String> {
    let (lhs, rhs) = split_top_level_once(text, '=')
        .ok_or_else(|| format!("line {line_no}: expected `=` in enum declaration"))?;
    let name = lhs.trim();
    if !is_valid_ident(name) {
        return Err(format!("line {line_no}: invalid enum name `{name}`"));
    }
    let mut variants = Vec::new();
    for part in rhs.trim().trim_end_matches(';').split('|') {
        let v = part.trim();
        if !is_valid_ident(v) {
            return Err(format!("line {line_no}: invalid enum variant `{v}`"));
        }
        variants.push(v.to_string());
    }
    if variants.is_empty() {
        return Err(format!("line {line_no}: enum `{name}` requires at least one variant"));
    }
    Ok(OmegaEnum {
        name: name.to_string(),
        variants,
        line_no,
    })
}

fn parse_port_decl(
    rest: &str,
    item_slice: &[SourceLine],
    children: &[SourceLine],
    line_no: usize,
) -> Result<OmegaPort, String> {
    let (name_str, body_lines): (String, Vec<SourceLine>) = if find_first_lbrace(rest).is_some() {
        let (prefix, inner, suffix, _) = extract_brace_block_from_lines(item_slice, 0)?;
        if !suffix.is_empty() {
            return Err(format!(
                "line {line_no}: unexpected trailing tokens `{suffix}` after `port` block"
            ));
        }
        let after_kw = strip_keyword(prefix.trim(), "port")
            .unwrap_or(prefix.trim())
            .trim()
            .to_string();
        (after_kw, inner)
    } else {
        (
            rest.trim().trim_end_matches(':').trim().to_string(),
            children.to_vec(),
        )
    };

    if !is_valid_ident(&name_str) {
        return Err(format!("line {line_no}: invalid port name `{name_str}`"));
    }
    let mut ops = Vec::new();
    for child in &body_lines {
        let raw = child.text.trim().trim_end_matches(';').trim();
        if raw.is_empty() {
            continue;
        }
        let raw = strip_keyword(raw, "fn").unwrap_or(raw);
        let (op_name, params, ret_ty) = parse_sig_header(raw, child.line_no)?;
        ops.push(OmegaPortOp {
            name: op_name,
            params,
            ret_ty: if ret_ty.is_known() { ret_ty } else { OmegaTy::Int },
            line_no: child.line_no,
        });
    }
    Ok(OmegaPort {
        name: name_str,
        ops,
        line_no,
    })
}

fn parse_bind_decl(
    rest: &str,
    item_slice: &[SourceLine],
    children: &[SourceLine],
    line_no: usize,
) -> Result<OmegaBind, String> {
    let (name_str, body_lines, is_brace): (String, Vec<SourceLine>, bool) =
        if find_first_lbrace(rest).is_some() {
            let (prefix, inner, suffix, _) = extract_brace_block_from_lines(item_slice, 0)?;
            if !suffix.is_empty() {
                return Err(format!(
                    "line {line_no}: unexpected trailing tokens `{suffix}` after `bind` block"
                ));
            }
            let after_kw = strip_keyword(prefix.trim(), "bind")
                .unwrap_or(prefix.trim())
                .trim()
                .to_string();
            (after_kw, inner, true)
        } else {
            (
                rest.trim().trim_end_matches(':').trim().to_string(),
                children.to_vec(),
                false,
            )
        };

    if !is_valid_ident(&name_str) {
        return Err(format!("line {line_no}: invalid bind port name `{name_str}`"));
    }
    let mut ops = Vec::new();
    let mut i = 0usize;
    while i < body_lines.len() {
        let op_line = &body_lines[i];
        let base_indent = op_line.indent;
        let start = i;
        let mut brace_depth = count_brace_delta(&op_line.text);
        let mut saw_brace = find_first_lbrace(&op_line.text).is_some();
        i += 1;
        while i < body_lines.len() {
            if brace_depth > 0 {
                brace_depth += count_brace_delta(&body_lines[i].text);
                saw_brace = true;
                i += 1;
            } else if saw_brace && line_starts_with_else(&body_lines[i].text) {
                brace_depth += count_brace_delta(&body_lines[i].text);
                i += 1;
            } else if !is_brace && body_lines[i].indent > base_indent {
                brace_depth += count_brace_delta(&body_lines[i].text);
                i += 1;
            } else if is_brace
                && op_line.text.trim_end().ends_with(':')
                && body_lines[i].indent > base_indent
            {
                i += 1;
            } else {
                break;
            }
        }
        let op_body_lines = &body_lines[start + 1..i];
        let raw = op_line.text.trim();
        let raw = strip_keyword(raw, "fn").unwrap_or(raw);
        let (op_name, params, ret_ty, body) =
            parse_callable_def(raw, op_body_lines, op_line.line_no)?;
        ops.push(OmegaBindOp {
            name: op_name,
            params,
            ret_ty,
            body,
            line_no: op_line.line_no,
        });
    }
    Ok(OmegaBind {
        name: name_str,
        ops,
        line_no,
    })
}

fn has_top_level_assign_before_brace(text: &str) -> bool {
    let Some(brace_pos) = find_first_lbrace(text) else {
        return false;
    };
    split_top_level_assign(&text[..brace_pos]).is_some()
}

fn parse_entity_decl(
    header: &str,
    item_slice: &[SourceLine],
    children: &[SourceLine],
    line_no: usize,
) -> Result<OmegaEntity, String> {
    let mut fields = Vec::new();
    let mut laws = Vec::new();
    let mut transitions = Vec::new();

    let (name_str, body_lines, is_brace): (String, Vec<SourceLine>, bool) =
        if let Some(brace_pos) = find_first_lbrace(header) {
            let colon_before = split_top_level_once(&header[..brace_pos], ':').is_some();
            if !colon_before {
                let (prefix, inner, suffix, _) = extract_brace_block_from_lines(item_slice, 0)?;
                if !suffix.is_empty() {
                    return Err(format!(
                        "line {line_no}: unexpected trailing tokens `{suffix}` after entity block"
                    ));
                }
                (prefix.trim().to_string(), inner, true)
            } else {
                let (lhs, inline_rhs) = split_top_level_once(header, ':')
                    .ok_or_else(|| format!("line {line_no}: expected `:` in entity header"))?;
                if !inline_rhs.trim().is_empty() {
                    parse_entity_fields(inline_rhs.trim(), line_no, &mut fields)?;
                }
                (lhs.trim().to_string(), children.to_vec(), false)
            }
        } else {
            let (lhs, inline_rhs) = split_top_level_once(header, ':')
                .ok_or_else(|| format!("line {line_no}: expected `:` or `{{` in entity header"))?;
            if !inline_rhs.trim().is_empty() {
                parse_entity_fields(inline_rhs.trim(), line_no, &mut fields)?;
            }
            (lhs.trim().to_string(), children.to_vec(), false)
        };

    if !is_valid_ident(&name_str) {
        return Err(format!("line {line_no}: invalid entity name `{name_str}`"));
    }

    let mut i = 0usize;
    while i < body_lines.len() {
        let child = &body_lines[i];
        let base_indent = child.indent;
        let text = child.text.trim();
        if text.is_empty() {
            i += 1;
            continue;
        }

        if let Some(pred_str) = strip_keyword(text, "always") {
            let expr = parse_expr_str(pred_str.trim_end_matches(';').trim(), child.line_no)?;
            laws.push(OmegaLaw::Always(expr, child.line_no));
            i += 1;
        } else if let Some(pred_str) = strip_keyword(text, "never") {
            let expr = parse_expr_str(pred_str.trim_end_matches(';').trim(), child.line_no)?;
            laws.push(OmegaLaw::Never(expr, child.line_no));
            i += 1;
        } else if let Some(keep_str) = strip_keyword(text, "keep") {
            let kept = parse_keep_vars(keep_str, child.line_no)?;
            laws.push(OmegaLaw::Keep(kept, child.line_no));
            i += 1;
        } else if find_first_lbrace(text).is_some() && !has_top_level_assign_before_brace(text) {
            let (tr_head, tr_body, suffix, next_i) =
                extract_brace_block_from_lines(&body_lines, i)?;
            if !suffix.is_empty() {
                return Err(format!(
                    "line {}: unexpected trailing tokens `{suffix}` after transition block",
                    child.line_no
                ));
            }
            let tr = parse_entity_transition(tr_head.trim(), &tr_body, child.line_no)?;
            transitions.push(tr);
            i = next_i;
        } else if text.ends_with(':') {
            let start = i;
            i += 1;
            while i < body_lines.len() && body_lines[i].indent > base_indent {
                i += 1;
            }
            let tr_body = &body_lines[start + 1..i];
            let tr = parse_entity_transition(text, tr_body, child.line_no)?;
            transitions.push(tr);
        } else {
            let _ = is_brace;
            parse_entity_fields(text, child.line_no, &mut fields)?;
            i += 1;
        }
    }

    Ok(OmegaEntity {
        name: name_str,
        fields,
        laws,
        transitions,
        line_no,
    })
}

fn parse_entity_fields(
    line: &str,
    line_no: usize,
    out: &mut Vec<OmegaField>,
) -> Result<(), String> {
    for part in split_top_level_commas(line) {
        let entry = part.trim().trim_end_matches(';').trim();
        if entry.is_empty() {
            continue;
        }
        // Forms: `name: Type = init`, `name = init`, `name: Type`
        if let Some((lhs, rhs)) = split_top_level_assign(entry) {
            let init_expr = parse_expr_str(rhs.trim(), line_no)?;
            let inferred_init_ty = infer_literal_ty(&init_expr);
            let (fname, explicit_ty) = if let Some((n, t)) = split_top_level_once(lhs.trim(), ':') {
                (n.trim(), OmegaTy::from_name(t.trim()))
            } else {
                (lhs.trim(), inferred_init_ty)
            };
            if !is_valid_ident(fname) {
                return Err(format!("line {line_no}: invalid field name `{fname}`"));
            }
            out.push(OmegaField {
                name: fname.to_string(),
                ty: if explicit_ty.is_known() {
                    explicit_ty
                } else {
                    OmegaTy::Int
                },
                init: Some(init_expr),
                line_no,
            });
        } else if let Some((n, t)) = split_top_level_once(entry, ':') {
            let fname = n.trim();
            if !is_valid_ident(fname) {
                return Err(format!("line {line_no}: invalid field name `{fname}`"));
            }
            out.push(OmegaField {
                name: fname.to_string(),
                ty: OmegaTy::from_name(t.trim()),
                init: None,
                line_no,
            });
        } else {
            return Err(format!(
                "line {line_no}: expected field declaration `name = val` or `name: Type`, found `{entry}`"
            ));
        }
    }
    Ok(())
}

fn infer_literal_ty(expr: &OmegaExpr) -> OmegaTy {
    match expr {
        OmegaExpr::IntLit(_) | OmegaExpr::UnaryNeg(_) => OmegaTy::Int,
        OmegaExpr::BoolLit(_) | OmegaExpr::UnaryNot(_) => OmegaTy::Bool,
        OmegaExpr::StrLit(_) => OmegaTy::String,
        _ => OmegaTy::Unknown,
    }
}

fn parse_keep_vars(keep_str: &str, line_no: usize) -> Result<Vec<String>, String> {
    let mut vars = Vec::new();
    for part in keep_str.trim().trim_end_matches(';').split('+') {
        let v = part.trim();
        if !is_valid_ident(v) {
            return Err(format!("line {line_no}: invalid conserved field `{v}` in `keep` law"));
        }
        vars.push(v.to_string());
    }
    if vars.is_empty() {
        return Err(format!("line {line_no}: `keep` law requires at least one state field"));
    }
    Ok(vars)
}

fn parse_entity_transition(
    header: &str,
    body_lines: &[SourceLine],
    line_no: usize,
) -> Result<OmegaTransition, String> {
    let head = header.trim().trim_end_matches(':').trim();
    let (sig_part, guard) = if let Some((before_when, guard_str)) = split_top_level_keyword(head, "when") {
        let g = parse_expr_str(guard_str.trim(), line_no)?;
        (before_when.trim(), Some(g))
    } else {
        (head, None)
    };

    let (cmd_name, params) = if let Some(lparen) = sig_part.find('(') {
        let rparen = sig_part
            .rfind(')')
            .ok_or_else(|| format!("line {line_no}: missing `)` in transition `{sig_part}`"))?;
        let name = sig_part[..lparen].trim();
        let params_str = &sig_part[lparen + 1..rparen];
        (name, parse_param_list(params_str, line_no)?)
    } else {
        (sig_part, Vec::new())
    };

    if !is_valid_ident(cmd_name) {
        return Err(format!("line {line_no}: invalid transition name `{cmd_name}`"));
    }

    let mut updates = Vec::new();
    for line in body_lines {
        let stmt = line.text.trim().trim_end_matches(';').trim();
        if stmt.is_empty() {
            continue;
        }
        let (target, rhs_expr) = parse_transition_update(stmt, line.line_no)?;
        updates.push((target, rhs_expr, line.line_no));
    }

    Ok(OmegaTransition {
        name: cmd_name.to_string(),
        params,
        guard,
        updates,
        line_no,
    })
}

fn parse_transition_update(stmt: &str, line_no: usize) -> Result<(String, OmegaExpr), String> {
    let compound_ops: [(&str, OmegaBinOp); 5] = [
        ("+=", OmegaBinOp::Add),
        ("-=", OmegaBinOp::Sub),
        ("*=", OmegaBinOp::Mul),
        ("/=", OmegaBinOp::Div),
        ("%=", OmegaBinOp::Mod),
    ];

    for (sym, op) in compound_ops {
        if let Some((lhs, rhs)) = split_top_level_str(stmt, sym) {
            let target = lhs.trim();
            if !is_valid_ident(target) {
                return Err(format!("line {line_no}: invalid assignment target `{target}`"));
            }
            let rhs_expr = parse_expr_str(rhs.trim(), line_no)?;
            let combined = OmegaExpr::BinOp {
                op,
                lhs: Box::new(OmegaExpr::Var(target.to_string())),
                rhs: Box::new(rhs_expr),
            };
            return Ok((target.to_string(), combined));
        }
    }

    if let Some((lhs, rhs)) = split_top_level_assign(stmt) {
        let target = lhs.trim();
        if !is_valid_ident(target) {
            return Err(format!("line {line_no}: invalid assignment target `{target}`"));
        }
        let rhs_expr = parse_expr_str(rhs.trim(), line_no)?;
        return Ok((target.to_string(), rhs_expr));
    }

    Err(format!(
        "line {line_no}: expected state update `field = expr` or `field +=/-= expr`, found `{stmt}`"
    ))
}

fn parse_rule_decl(
    header: &str,
    children: &[SourceLine],
    line_no: usize,
) -> Result<OmegaRule, String> {
    let raw = strip_keyword(header, "fn").unwrap_or(header);
    let (name, params, ret_ty, body) = parse_callable_def(raw, children, line_no)?;
    Ok(OmegaRule {
        name,
        params,
        ret_ty,
        body,
        line_no,
    })
}

fn parse_sig_header(
    raw: &str,
    line_no: usize,
) -> Result<(String, Vec<OmegaParam>, OmegaTy), String> {
    let lparen = raw
        .find('(')
        .ok_or_else(|| format!("line {line_no}: expected `(` in signature `{raw}`"))?;
    let rparen = find_matching_paren(raw, lparen)
        .ok_or_else(|| format!("line {line_no}: unclosed `(` in signature `{raw}`"))?;
    let name = raw[..lparen].trim();
    if !is_valid_ident(name) {
        return Err(format!("line {line_no}: invalid callable name `{name}`"));
    }
    let params = parse_param_list(&raw[lparen + 1..rparen], line_no)?;
    let after = raw[rparen + 1..].trim();
    let ret_ty = if let Some(rest) = after.strip_prefix("->") {
        OmegaTy::from_name(rest.trim())
    } else {
        OmegaTy::Unknown
    };
    Ok((name.to_string(), params, ret_ty))
}

fn parse_callable_def(
    raw: &str,
    children: &[SourceLine],
    line_no: usize,
) -> Result<(String, Vec<OmegaParam>, OmegaTy, OmegaExpr), String> {
    let lparen = raw
        .find('(')
        .ok_or_else(|| format!("line {line_no}: expected `(` in rule `{raw}`"))?;
    let rparen = find_matching_paren(raw, lparen)
        .ok_or_else(|| format!("line {line_no}: unclosed `(` in rule `{raw}`"))?;
    let name = raw[..lparen].trim();
    if !is_valid_ident(name) {
        return Err(format!("line {line_no}: invalid rule name `{name}`"));
    }
    let params = parse_param_list(&raw[lparen + 1..rparen], line_no)?;
    let after = raw[rparen + 1..].trim();

    // Case 1: `= ...` or `-> Ret = ...`
    if let Some((sig_tail, rhs)) = split_top_level_assign(after) {
        let ret_ty = if let Some(r) = sig_tail.trim().strip_prefix("->") {
            OmegaTy::from_name(r.trim())
        } else {
            OmegaTy::Unknown
        };
        let rhs_trim = rhs.trim();
        let body = if rhs_trim.is_empty() {
            if children.is_empty() {
                return Err(format!("line {line_no}: rule `{name}` has an empty body"));
            }
            parse_block_lines(children, false)?
        } else if rhs_trim.starts_with('{') {
            let mut combined = Vec::with_capacity(1 + children.len());
            combined.push(SourceLine {
                line_no,
                indent: 0,
                text: rhs_trim.to_string(),
            });
            combined.extend_from_slice(children);
            let (_, inner, suffix, next_i) = extract_brace_block_from_lines(&combined, 0)?;
            if !suffix.is_empty() || next_i < combined.len() {
                return Err(format!(
                    "line {line_no}: unexpected trailing content after `{{ ... }}` body in rule `{name}`"
                ));
            }
            parse_block_lines(&inner, true)?
        } else if !children.is_empty() {
            let mut combined = Vec::with_capacity(1 + children.len());
            combined.push(SourceLine {
                line_no,
                indent: 0,
                text: rhs_trim.to_string(),
            });
            combined.extend_from_slice(children);
            let is_brace_expr = find_first_lbrace(rhs_trim).is_some();
            if is_brace_expr
                || strip_keyword(rhs_trim, "when").is_some()
                || strip_keyword(rhs_trim, "match").is_some()
            {
                parse_block_lines(&combined, is_brace_expr)?
            } else {
                return Err(format!(
                    "line {line_no}: rule `{name}` has both inline expression and indented block"
                ));
            }
        } else {
            parse_expr_str(rhs_trim, line_no)?
        };
        return Ok((name.to_string(), params, ret_ty, body));
    }

    // Case 2: Direct brace body `f(x) { ... }` or `f(x) -> Ret { ... }`
    if let Some(brace_pos) = find_first_lbrace(after) {
        let sig_tail = after[..brace_pos].trim();
        let ret_ty = if let Some(r) = sig_tail.strip_prefix("->") {
            OmegaTy::from_name(r.trim())
        } else if sig_tail.is_empty() {
            OmegaTy::Unknown
        } else {
            return Err(format!(
                "line {line_no}: unexpected tokens `{sig_tail}` before `{{` in rule `{name}`"
            ));
        };
        let mut combined = Vec::with_capacity(1 + children.len());
        combined.push(SourceLine {
            line_no,
            indent: 0,
            text: after[brace_pos..].to_string(),
        });
        combined.extend_from_slice(children);
        let (_, inner, suffix, next_i) = extract_brace_block_from_lines(&combined, 0)?;
        if !suffix.is_empty() || next_i < combined.len() {
            return Err(format!(
                "line {line_no}: unexpected trailing content after `{{ ... }}` body in rule `{name}`"
            ));
        }
        let body = parse_block_lines(&inner, true)?;
        return Ok((name.to_string(), params, ret_ty, body));
    }

    // Case 3: Colon indented body `f(x):` or `f(x) -> Ret:`
    if let Some(before_colon) = after.strip_suffix(':') {
        let ret_ty = if let Some(r) = before_colon.trim().strip_prefix("->") {
            OmegaTy::from_name(r.trim())
        } else {
            OmegaTy::Unknown
        };
        if children.is_empty() {
            return Err(format!("line {line_no}: rule `{name}` has an empty body"));
        }
        let body = parse_block_lines(children, false)?;
        return Ok((name.to_string(), params, ret_ty, body));
    }

    Err(format!(
        "line {line_no}: expected `=`, `:`, or `{{` after parameter list in `{raw}`"
    ))
}

fn parse_param_list(raw: &str, line_no: usize) -> Result<Vec<OmegaParam>, String> {
    let mut params = Vec::new();
    for part in split_top_level_commas(raw) {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((n, t)) = split_top_level_once(p, ':') {
            let name = n.trim();
            if !is_valid_ident(name) {
                return Err(format!("line {line_no}: invalid parameter name `{name}`"));
            }
            params.push(OmegaParam {
                name: name.to_string(),
                ty: OmegaTy::from_name(t.trim()),
                was_explicit: true,
            });
        } else {
            if !is_valid_ident(p) {
                return Err(format!("line {line_no}: invalid parameter name `{p}`"));
            }
            params.push(OmegaParam {
                name: p.to_string(),
                ty: OmegaTy::Unknown,
                was_explicit: false,
            });
        }
    }
    Ok(params)
}

fn parse_block_lines(lines: &[SourceLine], ignore_indent: bool) -> Result<OmegaExpr, String> {
    if lines.is_empty() {
        return Err("empty block".to_string());
    }
    let base_indent = lines[0].indent;
    let mut stmts: Vec<(String, OmegaExpr, usize)> = Vec::new();
    let mut tail: Option<(OmegaExpr, usize)> = None;
    let mut i = 0usize;

    while i < lines.len() {
        let line = &lines[i];
        if !ignore_indent && line.indent < base_indent {
            return Err(format!(
                "line {}: inconsistent indentation inside block",
                line.line_no
            ));
        }
        let text = line.text.trim();
        if text.is_empty() {
            i += 1;
            continue;
        }

        if strip_keyword(text, "when").is_some() {
            let (if_expr, next_i) = parse_when_chain(lines, i, base_indent, ignore_indent)?;
            tail = Some((if_expr, line.line_no));
            i = next_i;
            continue;
        }

        if strip_keyword(text, "match").is_some() {
            let (match_expr, next_i) = parse_match_block(lines, i, base_indent, ignore_indent)?;
            tail = Some((match_expr, line.line_no));
            i = next_i;
            continue;
        }

        // Check for local binding: `ident = expr` (no `let` keyword required, or optional `let`)
        let binding_candidate = strip_keyword(text, "let").unwrap_or(text);
        if let Some((lhs, rhs)) = split_top_level_assign(binding_candidate) {
            let var_name = lhs.trim();
            if is_valid_ident(var_name) && !matches!(var_name, "when" | "else" | "match" | "return")
            {
                let rhs_trim = rhs.trim();
                let rhs_expr = if rhs_trim.is_empty() {
                    let start = i;
                    i += 1;
                    while i < lines.len() && lines[i].indent > line.indent {
                        i += 1;
                    }
                    parse_block_lines(&lines[start + 1..i], false)?
                } else if count_brace_delta(rhs_trim) > 0
                    || ((strip_keyword(rhs_trim, "when").is_some()
                        || strip_keyword(rhs_trim, "match").is_some())
                        && rhs_trim.ends_with(':'))
                {
                    let mut sub = vec![SourceLine {
                        line_no: line.line_no,
                        indent: line.indent,
                        text: rhs_trim.to_string(),
                    }];
                    let mut bd = count_brace_delta(rhs_trim);
                    let mut saw_b = find_first_lbrace(rhs_trim).is_some();
                    i += 1;
                    while i < lines.len() {
                        if bd > 0 {
                            bd += count_brace_delta(&lines[i].text);
                            saw_b = true;
                            sub.push(lines[i].clone());
                            i += 1;
                        } else if saw_b && line_starts_with_else(&lines[i].text) {
                            bd += count_brace_delta(&lines[i].text);
                            sub.push(lines[i].clone());
                            i += 1;
                        } else if !saw_b && lines[i].indent > line.indent {
                            sub.push(lines[i].clone());
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    parse_block_lines(&sub, saw_b)?
                } else {
                    i += 1;
                    parse_expr_str(rhs_trim.trim_end_matches(';').trim(), line.line_no)?
                };
                stmts.push((var_name.to_string(), rhs_expr, line.line_no));
                continue;
            }
        }

        // Otherwise, tail expression (handle possible multi-line brace expression)
        let expr_str = strip_keyword(text, "return").unwrap_or(text);
        if expr_str.starts_with('{') {
            let (_, inner, suffix, next_i) = extract_brace_block_from_lines(lines, i)?;
            if !suffix.is_empty() {
                return Err(format!(
                    "line {}: unexpected trailing tokens `{suffix}` after brace block",
                    line.line_no
                ));
            }
            let expr = parse_block_lines(&inner, true)?;
            tail = Some((expr, line.line_no));
            i = next_i;
        } else {
            let expr = parse_expr_str(expr_str.trim_end_matches(';').trim(), line.line_no)?;
            tail = Some((expr, line.line_no));
            i += 1;
        }
    }

    let (final_tail, tail_line) = tail.ok_or_else(|| {
        format!(
            "line {}: block must end with a value expression",
            lines[lines.len() - 1].line_no
        )
    })?;

    if stmts.is_empty() {
        Ok(final_tail)
    } else {
        Ok(OmegaExpr::Block {
            stmts,
            tail: Box::new(final_tail),
            tail_line,
        })
    }
}

fn parse_when_chain(
    lines: &[SourceLine],
    start: usize,
    base_indent: usize,
    ignore_indent: bool,
) -> Result<(OmegaExpr, usize), String> {
    let mut branches: Vec<(OmegaExpr, OmegaExpr, usize)> = Vec::new();
    let mut else_branch: Option<OmegaExpr> = None;
    let mut i = start;
    let mut pending_tail: Option<(String, usize)> = None;

    loop {
        let (cur_text, cur_line_no, from_pending) = if let Some((pt, pl)) = pending_tail.take() {
            (pt, pl, true)
        } else {
            if i >= lines.len() {
                break;
            }
            if !ignore_indent && lines[i].indent != base_indent {
                break;
            }
            (lines[i].text.trim().to_string(), lines[i].line_no, false)
        };

        let text = cur_text.as_str();

        if let Some(after_when) = strip_keyword(text, "when") {
            let brace_pos = find_first_lbrace(after_when);
            let colon_pos = split_top_level_once(after_when, ':').map(|(l, _)| l.len());
            let use_brace = match (brace_pos, colon_pos) {
                (Some(bp), Some(cp)) => bp < cp,
                (Some(_), None) => true,
                _ => false,
            };

            if use_brace {
                let (prefix, body_lines, suffix, next_i) = if from_pending {
                    let mut tmp = vec![SourceLine {
                        line_no: cur_line_no,
                        indent: base_indent,
                        text: cur_text.clone(),
                    }];
                    tmp.extend_from_slice(&lines[i..]);
                    let (p, b, s, consumed) = extract_brace_block_from_lines(&tmp, 0)?;
                    (p, b, s, i + consumed - 1)
                } else {
                    extract_brace_block_from_lines(lines, i)?
                };
                let cond_str = strip_keyword(prefix.trim(), "when").unwrap_or(prefix.trim());
                let cond = parse_expr_str(cond_str.trim(), cur_line_no)?;
                let then_expr = parse_block_lines(&body_lines, true)?;
                branches.push((cond, then_expr, cur_line_no));
                i = next_i;
                if !suffix.is_empty() {
                    pending_tail = Some((suffix, cur_line_no));
                }
            } else {
                let (cond_str, inline_then) = split_top_level_once(after_when, ':').ok_or_else(
                    || format!("line {cur_line_no}: expected `:` or `{{` after `when` condition"),
                )?;
                let cond = parse_expr_str(cond_str.trim(), cur_line_no)?;
                let inline_trim = inline_then.trim();
                if !inline_trim.is_empty() && split_top_level_keyword(inline_trim, "else").is_some()
                {
                    let full_if = parse_expr_str(text, cur_line_no)?;
                    return Ok((full_if, if from_pending { i } else { i + 1 }));
                }
                let then_expr = if !inline_trim.is_empty() {
                    if !from_pending {
                        i += 1;
                    }
                    parse_expr_str(inline_trim, cur_line_no)?
                } else {
                    let body_start = if from_pending { i } else { i + 1 };
                    i = body_start;
                    while i < lines.len() && lines[i].indent > base_indent {
                        i += 1;
                    }
                    parse_block_lines(&lines[body_start..i], false)?
                };
                branches.push((cond, then_expr, cur_line_no));
            }
        } else if let Some(after_else) = strip_keyword(text, "else") {
            if let Some(after_when) = strip_keyword(after_else, "when") {
                let brace_pos = find_first_lbrace(after_when);
                let colon_pos = split_top_level_once(after_when, ':').map(|(l, _)| l.len());
                let use_brace = match (brace_pos, colon_pos) {
                    (Some(bp), Some(cp)) => bp < cp,
                    (Some(_), None) => true,
                    _ => false,
                };
                if use_brace {
                    let (prefix, body_lines, suffix, next_i) = if from_pending {
                        let mut tmp = vec![SourceLine {
                            line_no: cur_line_no,
                            indent: base_indent,
                            text: cur_text.clone(),
                        }];
                        tmp.extend_from_slice(&lines[i..]);
                        let (p, b, s, consumed) = extract_brace_block_from_lines(&tmp, 0)?;
                        (p, b, s, i + consumed - 1)
                    } else {
                        extract_brace_block_from_lines(lines, i)?
                    };
                    let after_e = strip_keyword(prefix.trim(), "else").unwrap_or(prefix.trim());
                    let cond_str = strip_keyword(after_e, "when").unwrap_or(after_e);
                    let cond = parse_expr_str(cond_str.trim(), cur_line_no)?;
                    let then_expr = parse_block_lines(&body_lines, true)?;
                    branches.push((cond, then_expr, cur_line_no));
                    i = next_i;
                    if !suffix.is_empty() {
                        pending_tail = Some((suffix, cur_line_no));
                    }
                } else {
                    let (cond_str, inline_then) = split_top_level_once(after_when, ':')
                        .ok_or_else(|| {
                            format!(
                                "line {cur_line_no}: expected `:` or `{{` after `else when` condition"
                            )
                        })?;
                    let cond = parse_expr_str(cond_str.trim(), cur_line_no)?;
                    let inline_trim = inline_then.trim();
                    let then_expr = if !inline_trim.is_empty() {
                        if !from_pending {
                            i += 1;
                        }
                        parse_expr_str(inline_trim, cur_line_no)?
                    } else {
                        let body_start = if from_pending { i } else { i + 1 };
                        i = body_start;
                        while i < lines.len() && lines[i].indent > base_indent {
                            i += 1;
                        }
                        parse_block_lines(&lines[body_start..i], false)?
                    };
                    branches.push((cond, then_expr, cur_line_no));
                }
            } else if after_else.starts_with('{') {
                let (_, body_lines, suffix, next_i) = if from_pending {
                    let mut tmp = vec![SourceLine {
                        line_no: cur_line_no,
                        indent: base_indent,
                        text: cur_text.clone(),
                    }];
                    tmp.extend_from_slice(&lines[i..]);
                    let (p, b, s, consumed) = extract_brace_block_from_lines(&tmp, 0)?;
                    (p, b, s, i + consumed - 1)
                } else {
                    extract_brace_block_from_lines(lines, i)?
                };
                if !suffix.is_empty() {
                    return Err(format!(
                        "line {cur_line_no}: unexpected trailing tokens `{suffix}` after `else` block"
                    ));
                }
                else_branch = Some(parse_block_lines(&body_lines, true)?);
                i = next_i;
                break;
            } else {
                let after_colon = after_else.strip_prefix(':').ok_or_else(|| {
                    format!("line {cur_line_no}: expected `:` or `{{` after `else`")
                })?;
                let inline_trim = after_colon.trim();
                let body = if !inline_trim.is_empty() {
                    if !from_pending {
                        i += 1;
                    }
                    parse_expr_str(inline_trim, cur_line_no)?
                } else {
                    let body_start = if from_pending { i } else { i + 1 };
                    i = body_start;
                    while i < lines.len() && lines[i].indent > base_indent {
                        i += 1;
                    }
                    parse_block_lines(&lines[body_start..i], false)?
                };
                else_branch = Some(body);
                break;
            }
        } else if let Some(after_colon) = text.strip_prefix("else:") {
            let inline_trim = after_colon.trim();
            let body = if !inline_trim.is_empty() {
                if !from_pending {
                    i += 1;
                }
                parse_expr_str(inline_trim, cur_line_no)?
            } else {
                let body_start = if from_pending { i } else { i + 1 };
                i = body_start;
                while i < lines.len() && lines[i].indent > base_indent {
                    i += 1;
                }
                parse_block_lines(&lines[body_start..i], false)?
            };
            else_branch = Some(body);
            break;
        } else if text.starts_with("else{") {
            let (_, body_lines, suffix, next_i) = if from_pending {
                let mut tmp = vec![SourceLine {
                    line_no: cur_line_no,
                    indent: base_indent,
                    text: cur_text.clone(),
                }];
                tmp.extend_from_slice(&lines[i..]);
                let (p, b, s, consumed) = extract_brace_block_from_lines(&tmp, 0)?;
                (p, b, s, i + consumed - 1)
            } else {
                extract_brace_block_from_lines(lines, i)?
            };
            if !suffix.is_empty() {
                return Err(format!(
                    "line {cur_line_no}: unexpected trailing tokens `{suffix}` after `else` block"
                ));
            }
            else_branch = Some(parse_block_lines(&body_lines, true)?);
            i = next_i;
            break;
        } else {
            break;
        }
    }

    let mut acc = else_branch.ok_or_else(|| {
        format!(
            "line {}: `when` expression requires a terminating `else` branch",
            lines[start].line_no
        )
    })?;

    for (cond, then_expr, br_line) in branches.into_iter().rev() {
        acc = OmegaExpr::If {
            cond: Box::new(cond),
            then_expr: Box::new(then_expr),
            else_expr: Box::new(acc),
            line_no: br_line,
        };
    }

    Ok((acc, i))
}

fn parse_match_pattern(pat: &str, line_no: usize) -> Result<(Option<String>, String), String> {
    let p = pat.trim();
    if p == "_" {
        return Ok((None, "_".to_string()));
    }
    if let Some((e, v)) = p.split_once('.') {
        let e = e.trim();
        let v = v.trim();
        if !is_valid_ident(e) || !is_valid_ident(v) {
            return Err(format!("line {line_no}: invalid match pattern `{p}`"));
        }
        return Ok((Some(e.to_string()), v.to_string()));
    }
    if let Some((e, v)) = p.split_once("::") {
        let e = e.trim();
        let v = v.trim();
        if !is_valid_ident(e) || !is_valid_ident(v) {
            return Err(format!("line {line_no}: invalid match pattern `{p}`"));
        }
        return Ok((Some(e.to_string()), v.to_string()));
    }
    if !is_valid_ident(p) {
        return Err(format!("line {line_no}: invalid match pattern `{p}`"));
    }
    Ok((None, p.to_string()))
}

fn parse_match_block(
    lines: &[SourceLine],
    start: usize,
    base_indent: usize,
    _ignore_indent: bool,
) -> Result<(OmegaExpr, usize), String> {
    let line = &lines[start];
    let text = line.text.trim();
    let after_match = strip_keyword(text, "match")
        .ok_or_else(|| format!("line {}: expected `match`", line.line_no))?;

    let brace_pos = find_first_lbrace(after_match);
    let colon_pos = split_top_level_once(after_match, ':').map(|(l, _)| l.len());
    let use_brace = match (brace_pos, colon_pos) {
        (Some(bp), Some(cp)) => bp < cp,
        (Some(_), None) => true,
        _ => false,
    };

    if use_brace {
        let (prefix, inner_lines, suffix, next_i) = extract_brace_block_from_lines(lines, start)?;
        if !suffix.is_empty() {
            return Err(format!(
                "line {}: unexpected trailing tokens `{suffix}` after `match` block",
                line.line_no
            ));
        }
        let scrut_str = strip_keyword(prefix.trim(), "match")
            .unwrap_or(prefix.trim())
            .trim();
        let scrutinee = parse_expr_str(scrut_str, line.line_no)?;
        let arms = parse_match_arms_from_lines(&inner_lines, true)?;
        if arms.is_empty() {
            return Err(format!(
                "line {}: `match` expression requires at least one arm",
                line.line_no
            ));
        }
        Ok((
            OmegaExpr::Match {
                scrutinee: Box::new(scrutinee),
                arms,
                resolved_enum: None,
                line_no: line.line_no,
            },
            next_i,
        ))
    } else {
        let scrut_str = after_match
            .strip_suffix(':')
            .ok_or_else(|| {
                format!(
                    "line {}: expected `:` or `{{` after `match` scrutinee",
                    line.line_no
                )
            })?
            .trim();
        let scrutinee = parse_expr_str(scrut_str, line.line_no)?;
        let mut i = start + 1;
        while i < lines.len() && lines[i].indent > base_indent {
            i += 1;
        }
        let arm_lines = &lines[start + 1..i];
        let arms = parse_match_arms_from_lines(arm_lines, false)?;
        if arms.is_empty() {
            return Err(format!(
                "line {}: `match` expression requires at least one arm",
                line.line_no
            ));
        }
        Ok((
            OmegaExpr::Match {
                scrutinee: Box::new(scrutinee),
                arms,
                resolved_enum: None,
                line_no: line.line_no,
            },
            i,
        ))
    }
}

fn parse_match_arms_from_lines(
    lines: &[SourceLine],
    is_brace: bool,
) -> Result<Vec<OmegaMatchArm>, String> {
    let mut arms = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.trim();
        if text.is_empty() {
            i += 1;
            continue;
        }

        if is_brace && count_brace_delta(text) == 0 {
            let parts = split_top_level_commas(text);
            let mut parsed_any = false;
            for part in parts {
                let chunk = part.trim().trim_end_matches(';').trim();
                if chunk.is_empty() {
                    continue;
                }
                let (pat_str, body_str) = split_top_level_str(chunk, "=>").ok_or_else(|| {
                    format!(
                        "line {}: expected `Pattern => expr` in `match` arm, found `{chunk}`",
                        line.line_no
                    )
                })?;
                let (enum_name, variant) = parse_match_pattern(pat_str, line.line_no)?;
                let body = parse_expr_str(body_str.trim(), line.line_no)?;
                arms.push(OmegaMatchArm {
                    enum_name,
                    variant,
                    body,
                    line_no: line.line_no,
                });
                parsed_any = true;
            }
            if parsed_any {
                i += 1;
                continue;
            }
        }

        let (pat_str, body_str) = split_top_level_str(text, "=>").ok_or_else(|| {
            format!(
                "line {}: expected `Pattern => expr` in `match` arm, found `{text}`",
                line.line_no
            )
        })?;
        let (enum_name, variant) = parse_match_pattern(pat_str, line.line_no)?;
        let body_trim = body_str.trim();

        let body = if body_trim.is_empty() {
            let arm_indent = line.indent;
            let body_start = i + 1;
            i += 1;
            while i < lines.len() && lines[i].indent > arm_indent {
                i += 1;
            }
            parse_block_lines(&lines[body_start..i], false)?
        } else if count_brace_delta(body_trim) > 0 {
            let mut tmp = vec![SourceLine {
                line_no: line.line_no,
                indent: line.indent,
                text: body_trim.to_string(),
            }];
            let mut bd = count_brace_delta(body_trim);
            i += 1;
            while i < lines.len() && bd > 0 {
                bd += count_brace_delta(&lines[i].text);
                tmp.push(lines[i].clone());
                i += 1;
            }
            if body_trim.starts_with('{') {
                let (_, inner, _, _) = extract_brace_block_from_lines(&tmp, 0)?;
                parse_block_lines(&inner, true)?
            } else {
                parse_block_lines(&tmp, true)?
            }
        } else {
            let clean_body = body_trim.trim_end_matches(',').trim_end_matches(';').trim();
            i += 1;
            parse_expr_str(clean_body, line.line_no)?
        };

        arms.push(OmegaMatchArm {
            enum_name,
            variant,
            body,
            line_no: line.line_no,
        });
    }
    Ok(arms)
}

// ============================================================================
// Expression Lexer & Recursive-Descent Parser
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprTok {
    Ident(String),
    IntLit(i128),
    StrLit(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    CheckedPlus,
    CheckedMinus,
    CheckedStar,
    CheckedSlash,
    CheckedPercent,
    Lt,
    Le,
    Gt,
    Ge,
    EqEq,
    NotEq,
    AndAnd,
    OrOr,
    Bang,
    Eq,
    FatArrow,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Semicolon,
    Dot,
}

fn lex_expr(src: &str, line_no: usize) -> Result<Vec<ExprTok>, String> {
    let bytes = src.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // String literal
        if b == b'"' {
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    let next = bytes[i + 1];
                    match next {
                        b'"' => s.push('"'),
                        b'\\' => s.push('\\'),
                        b'n' => s.push('\n'),
                        b't' => s.push('\t'),
                        other => {
                            s.push('\\');
                            s.push(other as char);
                        }
                    }
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    closed = true;
                    break;
                }
                let ch = src[i..].chars().next().ok_or_else(|| {
                    format!("line {line_no}: invalid UTF-8 in string literal")
                })?;
                s.push(ch);
                i += ch.len_utf8();
            }
            if !closed {
                return Err(format!("line {line_no}: unterminated string literal"));
            }
            toks.push(ExprTok::StrLit(s));
            continue;
        }

        // Integer literal
        if b.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            let raw: String = src[start..i].chars().filter(|&c| c != '_').collect();
            let val = raw
                .parse::<i128>()
                .map_err(|_| format!("line {line_no}: invalid integer literal `{raw}`"))?;
            toks.push(ExprTok::IntLit(val));
            continue;
        }

        // Identifier / keyword
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &src[start..i];
            match word {
                "and" => toks.push(ExprTok::AndAnd),
                "or" => toks.push(ExprTok::OrOr),
                "not" => toks.push(ExprTok::Bang),
                _ => toks.push(ExprTok::Ident(word.to_string())),
            }
            continue;
        }

        // Two-character operators
        if i + 1 < bytes.len() {
            let pair = &src[i..i + 2];
            let matched = match pair {
                "+?" => Some(ExprTok::CheckedPlus),
                "-?" => Some(ExprTok::CheckedMinus),
                "*?" => Some(ExprTok::CheckedStar),
                "/?" => Some(ExprTok::CheckedSlash),
                "%?" => Some(ExprTok::CheckedPercent),
                "<=" => Some(ExprTok::Le),
                ">=" => Some(ExprTok::Ge),
                "==" => Some(ExprTok::EqEq),
                "!=" => Some(ExprTok::NotEq),
                "&&" => Some(ExprTok::AndAnd),
                "||" => Some(ExprTok::OrOr),
                "=>" => Some(ExprTok::FatArrow),
                _ => None,
            };
            if let Some(tok) = matched {
                toks.push(tok);
                i += 2;
                continue;
            }
        }

        // Single-character operators & punctuation
        let tok = match b {
            b'+' => ExprTok::Plus,
            b'-' => ExprTok::Minus,
            b'*' => ExprTok::Star,
            b'/' => ExprTok::Slash,
            b'%' => ExprTok::Percent,
            b'<' => ExprTok::Lt,
            b'>' => ExprTok::Gt,
            b'!' => ExprTok::Bang,
            b'=' => ExprTok::Eq,
            b'(' => ExprTok::LParen,
            b')' => ExprTok::RParen,
            b'{' => ExprTok::LBrace,
            b'}' => ExprTok::RBrace,
            b',' => ExprTok::Comma,
            b':' => ExprTok::Colon,
            b';' => ExprTok::Semicolon,
            b'.' => ExprTok::Dot,
            other => {
                return Err(format!(
                    "line {line_no}: unexpected character `{}` in expression `{src}`",
                    other as char
                ));
            }
        };
        toks.push(tok);
        i += 1;
    }

    Ok(toks)
}

struct ExprParser {
    toks: Vec<ExprTok>,
    pos: usize,
    line_no: usize,
    allow_record_lit: bool,
}

impl ExprParser {
    fn new(toks: Vec<ExprTok>, line_no: usize) -> Self {
        Self {
            toks,
            pos: 0,
            line_no,
            allow_record_lit: true,
        }
    }

    fn peek(&self) -> Option<&ExprTok> {
        self.toks.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&ExprTok> {
        self.toks.get(self.pos + offset)
    }

    fn advance(&mut self) -> Option<ExprTok> {
        if self.pos < self.toks.len() {
            let tok = self.toks[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn check_ident(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(ExprTok::Ident(s)) if s == kw)
    }

    fn expect(&mut self, expected: ExprTok, desc: &str) -> Result<(), String> {
        match self.advance() {
            Some(tok) if tok == expected => Ok(()),
            other => Err(format!(
                "line {}: expected {desc}, found `{other:?}`",
                self.line_no
            )),
        }
    }

    fn parse_expr(&mut self) -> Result<OmegaExpr, String> {
        if self.check_ident("when") {
            self.parse_inline_when()
        } else if self.check_ident("match") {
            self.parse_inline_match()
        } else {
            self.parse_or()
        }
    }

    fn parse_inline_when(&mut self) -> Result<OmegaExpr, String> {
        self.advance(); // consume `when`
        let prev_allow = self.allow_record_lit;
        self.allow_record_lit = false;
        let cond = self.parse_or()?;
        self.allow_record_lit = prev_allow;

        let then_expr = if matches!(self.peek(), Some(ExprTok::LBrace)) {
            self.parse_brace_block_expr()?
        } else {
            self.expect(ExprTok::Colon, "`:` or `{` after `when` condition")?;
            self.parse_expr()?
        };

        if !self.check_ident("else") {
            return Err(format!(
                "line {}: expected `else` in `when` expression",
                self.line_no
            ));
        }
        self.advance(); // consume `else`

        let else_expr = if self.check_ident("when") {
            self.parse_inline_when()?
        } else if matches!(self.peek(), Some(ExprTok::LBrace)) {
            self.parse_brace_block_expr()?
        } else {
            self.expect(ExprTok::Colon, "`:` or `{` after `else`")?;
            self.parse_expr()?
        };

        Ok(OmegaExpr::If {
            cond: Box::new(cond),
            then_expr: Box::new(then_expr),
            else_expr: Box::new(else_expr),
            line_no: self.line_no,
        })
    }

    fn parse_inline_match(&mut self) -> Result<OmegaExpr, String> {
        self.advance(); // consume `match`
        let prev_allow = self.allow_record_lit;
        self.allow_record_lit = false;
        let scrutinee = self.parse_or()?;
        self.allow_record_lit = prev_allow;

        self.expect(ExprTok::LBrace, "`{` after `match` scrutinee")?;
        let mut arms = Vec::new();
        while !matches!(self.peek(), Some(ExprTok::RBrace)) {
            let (enum_name, variant) = match self.advance() {
                Some(ExprTok::Ident(first)) => {
                    if matches!(self.peek(), Some(ExprTok::Dot)) {
                        self.advance();
                        let v = match self.advance() {
                            Some(ExprTok::Ident(v)) => v,
                            other => {
                                return Err(format!(
                                    "line {}: expected variant name after `.`, found `{other:?}`",
                                    self.line_no
                                ));
                            }
                        };
                        (Some(first), v)
                    } else {
                        (None, first)
                    }
                }
                other => {
                    return Err(format!(
                        "line {}: expected match arm pattern, found `{other:?}`",
                        self.line_no
                    ));
                }
            };
            self.expect(ExprTok::FatArrow, "`=>` in match arm")?;
            let body = self.parse_expr()?;
            arms.push(OmegaMatchArm {
                enum_name,
                variant,
                body,
                line_no: self.line_no,
            });
            if matches!(self.peek(), Some(ExprTok::Comma | ExprTok::Semicolon)) {
                self.advance();
            }
        }
        self.expect(ExprTok::RBrace, "`}` to close `match`")?;
        if arms.is_empty() {
            return Err(format!(
                "line {}: `match` expression requires at least one arm",
                self.line_no
            ));
        }
        Ok(OmegaExpr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
            resolved_enum: None,
            line_no: self.line_no,
        })
    }

    fn parse_brace_block_expr(&mut self) -> Result<OmegaExpr, String> {
        self.expect(ExprTok::LBrace, "`{`")?;
        let mut stmts: Vec<(String, OmegaExpr, usize)> = Vec::new();
        let mut tail: Option<OmegaExpr> = None;

        while !matches!(self.peek(), Some(ExprTok::RBrace)) {
            if let (Some(ExprTok::Ident(name)), Some(ExprTok::Eq)) = (self.peek(), self.peek_at(1))
            {
                let var_name = name.clone();
                if !matches!(var_name.as_str(), "when" | "else" | "match" | "return") {
                    self.advance();
                    self.advance();
                    let rhs = self.parse_expr()?;
                    stmts.push((var_name, rhs, self.line_no));
                    if matches!(self.peek(), Some(ExprTok::Semicolon)) {
                        self.advance();
                    }
                    continue;
                }
            }
            let expr = self.parse_expr()?;
            tail = Some(expr);
            if matches!(self.peek(), Some(ExprTok::Semicolon)) {
                self.advance();
            }
        }

        self.expect(ExprTok::RBrace, "`}`")?;
        let final_tail = tail.ok_or_else(|| {
            format!(
                "line {}: brace block expression must end with a value expression",
                self.line_no
            )
        })?;
        if stmts.is_empty() {
            Ok(final_tail)
        } else {
            Ok(OmegaExpr::Block {
                stmts,
                tail: Box::new(final_tail),
                tail_line: self.line_no,
            })
        }
    }

    fn parse_or(&mut self) -> Result<OmegaExpr, String> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek(), Some(ExprTok::OrOr)) {
            self.advance();
            let rhs = self.parse_and()?;
            lhs = OmegaExpr::BinOp {
                op: OmegaBinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<OmegaExpr, String> {
        let mut lhs = self.parse_cmp()?;
        while matches!(self.peek(), Some(ExprTok::AndAnd)) {
            self.advance();
            let rhs = self.parse_cmp()?;
            lhs = OmegaExpr::BinOp {
                op: OmegaBinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<OmegaExpr, String> {
        let first = self.parse_add()?;
        let mut chain: Vec<(OmegaBinOp, OmegaExpr)> = Vec::new();
        while let Some(op) = self.peek().and_then(tok_to_cmp_op) {
            self.advance();
            let rhs = self.parse_add()?;
            chain.push((op, rhs));
        }
        if chain.is_empty() {
            Ok(first)
        } else if chain.len() == 1 {
            let (op, rhs) = chain.into_iter().next().expect("len == 1");
            Ok(OmegaExpr::BinOp {
                op,
                lhs: Box::new(first),
                rhs: Box::new(rhs),
            })
        } else {
            Ok(OmegaExpr::ChainedCmp {
                first: Box::new(first),
                rest: chain,
            })
        }
    }

    fn parse_add(&mut self) -> Result<OmegaExpr, String> {
        let mut lhs = self.parse_mul()?;
        while let Some(op) = self.peek().and_then(tok_to_add_op) {
            self.advance();
            let rhs = self.parse_mul()?;
            lhs = OmegaExpr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<OmegaExpr, String> {
        let mut lhs = self.parse_unary()?;
        while let Some(op) = self.peek().and_then(tok_to_mul_op) {
            self.advance();
            let rhs = self.parse_unary()?;
            lhs = OmegaExpr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<OmegaExpr, String> {
        match self.peek() {
            Some(ExprTok::Minus) => {
                self.advance();
                let inner = self.parse_unary()?;
                if let OmegaExpr::IntLit(v) = inner {
                    Ok(OmegaExpr::IntLit(-v))
                } else {
                    Ok(OmegaExpr::UnaryNeg(Box::new(inner)))
                }
            }
            Some(ExprTok::Bang) => {
                self.advance();
                let inner = self.parse_unary()?;
                Ok(OmegaExpr::UnaryNot(Box::new(inner)))
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<OmegaExpr, String> {
        if matches!(self.peek(), Some(ExprTok::LBrace)) {
            return self.parse_brace_block_expr();
        }
        match self.advance() {
            Some(ExprTok::IntLit(v)) => Ok(OmegaExpr::IntLit(v)),
            Some(ExprTok::StrLit(s)) => Ok(OmegaExpr::StrLit(s)),
            Some(ExprTok::LParen) => {
                let inner = self.parse_expr()?;
                self.expect(ExprTok::RParen, "`)`")?;
                Ok(inner)
            }
            Some(ExprTok::Ident(name)) => {
                if name == "true" {
                    return Ok(OmegaExpr::BoolLit(true));
                }
                if name == "false" {
                    return Ok(OmegaExpr::BoolLit(false));
                }
                if name == "decide" {
                    let label = if matches!(self.peek(), Some(ExprTok::LParen)) {
                        self.advance();
                        let lbl = match self.advance() {
                            Some(ExprTok::StrLit(s)) => Some(s),
                            other => {
                                return Err(format!(
                                    "line {}: expected string label inside `decide(...)`, found `{other:?}`",
                                    self.line_no
                                ));
                            }
                        };
                        self.expect(ExprTok::RParen, "`)` after `decide` label")?;
                        lbl
                    } else {
                        None
                    };
                    return Ok(OmegaExpr::Decide {
                        line_no: self.line_no,
                        label,
                        inferred_ty: OmegaTy::Unknown,
                    });
                }
                // Qualified access or call: `Qual.member` or `Qual.method(args)`
                if matches!(self.peek(), Some(ExprTok::Dot)) {
                    self.advance();
                    let member = match self.advance() {
                        Some(ExprTok::Ident(m)) => m,
                        other => {
                            return Err(format!(
                                "line {}: expected member name after `.`, found `{other:?}`",
                                self.line_no
                            ));
                        }
                    };
                    if matches!(self.peek(), Some(ExprTok::LParen)) {
                        let args = self.parse_call_args()?;
                        return Ok(OmegaExpr::QualCall {
                            qualifier: name,
                            method: member,
                            args,
                        });
                    }
                    return Ok(OmegaExpr::QualName {
                        qualifier: name,
                        member,
                    });
                }
                // Function call: `callee(args)`
                if matches!(self.peek(), Some(ExprTok::LParen)) {
                    let args = self.parse_call_args()?;
                    return Ok(OmegaExpr::Call { callee: name, args });
                }
                // Record literal: `Point { x: 1, y: 2 }`
                if self.allow_record_lit
                    && starts_uppercase(&name)
                    && matches!(self.peek(), Some(ExprTok::LBrace))
                {
                    self.advance();
                    let mut fields = Vec::new();
                    while !matches!(self.peek(), Some(ExprTok::RBrace)) {
                        let fname = match self.advance() {
                            Some(ExprTok::Ident(f)) => f,
                            other => {
                                return Err(format!(
                                    "line {}: expected record field name, found `{other:?}`",
                                    self.line_no
                                ));
                            }
                        };
                        self.expect(ExprTok::Colon, "`:` in record literal")?;
                        let val = self.parse_expr()?;
                        fields.push((fname, val));
                        if matches!(self.peek(), Some(ExprTok::Comma)) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(ExprTok::RBrace, "`}` in record literal")?;
                    return Ok(OmegaExpr::RecordLit { name, fields });
                }
                Ok(OmegaExpr::Var(name))
            }
            other => Err(format!(
                "line {}: unexpected token `{other:?}` in expression",
                self.line_no
            )),
        }
    }

    fn parse_call_args(&mut self) -> Result<Vec<OmegaExpr>, String> {
        self.expect(ExprTok::LParen, "`(`")?;
        let mut args = Vec::new();
        while !matches!(self.peek(), Some(ExprTok::RParen)) {
            args.push(self.parse_expr()?);
            if matches!(self.peek(), Some(ExprTok::Comma)) {
                self.advance();
                if matches!(self.peek(), Some(ExprTok::RParen)) {
                    break;
                }
            } else {
                break;
            }
        }
        self.expect(ExprTok::RParen, "`)`")?;
        Ok(args)
    }
}

fn tok_to_cmp_op(tok: &ExprTok) -> Option<OmegaBinOp> {
    match tok {
        ExprTok::Lt => Some(OmegaBinOp::Lt),
        ExprTok::Le => Some(OmegaBinOp::Le),
        ExprTok::Gt => Some(OmegaBinOp::Gt),
        ExprTok::Ge => Some(OmegaBinOp::Ge),
        ExprTok::EqEq => Some(OmegaBinOp::Eq),
        ExprTok::NotEq => Some(OmegaBinOp::Ne),
        _ => None,
    }
}

fn tok_to_add_op(tok: &ExprTok) -> Option<OmegaBinOp> {
    match tok {
        ExprTok::Plus => Some(OmegaBinOp::Add),
        ExprTok::Minus => Some(OmegaBinOp::Sub),
        ExprTok::CheckedPlus => Some(OmegaBinOp::CheckedAdd),
        ExprTok::CheckedMinus => Some(OmegaBinOp::CheckedSub),
        _ => None,
    }
}

fn tok_to_mul_op(tok: &ExprTok) -> Option<OmegaBinOp> {
    match tok {
        ExprTok::Star => Some(OmegaBinOp::Mul),
        ExprTok::Slash => Some(OmegaBinOp::Div),
        ExprTok::Percent => Some(OmegaBinOp::Mod),
        ExprTok::CheckedStar => Some(OmegaBinOp::CheckedMul),
        ExprTok::CheckedSlash => Some(OmegaBinOp::CheckedDiv),
        ExprTok::CheckedPercent => Some(OmegaBinOp::CheckedMod),
        _ => None,
    }
}

fn parse_expr_str(src: &str, line_no: usize) -> Result<OmegaExpr, String> {
    let trimmed = src.trim();
    if trimmed.is_empty() {
        return Err(format!("line {line_no}: empty expression"));
    }
    let toks = lex_expr(trimmed, line_no)?;
    let mut parser = ExprParser::new(toks, line_no);
    let expr = parser.parse_expr()?;
    if parser.pos < parser.toks.len() {
        return Err(format!(
            "line {line_no}: unexpected trailing token `{:?}` in expression `{trimmed}`",
            parser.toks[parser.pos]
        ));
    }
    Ok(expr)
}

// ============================================================================
// String Splitting Helpers (Respecting Strings & Nesting)
// ============================================================================

fn find_matching_paren(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut i = open_idx;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_once(s: &str, delim: char) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let delim_b = delim as u8;
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b if b == delim_b && paren == 0 && brace == 0 => {
                return Some((&s[..i], &s[i + 1..]));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_assign(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b'=' if paren == 0 && brace == 0 => {
                let prev = if i > 0 { bytes[i - 1] } else { 0 };
                let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
                if !matches!(prev, b'=' | b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%')
                    && next != b'='
                    && next != b'>'
                {
                    return Some((&s[..i], &s[i + 1..]));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_str<'a>(s: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
    let bytes = s.as_bytes();
    let nbytes = needle.as_bytes();
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut in_str = false;
    let mut i = 0usize;
    while i + nbytes.len() <= bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            _ if paren == 0 && brace == 0 && &bytes[i..i + nbytes.len()] == nbytes => {
                return Some((&s[..i], &s[i + nbytes.len()..]));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_keyword<'a>(s: &'a str, kw: &str) -> Option<(&'a str, &'a str)> {
    let bytes = s.as_bytes();
    let kbytes = kw.as_bytes();
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut in_str = false;
    let mut i = 0usize;
    while i + kbytes.len() <= bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            _ if paren == 0 && brace == 0 && &bytes[i..i + kbytes.len()] == kbytes => {
                let left_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
                let right_i = i + kbytes.len();
                let right_ok = right_i == bytes.len()
                    || !(bytes[right_i].is_ascii_alphanumeric() || bytes[right_i] == b'_');
                if left_ok && right_ok {
                    return Some((&s[..i], &s[right_i..]));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b',' if paren == 0 && brace == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&s[start..]);
    parts
}

// ============================================================================
// Total-Inference & Elaboration Engine
// ============================================================================

struct ElaborationCtx {
    declared_ports: BTreeSet<String>,
    bound_ports: BTreeSet<String>,
    port_ops: BTreeMap<(String, String), (Vec<OmegaTy>, OmegaTy)>,
    record_fields: BTreeMap<String, BTreeMap<String, OmegaTy>>,
    enum_names: BTreeSet<String>,
    enum_variants: BTreeMap<String, Vec<String>>,
    variant_to_enums: BTreeMap<String, BTreeSet<String>>,
    rule_params: BTreeMap<String, Vec<OmegaTy>>,
    rule_rets: BTreeMap<String, OmegaTy>,
    rule_unbound_effects: BTreeMap<String, BTreeSet<String>>,

    entities_elaborated: usize,
    rules_elaborated: usize,
    ports_elaborated: usize,
    chained_inequalities_desugared: usize,
    operators_auto_checked: usize,
    inferred_param_types: usize,
    units_declared: Vec<String>,
    field_intervals: Vec<(String, i128, i128)>,
    decide_holes: Vec<OmegaDecideHole>,
    line_map: Vec<(usize, usize)>,
    current_core_line: usize,
    current_symbol: String,
}

impl ElaborationCtx {
    fn new() -> Self {
        Self {
            declared_ports: BTreeSet::new(),
            bound_ports: BTreeSet::new(),
            port_ops: BTreeMap::new(),
            record_fields: BTreeMap::new(),
            enum_names: BTreeSet::new(),
            enum_variants: BTreeMap::new(),
            variant_to_enums: BTreeMap::new(),
            rule_params: BTreeMap::new(),
            rule_rets: BTreeMap::new(),
            rule_unbound_effects: BTreeMap::new(),
            entities_elaborated: 0,
            rules_elaborated: 0,
            ports_elaborated: 0,
            chained_inequalities_desugared: 0,
            operators_auto_checked: 0,
            inferred_param_types: 0,
            units_declared: Vec::new(),
            field_intervals: Vec::new(),
            decide_holes: Vec::new(),
            line_map: Vec::new(),
            current_core_line: 1,
            current_symbol: String::new(),
        }
    }

    fn emit_mapped_line(&mut self, out: &mut String, omega_line: usize, text: &str) {
        if text.contains('\n') {
            for sub in text.split('\n') {
                self.line_map.push((self.current_core_line, omega_line));
                out.push_str(sub);
                out.push('\n');
                self.current_core_line += 1;
            }
        } else {
            self.line_map.push((self.current_core_line, omega_line));
            out.push_str(text);
            out.push('\n');
            self.current_core_line += 1;
        }
    }

    fn emit_blank_line(&mut self, out: &mut String) {
        out.push('\n');
        self.current_core_line += 1;
    }

    fn collect_declarations(&mut self, items: &[TopItem]) -> Result<(), String> {
        let mut seen_units = BTreeSet::new();
        for item in items {
            match item {
                TopItem::Module(_, _) | TopItem::Use(_, _) => {}
                TopItem::Units(units, _) => {
                    for u in units {
                        if seen_units.insert(u.clone()) {
                            self.units_declared.push(u.clone());
                        }
                    }
                }
                TopItem::Enum(en) => {
                    self.enum_names.insert(en.name.clone());
                    self.enum_variants
                        .insert(en.name.clone(), en.variants.clone());
                    for v in &en.variants {
                        self.variant_to_enums
                            .entry(v.clone())
                            .or_default()
                            .insert(en.name.clone());
                    }
                }
                TopItem::Entity(entity) => {
                    if !entity.is_design() {
                        let mut fmap = BTreeMap::new();
                        for f in &entity.fields {
                            fmap.insert(f.name.clone(), f.ty.clone());
                        }
                        self.record_fields.insert(entity.name.clone(), fmap);
                    }
                }
                TopItem::Port(port) => {
                    self.declared_ports.insert(port.name.clone());
                    for op in &port.ops {
                        let param_tys = op.params.iter().map(|p| p.ty.clone()).collect();
                        self.port_ops
                            .insert((port.name.clone(), op.name.clone()), (param_tys, op.ret_ty.clone()));
                    }
                }
                TopItem::Bind(bind) => {
                    self.bound_ports.insert(bind.name.clone());
                    self.declared_ports.insert(bind.name.clone());
                }
                TopItem::Rule(rule) => {
                    let ptys = rule.params.iter().map(|p| p.ty.clone()).collect();
                    self.rule_params.insert(rule.name.clone(), ptys);
                    self.rule_rets.insert(rule.name.clone(), rule.ret_ty.clone());
                }
            }
        }
        Ok(())
    }

    fn resolve_enum_for_arms(&self, arms: &[OmegaMatchArm]) -> Option<String> {
        for arm in arms {
            if let Some(ref e) = arm.enum_name {
                return Some(e.clone());
            }
        }
        let mut candidates: Option<BTreeSet<String>> = None;
        for arm in arms {
            if arm.variant == "_" {
                continue;
            }
            if let Some(owners) = self.variant_to_enums.get(&arm.variant) {
                candidates = Some(match candidates {
                    None => owners.clone(),
                    Some(prev) => prev.intersection(owners).cloned().collect(),
                });
            }
        }
        candidates.and_then(|set| {
            if set.len() == 1 {
                set.into_iter().next()
            } else {
                None
            }
        })
    }

    fn run_type_inference(&mut self, items: &mut [TopItem]) {
        // Fixed-point type inference across rules, binds, and entity transitions.
        for _ in 0..16 {
            let mut changed = false;

            // 1. Infer rule parameter & return types
            for item in items.iter_mut() {
                if let TopItem::Rule(rule) = item {
                    let mut env: BTreeMap<String, OmegaTy> = BTreeMap::new();
                    if let Some(ptys) = self.rule_params.get(&rule.name) {
                        for (p, ty) in rule.params.iter().zip(ptys.iter()) {
                            env.insert(p.name.clone(), ty.clone());
                        }
                    }

                    let expected_ret = self
                        .rule_rets
                        .get(&rule.name)
                        .cloned()
                        .unwrap_or(OmegaTy::Unknown);
                    let inferred_ret =
                        self.infer_and_constrain_expr(&mut rule.body, &mut env, &expected_ret);

                    if inferred_ret.is_known() {
                        let entry = self
                            .rule_rets
                            .entry(rule.name.clone())
                            .or_insert(OmegaTy::Unknown);
                        if !entry.is_known() {
                            *entry = inferred_ret;
                            changed = true;
                        }
                    }

                    if let Some(ptys) = self.rule_params.get_mut(&rule.name) {
                        for (idx, p) in rule.params.iter().enumerate() {
                            if let Some(inferred) = env.get(&p.name) {
                                if inferred.is_known() && !ptys[idx].is_known() {
                                    ptys[idx] = inferred.clone();
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }

            // 2. Infer bind handler param & return types from port sigs + body
            for item in items.iter_mut() {
                if let TopItem::Bind(bind) = item {
                    for op in &mut bind.ops {
                        let port_sig = self
                            .port_ops
                            .get(&(bind.name.clone(), op.name.clone()))
                            .cloned();
                        let mut env = BTreeMap::new();
                        for (idx, p) in op.params.iter_mut().enumerate() {
                            if !p.ty.is_known() {
                                if let Some((ref ptys, _)) = port_sig {
                                    if let Some(pty) = ptys.get(idx) {
                                        if pty.is_known() {
                                            p.ty = pty.clone();
                                            changed = true;
                                        }
                                    }
                                }
                            }
                            env.insert(p.name.clone(), p.ty.clone());
                        }
                        if !op.ret_ty.is_known() {
                            if let Some((_, ref rty)) = port_sig {
                                if rty.is_known() {
                                    op.ret_ty = rty.clone();
                                    changed = true;
                                }
                            }
                        }
                        let body_ty =
                            self.infer_and_constrain_expr(&mut op.body, &mut env, &op.ret_ty);
                        if body_ty.is_known() && !op.ret_ty.is_known() {
                            op.ret_ty = body_ty;
                            changed = true;
                        }
                        for p in &mut op.params {
                            if let Some(inferred) = env.get(&p.name) {
                                if inferred.is_known() && !p.ty.is_known() {
                                    p.ty = inferred.clone();
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }

            // 3. Infer entity transition parameter types & law/decide types
            for item in items.iter_mut() {
                if let TopItem::Entity(entity) = item {
                    let mut field_env = BTreeMap::new();
                    for f in &entity.fields {
                        field_env.insert(f.name.clone(), f.ty.clone());
                    }
                    for law in &mut entity.laws {
                        match law {
                            OmegaLaw::Always(pred, _) | OmegaLaw::Never(pred, _) => {
                                let mut env = field_env.clone();
                                self.infer_and_constrain_expr(pred, &mut env, &OmegaTy::Bool);
                            }
                            OmegaLaw::Keep(_, _) => {}
                        }
                    }
                    for tr in &mut entity.transitions {
                        let mut env = field_env.clone();
                        for p in &tr.params {
                            env.insert(p.name.clone(), p.ty.clone());
                        }
                        if let Some(ref mut g) = tr.guard {
                            self.infer_and_constrain_expr(g, &mut env, &OmegaTy::Bool);
                        }
                        for (target, rhs, _) in &mut tr.updates {
                            let target_ty = field_env.get(target).cloned().unwrap_or(OmegaTy::Int);
                            self.infer_and_constrain_expr(rhs, &mut env, &target_ty);
                        }
                        for p in &mut tr.params {
                            if let Some(inferred) = env.get(&p.name) {
                                if inferred.is_known() && !p.ty.is_known() {
                                    p.ty = inferred.clone();
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }

            if !changed {
                break;
            }
        }

        // Write finalized types back into AST nodes and count inferred parameters.
        for item in items.iter_mut() {
            match item {
                TopItem::Rule(rule) => {
                    if let Some(ptys) = self.rule_params.get(&rule.name) {
                        for (p, ty) in rule.params.iter_mut().zip(ptys.iter()) {
                            if !p.was_explicit {
                                self.inferred_param_types += 1;
                            }
                            p.ty = if ty.is_known() {
                                ty.clone()
                            } else {
                                OmegaTy::Int
                            };
                        }
                    }
                    if let Some(rty) = self.rule_rets.get(&rule.name) {
                        rule.ret_ty = if rty.is_known() {
                            rty.clone()
                        } else {
                            OmegaTy::Int
                        };
                    }
                }
                TopItem::Bind(bind) => {
                    for op in &mut bind.ops {
                        for p in &mut op.params {
                            if !p.was_explicit {
                                self.inferred_param_types += 1;
                            }
                            if !p.ty.is_known() {
                                p.ty = OmegaTy::Int;
                            }
                        }
                        if !op.ret_ty.is_known() {
                            op.ret_ty = OmegaTy::Int;
                        }
                    }
                }
                TopItem::Entity(entity) => {
                    for tr in &mut entity.transitions {
                        for p in &mut tr.params {
                            if !p.was_explicit {
                                self.inferred_param_types += 1;
                            }
                            if !p.ty.is_known() {
                                p.ty = OmegaTy::Int;
                            }
                        }
                    }
                }
                TopItem::Port(port) => {
                    for op in &mut port.ops {
                        for p in &mut op.params {
                            if !p.was_explicit {
                                self.inferred_param_types += 1;
                            }
                            if !p.ty.is_known() {
                                p.ty = OmegaTy::Int;
                            }
                        }
                    }
                }
                TopItem::Module(_, _)
                | TopItem::Use(_, _)
                | TopItem::Units(_, _)
                | TopItem::Enum(_) => {}
            }
        }
    }

    fn infer_and_constrain_expr(
        &mut self,
        expr: &mut OmegaExpr,
        env: &mut BTreeMap<String, OmegaTy>,
        expected: &OmegaTy,
    ) -> OmegaTy {
        match expr {
            OmegaExpr::IntLit(_) => OmegaTy::Int,
            OmegaExpr::BoolLit(_) => OmegaTy::Bool,
            OmegaExpr::StrLit(_) => OmegaTy::String,
            OmegaExpr::Decide { inferred_ty, .. } => {
                if expected.is_known() && !inferred_ty.is_known() {
                    *inferred_ty = expected.clone();
                }
                inferred_ty.clone()
            }
            OmegaExpr::Var(name) => {
                if expected.is_known() {
                    let slot = env.entry(name.clone()).or_insert(OmegaTy::Unknown);
                    if !slot.is_known() {
                        *slot = expected.clone();
                    }
                }
                env.get(name).cloned().unwrap_or(OmegaTy::Unknown)
            }
            OmegaExpr::UnaryNeg(inner) => {
                self.infer_and_constrain_expr(inner, env, &OmegaTy::Int);
                OmegaTy::Int
            }
            OmegaExpr::UnaryNot(inner) => {
                self.infer_and_constrain_expr(inner, env, &OmegaTy::Bool);
                OmegaTy::Bool
            }
            OmegaExpr::BinOp { op, lhs, rhs } => {
                if op.is_arith() {
                    self.infer_and_constrain_expr(lhs, env, &OmegaTy::Int);
                    self.infer_and_constrain_expr(rhs, env, &OmegaTy::Int);
                    OmegaTy::Int
                } else if op.is_ordered_cmp() {
                    self.infer_and_constrain_expr(lhs, env, &OmegaTy::Int);
                    self.infer_and_constrain_expr(rhs, env, &OmegaTy::Int);
                    OmegaTy::Bool
                } else if op.is_logical() {
                    self.infer_and_constrain_expr(lhs, env, &OmegaTy::Bool);
                    self.infer_and_constrain_expr(rhs, env, &OmegaTy::Bool);
                    OmegaTy::Bool
                } else if op.is_eq_cmp() {
                    let lt = self.infer_and_constrain_expr(lhs, env, &OmegaTy::Unknown);
                    let rt = self.infer_and_constrain_expr(rhs, env, &lt);
                    if !lt.is_known() && rt.is_known() {
                        self.infer_and_constrain_expr(lhs, env, &rt);
                    }
                    OmegaTy::Bool
                } else {
                    OmegaTy::Unknown
                }
            }
            OmegaExpr::ChainedCmp { first, rest } => {
                if let Some((op, next)) = rest.first_mut() {
                    if op.is_ordered_cmp() {
                        self.infer_and_constrain_expr(first, env, &OmegaTy::Int);
                        self.infer_and_constrain_expr(next, env, &OmegaTy::Int);
                    } else {
                        let lt = self.infer_and_constrain_expr(first, env, &OmegaTy::Unknown);
                        let rt = self.infer_and_constrain_expr(next, env, &lt);
                        if !lt.is_known() && rt.is_known() {
                            self.infer_and_constrain_expr(first, env, &rt);
                        }
                    }
                }
                for idx in 1..rest.len() {
                    let op = rest[idx].0;
                    if op.is_ordered_cmp() {
                        self.infer_and_constrain_expr(&mut rest[idx - 1].1, env, &OmegaTy::Int);
                        self.infer_and_constrain_expr(&mut rest[idx].1, env, &OmegaTy::Int);
                    } else {
                        let lt =
                            self.infer_and_constrain_expr(&mut rest[idx - 1].1, env, &OmegaTy::Unknown);
                        let rt = self.infer_and_constrain_expr(&mut rest[idx].1, env, &lt);
                        if !lt.is_known() && rt.is_known() {
                            self.infer_and_constrain_expr(&mut rest[idx - 1].1, env, &rt);
                        }
                    }
                }
                OmegaTy::Bool
            }
            OmegaExpr::If {
                cond,
                then_expr,
                else_expr,
                ..
            } => {
                self.infer_and_constrain_expr(cond, env, &OmegaTy::Bool);
                let t1 = self.infer_and_constrain_expr(then_expr, env, expected);
                let exp2 = if expected.is_known() {
                    expected.clone()
                } else {
                    t1.clone()
                };
                let t2 = self.infer_and_constrain_expr(else_expr, env, &exp2);
                if t1.is_known() {
                    t1
                } else {
                    t2
                }
            }
            OmegaExpr::Match {
                scrutinee,
                arms,
                resolved_enum,
                ..
            } => {
                let arm_enum = self.resolve_enum_for_arms(arms);
                let expected_scrut = arm_enum
                    .as_ref()
                    .map_or(OmegaTy::Unknown, |e| OmegaTy::Named(e.clone()));
                let scrut_ty = self.infer_and_constrain_expr(scrutinee, env, &expected_scrut);
                if let OmegaTy::Named(e) = scrut_ty {
                    *resolved_enum = Some(e);
                } else if let Some(e) = arm_enum {
                    *resolved_enum = Some(e);
                }

                let mut result_ty = expected.clone();
                for arm in arms.iter_mut() {
                    let t = self.infer_and_constrain_expr(&mut arm.body, env, &result_ty);
                    if !result_ty.is_known() && t.is_known() {
                        result_ty = t;
                    }
                }
                if result_ty.is_known() {
                    for arm in arms.iter_mut() {
                        self.infer_and_constrain_expr(&mut arm.body, env, &result_ty);
                    }
                }
                result_ty
            }
            OmegaExpr::Call { callee, args } => {
                let existing_params = self.rule_params.get(callee).cloned();
                let mut updated_params = existing_params.clone().unwrap_or_default();
                for (idx, arg) in args.iter_mut().enumerate() {
                    let expected_arg = updated_params
                        .get(idx)
                        .cloned()
                        .unwrap_or(OmegaTy::Unknown);
                    let actual_arg = self.infer_and_constrain_expr(arg, env, &expected_arg);
                    if idx < updated_params.len()
                        && !updated_params[idx].is_known()
                        && actual_arg.is_known()
                    {
                        updated_params[idx] = actual_arg;
                    }
                }
                if existing_params.is_some() {
                    self.rule_params.insert(callee.clone(), updated_params);
                }
                if expected.is_known() {
                    if let Some(ret_slot) = self.rule_rets.get_mut(callee) {
                        if !ret_slot.is_known() {
                            *ret_slot = expected.clone();
                        }
                    }
                }
                self.rule_rets
                    .get(callee)
                    .cloned()
                    .unwrap_or(OmegaTy::Unknown)
            }
            OmegaExpr::QualCall {
                qualifier,
                method,
                args,
            } => {
                if let Some((ptys, rty)) = self
                    .port_ops
                    .get(&(qualifier.clone(), method.clone()))
                    .cloned()
                {
                    for (idx, arg) in args.iter_mut().enumerate() {
                        let exp = ptys.get(idx).cloned().unwrap_or(OmegaTy::Unknown);
                        self.infer_and_constrain_expr(arg, env, &exp);
                    }
                    rty
                } else {
                    for arg in args.iter_mut() {
                        self.infer_and_constrain_expr(arg, env, &OmegaTy::Unknown);
                    }
                    OmegaTy::Unknown
                }
            }
            OmegaExpr::QualName { qualifier, member } => {
                if self.enum_names.contains(qualifier) {
                    return OmegaTy::Named(qualifier.clone());
                }
                if let Some(OmegaTy::Named(rec_name)) = env.get(qualifier).cloned() {
                    if let Some(fields) = self.record_fields.get(&rec_name) {
                        if let Some(fty) = fields.get(member) {
                            return fty.clone();
                        }
                    }
                }
                OmegaTy::Unknown
            }
            OmegaExpr::RecordLit { name, fields } => {
                let rec_map = self.record_fields.get(name).cloned();
                for (fname, fexpr) in fields.iter_mut() {
                    let fty = rec_map
                        .as_ref()
                        .and_then(|m| m.get(fname))
                        .cloned()
                        .unwrap_or(OmegaTy::Unknown);
                    self.infer_and_constrain_expr(fexpr, env, &fty);
                }
                OmegaTy::Named(name.clone())
            }
            OmegaExpr::Block { stmts, tail, .. } => {
                for (var_name, rhs, _) in stmts.iter_mut() {
                    let ty = self.infer_and_constrain_expr(rhs, env, &OmegaTy::Unknown);
                    env.insert(var_name.clone(), ty);
                }
                self.infer_and_constrain_expr(tail, env, expected)
            }
        }
    }

    fn propagate_unbound_effects(&mut self, items: &[TopItem]) {
        let mut direct_calls: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for item in items {
            if let TopItem::Rule(rule) = item {
                let mut effs = BTreeSet::new();
                let mut callees = BTreeSet::new();
                self.collect_effects_and_calls(&rule.body, &mut effs, &mut callees);
                self.rule_unbound_effects.insert(rule.name.clone(), effs);
                direct_calls.insert(rule.name.clone(), callees);
            }
        }

        // Fixed-point transitive propagation for unbound ports.
        loop {
            let mut changed = false;
            let snapshot = self.rule_unbound_effects.clone();
            for (caller, callees) in &direct_calls {
                let entry = self.rule_unbound_effects.entry(caller.clone()).or_default();
                for callee in callees {
                    if let Some(callee_effs) = snapshot.get(callee) {
                        for e in callee_effs {
                            if entry.insert(e.clone()) {
                                changed = true;
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    fn collect_effects_and_calls(
        &self,
        expr: &OmegaExpr,
        effs: &mut BTreeSet<String>,
        callees: &mut BTreeSet<String>,
    ) {
        match expr {
            OmegaExpr::IntLit(_)
            | OmegaExpr::BoolLit(_)
            | OmegaExpr::StrLit(_)
            | OmegaExpr::Var(_)
            | OmegaExpr::Decide { .. }
            | OmegaExpr::QualName { .. } => {}
            OmegaExpr::UnaryNeg(inner) | OmegaExpr::UnaryNot(inner) => {
                self.collect_effects_and_calls(inner, effs, callees);
            }
            OmegaExpr::BinOp { lhs, rhs, .. } => {
                self.collect_effects_and_calls(lhs, effs, callees);
                self.collect_effects_and_calls(rhs, effs, callees);
            }
            OmegaExpr::ChainedCmp { first, rest } => {
                self.collect_effects_and_calls(first, effs, callees);
                for (_, rhs) in rest {
                    self.collect_effects_and_calls(rhs, effs, callees);
                }
            }
            OmegaExpr::If {
                cond,
                then_expr,
                else_expr,
                ..
            } => {
                self.collect_effects_and_calls(cond, effs, callees);
                self.collect_effects_and_calls(then_expr, effs, callees);
                self.collect_effects_and_calls(else_expr, effs, callees);
            }
            OmegaExpr::Match {
                scrutinee, arms, ..
            } => {
                self.collect_effects_and_calls(scrutinee, effs, callees);
                for arm in arms {
                    self.collect_effects_and_calls(&arm.body, effs, callees);
                }
            }
            OmegaExpr::Call { callee, args } => {
                callees.insert(callee.clone());
                for a in args {
                    self.collect_effects_and_calls(a, effs, callees);
                }
            }
            OmegaExpr::QualCall {
                qualifier,
                args,
                ..
            } => {
                if self.declared_ports.contains(qualifier) && !self.bound_ports.contains(qualifier) {
                    effs.insert(qualifier.clone());
                }
                for a in args {
                    self.collect_effects_and_calls(a, effs, callees);
                }
            }
            OmegaExpr::RecordLit { fields, .. } => {
                for (_, v) in fields {
                    self.collect_effects_and_calls(v, effs, callees);
                }
            }
            OmegaExpr::Block { stmts, tail, .. } => {
                for (_, v, _) in stmts {
                    self.collect_effects_and_calls(v, effs, callees);
                }
                self.collect_effects_and_calls(tail, effs, callees);
            }
        }
    }

    // ========================================================================
    // Canonical Gift v1.0 Core Emission (with Bidirectional Span Map)
    // ========================================================================

    fn emit_program(&mut self, items: &[TopItem]) -> Result<String, String> {
        let mut out = String::new();
        for item in items {
            match item {
                TopItem::Module(m, line_no) => {
                    self.emit_mapped_line(&mut out, *line_no, &format!("module {m};"));
                    self.emit_blank_line(&mut out);
                }
                TopItem::Use(u, line_no) => {
                    self.emit_mapped_line(&mut out, *line_no, &format!("use {u};"));
                    self.emit_blank_line(&mut out);
                }
                TopItem::Units(units, line_no) => {
                    self.emit_mapped_line(
                        &mut out,
                        *line_no,
                        &format!("// unit {}", units.join(", ")),
                    );
                    self.emit_blank_line(&mut out);
                }
                TopItem::Enum(en) => {
                    self.entities_elaborated += 1;
                    self.emit_mapped_line(
                        &mut out,
                        en.line_no,
                        &format!("type {} = {};", en.name, en.variants.join(" | ")),
                    );
                    self.emit_blank_line(&mut out);
                }
                TopItem::Entity(entity) => {
                    self.entities_elaborated += 1;
                    self.emit_entity(entity, &mut out)?;
                }
                TopItem::Port(port) => {
                    self.ports_elaborated += 1;
                    self.emit_port(port, &mut out);
                }
                TopItem::Bind(bind) => {
                    self.emit_bind(bind, &mut out)?;
                }
                TopItem::Rule(rule) => {
                    self.rules_elaborated += 1;
                    self.emit_rule(rule, &mut out)?;
                }
            }
        }
        Ok(out)
    }

    fn emit_entity(&mut self, entity: &OmegaEntity, out: &mut String) -> Result<(), String> {
        if !entity.is_design() {
            let fields_str: Vec<String> = entity
                .fields
                .iter()
                .map(|f| format!("{}: {}", f.name, f.ty.to_core_str()))
                .collect();
            self.emit_mapped_line(
                out,
                entity.line_no,
                &format!("type {} = {{ {} }};", entity.name, fields_str.join(", ")),
            );
            self.emit_blank_line(out);
            return Ok(());
        }

        self.compute_entity_intervals(entity);

        self.emit_mapped_line(out, entity.line_no, &format!("design {} {{", entity.name));
        for f in &entity.fields {
            let init_val = match &f.init {
                Some(OmegaExpr::IntLit(v)) => *v,
                Some(OmegaExpr::BoolLit(b)) => i128::from(*b),
                Some(OmegaExpr::Decide { line_no, label, .. }) => {
                    self.decide_holes.push(OmegaDecideHole {
                        omega_line: *line_no,
                        enclosing_symbol: format!("{}.{}", entity.name, f.name),
                        detail: label
                            .clone()
                            .unwrap_or_else(|| "unresolved decide hole".to_string()),
                    });
                    0
                }
                None => 0,
                other => {
                    return Err(format!(
                        "design `{}` state `{}` requires integer literal initializer, found `{other:?}`",
                        entity.name, f.name
                    ));
                }
            };
            self.emit_mapped_line(
                out,
                f.line_no,
                &format!("    state {}: Int = {};", f.name, init_val),
            );
        }

        for tr in &entity.transitions {
            self.current_symbol = format!("{}.{}", entity.name, tr.name);
            let cmd = to_pascal_case(&tr.name);
            let params_str: Vec<String> = tr
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, p.ty.to_core_str()))
                .collect();
            let mut head = format!("    on {}({})", cmd, params_str.join(", "));
            if let Some(ref g) = tr.guard {
                let g_str = self.emit_expr(g, 0)?;
                let _ = write!(head, " when {g_str}");
            }
            head.push_str(" {");
            self.emit_mapped_line(out, tr.line_no, &head);
            for (target, rhs, upd_line) in &tr.updates {
                let rhs_str = self.emit_expr(rhs, 0)?;
                self.emit_mapped_line(out, *upd_line, &format!("        {target} = {rhs_str};"));
            }
            self.emit_mapped_line(out, tr.line_no, "    }");
        }

        self.current_symbol = entity.name.clone();
        for law in &entity.laws {
            match law {
                OmegaLaw::Always(pred, law_line) => {
                    let p_str = self.emit_expr(pred, 0)?;
                    self.emit_mapped_line(out, *law_line, &format!("    spec must {p_str};"));
                }
                OmegaLaw::Never(pred, law_line) => {
                    let p_str = self.emit_expr(pred, 0)?;
                    self.emit_mapped_line(out, *law_line, &format!("    spec forbid {p_str};"));
                }
                OmegaLaw::Keep(vars, law_line) => {
                    self.emit_mapped_line(
                        out,
                        *law_line,
                        &format!("    spec conserves {};", vars.join(" + ")),
                    );
                }
            }
        }

        self.emit_mapped_line(out, entity.line_no, "}");
        self.emit_blank_line(out);
        Ok(())
    }

    fn compute_entity_intervals(&mut self, entity: &OmegaEntity) {
        let mut init_vals: BTreeMap<String, i128> = BTreeMap::new();
        let mut lo_bounds: BTreeMap<String, Option<i128>> = BTreeMap::new();
        let mut hi_bounds: BTreeMap<String, Option<i128>> = BTreeMap::new();

        for f in &entity.fields {
            let v0 = match &f.init {
                Some(OmegaExpr::IntLit(v)) => *v,
                Some(OmegaExpr::BoolLit(b)) => i128::from(*b),
                _ => 0,
            };
            init_vals.insert(f.name.clone(), v0);
            lo_bounds.insert(f.name.clone(), None);
            hi_bounds.insert(f.name.clone(), None);
        }

        for law in &entity.laws {
            match law {
                OmegaLaw::Always(expr, _) => {
                    extract_bounds_from_pred(expr, false, &mut lo_bounds, &mut hi_bounds);
                }
                OmegaLaw::Never(expr, _) => {
                    extract_bounds_from_pred(expr, true, &mut lo_bounds, &mut hi_bounds);
                }
                OmegaLaw::Keep(vars, _) => {
                    let total: Option<i128> = vars.iter().try_fold(0i128, |acc, v| {
                        let iv = *init_vals.get(v)?;
                        acc.checked_add(iv)
                    });
                    for v in vars {
                        if init_vals.get(v).copied().unwrap_or(0) >= 0 {
                            tighten_lo(&mut lo_bounds, v, 0);
                        }
                    }
                    if let Some(sum_init) = total {
                        for v in vars {
                            let others_lo: Option<i128> = vars
                                .iter()
                                .filter(|o| *o != v)
                                .try_fold(0i128, |acc, o| {
                                    let lo = (*lo_bounds.get(o)?)?;
                                    acc.checked_add(lo)
                                });
                            if let Some(min_others) = others_lo {
                                if let Some(max_v) = sum_init.checked_sub(min_others) {
                                    tighten_hi(&mut hi_bounds, v, max_v);
                                }
                            }
                        }
                    }
                }
            }
        }

        for f in &entity.fields {
            let v0 = init_vals.get(&f.name).copied().unwrap_or(0);
            let lo = lo_bounds
                .get(&f.name)
                .copied()
                .flatten()
                .map_or(i128::MIN, |b| b.min(v0));
            let hi = hi_bounds
                .get(&f.name)
                .copied()
                .flatten()
                .map_or(i128::MAX, |b| b.max(v0));
            self.field_intervals
                .push((format!("{}.{}", entity.name, f.name), lo, hi));
        }
    }

    fn emit_port(&mut self, port: &OmegaPort, out: &mut String) {
        self.emit_mapped_line(out, port.line_no, &format!("effect {} {{", port.name));
        for op in &port.ops {
            let params_str: Vec<String> = op
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, p.ty.to_core_str()))
                .collect();
            self.emit_mapped_line(
                out,
                op.line_no,
                &format!(
                    "    fn {}({}) -> {};",
                    op.name,
                    params_str.join(", "),
                    op.ret_ty.to_core_str()
                ),
            );
        }
        self.emit_mapped_line(out, port.line_no, "}");
        self.emit_blank_line(out);
    }

    fn emit_bind(&mut self, bind: &OmegaBind, out: &mut String) -> Result<(), String> {
        self.emit_mapped_line(out, bind.line_no, &format!("handle {} {{", bind.name));
        for op in &bind.ops {
            self.current_symbol = format!("{}.{}", bind.name, op.name);
            let params_str: Vec<String> = op
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, p.ty.to_core_str()))
                .collect();
            self.emit_mapped_line(
                out,
                op.line_no,
                &format!(
                    "    fn {}({}) -> {} {{",
                    op.name,
                    params_str.join(", "),
                    op.ret_ty.to_core_str()
                ),
            );
            self.emit_block_body(&op.body, 2, op.line_no, out)?;
            self.emit_mapped_line(out, op.line_no, "    }");
        }
        self.emit_mapped_line(out, bind.line_no, "}");
        self.emit_blank_line(out);
        Ok(())
    }

    fn emit_rule(&mut self, rule: &OmegaRule, out: &mut String) -> Result<(), String> {
        self.current_symbol = rule.name.clone();
        let params_str: Vec<String> = rule
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.ty.to_core_str()))
            .collect();
        let mut sig = format!(
            "fn {}({}) -> {}",
            rule.name,
            params_str.join(", "),
            rule.ret_ty.to_core_str()
        );
        if let Some(effs) = self.rule_unbound_effects.get(&rule.name) {
            if !effs.is_empty() {
                let eff_list: Vec<&str> = effs.iter().map(String::as_str).collect();
                let _ = write!(sig, " with {}", eff_list.join(", "));
            }
        }
        sig.push_str(" {");
        self.emit_mapped_line(out, rule.line_no, &sig);
        self.emit_block_body(&rule.body, 1, rule.line_no, out)?;
        self.emit_mapped_line(out, rule.line_no, "}");
        self.emit_blank_line(out);
        Ok(())
    }

    fn emit_block_body(
        &mut self,
        expr: &OmegaExpr,
        indent_level: usize,
        default_omega_line: usize,
        out: &mut String,
    ) -> Result<(), String> {
        let pad = "    ".repeat(indent_level);
        match expr {
            OmegaExpr::Block {
                stmts,
                tail,
                tail_line,
            } => {
                for (name, rhs, stmt_line) in stmts {
                    let rhs_str = self.emit_expr(rhs, 0)?;
                    self.emit_mapped_line(out, *stmt_line, &format!("{pad}let {name} = {rhs_str};"));
                }
                self.emit_block_body(tail, indent_level, *tail_line, out)?;
            }
            OmegaExpr::If { .. } => {
                self.emit_if_lines(expr, indent_level, None, out)?;
            }
            OmegaExpr::Match {
                scrutinee,
                arms,
                resolved_enum,
                line_no,
            } => {
                self.emit_match_lines(scrutinee, arms, resolved_enum, *line_no, indent_level, out)?;
            }
            other => {
                let s = self.emit_expr(other, 0)?;
                self.emit_mapped_line(out, default_omega_line, &format!("{pad}{s}"));
            }
        }
        Ok(())
    }

    fn emit_if_lines(
        &mut self,
        expr: &OmegaExpr,
        indent_level: usize,
        prefix_override: Option<&str>,
        out: &mut String,
    ) -> Result<(), String> {
        let pad = "    ".repeat(indent_level);
        if let OmegaExpr::If {
            cond,
            then_expr,
            else_expr,
            line_no,
        } = expr
        {
            let cond_str = self.emit_expr(cond, 0)?;
            let head = match prefix_override {
                Some(p) => format!("{p}if {cond_str} {{"),
                None => format!("{pad}if {cond_str} {{"),
            };
            self.emit_mapped_line(out, *line_no, &head);
            self.emit_block_body(then_expr, indent_level + 1, *line_no, out)?;
            if matches!(else_expr.as_ref(), OmegaExpr::If { .. }) {
                let else_prefix = format!("{pad}}} else ");
                self.emit_if_lines(else_expr, indent_level, Some(&else_prefix), out)?;
            } else {
                self.emit_mapped_line(out, *line_no, &format!("{pad}}} else {{"));
                self.emit_block_body(else_expr, indent_level + 1, *line_no, out)?;
                self.emit_mapped_line(out, *line_no, &format!("{pad}}}"));
            }
        }
        Ok(())
    }

    fn expand_match_arms(
        &mut self,
        arms: &[OmegaMatchArm],
        resolved_enum: &Option<String>,
        match_line: usize,
    ) -> Result<Vec<(String, String, String, usize)>, String> {
        let enum_name = resolved_enum
            .clone()
            .or_else(|| self.resolve_enum_for_arms(arms))
            .ok_or_else(|| {
                format!(
                    "line {match_line}: unable to resolve enum type for `match` expression; qualify arms as `EnumName.Variant`"
                )
            })?;

        let mut covered = BTreeSet::new();
        let mut expanded = Vec::new();

        for arm in arms {
            if arm.variant == "_" {
                let all_variants = self
                    .enum_variants
                    .get(&enum_name)
                    .cloned()
                    .ok_or_else(|| {
                        format!(
                            "line {}: wildcard `_` requires declared enum `{enum_name}`",
                            arm.line_no
                        )
                    })?;
                let body_str = self.emit_expr(&arm.body, 0)?;
                for v in all_variants {
                    if covered.insert(v.clone()) {
                        expanded.push((enum_name.clone(), v, body_str.clone(), arm.line_no));
                    }
                }
            } else {
                let target_enum = arm.enum_name.clone().unwrap_or_else(|| enum_name.clone());
                let body_str = self.emit_expr(&arm.body, 0)?;
                covered.insert(arm.variant.clone());
                expanded.push((target_enum, arm.variant.clone(), body_str, arm.line_no));
            }
        }
        Ok(expanded)
    }

    fn emit_match_lines(
        &mut self,
        scrutinee: &OmegaExpr,
        arms: &[OmegaMatchArm],
        resolved_enum: &Option<String>,
        match_line: usize,
        indent_level: usize,
        out: &mut String,
    ) -> Result<(), String> {
        let pad = "    ".repeat(indent_level);
        let arm_pad = "    ".repeat(indent_level + 1);
        let scrut_str = self.emit_expr(scrutinee, 0)?;
        let expanded = self.expand_match_arms(arms, resolved_enum, match_line)?;
        self.emit_mapped_line(out, match_line, &format!("{pad}match {scrut_str} {{"));
        for (en, var, body_str, arm_line) in expanded {
            self.emit_mapped_line(out, arm_line, &format!("{arm_pad}{en}.{var} => {body_str},"));
        }
        self.emit_mapped_line(out, match_line, &format!("{pad}}}"));
        Ok(())
    }

    fn emit_expr(&mut self, expr: &OmegaExpr, parent_prec: u8) -> Result<String, String> {
        Ok(match expr {
            OmegaExpr::IntLit(v) => v.to_string(),
            OmegaExpr::BoolLit(b) => b.to_string(),
            OmegaExpr::StrLit(s) => format!("\"{}\"", escape_str(s)),
            OmegaExpr::Var(name) => name.clone(),
            OmegaExpr::Decide {
                line_no,
                label,
                inferred_ty,
            } => {
                self.decide_holes.push(OmegaDecideHole {
                    omega_line: *line_no,
                    enclosing_symbol: self.current_symbol.clone(),
                    detail: label
                        .clone()
                        .unwrap_or_else(|| "unresolved decide hole".to_string()),
                });
                match inferred_ty {
                    OmegaTy::Bool => "false".to_string(),
                    OmegaTy::String => "\"\"".to_string(),
                    OmegaTy::Named(n) => {
                        if let Some(vars) = self.enum_variants.get(n) {
                            if let Some(first) = vars.first() {
                                return Ok(format!("{n}.{first}"));
                            }
                        }
                        "0".to_string()
                    }
                    OmegaTy::Int | OmegaTy::Unknown => "0".to_string(),
                }
            }
            OmegaExpr::UnaryNeg(inner) => {
                let inner_s = self.emit_expr(inner, 6)?;
                format!("-{inner_s}")
            }
            OmegaExpr::UnaryNot(inner) => {
                let inner_s = self.emit_expr(inner, 6)?;
                format!("!{inner_s}")
            }
            OmegaExpr::BinOp { op, lhs, rhs } => {
                if op.is_plain_arith() {
                    self.operators_auto_checked += 1;
                }
                let prec = op.precedence();
                let lhs_s = self.emit_expr(lhs, prec)?;
                let rhs_s = self.emit_expr(rhs, prec + 1)?;
                let rendered = format!("{lhs_s} {} {rhs_s}", op.to_core_str());
                if prec < parent_prec {
                    format!("({rendered})")
                } else {
                    rendered
                }
            }
            OmegaExpr::ChainedCmp { first, rest } => {
                self.chained_inequalities_desugared += 1;
                let mut pairs = Vec::with_capacity(rest.len());
                let mut prev = first.as_ref();
                for (op, next) in rest {
                    let l = self.emit_expr(prev, 4)?;
                    let r = self.emit_expr(next, 4)?;
                    pairs.push(format!("{l} {} {r}", op.to_core_str()));
                    prev = next;
                }
                let joined = pairs.join(" && ");
                if parent_prec > 2 {
                    format!("({joined})")
                } else {
                    joined
                }
            }
            OmegaExpr::If {
                cond,
                then_expr,
                else_expr,
                ..
            } => {
                let c = self.emit_expr(cond, 0)?;
                let t = self.emit_expr(then_expr, 0)?;
                let e = self.emit_expr(else_expr, 0)?;
                format!("if {c} {{ {t} }} else {{ {e} }}")
            }
            OmegaExpr::Match {
                scrutinee,
                arms,
                resolved_enum,
                line_no,
            } => {
                let scrut_str = self.emit_expr(scrutinee, 0)?;
                let expanded = self.expand_match_arms(arms, resolved_enum, *line_no)?;
                let arm_strs: Vec<String> = expanded
                    .into_iter()
                    .map(|(en, var, body_str, _)| format!("{en}.{var} => {body_str}"))
                    .collect();
                format!("match {scrut_str} {{ {} }}", arm_strs.join(", "))
            }
            OmegaExpr::Call { callee, args } => {
                let mut arg_strs = Vec::with_capacity(args.len());
                for a in args {
                    arg_strs.push(self.emit_expr(a, 0)?);
                }
                format!("{}({})", callee, arg_strs.join(", "))
            }
            OmegaExpr::QualCall {
                qualifier,
                method,
                args,
            } => {
                let mut arg_strs = Vec::with_capacity(args.len());
                for a in args {
                    arg_strs.push(self.emit_expr(a, 0)?);
                }
                if self.declared_ports.contains(qualifier) {
                    format!("perform {qualifier}.{method}({})", arg_strs.join(", "))
                } else {
                    format!("{qualifier}.{method}({})", arg_strs.join(", "))
                }
            }
            OmegaExpr::QualName { qualifier, member } => format!("{qualifier}.{member}"),
            OmegaExpr::RecordLit { name, fields } => {
                let mut field_strs = Vec::with_capacity(fields.len());
                for (k, v) in fields {
                    field_strs.push(format!("{k}: {}", self.emit_expr(v, 0)?));
                }
                format!("{name} {{ {} }}", field_strs.join(", "))
            }
            OmegaExpr::Block { stmts, tail, .. } => {
                let mut parts = Vec::with_capacity(stmts.len() + 1);
                for (name, rhs, _) in stmts {
                    let r = self.emit_expr(rhs, 0)?;
                    parts.push(format!("let {name} = {r};"));
                }
                parts.push(self.emit_expr(tail, 0)?);
                format!("{{ {} }}", parts.join(" "))
            }
        })
    }
}

fn tighten_lo(map: &mut BTreeMap<String, Option<i128>>, var: &str, bound: i128) {
    if let Some(slot) = map.get_mut(var) {
        *slot = Some(slot.map_or(bound, |prev| prev.max(bound)));
    }
}

fn tighten_hi(map: &mut BTreeMap<String, Option<i128>>, var: &str, bound: i128) {
    if let Some(slot) = map.get_mut(var) {
        *slot = Some(slot.map_or(bound, |prev| prev.min(bound)));
    }
}

fn extract_bounds_from_pred(
    expr: &OmegaExpr,
    negated: bool,
    lo_bounds: &mut BTreeMap<String, Option<i128>>,
    hi_bounds: &mut BTreeMap<String, Option<i128>>,
) {
    match expr {
        OmegaExpr::BinOp {
            op: OmegaBinOp::And,
            lhs,
            rhs,
        } if !negated => {
            extract_bounds_from_pred(lhs, false, lo_bounds, hi_bounds);
            extract_bounds_from_pred(rhs, false, lo_bounds, hi_bounds);
        }
        OmegaExpr::BinOp {
            op: OmegaBinOp::Or,
            lhs,
            rhs,
        } if negated => {
            extract_bounds_from_pred(lhs, true, lo_bounds, hi_bounds);
            extract_bounds_from_pred(rhs, true, lo_bounds, hi_bounds);
        }
        OmegaExpr::UnaryNot(inner) => {
            extract_bounds_from_pred(inner, !negated, lo_bounds, hi_bounds);
        }
        OmegaExpr::BinOp { op, lhs, rhs } => {
            let eff_op = if negated { negate_cmp(*op) } else { Some(*op) };
            let Some(cmp_op) = eff_op else {
                return;
            };
            match (lhs.as_ref(), rhs.as_ref()) {
                (OmegaExpr::Var(v), OmegaExpr::IntLit(c)) => match cmp_op {
                    OmegaBinOp::Ge => tighten_lo(lo_bounds, v, *c),
                    OmegaBinOp::Gt => tighten_lo(lo_bounds, v, c.saturating_add(1)),
                    OmegaBinOp::Le => tighten_hi(hi_bounds, v, *c),
                    OmegaBinOp::Lt => tighten_hi(hi_bounds, v, c.saturating_sub(1)),
                    _ => {}
                },
                (OmegaExpr::IntLit(c), OmegaExpr::Var(v)) => match cmp_op {
                    OmegaBinOp::Le => tighten_lo(lo_bounds, v, *c),
                    OmegaBinOp::Lt => tighten_lo(lo_bounds, v, c.saturating_add(1)),
                    OmegaBinOp::Ge => tighten_hi(hi_bounds, v, *c),
                    OmegaBinOp::Gt => tighten_hi(hi_bounds, v, c.saturating_sub(1)),
                    _ => {}
                },
                _ => {}
            }
        }
        _ => {}
    }
}

fn negate_cmp(op: OmegaBinOp) -> Option<OmegaBinOp> {
    match op {
        OmegaBinOp::Lt => Some(OmegaBinOp::Ge),
        OmegaBinOp::Le => Some(OmegaBinOp::Gt),
        OmegaBinOp::Gt => Some(OmegaBinOp::Le),
        OmegaBinOp::Ge => Some(OmegaBinOp::Lt),
        OmegaBinOp::Eq => Some(OmegaBinOp::Ne),
        OmegaBinOp::Ne => Some(OmegaBinOp::Eq),
        _ => None,
    }
}

fn to_pascal_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut cap_next = true;
    for ch in name.chars() {
        if ch == '_' {
            cap_next = true;
        } else if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "Step".to_string()
    } else {
        out
    }
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;
    use crate::spine_design_dst_verifier::verify_and_simulate_design_spine;
    use crate::vm_full_compiler::VmVal;

    #[test]
    fn vault_six_line_omega_elaborates_verifies_builds_and_passes_dst() {
        let omega = r#"
Vault:
  buyer = 100, seller = 0
  always buyer >= 0
  keep buyer + seller
  never buyer < 0

  pay(amt) when 0 < amt <= buyer:
    buyer -= amt
    seller += amt
"#;
        let report = elaborate_omega_to_core(omega).expect("Vault Omega must elaborate");
        assert_eq!(report.entities_elaborated, 1);
        assert_eq!(report.chained_inequalities_desugared, 1);
        assert_eq!(report.operators_auto_checked, 2);
        assert_eq!(report.inferred_param_types, 1);
        assert!(report.canonical_core_source.contains("design Vault {"));
        assert!(report.canonical_core_source.contains("state buyer: Int = 100;"));
        assert!(report.canonical_core_source.contains("state seller: Int = 0;"));
        assert!(report.canonical_core_source.contains("on Pay(amt: Int) when 0 < amt && amt <= buyer"));
        assert!(report.canonical_core_source.contains("buyer = buyer -? amt;"));
        assert!(report.canonical_core_source.contains("seller = seller +? amt;"));
        assert!(report.canonical_core_source.contains("spec must buyer >= 0;"));
        assert!(report.canonical_core_source.contains("spec conserves buyer + seller;"));
        assert!(report.canonical_core_source.contains("spec forbid buyer < 0;"));
        assert!(report.field_intervals.contains(&("Vault.buyer".to_string(), 0, 100)));
        assert!(report.field_intervals.contains(&("Vault.seller".to_string(), 0, 100)));

        let build = spine_build_source("omega_vault", "vault.gift", &report.canonical_core_source)
            .expect("elaborated Vault must pass Stages 0-6A");
        assert_eq!(build.check_report.wall2_designs_verified, 1);
        assert!(build.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]"));

        let dst = verify_and_simulate_design_spine("vault.gift", &report.canonical_core_source, 8, 50)
            .expect("elaborated Vault must pass multi-seed DST");
        assert_eq!(dst.designs_simulated, 1);
        assert!(dst.all_invariants_held);
        assert_eq!(dst.check_report.wall2_designs_verified, 1);
    }

    #[test]
    fn tier_bonus_infers_string_param_and_executes_on_vm() {
        let omega = r#"
tier_bonus(tier) =
  when tier == "vip": 250
  else when tier != "blocked": 100
  else: 0

main() = tier_bonus("vip") + tier_bonus("regular") + tier_bonus("blocked")
"#;
        let (report, build, run) =
            compile_and_run_omega(omega, "main").expect("tier_bonus Omega must compile and run");
        assert_eq!(report.rules_elaborated, 2);
        assert_eq!(report.inferred_param_types, 1);
        assert_eq!(report.operators_auto_checked, 2);
        assert!(report.canonical_core_source.contains("fn tier_bonus(tier: String) -> Int"));
        assert!(build.rust_artifact.lib_rs.contains("#![forbid(unsafe_code)]"));
        // 250 + 100 + 0 = 350
        assert_eq!(run.value, VmVal::Int(350));
        assert!(run.fuel_used <= run.wcf_upper);
    }

    #[test]
    fn fee_chained_inequality_and_all_five_arithmetic_ops_execute_on_vm() {
        let omega = r#"
fee(x, y) =
  s = x + y
  q = s / 2
  r = s % 2
  scaled = q * 3 - r
  when 10 < scaled <= 100: scaled
  else: 0

main() = fee(15, 20)
"#;
        let (report, _build, run) =
            compile_and_run_omega(omega, "main").expect("fee Omega must compile and run");
        assert_eq!(report.rules_elaborated, 2);
        assert_eq!(report.inferred_param_types, 2);
        assert_eq!(report.chained_inequalities_desugared, 1);
        assert_eq!(report.operators_auto_checked, 5);
        assert!(report.canonical_core_source.contains("let s = x +? y;"));
        assert!(report.canonical_core_source.contains("let q = s /? 2;"));
        assert!(report.canonical_core_source.contains("let r = s %? 2;"));
        assert!(report.canonical_core_source.contains("let scaled = q *? 3 -? r;"));
        assert!(report.canonical_core_source.contains("if 10 < scaled && scaled <= 100"));
        // s=35, q=17, r=1, scaled=50 -> in (10, 100] -> 50
        assert_eq!(run.value, VmVal::Int(50));
    }

    #[test]
    fn port_and_bind_audit_log_elaborates_and_runs_on_vm() {
        let omega = r#"
unit USD, EUR, kg

port Audit:
  log(code: Int) -> Int

bind Audit:
  log(code) = code + 10

main() = Audit.log(25)
"#;
        let (report, build, run) =
            compile_and_run_omega(omega, "main").expect("Audit port/bind Omega must compile and run");
        assert_eq!(report.units_declared, vec!["USD", "EUR", "kg"]);
        assert_eq!(report.ports_elaborated, 1);
        assert_eq!(report.rules_elaborated, 1);
        assert_eq!(report.inferred_param_types, 1);
        assert_eq!(report.operators_auto_checked, 1);
        assert!(report.canonical_core_source.contains("effect Audit {"));
        assert!(report.canonical_core_source.contains("handle Audit {"));
        assert!(report.canonical_core_source.contains("perform Audit.log(25)"));
        assert!(build.rust_artifact.lib_rs.contains("pub fn _handle_audit_log"));
        assert_eq!(run.value, VmVal::Int(35));
    }

    #[test]
    fn pure_record_and_enum_entities_elaborate_and_compile() {
        let omega = r#"
Point: x: Int, y: Int
Status = Pending | Settled | Reversed

manhattan(p: Point) = p.x + p.y

main() =
  pt = Point { x: 14, y: 28 }
  manhattan(pt)
"#;
        let (report, build, run) =
            compile_and_run_omega(omega, "main").expect("Record & Enum Omega must compile and run");
        assert_eq!(report.entities_elaborated, 2);
        assert!(report.canonical_core_source.contains("type Point = { x: Int, y: Int };"));
        assert!(
            report
                .canonical_core_source
                .contains("type Status = Pending | Settled | Reversed;")
        );
        assert!(build.rust_artifact.lib_rs.contains("pub struct Point"));
        assert!(build.rust_artifact.lib_rs.contains("pub enum Status"));
        assert_eq!(run.value, VmVal::Int(42));
    }

    #[test]
    fn call_site_parameter_type_inference_propagates_bool_and_string() {
        let omega = r#"
choose(flag, label) =
  when flag && label == "go": 99
  else: 1

main() = choose(true, "go") + choose(false, "stop")
"#;
        let (report, _build, run) =
            compile_and_run_omega(omega, "main").expect("Bool+String inference must compile and run");
        assert!(
            report
                .canonical_core_source
                .contains("fn choose(flag: Bool, label: String) -> Int")
        );
        assert_eq!(report.inferred_param_types, 2);
        assert_eq!(run.value, VmVal::Int(100));
    }

    #[test]
    fn triple_chained_inequality_desugars_into_conjunction_and_runs() {
        let omega = r#"
in_order(a, b, c) =
  when 0 < a <= b < c: 1
  else: 0

main() = in_order(1, 5, 10) * 10 + in_order(5, 3, 10)
"#;
        let (report, _build, run) =
            compile_and_run_omega(omega, "main").expect("triple chained inequality must run");
        assert_eq!(report.chained_inequalities_desugared, 1);
        assert!(
            report
                .canonical_core_source
                .contains("if 0 < a && a <= b && b < c")
        );
        assert_eq!(run.value, VmVal::Int(10));
    }

    #[test]
    fn unbound_port_propagates_with_effect_row_through_spine_build() {
        let omega = r#"
port Net:
  fetch(id: Int) -> Int

load(id) = Net.fetch(id) + 1
pipeline(x) = load(x) * 2
"#;
        let report = elaborate_omega_to_core(omega).expect("unbound port Omega must elaborate");
        assert_eq!(report.ports_elaborated, 1);
        assert!(report.canonical_core_source.contains("fn load(id: Int) -> Int with Net"));
        assert!(report.canonical_core_source.contains("fn pipeline(x: Int) -> Int with Net"));
        assert!(report.canonical_core_source.contains("perform Net.fetch(id)"));

        let build = spine_build_source("omega_net", "net.gift", &report.canonical_core_source)
            .expect("unbound port with transitive effect row must pass Stages 0-6A");
        assert!(build.rust_artifact.lib_rs.contains("pub trait NetEffect"));
    }

    #[test]
    fn multi_transition_escrow_entity_passes_wall2_and_dst() {
        let omega = r#"
Escrow:
  buyer = 200
  escrow = 0
  seller = 0
  always buyer >= 0
  always escrow >= 0
  always seller >= 0
  keep buyer + escrow + seller

  lock(amt) when 0 < amt <= buyer:
    buyer -= amt
    escrow += amt

  release(amt) when 0 < amt <= escrow:
    escrow -= amt
    seller += amt
"#;
        let report = elaborate_omega_to_core(omega).expect("Escrow Omega must elaborate");
        assert_eq!(report.entities_elaborated, 1);
        assert_eq!(report.chained_inequalities_desugared, 2);
        assert_eq!(report.operators_auto_checked, 4);
        assert_eq!(report.inferred_param_types, 2);
        assert!(report.field_intervals.contains(&("Escrow.buyer".to_string(), 0, 200)));
        assert!(report.field_intervals.contains(&("Escrow.escrow".to_string(), 0, 200)));
        assert!(report.field_intervals.contains(&("Escrow.seller".to_string(), 0, 200)));

        let dst = verify_and_simulate_design_spine("escrow.gift", &report.canonical_core_source, 8, 60)
            .expect("Escrow must pass Wall 2 and DST");
        assert_eq!(dst.designs_simulated, 1);
        assert!(dst.all_invariants_held);
        assert_eq!(dst.check_report.wall2_designs_verified, 1);
    }

    #[test]
    fn nested_port_calls_and_local_bindings_execute_deterministically() {
        let omega = r#"
port Audit:
  log(code: Int) -> Int

bind Audit:
  log(code) = code + 10

main() =
  a = Audit.log(5)
  b = Audit.log(Audit.log(5))
  a + b
"#;
        let (report, _build, run) =
            compile_and_run_omega(omega, "main").expect("nested Audit.log must compile and run");
        assert!(report.canonical_core_source.contains("let a = perform Audit.log(5);"));
        assert!(
            report
                .canonical_core_source
                .contains("let b = perform Audit.log(perform Audit.log(5));")
        );
        // a = 15, b = 25 -> 40
        assert_eq!(run.value, VmVal::Int(40));
    }

    #[test]
    fn weak_vault_guard_in_omega_is_caught_by_stage5_wall2() {
        let weak_omega = r#"
WeakVault:
  buyer = 100, seller = 0
  always buyer >= 0
  keep buyer + seller

  pay(amt) when amt > 0:
    buyer -= amt
    seller += amt
"#;
        let report = elaborate_omega_to_core(weak_omega).expect("syntax elaboration succeeds");
        let diags = spine_build_source("weak_vault", "weak.gift", &report.canonical_core_source)
            .expect_err("Stage 5 Wall 2 must reject underflowing debit");
        assert!(
            diags
                .iter()
                .any(|d| d.code == "E-VER-NONNEG-VIOLATED" && d.witness.is_some()),
            "expected E-VER-NONNEG-VIOLATED with counterexample witness, got: {diags:?}"
        );
    }

    #[test]
    fn elaboration_is_deterministic_and_reports_clean_errors() {
        let omega = r#"
fee(x, y) = (x + y) / 2
main() = fee(10, 30)
"#;
        let r1 = elaborate_omega_to_core(omega).expect("first pass must succeed");
        let r2 = elaborate_omega_to_core(omega).expect("second pass must succeed");
        assert_eq!(r1, r2);

        let (_, _, run) = compile_and_run_omega(omega, "main").expect("fee(10, 30) must run");
        assert_eq!(run.value, VmVal::Int(20));

        let err = elaborate_omega_to_core("bad(x) = when x > 0: 1\n")
            .expect_err("when without else must fail cleanly");
        assert!(err.contains("else"), "expected clear error about missing else, got: {err}");
    }

    #[test]
    fn dual_mode_brace_and_indent_vault_elaborate_byte_identically() {
        let indent_omega = r#"
Vault:
  buyer = 100, seller = 0
  always buyer >= 0
  keep buyer + seller
  never buyer < 0

  pay(amt) when 0 < amt <= buyer:
    buyer -= amt
    seller += amt
"#;
        let brace_single_line = "Vault { buyer = 100, seller = 0; always buyer >= 0; keep buyer + seller; never buyer < 0; pay(amt) when 0 < amt <= buyer { buyer -= amt; seller += amt } }";
        let brace_jagged_indent = r#"
    Vault {
buyer = 100, seller = 0
        always buyer >= 0
  keep buyer + seller
      never buyer < 0
pay(amt) when 0 < amt <= buyer {
      buyer -= amt
seller += amt
}
    }
"#;
        let r_indent = elaborate_omega_to_core(indent_omega).expect("indent Vault must elaborate");
        let r_single =
            elaborate_omega_to_core(brace_single_line).expect("single-line brace Vault must elaborate");
        let r_jagged =
            elaborate_omega_to_core(brace_jagged_indent).expect("jagged brace Vault must elaborate");

        assert_eq!(r_indent.canonical_core_source, r_single.canonical_core_source);
        assert_eq!(r_indent.canonical_core_source, r_jagged.canonical_core_source);
        assert_eq!(r_indent.field_intervals, r_single.field_intervals);
    }

    #[test]
    fn dual_mode_brace_and_indent_rule_port_bind_elaborate_byte_identically() {
        let indent_omega = r#"
port Audit:
  log(code: Int) -> Int

bind Audit:
  log(code) = code + 10

fee(x, y) =
  s = x + y
  when 10 < s <= 100: s
  else: 0

main() = Audit.log(fee(15, 20))
"#;
        let brace_omega = r#"
port Audit { log(code: Int) -> Int }
bind Audit {
log(code) = {
    code + 10
}
}
fee(x, y) = {
s = x + y
    when 10 < s <= 100 {
  s
    } else {
        0
    }
}
main() = { Audit.log(fee(15, 20)) }
"#;
        let r_indent = elaborate_omega_to_core(indent_omega).expect("indent rule/port/bind");
        let r_brace = elaborate_omega_to_core(brace_omega).expect("brace rule/port/bind");
        assert_eq!(r_indent.canonical_core_source, r_brace.canonical_core_source);

        let (_, _, run) = compile_and_run_omega(brace_omega, "main")
            .expect("brace rule/port/bind must compile and run on gift-vm");
        assert_eq!(run.value, VmVal::Int(45));
    }

    #[test]
    fn match_expression_brace_and_indent_elaborate_identically_and_execute_on_vm_and_rust0() {
        let brace_omega = r#"
Status = Pending | Settled | Reversed

status_score(s) = match s {
  Pending => 10,
  Settled => 50,
  Reversed => 0,
}

main() = status_score(Status.Pending) + status_score(Status.Settled) + status_score(Status.Reversed)
"#;
        let indent_omega = r#"
Status = Pending | Settled | Reversed

status_score(s) =
  match s:
    Pending => 10
    Settled => 50
    Reversed => 0

main() = status_score(Status.Pending) + status_score(Status.Settled) + status_score(Status.Reversed)
"#;
        let r_brace = elaborate_omega_to_core(brace_omega).expect("brace match must elaborate");
        let r_indent = elaborate_omega_to_core(indent_omega).expect("indent match must elaborate");
        assert_eq!(r_brace.canonical_core_source, r_indent.canonical_core_source);
        assert!(r_brace.canonical_core_source.contains("fn status_score(s: Status) -> Int"));
        assert!(r_brace.canonical_core_source.contains("Status.Pending => 10,"));
        assert!(r_brace.canonical_core_source.contains("Status.Settled => 50,"));
        assert!(r_brace.canonical_core_source.contains("Status.Reversed => 0,"));

        let (_rep, build, run) =
            compile_and_run_omega(brace_omega, "main").expect("match Omega must compile and run");
        assert!(build.rust_artifact.lib_rs.contains("match s"));
        assert_eq!(run.value, VmVal::Int(60));
    }

    #[test]
    fn match_wildcard_expands_to_remaining_variants_and_runs() {
        let omega = r#"
Status = Pending | Settled | Reversed

is_settled(s) = match s {
  Settled => 1,
  _ => 0,
}

main() = is_settled(Status.Settled) * 10 + is_settled(Status.Pending) + is_settled(Status.Reversed)
"#;
        let (report, _build, run) =
            compile_and_run_omega(omega, "main").expect("wildcard match must compile and run");
        assert!(report.canonical_core_source.contains("Status.Settled => 1,"));
        assert!(report.canonical_core_source.contains("Status.Pending => 0,"));
        assert!(report.canonical_core_source.contains("Status.Reversed => 0,"));
        assert_eq!(run.value, VmVal::Int(10));
    }

    #[test]
    fn unit_declarations_preserve_valid_units_and_reject_invalid_names() {
        let ok = elaborate_omega_to_core("unit USD, EUR\nmain() = 1\n")
            .expect("valid unit declaration must succeed");
        assert_eq!(ok.units_declared, vec!["USD", "EUR"]);
        assert!(ok.canonical_core_source.contains("// unit USD, EUR"));

        let kw_err = elaborate_omega_to_core("unit USD, when\n")
            .expect_err("reserved keyword unit name must fail");
        assert!(kw_err.contains("reserved Gift Omega keyword"));

        let dup_err = elaborate_omega_to_core("unit USD, USD\n")
            .expect_err("duplicate unit name must fail");
        assert!(dup_err.contains("duplicate unit name"));

        let bad_err = elaborate_omega_to_core("unit 123USD\n")
            .expect_err("invalid identifier unit name must fail");
        assert!(bad_err.contains("invalid unit name"));
    }

    #[test]
    fn decide_holes_recorded_with_exact_line_and_enclosing_symbol_without_panicking() {
        let omega = "\
Vault {
  buyer = 100
  limit = decide(\"max daily limit\")
  always buyer >= 0
  pay(amt) when decide {
    buyer -= amt
  }
}

fee(x) = when x > 0 { decide } else { 0 }
";
        let report = elaborate_omega_to_core(omega).expect("decide holes must elaborate cleanly");
        assert_eq!(report.decide_holes.len(), 3);

        assert_eq!(report.decide_holes[0].omega_line, 3);
        assert_eq!(report.decide_holes[0].enclosing_symbol, "Vault.limit");
        assert_eq!(report.decide_holes[0].detail, "max daily limit");

        assert_eq!(report.decide_holes[1].omega_line, 5);
        assert_eq!(report.decide_holes[1].enclosing_symbol, "Vault.pay");

        assert_eq!(report.decide_holes[2].omega_line, 10);
        assert_eq!(report.decide_holes[2].enclosing_symbol, "fee");
    }

    #[test]
    fn bidirectional_line_map_maps_core_lines_back_to_exact_omega_lines() {
        let omega = "\
// line 1 comment
Vault {
  buyer = 100
  seller = 0
  always buyer >= 0
  keep buyer + seller
  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}
";
        let report = elaborate_omega_to_core(omega).expect("Vault must elaborate");
        assert!(!report.line_map.is_empty());

        let core_lines: Vec<&str> = report.canonical_core_source.lines().collect();
        let find_core_line = |needle: &str| -> usize {
            core_lines
                .iter()
                .position(|l| l.contains(needle))
                .map(|i| i + 1)
                .unwrap_or_else(|| panic!("missing `{needle}` in core:\n{}", report.canonical_core_source))
        };

        let design_core = find_core_line("design Vault {");
        let buyer_core = find_core_line("state buyer: Int = 100;");
        let seller_core = find_core_line("state seller: Int = 0;");
        let pay_core = find_core_line("on Pay(amt: Int)");
        let debit_core = find_core_line("buyer = buyer -? amt;");
        let credit_core = find_core_line("seller = seller +? amt;");
        let must_core = find_core_line("spec must buyer >= 0;");
        let keep_core = find_core_line("spec conserves buyer + seller;");

        assert_eq!(report.map_core_line_to_omega(design_core), Some(2));
        assert_eq!(report.map_core_line_to_omega(buyer_core), Some(3));
        assert_eq!(report.map_core_line_to_omega(seller_core), Some(4));
        assert_eq!(report.map_core_line_to_omega(pay_core), Some(7));
        assert_eq!(report.map_core_line_to_omega(debit_core), Some(8));
        assert_eq!(report.map_core_line_to_omega(credit_core), Some(9));
        assert_eq!(report.map_core_line_to_omega(must_core), Some(5));
        assert_eq!(report.map_core_line_to_omega(keep_core), Some(6));
        assert!(report.map_omega_line_to_core(8).contains(&debit_core));
        assert_eq!(report.map_core_line_to_omega(0), None);
    }
}
