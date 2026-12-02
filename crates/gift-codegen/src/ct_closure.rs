// SPDX-License-Identifier: MPL-2.0
//! Constant-time `.text.gift_ct` downward cloning closure & `G-CT-1..G-CT-4` static verifier.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Simplified codegen instruction for CT lowering verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CtOp {
    /// Secret-tainted branch (violates `G-CT-1`).
    Branch { cond_secret: bool },
    /// Branchless constant-time select (`cmov`/`csel`, satisfies `G-CT-1`).
    CtSelect { cond_secret: bool },
    /// Memory load indexed by operand (secret index violates `G-CT-2`).
    Load { index_secret: bool },
    /// Variable-latency div/rem (secret operand violates `G-CT-3`).
    DivRem { operand_secret: bool },
    /// Static direct call (triggers downward CT closure into `.text.gift_ct`).
    DirectCall { callee: String },
    /// Dynamic `port` / function-pointer indirect call (violates `G-CT-4` inside CT).
    IndirectPortCall { port_name: String },
    /// Constant-time ALU op (`add`/`sub`/`xor`/`and`/`or`).
    CtAlu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtFunction {
    pub name: String,
    pub is_ct_entry: bool,
    pub ops: Vec<CtOp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CtViolation {
    GCt1SecretBranch {
        func: String,
        op_idx: usize,
    },
    GCt2SecretMemIndex {
        func: String,
        op_idx: usize,
    },
    GCt3SecretVarLatencyDiv {
        func: String,
        op_idx: usize,
    },
    GCt4IndirectCallInCt {
        func: String,
        op_idx: usize,
        port: String,
    },
    MissingCallee {
        caller: String,
        callee: String,
    },
}

/// Output of the downward CT cloning closure pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtClosureResult {
    /// Deterministic sorted set of functions placed in `.text.gift_ct`.
    pub ct_section_functions: BTreeSet<String>,
    pub violations: Vec<CtViolation>,
}

/// Computes the transitive downward closure of all CT functions into `.text.gift_ct`
/// and verifies `G-CT-1..G-CT-4` on every function in the closure.
pub fn run_ct_closure_pass(functions: &[CtFunction]) -> CtClosureResult {
    let fn_map: BTreeMap<&str, &CtFunction> =
        functions.iter().map(|f| (f.name.as_str(), f)).collect();

    let mut ct_set = BTreeSet::new();
    let mut queue = VecDeque::new();
    for f in functions {
        if f.is_ct_entry && ct_set.insert(f.name.clone()) {
            queue.push_back(f.name.clone());
        }
    }

    let mut violations = Vec::new();
    while let Some(fname) = queue.pop_front() {
        let Some(func) = fn_map.get(fname.as_str()) else {
            continue;
        };
        for (idx, op) in func.ops.iter().enumerate() {
            match op {
                CtOp::Branch { cond_secret: true } => {
                    violations.push(CtViolation::GCt1SecretBranch {
                        func: fname.clone(),
                        op_idx: idx,
                    });
                }
                CtOp::Load { index_secret: true } => {
                    violations.push(CtViolation::GCt2SecretMemIndex {
                        func: fname.clone(),
                        op_idx: idx,
                    });
                }
                CtOp::DivRem {
                    operand_secret: true,
                } => {
                    violations.push(CtViolation::GCt3SecretVarLatencyDiv {
                        func: fname.clone(),
                        op_idx: idx,
                    });
                }
                CtOp::IndirectPortCall { port_name } => {
                    violations.push(CtViolation::GCt4IndirectCallInCt {
                        func: fname.clone(),
                        op_idx: idx,
                        port: port_name.clone(),
                    });
                }
                CtOp::DirectCall { callee } => {
                    if !fn_map.contains_key(callee.as_str()) {
                        violations.push(CtViolation::MissingCallee {
                            caller: fname.clone(),
                            callee: callee.clone(),
                        });
                    } else if ct_set.insert(callee.clone()) {
                        queue.push_back(callee.clone());
                    }
                }
                CtOp::Branch { cond_secret: false }
                | CtOp::CtSelect { .. }
                | CtOp::Load {
                    index_secret: false,
                }
                | CtOp::DivRem {
                    operand_secret: false,
                }
                | CtOp::CtAlu => {}
            }
        }
    }

    CtClosureResult {
        ct_section_functions: ct_set,
        violations,
    }
}

#[cfg(test)]
#[path = "ct_closure_tests.rs"]
mod tests;
