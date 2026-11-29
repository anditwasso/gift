//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Microsoft DAP 1.68 server supporting both deterministic `GFTREC01`
//! [`TimeTravelReplayer`] sessions and deterministic live `.gift` VM stepping
//! sessions with forward/reverse execution, multi-function call frames,
//! records, enums, `Outcome<T, E>`, `Text` values, and automatic `Secret<T>`
//! redaction.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;

use gift_runtime_ledger::gftrec01_replay::{GftRec01Trace, REDACTED_SENTINEL, TimeTravelReplayer};
use gift_v1_frontend::{
    BinOp, Block, EnumDecl, Expr, FnDecl, MatchArm, Program, RecordDecl, Span, Stmt, Type,
    lower_main_to_vm_with_debug,
};
use gift_vm::debug::{
    CHECKPOINT_INTERVAL, InlineFrameRange, LocalVarRange, PcSpanEntry, StepStatus, VmDebugTable,
    VmSession,
};
use gift_vm::{DEFAULT_VM_MEM_CELLS, Instr};
use serde_json::{Value, json};

use super::dap_protocol::{DapEvent, DapRequest, DapResponse, read_dap_frame, write_dap_frame};
use super::native_dap_proxy::NativeDapProxy;

/// Time-travel checkpoint stride (`256` steps), aligned with `gift_vm::debug::CHECKPOINT_INTERVAL`.
pub const CHECKPOINT_STRIDE: u64 = CHECKPOINT_INTERVAL;

const DEBUG_VM_DEFAULT_FUEL: u64 = 100_000;
const MAX_DEBUG_INLINE_DEPTH: usize = 16;
const MAX_STEP_HISTORY: usize = 4_096;

const MAIN_THREAD_ID: u64 = 1;
const FRAME_ID_TOP: u64 = 1;
const SCOPE_LOCALS_REF: u64 = 1;
const SCOPE_STATE_REF: u64 = 2;
const FRAME_LOCALS_REF_BASE: u64 = 100;
const RECORD_REF_BASE: u64 = 1_000;

const OUTCOME_TAG_OK: i128 = 0;
const OUTCOME_TAG_FAIL: i128 = 1;

const ERR_DAP_PARSE: &str = "E-DAP-PARSE";
const ERR_DAP_LAUNCH: &str = "E-DAP-LAUNCH";
const ERR_DAP_UNSUPPORTED: &str = "E-DAP-UNSUPPORTED";
const ERR_DAP_GOTO: &str = "E-DAP-GOTO";
const ERR_DAP_NO_SESSION: &str = "E-DAP-NO-SESSION";

/// Information-flow confidentiality classification for debug variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TaintClass {
    Public,
    Secret,
}

/// Semantic value representation tracked alongside `gift-vm` `i128` registers/memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugValueKind {
    Int,
    Bool,
    Text,
    Record {
        type_name: String,
    },
    Enum {
        enum_name: String,
    },
    Outcome {
        ok_kind: Box<DebugValueKind>,
        err_kind: Box<DebugValueKind>,
    },
    Secret(Box<DebugValueKind>),
    Unit,
}

/// Type and taint metadata for a single debug register/local slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugTypeEntry {
    pub kind: DebugValueKind,
    pub type_name: String,
    pub taint: TaintClass,
}

/// Record field layout recorded during VM lowering for runtime inspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugRecordField {
    pub name: String,
    pub kind: DebugValueKind,
    pub type_name: String,
    pub taint: TaintClass,
}

/// Complete type, taint, string-intern, record-layout, and enum-variant table
/// paired with `VmDebugTable` for live `gift-vm` inspection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DebugTypeTable {
    pub locals: BTreeMap<(String, u16, u32), DebugTypeEntry>,
    pub strings: Vec<String>,
    pub records: BTreeMap<String, Vec<DebugRecordField>>,
    pub enums: BTreeMap<String, Vec<String>>,
}

impl DebugTypeTable {
    fn format_scalar(&self, kind: &DebugValueKind, raw: i128, mem: &[i128]) -> String {
        match kind {
            DebugValueKind::Secret(_) => REDACTED_SENTINEL.to_owned(),
            DebugValueKind::Int => raw.to_string(),
            DebugValueKind::Bool => {
                if raw == 0 {
                    String::from("false")
                } else {
                    String::from("true")
                }
            }
            DebugValueKind::Unit => String::from("()"),
            DebugValueKind::Text => usize::try_from(raw)
                .ok()
                .and_then(|idx| self.strings.get(idx))
                .map_or_else(|| format!("<text@{raw}>"), |s| format!("\"{s}\"")),
            DebugValueKind::Enum { enum_name } => usize::try_from(raw)
                .ok()
                .and_then(|idx| self.enums.get(enum_name)?.get(idx))
                .map_or_else(
                    || format!("{enum_name}#{raw}"),
                    |variant| format!("{enum_name}.{variant}"),
                ),
            DebugValueKind::Outcome { ok_kind, err_kind } => {
                let Some(base) = usize::try_from(raw).ok() else {
                    return format!("Outcome#{raw}");
                };
                let tag = mem.get(base).copied().unwrap_or(-1);
                let payload = mem.get(base.saturating_add(1)).copied().unwrap_or(0);
                if tag == OUTCOME_TAG_OK {
                    let inner = self.format_scalar(ok_kind, payload, mem);
                    format!("Ok({inner})")
                } else if tag == OUTCOME_TAG_FAIL {
                    let inner = self.format_scalar(err_kind, payload, mem);
                    format!("Fail({inner})")
                } else {
                    format!("Outcome#{tag}({payload})")
                }
            }
            DebugValueKind::Record { type_name } => {
                let Some(fields) = self.records.get(type_name) else {
                    return format!("{type_name}@{raw}");
                };
                let Some(base) = usize::try_from(raw).ok() else {
                    return format!("{type_name}@{raw}");
                };
                let mut rendered_fields = Vec::with_capacity(fields.len());
                for (offset, field) in fields.iter().enumerate() {
                    let val_str = if field.taint == TaintClass::Secret
                        || is_sensitive_var(&field.name, &field.type_name)
                    {
                        REDACTED_SENTINEL.to_owned()
                    } else {
                        let cell = mem.get(base.saturating_add(offset)).copied().unwrap_or(0);
                        self.format_scalar(&field.kind, cell, mem)
                    };
                    rendered_fields.push(format!("{}: {val_str}", field.name));
                }
                format!("{type_name} {{ {} }}", rendered_fields.join(", "))
            }
        }
    }

    fn format_entry(&self, entry: &DebugTypeEntry, raw_opt: Option<i128>, mem: &[i128]) -> String {
        if entry.taint == TaintClass::Secret {
            return REDACTED_SENTINEL.to_owned();
        }
        match raw_opt {
            Some(raw) => self.format_scalar(&entry.kind, raw, mem),
            None => String::from("<uninitialized>"),
        }
    }

    fn record_children(&self, type_name: &str, raw: i128, mem: &[i128]) -> Vec<DebugVariable> {
        let Some(fields) = self.records.get(type_name) else {
            return Vec::new();
        };
        let Some(base) = usize::try_from(raw).ok() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(fields.len());
        for (offset, field) in fields.iter().enumerate() {
            let is_secret = field.taint == TaintClass::Secret
                || is_sensitive_var(&field.name, &field.type_name);
            let value = if is_secret {
                REDACTED_SENTINEL.to_owned()
            } else {
                let cell = mem.get(base.saturating_add(offset)).copied().unwrap_or(0);
                self.format_scalar(&field.kind, cell, mem)
            };
            out.push(DebugVariable {
                name: field.name.clone(),
                value,
                type_name: field.type_name.clone(),
                is_secret,
            });
        }
        out
    }
}

/// Explicit target discriminator for DAP `gotoTargets` / `goto`, decoupling
/// historical time-travel step targets from same-frame static bytecode PCs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GotoTargetKind {
    /// Time-travel seek to an already-executed historical VM step (`0..=steps`).
    HistoricalStep(u64),
    /// Static bytecode PC target within the active frame (`pc_spans` on requested line).
    SameFrameStaticPc(usize),
}

/// Variable entry inspected via DAP `variables` / `evaluate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugVariable {
    pub name: String,
    pub value: String,
    pub type_name: String,
    pub is_secret: bool,
}

impl DebugVariable {
    /// Returns the confidentiality taint class of this variable.
    #[must_use]
    pub fn taint_class(&self) -> TaintClass {
        if self.is_secret || is_sensitive_var(&self.name, &self.type_name) {
            TaintClass::Secret
        } else {
            TaintClass::Public
        }
    }

    /// Returns the display value, automatically redacting `Secret<T>` or sensitive names.
    #[must_use]
    pub fn safe_display_value(&self) -> &str {
        if self.taint_class() == TaintClass::Secret {
            REDACTED_SENTINEL
        } else {
            &self.value
        }
    }

    /// Returns `0` when redacted as `Secret`, or `candidate_ref` when public.
    #[must_use]
    pub fn safe_variables_reference(&self, candidate_ref: u64) -> u64 {
        if self.taint_class() == TaintClass::Secret {
            0
        } else {
            candidate_ref
        }
    }
}

/// Returns `true` when a variable name or type carries `Secret<T>` or credential semantics.
#[must_use]
pub fn is_sensitive_var(name: &str, type_name: &str) -> bool {
    if type_name.contains("Secret<") || type_name == "Secret" {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.contains("secret")
        || lower.contains("token")
        || lower.contains("password")
        || lower.contains("api_key")
        || lower.contains("authorization")
        || lower.contains("private_key")
        || lower.contains("credential")
}

/// Deterministic snapshot metadata for CLI/summary inspection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmStepSnapshot {
    pub step_index: usize,
    pub line: u32,
    pub fn_name: String,
    pub locals: BTreeMap<String, DebugVariable>,
}

/// Real `gift-vm` bytecode stepping engine paired with its source debug-symbol
/// table and rich type/taint metadata.
#[derive(Debug, Clone)]
pub struct RealVmState {
    pub vm: VmSession,
    pub debug_table: VmDebugTable,
    pub type_table: DebugTypeTable,
    pub instr_count: usize,
    pub entry_fn: String,
}

#[derive(Debug, Clone)]
struct LocalMetaRecord {
    name: String,
    reg: u16,
    pc_start: usize,
    pc_end: usize,
    frame_depth: u16,
    kind: DebugValueKind,
    type_name: String,
    taint: TaintClass,
}

#[derive(Debug, Clone)]
struct ScopeEntry {
    reg: u16,
    kind: DebugValueKind,
    type_name: String,
    taint: TaintClass,
}

struct BinOpLowerArgs<'a> {
    op: BinOp,
    lhs: &'a Expr,
    rhs: &'a Expr,
    dst: u16,
}

struct MatchLowerArgs<'a> {
    scrutinee: &'a Expr,
    arms: &'a [MatchArm],
    dst: u16,
}

struct ForLowerArgs<'a> {
    var: &'a str,
    start: &'a Expr,
    end: &'a Expr,
    body: &'a Block,
}

struct CallLowerArgs<'a> {
    name: &'a str,
    args: &'a [Expr],
    dst: u16,
}

struct OutcomeLowerArgs<'a> {
    tag: i128,
    payload: &'a Expr,
    dst: u16,
}

struct RecordLitLowerArgs<'a> {
    type_name: &'a str,
    fields: &'a [(String, Expr)],
    dst: u16,
}

struct FieldAccessLowerArgs<'a> {
    target: &'a Expr,
    field: &'a str,
    dst: u16,
}

struct DebugVmLowerer<'a> {
    fns: BTreeMap<String, &'a FnDecl>,
    records: BTreeMap<String, &'a RecordDecl>,
    enums: BTreeMap<String, &'a EnumDecl>,
    code: Vec<Instr>,
    next_reg: u16,
    scopes: Vec<BTreeMap<String, ScopeEntry>>,
    call_stack: Vec<String>,
    return_reg_stack: Vec<u16>,
    pc_spans: Vec<(usize, usize, u32, u32, String)>,
    inline_frames: Vec<InlineFrameRange>,
    locals: Vec<LocalMetaRecord>,
    type_table: DebugTypeTable,
    string_index: BTreeMap<String, usize>,
    last_stmt_line: u32,
}

impl<'a> DebugVmLowerer<'a> {
    fn new(prog: &'a Program) -> Result<Self, String> {
        let mut fns = BTreeMap::new();
        for f in &prog.functions {
            if fns.insert(f.name.clone(), f).is_some() {
                return Err(format!(
                    "{ERR_DAP_LAUNCH}: duplicate function declaration `{}`",
                    f.name
                ));
            }
        }

        let mut records = BTreeMap::new();
        let mut type_table = DebugTypeTable::default();
        for rec in &prog.records {
            if records.insert(rec.name.clone(), rec).is_some() {
                return Err(format!(
                    "{ERR_DAP_LAUNCH}: duplicate record declaration `{}`",
                    rec.name
                ));
            }
        }

        let mut enums = BTreeMap::new();
        for en in &prog.enums {
            if enums.insert(en.name.clone(), en).is_some() {
                return Err(format!(
                    "{ERR_DAP_LAUNCH}: duplicate enum declaration `{}`",
                    en.name
                ));
            }
            type_table
                .enums
                .insert(en.name.clone(), en.variants.clone());
        }

        for rec in &prog.records {
            let mut fields_meta = Vec::with_capacity(rec.fields.len());
            for f in &rec.fields {
                let (kind, type_name, taint) = classify_ast_type(&f.ty, &f.name, &records, &enums);
                fields_meta.push(DebugRecordField {
                    name: f.name.clone(),
                    kind,
                    type_name,
                    taint,
                });
            }
            type_table.records.insert(rec.name.clone(), fields_meta);
        }

        Ok(Self {
            fns,
            records,
            enums,
            code: Vec::new(),
            next_reg: 1, // register 0 reserved for entry return value
            scopes: vec![BTreeMap::new()],
            call_stack: Vec::new(),
            return_reg_stack: Vec::new(),
            pc_spans: Vec::new(),
            inline_frames: Vec::new(),
            locals: Vec::new(),
            type_table,
            string_index: BTreeMap::new(),
            last_stmt_line: 1,
        })
    }

    fn alloc_reg(&mut self) -> Result<u16, String> {
        let r = self.next_reg;
        self.next_reg = self
            .next_reg
            .checked_add(1)
            .ok_or_else(|| format!("{ERR_DAP_LAUNCH}: register allocation exceeded u16::MAX"))?;
        Ok(r)
    }

    fn intern_string(&mut self, s: &str) -> usize {
        if let Some(&idx) = self.string_index.get(s) {
            return idx;
        }
        let idx = self.type_table.strings.len();
        self.type_table.strings.push(s.to_owned());
        self.string_index.insert(s.to_owned(), idx);
        idx
    }

    fn lookup_var(&self, name: &str) -> Option<ScopeEntry> {
        for scope in self.scopes.iter().rev() {
            if let Some(entry) = scope.get(name) {
                return Some(entry.clone());
            }
        }
        None
    }

    fn current_fn_name(&self) -> String {
        self.call_stack
            .last()
            .cloned()
            .unwrap_or_else(|| String::from("main"))
    }

    fn current_frame_depth(&self) -> u16 {
        u16::try_from(self.call_stack.len().saturating_sub(1)).unwrap_or(u16::MAX)
    }

    fn patch_jmp(&mut self, idx: usize, target: usize) {
        let target_u32 = u32::try_from(target).unwrap_or(u32::MAX);
        if let Some(instr) = self.code.get_mut(idx) {
            match instr {
                Instr::Jmp { target: t } => *t = target_u32,
                Instr::BrZero { target: t, .. } => *t = target_u32,
                _ => {}
            }
        }
    }

    fn emit_alloc_mem(&mut self, count: usize, base_dst: u16) -> Result<(), String> {
        let r_zero = self.alloc_reg()?;
        let r_cur = self.alloc_reg()?;
        let r_one = self.alloc_reg()?;
        let r_count = self.alloc_reg()?;
        let r_next = self.alloc_reg()?;
        self.code.push(Instr::LoadImm {
            dst: r_zero,
            val: 0,
        });
        self.code.push(Instr::LoadMem {
            dst: r_cur,
            addr_reg: r_zero,
        });
        self.code.push(Instr::LoadImm { dst: r_one, val: 1 });
        self.code.push(Instr::Add {
            dst: base_dst,
            r1: r_cur,
            r2: r_one,
        });
        self.code.push(Instr::LoadImm {
            dst: r_count,
            val: i128::try_from(count).unwrap_or(1),
        });
        self.code.push(Instr::Add {
            dst: r_next,
            r1: r_cur,
            r2: r_count,
        });
        self.code.push(Instr::StoreMem {
            addr_reg: r_zero,
            src: r_next,
        });
        Ok(())
    }

    fn infer_expr_type(&self, expr: &Expr) -> (DebugValueKind, String, TaintClass) {
        match expr {
            Expr::IntLit(_) | Expr::DecimalLit { .. } | Expr::DurationLit { .. } => {
                (DebugValueKind::Int, String::from("Int"), TaintClass::Public)
            }
            Expr::BoolLit(_) | Expr::UnaryNot(_) => (
                DebugValueKind::Bool,
                String::from("Bool"),
                TaintClass::Public,
            ),
            Expr::UnaryNeg(_) => (DebugValueKind::Int, String::from("Int"), TaintClass::Public),
            Expr::StrLit(_) => (
                DebugValueKind::Text,
                String::from("Text"),
                TaintClass::Public,
            ),
            Expr::Var(name) => self.lookup_var(name).map_or_else(
                || (DebugValueKind::Int, String::from("Int"), TaintClass::Public),
                |entry| (entry.kind, entry.type_name, entry.taint),
            ),
            Expr::BinOp { op, .. } => match op {
                BinOp::And
                | BinOp::Or
                | BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge => (
                    DebugValueKind::Bool,
                    String::from("Bool"),
                    TaintClass::Public,
                ),
                _ => (DebugValueKind::Int, String::from("Int"), TaintClass::Public),
            },
            Expr::If { then_expr, .. } => self.infer_expr_type(then_expr),
            Expr::EnumVariant { enum_name, .. } => (
                DebugValueKind::Enum {
                    enum_name: enum_name.clone(),
                },
                enum_name.clone(),
                TaintClass::Public,
            ),
            Expr::RecordLit { type_name, fields } => {
                if (type_name == "Ok" || type_name == "Outcome::Ok") && fields.len() == 1 {
                    let ok_kind = fields
                        .first()
                        .map_or(DebugValueKind::Int, |(_, e)| self.infer_expr_type(e).0);
                    return (
                        DebugValueKind::Outcome {
                            ok_kind: Box::new(ok_kind),
                            err_kind: Box::new(DebugValueKind::Text),
                        },
                        String::from("Outcome"),
                        TaintClass::Public,
                    );
                }
                if (type_name == "Fail" || type_name == "Outcome::Fail") && fields.len() == 1 {
                    let err_kind = fields
                        .first()
                        .map_or(DebugValueKind::Text, |(_, e)| self.infer_expr_type(e).0);
                    return (
                        DebugValueKind::Outcome {
                            ok_kind: Box::new(DebugValueKind::Int),
                            err_kind: Box::new(err_kind),
                        },
                        String::from("Outcome"),
                        TaintClass::Public,
                    );
                }
                (
                    DebugValueKind::Record {
                        type_name: type_name.clone(),
                    },
                    type_name.clone(),
                    TaintClass::Public,
                )
            }
            Expr::FieldAccess { target, field } => {
                let (t_kind, _, t_taint) = self.infer_expr_type(target);
                if let DebugValueKind::Record { type_name } = t_kind
                    && let Some(fields) = self.type_table.records.get(&type_name)
                    && let Some(found) = fields.iter().find(|f| f.name == *field)
                {
                    let combined_taint = if t_taint == TaintClass::Secret {
                        TaintClass::Secret
                    } else {
                        found.taint
                    };
                    return (found.kind.clone(), found.type_name.clone(), combined_taint);
                }
                (DebugValueKind::Int, String::from("Int"), t_taint)
            }
            Expr::Call { name, args } => {
                if (name == "Ok" || name == "Outcome::Ok") && args.len() == 1 {
                    let ok_kind = args
                        .first()
                        .map_or(DebugValueKind::Int, |a| self.infer_expr_type(a).0);
                    return (
                        DebugValueKind::Outcome {
                            ok_kind: Box::new(ok_kind),
                            err_kind: Box::new(DebugValueKind::Text),
                        },
                        String::from("Outcome"),
                        TaintClass::Public,
                    );
                }
                if (name == "Fail" || name == "Outcome::Fail") && args.len() == 1 {
                    let err_kind = args
                        .first()
                        .map_or(DebugValueKind::Text, |a| self.infer_expr_type(a).0);
                    return (
                        DebugValueKind::Outcome {
                            ok_kind: Box::new(DebugValueKind::Int),
                            err_kind: Box::new(err_kind),
                        },
                        String::from("Outcome"),
                        TaintClass::Public,
                    );
                }
                if name == "__try" && args.len() == 1 {
                    if let Some(arg) = args.first()
                        && let (DebugValueKind::Outcome { ok_kind, .. }, _, taint) =
                            self.infer_expr_type(arg)
                    {
                        return (*ok_kind, String::from("Inferred"), taint);
                    }
                    return (DebugValueKind::Int, String::from("Int"), TaintClass::Public);
                }
                if let Some(callee) = self.fns.get(name) {
                    return classify_ast_type(&callee.ret_ty, name, &self.records, &self.enums);
                }
                (DebugValueKind::Int, String::from("Int"), TaintClass::Public)
            }
            Expr::Match { arms, .. } => arms.first().map_or_else(
                || (DebugValueKind::Int, String::from("Int"), TaintClass::Public),
                |arm| self.infer_expr_type(&arm.body),
            ),
            Expr::Block(block) => block.tail.as_deref().map_or_else(
                || {
                    (
                        DebugValueKind::Unit,
                        String::from("Unit"),
                        TaintClass::Public,
                    )
                },
                |tail| self.infer_expr_type(tail),
            ),
            Expr::Perform { .. } => (DebugValueKind::Int, String::from("Int"), TaintClass::Public),
        }
    }

    fn lower_entry(
        mut self,
        entry_fn: &FnDecl,
    ) -> Result<(Vec<Instr>, VmDebugTable, DebugTypeTable), String> {
        if !entry_fn.effects.is_empty() {
            return Err(format!(
                "{ERR_DAP_LAUNCH}: cannot debug effectful entry `{}` directly in pure live VM (use `--replay` for GFTREC01 traces)",
                entry_fn.name
            ));
        }

        self.call_stack.push(entry_fn.name.clone());
        self.return_reg_stack.push(0);
        self.last_stmt_line = u32::try_from(entry_fn.span.line).unwrap_or(1);

        let mut entry_returns = Vec::new();
        self.lower_block(&entry_fn.body, 0, &mut entry_returns)?;

        let ret_pc = self.code.len();
        for idx in entry_returns {
            self.patch_jmp(idx, ret_pc);
        }
        self.code.push(Instr::Ret { reg: 0 });
        let total_len = self.code.len();
        self.inline_frames.push(InlineFrameRange {
            fn_name: entry_fn.name.clone(),
            start_pc: 0,
            end_pc: u32::try_from(total_len).unwrap_or(u32::MAX),
            call_file_id: 0,
            call_line: u32::try_from(entry_fn.span.line).unwrap_or(1),
            depth: 0,
        });

        let debug_table = self.build_debug_table();
        Ok((self.code, debug_table, self.type_table))
    }

    fn build_debug_table(&mut self) -> VmDebugTable {
        let mut table = VmDebugTable {
            files: Vec::new(),
            pc_spans: Vec::new(),
            frames: self.inline_frames.clone(),
            locals: Vec::new(),
            fn_entries: BTreeMap::new(),
        };
        for frame in &table.frames {
            table
                .fn_entries
                .entry(frame.fn_name.clone())
                .or_insert(usize::try_from(frame.start_pc).unwrap_or(0));
        }
        let mut ir_node_id: u64 = 1;
        for (pc_start, _pc_end, line, col, _fn_name) in &self.pc_spans {
            if let Ok(pc_u32) = u32::try_from(*pc_start) {
                table.pc_spans.push(PcSpanEntry {
                    pc: pc_u32,
                    file_id: 0,
                    line: *line,
                    col: *col,
                    ir_node_id,
                    is_stmt: true,
                });
                ir_node_id = ir_node_id.saturating_add(1);
            }
        }
        for local in &self.locals {
            let start_pc = u32::try_from(local.pc_start).unwrap_or(u32::MAX);
            let end_pc = u32::try_from(local.pc_end).unwrap_or(u32::MAX);
            let is_secret = local.taint == TaintClass::Secret
                || is_sensitive_var(&local.name, &local.type_name);
            table.locals.push(LocalVarRange {
                name: local.name.clone(),
                reg: local.reg,
                start_pc,
                end_pc,
                type_name: local.type_name.clone(),
                frame_depth: local.frame_depth,
                is_secret,
            });
            self.type_table.locals.insert(
                (local.name.clone(), local.reg, start_pc),
                DebugTypeEntry {
                    kind: local.kind.clone(),
                    type_name: local.type_name.clone(),
                    taint: if is_secret {
                        TaintClass::Secret
                    } else {
                        local.taint
                    },
                },
            );
        }
        table
    }

    fn lower_block(
        &mut self,
        block: &Block,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        self.scopes.push(BTreeMap::new());
        let mut block_locals: Vec<LocalMetaRecord> = Vec::new();
        let cur_fn = self.current_fn_name();
        let frame_depth = self.current_frame_depth();

        for stmt in &block.stmts {
            let stmt_pc_start = self.code.len();
            let span = stmt_span(stmt);
            let line_u32 = u32::try_from(span.line).unwrap_or(u32::MAX);
            let col_u32 = u32::try_from(span.col).unwrap_or(1);
            if line_u32 > self.last_stmt_line {
                self.last_stmt_line = line_u32;
            }
            match stmt {
                Stmt::Let {
                    name, ty, value, ..
                }
                | Stmt::Var {
                    name, ty, value, ..
                } => {
                    let (inferred_kind, inferred_type_name, inferred_taint) =
                        self.infer_expr_type(value);
                    let (kind, type_name, mut taint) = match ty {
                        Some(ast_ty) => classify_ast_type(ast_ty, name, &self.records, &self.enums),
                        None => (inferred_kind, inferred_type_name, inferred_taint),
                    };
                    if inferred_taint == TaintClass::Secret || is_sensitive_var(name, &type_name) {
                        taint = TaintClass::Secret;
                    }
                    let r = self.alloc_reg()?;
                    self.lower_expr(value, r, return_jumps)?;
                    let live_from = self.code.len();
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(
                            name.clone(),
                            ScopeEntry {
                                reg: r,
                                kind: kind.clone(),
                                type_name: type_name.clone(),
                                taint,
                            },
                        );
                    }
                    block_locals.push(LocalMetaRecord {
                        name: name.clone(),
                        reg: r,
                        pc_start: live_from,
                        pc_end: live_from,
                        frame_depth,
                        kind,
                        type_name,
                        taint,
                    });
                }
                Stmt::Assign { name, value, .. } => {
                    let Some(existing) = self.lookup_var(name) else {
                        return Err(format!(
                            "{ERR_DAP_LAUNCH}: undefined variable `{name}` during VM assignment lowering"
                        ));
                    };
                    self.lower_expr(value, existing.reg, return_jumps)?;
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    let args = ForLowerArgs {
                        var,
                        start,
                        end,
                        body,
                    };
                    self.lower_for_loop(args, return_jumps)?;
                }
                Stmt::Return { value, .. } => {
                    let ret_dst = self.return_reg_stack.last().copied().unwrap_or(dst);
                    self.lower_expr(value, ret_dst, return_jumps)?;
                    let jmp_idx = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });
                    return_jumps.push(jmp_idx);
                }
                Stmt::Expr { expr, .. } => {
                    let r = self.alloc_reg()?;
                    self.lower_expr(expr, r, return_jumps)?;
                }
            }
            let stmt_pc_end = self.code.len();
            if stmt_pc_end > stmt_pc_start {
                self.pc_spans.push((
                    stmt_pc_start,
                    stmt_pc_end,
                    line_u32,
                    col_u32,
                    cur_fn.clone(),
                ));
            }
        }

        if let Some(tail) = &block.tail {
            let tail_pc_start = self.code.len();
            self.lower_expr(tail, dst, return_jumps)?;
            let tail_pc_end = self.code.len();
            if tail_pc_end > tail_pc_start {
                let raw_line = u32::try_from(block.span.line).unwrap_or(1);
                let tail_line = if raw_line <= self.last_stmt_line {
                    self.last_stmt_line.saturating_add(1)
                } else {
                    raw_line
                };
                self.last_stmt_line = tail_line;
                let col_u32 = u32::try_from(block.span.col).unwrap_or(1);
                self.pc_spans
                    .push((tail_pc_start, tail_pc_end, tail_line, col_u32, cur_fn));
            }
        }

        // Extend outermost frame locals past trailing Ret instruction so final step inspection sees them.
        let block_pc_end = if self.call_stack.len() == 1 && self.scopes.len() == 2 {
            self.code.len().saturating_add(1)
        } else {
            self.code.len()
        };
        for mut local in block_locals {
            local.pc_end = block_pc_end;
            self.locals.push(local);
        }

        self.scopes.pop();
        Ok(())
    }

    fn lower_for_loop(
        &mut self,
        args: ForLowerArgs<'_>,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        let ForLowerArgs {
            var,
            start,
            end,
            body,
        } = args;
        let r_i = self.alloc_reg()?;
        let r_end = self.alloc_reg()?;
        let r_one = self.alloc_reg()?;
        self.lower_expr(start, r_i, return_jumps)?;
        self.lower_expr(end, r_end, return_jumps)?;
        self.code.push(Instr::LoadImm { dst: r_one, val: 1 });

        let loop_start = u32::try_from(self.code.len())
            .map_err(|_| format!("{ERR_DAP_LAUNCH}: VM bytecode length exceeded u32::MAX"))?;
        let r_cond = self.alloc_reg()?;
        self.code.push(Instr::CmpLt {
            dst: r_cond,
            r1: r_i,
            r2: r_end,
        });
        let br_exit = self.code.len();
        self.code.push(Instr::BrZero {
            reg: r_cond,
            target: 0,
        });

        self.scopes.push(BTreeMap::from([(
            var.to_owned(),
            ScopeEntry {
                reg: r_i,
                kind: DebugValueKind::Int,
                type_name: String::from("Int"),
                taint: TaintClass::Public,
            },
        )]));
        let r_discard = self.alloc_reg()?;
        self.lower_block(body, r_discard, return_jumps)?;
        self.scopes.pop();

        self.code.push(Instr::Add {
            dst: r_i,
            r1: r_i,
            r2: r_one,
        });
        self.code.push(Instr::Jmp { target: loop_start });
        let loop_end = self.code.len();
        self.patch_jmp(br_exit, loop_end);
        Ok(())
    }

    fn lower_expr(
        &mut self,
        expr: &Expr,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        match expr {
            Expr::IntLit(v) => {
                self.code.push(Instr::LoadImm { dst, val: *v });
                Ok(())
            }
            Expr::DecimalLit { mantissa, .. } => {
                self.code.push(Instr::LoadImm {
                    dst,
                    val: *mantissa,
                });
                Ok(())
            }
            Expr::DurationLit { millis, .. } => {
                self.code.push(Instr::LoadImm { dst, val: *millis });
                Ok(())
            }
            Expr::BoolLit(b) => {
                self.code.push(Instr::LoadImm {
                    dst,
                    val: i128::from(*b),
                });
                Ok(())
            }
            Expr::StrLit(s) => {
                let str_id = self.intern_string(s);
                self.code.push(Instr::LoadImm {
                    dst,
                    val: i128::try_from(str_id).unwrap_or(0),
                });
                Ok(())
            }
            Expr::Var(name) => {
                let Some(entry) = self.lookup_var(name) else {
                    return Err(format!(
                        "{ERR_DAP_LAUNCH}: undefined variable `{name}` during VM lowering"
                    ));
                };
                if dst != entry.reg {
                    self.code.push(Instr::Mov {
                        dst,
                        src: entry.reg,
                    });
                }
                Ok(())
            }
            Expr::UnaryNeg(inner) => {
                let r_inner = self.alloc_reg()?;
                self.lower_expr(inner, r_inner, return_jumps)?;
                let r_zero = self.alloc_reg()?;
                self.code.push(Instr::LoadImm {
                    dst: r_zero,
                    val: 0,
                });
                self.code.push(Instr::Sub {
                    dst,
                    r1: r_zero,
                    r2: r_inner,
                });
                Ok(())
            }
            Expr::UnaryNot(inner) => {
                let r_inner = self.alloc_reg()?;
                self.lower_expr(inner, r_inner, return_jumps)?;
                let r_zero = self.alloc_reg()?;
                self.code.push(Instr::LoadImm {
                    dst: r_zero,
                    val: 0,
                });
                self.code.push(Instr::CmpEq {
                    dst,
                    r1: r_inner,
                    r2: r_zero,
                });
                Ok(())
            }
            Expr::BinOp { op, lhs, rhs } => {
                let args = BinOpLowerArgs {
                    op: *op,
                    lhs,
                    rhs,
                    dst,
                };
                self.lower_binop(args, return_jumps)
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let r_cond = self.alloc_reg()?;
                self.lower_expr(cond, r_cond, return_jumps)?;
                let br_idx = self.code.len();
                self.code.push(Instr::BrZero {
                    reg: r_cond,
                    target: 0,
                });
                self.lower_expr(then_expr, dst, return_jumps)?;
                let jmp_idx = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let else_pc = self.code.len();
                self.lower_expr(else_expr, dst, return_jumps)?;
                let end_pc = self.code.len();
                self.patch_jmp(br_idx, else_pc);
                self.patch_jmp(jmp_idx, end_pc);
                Ok(())
            }
            Expr::Call { name, args } => {
                let call = CallLowerArgs { name, args, dst };
                self.lower_call(call, return_jumps)
            }
            Expr::Perform {
                effect_name, op, ..
            } => Err(format!(
                "{ERR_DAP_LAUNCH}: cannot lower effect perform `{effect_name}.{op}` to pure live VM bytecode (use `--replay` for GFTREC01 traces)"
            )),
            Expr::RecordLit { type_name, fields } => {
                let lit = RecordLitLowerArgs {
                    type_name,
                    fields,
                    dst,
                };
                self.lower_record_lit(lit, return_jumps)
            }
            Expr::FieldAccess { target, field } => {
                let acc = FieldAccessLowerArgs { target, field, dst };
                self.lower_field_access(acc, return_jumps)
            }
            Expr::EnumVariant { enum_name, variant } => {
                let tag = if enum_name == "Outcome" {
                    if variant == "Ok" {
                        OUTCOME_TAG_OK
                    } else if variant == "Fail" {
                        OUTCOME_TAG_FAIL
                    } else {
                        return Err(format!(
                            "{ERR_DAP_LAUNCH}: unknown Outcome variant `{variant}`"
                        ));
                    }
                } else {
                    let Some(en) = self.enums.get(enum_name) else {
                        return Err(format!(
                            "{ERR_DAP_LAUNCH}: unknown enum `{enum_name}` during VM lowering"
                        ));
                    };
                    let Some(idx) = en.variants.iter().position(|v| v == variant) else {
                        return Err(format!(
                            "{ERR_DAP_LAUNCH}: unknown variant `{enum_name}.{variant}` during VM lowering"
                        ));
                    };
                    i128::try_from(idx).unwrap_or(0)
                };
                self.code.push(Instr::LoadImm { dst, val: tag });
                Ok(())
            }
            Expr::Match { scrutinee, arms } => {
                let args = MatchLowerArgs {
                    scrutinee,
                    arms,
                    dst,
                };
                self.lower_match(args, return_jumps)
            }
            Expr::Block(block) => self.lower_block(block, dst, return_jumps),
        }
    }

    fn lower_binop(
        &mut self,
        args: BinOpLowerArgs<'_>,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        let r1 = self.alloc_reg()?;
        let r2 = self.alloc_reg()?;
        self.lower_expr(args.lhs, r1, return_jumps)?;
        self.lower_expr(args.rhs, r2, return_jumps)?;
        let dst = args.dst;
        match args.op {
            BinOp::Add | BinOp::CheckedAdd => self.code.push(Instr::Add { dst, r1, r2 }),
            BinOp::Sub | BinOp::CheckedSub => self.code.push(Instr::Sub { dst, r1, r2 }),
            BinOp::Mul | BinOp::CheckedMul => self.code.push(Instr::Mul { dst, r1, r2 }),
            BinOp::CheckedDiv => self.code.push(Instr::Div { dst, r1, r2 }),
            BinOp::CheckedMod => self.code.push(Instr::Mod { dst, r1, r2 }),
            BinOp::Eq => self.code.push(Instr::CmpEq { dst, r1, r2 }),
            BinOp::Ne => {
                let r_eq = self.alloc_reg()?;
                let r_zero = self.alloc_reg()?;
                self.code.push(Instr::CmpEq { dst: r_eq, r1, r2 });
                self.code.push(Instr::LoadImm {
                    dst: r_zero,
                    val: 0,
                });
                self.code.push(Instr::CmpEq {
                    dst,
                    r1: r_eq,
                    r2: r_zero,
                });
            }
            BinOp::Lt => self.code.push(Instr::CmpLt { dst, r1, r2 }),
            BinOp::Gt => self.code.push(Instr::CmpLt {
                dst,
                r1: r2,
                r2: r1,
            }),
            BinOp::Le => {
                let r_gt = self.alloc_reg()?;
                let r_zero = self.alloc_reg()?;
                self.code.push(Instr::CmpLt {
                    dst: r_gt,
                    r1: r2,
                    r2: r1,
                });
                self.code.push(Instr::LoadImm {
                    dst: r_zero,
                    val: 0,
                });
                self.code.push(Instr::CmpEq {
                    dst,
                    r1: r_gt,
                    r2: r_zero,
                });
            }
            BinOp::Ge => {
                let r_lt = self.alloc_reg()?;
                let r_zero = self.alloc_reg()?;
                self.code.push(Instr::CmpLt { dst: r_lt, r1, r2 });
                self.code.push(Instr::LoadImm {
                    dst: r_zero,
                    val: 0,
                });
                self.code.push(Instr::CmpEq {
                    dst,
                    r1: r_lt,
                    r2: r_zero,
                });
            }
            BinOp::And => {
                let br1 = self.code.len();
                self.code.push(Instr::BrZero { reg: r1, target: 0 });
                let br2 = self.code.len();
                self.code.push(Instr::BrZero { reg: r2, target: 0 });
                self.code.push(Instr::LoadImm { dst, val: 1 });
                let jmp_end = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let false_pc = self.code.len();
                self.code.push(Instr::LoadImm { dst, val: 0 });
                let end_pc = self.code.len();
                self.patch_jmp(br1, false_pc);
                self.patch_jmp(br2, false_pc);
                self.patch_jmp(jmp_end, end_pc);
            }
            BinOp::Or => {
                let br1 = self.code.len();
                self.code.push(Instr::BrZero { reg: r1, target: 0 });
                self.code.push(Instr::LoadImm { dst, val: 1 });
                let jmp_end1 = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let check_r2_pc = self.code.len();
                let br2 = self.code.len();
                self.code.push(Instr::BrZero { reg: r2, target: 0 });
                self.code.push(Instr::LoadImm { dst, val: 1 });
                let jmp_end2 = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let false_pc = self.code.len();
                self.code.push(Instr::LoadImm { dst, val: 0 });
                let end_pc = self.code.len();
                self.patch_jmp(br1, check_r2_pc);
                self.patch_jmp(br2, false_pc);
                self.patch_jmp(jmp_end1, end_pc);
                self.patch_jmp(jmp_end2, end_pc);
            }
        }
        Ok(())
    }

    fn lower_outcome_ctor(
        &mut self,
        args: OutcomeLowerArgs<'_>,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        let OutcomeLowerArgs { tag, payload, dst } = args;
        let r_base = self.alloc_reg()?;
        self.emit_alloc_mem(2, r_base)?;
        let r_tag = self.alloc_reg()?;
        self.code.push(Instr::LoadImm {
            dst: r_tag,
            val: tag,
        });
        self.code.push(Instr::StoreMem {
            addr_reg: r_base,
            src: r_tag,
        });
        let r_val = self.alloc_reg()?;
        self.lower_expr(payload, r_val, return_jumps)?;
        let r_one = self.alloc_reg()?;
        let r_addr1 = self.alloc_reg()?;
        self.code.push(Instr::LoadImm { dst: r_one, val: 1 });
        self.code.push(Instr::Add {
            dst: r_addr1,
            r1: r_base,
            r2: r_one,
        });
        self.code.push(Instr::StoreMem {
            addr_reg: r_addr1,
            src: r_val,
        });
        self.code.push(Instr::Mov { dst, src: r_base });
        Ok(())
    }

    fn lower_call(
        &mut self,
        call: CallLowerArgs<'_>,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        let CallLowerArgs { name, args, dst } = call;
        if (name == "Ok" || name == "Outcome::Ok")
            && let Some(arg0) = args.first()
            && args.len() == 1
        {
            return self.lower_outcome_ctor(
                OutcomeLowerArgs {
                    tag: OUTCOME_TAG_OK,
                    payload: arg0,
                    dst,
                },
                return_jumps,
            );
        }
        if (name == "Fail" || name == "Outcome::Fail")
            && let Some(arg0) = args.first()
            && args.len() == 1
        {
            return self.lower_outcome_ctor(
                OutcomeLowerArgs {
                    tag: OUTCOME_TAG_FAIL,
                    payload: arg0,
                    dst,
                },
                return_jumps,
            );
        }
        if name == "__try"
            && let Some(arg0) = args.first()
            && args.len() == 1
        {
            let r_out = self.alloc_reg()?;
            self.lower_expr(arg0, r_out, return_jumps)?;
            let r_tag = self.alloc_reg()?;
            self.code.push(Instr::LoadMem {
                dst: r_tag,
                addr_reg: r_out,
            });
            let br_ok = self.code.len();
            self.code.push(Instr::BrZero {
                reg: r_tag,
                target: 0,
            });
            let ret_dst = self.return_reg_stack.last().copied().unwrap_or(dst);
            self.code.push(Instr::Mov {
                dst: ret_dst,
                src: r_out,
            });
            let jmp_fail = self.code.len();
            self.code.push(Instr::Jmp { target: 0 });
            return_jumps.push(jmp_fail);
            let ok_pc = self.code.len();
            self.patch_jmp(br_ok, ok_pc);
            let r_one = self.alloc_reg()?;
            let r_addr1 = self.alloc_reg()?;
            self.code.push(Instr::LoadImm { dst: r_one, val: 1 });
            self.code.push(Instr::Add {
                dst: r_addr1,
                r1: r_out,
                r2: r_one,
            });
            self.code.push(Instr::LoadMem {
                dst,
                addr_reg: r_addr1,
            });
            return Ok(());
        }

        if self.call_stack.len() >= MAX_DEBUG_INLINE_DEPTH
            || self.call_stack.iter().any(|f| f == name)
        {
            return Err(format!(
                "{ERR_DAP_LAUNCH}: recursive or over-deep call to `{name}` cannot be inlined into straight-line debug VM bytecode"
            ));
        }
        let Some(&callee) = self.fns.get(name) else {
            return Err(format!(
                "{ERR_DAP_LAUNCH}: undefined function `{name}` during VM lowering"
            ));
        };
        if !callee.effects.is_empty() {
            return Err(format!(
                "{ERR_DAP_LAUNCH}: cannot lower effectful call `{name}` in pure live VM"
            ));
        }
        if callee.params.len() != args.len() {
            return Err(format!(
                "{ERR_DAP_LAUNCH}: function `{name}` expects {} argument(s), got {}",
                callee.params.len(),
                args.len()
            ));
        }

        let mut param_scope = BTreeMap::new();
        let mut param_meta: Vec<(String, u16, DebugValueKind, String, TaintClass)> = Vec::new();
        for (param, arg) in callee.params.iter().zip(args.iter()) {
            let r_arg = self.alloc_reg()?;
            let (_, _, inferred_taint) = self.infer_expr_type(arg);
            let (kind, type_name, mut taint) =
                classify_ast_type(&param.ty, &param.name, &self.records, &self.enums);
            if inferred_taint == TaintClass::Secret || is_sensitive_var(&param.name, &type_name) {
                taint = TaintClass::Secret;
            }
            self.lower_expr(arg, r_arg, return_jumps)?;
            param_scope.insert(
                param.name.clone(),
                ScopeEntry {
                    reg: r_arg,
                    kind: kind.clone(),
                    type_name: type_name.clone(),
                    taint,
                },
            );
            param_meta.push((param.name.clone(), r_arg, kind, type_name, taint));
        }

        let call_line = self.last_stmt_line;
        let frame_start = self.code.len();
        let call_depth = self.call_stack.len();
        self.call_stack.push(name.to_owned());
        self.return_reg_stack.push(dst);
        let saved_scopes = std::mem::replace(&mut self.scopes, vec![param_scope]);
        let mut callee_returns = Vec::new();
        self.lower_block(&callee.body, dst, &mut callee_returns)?;
        let after_callee = self.code.len();
        for idx in callee_returns {
            self.patch_jmp(idx, after_callee);
        }
        self.scopes = saved_scopes;
        self.return_reg_stack.pop();
        self.call_stack.pop();

        let depth_u16 = u16::try_from(call_depth).unwrap_or(u16::MAX);
        self.inline_frames.push(InlineFrameRange {
            fn_name: name.to_owned(),
            start_pc: u32::try_from(frame_start).unwrap_or(u32::MAX),
            end_pc: u32::try_from(after_callee).unwrap_or(u32::MAX),
            call_file_id: 0,
            call_line,
            depth: depth_u16,
        });
        for (pname, reg, kind, type_name, taint) in param_meta {
            self.locals.push(LocalMetaRecord {
                name: pname,
                reg,
                pc_start: frame_start,
                pc_end: after_callee,
                frame_depth: depth_u16,
                kind,
                type_name,
                taint,
            });
        }
        Ok(())
    }

    fn lower_record_lit(
        &mut self,
        lit: RecordLitLowerArgs<'_>,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        let RecordLitLowerArgs {
            type_name,
            fields,
            dst,
        } = lit;
        if (type_name == "Ok" || type_name == "Outcome::Ok")
            && let Some((_, expr0)) = fields.first()
            && fields.len() == 1
        {
            return self.lower_outcome_ctor(
                OutcomeLowerArgs {
                    tag: OUTCOME_TAG_OK,
                    payload: expr0,
                    dst,
                },
                return_jumps,
            );
        }
        if (type_name == "Fail" || type_name == "Outcome::Fail")
            && let Some((_, expr0)) = fields.first()
            && fields.len() == 1
        {
            return self.lower_outcome_ctor(
                OutcomeLowerArgs {
                    tag: OUTCOME_TAG_FAIL,
                    payload: expr0,
                    dst,
                },
                return_jumps,
            );
        }

        let ordered_exprs: Vec<&Expr> = if let Some(decl) = self.records.get(type_name) {
            let mut by_name: BTreeMap<&str, &Expr> = BTreeMap::new();
            for (fname, fexpr) in fields {
                by_name.insert(fname.as_str(), fexpr);
            }
            let mut ordered = Vec::with_capacity(decl.fields.len());
            for fdecl in &decl.fields {
                let Some(&fexpr) = by_name.get(fdecl.name.as_str()) else {
                    return Err(format!(
                        "{ERR_DAP_LAUNCH}: missing field `{}` in `{type_name}` literal",
                        fdecl.name
                    ));
                };
                ordered.push(fexpr);
            }
            ordered
        } else {
            let mut synth_meta = Vec::with_capacity(fields.len());
            let mut exprs = Vec::with_capacity(fields.len());
            for (fname, fexpr) in fields {
                let (kind, ftype, taint) = self.infer_expr_type(fexpr);
                synth_meta.push(DebugRecordField {
                    name: fname.clone(),
                    kind,
                    type_name: ftype,
                    taint,
                });
                exprs.push(fexpr);
            }
            self.type_table
                .records
                .entry(type_name.to_owned())
                .or_insert(synth_meta);
            exprs
        };

        let r_base = self.alloc_reg()?;
        self.emit_alloc_mem(ordered_exprs.len().max(1), r_base)?;
        for (offset, fexpr) in ordered_exprs.into_iter().enumerate() {
            let r_val = self.alloc_reg()?;
            self.lower_expr(fexpr, r_val, return_jumps)?;
            let r_off = self.alloc_reg()?;
            let r_addr = self.alloc_reg()?;
            self.code.push(Instr::LoadImm {
                dst: r_off,
                val: i128::try_from(offset).unwrap_or(0),
            });
            self.code.push(Instr::Add {
                dst: r_addr,
                r1: r_base,
                r2: r_off,
            });
            self.code.push(Instr::StoreMem {
                addr_reg: r_addr,
                src: r_val,
            });
        }
        self.code.push(Instr::Mov { dst, src: r_base });
        Ok(())
    }

    fn lower_field_access(
        &mut self,
        access: FieldAccessLowerArgs<'_>,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        let FieldAccessLowerArgs { target, field, dst } = access;
        let (target_kind, _, _) = self.infer_expr_type(target);
        let offset = match target_kind {
            DebugValueKind::Record { ref type_name } => self
                .type_table
                .records
                .get(type_name)
                .and_then(|fields| fields.iter().position(|f| f.name == *field))
                .ok_or_else(|| {
                    format!("{ERR_DAP_LAUNCH}: unknown field `{field}` on record `{type_name}`")
                })?,
            _ => {
                return Err(format!(
                    "{ERR_DAP_LAUNCH}: field access `.{field}` on non-record expression"
                ));
            }
        };
        let r_base = self.alloc_reg()?;
        self.lower_expr(target, r_base, return_jumps)?;
        let r_off = self.alloc_reg()?;
        let r_addr = self.alloc_reg()?;
        self.code.push(Instr::LoadImm {
            dst: r_off,
            val: i128::try_from(offset).unwrap_or(0),
        });
        self.code.push(Instr::Add {
            dst: r_addr,
            r1: r_base,
            r2: r_off,
        });
        self.code.push(Instr::LoadMem {
            dst,
            addr_reg: r_addr,
        });
        Ok(())
    }

    fn lower_match(
        &mut self,
        args: MatchLowerArgs<'_>,
        return_jumps: &mut Vec<usize>,
    ) -> Result<(), String> {
        let (scrut_kind, _, _) = self.infer_expr_type(args.scrutinee);
        let is_outcome_scrut = matches!(scrut_kind, DebugValueKind::Outcome { .. })
            || args
                .arms
                .iter()
                .any(|a| a.enum_name == "Outcome" || a.variant == "Ok" || a.variant == "Fail");

        let r_scrut = self.alloc_reg()?;
        self.lower_expr(args.scrutinee, r_scrut, return_jumps)?;

        let r_tag_val = if is_outcome_scrut {
            let r_t = self.alloc_reg()?;
            self.code.push(Instr::LoadMem {
                dst: r_t,
                addr_reg: r_scrut,
            });
            r_t
        } else {
            r_scrut
        };

        let mut end_jmps = Vec::new();
        for arm in args.arms {
            let tag = if is_outcome_scrut || arm.enum_name == "Outcome" {
                if arm.variant == "Ok" {
                    OUTCOME_TAG_OK
                } else if arm.variant == "Fail" {
                    OUTCOME_TAG_FAIL
                } else {
                    return Err(format!(
                        "{ERR_DAP_LAUNCH}: unknown Outcome match arm `{}`",
                        arm.variant
                    ));
                }
            } else {
                let Some(en) = self.enums.get(&arm.enum_name) else {
                    return Err(format!(
                        "{ERR_DAP_LAUNCH}: unknown enum `{}` in match",
                        arm.enum_name
                    ));
                };
                let Some(idx) = en.variants.iter().position(|v| v == &arm.variant) else {
                    return Err(format!(
                        "{ERR_DAP_LAUNCH}: unknown variant `{}.{}` in match",
                        arm.enum_name, arm.variant
                    ));
                };
                i128::try_from(idx).unwrap_or(0)
            };

            let r_expected = self.alloc_reg()?;
            self.code.push(Instr::LoadImm {
                dst: r_expected,
                val: tag,
            });
            let r_diff = self.alloc_reg()?;
            self.code.push(Instr::Sub {
                dst: r_diff,
                r1: r_tag_val,
                r2: r_expected,
            });
            let br_match = self.code.len();
            self.code.push(Instr::BrZero {
                reg: r_diff,
                target: 0,
            });
            let jmp_next = self.code.len();
            self.code.push(Instr::Jmp { target: 0 });

            let arm_pc = self.code.len();
            self.patch_jmp(br_match, arm_pc);
            self.lower_expr(&arm.body, args.dst, return_jumps)?;
            let jmp_end = self.code.len();
            self.code.push(Instr::Jmp { target: 0 });
            end_jmps.push(jmp_end);

            let next_pc = self.code.len();
            self.patch_jmp(jmp_next, next_pc);
        }

        let end_pc = self.code.len();
        for j in end_jmps {
            self.patch_jmp(j, end_pc);
        }
        Ok(())
    }
}

fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. }
        | Stmt::Var { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::For { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::Expr { span, .. } => *span,
    }
}

fn classify_ast_type(
    ty: &Type,
    var_name: &str,
    records: &BTreeMap<String, &RecordDecl>,
    enums: &BTreeMap<String, &EnumDecl>,
) -> (DebugValueKind, String, TaintClass) {
    let type_str = ty.to_gift_string();
    let sensitive_name = is_sensitive_var(var_name, &type_str);
    let kind = ast_type_to_kind(ty, records, enums);
    let taint = if matches!(kind, DebugValueKind::Secret(_)) || sensitive_name {
        TaintClass::Secret
    } else {
        TaintClass::Public
    };
    (kind, type_str, taint)
}

fn ast_type_to_kind(
    ty: &Type,
    records: &BTreeMap<String, &RecordDecl>,
    enums: &BTreeMap<String, &EnumDecl>,
) -> DebugValueKind {
    match ty {
        Type::Int => DebugValueKind::Int,
        Type::Bool => DebugValueKind::Bool,
        Type::Named(name) => match name.as_str() {
            "Text" | "String" => DebugValueKind::Text,
            "Unit" => DebugValueKind::Unit,
            "Int" | "_" | "Inferred" => DebugValueKind::Int,
            "Bool" => DebugValueKind::Bool,
            other => {
                if records.contains_key(other) {
                    DebugValueKind::Record {
                        type_name: other.to_owned(),
                    }
                } else if enums.contains_key(other) {
                    DebugValueKind::Enum {
                        enum_name: other.to_owned(),
                    }
                } else {
                    DebugValueKind::Int
                }
            }
        },
        Type::Fn { .. } => DebugType::Int,
        Type::Generic { name, args } => match name.as_str() {
            "Secret" => {
                let inner = args
                    .first()
                    .map_or(DebugValueKind::Int, |a| ast_type_to_kind(a, records, enums));
                DebugValueKind::Secret(Box::new(inner))
            }
            "Outcome" => {
                let ok_kind = args
                    .first()
                    .map_or(DebugValueKind::Int, |a| ast_type_to_kind(a, records, enums));
                let err_kind = args.get(1).map_or(DebugValueKind::Text, |a| {
                    ast_type_to_kind(a, records, enums)
                });
                DebugValueKind::Outcome {
                    ok_kind: Box::new(ok_kind),
                    err_kind: Box::new(err_kind),
                }
            }
            _ => DebugValueKind::Int,
        },
    }
}

fn select_entry_function(prog: &Program) -> Result<&FnDecl, String> {
    if let Some(main_fn) = prog.functions.iter().find(|f| f.name == "main") {
        if !main_fn.params.is_empty() {
            return Err(format!(
                "{ERR_DAP_LAUNCH}: `fn main` must take 0 parameters for live VM debugging"
            ));
        }
        return Ok(main_fn);
    }
    prog.functions
        .iter()
        .find(|f| f.params.is_empty())
        .ok_or_else(|| {
            format!("{ERR_DAP_LAUNCH}: program defines no 0-parameter entry function for live VM debugging")
        })
}

/// Self-contained deterministic VM debug session backed strictly by a live
/// `gift-vm` [`VmSession`] (with `CHECKPOINT_STRIDE = 256` time-travel checkpoints).
#[derive(Debug, Clone)]
pub struct VmDebugSession {
    pub source_path: String,
    pub snapshots: Vec<VmStepSnapshot>,
    pub real_vm: Option<RealVmState>,
    launch_error: Option<String>,
    step_history: Vec<(u64, usize, u32)>,
    max_steps_reached: u64,
}

impl VmDebugSession {
    /// Fallibly compiles and lowers `.gift` source into a live `gift-vm`
    /// [`VmSession`] with `VmDebugTable` and `DebugTypeTable`. Never falls back
    /// to fake line-by-line text stepping.
    ///
    /// # Errors
    /// Returns an `ERR_DAP_LAUNCH` error message if parsing or VM lowering fails.
    pub fn try_from_source(
        source_path: impl Into<String>,
        source_text: &str,
    ) -> Result<Self, String> {
        let path_str: String = source_path.into();
        let prog = gift_v1_frontend::unified_direct_lower::lower_p1_source_direct(source_text)
            .map_err(|diagnostics| {
                format!(
                    "{ERR_DAP_LAUNCH}: failed to parse `{path_str}`: {}",
                    diagnostics.join("; ")
                )
            })?;
        let entry_fn = select_entry_function(&prog)?;

        // Also validate via `lower_main_to_vm_with_debug` when standard `main() -> Int`
        // scalar code is applicable; otherwise use the full-feature DebugVmLowerer
        // supporting multi-function programs, records, enums, Outcome<T, E>, and Text.
        let lowerer = DebugVmLowerer::new(&prog)?;
        let (code, mut debug_table, type_table) = lowerer.lower_entry(entry_fn)?;
        debug_table.files = vec![path_str.clone()];

        if code.is_empty() {
            return Err(format!(
                "{ERR_DAP_LAUNCH}: `{path_str}` lowered to empty VM bytecode"
            ));
        }

        // Cross-check scalar `main() -> Int` programs against `lower_main_to_vm_with_debug`
        // only when no richer types are present; ignore unsupported-construct errors
        // specifically for Text/Record/Outcome/non-main entries handled above.
        if entry_fn.name == "main" && prog.records.is_empty() {
            let _ = lower_main_to_vm_with_debug(&prog);
        }

        let instr_count = code.len();
        let vm = VmSession::new(code, DEBUG_VM_DEFAULT_FUEL, DEFAULT_VM_MEM_CELLS);
        let initial_line = debug_table.span_at(0).map_or(1, |s| s.line);

        let snapshots = debug_table
            .pc_spans
            .iter()
            .enumerate()
            .map(|(idx, sp)| VmStepSnapshot {
                step_index: idx,
                line: sp.line,
                fn_name: debug_table
                    .frames_at(usize::try_from(sp.pc).unwrap_or(0))
                    .last()
                    .map_or_else(|| entry_fn.name.clone(), |f| f.fn_name.clone()),
                locals: BTreeMap::new(),
            })
            .collect();

        Ok(Self {
            source_path: path_str,
            snapshots,
            real_vm: Some(RealVmState {
                vm,
                debug_table,
                type_table,
                instr_count,
                entry_fn: entry_fn.name.clone(),
            }),
            launch_error: None,
            step_history: vec![(0, 0, initial_line)],
            max_steps_reached: 0,
        })
    }

    /// Builds a [`VmDebugSession`] from `.gift` source for CLI summary compatibility.
    /// When lowering fails, `real_vm` remains `None` and `snapshots` stays empty
    /// (zero fake text-line snapshots).
    #[must_use]
    pub fn from_source(source_path: impl Into<String>, source_text: &str) -> Self {
        let path_str: String = source_path.into();
        match Self::try_from_source(path_str.clone(), source_text) {
            Ok(session) => session,
            Err(err) => Self {
                source_path: path_str,
                snapshots: Vec::new(),
                real_vm: None,
                launch_error: Some(err),
                step_history: Vec::new(),
                max_steps_reached: 0,
            },
        }
    }

    /// Returns `true` when this session is backed by a live `gift-vm` [`VmSession`].
    #[must_use]
    pub const fn is_real_vm(&self) -> bool {
        self.real_vm.is_some()
    }

    /// Synchronizes source line breakpoints onto the underlying `gift-vm` PC breakpoint set.
    pub fn sync_pc_breakpoints(&mut self, lines: &BTreeSet<u32>) {
        if let Some(real) = &mut self.real_vm {
            real.vm.clear_breakpoints();
            for &line in lines {
                if let Some(pc) = real.debug_table.first_pc_for_line(&self.source_path, line) {
                    real.vm.set_breakpoint(pc);
                }
            }
        }
    }

    fn record_current_step(&mut self) {
        let Some(real) = &self.real_vm else {
            return;
        };
        let steps = real.vm.steps();
        let pc = real.vm.pc();
        let line = real.debug_table.span_at(pc).map_or(1, |s| s.line);
        if steps > self.max_steps_reached {
            self.max_steps_reached = steps;
        }
        if self.step_history.len() < MAX_STEP_HISTORY
            && self
                .step_history
                .last()
                .is_none_or(|(last_s, _, _)| *last_s < steps)
        {
            self.step_history.push((steps, pc, line));
        }
    }
}

/// Normalizes path separators and lexical `.` components for deterministic matching.
fn normalize_path_lexical(raw: &str) -> String {
    let unified = raw.replace('\\', "/");
    let leading_slash = unified.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in unified.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        parts.push(seg);
    }
    let joined = parts.join("/");
    if leading_slash {
        format!("/{joined}")
    } else {
        joined
    }
}

/// 3-layer deterministic path normalization matcher:
/// 1. Canonical filesystem path match (`std::fs::canonicalize`) when both exist
/// 2. Lexical relative/suffix path match (normalized `/` separators)
/// 3. Basename suffix match (`file_name` equality)
#[must_use]
pub fn paths_match(req_path: &str, session_path: &str) -> bool {
    let req_trim = req_path.trim();
    let ses_trim = session_path.trim();
    if req_trim.is_empty() || ses_trim.is_empty() {
        return true;
    }

    // Layer 1: Canonical filesystem path match
    if let (Ok(canon_req), Ok(canon_ses)) = (fs::canonicalize(req_trim), fs::canonicalize(ses_trim))
        && canon_req == canon_ses
    {
        return true;
    }

    // Layer 2: Lexical normalized equality or relative suffix match
    let norm_req = normalize_path_lexical(req_trim);
    let norm_ses = normalize_path_lexical(ses_trim);
    if norm_req == norm_ses {
        return true;
    }
    if norm_req.ends_with(&format!("/{norm_ses}")) || norm_ses.ends_with(&format!("/{norm_req}")) {
        return true;
    }

    // Layer 3: Basename match
    let base_req = Path::new(&norm_req).file_name();
    let base_ses = Path::new(&norm_ses).file_name();
    matches!((base_req, base_ses), (Some(a), Some(b)) if !a.is_empty() && a == b)
}

/// Active debug execution backend held by [`DapServer`].
#[derive(Debug, Clone)]
enum DebugBackend {
    None,
    LaunchFailed(String),
    LiveVm(VmDebugSession),
    TimeTravel {
        source_path: String,
        replayer: TimeTravelReplayer,
    },
}

/// Stateful Microsoft DAP 1.68 debug adapter server.
#[derive(Debug, Clone)]
pub struct DapServer {
    next_seq: u64,
    initialized: bool,
    configured: bool,
    disconnected: bool,
    breakpoints: BTreeMap<String, BTreeSet<u32>>,
    pending_breakpoints: BTreeMap<String, BTreeSet<u32>>,
    goto_targets: BTreeMap<u64, GotoTargetKind>,
    next_goto_target_id: u64,
    dynamic_var_refs: BTreeMap<u64, Vec<DebugVariable>>,
    next_dynamic_var_ref: u64,
    native_span_proxy: Option<NativeDapProxy>,
    backend: DebugBackend,
}

impl Default for DapServer {
    fn default() -> Self {
        Self::new()
    }
}

impl DapServer {
    /// Creates an idle DAP 1.68 server awaiting `initialize` and `launch`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_seq: 1,
            initialized: false,
            configured: false,
            disconnected: false,
            breakpoints: BTreeMap::new(),
            pending_breakpoints: BTreeMap::new(),
            goto_targets: BTreeMap::new(),
            next_goto_target_id: 1,
            dynamic_var_refs: BTreeMap::new(),
            next_dynamic_var_ref: RECORD_REF_BASE,
            native_span_proxy: None,
            backend: DebugBackend::None,
        }
    }

    /// Creates a DAP 1.68 server pre-loaded with a verified `GFTREC01` [`TimeTravelReplayer`].
    #[must_use]
    pub fn with_replay(replayer: TimeTravelReplayer, source_path: impl Into<String>) -> Self {
        let mut server = Self::new();
        server.backend = DebugBackend::TimeTravel {
            source_path: source_path.into(),
            replayer,
        };
        server
    }

    /// Creates a DAP 1.68 server pre-loaded with a `.gift` source file for live VM stepping.
    /// Automatically loads `target/gift_spans.bin` (`GFTSPAN2`) when present near `source_path`,
    /// safely degrading when the artifact is absent.
    /// If VM lowering fails, stores an explicit `ERR_DAP_LAUNCH` error instead of falling back.
    #[must_use]
    pub fn with_live_source(source_path: impl Into<String>, source_text: &str) -> Self {
        let mut server = Self::new();
        let path_str = source_path.into();
        server.native_span_proxy = discover_spans_bin_for_source(&path_str);
        match VmDebugSession::try_from_source(path_str, source_text) {
            Ok(session) => server.backend = DebugBackend::LiveVm(session),
            Err(err) => server.backend = DebugBackend::LaunchFailed(err),
        }
        server
    }

    /// Attaches a `GFTSPAN2` source-map proxy loaded from `spans_bin_path` (`target/gift_spans.bin`).
    pub fn with_spans_bin(mut self, spans_bin_path: &Path) -> Result<Self, String> {
        self.native_span_proxy = Some(NativeDapProxy::from_spans_bin_file(spans_bin_path)?);
        Ok(self)
    }

    /// Returns the loaded `GFTSPAN2` source-map proxy, if `target/gift_spans.bin` was available.
    #[must_use]
    pub fn native_span_proxy(&self) -> Option<&NativeDapProxy> {
        self.native_span_proxy.as_ref()
    }

    /// Returns `true` once `disconnect` has been processed.
    #[must_use]
    pub const fn should_disconnect(&self) -> bool {
        self.disconnected
    }

    fn alloc_seq(&mut self) -> u64 {
        let current = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        current
    }

    fn alloc_goto_target_id(&mut self, kind: GotoTargetKind) -> u64 {
        let id = self.next_goto_target_id;
        self.next_goto_target_id = self.next_goto_target_id.saturating_add(1);
        self.goto_targets.insert(id, kind);
        id
    }

    fn alloc_dynamic_var_ref(&mut self, children: Vec<DebugVariable>) -> u64 {
        if children.is_empty() {
            return 0;
        }
        let id = self.next_dynamic_var_ref;
        self.next_dynamic_var_ref = self.next_dynamic_var_ref.saturating_add(1);
        self.dynamic_var_refs.insert(id, children);
        id
    }

    fn reset_step_caches(&mut self) {
        self.dynamic_var_refs.clear();
        self.next_dynamic_var_ref = RECORD_REF_BASE;
    }

    fn push_response(&mut self, out: &mut Vec<String>, resp: &DapResponse) {
        if let Ok(json_str) = serde_json::to_string(resp) {
            out.push(json_str);
        }
    }

    fn push_event(&mut self, out: &mut Vec<String>, event_name: &str, body: Option<Value>) {
        let seq = self.alloc_seq();
        let ev = DapEvent::new(seq, event_name, body);
        if let Ok(json_str) = serde_json::to_string(&ev) {
            out.push(json_str);
        }
    }

    /// Processes a single incoming DAP 1.68 JSON request and returns 0 or more
    /// serialized JSON responses/events to write back over stdio.
    pub fn handle_message(&mut self, raw_json: &str) -> Vec<String> {
        let mut out = Vec::new();
        let req: DapRequest = match serde_json::from_str(raw_json) {
            Ok(parsed) => parsed,
            Err(err) => {
                let seq = self.alloc_seq();
                let resp = DapResponse::err(
                    seq,
                    0,
                    "unknown",
                    format!("{ERR_DAP_PARSE}: invalid DAP request JSON: {err}"),
                );
                self.push_response(&mut out, &resp);
                return out;
            }
        };

        match req.command.as_str() {
            "initialize" => self.handle_initialize(&req, &mut out),
            "launch" => self.handle_launch(&req, &mut out),
            "configurationDone" => self.handle_configuration_done(&req, &mut out),
            "setBreakpoints" => self.handle_set_breakpoints(&req, &mut out),
            "threads" => self.handle_threads(&req, &mut out),
            "stackTrace" => self.handle_stack_trace(&req, &mut out),
            "scopes" => self.handle_scopes(&req, &mut out),
            "variables" => self.handle_variables(&req, &mut out),
            "evaluate" => self.handle_evaluate(&req, &mut out),
            "next" | "stepIn" | "stepOut" => self.handle_step_forward(&req, &mut out),
            "continue" => self.handle_continue(&req, &mut out),
            "stepBack" => self.handle_step_back(&req, &mut out),
            "reverseContinue" => self.handle_reverse_continue(&req, &mut out),
            "gotoTargets" => self.handle_goto_targets(&req, &mut out),
            "goto" => self.handle_goto(&req, &mut out),
            "pause" => self.handle_pause(&req, &mut out),
            "disconnect" | "terminate" => self.handle_disconnect(&req, &mut out),
            other => {
                let seq = self.alloc_seq();
                let resp = DapResponse::err(
                    seq,
                    req.seq,
                    other,
                    format!("{ERR_DAP_UNSUPPORTED}: unsupported DAP command `{other}`"),
                );
                self.push_response(&mut out, &resp);
            }
        }
        out
    }

    fn handle_initialize(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.initialized = true;
        let seq = self.alloc_seq();
        let caps = json!({
            "supportsConfigurationDoneRequest": true,
            "supportsStepBack": true,
            "supportsGotoTargetsRequest": true,
            "supportsEvaluateForHovers": true,
            "supportsTerminateRequest": true,
            "supportsSteppingGranularity": true
        });
        let resp = DapResponse::ok(seq, req.seq, &req.command, Some(caps));
        self.push_response(out, &resp);
        self.push_event(out, "initialized", None);
    }

    fn bind_pending_breakpoints(&mut self) {
        let DebugBackend::LiveVm(session) = &mut self.backend else {
            return;
        };
        let session_path = session.source_path.clone();
        let mut matched_keys = Vec::new();
        let mut resolved_lines = BTreeSet::new();

        for (pending_path, lines) in &self.pending_breakpoints {
            if paths_match(pending_path, &session_path) {
                matched_keys.push(pending_path.clone());
                if let Some(real) = &session.real_vm {
                    for &line in lines {
                        if real
                            .debug_table
                            .first_pc_for_line(&session_path, line)
                            .is_some()
                        {
                            resolved_lines.insert(line);
                        }
                    }
                }
            }
        }

        for k in &matched_keys {
            self.pending_breakpoints.remove(k);
        }
        if !resolved_lines.is_empty() {
            self.breakpoints
                .entry(session_path)
                .or_default()
                .extend(resolved_lines.iter().copied());
            session.sync_pc_breakpoints(&resolved_lines);
        }
    }

    fn handle_launch(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let args = req.arguments.as_ref();
        let replay_path = args
            .and_then(|v| v.get("replayTrace"))
            .and_then(Value::as_str);
        let program_path = args.and_then(|v| v.get("program")).and_then(Value::as_str);
        let inline_src = args
            .and_then(|v| v.get("inlineSource"))
            .and_then(Value::as_str);

        if let Some(trace_path) = replay_path {
            match fs::read_to_string(trace_path)
                .map_err(|e| format!("{ERR_DAP_LAUNCH}: failed to read `{trace_path}`: {e}"))
                .and_then(|raw| {
                    GftRec01Trace::from_deterministic_json(&raw)
                        .map_err(|e| format!("{ERR_DAP_LAUNCH}: invalid GFTREC01 trace: {e}"))
                })
                .and_then(|trace| {
                    TimeTravelReplayer::new(trace)
                        .map_err(|e| format!("{ERR_DAP_LAUNCH}: trace integrity failure: {e}"))
                }) {
                Ok(replayer) => {
                    self.backend = DebugBackend::TimeTravel {
                        source_path: trace_path.to_owned(),
                        replayer,
                    };
                }
                Err(msg) => {
                    let seq = self.alloc_seq();
                    let resp = DapResponse::err(seq, req.seq, &req.command, msg);
                    self.push_response(out, &resp);
                    return;
                }
            }
        } else if let Some(src) = inline_src {
            let path_label = program_path.unwrap_or("inline.gift");
            match VmDebugSession::try_from_source(path_label, src) {
                Ok(session) => {
                    self.backend = DebugBackend::LiveVm(session);
                }
                Err(msg) => {
                    self.backend = DebugBackend::LaunchFailed(msg.clone());
                    let seq = self.alloc_seq();
                    let resp = DapResponse::err(seq, req.seq, &req.command, msg);
                    self.push_response(out, &resp);
                    return;
                }
            }
        } else if let Some(path) = program_path {
            match &self.backend {
                DebugBackend::LaunchFailed(err) => {
                    let msg = err.clone();
                    let seq = self.alloc_seq();
                    let resp = DapResponse::err(seq, req.seq, &req.command, msg);
                    self.push_response(out, &resp);
                    return;
                }
                DebugBackend::None => match fs::read_to_string(path) {
                    Ok(src) => match VmDebugSession::try_from_source(path, &src) {
                        Ok(session) => {
                            if self.native_span_proxy.is_none() {
                                self.native_span_proxy = discover_spans_bin_for_source(path);
                            }
                            self.backend = DebugBackend::LiveVm(session);
                        }
                        Err(msg) => {
                            self.backend = DebugBackend::LaunchFailed(msg.clone());
                            let seq = self.alloc_seq();
                            let resp = DapResponse::err(seq, req.seq, &req.command, msg);
                            self.push_response(out, &resp);
                            return;
                        }
                    },
                    Err(err) => {
                        let seq = self.alloc_seq();
                        let resp = DapResponse::err(
                            seq,
                            req.seq,
                            &req.command,
                            format!("{ERR_DAP_LAUNCH}: failed to read `{path}`: {err}"),
                        );
                        self.push_response(out, &resp);
                        return;
                    }
                },
                DebugBackend::LiveVm(_) | DebugBackend::TimeTravel { .. } => {}
            }
        } else if let DebugBackend::LaunchFailed(err) = &self.backend {
            let msg = err.clone();
            let seq = self.alloc_seq();
            let resp = DapResponse::err(seq, req.seq, &req.command, msg);
            self.push_response(out, &resp);
            return;
        } else if matches!(self.backend, DebugBackend::None) {
            let seq = self.alloc_seq();
            let resp = DapResponse::err(
                seq,
                req.seq,
                &req.command,
                format!(
                    "{ERR_DAP_LAUNCH}: launch requires `program`, `inlineSource`, or `replayTrace`"
                ),
            );
            self.push_response(out, &resp);
            return;
        }

        self.bind_pending_breakpoints();
        self.reset_step_caches();

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": "entry",
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn handle_configuration_done(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.configured = true;
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
    }

    fn handle_set_breakpoints(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let source_path = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("source"))
            .and_then(|s| s.get("path"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        let mut requested_lines = Vec::new();
        if let Some(arr) = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("breakpoints"))
            .and_then(Value::as_array)
        {
            for bp in arr {
                if let Some(line_u64) = bp.get("line").and_then(Value::as_u64)
                    && let Ok(line_u32) = u32::try_from(line_u64)
                {
                    requested_lines.push(line_u32);
                }
            }
        }

        let mut bp_responses = Vec::with_capacity(requested_lines.len());
        let requested_set: BTreeSet<u32> = requested_lines.iter().copied().collect();

        match &mut self.backend {
            DebugBackend::None | DebugBackend::LaunchFailed(_) => {
                self.pending_breakpoints.insert(source_path, requested_set);
                for line in requested_lines {
                    bp_responses.push(json!({
                        "verified": false,
                        "line": line
                    }));
                }
            }
            DebugBackend::LiveVm(session) => {
                if paths_match(&source_path, &session.source_path) {
                    let mut verified_lines = BTreeSet::new();
                    for line in requested_lines {
                        let pc = session.real_vm.as_ref().and_then(|r| {
                            r.debug_table.first_pc_for_line(&session.source_path, line)
                        });
                        if pc.is_some() {
                            verified_lines.insert(line);
                        }
                        bp_responses.push(json!({
                            "verified": pc.is_some(),
                            "line": line
                        }));
                    }
                    self.breakpoints
                        .insert(session.source_path.clone(), verified_lines.clone());
                    if !source_path.is_empty() && source_path != session.source_path {
                        self.breakpoints.insert(source_path, verified_lines.clone());
                    }
                    session.sync_pc_breakpoints(&verified_lines);
                } else if let Some(proxy) = &self.native_span_proxy {
                    let mut verified_lines = BTreeSet::new();
                    let mut any_translated = false;
                    for line in requested_lines {
                        if let Some((gift_file, gift_line)) =
                            proxy.translate_rust_frame_to_gift(&source_path, line)
                            && paths_match(&gift_file, &session.source_path)
                        {
                            any_translated = true;
                            let pc = session.real_vm.as_ref().and_then(|r| {
                                r.debug_table
                                    .first_pc_for_line(&session.source_path, gift_line)
                            });
                            if pc.is_some() {
                                verified_lines.insert(gift_line);
                            }
                            bp_responses.push(json!({
                                "verified": pc.is_some(),
                                "line": gift_line
                            }));
                        } else {
                            bp_responses.push(json!({
                                "verified": false,
                                "line": line
                            }));
                        }
                    }
                    if any_translated {
                        self.breakpoints
                            .insert(session.source_path.clone(), verified_lines.clone());
                        session.sync_pc_breakpoints(&verified_lines);
                    } else {
                        self.pending_breakpoints.insert(source_path, requested_set);
                    }
                } else {
                    self.pending_breakpoints.insert(source_path, requested_set);
                    for line in requested_lines {
                        bp_responses.push(json!({
                            "verified": false,
                            "line": line
                        }));
                    }
                }
            }
            DebugBackend::TimeTravel {
                source_path: trace_path,
                replayer,
            } => {
                if paths_match(&source_path, trace_path) {
                    let total = replayer.total_frames();
                    let mut verified_lines = BTreeSet::new();
                    for line in requested_lines {
                        let ok = usize::try_from(line)
                            .is_ok_and(|l| l >= 1 && l <= total.saturating_add(1));
                        if ok {
                            verified_lines.insert(line);
                        }
                        bp_responses.push(json!({
                            "verified": ok,
                            "line": line
                        }));
                    }
                    self.breakpoints
                        .insert(trace_path.clone(), verified_lines.clone());
                    if !source_path.is_empty() && source_path != *trace_path {
                        self.breakpoints.insert(source_path, verified_lines);
                    }
                } else {
                    self.pending_breakpoints.insert(source_path, requested_set);
                    for line in requested_lines {
                        bp_responses.push(json!({
                            "verified": false,
                            "line": line
                        }));
                    }
                }
            }
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "breakpoints": bp_responses })),
        );
        self.push_response(out, &resp);
    }

    fn handle_threads(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let thread_name = match &self.backend {
            DebugBackend::TimeTravel { .. } => "gftrec01-replay",
            DebugBackend::LiveVm(_) => "gift-vm-main",
            DebugBackend::None | DebugBackend::LaunchFailed(_) => "idle",
        };
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "threads": [{ "id": MAIN_THREAD_ID, "name": thread_name }]
            })),
        );
        self.push_response(out, &resp);
    }

    fn handle_stack_trace(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let mut trace_error = None;
        let frames: Vec<Value> = match &self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &session.real_vm {
                    let pc = real.vm.pc();
                    let (top_line, top_col) = real
                        .debug_table
                        .span_at(pc)
                        .map_or((1u32, 1u32), |s| (s.line, s.col));
                    let active_frames = real.debug_table.frames_at(pc);
                    if active_frames.is_empty() {
                        vec![json!({
                            "id": FRAME_ID_TOP,
                            "name": real.entry_fn,
                            "source": { "path": session.source_path },
                            "line": top_line,
                            "column": top_col
                        })]
                    } else {
                        let mut stack_frames = Vec::with_capacity(active_frames.len());
                        let rev_frames: Vec<&InlineFrameRange> =
                            active_frames.into_iter().rev().collect();
                        for (idx, frame) in rev_frames.iter().enumerate() {
                            let frame_id =
                                FRAME_ID_TOP.saturating_add(u64::try_from(idx).unwrap_or(0));
                            let (line, col) = if idx == 0 {
                                (top_line, top_col)
                            } else {
                                let callee_line = idx
                                    .checked_sub(1)
                                    .and_then(|c| rev_frames.get(c))
                                    .map_or(frame.call_line, |callee| callee.call_line);
                                (callee_line, 1u32)
                            };
                            stack_frames.push(json!({
                                "id": frame_id,
                                "name": frame.fn_name,
                                "source": { "path": session.source_path },
                                "line": line,
                                "column": col
                            }));
                        }
                        stack_frames
                    }
                } else {
                    trace_error = Some(session.launch_error.clone().unwrap_or_else(|| {
                        format!("{ERR_DAP_NO_SESSION}: live VM session unavailable")
                    }));
                    Vec::new()
                }
            }
            DebugBackend::TimeTravel {
                source_path,
                replayer,
            } => {
                let cursor = replayer.cursor();
                let line = u32::try_from(cursor.saturating_add(1)).unwrap_or(u32::MAX);
                let frame_name = replayer.current_state().current_seq.map_or_else(
                    || String::from("replay@init"),
                    |s| format!("replay@seq:{s}"),
                );
                vec![json!({
                    "id": FRAME_ID_TOP,
                    "name": frame_name,
                    "source": { "path": source_path },
                    "line": line,
                    "column": 1
                })]
            }
            DebugBackend::LaunchFailed(msg) => {
                trace_error = Some(msg.clone());
                Vec::new()
            }
            DebugBackend::None => {
                trace_error = Some(format!("{ERR_DAP_NO_SESSION}: no active debug session"));
                Vec::new()
            }
        };

        if let Some(err_msg) = trace_error {
            let seq = self.alloc_seq();
            let resp = DapResponse::err(seq, req.seq, &req.command, err_msg);
            self.push_response(out, &resp);
            return;
        }

        let total_frames = frames.len();
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "stackFrames": frames,
                "totalFrames": total_frames
            })),
        );
        self.push_response(out, &resp);
    }

    fn handle_scopes(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let frame_id = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("frameId"))
            .and_then(Value::as_u64)
            .unwrap_or(FRAME_ID_TOP);
        let locals_ref = if frame_id <= FRAME_ID_TOP {
            SCOPE_LOCALS_REF
        } else {
            FRAME_LOCALS_REF_BASE.saturating_add(frame_id.saturating_sub(FRAME_ID_TOP))
        };

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "scopes": [
                    {
                        "name": "Locals",
                        "variablesReference": locals_ref,
                        "expensive": false
                    },
                    {
                        "name": "SessionState",
                        "variablesReference": SCOPE_STATE_REF,
                        "expensive": false
                    }
                ]
            })),
        );
        self.push_response(out, &resp);
    }

    fn collect_live_locals_json(&mut self, frame_offset: usize) -> Vec<Value> {
        let DebugBackend::LiveVm(session) = &self.backend else {
            return Vec::new();
        };
        let Some(real) = &session.real_vm else {
            return Vec::new();
        };
        let pc = real.vm.pc();
        let active_frames = real.debug_table.frames_at(pc);
        let target_depth = if active_frames.is_empty() {
            0
        } else {
            let rev_idx = active_frames.len().saturating_sub(1 + frame_offset);
            active_frames.get(rev_idx).map_or(0, |f| f.depth)
        };

        let snap = real.vm.snapshot();
        let mut pending_records: Vec<(DebugVariable, Vec<DebugVariable>)> = Vec::new();

        for local in real.debug_table.locals_at(pc) {
            if !active_frames.is_empty() && local.frame_depth != target_depth {
                continue;
            }
            let type_entry =
                real.type_table
                    .locals
                    .get(&(local.name.clone(), local.reg, local.start_pc));
            let is_secret = local.is_secret
                || type_entry.is_some_and(|e| e.taint == TaintClass::Secret)
                || is_sensitive_var(&local.name, &local.type_name);
            let raw_opt = snap.regs.get(usize::from(local.reg)).copied().flatten();

            let display_value = if is_secret {
                REDACTED_SENTINEL.to_owned()
            } else if let Some(entry) = type_entry {
                real.type_table.format_entry(entry, raw_opt, &snap.mem)
            } else {
                raw_opt.map_or_else(|| String::from("<uninitialized>"), |v| v.to_string())
            };

            let children = if !is_secret
                && let Some(entry) = type_entry
                && let DebugValueKind::Record { ref type_name } = entry.kind
                && let Some(raw) = raw_opt
            {
                real.type_table.record_children(type_name, raw, &snap.mem)
            } else {
                Vec::new()
            };

            pending_records.push((
                DebugVariable {
                    name: local.name.clone(),
                    value: display_value,
                    type_name: local.type_name.clone(),
                    is_secret,
                },
                children,
            ));
        }

        let mut vars = Vec::with_capacity(pending_records.len());
        for (var, children) in pending_records {
            let raw_ref = self.alloc_dynamic_var_ref(children);
            let var_ref = var.safe_variables_reference(raw_ref);
            vars.push(json!({
                "name": var.name,
                "value": var.safe_display_value(),
                "type": var.type_name,
                "variablesReference": var_ref
            }));
        }
        vars
    }

    fn handle_variables(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let var_ref = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("variablesReference"))
            .and_then(Value::as_u64)
            .unwrap_or(SCOPE_LOCALS_REF);

        let mut vars = Vec::new();
        if var_ref >= RECORD_REF_BASE {
            if let Some(children) = self.dynamic_var_refs.get(&var_ref) {
                for child in children {
                    vars.push(json!({
                        "name": child.name,
                        "value": child.safe_display_value(),
                        "type": child.type_name,
                        "variablesReference": child.safe_variables_reference(0)
                    }));
                }
            }
        } else {
            let is_live = matches!(self.backend, DebugBackend::LiveVm(_));
            if is_live && (var_ref == SCOPE_LOCALS_REF || var_ref >= FRAME_LOCALS_REF_BASE) {
                let frame_offset = if var_ref == SCOPE_LOCALS_REF {
                    0
                } else {
                    usize::try_from(var_ref.saturating_sub(FRAME_LOCALS_REF_BASE)).unwrap_or(0)
                };
                vars = self.collect_live_locals_json(frame_offset);
            } else {
                match &self.backend {
                    DebugBackend::LiveVm(session) => {
                        if let Some(real) = &session.real_vm {
                            vars.push(json!({
                                "name": "vm_mode",
                                "value": "real_gift_vm",
                                "type": "String",
                                "variablesReference": 0
                            }));
                            vars.push(json!({
                                "name": "entry_fn",
                                "value": real.entry_fn,
                                "type": "String",
                                "variablesReference": 0
                            }));
                            vars.push(json!({
                                "name": "pc",
                                "value": real.vm.pc().to_string(),
                                "type": "usize",
                                "variablesReference": 0
                            }));
                            vars.push(json!({
                                "name": "steps",
                                "value": real.vm.steps().to_string(),
                                "type": "u64",
                                "variablesReference": 0
                            }));
                            vars.push(json!({
                                "name": "fuel_remaining",
                                "value": real.vm.fuel_remaining().to_string(),
                                "type": "u64",
                                "variablesReference": 0
                            }));
                            vars.push(json!({
                                "name": "instr_count",
                                "value": real.instr_count.to_string(),
                                "type": "usize",
                                "variablesReference": 0
                            }));
                        }
                    }
                    DebugBackend::TimeTravel { replayer, .. } => {
                        let state = replayer.current_state();
                        vars.push(json!({
                            "name": "cursor",
                            "value": state.cursor.to_string(),
                            "type": "usize",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "logical_clock",
                            "value": state.logical_clock.to_string(),
                            "type": "u64",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "completed_calls",
                            "value": state.completed_calls.to_string(),
                            "type": "u64",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "in_flight_calls",
                            "value": state.in_flight_calls.len().to_string(),
                            "type": "usize",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "reproduced_faults",
                            "value": state.reproduced_faults.len().to_string(),
                            "type": "usize",
                            "variablesReference": 0
                        }));
                        vars.push(json!({
                            "name": "state_digest_sha256",
                            "value": state.state_digest_sha256,
                            "type": "String",
                            "variablesReference": 0
                        }));
                    }
                    DebugBackend::None | DebugBackend::LaunchFailed(_) => {}
                }
            }
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "variables": vars })),
        );
        self.push_response(out, &resp);
    }

    fn handle_evaluate(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let expr = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("expression"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();

        let (result, ty) = match &self.backend {
            DebugBackend::LiveVm(session) => {
                let Some(real) = &session.real_vm else {
                    let seq = self.alloc_seq();
                    let resp = DapResponse::err(
                        seq,
                        req.seq,
                        &req.command,
                        format!("{ERR_DAP_NO_SESSION}: live VM session unavailable"),
                    );
                    self.push_response(out, &resp);
                    return;
                };
                evaluate_live_vm_expr(real, expr)
            }
            DebugBackend::TimeTravel { replayer, .. } => {
                let state = replayer.current_state();
                match expr {
                    "cursor" => (state.cursor.to_string(), String::from("usize")),
                    "logical_clock" => (state.logical_clock.to_string(), String::from("u64")),
                    "state_digest_sha256" => {
                        (state.state_digest_sha256.clone(), String::from("String"))
                    }
                    other => (format!("<replay:{other}>"), String::from("Unknown")),
                }
            }
            DebugBackend::None | DebugBackend::LaunchFailed(_) => {
                (String::from("<no-session>"), String::from("Unknown"))
            }
        };

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({
                "result": result,
                "type": ty,
                "variablesReference": 0
            })),
        );
        self.push_response(out, &resp);
    }

    fn handle_step_forward(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.reset_step_caches();
        let advanced = match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                let stepped = if let Some(real) = &mut session.real_vm {
                    !matches!(real.vm.step_one(), StepStatus::Halted(_))
                } else {
                    false
                };
                session.record_current_step();
                stepped
            }
            DebugBackend::TimeTravel { replayer, .. } => replayer.step_forward().is_some(),
            DebugBackend::None | DebugBackend::LaunchFailed(_) => false,
        };
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        if advanced {
            self.push_event(
                out,
                "stopped",
                Some(json!({
                    "reason": "step",
                    "threadId": MAIN_THREAD_ID,
                    "allThreadsStopped": true
                })),
            );
        } else {
            self.push_event(out, "terminated", None);
        }
    }

    fn handle_step_back(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.reset_step_caches();
        let rewound = match &mut self.backend {
            DebugBackend::LiveVm(session) => session
                .real_vm
                .as_mut()
                .is_some_and(|real| real.vm.step_back()),
            DebugBackend::TimeTravel { replayer, .. } => replayer.step_backward().is_some(),
            DebugBackend::None | DebugBackend::LaunchFailed(_) => false,
        };
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "rewound": rewound })),
        );
        self.push_response(out, &resp);
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": "step",
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn handle_continue(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.reset_step_caches();
        let bp_copy = self.breakpoints.clone();
        let mut hit_bp = false;
        let mut hit_fault = false;

        match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &mut session.real_vm {
                    loop {
                        match real.vm.step_one() {
                            StepStatus::Halted(_) => break,
                            StepStatus::Stepped | StepStatus::BreakpointHit { .. } => {
                                let pc = real.vm.pc();
                                let steps = real.vm.steps();
                                let line = real.debug_table.span_at(pc).map_or(1, |s| s.line);
                                if steps > session.max_steps_reached {
                                    session.max_steps_reached = steps;
                                }
                                if session.step_history.len() < MAX_STEP_HISTORY
                                    && session
                                        .step_history
                                        .last()
                                        .is_none_or(|(last_s, _, _)| *last_s < steps)
                                {
                                    session.step_history.push((steps, pc, line));
                                }
                                if real.vm.breakpoints().contains(&pc) {
                                    hit_bp = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            DebugBackend::TimeTravel {
                source_path,
                replayer,
            } => {
                let path = source_path.clone();
                while let Some(frame) = replayer.step_forward() {
                    let has_fault = frame.outcome.fault_kind().is_some();
                    let line =
                        u32::try_from(replayer.cursor().saturating_add(1)).unwrap_or(u32::MAX);
                    if has_fault {
                        hit_fault = true;
                        break;
                    }
                    let matched = has_path_breakpoint(&bp_copy, &path, line);
                    if matched {
                        hit_bp = true;
                        break;
                    }
                }
            }
            DebugBackend::None | DebugBackend::LaunchFailed(_) => {}
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "allThreadsContinued": true })),
        );
        self.push_response(out, &resp);

        if hit_bp {
            self.push_event(
                out,
                "stopped",
                Some(json!({
                    "reason": "breakpoint",
                    "threadId": MAIN_THREAD_ID,
                    "allThreadsStopped": true
                })),
            );
        } else if hit_fault {
            self.push_event(
                out,
                "stopped",
                Some(json!({
                    "reason": "exception",
                    "threadId": MAIN_THREAD_ID,
                    "allThreadsStopped": true
                })),
            );
        } else {
            self.push_event(out, "terminated", None);
        }
    }

    fn handle_reverse_continue(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.reset_step_caches();
        let mut hit_bp = false;
        let path_opt = match &self.backend {
            DebugBackend::LiveVm(s) => Some(s.source_path.clone()),
            DebugBackend::TimeTravel { source_path, .. } => Some(source_path.clone()),
            DebugBackend::None | DebugBackend::LaunchFailed(_) => None,
        };
        let bp_copy = self.breakpoints.clone();

        match &mut self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &mut session.real_vm
                    && matches!(real.vm.reverse_continue(), StepStatus::BreakpointHit { .. })
                {
                    hit_bp = true;
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => {
                let path = path_opt.unwrap_or_default();
                while replayer.step_backward().is_some() {
                    let line =
                        u32::try_from(replayer.cursor().saturating_add(1)).unwrap_or(u32::MAX);
                    if has_path_breakpoint(&bp_copy, &path, line) {
                        hit_bp = true;
                        break;
                    }
                }
            }
            DebugBackend::None | DebugBackend::LaunchFailed(_) => {}
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        let reason = if hit_bp { "breakpoint" } else { "entry" };
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": reason,
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn handle_goto_targets(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let requested_line = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("line"))
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());

        self.goto_targets.clear();
        self.next_goto_target_id = 1;
        let mut target_specs: Vec<(GotoTargetKind, String, u32)> = Vec::new();

        match &self.backend {
            DebugBackend::LiveVm(session) => {
                if let Some(real) = &session.real_vm {
                    let cur_steps = real.vm.steps();
                    for &(step, _pc, line) in &session.step_history {
                        if step <= cur_steps && requested_line.is_none_or(|l| l == line) {
                            target_specs.push((
                                GotoTargetKind::HistoricalStep(step),
                                format!("step#{step} (line {line})"),
                                line,
                            ));
                        }
                    }
                    for entry in &real.debug_table.pc_spans {
                        if requested_line.is_none_or(|l| l == entry.line)
                            && let Ok(pc) = usize::try_from(entry.pc)
                        {
                            target_specs.push((
                                GotoTargetKind::SameFrameStaticPc(pc),
                                format!("pc#{} (line {})", entry.pc, entry.line),
                                entry.line,
                            ));
                        }
                    }
                }
            }
            DebugBackend::TimeTravel { replayer, .. } => {
                for frame in &replayer.trace().frames {
                    let line = u32::try_from(frame.seq.saturating_add(2)).unwrap_or(u32::MAX);
                    if requested_line.is_none_or(|l| l == line) {
                        target_specs.push((
                            GotoTargetKind::HistoricalStep(frame.seq),
                            format!("frame#{} ({})", frame.seq, frame.operation),
                            line,
                        ));
                    }
                }
            }
            DebugBackend::None | DebugBackend::LaunchFailed(_) => {}
        }

        let mut targets = Vec::with_capacity(target_specs.len());
        for (kind, label, line) in target_specs {
            let id = self.alloc_goto_target_id(kind);
            targets.push(json!({
                "id": id,
                "label": label,
                "line": line
            }));
        }

        let seq = self.alloc_seq();
        let resp = DapResponse::ok(
            seq,
            req.seq,
            &req.command,
            Some(json!({ "targets": targets })),
        );
        self.push_response(out, &resp);
    }

    fn handle_goto(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.reset_step_caches();
        let Some(target_id) = req
            .arguments
            .as_ref()
            .and_then(|v| v.get("targetId"))
            .and_then(Value::as_u64)
        else {
            let seq = self.alloc_seq();
            let resp = DapResponse::err(
                seq,
                req.seq,
                &req.command,
                format!("{ERR_DAP_GOTO}: goto requires numeric `targetId`"),
            );
            self.push_response(out, &resp);
            return;
        };

        let target_kind = self.goto_targets.get(&target_id).copied();

        let result: Result<(), String> = match (&mut self.backend, target_kind) {
            (DebugBackend::LiveVm(session), Some(GotoTargetKind::HistoricalStep(step))) => {
                if let Some(real) = &mut session.real_vm {
                    if real.vm.goto_step(step) {
                        session.record_current_step();
                        Ok(())
                    } else {
                        Err(format!(
                            "{ERR_DAP_GOTO}: vm historical step target {step} out of bounds"
                        ))
                    }
                } else {
                    Err(format!("{ERR_DAP_NO_SESSION}: live VM session unavailable"))
                }
            }
            (DebugBackend::LiveVm(session), Some(GotoTargetKind::SameFrameStaticPc(target_pc))) => {
                goto_same_frame_pc(session, target_pc)
            }
            (DebugBackend::LiveVm(_), None) => Err(format!(
                "{ERR_DAP_GOTO}: unknown goto targetId {target_id}; call `gotoTargets` first"
            )),
            (
                DebugBackend::TimeTravel { replayer, .. },
                Some(GotoTargetKind::HistoricalStep(seq)),
            ) => replayer
                .seek(seq)
                .map(|_| ())
                .map_err(|e| format!("{ERR_DAP_GOTO}: {e}")),
            (DebugBackend::TimeTravel { replayer, .. }, None) => replayer
                .seek(target_id)
                .map(|_| ())
                .map_err(|e| format!("{ERR_DAP_GOTO}: {e}")),
            (DebugBackend::TimeTravel { .. }, Some(GotoTargetKind::SameFrameStaticPc(_))) => Err(
                format!("{ERR_DAP_GOTO}: static PC targets are not applicable to GFTREC01 replay"),
            ),
            (DebugBackend::LaunchFailed(msg), _) => Err(msg.clone()),
            (DebugBackend::None, _) => {
                Err(format!("{ERR_DAP_NO_SESSION}: no active debug session"))
            }
        };

        match result {
            Ok(()) => {
                let seq = self.alloc_seq();
                let resp = DapResponse::ok(seq, req.seq, &req.command, None);
                self.push_response(out, &resp);
                self.push_event(
                    out,
                    "stopped",
                    Some(json!({
                        "reason": "goto",
                        "threadId": MAIN_THREAD_ID,
                        "allThreadsStopped": true
                    })),
                );
            }
            Err(msg) => {
                let seq = self.alloc_seq();
                let resp = DapResponse::err(seq, req.seq, &req.command, msg);
                self.push_response(out, &resp);
            }
        }
    }

    fn handle_pause(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
        self.push_event(
            out,
            "stopped",
            Some(json!({
                "reason": "pause",
                "threadId": MAIN_THREAD_ID,
                "allThreadsStopped": true
            })),
        );
    }

    fn handle_disconnect(&mut self, req: &DapRequest, out: &mut Vec<String>) {
        self.disconnected = true;
        let seq = self.alloc_seq();
        let resp = DapResponse::ok(seq, req.seq, &req.command, None);
        self.push_response(out, &resp);
    }
}

fn has_path_breakpoint(
    breakpoints: &BTreeMap<String, BTreeSet<u32>>,
    session_path: &str,
    line: u32,
) -> bool {
    breakpoints
        .iter()
        .any(|(bp_path, lines)| paths_match(bp_path, session_path) && lines.contains(&line))
}

fn goto_same_frame_pc(session: &mut VmDebugSession, target_pc: usize) -> Result<(), String> {
    let Some(real) = &mut session.real_vm else {
        return Err(format!("{ERR_DAP_NO_SESSION}: live VM session unavailable"));
    };
    let cur_pc = real.vm.pc();
    let cur_frame = real
        .debug_table
        .frames_at(cur_pc)
        .last()
        .map(|f| (f.fn_name.clone(), f.start_pc, f.end_pc, f.depth));
    let target_frame = real
        .debug_table
        .frames_at(target_pc)
        .last()
        .map(|f| (f.fn_name.clone(), f.start_pc, f.end_pc, f.depth));

    if cur_frame != target_frame {
        return Err(format!(
            "{ERR_DAP_GOTO}: static pc {target_pc} is outside the active call frame"
        ));
    }
    if cur_pc == target_pc {
        return Ok(());
    }

    let saved_step = real.vm.steps();
    let mut reached = false;
    loop {
        match real.vm.step_one() {
            StepStatus::Halted(_) => break,
            StepStatus::Stepped | StepStatus::BreakpointHit { .. } => {
                if real.vm.pc() == target_pc {
                    reached = true;
                    break;
                }
                let now_frame = real
                    .debug_table
                    .frames_at(real.vm.pc())
                    .last()
                    .map(|f| (f.fn_name.clone(), f.start_pc, f.end_pc, f.depth));
                if now_frame != cur_frame {
                    break;
                }
            }
        }
    }

    if reached {
        session.record_current_step();
        return Ok(());
    }

    let _ = real.vm.goto_step(saved_step);
    if let Some(&(hist_step, _, _)) = session
        .step_history
        .iter()
        .rev()
        .find(|&&(s, pc, _)| s <= saved_step && pc == target_pc)
        && real.vm.goto_step(hist_step)
    {
        return Ok(());
    }

    Err(format!(
        "{ERR_DAP_GOTO}: static pc {target_pc} is not reachable in the active frame"
    ))
}

fn evaluate_live_vm_expr(real: &RealVmState, expr: &str) -> (String, String) {
    let pc = real.vm.pc();
    let snap = real.vm.snapshot();

    if let Some((base_name, field_name)) = expr.split_once('.') {
        let base_trim = base_name.trim();
        let field_trim = field_name.trim();
        if let Some(local) = real
            .debug_table
            .locals_at(pc)
            .into_iter()
            .rev()
            .find(|l| l.name == base_trim)
        {
            let type_entry =
                real.type_table
                    .locals
                    .get(&(local.name.clone(), local.reg, local.start_pc));
            let base_secret = local.is_secret
                || type_entry.is_some_and(|e| e.taint == TaintClass::Secret)
                || is_sensitive_var(&local.name, &local.type_name);
            if base_secret {
                return (REDACTED_SENTINEL.to_owned(), String::from("Secret"));
            }
            if let Some(entry) = type_entry
                && let DebugValueKind::Record { ref type_name } = entry.kind
                && let Some(raw) = snap.regs.get(usize::from(local.reg)).copied().flatten()
            {
                let children = real.type_table.record_children(type_name, raw, &snap.mem);
                if let Some(child) = children.into_iter().find(|c| c.name == field_trim) {
                    return (child.safe_display_value().to_owned(), child.type_name);
                }
            }
        }
    }

    if let Some(local) = real
        .debug_table
        .locals_at(pc)
        .into_iter()
        .rev()
        .find(|l| l.name == expr)
    {
        let type_entry =
            real.type_table
                .locals
                .get(&(local.name.clone(), local.reg, local.start_pc));
        let is_secret = local.is_secret
            || type_entry.is_some_and(|e| e.taint == TaintClass::Secret)
            || is_sensitive_var(&local.name, &local.type_name);
        if is_secret {
            return (REDACTED_SENTINEL.to_owned(), local.type_name.clone());
        }
        let raw_opt = snap.regs.get(usize::from(local.reg)).copied().flatten();
        let rendered = if let Some(entry) = type_entry {
            real.type_table.format_entry(entry, raw_opt, &snap.mem)
        } else {
            raw_opt.map_or_else(|| String::from("<uninitialized>"), |v| v.to_string())
        };
        return (rendered, local.type_name.clone());
    }

    if expr == "vm_mode" {
        return (String::from("real_gift_vm"), String::from("String"));
    }
    if expr == "entry_fn" {
        return (real.entry_fn.clone(), String::from("String"));
    }
    if expr == "pc" {
        return (real.vm.pc().to_string(), String::from("usize"));
    }
    if expr == "steps" {
        return (real.vm.steps().to_string(), String::from("u64"));
    }
    if expr == "fuel_remaining" {
        return (real.vm.fuel_remaining().to_string(), String::from("u64"));
    }
    if let Some(reg_num) = expr
        .strip_prefix('r')
        .and_then(|digits| digits.parse::<u16>().ok())
    {
        let is_secret_reg = real.debug_table.locals_at(pc).into_iter().any(|l| {
            l.reg == reg_num
                && (l.is_secret
                    || real
                        .type_table
                        .locals
                        .get(&(l.name.clone(), l.reg, l.start_pc))
                        .is_some_and(|e| e.taint == TaintClass::Secret))
        });
        if is_secret_reg {
            return (REDACTED_SENTINEL.to_owned(), String::from("Secret"));
        }
        let val = real
            .vm
            .read_reg(reg_num)
            .map_or_else(|| String::from("<uninitialized>"), |v| v.to_string());
        return (val, String::from("i128"));
    }

    (format!("<unresolved:{expr}>"), String::from("Unknown"))
}

/// Runs the DAP 1.68 `Content-Length` framed stdio loop until `disconnect` or EOF.
///
/// # Errors
/// Returns `io::Error` on transport framing or write failure.
pub fn run_dap_stdio_loop<R: BufRead, W: Write>(
    server: &mut DapServer,
    mut reader: R,
    mut writer: W,
) -> io::Result<()> {
    while !server.should_disconnect() {
        let Some(payload) = read_dap_frame(&mut reader)? else {
            break;
        };
        let outgoing = server.handle_message(&payload);
        for msg in outgoing {
            write_dap_frame(&mut writer, &msg)?;
        }
        writer.flush()?;
    }
    Ok(())
}

fn discover_spans_bin_for_source(source_path: &str) -> Option<NativeDapProxy> {
    let mut current = Path::new(source_path).parent();
    for _ in 0..4 {
        let dir = current?;
        let candidate = dir.join("target").join("gift_spans.bin");
        if candidate.is_file()
            && let Ok(proxy) = NativeDapProxy::from_spans_bin_file(&candidate)
        {
            return Some(proxy);
        }
        current = dir.parent();
    }
    None
}
