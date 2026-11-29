//! @spec(SPEC-M4)
//! `gift-vm` bytecode lowerer for Gift v1 programs.
// SPDX-License-Identifier: MPL-2.0

use crate::check_program;
use crate::ir_core::*;
use gift_vm::Instr;
use std::collections::BTreeMap;

// Centralized VM lowerer diagnostic codes (runtime/lowering-only, not in static SSOT catalog).
const ERR_CHK_FAILED: &str = "E-CHK-FAILED";
const ERR_NAM_UNDEFINED: &str = "E-NAM-UNDEFINED";
const ERR_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";
const ERR_VER_DIV_ZERO: &str = "E-VER-DIV-ZERO";
const ERR_VM_ARITH_OVERFLOW: &str = "E-VM-ARITH-OVERFLOW";
const ERR_VM_CODE_LIMIT: &str = "E-VM-CODE-LIMIT";
const ERR_VM_EFFECTFUL: &str = "E-VM-EFFECTFUL";
const ERR_VM_EFFECTFUL_MAIN: &str = "E-VM-EFFECTFUL-MAIN";
const ERR_VM_MAIN_SIG: &str = "E-VM-MAIN-SIG";
const ERR_VM_NO_MAIN: &str = "E-VM-NO-MAIN";
const ERR_VM_RECURSION: &str = "E-VM-RECURSION";
const ERR_VM_REG_OVERFLOW: &str = "E-VM-REG-OVERFLOW";
const ERR_VM_UNSUPPORTED_CMP: &str = "E-VM-UNSUPPORTED-CMP";
const ERR_VM_UNSUPPORTED_DIV: &str = "E-VM-UNSUPPORTED-DIV";
const ERR_VM_UNSUPPORTED_RECORD: &str = "E-VM-UNSUPPORTED-RECORD";
const ERR_VM_UNSUPPORTED_STR: &str = "E-VM-UNSUPPORTED-STR";

/// Instruction-PC to source-span mapping recorded during `gift-vm` lowering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmPcSpan {
    pub pc_start: usize,
    pub pc_end: usize,
    pub line: usize,
    pub col: usize,
    pub fn_name: String,
}

/// Inlined helper-function PC range recorded during `gift-vm` lowering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmInlineFrame {
    pub fn_name: String,
    pub pc_start: usize,
    pub pc_end: usize,
    pub call_depth: usize,
}

/// Local variable or parameter register-liveness range recorded during `gift-vm` lowering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmLocalVarRange {
    pub name: String,
    pub reg: u16,
    pub pc_start: usize,
    pub pc_end: usize,
    pub fn_name: String,
}

/// Deterministic source-level debug metadata emitted alongside `gift-vm` bytecode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VmDebugInfo {
    pub pc_spans: Vec<VmPcSpan>,
    pub inline_frames: Vec<VmInlineFrame>,
    pub locals: Vec<VmLocalVarRange>,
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

/// Compile `fn main() -> Int` (including `let`, checked/standard arithmetic,
/// `if`/`else`, and non-recursive helper calls) into real `gift_vm::Instr`
/// bytecode ending with `Instr::Ret { reg: 0 }`.
pub fn lower_main_to_vm(prog: &Program) -> Result<Vec<Instr>, FrontendDiag> {
    lower_main_to_vm_with_debug(prog).map(|(code, _)| code)
}

/// Compile `fn main() -> Int` into the exact same `Vec<Instr>` as [`lower_main_to_vm`]
/// alongside instruction-to-line, inline-frame, and local-variable [`VmDebugInfo`].
pub fn lower_main_to_vm_with_debug(
    prog: &Program,
) -> Result<(Vec<Instr>, VmDebugInfo), FrontendDiag> {
    if let Err(diags) = check_program(prog) {
        return Err(diags.into_iter().next().unwrap_or_else(|| {
            FrontendDiag::new(ERR_CHK_FAILED, "static check failed", Span::zero())
        }));
    }

    let mut fns: BTreeMap<String, &FnDecl> = BTreeMap::new();
    for f in &prog.functions {
        fns.insert(f.name.clone(), f);
    }

    let Some(&main_fn) = fns.get("main") else {
        return Err(FrontendDiag::new(
            ERR_VM_NO_MAIN,
            "program does not define `fn main() -> Int`",
            Span::zero(),
        ));
    };

    if !main_fn.params.is_empty() || main_fn.ret_ty != Type::Int {
        return Err(FrontendDiag::new(
            ERR_VM_MAIN_SIG,
            "`fn main` must have signature `fn main() -> Int`",
            main_fn.span,
        ));
    }

    if !main_fn.effects.is_empty() {
        return Err(FrontendDiag::new(
            ERR_VM_EFFECTFUL_MAIN,
            "cannot lower effectful `main` directly to pure `gift-vm` bytecode",
            main_fn.span,
        ));
    }

    let mut enums: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &prog.enums {
        enums.insert(en.name.clone(), en);
    }

    let mut lowerer = VmLowerer {
        fns,
        enums,
        code: Vec::new(),
        next_reg: 1, // register 0 is reserved for final return value
        scopes: vec![BTreeMap::new()],
        call_stack: vec!["main".to_string()],
        debug: VmDebugInfo::default(),
    };

    let mut main_returns = Vec::new();
    let _ = lowerer.lower_block(&main_fn.body, 0, &mut main_returns)?;

    let ret_pc = lowerer.code.len();
    for idx in main_returns {
        lowerer.patch_jmp(idx, ret_pc);
    }
    lowerer.code.push(Instr::Ret { reg: 0 });
    lowerer.debug.inline_frames.push(VmInlineFrame {
        fn_name: "main".to_string(),
        pc_start: 0,
        pc_end: lowerer.code.len(),
        call_depth: 0,
    });
    Ok((lowerer.code, lowerer.debug))
}

struct VmLowerer<'a> {
    fns: BTreeMap<String, &'a FnDecl>,
    enums: BTreeMap<String, &'a EnumDecl>,
    code: Vec<Instr>,
    next_reg: u16,
    scopes: Vec<BTreeMap<String, (u16, Option<i128>)>>,
    call_stack: Vec<String>,
    debug: VmDebugInfo,
}

impl<'a> VmLowerer<'a> {
    fn alloc_reg(&mut self) -> Result<u16, FrontendDiag> {
        let r = self.next_reg;
        self.next_reg = self.next_reg.checked_add(1).ok_or_else(|| {
            FrontendDiag::new(
                ERR_VM_REG_OVERFLOW,
                "register allocation exceeded u16::MAX",
                Span::zero(),
            )
        })?;
        Ok(r)
    }

    fn lookup_var(&self, name: &str) -> Option<(u16, Option<i128>)> {
        for scope in self.scopes.iter().rev() {
            if let Some(&entry) = scope.get(name) {
                return Some(entry);
            }
        }
        None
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

    fn current_fn_name(&self) -> String {
        self.call_stack
            .last()
            .cloned()
            .unwrap_or_else(|| "main".to_string())
    }

    fn lower_block(
        &mut self,
        block: &Block,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<Option<i128>, FrontendDiag> {
        self.scopes.push(BTreeMap::new());
        let mut last_val = None;
        let mut block_locals: Vec<(String, u16, usize)> = Vec::new();
        let cur_fn = self.current_fn_name();

        for stmt in &block.stmts {
            let stmt_pc_start = self.code.len();
            let span = stmt_span(stmt);
            match stmt {
                Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                    let r = self.alloc_reg()?;
                    let known = self.lower_expr(value, r, return_jumps)?;
                    let live_from = self.code.len();
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(name.clone(), (r, known));
                    }
                    block_locals.push((name.clone(), r, live_from));
                }
                Stmt::Assign { name, value, span } => {
                    let Some((target_reg, _)) = self.lookup_var(name) else {
                        return Err(FrontendDiag::new(
                            ERR_NAM_UNDEFINED,
                            format!("undefined variable `{name}` during VM assignment lowering"),
                            *span,
                        ));
                    };
                    let known = self.lower_expr(value, target_reg, return_jumps)?;
                    for scope in self.scopes.iter_mut().rev() {
                        if let Some(entry) = scope.get_mut(name) {
                            entry.1 = known;
                            break;
                        }
                    }
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    // Invalidate static constant tracking across outer scopes before loop mutation.
                    for scope in &mut self.scopes {
                        for entry in scope.values_mut() {
                            entry.1 = None;
                        }
                    }
                    let r_i = self.alloc_reg()?;
                    let r_end = self.alloc_reg()?;
                    let r_one = self.alloc_reg()?;
                    let _ = self.lower_expr(start, r_i, return_jumps)?;
                    let _ = self.lower_expr(end, r_end, return_jumps)?;
                    self.code.push(Instr::LoadImm { dst: r_one, val: 1 });

                    let loop_start = u32::try_from(self.code.len()).map_err(|_| {
                        FrontendDiag::new(
                            ERR_VM_CODE_LIMIT,
                            "VM bytecode length exceeded u32::MAX",
                            Span::zero(),
                        )
                    })?;
                    let r_diff = self.alloc_reg()?;
                    self.code.push(Instr::Sub {
                        dst: r_diff,
                        r1: r_end,
                        r2: r_i,
                    });
                    let br_exit = self.code.len();
                    self.code.push(Instr::BrZero {
                        reg: r_diff,
                        target: 0,
                    });

                    self.scopes
                        .push(BTreeMap::from([(var.clone(), (r_i, None))]));
                    let r_discard = self.alloc_reg()?;
                    let _ = self.lower_block(body, r_discard, return_jumps)?;
                    self.scopes.pop();

                    self.code.push(Instr::Add {
                        dst: r_i,
                        r1: r_i,
                        r2: r_one,
                    });
                    self.code.push(Instr::Jmp { target: loop_start });
                    let loop_end = self.code.len();
                    self.patch_jmp(br_exit, loop_end);
                }
                Stmt::Return { value, .. } => {
                    let known = self.lower_expr(value, dst, return_jumps)?;
                    last_val = known;
                    let jmp_idx = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });
                    return_jumps.push(jmp_idx);
                }
                Stmt::Expr { expr, .. } => {
                    let r = self.alloc_reg()?;
                    let _ = self.lower_expr(expr, r, return_jumps)?;
                }
            }
            let stmt_pc_end = self.code.len();
            if stmt_pc_end > stmt_pc_start {
                self.debug.pc_spans.push(VmPcSpan {
                    pc_start: stmt_pc_start,
                    pc_end: stmt_pc_end,
                    line: span.line,
                    col: span.col,
                    fn_name: cur_fn.clone(),
                });
            }
        }

        if let Some(tail) = &block.tail {
            let tail_pc_start = self.code.len();
            last_val = self.lower_expr(tail, dst, return_jumps)?;
            let tail_pc_end = self.code.len();
            if tail_pc_end > tail_pc_start {
                self.debug.pc_spans.push(VmPcSpan {
                    pc_start: tail_pc_start,
                    pc_end: tail_pc_end,
                    line: block.span.line,
                    col: block.span.col,
                    fn_name: cur_fn.clone(),
                });
            }
        }

        let block_pc_end = self.code.len();
        for (name, reg, pc_start) in block_locals {
            self.debug.locals.push(VmLocalVarRange {
                name,
                reg,
                pc_start,
                pc_end: block_pc_end,
                fn_name: cur_fn.clone(),
            });
        }

        self.scopes.pop();
        Ok(last_val)
    }

    fn lower_expr(
        &mut self,
        expr: &Expr,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<Option<i128>, FrontendDiag> {
        match expr {
            Expr::IntLit(v) => {
                self.code.push(Instr::LoadImm { dst, val: *v });
                Ok(Some(*v))
            }
            Expr::DecimalLit { mantissa, .. } => {
                self.code.push(Instr::LoadImm {
                    dst,
                    val: *mantissa,
                });
                Ok(Some(*mantissa))
            }
            Expr::DurationLit { millis, .. } => {
                self.code.push(Instr::LoadImm { dst, val: *millis });
                Ok(Some(*millis))
            }
            Expr::BoolLit(b) => {
                let v = if *b { 1 } else { 0 };
                self.code.push(Instr::LoadImm { dst, val: v });
                Ok(Some(v))
            }
            Expr::StrLit(_) => Err(FrontendDiag::new(
                ERR_VM_UNSUPPORTED_STR,
                "string literals cannot be lowered to `gift-vm` integer registers",
                Span::zero(),
            )),
            Expr::Var(name) => {
                let Some((src, known)) = self.lookup_var(name) else {
                    return Err(FrontendDiag::new(
                        ERR_NAM_UNDEFINED,
                        format!("undefined variable `{name}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                if dst != src {
                    self.code.push(Instr::Mov { dst, src });
                }
                Ok(known)
            }
            Expr::UnaryNeg(inner) => {
                let r_inner = self.alloc_reg()?;
                let v = self.lower_expr(inner, r_inner, return_jumps)?;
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
                Ok(v.and_then(|x| 0_i128.checked_sub(x)))
            }
            Expr::UnaryNot(inner) => {
                let r_inner = self.alloc_reg()?;
                let v = self.lower_expr(inner, r_inner, return_jumps)?;
                let br_zero = self.code.len();
                self.code.push(Instr::BrZero {
                    reg: r_inner,
                    target: 0,
                });
                self.code.push(Instr::LoadImm { dst, val: 0 });
                let jmp_end = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let is_zero_pc = self.code.len();
                self.code.push(Instr::LoadImm { dst, val: 1 });
                let end_pc = self.code.len();
                self.patch_jmp(br_zero, is_zero_pc);
                self.patch_jmp(jmp_end, end_pc);
                Ok(v.map(|x| if x == 0 { 1 } else { 0 }))
            }
            Expr::BinOp { op, lhs, rhs } => {
                let r1 = self.alloc_reg()?;
                let r2 = self.alloc_reg()?;
                let v1 = self.lower_expr(lhs, r1, return_jumps)?;
                let v2 = self.lower_expr(rhs, r2, return_jumps)?;
                match op {
                    BinOp::Add | BinOp::CheckedAdd => {
                        self.code.push(Instr::Add { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_add(b)))
                    }
                    BinOp::Sub | BinOp::CheckedSub => {
                        self.code.push(Instr::Sub { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_sub(b)))
                    }
                    BinOp::Mul | BinOp::CheckedMul => {
                        self.code.push(Instr::Mul { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_mul(b)))
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let (Some(a), Some(b)) = (v1, v2) {
                            if b == 0 {
                                return Err(FrontendDiag::new(
                                    ERR_VER_DIV_ZERO,
                                    format!(
                                        "{ERR_VER_DIV_ZERO}: division or modulo by zero during VM lowering"
                                    ),
                                    Span::zero(),
                                ));
                            }
                            let res = match op {
                                BinOp::CheckedDiv => a.checked_div(b),
                                BinOp::CheckedMod => a.checked_rem(b),
                                _ => None,
                            };
                            let Some(val) = res else {
                                return Err(FrontendDiag::new(
                                    ERR_VM_ARITH_OVERFLOW,
                                    "checked division/modulo overflowed i128",
                                    Span::zero(),
                                ));
                            };
                            self.code.push(Instr::LoadImm { dst, val });
                            Ok(Some(val))
                        } else {
                            Err(FrontendDiag::new(
                                ERR_VM_UNSUPPORTED_DIV,
                                "division/modulo on non-static register values is not supported by gift-vm ISA",
                                Span::zero(),
                            ))
                        }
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
                        Ok(v1
                            .zip(v2)
                            .map(|(a, b)| if a != 0 && b != 0 { 1 } else { 0 }))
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
                        Ok(v1
                            .zip(v2)
                            .map(|(a, b)| if a != 0 || b != 0 { 1 } else { 0 }))
                    }
                    BinOp::Eq => {
                        let r_diff = self.alloc_reg()?;
                        self.code.push(Instr::Sub {
                            dst: r_diff,
                            r1,
                            r2,
                        });
                        let br_idx = self.code.len();
                        self.code.push(Instr::BrZero {
                            reg: r_diff,
                            target: 0,
                        });
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let jmp_idx = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let eq_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br_idx, eq_pc);
                        self.patch_jmp(jmp_idx, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a == b { 1 } else { 0 }))
                    }
                    BinOp::Ne => {
                        let r_diff = self.alloc_reg()?;
                        self.code.push(Instr::Sub {
                            dst: r_diff,
                            r1,
                            r2,
                        });
                        let br_idx = self.code.len();
                        self.code.push(Instr::BrZero {
                            reg: r_diff,
                            target: 0,
                        });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_idx = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let eq_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br_idx, eq_pc);
                        self.patch_jmp(jmp_idx, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a != b { 1 } else { 0 }))
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if let (Some(a), Some(b)) = (v1, v2) {
                            let cmp = match op {
                                BinOp::Lt => a < b,
                                BinOp::Le => a <= b,
                                BinOp::Gt => a > b,
                                BinOp::Ge => a >= b,
                                _ => false,
                            };
                            let iv = if cmp { 1 } else { 0 };
                            self.code.push(Instr::LoadImm { dst, val: iv });
                            Ok(Some(iv))
                        } else {
                            Err(FrontendDiag::new(
                                ERR_VM_UNSUPPORTED_CMP,
                                "ordering comparison on non-static register values is not supported by gift-vm ISA",
                                Span::zero(),
                            ))
                        }
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let r_cond = self.alloc_reg()?;
                let cond_val = self.lower_expr(cond, r_cond, return_jumps)?;
                let br_idx = self.code.len();
                self.code.push(Instr::BrZero {
                    reg: r_cond,
                    target: 0,
                });
                let then_val = self.lower_expr(then_expr, dst, return_jumps)?;
                let jmp_idx = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let else_pc = self.code.len();
                let else_val = self.lower_expr(else_expr, dst, return_jumps)?;
                let end_pc = self.code.len();
                self.patch_jmp(br_idx, else_pc);
                self.patch_jmp(jmp_idx, end_pc);
                Ok(cond_val.and_then(|c| if c == 0 { else_val } else { then_val }))
            }
            Expr::Call { name, args } => {
                if self.call_stack.iter().any(|f| f == name) {
                    return Err(FrontendDiag::new(
                        ERR_VM_RECURSION,
                        format!(
                            "recursive call to `{name}` cannot be inlined into straight-line gift-vm bytecode"
                        ),
                        Span::zero(),
                    ));
                }
                let Some(&callee) = self.fns.get(name) else {
                    return Err(FrontendDiag::new(
                        ERR_NAM_UNDEFINED,
                        format!("undefined function `{name}` during VM lowering"),
                        Span::zero(),
                    ));
                };

                let mut param_scope = BTreeMap::new();
                let mut param_regs: Vec<(String, u16)> = Vec::new();
                for (param, arg) in callee.params.iter().zip(args.iter()) {
                    let r_arg = self.alloc_reg()?;
                    let arg_val = self.lower_expr(arg, r_arg, return_jumps)?;
                    param_scope.insert(param.name.clone(), (r_arg, arg_val));
                    param_regs.push((param.name.clone(), r_arg));
                }

                let frame_start = self.code.len();
                let call_depth = self.call_stack.len();
                self.call_stack.push(name.clone());
                let saved_scopes = std::mem::replace(&mut self.scopes, vec![param_scope]);
                let mut callee_returns = Vec::new();
                let res_val = self.lower_block(&callee.body, dst, &mut callee_returns)?;
                let after_callee = self.code.len();
                for idx in callee_returns {
                    self.patch_jmp(idx, after_callee);
                }
                self.scopes = saved_scopes;
                self.call_stack.pop();
                self.debug.inline_frames.push(VmInlineFrame {
                    fn_name: name.clone(),
                    pc_start: frame_start,
                    pc_end: after_callee,
                    call_depth,
                });
                for (param_name, reg) in param_regs {
                    self.debug.locals.push(VmLocalVarRange {
                        name: param_name,
                        reg,
                        pc_start: frame_start,
                        pc_end: after_callee,
                        fn_name: name.clone(),
                    });
                }
                Ok(res_val)
            }
            Expr::Perform {
                effect_name, op, ..
            } => Err(FrontendDiag::new(
                ERR_VM_EFFECTFUL,
                format!(
                    "cannot lower effect perform `{effect_name}.{op}` to pure gift-vm bytecode"
                ),
                Span::zero(),
            )),
            Expr::RecordLit { type_name, .. } => Err(FrontendDiag::new(
                ERR_VM_UNSUPPORTED_RECORD,
                format!(
                    "record literal `{type_name}` cannot be lowered to scalar gift-vm registers"
                ),
                Span::zero(),
            )),
            Expr::FieldAccess { field, .. } => Err(FrontendDiag::new(
                ERR_VM_UNSUPPORTED_RECORD,
                format!(
                    "record field access `.{field}` cannot be lowered to scalar gift-vm registers"
                ),
                Span::zero(),
            )),
            Expr::EnumVariant { enum_name, variant } => {
                let Some(&en) = self.enums.get(enum_name) else {
                    return Err(FrontendDiag::new(
                        ERR_TYP_UNKNOWN_VARIANT,
                        format!("unknown enum `{enum_name}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                let Some(tag) = en.variants.iter().position(|v| v == variant) else {
                    return Err(FrontendDiag::new(
                        ERR_TYP_UNKNOWN_VARIANT,
                        format!("unknown variant `{enum_name}.{variant}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                let val = tag as i128;
                self.code.push(Instr::LoadImm { dst, val });
                Ok(Some(val))
            }
            Expr::Match { scrutinee, arms } => {
                let r_scrut = self.alloc_reg()?;
                let scrut_val = self.lower_expr(scrutinee, r_scrut, return_jumps)?;
                let mut end_jmps = Vec::new();
                let mut matched_val = None;

                for arm in arms {
                    let Some(&en) = self.enums.get(&arm.enum_name) else {
                        return Err(FrontendDiag::new(
                            ERR_TYP_UNKNOWN_VARIANT,
                            format!("unknown enum `{}` during VM lowering", arm.enum_name),
                            arm.span,
                        ));
                    };
                    let Some(tag_idx) = en.variants.iter().position(|v| v == &arm.variant) else {
                        return Err(FrontendDiag::new(
                            ERR_TYP_UNKNOWN_VARIANT,
                            format!(
                                "unknown variant `{}.{}` during VM lowering",
                                arm.enum_name, arm.variant
                            ),
                            arm.span,
                        ));
                    };
                    let tag = tag_idx as i128;
                    let r_tag = self.alloc_reg()?;
                    self.code.push(Instr::LoadImm {
                        dst: r_tag,
                        val: tag,
                    });
                    let r_diff = self.alloc_reg()?;
                    self.code.push(Instr::Sub {
                        dst: r_diff,
                        r1: r_scrut,
                        r2: r_tag,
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
                    let arm_val = self.lower_expr(&arm.body, dst, return_jumps)?;
                    if scrut_val == Some(tag) {
                        matched_val = arm_val;
                    }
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
                Ok(matched_val)
            }
            Expr::Block(block) => self.lower_block(block, dst, return_jumps),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_main_to_vm_with_debug_matches_bytecode_and_records_metadata() {
        let prog = Program {
            module: None,
            uses: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            specs: Vec::new(),
            effects: Vec::new(),
            designs: Vec::new(),
            functions: vec![
                FnDecl {
                    name: "add_one".to_string(),
                    type_params: Vec::new(),
                    params: vec![Param {
                        name: "x".to_string(),
                        ty: Type::Int,
                        span: Span::new(0, 1, 1, 1),
                    }],
                    ret_ty: Type::Int,
                    effects: std::collections::BTreeSet::new(),
                    body: Block {
                        stmts: vec![Stmt::Let {
                            name: "y".to_string(),
                            ty: Some(Type::Int),
                            value: Expr::BinOp {
                                op: BinOp::Add,
                                lhs: Box::new(Expr::Var("x".to_string())),
                                rhs: Box::new(Expr::IntLit(1)),
                            },
                            span: Span::new(10, 20, 2, 5),
                        }],
                        tail: Some(Box::new(Expr::Var("y".to_string()))),
                        span: Span::new(10, 25, 3, 5),
                    },
                    span: Span::new(0, 25, 1, 1),
                },
                FnDecl {
                    name: "main".to_string(),
                    type_params: Vec::new(),
                    params: Vec::new(),
                    ret_ty: Type::Int,
                    effects: std::collections::BTreeSet::new(),
                    body: Block {
                        stmts: vec![Stmt::Let {
                            name: "seed".to_string(),
                            ty: Some(Type::Int),
                            value: Expr::IntLit(41),
                            span: Span::new(30, 42, 6, 5),
                        }],
                        tail: Some(Box::new(Expr::Call {
                            name: "add_one".to_string(),
                            args: vec![Expr::Var("seed".to_string())],
                        })),
                        span: Span::new(30, 60, 7, 5),
                    },
                    span: Span::new(26, 60, 5, 1),
                },
            ],
        };

        let plain = lower_main_to_vm(&prog);
        let with_dbg = lower_main_to_vm_with_debug(&prog);
        assert!(plain.is_ok(), "lower_main_to_vm failed: {plain:?}");
        assert!(
            with_dbg.is_ok(),
            "lower_main_to_vm_with_debug failed: {with_dbg:?}"
        );
        if let (Ok(code_plain), Ok((code_dbg, dbg))) = (plain, with_dbg) {
            assert_eq!(code_plain, code_dbg, "bytecode must be bit-exact identical");
            assert!(!dbg.pc_spans.is_empty());
            assert!(dbg.pc_spans.iter().all(|s| s.pc_start < s.pc_end));
            assert!(dbg.inline_frames.iter().any(|f| f.fn_name == "main"));
            assert!(dbg.inline_frames.iter().any(|f| f.fn_name == "add_one"));
            assert!(
                dbg.locals
                    .iter()
                    .any(|l| l.name == "x" && l.fn_name == "add_one")
            );
            assert!(
                dbg.locals
                    .iter()
                    .any(|l| l.name == "y" && l.fn_name == "add_one")
            );
            assert!(
                dbg.locals
                    .iter()
                    .any(|l| l.name == "seed" && l.fn_name == "main")
            );
        }
    }
}
