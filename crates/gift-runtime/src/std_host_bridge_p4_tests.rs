// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `std_host_bridge` (part 4).

use super::tests_p1::TempSandbox;
use super::*;

#[test]
fn fail_closed_denial_for_unknown_modules_symbols_and_ungranted_caps() {
    let sandbox = TempSandbox::new("fail_closed_denial");

    // 1. Default deny-all bridge must reject every capability-gated entry point fail-closed.
    let mut denied = StdHostBridge::new(sandbox.path());
    assert!(matches!(
        denied.sys_io_write("denied.txt", b"x"),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.sys_io_read("denied.txt"),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.sys_net_tcp_bind_loopback(0),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.sys_net_tcp_exchange("127.0.0.1:9".parse().expect("addr"), b"ping"),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.sys_net_http_loopback_get("127.0.0.1:9", "/"),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.sys_async_io_run_task(
            "denied-nursery",
            NurseryPolicy::FailFast,
            Some(1_000),
            TaskSpec::new("t1").with_fuel(10),
            |_| StepResult::Complete {
                outcome: TaskOutcome::Ok(1),
                fuel_used: 1,
                elapsed_ns: 1,
            },
        ),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.dist_tx_with_outbox("k", b"v".to_vec(), "topic"),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.dist_cache_put("k", b"v".to_vec()),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.dist_cache_get("k"),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.dist_ratelimit_check("t", 0, 1, 1000),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        denied.dispatch_host_call("std.fs", "write", &[1]),
        Err(BridgeError::CapabilityDenied(_))
    ));

    // 2. Even with allow_all(), unknown modules and unknown symbols MUST fail closed (never Ok(0)).
    let mut granted =
        StdHostBridge::new(sandbox.path()).with_capabilities(OsCapabilities::allow_all());
    assert!(matches!(
        granted.check_module_capability("std.nonexistent"),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        granted.dispatch_host_call("std.nonexistent", "noop", &[]),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        granted.dispatch_host_call("std.fs", "shell_exec", &[0]),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        granted.dispatch_host_call("std.observe", "unknown_symbol", &[]),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        granted.dispatch_host_call("std.observe", "inc_counter_id", &[7]),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert!(matches!(
        granted.dispatch_host_call("std.observe", "inc_counter_id", &[7, -1]),
        Err(BridgeError::CapabilityDenied(_))
    ));
    assert_eq!(
        granted
            .dispatch_host_call("std.observe", "inc_counter_id", &[7, 3])
            .expect("valid observe dispatch"),
        3
    );
}

#[test]
fn http_parser_rejects_smuggling_and_control_bytes_fail_closed() {
    // Reject bare LF-LF header terminator.
    let bare_lf = b"HTTP/1.1 200 OK\nContent-Length: 2\n\nok";
    assert!(matches!(
        parse_http_response(bare_lf),
        Err(BridgeError::HttpParse(_))
    ));

    // Reject duplicate Content-Length headers.
    let dup_cl = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nok";
    assert!(matches!(
        parse_http_response(dup_cl),
        Err(BridgeError::HttpParse(_))
    ));

    // Reject conflicting Content-Length and Transfer-Encoding headers.
    let cl_te = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\nok";
    assert!(matches!(
        parse_http_response(cl_te),
        Err(BridgeError::HttpParse(_))
    ));

    // Reject Content-Length mismatch against body bytes.
    let mismatch_cl = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nok";
    assert!(matches!(
        parse_http_response(mismatch_cl),
        Err(BridgeError::HttpParse(_))
    ));

    // Reject ASCII control bytes in request paths.
    assert!(matches!(
        validate_http_path("/health\x07"),
        Err(BridgeError::HttpParse(_))
    ));
    assert!(matches!(
        validate_http_path("/health\x7f"),
        Err(BridgeError::HttpParse(_))
    ));
}
