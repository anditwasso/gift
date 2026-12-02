// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `os_runtime` (part 2).

use super::tests_p1::TempSandbox;
use super::*;
use std::thread;

#[test]
fn path_traversal_rejects_parent_dir_and_absolute_escapes() {
    let sandbox = TempSandbox::new("traversal");
    let mut host = OsIoHost::new(sandbox.path()).with_capabilities(
        OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true),
    );

    let bad_paths = [
        "../escape.txt",
        "sub/../../escape.txt",
        "/etc/passwd",
        "",
        ".",
    ];
    for bad in bad_paths {
        assert!(
            matches!(host.fs_read_file(bad), Err(OsIoError::PathTraversal(_))),
            "expected PathTraversal on read for `{bad}`"
        );
        assert!(
            matches!(
                host.fs_write_file_atomic(bad, b"pwned"),
                Err(OsIoError::PathTraversal(_))
            ),
            "expected PathTraversal on write for `{bad}`"
        );
    }

    assert_eq!(host.audit_log().len(), bad_paths.len() * 2);
    assert!(
        host.audit_log()
            .iter()
            .all(|e| e.decision == AuditDecision::Denied)
    );
}

#[cfg(unix)]
#[test]
fn symlink_escape_rejected_for_read_and_write() {
    use std::os::unix::fs::symlink;

    let outside = TempSandbox::new("outside");
    let sandbox = TempSandbox::new("sandbox_sym");
    let secret_path = outside.path().join("secret.txt");
    fs::write(&secret_path, b"top-secret-outside").expect("write outside file");

    // File symlink inside sandbox pointing outside.
    let file_link = sandbox.path().join("escape_file.txt");
    symlink(&secret_path, &file_link).expect("create file symlink");

    // Directory symlink inside sandbox pointing outside.
    let dir_link = sandbox.path().join("escape_dir");
    symlink(outside.path(), &dir_link).expect("create dir symlink");

    let mut host = OsIoHost::new(sandbox.path()).with_capabilities(
        OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true),
    );

    assert!(matches!(
        host.fs_read_file("escape_file.txt"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert!(matches!(
        host.fs_read_file("escape_dir/secret.txt"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert!(matches!(
        host.fs_write_file_atomic("escape_file.txt", b"overwrite"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert!(matches!(
        host.fs_write_file_atomic("escape_dir/injected.txt", b"inject"),
        Err(OsIoError::PathTraversal(_))
    ));

    // Confirm outside state was completely untouched.
    assert_eq!(
        fs::read(&secret_path).expect("read secret"),
        b"top-secret-outside"
    );
    assert!(!outside.path().join("injected.txt").exists());
    assert_eq!(host.audit_log().len(), 4);
    assert!(
        host.audit_log()
            .iter()
            .all(|e| e.decision == AuditDecision::Denied)
    );
}

#[test]
fn live_tcp_loopback_echo_client_server() {
    let sandbox = TempSandbox::new("tcp_echo");
    let mut server_host = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_net_loopback(true));
    let listener = server_host.tcp_bind_loopback(0).expect("bind loopback");
    let addr = listener.local_addr().expect("listener addr");
    assert!(addr.ip().is_loopback());

    let server_handle = thread::spawn(move || {
        let (mut stream, _peer) = listener.accept().expect("accept client");
        let mut req = Vec::new();
        stream.read_to_end(&mut req).expect("read request");
        let mut resp = b"echo:".to_vec();
        resp.extend_from_slice(&req);
        stream.write_all(&resp).expect("write echo");
        stream.flush().expect("flush echo");
    });

    let mut client_host = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_net_loopback(true));
    let payload = b"hello-gift-loopback-25";
    let reply = client_host
        .tcp_exchange(addr, payload)
        .expect("tcp exchange");
    assert_eq!(reply, b"echo:hello-gift-loopback-25");

    server_handle.join().expect("join echo server");

    assert_eq!(server_host.audit_log().len(), 1);
    assert_eq!(
        server_host.audit_log()[0].effect,
        OsEffectKind::NetBindLoopback
    );
    assert_eq!(server_host.audit_log()[0].decision, AuditDecision::Allowed);

    assert_eq!(client_host.audit_log().len(), 1);
    assert_eq!(client_host.audit_log()[0].effect, OsEffectKind::NetExchange);
    assert_eq!(client_host.audit_log()[0].decision, AuditDecision::Allowed);
    assert_eq!(
        client_host.audit_log()[0].bytes,
        payload.len() + reply.len()
    );
}

#[test]
fn tcp_rejects_non_loopback_and_oversized_payloads() {
    let sandbox = TempSandbox::new("tcp_bounds");
    let limits = OsIoLimits {
        max_tcp_payload_bytes: 16,
        ..OsIoLimits::default()
    };
    let mut host = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_net_loopback(true))
        .with_limits(limits);

    // Non-loopback TEST-NET-1 IP must be rejected before touching the network.
    let external = SocketAddr::from(([192, 0, 2, 1], 80));
    assert!(matches!(
        host.tcp_connect_loopback(external),
        Err(OsIoError::NonLoopbackAddress(a)) if a == external
    ));
    assert!(matches!(
        host.tcp_exchange(external, b"hi"),
        Err(OsIoError::NonLoopbackAddress(a)) if a == external
    ));

    // Oversized request rejected locally.
    let listener = host.tcp_bind_loopback(0).expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    assert!(matches!(
        host.tcp_exchange(addr, &[b'x'; 32]),
        Err(OsIoError::PayloadTooLarge {
            limit: 16,
            actual: 32
        })
    ));

    // Oversized response from live loopback server rejected on receive.
    let server_handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut req = Vec::new();
        let _ = stream.read_to_end(&mut req);
        let _ = stream.write_all(&[b'y'; 64]);
        let _ = stream.flush();
    });
    assert!(matches!(
        host.tcp_exchange(addr, b"small"),
        Err(OsIoError::PayloadTooLarge {
            limit: 16,
            actual: 17
        })
    ));
    server_handle.join().expect("join server");
}
