// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `std_host_bridge`.

use super::*;
use std::fs;
use std::io::Write;
use std::thread;

use crate::os_runtime::{AuditDecision, OsEffectKind};

static SANDBOX_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) struct TempSandbox {
    dir: PathBuf,
}

impl TempSandbox {
    pub(super) fn new(label: &str) -> Self {
        let seq = SANDBOX_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gift_std_host_bridge_{label}_{}_{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp sandbox dir");
        Self { dir }
    }

    pub(super) fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for TempSandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn live_http_loopback_get_server_and_client() {
    let sandbox = TempSandbox::new("http_loopback");
    let mut bridge =
        StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());

    let listener = bridge
        .sys_net_tcp_bind_loopback(0)
        .expect("bind loopback HTTP server");
    let bound_addr = listener.local_addr().expect("local_addr");

    let server = thread::spawn(move || {
        let (mut stream, _peer) = listener.accept().expect("accept HTTP client");
        let mut req_buf = Vec::new();
        stream.read_to_end(&mut req_buf).expect("read HTTP request");
        let req_text = String::from_utf8(req_buf).expect("UTF-8 HTTP request");
        assert!(
            req_text.starts_with("GET /v1/health HTTP/1.1\r\n"),
            "unexpected request line: {req_text}"
        );
        let response = concat!(
            "HTTP/1.1 200 OK\r\n",
            "Content-Type: application/json\r\n",
            "X-Gift-Bridge: host_bridge\r\n",
            "Connection: close\r\n",
            "\r\n",
            "{\"ok\":true,\"service\":\"gift-runtime\"}"
        );
        stream
            .write_all(response.as_bytes())
            .expect("write HTTP response");
        stream.flush().expect("flush HTTP response");
    });

    let host_port = bound_addr.to_string();
    let resp = bridge
        .sys_net_http_loopback_get(&host_port, "/v1/health")
        .expect("live HTTP/1.1 loopback GET");
    server.join().expect("server thread join");

    assert_eq!(resp.status_code, 200);
    assert_eq!(resp.reason, "OK");
    assert_eq!(
        resp.headers.get("content-type").map(String::as_str),
        Some("application/json")
    );
    assert_eq!(
        resp.headers.get("x-gift-bridge").map(String::as_str),
        Some("host_bridge")
    );
    assert_eq!(resp.body, br#"{"ok":true,"service":"gift-runtime"}"#);
    assert_eq!(bridge.observe().counter("sys.http.get.ops"), Some(1));

    // Verify OsIoHost audit log recorded both bind and exchange as Allowed.
    let audit = bridge.os_host().audit_log();
    assert!(
        audit
            .iter()
            .any(|e| e.effect == OsEffectKind::NetBindLoopback
                && e.decision == AuditDecision::Allowed)
    );
    assert!(
        audit
            .iter()
            .any(|e| e.effect == OsEffectKind::NetExchange && e.decision == AuditDecision::Allowed)
    );

    // Non-loopback address and CRLF injection paths are rejected.
    let non_loopback = bridge.sys_net_http_loopback_get("192.0.2.1:80", "/");
    assert!(matches!(
        non_loopback,
        Err(BridgeError::OsIo(OsIoError::NonLoopbackAddress(_)))
    ));
    let crlf_inject = bridge.sys_net_http_loopback_get(&host_port, "/ok\r\nEvil: 1");
    assert!(matches!(crlf_inject, Err(BridgeError::HttpParse(_))));
}

#[test]
fn sandboxed_fs_roundtrip_and_fail_closed_enforcement() {
    let sandbox = TempSandbox::new("fs_roundtrip");

    // Fail-closed by default.
    let mut denied_bridge = StdHostBridge::new(sandbox.path());
    assert!(matches!(
        denied_bridge.sys_fs_write_read("data/a.txt", b"blocked"),
        Err(BridgeError::CapabilityDenied(_))
    ));

    // Granted FS capabilities allow atomic write + read round-trip.
    let mut bridge =
        StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());
    let payload = b"gift-atomic-sandbox-payload-v1";
    let read_back = bridge
        .sys_fs_write_read("nested/dir/state.bin", payload)
        .expect("sandboxed atomic FS round-trip");
    assert_eq!(read_back, payload);
    assert_eq!(bridge.observe().counter("sys.fs.write_read.ops"), Some(1));

    // Direct std.sys.io helpers also work inside the sandbox.
    let written = bridge
        .sys_io_write("io_stream.log", b"line-1\n")
        .expect("sys_io_write");
    assert_eq!(written, 7);
    assert_eq!(
        bridge.sys_io_read("io_stream.log").expect("sys_io_read"),
        b"line-1\n"
    );

    // Parent directory traversal is rejected by OsIoHost.
    let escape = bridge.sys_fs_write_read("../outside.txt", b"nope");
    assert!(matches!(
        escape,
        Err(BridgeError::OsIo(OsIoError::PathTraversal(_)))
    ));
}

#[test]
fn secret_arena_allocation_seal_and_zeroization() {
    let sandbox = TempSandbox::new("secret_zeroize");
    // std.secret requires CapFlag::None, so even a fail-closed bridge permits it.
    let mut bridge = StdHostBridge::new(sandbox.path()).with_arena_quota(4096);

    let sealed_a1 = bridge
        .sys_secret_seal_and_zeroize(b"sk_live_gift_9876543210")
        .expect("seal secret a1");
    let sealed_a2 = bridge
        .sys_secret_seal_and_zeroize(b"sk_live_gift_9876543210")
        .expect("seal secret a2");
    let sealed_b = bridge
        .sys_secret_seal_and_zeroize(b"sk_live_gift_0000000000")
        .expect("seal secret b");

    assert!(StdHostBridge::sys_crypto_ct_eq(
        &sealed_a1.digest,
        &sealed_a2.digest
    ));
    assert!(!StdHostBridge::sys_crypto_ct_eq(
        &sealed_a1.digest,
        &sealed_b.digest
    ));
    assert_eq!(sealed_a1.tag_u64, sealed_a2.tag_u64);
    assert_ne!(sealed_a1.tag_u64, sealed_b.tag_u64);
    assert_eq!(sealed_a1.len, 23);
    assert_eq!(sealed_b.secret_zeroizations, 3);

    // Arena must have zero live slots and zero allocated bytes after zeroization.
    let stats = bridge.arena().stats();
    assert_eq!(stats.live_slots, 0);
    assert_eq!(stats.allocated_bytes, 0);
    assert_eq!(stats.secret_zeroizations, 3);
    assert_eq!(stats.total_allocs, 3);
    assert_eq!(stats.total_frees, 3);
}
