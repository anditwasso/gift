// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `gift-effect::row_effects`.

use super::*;

#[test]
fn handler_discharge_with_composed_handlers() {
    let body = EffectRow::open(["Db", "Clock", "Net", "Log"], "r");
    let combined = EffectHandler::discharging(["Db"])
        .compose(
            &EffectHandler::discharging(["Net", "Clock"])
                .with_introduced(EffectRow::closed(["Metrics"])),
        )
        .expect("compose handlers");
    let after = discharge_handler(&body, &combined).expect("discharge");
    assert_eq!(after, EffectRow::open(["Log", "Metrics"], "r"));
    for removed in ["Db", "Net", "Clock"] {
        assert!(!after.contains(removed));
    }
    for kept in ["Log", "Metrics"] {
        assert!(after.contains(kept));
    }
}

#[test]
fn row_composition_and_tail_substitution() {
    let r1 = EffectRow::open(["Db"], "e");
    let composed = r1
        .union(&EffectRow::closed(["Log"]))
        .expect("open + closed");
    assert_eq!(composed, EffectRow::open(["Db", "Log"], "e"));
    assert_eq!(
        r1.union(&EffectRow::open(["Clock"], "e"))
            .expect("same tail"),
        EffectRow::open(["Db", "Clock"], "e")
    );
    assert_eq!(
        r1.union(&EffectRow::open(["Net"], "f")),
        Err(EffectRowError::ConflictingRowTails {
            lhs: "e".to_owned(),
            rhs: "f".to_owned()
        })
    );
    let instantiated = composed.substitute_tail("e", &EffectRow::closed(["Metrics"]));
    assert!(instantiated.is_closed());
    assert_eq!(instantiated, EffectRow::closed(["Db", "Log", "Metrics"]));
}

#[test]
fn subeffect_check_closed_and_open_rows() {
    let (pure, db, db_log) = (
        EffectRow::pure(),
        EffectRow::closed(["Db"]),
        EffectRow::closed(["Db", "Log"]),
    );
    let (db_e, db_log_e, db_f) = (
        EffectRow::open(["Db"], "e"),
        EffectRow::open(["Db", "Log"], "e"),
        EffectRow::open(["Db"], "f"),
    );
    for (a, b) in [
        (&pure, &db_log),
        (&db, &db_log),
        (&db, &db_e),
        (&db_e, &db_log_e),
    ] {
        assert!(subeffect_check(a, b).is_ok());
    }
    assert_eq!(
        subeffect_check(&db_log, &db),
        Err(EffectRowError::UnhandledEffects {
            missing: BTreeSet::from(["Log".to_owned()])
        })
    );
    assert_eq!(
        subeffect_check(&db_e, &db_log),
        Err(EffectRowError::RowTailMismatch {
            actual_tail: Some("e".to_owned()),
            allowed_tail: None
        })
    );
    assert_eq!(
        subeffect_check(&db_e, &db_f),
        Err(EffectRowError::RowTailMismatch {
            actual_tail: Some("e".to_owned()),
            allowed_tail: Some("f".to_owned())
        })
    );
}

#[test]
fn cps_boundary_rejects_e_eff_cps_in_noncps() {
    let sync_row = EffectRow::closed(["State", "Log"]);
    let cps_row = EffectRow::closed(["State", "Suspend", "IoFlight"]);
    let open_row = EffectRow::open(["State"], "e");

    for ctx in [
        ExecutionContext::ZoneA,
        ExecutionContext::NonCpsSync,
        ExecutionContext::SecretExposeScoped,
    ] {
        assert!(check_cps_boundary(&sync_row, ctx).is_ok());
    }
    for row in [&cps_row, &open_row] {
        assert!(check_cps_boundary(row, ExecutionContext::CpsAllowed).is_ok());
    }
    assert_eq!(
        check_cps_boundary(&cps_row, ExecutionContext::ZoneA).unwrap_err(),
        EffectRowError::CpsInNonCps {
            code: E_EFF_CPS_IN_NONCPS,
            context: ExecutionContext::ZoneA,
            offending_effects: BTreeSet::from(["IoFlight".to_owned(), "Suspend".to_owned()]),
            open_tail: None,
        }
    );
    assert!(matches!(
        check_cps_boundary(&cps_row, ExecutionContext::NonCpsSync).unwrap_err(),
        EffectRowError::CpsInNonCps {
            code: E_EFF_CPS_IN_NONCPS,
            context: ExecutionContext::NonCpsSync,
            ..
        }
    ));
    assert_eq!(
        check_cps_boundary(&cps_row, ExecutionContext::SecretExposeScoped)
            .unwrap_err()
            .diag_code(),
        DiagCode::ESecExposeCps
    );
    assert_eq!(
        check_cps_boundary(&open_row, ExecutionContext::ZoneA).unwrap_err(),
        EffectRowError::CpsInNonCps {
            code: E_EFF_CPS_IN_NONCPS,
            context: ExecutionContext::ZoneA,
            offending_effects: BTreeSet::new(),
            open_tail: Some("e".to_owned()),
        }
    );
    let custom_set = BTreeSet::from(["DbTxnSuspend".to_owned()]);
    assert!(
        check_cps_boundary_with_custom(
            &EffectRow::closed(["DbTxnSuspend"]),
            ExecutionContext::NonCpsSync,
            &custom_set
        )
        .is_err()
    );
}
