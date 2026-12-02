// SPDX-License-Identifier: MPL-2.0
//! Integration tests for type-check return inference backfill, fixed-point
//! decimal scale validation, integer bound narrowing (`repr_synth`), and
//! nominal-modifier capability checking.

use gift_ir::module::{TY_I64, TY_UNIT};
use gift_ir::repr_synth::{IntRepr, narrow_int_bounds_to_repr};
use gift_syntax::lower::lower_source_file;
use gift_syntax::parse;
use gift_typeck::decimal_unit::{
    DecimalError, MAX_DECIMAL_SCALE, check_decimal_add_scale, check_decimal_mul_scale,
};
use gift_typeck::driver::{check_upq_module, infer_and_check_upq_module};
use gift_typeck::jpi5::{Jpi5Solver, Ty};
use gift_typeck::lattice::TypeModifiers;

#[test]
fn infer_and_check_upq_module_backfills_omitted_return_type() {
    let src = "fn add_one(x: Int) {\n  x + 1\n}\n";
    let parsed = parse(src);
    assert!(parsed.diagnostics.is_empty(), "expected clean parse");
    let mut lowered = lower_source_file("infer_ret", &parsed.cst, src);
    assert!(lowered.is_ok(), "expected clean lowering");

    if let Some(sig) = lowered
        .module
        .fn_sigs
        .iter_mut()
        .find(|sig| sig.name == "add_one")
    {
        sig.ret_type = TY_UNIT;
    }

    let report = infer_and_check_upq_module(&mut lowered.module);
    assert!(
        report.is_ok(),
        "expected typeck ok, got {:?}",
        report.diagnostics
    );
    assert_eq!(report.checked_functions, 1);

    let inferred_ret = lowered
        .module
        .fn_sigs
        .iter()
        .find(|sig| sig.name == "add_one")
        .map(|sig| sig.ret_type);
    assert_eq!(inferred_ret, Some(TY_I64));
}

#[test]
fn decimal_add_and_mul_scale_validation_and_overflow_rejection() {
    assert_eq!(check_decimal_add_scale(2, 4), Ok(4));
    assert_eq!(check_decimal_add_scale(6, 2), Ok(6));
    assert_eq!(
        check_decimal_add_scale(MAX_DECIMAL_SCALE, MAX_DECIMAL_SCALE),
        Ok(MAX_DECIMAL_SCALE)
    );
    assert_eq!(
        check_decimal_add_scale(MAX_DECIMAL_SCALE + 1, 2),
        Err(DecimalError::ScaleOutOfRange {
            scale: MAX_DECIMAL_SCALE + 1,
            max: MAX_DECIMAL_SCALE,
        })
    );
    assert_eq!(
        check_decimal_add_scale(2, MAX_DECIMAL_SCALE + 1),
        Err(DecimalError::ScaleOutOfRange {
            scale: MAX_DECIMAL_SCALE + 1,
            max: MAX_DECIMAL_SCALE,
        })
    );

    assert_eq!(check_decimal_mul_scale(2, 4), Ok(6));
    assert_eq!(check_decimal_mul_scale(9, 9), Ok(MAX_DECIMAL_SCALE));
    assert_eq!(
        check_decimal_mul_scale(10, 9),
        Err(DecimalError::ScaleOutOfRange {
            scale: 19,
            max: MAX_DECIMAL_SCALE,
        })
    );
    assert_eq!(
        check_decimal_mul_scale(u8::MAX, 1),
        Err(DecimalError::ScaleOutOfRange {
            scale: u8::MAX,
            max: MAX_DECIMAL_SCALE,
        })
    );
}

#[test]
fn narrow_int_bounds_to_repr_selects_tightest_machine_widths() {
    assert_eq!(narrow_int_bounds_to_repr(0, 255), IntRepr::U8);
    assert_eq!(narrow_int_bounds_to_repr(-128, 127), IntRepr::I8);
    assert_eq!(narrow_int_bounds_to_repr(0, 65_535), IntRepr::U16);
    assert_eq!(narrow_int_bounds_to_repr(-32_768, 32_767), IntRepr::I16);
    assert_eq!(
        narrow_int_bounds_to_repr(0, i128::from(u32::MAX)),
        IntRepr::U32
    );
    assert_eq!(
        narrow_int_bounds_to_repr(i128::from(i64::MIN), i128::from(i64::MAX)),
        IntRepr::I64
    );
    assert_eq!(
        narrow_int_bounds_to_repr(0, i128::from(u64::MAX)),
        IntRepr::U64
    );
}

#[test]
fn check_upq_module_runs_cleanly_with_registered_nominal_modifiers() {
    let mut solver = Jpi5Solver::default();
    solver.register_nominal_modifiers(
        "VaultToken",
        TypeModifiers {
            has_linear: true,
            is_secret: true,
            ..TypeModifiers::default()
        },
    );
    let vault_ty = Ty::Named(String::from("VaultToken"), Vec::new());
    let caps = solver.infer_caps(&vault_ty);
    assert!(!caps.is_copy());
    assert!(!caps.is_codec());
    assert!(!caps.is_persisted());

    let src = "\
type VaultToken {
  owner_id: Int
  nonce: Int
}

fn token_sum(tok: VaultToken) -> Int {
  tok.owner_id + tok.nonce
}
";
    let parsed = parse(src);
    assert!(parsed.diagnostics.is_empty(), "expected clean parse");
    let lowered = lower_source_file("nominal_mod_check", &parsed.cst, src);
    assert!(lowered.is_ok(), "expected clean lowering");

    let report = check_upq_module(&lowered.module);
    assert!(
        report.is_ok(),
        "expected clean typeck with nominal type, got {:?}",
        report.diagnostics
    );
    assert_eq!(report.checked_functions, 1);
    assert!(report.checked_types >= 1);
}
