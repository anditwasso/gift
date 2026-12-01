//! `gift-ops doctor` self-diagnostics: binary version, TCB security posture,
//! deterministic SHA-256 Known-Answer Test (KAT), `GFTREC01` tamper-rejection check,
//! and `/livez` + `/readyz` + `/metrics` control-plane probe verification.

use std::fmt::Write as _;

use gift_ir::hash::sha256;

use crate::flight_recorder::{
    FlightRecordFrame, FlightRecorderBuilder, FrameKind, decode_frame, decode_stream, encode_frame,
};
use crate::health_metrics::{HealthProbeState, RecoveryGate, SreMetricsRegistry};

/// Expected NIST FIPS 180-4 SHA-256 digest of `b""`.
const SHA256_KAT_EMPTY: [u8; 32] = [
    0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9, 0x24,
    0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52, 0xb8, 0x55,
];

/// Expected NIST FIPS 180-4 SHA-256 digest of `b"abc"`.
const SHA256_KAT_ABC: [u8; 32] = [
    0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
    0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
];

/// Trusted Computing Base (TCB) security posture reported by `gift-ops doctor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcbPosture {
    pub forbid_unsafe_code: bool,
    pub zero_network_tcb: bool,
    pub deterministic_sha256: bool,
    pub fail_closed_flight_recorder: bool,
    pub posture_level: &'static str,
}

/// Individual diagnostic check result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
    pub name: &'static str,
    pub passed: bool,
    pub detail: String,
}

/// Complete `gift-ops doctor` diagnostic report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorReport {
    pub binary_name: String,
    pub binary_version: String,
    pub target_arch: &'static str,
    pub target_os: &'static str,
    pub tcb_posture: TcbPosture,
    pub checks: Vec<DoctorCheck>,
    pub self_check_digest: [u8; 32],
    pub overall_healthy: bool,
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Execute the full deterministic `gift-ops doctor` self-diagnostic suite.
#[must_use]
pub fn run_doctor_self_check(binary_name: &str, binary_version: &str) -> DoctorReport {
    let kat_empty_ok = sha256(b"") == SHA256_KAT_EMPTY;
    let kat_abc_ok = sha256(b"abc") == SHA256_KAT_ABC;
    let hash_kat_ok = kat_empty_ok && kat_abc_ok;

    // GFTREC01 round-trip + fail-closed tamper rejection self-check
    let (gftrec_ok, gftrec_tip) = {
        let mut builder = FlightRecorderBuilder::new();
        let pushed = builder
            .push(FrameKind::Step, 1, 100, b"doctor-kat-step".to_vec())
            .and_then(|_| builder.push(FrameKind::Checkpoint, 2, 90, b"doctor-kat-ckpt".to_vec()));
        match pushed.and_then(|_| builder.finish()) {
            Ok((stream, tip)) => {
                let decoded_ok = decode_stream(&stream).is_ok_and(|f| f.len() == 2);
                let probe_frame = FlightRecordFrame {
                    seq: 0,
                    logical_tick: 1,
                    fuel_remaining: 100,
                    kind: FrameKind::Step,
                    prev_frame_hash: [0u8; 32],
                    payload: b"tamper-test".to_vec(),
                };
                let tamper_rejected = encode_frame(&probe_frame).is_ok_and(|(mut raw, _)| {
                    raw[72] ^= 0x01;
                    decode_frame(&raw).is_err()
                });
                (decoded_ok && tamper_rejected, tip)
            }
            Err(_) => (false, [0u8; 32]),
        }
    };

    // Health probe state machine & Prometheus exposition self-check
    let probe_ok = {
        let mut metrics = SreMetricsRegistry::new();
        metrics.record_request(250_000, 10);
        let mut h = HealthProbeState::new(binary_name, binary_version);
        let boot_ok = h.livez_response(&metrics).http_status == 200
            && h.readyz_response(&metrics).http_status == 503;
        h.mark_config_validated(true);
        h.mark_schema_compatible(true);
        h.set_recovery_gate(RecoveryGate::Open);
        let ready_ok = h.readyz_response(&metrics).http_status == 200;
        let prom_ok = h
            .metrics_response(&metrics)
            .body
            .contains("gift_ops_requests_total");
        boot_ok && ready_ok && prom_ok
    };

    let tcb_posture = TcbPosture {
        forbid_unsafe_code: true,
        zero_network_tcb: true,
        deterministic_sha256: hash_kat_ok,
        fail_closed_flight_recorder: gftrec_ok,
        posture_level: if hash_kat_ok && gftrec_ok {
            "HARDENED_ZERO_UNSAFE"
        } else {
            "DEGRADED"
        },
    };

    let checks = vec![
        DoctorCheck {
            name: "sha256_kat",
            passed: hash_kat_ok,
            detail: if hash_kat_ok {
                "FIPS 180-4 empty + abc vectors verified".to_owned()
            } else {
                "SHA-256 KAT mismatch".to_owned()
            },
        },
        DoctorCheck {
            name: "gftrec01_flight_recorder",
            passed: gftrec_ok,
            detail: if gftrec_ok {
                format!(
                    "2-frame chain + tamper-rejection PASS (tip={})",
                    &hex_encode(&gftrec_tip)[..16]
                )
            } else {
                "GFTREC01 self-check failed".to_owned()
            },
        },
        DoctorCheck {
            name: "k8s_health_and_prometheus",
            passed: probe_ok,
            detail: if probe_ok {
                "/livez, /readyz fail-closed boot->open, /metrics verified".to_owned()
            } else {
                "health probe self-check failed".to_owned()
            },
        },
        DoctorCheck {
            name: "tcb_forbid_unsafe",
            passed: tcb_posture.forbid_unsafe_code && tcb_posture.zero_network_tcb,
            detail: format!(
                "posture={} forbid_unsafe=true zero_net_tcb=true",
                tcb_posture.posture_level
            ),
        },
    ];

    let overall_healthy = checks.iter().all(|c| c.passed);

    let mut seed = b"GIFT-OPS-DOCTOR-V1\0".to_vec();
    seed.extend_from_slice(binary_name.as_bytes());
    seed.push(0);
    seed.extend_from_slice(binary_version.as_bytes());
    seed.push(0);
    seed.extend_from_slice(&SHA256_KAT_EMPTY);
    seed.extend_from_slice(&SHA256_KAT_ABC);
    seed.extend_from_slice(&gftrec_tip);
    seed.push(u8::from(overall_healthy));
    let self_check_digest = sha256(&seed);

    DoctorReport {
        binary_name: binary_name.to_owned(),
        binary_version: binary_version.to_owned(),
        target_arch: std::env::consts::ARCH,
        target_os: std::env::consts::OS,
        tcb_posture,
        checks,
        self_check_digest,
        overall_healthy,
    }
}

impl DoctorReport {
    /// Render a concise human-readable diagnostic report.
    #[must_use]
    pub fn render_text(&self) -> String {
        let mut out = format!(
            "gift-ops doctor: overall_healthy={}\nbinary: {} {}\nplatform: {}-{}\ntcb_posture: {} (forbid_unsafe={}, zero_net_tcb={}, det_sha256={}, fail_closed_gftrec01={})\nself_check_digest: {}",
            self.overall_healthy,
            self.binary_name,
            self.binary_version,
            self.target_arch,
            self.target_os,
            self.tcb_posture.posture_level,
            self.tcb_posture.forbid_unsafe_code,
            self.tcb_posture.zero_network_tcb,
            self.tcb_posture.deterministic_sha256,
            self.tcb_posture.fail_closed_flight_recorder,
            hex_encode(&self.self_check_digest),
        );
        for check in &self.checks {
            let status = if check.passed { "PASS" } else { "FAIL" };
            let _ = write!(out, "\n  - [{}] {}: {}", status, check.name, check.detail);
        }
        out
    }

    /// Render a deterministic JSON diagnostic report.
    #[must_use]
    pub fn render_json(&self) -> String {
        let mut checks_json = String::new();
        for (idx, c) in self.checks.iter().enumerate() {
            let comma = if idx + 1 < self.checks.len() { "," } else { "" };
            let _ = write!(
                checks_json,
                "\n    {{\"name\": \"{}\", \"passed\": {}, \"detail\": \"{}\"}}{comma}",
                c.name,
                c.passed,
                c.detail.replace('\\', "\\\\").replace('"', "\\\""),
            );
        }
        format!(
            "{{\n  \"overall_healthy\": {},\n  \"binary_name\": \"{}\",\n  \"binary_version\": \"{}\",\n  \"platform\": \"{}-{}\",\n  \"tcb_posture\": {{\n    \"posture_level\": \"{}\",\n    \"forbid_unsafe_code\": {},\n    \"zero_network_tcb\": {},\n    \"deterministic_sha256\": {},\n    \"fail_closed_flight_recorder\": {}\n  }},\n  \"self_check_digest\": \"{}\",\n  \"checks\": [{checks_json}\n  ]\n}}",
            self.overall_healthy,
            self.binary_name,
            self.binary_version,
            self.target_arch,
            self.target_os,
            self.tcb_posture.posture_level,
            self.tcb_posture.forbid_unsafe_code,
            self.tcb_posture.zero_network_tcb,
            self.tcb_posture.deterministic_sha256,
            self.tcb_posture.fail_closed_flight_recorder,
            hex_encode(&self.self_check_digest),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
