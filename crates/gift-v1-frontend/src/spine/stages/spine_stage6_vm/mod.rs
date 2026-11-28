//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Stage 5 -> 6 Full-Feature `gift-vm` Bridge.
//!
//! Lowers a real parsed `crate::Program` entry function directly into
//! `crate::vm_full_compiler::CompiledProgram` and executes it under its exact
//! static `wcf_upper` worst-case fuel bound.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing modules in `gift-v1-frontend`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//!
//!   Exhaustive matching on `crate::Stmt`, `crate::Expr`, and `crate::BinOp`
//!   (no silent `_ =>` drops; unsupported constructs return explicit `Err(String)`)

mod lowerer;
mod lowerer_expr;
#[path = "bytecode_compiler.rs"]
mod p1_compiler;
#[path = "bytecode_executor.rs"]
mod p1_executor;
#[path = "vm_lexer.rs"]
mod p1_lexer;

#[cfg(test)]
mod tests;

use crate::Program;
use crate::vm_full_compiler::{
    CompiledProgram, EffectHandlerTable, VmExecResult, VmVal, exec_vm, exec_vm_with_effects,
};

use lowerer::VmLowerer;

pub use p1_compiler::{compile_p1_program_to_vm, compile_p1_source_to_vm};
pub use p1_executor::{P1VmExecResult, P1VmOp, P1VmProgram, run_p1_vm_program};

/// Deterministic execution result of running a parsed Gift program on `gift-vm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineVmRun {
    pub entry_fn: String,
    pub value: VmVal,
    pub fuel_used: u64,
    pub wcf_upper: u64,
}

/// Compiles a parsed `crate::Program` entry function directly into a
/// `vm_full_compiler::CompiledProgram` with exact static `wcf_upper` fuel bound.
pub fn compile_program_to_vm(program: &Program, entry_fn: &str) -> Result<CompiledProgram, String> {
    let lowerer = VmLowerer::new(program)?;
    lowerer.lower_entry(entry_fn)
}

/// Compiles a parsed `crate::Program` entry function (allowing declared effects)
/// into a `vm_full_compiler::CompiledProgram` for deterministic execution with an
/// explicit [`EffectHandlerTable`].
pub fn compile_program_to_vm_with_effects(
    program: &Program,
    entry_fn: &str,
) -> Result<CompiledProgram, String> {
    let lowerer = VmLowerer::new(program)?;
    lowerer.lower_entry_inner(entry_fn, true)
}

/// Compiles and executes an effectful (or pure) `crate::Program` entry function
/// on `gift-vm` with a caller-supplied deterministic [`EffectHandlerTable`].
pub fn run_program_on_vm_with_effects(
    program: &Program,
    entry_fn: &str,
    fuel_override: Option<u64>,
    effects: &mut EffectHandlerTable,
) -> Result<SpineVmRun, String> {
    let compiled = compile_program_to_vm_with_effects(program, entry_fn)?;
    let fuel_limit = fuel_override.unwrap_or(compiled.wcf_upper);

    match exec_vm_with_effects(&compiled, fuel_limit, effects) {
        VmExecResult::Ok { value, fuel_used } => Ok(SpineVmRun {
            entry_fn: entry_fn.to_string(),
            value,
            fuel_used,
            wcf_upper: compiled.wcf_upper,
        }),
        VmExecResult::OutOfFuel => Err(format!(
            "E-VM-OUT-OF-FUEL: execution of `{entry_fn}` exhausted fuel limit {fuel_limit} (wcf_upper={})",
            compiled.wcf_upper
        )),
        VmExecResult::ArithmeticOverflow => Err(format!(
            "E-VM-ARITH-OVERFLOW: checked i128 arithmetic overflow in `{entry_fn}`"
        )),
        VmExecResult::DivisionByZero => Err(format!(
            "E-VM-DIV-BY-ZERO: division by zero in `{entry_fn}`"
        )),
        VmExecResult::TypeTrap(msg) => Err(format!("E-VM-TYPE-TRAP: {msg}")),
    }
}

/// Compiles and executes a parsed `crate::Program` entry function on `gift-vm`,
/// using `fuel_override` if provided or the exact static `wcf_upper` bound otherwise.
pub fn run_program_on_vm(
    program: &Program,
    entry_fn: &str,
    fuel_override: Option<u64>,
) -> Result<SpineVmRun, String> {
    let compiled = compile_program_to_vm(program, entry_fn)?;
    let fuel_limit = fuel_override.unwrap_or(compiled.wcf_upper);

    match exec_vm(&compiled, fuel_limit) {
        VmExecResult::Ok { value, fuel_used } => Ok(SpineVmRun {
            entry_fn: entry_fn.to_string(),
            value,
            fuel_used,
            wcf_upper: compiled.wcf_upper,
        }),
        VmExecResult::OutOfFuel => Err(format!(
            "E-VM-OUT-OF-FUEL: execution of `{entry_fn}` exhausted fuel limit {fuel_limit} (wcf_upper={})",
            compiled.wcf_upper
        )),
        VmExecResult::ArithmeticOverflow => Err(format!(
            "E-VM-ARITH-OVERFLOW: checked i128 arithmetic overflow in `{entry_fn}`"
        )),
        VmExecResult::DivisionByZero => Err(format!(
            "E-VM-DIV-BY-ZERO: division by zero in `{entry_fn}`"
        )),
        VmExecResult::TypeTrap(msg) => Err(format!("E-VM-TYPE-TRAP: {msg}")),
    }
}
