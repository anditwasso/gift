// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift_ops_core::doctor`.

use gift_ops_core::doctor::*;

#[test]
fn doctor_self_check_passes_and_is_deterministic() {
    let r1 = run_doctor_self_check("gift-ops", "0.2.0");
    let r2 = run_doctor_self_check("gift-ops", "0.2.0");
    assert!(r1.overall_healthy);
    assert_eq!(r1.tcb_posture.posture_level, "HARDENED_ZERO_UNSAFE");
    assert!(r1.tcb_posture.forbid_unsafe_code);
    assert!(r1.tcb_posture.deterministic_sha256);
    assert!(r1.tcb_posture.fail_closed_flight_recorder);
    assert_eq!(r1.self_check_digest, r2.self_check_digest);
    assert_eq!(r1.checks.len(), 4);
    assert!(r1.checks.iter().all(|c| c.passed));

    let text = r1.render_text();
    assert!(text.contains("overall_healthy=true"));
    assert!(text.contains("HARDENED_ZERO_UNSAFE"));
    assert!(text.contains("self_check_digest: "));

    let json = r1.render_json();
    assert!(json.contains("\"overall_healthy\": true"));
    assert!(json.contains("\"posture_level\": \"HARDENED_ZERO_UNSAFE\""));
    assert!(json.contains("\"sha256_kat\""));
}
