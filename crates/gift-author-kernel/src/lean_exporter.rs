//! Stage 9 Zero-Mathlib `.gift` -> `Spec.lean` Exporter with PTXLean4 Dual
//! Non-Vacuity Witnesses (`src/lean_exporter.rs`).
//!
//! Strictly enforces Gift M0/M1/Stage 9 iron laws:
//! - `#![forbid(unsafe_code)]`
//! - Pure `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`) for bit-identical determinism
//! - Exact discrete integers (`i128`) only (zero floating-point arithmetic)
//! - Zero `.unwrap()` calls
//! - Pre-export SMT satisfiability gate via `crate::smt_solver::solve_with_mus`:
//!   vacuous preconditions are rejected with `Err("VacuousPrecondition")` before emission
//! - PTXLean4 dual non-vacuity witnesses (`T_pre_nonempty` and `T_step_nontrivial`)
//! - Guaranteed zero `sorry`, zero `import Mathlib`, and zero custom `axiom` in emitted Lean 4.36.0

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::smt_solver::{
    ConstraintPriority, LinearAtom, RelOp, SmtBudget, SmtConstraint, SmtVerdict, solve_with_mus,
};

pub const LEAN_EXPORT_SCHEMA: &str = "gift.lean4-spec-export/1";
pub const LEAN_TARGET_VERSION: &str = "4.36.0";

const MAX_IDENTIFIER_LEN: usize = 64;

const LEAN_RESERVED_KEYWORDS: &[&str] = &[
    "abbrev",
    "axiom",
    "by",
    "class",
    "def",
    "deriving",
    "do",
    "else",
    "end",
    "example",
    "exists",
    "false",
    "for",
    "forall",
    "fun",
    "have",
    "if",
    "import",
    "in",
    "inductive",
    "instance",
    "let",
    "match",
    "mutual",
    "namespace",
    "open",
    "opaque",
    "private",
    "protected",
    "section",
    "set_option",
    "sorry",
    "structure",
    "theorem",
    "true",
    "universe",
    "variable",
    "where",
    "with",
    "Prop",
    "Type",
    "Sort",
    "Int",
    "Nat",
    "Bool",
    "State",
    "Inv",
    "step",
    "witnessPre",
    "witnessStepPre",
    "T_pre_nonempty",
    "T_step_nontrivial",
];

/// Input specification for exporting a Gift state-transition spec to zero-Mathlib Lean 4.36.0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeanExportSpec {
    pub module_name: String,
    /// Ordered list of `(field_name, min_bound, max_bound)` for `structure State`.
    pub state_fields: Vec<(String, i128, i128)>,
    /// Precondition / state invariants expressed as deterministic QF_LIA constraints.
    pub invariants: Vec<SmtConstraint>,
    /// Deterministic state transition deltas (`field_name -> delta`) for `def step`.
    pub step_delta: BTreeMap<String, i128>,
}

/// Verified zero-Mathlib Lean 4.36.0 export artifact with concrete SMT witness models.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeanExportArtifact {
    pub schema: String,
    pub lean_version: String,
    pub module_name: String,
    pub lean_source: String,
    pub pre_witness_model: BTreeMap<String, i128>,
    pub step_pre_witness_model: BTreeMap<String, i128>,
    pub step_post_witness_model: BTreeMap<String, i128>,
    pub verified_zero_sorry: bool,
    pub verified_zero_mathlib: bool,
    pub verified_zero_custom_axiom: bool,
}

fn is_valid_ident_segment(seg: &str) -> bool {
    if seg.is_empty() || seg.len() > MAX_IDENTIFIER_LEN {
        return false;
    }
    let bytes = seg.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    if seg == "_" {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

fn validate_module_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("InvalidModuleName: module_name must not be empty".to_owned());
    }
    for seg in name.split('.') {
        if !is_valid_ident_segment(seg) {
            return Err(format!(
                "InvalidModuleName: invalid segment '{seg}' in '{name}'"
            ));
        }
        if LEAN_RESERVED_KEYWORDS.contains(&seg) {
            return Err(format!(
                "InvalidModuleName: segment '{seg}' is a reserved Lean keyword"
            ));
        }
    }
    Ok(())
}

fn validate_field_name(name: &str) -> Result<(), String> {
    if !is_valid_ident_segment(name) {
        return Err(format!("InvalidFieldName: '{name}'"));
    }
    if LEAN_RESERVED_KEYWORDS.contains(&name) {
        return Err(format!(
            "InvalidFieldName: '{name}' is a reserved Lean keyword"
        ));
    }
    Ok(())
}

fn format_lean_int(v: i128) -> String {
    if v < 0 {
        format!("(-{})", v.unsigned_abs())
    } else {
        v.to_string()
    }
}

fn format_lean_relop(op: RelOp) -> &'static str {
    match op {
        RelOp::Eq => "=",
        RelOp::Ne => "≠",
        RelOp::Lt => "<",
        RelOp::Le => "≤",
        RelOp::Gt => ">",
        RelOp::Ge => "≥",
    }
}

fn format_lean_atom(atom: &LinearAtom) -> Result<String, String> {
    match atom {
        LinearAtom::Bound { var, op, value } => Ok(format!(
            "(s.{var} {} {})",
            format_lean_relop(*op),
            format_lean_int(*value)
        )),
        LinearAtom::DiffLe {
            lhs,
            rhs,
            rhs_const,
        } => Ok(format!(
            "(s.{lhs} - s.{rhs} ≤ {})",
            format_lean_int(*rhs_const)
        )),
        LinearAtom::BoolLit { var, .. } => Err(format!(
            "UnsupportedBoolAtom: '{var}' cannot be lowered into Int-only State"
        )),
    }
}

fn shift_atom_for_post(
    atom: &LinearAtom,
    step_delta: &BTreeMap<String, i128>,
) -> Result<LinearAtom, String> {
    match atom {
        LinearAtom::Bound { var, op, value } => {
            let delta = step_delta.get(var).copied().unwrap_or(0);
            let shifted = value
                .checked_sub(delta)
                .ok_or_else(|| format!("IntegerOverflowInStepShift: field '{var}'"))?;
            Ok(LinearAtom::Bound {
                var: var.clone(),
                op: *op,
                value: shifted,
            })
        }
        LinearAtom::DiffLe {
            lhs,
            rhs,
            rhs_const,
        } => {
            let d_lhs = step_delta.get(lhs).copied().unwrap_or(0);
            let d_rhs = step_delta.get(rhs).copied().unwrap_or(0);
            let shifted = rhs_const
                .checked_sub(d_lhs)
                .and_then(|v| v.checked_add(d_rhs))
                .ok_or_else(|| format!("IntegerOverflowInStepShift: diff '{lhs} - {rhs}'"))?;
            Ok(LinearAtom::DiffLe {
                lhs: lhs.clone(),
                rhs: rhs.clone(),
                rhs_const: shifted,
            })
        }
        LinearAtom::BoolLit { var, .. } => Err(format!(
            "UnsupportedBoolAtom: '{var}' cannot be lowered into Int-only State"
        )),
    }
}

fn build_pre_constraints(spec: &LeanExportSpec) -> Result<Vec<SmtConstraint>, String> {
    let mut constraints: Vec<SmtConstraint> = Vec::new();
    for (idx, (field, min_bound, max_bound)) in spec.state_fields.iter().enumerate() {
        constraints.push(SmtConstraint {
            id: format!("__bound_min_{idx:04}_{field}"),
            label: format!("{field} >= {min_bound}"),
            priority: ConstraintPriority::Hard,
            atom: LinearAtom::Bound {
                var: field.clone(),
                op: RelOp::Ge,
                value: *min_bound,
            },
        });
        constraints.push(SmtConstraint {
            id: format!("__bound_max_{idx:04}_{field}"),
            label: format!("{field} <= {max_bound}"),
            priority: ConstraintPriority::Hard,
            atom: LinearAtom::Bound {
                var: field.clone(),
                op: RelOp::Le,
                value: *max_bound,
            },
        });
    }
    for (idx, inv) in spec.invariants.iter().enumerate() {
        constraints.push(SmtConstraint {
            id: format!("__inv_{idx:04}_{}", inv.id),
            label: inv.label.clone(),
            priority: inv.priority,
            atom: inv.atom.clone(),
        });
    }
    Ok(constraints)
}

fn build_post_shifted_constraints(
    pre_constraints: &[SmtConstraint],
    step_delta: &BTreeMap<String, i128>,
) -> Result<Vec<SmtConstraint>, String> {
    let mut combined: Vec<SmtConstraint> = Vec::with_capacity(pre_constraints.len() * 2);
    combined.extend(pre_constraints.iter().cloned());
    for c in pre_constraints {
        let shifted_atom = shift_atom_for_post(&c.atom, step_delta)?;
        combined.push(SmtConstraint {
            id: format!("__post_{}", c.id),
            label: format!("post({})", c.label),
            priority: c.priority,
            atom: shifted_atom,
        });
    }
    Ok(combined)
}

fn extract_ordered_model(
    fields: &[(String, i128, i128)],
    int_model: &BTreeMap<String, i128>,
) -> Result<BTreeMap<String, i128>, String> {
    let mut out = BTreeMap::new();
    for (field, _, _) in fields {
        let val = int_model
            .get(field)
            .copied()
            .ok_or_else(|| format!("MissingModelField: '{field}'"))?;
        out.insert(field.clone(), val);
    }
    Ok(out)
}

fn emit_omega_conjunction_proof(clause_count: usize, indent: &str) -> String {
    if clause_count <= 1 {
        format!("{indent}omega\n")
    } else {
        let pieces: Vec<&str> = vec!["by omega"; clause_count];
        format!("{indent}refine ⟨{}⟩\n", pieces.join(", "))
    }
}

fn emit_state_literal(
    fields: &[(String, i128, i128)],
    model: &BTreeMap<String, i128>,
) -> Result<String, String> {
    let mut lines = Vec::with_capacity(fields.len());
    for (field, _, _) in fields {
        let val = model
            .get(field)
            .copied()
            .ok_or_else(|| format!("MissingModelField: '{field}'"))?;
        lines.push(format!("  {field} := {}", format_lean_int(val)));
    }
    Ok(format!("{{\n{}\n}}", lines.join("\n")))
}

fn contains_lean_word(source: &str, word: &str) -> bool {
    let bytes = source.as_bytes();
    let wlen = word.len();
    let mut start = 0usize;
    while let Some(pos) = source[start..].find(word) {
        let abs = start + pos;
        let left_ok = abs == 0
            || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
        let right_idx = abs + wlen;
        let right_ok = right_idx >= bytes.len()
            || !(bytes[right_idx].is_ascii_alphanumeric() || bytes[right_idx] == b'_');
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn verify_clean_lean_source(source: &str) -> Result<(bool, bool, bool), String> {
    let has_sorry = contains_lean_word(source, "sorry");
    let has_mathlib = source.contains("import Mathlib");
    let has_axiom = contains_lean_word(source, "axiom");
    if has_sorry {
        return Err("ForbiddenSorryInGeneratedLean".to_owned());
    }
    if has_mathlib {
        return Err("ForbiddenMathlibImportInGeneratedLean".to_owned());
    }
    if has_axiom {
        return Err("ForbiddenCustomAxiomInGeneratedLean".to_owned());
    }
    Ok((!has_sorry, !has_mathlib, !has_axiom))
}

/// Exports a Gift specification into a self-contained, zero-Mathlib Lean 4.36.0
/// module with PTXLean4 dual non-vacuity witnesses (`T_pre_nonempty` and
/// `T_step_nontrivial`).
///
/// Preconditions are checked with `crate::smt_solver::solve_with_mus` prior to
/// emission; any UNSAT (vacuous) precondition is rejected with
/// `Err("VacuousPrecondition")`.
pub fn export_lean4_spec(spec: &LeanExportSpec) -> Result<LeanExportArtifact, String> {
    validate_module_name(&spec.module_name)?;

    if spec.state_fields.is_empty() {
        return Err("EmptyStateFields: at least one Int state field is required".to_owned());
    }

    let mut declared_fields: BTreeSet<String> = BTreeSet::new();
    for (field, _, _) in &spec.state_fields {
        validate_field_name(field)?;
        if !declared_fields.insert(field.clone()) {
            return Err(format!("DuplicateStateField: '{field}'"));
        }
    }

    for inv in &spec.invariants {
        match &inv.atom {
            LinearAtom::Bound { var, .. } => {
                if !declared_fields.contains(var) {
                    return Err(format!("UnknownStateField: '{var}'"));
                }
            }
            LinearAtom::DiffLe { lhs, rhs, .. } => {
                if !declared_fields.contains(lhs) {
                    return Err(format!("UnknownStateField: '{lhs}'"));
                }
                if !declared_fields.contains(rhs) {
                    return Err(format!("UnknownStateField: '{rhs}'"));
                }
            }
            LinearAtom::BoolLit { var, .. } => {
                return Err(format!(
                    "UnsupportedBoolAtom: '{var}' cannot be lowered into Int-only State"
                ));
            }
        }
    }

    for field in spec.step_delta.keys() {
        if !declared_fields.contains(field) {
            return Err(format!("UnknownStepDeltaField: '{field}'"));
        }
    }

    // 1. Synthesize concrete precondition witness model M via deterministic SMT solver.
    let pre_constraints = build_pre_constraints(spec)?;
    let budget = SmtBudget {
        max_constraints: pre_constraints.len().saturating_mul(2).max(256),
        max_variables: declared_fields.len().saturating_add(16).max(128),
        max_mus_steps: 1024,
    };

    let pre_report = solve_with_mus(&pre_constraints, budget);
    let pre_witness_model = match pre_report.verdict {
        SmtVerdict::Sat { int_model, .. } => extract_ordered_model(&spec.state_fields, &int_model)?,
        SmtVerdict::Unsat { .. } => {
            return Err("VacuousPrecondition".to_owned());
        }
        SmtVerdict::BudgetExceeded { reason } => {
            return Err(format!("SmtBudgetExceeded: {reason}"));
        }
    };

    // 2. Synthesize dual non-vacuity transition witness model M_step satisfying
    //    both Inv(M_step) and Inv(step(M_step)).
    let dual_constraints = build_post_shifted_constraints(&pre_constraints, &spec.step_delta)?;
    let dual_report = solve_with_mus(&dual_constraints, budget);
    let step_pre_witness_model = match dual_report.verdict {
        SmtVerdict::Sat { int_model, .. } => extract_ordered_model(&spec.state_fields, &int_model)?,
        SmtVerdict::Unsat { .. } => {
            return Err("VacuousTransition".to_owned());
        }
        SmtVerdict::BudgetExceeded { reason } => {
            return Err(format!("SmtBudgetExceeded: {reason}"));
        }
    };

    let mut step_post_witness_model = BTreeMap::new();
    for (field, _, _) in &spec.state_fields {
        let pre_val = step_pre_witness_model
            .get(field)
            .copied()
            .ok_or_else(|| format!("MissingModelField: '{field}'"))?;
        let delta = spec.step_delta.get(field).copied().unwrap_or(0);
        let post_val = pre_val
            .checked_add(delta)
            .ok_or_else(|| format!("IntegerOverflowInPostWitness: field '{field}'"))?;
        step_post_witness_model.insert(field.clone(), post_val);
    }

    // Determine first field with a non-zero step delta for proving `step s ≠ s`.
    let changed_field: Option<String> = spec
        .state_fields
        .iter()
        .find(|(field, _, _)| spec.step_delta.get(field).copied().unwrap_or(0) != 0)
        .map(|(field, _, _)| field.clone());

    // 3. Collect all Inv clauses in deterministic order (field bounds + invariants).
    let mut inv_clauses: Vec<String> = Vec::with_capacity(pre_constraints.len());
    for (field, min_bound, max_bound) in &spec.state_fields {
        inv_clauses.push(format!("(s.{field} ≥ {})", format_lean_int(*min_bound)));
        inv_clauses.push(format!("(s.{field} ≤ {})", format_lean_int(*max_bound)));
    }
    for inv in &spec.invariants {
        inv_clauses.push(format_lean_atom(&inv.atom)?);
    }

    // 4. Emit zero-Mathlib Lean 4.36.0 source.
    let mut out = String::new();
    out.push_str("-- Auto-generated by Gift Stage 9 Zero-Mathlib Lean 4.36.0 Exporter\n");
    out.push_str("-- Pure Lean 4 core only; dual non-vacuity witnesses synthesized via QF_LIA SMT.\n\n");
    out.push_str(&format!("namespace {}\n\n", spec.module_name));

    // structure State
    out.push_str("structure State where\n");
    for (field, _, _) in &spec.state_fields {
        out.push_str(&format!("  {field} : Int\n"));
    }
    out.push_str("deriving Repr, DecidableEq\n\n");

    // def Inv (s : State) : Prop
    out.push_str("def Inv (s : State) : Prop :=\n");
    for (idx, clause) in inv_clauses.iter().enumerate() {
        if idx + 1 < inv_clauses.len() {
            out.push_str(&format!("  {clause} ∧\n"));
        } else {
            out.push_str(&format!("  {clause}\n"));
        }
    }
    out.push('\n');

    // def step (s : State) : State
    out.push_str("def step (s : State) : State :=\n  {\n");
    for (field, _, _) in &spec.state_fields {
        let delta = spec.step_delta.get(field).copied().unwrap_or(0);
        if delta == 0 {
            out.push_str(&format!("    {field} := s.{field}\n"));
        } else if delta > 0 {
            out.push_str(&format!("    {field} := s.{field} + {delta}\n"));
        } else {
            out.push_str(&format!(
                "    {field} := s.{field} - {}\n",
                delta.unsigned_abs()
            ));
        }
    }
    out.push_str("  }\n\n");

    // Concrete witnessPre from SMT model M
    let pre_lit = emit_state_literal(&spec.state_fields, &pre_witness_model)?;
    out.push_str(&format!("def witnessPre : State :=\n{pre_lit}\n\n"));

    // Witness 1: theorem T_pre_nonempty : ∃ s, Inv s
    out.push_str("theorem T_pre_nonempty : ∃ s, Inv s := by\n");
    out.push_str("  refine ⟨witnessPre, ?_⟩\n");
    out.push_str("  dsimp [Inv, witnessPre]\n");
    out.push_str(&emit_omega_conjunction_proof(inv_clauses.len(), "  "));
    out.push('\n');

    // Concrete witnessStepPre from dual SMT model
    let step_pre_lit = emit_state_literal(&spec.state_fields, &step_pre_witness_model)?;
    out.push_str(&format!("def witnessStepPre : State :=\n{step_pre_lit}\n\n"));

    // Witness 2: theorem T_step_nontrivial
    match changed_field {
        Some(diff_field) => {
            out.push_str(
                "theorem T_step_nontrivial : ∃ s, Inv s ∧ Inv (step s) ∧ step s ≠ s := by\n",
            );
            out.push_str("  refine ⟨witnessStepPre, ?_, ?_, ?_⟩\n");
            out.push_str("  · dsimp [Inv, witnessStepPre]\n");
            out.push_str(&emit_omega_conjunction_proof(inv_clauses.len(), "    "));
            out.push_str("  · dsimp [Inv, step, witnessStepPre]\n");
            out.push_str(&emit_omega_conjunction_proof(inv_clauses.len(), "    "));
            out.push_str("  · intro h\n");
            out.push_str(&format!(
                "    have hfield := congrArg State.{diff_field} h\n"
            ));
            out.push_str("    dsimp [step, witnessStepPre] at hfield\n");
            out.push_str("    omega\n\n");
        }
        None => {
            out.push_str("theorem T_step_nontrivial : ∃ s, Inv s ∧ Inv (step s) := by\n");
            out.push_str("  refine ⟨witnessStepPre, ?_, ?_⟩\n");
            out.push_str("  · dsimp [Inv, witnessStepPre]\n");
            out.push_str(&emit_omega_conjunction_proof(inv_clauses.len(), "    "));
            out.push_str("  · dsimp [Inv, step, witnessStepPre]\n");
            out.push_str(&emit_omega_conjunction_proof(inv_clauses.len(), "    "));
            out.push('\n');
        }
    }

    out.push_str(&format!("end {}\n", spec.module_name));

    let (verified_zero_sorry, verified_zero_mathlib, verified_zero_custom_axiom) =
        verify_clean_lean_source(&out)?;

    Ok(LeanExportArtifact {
        schema: LEAN_EXPORT_SCHEMA.to_owned(),
        lean_version: LEAN_TARGET_VERSION.to_owned(),
        module_name: spec.module_name.clone(),
        lean_source: out,
        pre_witness_model,
        step_pre_witness_model,
        step_post_witness_model,
        verified_zero_sorry,
        verified_zero_mathlib,
        verified_zero_custom_axiom,
    })
}
