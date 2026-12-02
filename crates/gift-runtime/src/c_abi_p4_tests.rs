// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `c_abi` (part 4).

use super::tests_p1::{TempSandbox, encode_write_payload};
use super::*;

#[test]
fn run_panic_firewall_returns_ok_and_catches_panics() {
    let ok_val = run_panic_firewall(|| 21 + 21);
    assert_eq!(ok_val, Ok(42));

    let str_panic: Result<i32, &'static str> =
        run_panic_firewall(|| panic!("direct panic inside firewall"));
    assert!(str_panic.is_err());

    let fmt_panic: Result<(), &'static str> =
        run_panic_firewall(|| panic!("formatted panic code {}", 500));
    assert!(fmt_panic.is_err());
}

#[test]
fn validate_c_str_bytes_enforces_nul_terminator_bounds_and_utf8() {
    assert_eq!(validate_c_str_bytes(b"hello\0", 16), Ok("hello"));
    assert_eq!(validate_c_str_bytes(b"\0", 16), Ok(""));

    // Empty slice or missing trailing NUL terminator fails closed.
    assert_eq!(validate_c_str_bytes(b"", 16), Err(HostStatus::InvalidArg));
    assert_eq!(
        validate_c_str_bytes(b"unterminated", 16),
        Err(HostStatus::InvalidArg)
    );

    // Embedded interior NUL byte fails closed.
    assert_eq!(
        validate_c_str_bytes(b"ab\0cd\0", 16),
        Err(HostStatus::InvalidArg)
    );

    // Invalid UTF-8 before NUL fails closed.
    assert_eq!(
        validate_c_str_bytes(&[0xFF, 0xFE, 0x00], 16),
        Err(HostStatus::InvalidArg)
    );

    // Oversized buffer or invalid max_len ceiling fails closed.
    assert_eq!(
        validate_c_str_bytes(b"toolong\0", 4),
        Err(HostStatus::PayloadTooLarge)
    );
    assert_eq!(validate_c_str_bytes(b"a\0", 0), Err(HostStatus::InvalidArg));
    assert_eq!(
        validate_c_str_bytes(b"a\0", MAX_C_STR_BYTES + 1),
        Err(HostStatus::InvalidArg)
    );
}

#[test]
fn validate_bounded_buffer_enforces_size_ceilings() {
    assert_eq!(validate_bounded_buffer(b"abc", 3), Ok(&b"abc"[..]));
    assert_eq!(validate_bounded_buffer(b"", 0), Ok(&b""[..]));
    assert_eq!(
        validate_bounded_buffer(b"abcd", 3),
        Err(HostStatus::PayloadTooLarge)
    );
    assert_eq!(
        validate_bounded_buffer(b"a", MAX_ABI_BUFFER_BYTES + 1),
        Err(HostStatus::InvalidArg)
    );
}

#[test]
fn fs_ops_reject_embedded_nul_bytes_in_path() {
    let sandbox = TempSandbox::new("fs_nul_reject");
    let caps = OsCapabilities::deny_all()
        .with_fs_read(true)
        .with_fs_write(true);
    let mut rt =
        NativeHostRuntime::with_sandbox(64, sandbox.path(), SchedulerConfig::default(), caps);
    let fs_cap = rt
        .issue_capability(ABI_CAP_FS_READ | ABI_CAP_FS_WRITE)
        .expect("issue fs capability");

    let (nul_len, nul_payload) = encode_write_payload("bad\0path.txt", b"data");
    let (w_res, _) = rt.call_with_handle(
        fs_cap,
        HostCallFrame::fs_write_atomic(0, nul_len),
        &nul_payload,
    );
    assert_eq!(w_res.status, HostStatus::InvalidArg.code());

    let (r_res, r_out) = rt.call_with_handle(fs_cap, HostCallFrame::fs_read(0), b"bad\0path.txt");
    assert_eq!(r_res.status, HostStatus::InvalidArg.code());
    assert!(r_out.is_empty());
}
