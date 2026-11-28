//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Diagnostic adapters converting stage-specific diagnostics into [`UnifiedDiagnostic`].

use crate::spine_driver::{STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, UnifiedDiagnostic};
use crate::spine_stage1_cst_hir::SpineDiagnostic;
use crate::spine_stage3_thir::ThirDiagnostic;
use crate::spine_stage4_mir::MirDiagnostic;
use crate::spine_stage5_verify::VerifyDiagnostic;

use super::{ERR_MOD_DUPLICATE_DESIGN, ERR_PKG_SYMBOL_COLLISION};

// ============================================================================
// Diagnostic Adapters
// ============================================================================

pub(super) fn from_stage1_diag(d: SpineDiagnostic) -> UnifiedDiagnostic {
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

pub(super) fn from_stage3_diag(file: &str, d: ThirDiagnostic) -> UnifiedDiagnostic {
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

pub(super) fn from_stage4_diag(file: &str, d: MirDiagnostic) -> UnifiedDiagnostic {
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

pub(super) fn from_stage5_diag(file: &str, d: VerifyDiagnostic) -> UnifiedDiagnostic {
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

pub(super) fn collision_diag(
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

pub(super) fn duplicate_design_diag(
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
