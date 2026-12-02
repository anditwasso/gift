// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `std_host_bridge` (part 3).

use super::tests_p1::TempSandbox;
use super::*;

#[test]
fn rfc4231_hmac_sha256_vectors_and_per_instance_seal_key() {
    // RFC 4231 Test Case 1
    let tc1 = StdHostBridge::sys_crypto_hmac_digest(&[0x0bu8; 20], b"Hi There");
    assert_eq!(
        tc1,
        [
            0xb0, 0x34, 0x4c, 0x61, 0xd8, 0xdb, 0x38, 0x53, 0x5c, 0xa8, 0xaf, 0xce, 0xaf, 0x0b,
            0xf1, 0x2b, 0x88, 0x1d, 0xc2, 0x00, 0xc9, 0x83, 0x3d, 0xa7, 0x26, 0xe9, 0x37, 0x6c,
            0x2e, 0x32, 0xcf, 0xf7,
        ]
    );

    // RFC 4231 Test Case 2
    let tc2 = StdHostBridge::sys_crypto_hmac_digest(b"Jefe", b"what do ya want for nothing?");
    assert_eq!(
        tc2,
        [
            0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e, 0x6a, 0x04, 0x24, 0x26, 0x08, 0x95,
            0x75, 0xc7, 0x5a, 0x00, 0x3f, 0x08, 0x9d, 0x27, 0x39, 0x83, 0x9d, 0xec, 0x58, 0xb9,
            0x64, 0xec, 0x38, 0x43,
        ]
    );

    // RFC 4231 Test Case 3
    let tc3 = StdHostBridge::sys_crypto_hmac_digest(&[0xaau8; 20], &[0xddu8; 50]);
    assert_eq!(
        tc3,
        [
            0x77, 0x3e, 0xa9, 0x1e, 0x36, 0x80, 0x0e, 0x46, 0x85, 0x4d, 0xb8, 0xeb, 0xd0, 0x91,
            0x81, 0xa7, 0x29, 0x59, 0x09, 0x8b, 0x3e, 0xf8, 0xc1, 0x22, 0xd9, 0x63, 0x55, 0x14,
            0xce, 0xd5, 0x65, 0xfe,
        ]
    );

    // RFC 4231 Test Case 6 (key > 64 bytes, hashed first per RFC 2104)
    let tc6 = StdHostBridge::sys_crypto_hmac_digest(
        &[0xaau8; 131],
        b"Test Using Larger Than Block-Size Key - Hash Key First",
    );
    assert_eq!(
        tc6,
        [
            0x60, 0xe4, 0x31, 0x59, 0x1e, 0xe0, 0xb6, 0x7f, 0x0d, 0x8a, 0x26, 0xaa, 0xcb, 0xf5,
            0xb7, 0x7f, 0x8e, 0x0b, 0xc6, 0x21, 0x37, 0x28, 0xc5, 0x14, 0x05, 0x46, 0x04, 0x0f,
            0x0e, 0xe3, 0x7f, 0x54,
        ]
    );

    // Per-instance random seal keys produce distinct digests across bridges.
    let sandbox = TempSandbox::new("seal_key_isolation");
    let mut b1 = StdHostBridge::new(sandbox.path());
    let mut b2 = StdHostBridge::new(sandbox.path());
    let d1 = b1
        .sys_secret_seal_and_zeroize(b"shared-secret-payload")
        .expect("seal b1");
    let d2 = b2
        .sys_secret_seal_and_zeroize(b"shared-secret-payload")
        .expect("seal b2");
    assert!(!StdHostBridge::sys_crypto_ct_eq(&d1.digest, &d2.digest));

    // Explicit seal key is deterministic across instances.
    let explicit = [0x42u8; 32];
    let mut b3 =
        StdHostBridge::new_with_seal_key(sandbox.path(), EphemeralSealKey::from_bytes(explicit));
    let d3 = b3
        .sys_secret_seal_and_zeroize(b"shared-secret-payload")
        .expect("seal b3");
    let expected = StdHostBridge::sys_crypto_hmac_digest(&explicit, b"shared-secret-payload");
    assert!(StdHostBridge::sys_crypto_ct_eq(&d3.digest, &expected));
}

#[test]
fn cache_ratelimit_observe_key_plus_value_oom_dos_bounds() {
    // RT-A03: BoundedCache accounts key.len() + value.len() against max_bytes.
    let mut cache = BoundedCache::new(100, 1024);
    for i in 0..10 {
        let big_key = format!("{i:04}{}", "k".repeat(508));
        assert_eq!(big_key.len(), 512);
        cache
            .put(big_key, Vec::new())
            .expect("512B key fits in 1024B");
        assert!(cache.current_bytes() <= 1024);
    }
    assert!(cache.len() <= 2);
    assert!(matches!(
        cache.put("x".repeat(1025), Vec::new()),
        Err(BridgeError::CacheQuotaExceeded {
            limit: 1024,
            actual: 1025
        })
    ));

    // RateLimiter rejects oversized tenant keys and enforces total byte quota.
    let mut rl = RateLimiter::new(16)
        .with_max_key_bytes(32)
        .with_max_bytes(128);
    assert!(!rl.allow(&"t".repeat(33), 0, 5, 1_000));
    for i in 0..8 {
        let tenant = format!("tenant-{i:02}");
        assert!(rl.allow(&tenant, i as u64, 5, 1_000));
        assert!(rl.current_bytes() <= 128);
    }

    // ObserveMetrics rejects oversized metric names and enforces total byte quota.
    let mut obs = ObserveMetrics::new(32)
        .with_max_name_bytes(32)
        .with_max_bytes(64);
    assert!(matches!(
        obs.inc_counter(&"m".repeat(33), 1),
        Err(BridgeError::KeyQuotaExceeded {
            limit: 32,
            actual: 33
        })
    ));
    assert!(obs.inc_counter("metric_alpha_001", 1).is_ok()); // 16 + 8 = 24B
    assert!(obs.inc_counter("metric_alpha_002", 1).is_ok()); // 16 + 8 = 24B (48B)
    assert!(matches!(
        obs.inc_counter("metric_alpha_003", 1), // +24B = 72B > 64B
        Err(BridgeError::KeyQuotaExceeded {
            limit: 64,
            actual: 72
        })
    ));
    assert!(obs.current_bytes() <= 64);
}
