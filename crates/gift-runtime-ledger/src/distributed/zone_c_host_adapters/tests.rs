//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Comprehensive unit tests for Zone C host adapters.

use super::*;
use std::sync::{Arc, Mutex};

struct PanickingHttpPort;

impl HttpHostPort for PanickingHttpPort {
    fn execute(
        &mut self,
        _request: HttpRequest,
    ) -> Result<IngressTainted<HttpResponse>, HttpPortError> {
        panic!("SECRET_API_TOKEN_99999 overflow in upstream driver");
    }
}

struct PanickingDbPort {
    rolled_back: Arc<Mutex<Vec<u64>>>,
}

impl DbHostPort for PanickingDbPort {
    fn begin_tx(&mut self) -> Result<DbTxToken, DbPortError> {
        Ok(DbTxToken(77))
    }

    fn query(&mut self, _query: DbQuery) -> Result<IngressTainted<DbQueryResult>, DbPortError> {
        panic!("index out of bounds in sqlx row decoder");
    }

    fn commit_tx(&mut self, _tx: DbTxToken) -> Result<(), DbPortError> {
        Ok(())
    }

    fn rollback_tx(&mut self, tx: DbTxToken) -> Result<(), DbPortError> {
        self.rolled_back
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(tx.0);
        Ok(())
    }
}

#[test]
fn test_panic_firewall_contains_panic_and_strips_secret_payload() {
    let sim = SimHostAdapter::new(42, SimFaultConfig::default());
    let mut reg = ZoneCHostAdapterRegistry::new(
        Box::new(PanickingHttpPort),
        Box::new(sim.clone()),
        Box::new(sim.clone()),
        Box::new(sim.clone()),
        Box::new(sim.clone()),
        Box::new(sim.clone()),
        Box::new(sim),
    );

    let out = reg.http_execute(HttpRequest {
        method: HttpMethod::Get,
        url: "https://api.example.com/health".to_string(),
        headers: BTreeMap::new(),
        body: Vec::new(),
        timeout_ms: 1_000,
        idempotency_key: None,
    });

    let info = out.contained_panic().expect("panic must be contained");
    assert_eq!(info.port, HostPortKind::Http);
    assert_eq!(info.operation, "execute");
    assert_eq!(info.panic_kind, PanicKind::ArithmeticOverflow);
    assert!(info.quarantined);
    assert!(!info.to_string().contains("SECRET_API_TOKEN_99999"));
    assert!(reg.is_port_quarantined(HostPortKind::Http));
    assert_eq!(reg.telemetry().contained_panics, 1);

    reg.clear_port_quarantine(HostPortKind::Http);
    assert!(!reg.is_port_quarantined(HostPortKind::Http));
}

#[test]
fn test_db_query_panic_triggers_automatic_quarantine_rollback() {
    let rolled_back = Arc::new(Mutex::new(Vec::new()));
    let sim = SimHostAdapter::new(99, SimFaultConfig::default());
    let mut reg = ZoneCHostAdapterRegistry::new(
        Box::new(sim.clone()),
        Box::new(PanickingDbPort {
            rolled_back: Arc::clone(&rolled_back),
        }),
        Box::new(sim.clone()),
        Box::new(sim.clone()),
        Box::new(sim.clone()),
        Box::new(sim.clone()),
        Box::new(sim),
    );

    let tx = reg.db_begin_tx().ok().expect("begin_tx must succeed");
    let out = reg.db_query(DbQuery {
        sql: "SELECT accounts".to_string(),
        params: Vec::new(),
        tx_id: Some(tx),
        read_only: true,
    });

    let info = out.contained_panic().expect("db panic must be contained");
    assert_eq!(info.panic_kind, PanicKind::IndexOutOfBounds);
    assert_eq!(reg.telemetry().auto_rollbacks_on_panic, 1);
    assert_eq!(
        *rolled_back.lock().unwrap_or_else(|e| e.into_inner()),
        vec![77]
    );
}

#[test]
fn test_ingress_taint_and_verify_ingress_gate() {
    let tainted = IngressTainted::new(
        "amount=100".to_string(),
        HostPortKind::Http,
        "https://pay.example.com/hook",
        1_700_000_000_000_000_000,
    );
    assert_eq!(tainted.source_port(), HostPortKind::Http);
    assert_eq!(tainted.origin_tag(), "https://pay.example.com/hook");

    let rejected = verify_ingress(tainted.clone(), "policy:strict", |s| {
        if s.starts_with("verified:") {
            Ok(())
        } else {
            Err("missing verified prefix".to_string())
        }
    });
    assert!(matches!(
        rejected,
        Err(IngressPolicyError::PolicyRejected { .. })
    ));

    let empty_policy = verify_ingress(tainted.clone(), "   ", |_| Ok(()));
    assert_eq!(empty_policy, Err(IngressPolicyError::EmptyPolicyId));

    let verified = verify_ingress_map(
        tainted,
        "policy:parse-amount",
        Some(HostPortKind::Http),
        |raw| {
            raw.strip_prefix("amount=")
                .ok_or_else(|| "bad prefix".to_string())?
                .parse::<u64>()
                .map_err(|e| e.to_string())
        },
    )
    .expect("valid ingress must unwrap");
    assert_eq!(*verified.value(), 100);
    assert_eq!(verified.policy_id(), "policy:parse-amount");
    assert_eq!(verified.into_value(), 100);
}

#[test]
fn test_all_seven_ports_via_sim_registry() {
    let sim = SimHostAdapter::new(2026, SimFaultConfig::default());
    sim.register_http_route(
        HttpMethod::Get,
        "https://api.gift.dev/ping",
        HttpResponse {
            status_code: 200,
            headers: BTreeMap::new(),
            body: b"pong".to_vec(),
        },
    );
    let mut scopes = BTreeSet::new();
    scopes.insert("read".to_string());
    sim.register_jwt(
        "a.b.c",
        AuthClaims {
            subject: "alice".to_string(),
            issuer: "issuer".to_string(),
            audience: "aud".to_string(),
            scopes,
            issued_at_s: 100,
            expires_at_s: 500,
            jti: "jti-1".to_string(),
        },
    );
    sim.register_tls_peer(
        b"DER-CERT-01".to_vec(),
        TlsPeerIdentity {
            common_name: "node-1.gift.internal".to_string(),
            spiffe_id: Some("spiffe://gift.internal/node-1".to_string()),
            cert_fingerprint_hex: "deadbeef".to_string(),
            protocol_version: "TLSv1.3".to_string(),
        },
    );

    let mut reg = ZoneCHostAdapterRegistry::from_sim(sim.clone());

    // 1. HTTP + SSRF gate
    let ssrf = reg.http_execute(HttpRequest {
        method: HttpMethod::Get,
        url: "https://169.254.169.254/latest/meta-data".to_string(),
        headers: BTreeMap::new(),
        body: Vec::new(),
        timeout_ms: 500,
        idempotency_key: None,
    });
    assert!(matches!(
        ssrf,
        HostAdapterOutcome::TypedErr(HttpPortError::SsrfBlocked(_))
    ));

    let http_ok = reg
        .http_execute(HttpRequest {
            method: HttpMethod::Get,
            url: "https://api.gift.dev/ping".to_string(),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 500,
            idempotency_key: None,
        })
        .ok()
        .expect("registered route must succeed");
    let verified_http = verify_ingress(http_ok, "policy:http", |r| {
        if r.status_code == 200 {
            Ok(())
        } else {
            Err("non-200".to_string())
        }
    })
    .expect("http response verified");
    assert_eq!(verified_http.value().body, b"pong");

    // 2. DB transactional commit & rollback isolation
    let tx_rb = reg.db_begin_tx().ok().expect("tx_rb");
    let _ = reg.db_query(DbQuery {
        sql: "INSERT ledger".to_string(),
        params: vec![DbValue::Int64(999)],
        tx_id: Some(tx_rb),
        read_only: false,
    });
    assert!(reg.db_rollback_tx(tx_rb).is_ok());

    let tx_ok = reg.db_begin_tx().ok().expect("tx_ok");
    let _ = reg.db_query(DbQuery {
        sql: "INSERT ledger".to_string(),
        params: vec![DbValue::Int64(42)],
        tx_id: Some(tx_ok),
        read_only: false,
    });
    assert!(reg.db_commit_tx(tx_ok).is_ok());
    assert_eq!(sim.active_tx_count(), 0);

    let sel = reg
        .db_query(DbQuery {
            sql: "SELECT ledger".to_string(),
            params: Vec::new(),
            tx_id: None,
            read_only: true,
        })
        .ok()
        .expect("select must succeed");
    let verified_rows = verify_ingress(sel, "policy:db-read", |_| Ok(())).expect("verified");
    assert_eq!(verified_rows.value().rows.len(), 1);

    // 3. EventBus publish, idempotency dedup, and poll
    let receipt = reg
        .events_publish(EventEnvelope {
            topic: "orders".to_string(),
            partition_key: "acct-1".to_string(),
            payload: b"created".to_vec(),
            headers: BTreeMap::new(),
            idempotency_key: "k-1".to_string(),
        })
        .ok()
        .expect("publish ok");
    assert_eq!(receipt.offset, 0);

    let dup = reg.events_publish(EventEnvelope {
        topic: "orders".to_string(),
        partition_key: "acct-1".to_string(),
        payload: b"created".to_vec(),
        headers: BTreeMap::new(),
        idempotency_key: "k-1".to_string(),
    });
    assert!(matches!(
        dup,
        HostAdapterOutcome::TypedErr(EventBusPortError::DuplicateIdempotencyKey(_))
    ));

    let polled = reg.events_poll("orders", 10).ok().expect("poll ok");
    assert_eq!(polled.len(), 1);

    // 4. MonotonicClock strictly increasing
    let t1 = reg.clock_now_monotonic_ns().ok().expect("t1");
    let t2 = reg.clock_advance_ns(5_000).ok().expect("t2");
    let t3 = reg.clock_now_monotonic_ns().ok().expect("t3");
    assert!(t1 < t2 && t2 < t3);

    // 5. Decimal exact arithmetic & banker's rounding
    let a = reg.decimal_parse("10.00").ok().expect("parse a");
    let b = reg.decimal_parse("4").ok().expect("parse b");
    let q = reg
        .decimal_div(a, b, 2, RoundingMode::HalfEven)
        .ok()
        .expect("div");
    assert_eq!(q.format_canonical(), "2.50");

    let half_even = reg
        .decimal_div(
            FixedDecimal::new(5, 0),
            FixedDecimal::new(2, 0),
            0,
            RoundingMode::HalfEven,
        )
        .ok()
        .expect("half even");
    assert_eq!(half_even, FixedDecimal::new(2, 0));

    // 6. Crypto NIST SHA-256 vector, BLAKE3 separation, keyed MAC, constant-time eq
    let sha_abc = reg
        .crypto_hash(HashAlgorithm::Sha256, "", b"abc")
        .ok()
        .expect("sha256");
    assert_eq!(
        sha_abc.to_hex(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let blake_abc = reg
        .crypto_hash(HashAlgorithm::Blake3, "", b"abc")
        .ok()
        .expect("blake3");
    assert_ne!(sha_abc.bytes, blake_abc.bytes);

    let mac1 = reg
        .crypto_keyed_mac(HashAlgorithm::Sha256, b"secret-key", b"msg")
        .ok()
        .expect("mac1");
    let mac2 = reg
        .crypto_keyed_mac(HashAlgorithm::Sha256, b"secret-key", b"msg")
        .ok()
        .expect("mac2");
    assert_eq!(
        reg.crypto_constant_time_eq(&mac1.bytes, &mac2.bytes).ok(),
        Some(true)
    );
    assert_eq!(
        reg.crypto_constant_time_eq(&mac1.bytes, &blake_abc.bytes)
            .ok(),
        Some(false)
    );

    // 7. Auth JWT + TLS peer + revocation
    let jwt_ok = reg
        .auth_verify_jwt("a.b.c", "aud", 200)
        .ok()
        .expect("jwt ok");
    let verified_claims = verify_ingress(jwt_ok, "policy:jwt", |c| {
        if c.subject == "alice" {
            Ok(())
        } else {
            Err("wrong subject".to_string())
        }
    })
    .expect("claims verified");
    assert_eq!(verified_claims.value().subject, "alice");

    let jwt_exp = reg.auth_verify_jwt("a.b.c", "aud", 500);
    assert!(matches!(
        jwt_exp,
        HostAdapterOutcome::TypedErr(AuthPortError::TokenExpired { .. })
    ));

    sim.revoke_jti("jti-1");
    let jwt_rev = reg.auth_verify_jwt("a.b.c", "aud", 200);
    assert!(matches!(
        jwt_rev,
        HostAdapterOutcome::TypedErr(AuthPortError::RevokedToken(_))
    ));

    let tls_ok = reg
        .auth_verify_tls_peer(b"DER-CERT-01", "node-1.gift.internal")
        .ok()
        .expect("tls ok");
    assert_eq!(tls_ok.source_port(), HostPortKind::Auth);
}

#[test]
fn test_sim_host_adapter_dst_replay_determinism_and_conservation() {
    let report_a =
        run_sim_dst_parity_session(0xCAFE_BABE_0001, 128, SimFaultConfig::dst_chaos());
    let report_b =
        run_sim_dst_parity_session(0xCAFE_BABE_0001, 128, SimFaultConfig::dst_chaos());

    assert_eq!(
        report_a, report_b,
        "identical seed must yield bit-exact DST replay"
    );
    assert!(report_a.conservation_ok);
    assert_eq!(report_a.committed_vouchers + report_a.aborted_vouchers, 128);
    assert!(report_a.telemetry.contained_panics > 0);
    assert!(report_a.telemetry.typed_err_calls > 0);
}

#[test]
fn test_ingress_tainted_debug_redacts_raw_payload() {
    let tainted = IngressTainted::new(
        "TOP_SECRET_BEARER_TOKEN_XYZ".to_string(),
        HostPortKind::Auth,
        "jwt:issuer",
        12345,
    );
    let dbg_out = format!("{tainted:?}");
    assert!(dbg_out.contains("[REDACTED_TAINTED_PAYLOAD]"));
    assert!(!dbg_out.contains("TOP_SECRET_BEARER_TOKEN_XYZ"));
}

#[test]
fn test_ssrf_filter_blocks_ipv6_mapped_private_userinfo_and_obfuscated_ips() {
    for blocked in [
        "https://[::1]/admin",
        "https://[::1]:8443/admin",
        "https://[::ffff:127.0.0.1]/admin",
        "https://[::ffff:7f00:1]:8080/admin",
        "https://127.0.0.2/internal",
        "https://10.0.0.1/internal",
        "https://172.16.0.1/internal",
        "https://172.31.255.254/internal",
        "https://192.168.1.1/internal",
        "https://169.254.169.254/latest/meta-data",
        "https://user@api.example.com/hook",
        "https://2130706433/",
        "https://0177.0.0.1/",
        "https://0x7f000001/",
        "https://127.1/",
        "https://metadata.google.internal/computeMetadata/v1/",
        "https://metadata.goog/computeMetadata/v1/",
        "https://instance-data/latest/meta-data",
        "https://[64:ff9b::169.254.169.254]/latest/meta-data",
        "https://[64:ff9b:1::10.0.0.1]/internal",
        "https://[2002:7f00:0001::1]/admin",
        "https://[2001:0:4136:e378:8000:63bf:3fff:fdd2]/admin",
        "https://[fec0::1]/admin",
    ] {
        assert!(
            is_ssrf_blocked_url(blocked),
            "expected SSRF filter to block '{blocked}'"
        );
    }

    for allowed in [
        "https://api.gift.dev/ping",
        "https://api.gift.dev:443/ping",
        "https://93.184.216.34/resource",
        "https://172.32.0.1/public",
    ] {
        assert!(
            !is_ssrf_blocked_url(allowed),
            "expected SSRF filter to allow '{allowed}'"
        );
    }
}

#[test]
fn test_sim_crypto_blake3_matches_real_blake3_crate() {
    let sim = SimHostAdapter::new(1, SimFaultConfig::default());
    let plain = sim.hash(HashAlgorithm::Blake3, "", b"abc").expect("blake3");
    assert_eq!(plain.bytes, *blake3::hash(b"abc").as_bytes());

    let derived = sim
        .hash(HashAlgorithm::Blake3, "gift.v1", b"abc")
        .expect("blake3 derive");
    let mut expected_der = blake3::Hasher::new_derive_key("gift.v1");
    expected_der.update(b"abc");
    assert_eq!(derived.bytes, *expected_der.finalize().as_bytes());

    let mac = sim
        .keyed_mac(HashAlgorithm::Blake3, b"k", b"payload")
        .expect("blake3 mac");
    let key_32 = *blake3::hash(b"k").as_bytes();
    let mut expected_mac = blake3::Hasher::new_keyed(&key_32);
    expected_mac.update(b"payload");
    assert_eq!(mac.bytes, *expected_mac.finalize().as_bytes());
}
