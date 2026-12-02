// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `os_runtime` (part 4).

use super::tests_p1::TempSandbox;
use super::*;

#[test]
fn ssrf_network_host_policy_blocks_loopback_metadata_and_unspecified_by_default() {
    let sandbox = TempSandbox::new("ssrf_policy");
    let host = OsIoHost::new(sandbox.path());

    let blocked_addrs = [
        SocketAddr::from(([127, 0, 0, 1], 80)),
        SocketAddr::from(([127, 1, 2, 3], 6379)),
        SocketAddr::from(([169, 254, 169, 254], 80)),
        SocketAddr::from(([0, 0, 0, 0], 80)),
        SocketAddr::from((Ipv6Addr::LOCALHOST, 8080)),
        SocketAddr::from((Ipv6Addr::UNSPECIFIED, 80)),
        SocketAddr::from((Ipv4Addr::LOCALHOST.to_ipv6_mapped(), 6379)),
        SocketAddr::from((Ipv4Addr::new(169, 254, 169, 254).to_ipv6_mapped(), 80)),
        SocketAddr::from((Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1), 80)),
    ];
    for addr in blocked_addrs {
        assert!(
            matches!(
                host.validate_network_host(addr),
                Err(OsIoError::CapabilityDenied(_))
            ),
            "expected SSRF denial for {addr}"
        );
    }

    // Public IP passes SSRF host validation.
    let public_addr = SocketAddr::from(([93, 184, 216, 34], 443));
    assert!(host.validate_network_host(public_addr).is_ok());

    // Explicit policy allowlist permits only the allowlisted endpoint and blocks others.
    let allowed_ep = SocketAddr::from(([127, 0, 0, 1], 8080));
    let blocked_ep = SocketAddr::from(([127, 0, 0, 1], 6379));
    let mut restricted = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_net_loopback(true))
        .with_net_policy(NetHostPolicy::deny_ssrf_defaults().with_allowed_addr(allowed_ep));
    assert!(restricted.validate_network_host(allowed_ep).is_ok());
    assert!(matches!(
        restricted.validate_network_host(blocked_ep),
        Err(OsIoError::CapabilityDenied("net_ssrf_loopback"))
    ));
    assert!(matches!(
        restricted.tcp_connect_loopback(blocked_ep),
        Err(OsIoError::CapabilityDenied("net_ssrf_loopback"))
    ));
}

#[test]
fn path_traversal_rejects_nul_bytes_backslashes_and_sandbox_escape() {
    let sandbox = TempSandbox::new("traversal_hardened");
    let mut host = OsIoHost::new(sandbox.path()).with_capabilities(
        OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true),
    );

    let bad_paths = [
        "../escape.txt",
        "nested/../../escape.txt",
        "good\0.txt",
        "sub/\0/secret.txt",
        "/etc/passwd",
        "/tmp/outside_sandbox.txt",
        "..\\escape.txt",
        "sub\\..\\escape.txt",
        "",
        ".",
    ];
    for bad in bad_paths {
        assert!(
            matches!(
                validate_sandbox_path(sandbox.path(), Path::new(bad)),
                Err(OsIoError::PathTraversal(_))
            ),
            "expected validate_sandbox_path PathTraversal for `{bad}`"
        );
        assert!(
            matches!(host.fs_read_file(bad), Err(OsIoError::PathTraversal(_))),
            "expected fs_read_file PathTraversal for `{bad}`"
        );
        assert!(
            matches!(
                host.fs_write_file_atomic(bad, b"blocked"),
                Err(OsIoError::PathTraversal(_))
            ),
            "expected fs_write_file_atomic PathTraversal for `{bad}`"
        );
    }

    let valid = validate_sandbox_path(sandbox.path(), Path::new("nested/ok.bin"))
        .expect("valid relative path inside sandbox");
    assert!(valid.ends_with(Path::new("nested/ok.bin")));
}

fn hex_to_32(hex: &str) -> [u8; 32] {
    assert_eq!(hex.len(), 64);
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).expect("valid hex byte");
    }
    out
}

#[test]
fn rfc2104_hmac_sha256_matches_rfc4231_test_vectors_and_constant_time_verify() {
    // RFC 4231 Test Case 1
    let k1 = [0x0bu8; 20];
    let m1 = b"Hi There";
    let expected1 = hex_to_32("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    assert_eq!(hmac_sha256(&k1, m1), expected1);
    assert!(hmac_sha256_verify(&k1, m1, &expected1));

    // RFC 4231 Test Case 2
    let k2 = b"Jefe";
    let m2 = b"what do ya want for nothing?";
    let expected2 = hex_to_32("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    assert_eq!(hmac_sha256(k2, m2), expected2);
    assert!(hmac_sha256_verify(k2, m2, &expected2));

    // RFC 4231 Test Case 3
    let k3 = [0xaau8; 20];
    let m3 = [0xddu8; 50];
    let expected3 = hex_to_32("773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe");
    assert_eq!(hmac_sha256(&k3, &m3), expected3);
    assert!(hmac_sha256_verify(&k3, &m3, &expected3));

    // RFC 4231 Test Case 6 (key length 131 > 64-byte SHA-256 block size)
    let k6 = [0xaau8; 131];
    let m6 = b"Test Using Larger Than Block-Size Key - Hash Key First";
    let expected6 = hex_to_32("60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
    assert_eq!(hmac_sha256(&k6, m6), expected6);
    assert!(hmac_sha256_verify(&k6, m6, &expected6));

    // Constant-time rejection on single-bit tag tamper, wrong key, or wrong message.
    let mut tampered = expected1;
    tampered[31] ^= 0x01;
    assert!(!hmac_sha256_verify(&k1, m1, &tampered));
    assert!(!hmac_sha256_verify(b"wrong-key", m1, &expected1));
    assert!(!hmac_sha256_verify(&k1, b"Hi There!", &expected1));
}
