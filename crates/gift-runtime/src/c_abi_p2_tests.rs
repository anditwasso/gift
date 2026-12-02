// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `c_abi` (part 2).

use super::tests_p1::{TempSandbox, encode_write_payload};
use super::*;

#[test]
fn monotonic_and_wall_clock_via_abi() {
    let sandbox = TempSandbox::new("clocks");
    let caps = OsCapabilities::deny_all()
        .with_clock_monotonic(true)
        .with_clock_wall(true);
    let mut rt =
        NativeHostRuntime::with_sandbox(64, sandbox.path(), SchedulerConfig::default(), caps);
    let clock_cap = rt
        .issue_capability(ABI_CAP_CLOCK_MONOTONIC | ABI_CAP_CLOCK_WALL)
        .expect("issue clock capability");

    let (m1, _) = rt.call_with_handle(clock_cap, HostCallFrame::clock_mono_ns(0), &[]);
    let (m2, _) = rt.call_with_handle(clock_cap, HostCallFrame::clock_mono_ns(0), &[]);
    assert_eq!(m1.status, HostStatus::Ok.code());
    assert_eq!(m2.status, HostStatus::Ok.code());
    assert!(m1.value >= 0);
    assert!(m2.value >= m1.value);

    let (w1, _) = rt.call_with_handle(clock_cap, HostCallFrame::clock_wall_ns(0), &[]);
    assert_eq!(w1.status, HostStatus::Ok.code());
    assert!(w1.value > 0);
}

#[test]
fn sandboxed_file_write_read_and_traversal_denial() {
    let sandbox = TempSandbox::new("fs_sandbox");
    let caps = OsCapabilities::deny_all()
        .with_fs_read(true)
        .with_fs_write(true);
    let mut rt =
        NativeHostRuntime::with_sandbox(64, sandbox.path(), SchedulerConfig::default(), caps);
    let fs_cap = rt
        .issue_capability(ABI_CAP_FS_READ | ABI_CAP_FS_WRITE)
        .expect("issue fs capability");

    let body = b"hello from native gift abi";
    let (path_len, payload) = encode_write_payload("nested/msg.txt", body);
    let (w_res, w_out) = rt.call_with_handle(
        fs_cap,
        HostCallFrame::fs_write_atomic(0, path_len),
        &payload,
    );
    assert!(w_out.is_empty());
    assert_eq!(w_res.status, HostStatus::Ok.code());
    assert_eq!(w_res.value, body.len() as i64);

    let (r_res, r_out) = rt.call_with_handle(fs_cap, HostCallFrame::fs_read(0), b"nested/msg.txt");
    assert_eq!(r_res.status, HostStatus::Ok.code());
    assert_eq!(r_res.value, body.len() as i64);
    assert_eq!(r_res.bytes_len, body.len() as u32);
    assert_eq!(r_out, body);

    // Parent directory traversal and absolute paths are denied.
    let (trav_len, trav_payload) = encode_write_payload("../escape.txt", b"bad");
    let (trav_w, _) = rt.call_with_handle(
        fs_cap,
        HostCallFrame::fs_write_atomic(0, trav_len),
        &trav_payload,
    );
    assert_eq!(trav_w.status, HostStatus::PathTraversal.code());

    let (trav_r, trav_out) =
        rt.call_with_handle(fs_cap, HostCallFrame::fs_read(0), b"../escape.txt");
    assert_eq!(trav_r.status, HostStatus::PathTraversal.code());
    assert!(trav_out.is_empty());

    let (abs_r, abs_out) = rt.call_with_handle(fs_cap, HostCallFrame::fs_read(0), b"/etc/passwd");
    assert_eq!(abs_r.status, HostStatus::PathTraversal.code());
    assert!(abs_out.is_empty());
}

#[test]
fn unforgeable_capability_table_blocks_self_reported_masks_and_revoked_handles() {
    let sandbox = TempSandbox::new("cap_denied");
    let mut denied_rt = NativeHostRuntime::with_sandbox(
        128,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::deny_all(),
    );

    // Legacy handle-less call always fails closed even when caller sets ABI_CAP_ALL.
    let (legacy_res, _) = denied_rt.call(
        HostCallFrame::arena_alloc(ABI_CAP_ALL, 8, AllocKind::Normal),
        &[],
    );
    assert_eq!(legacy_res.status, HostStatus::CapabilityDenied.code());

    // Forged handle before any grant is issued fails closed.
    let forged = CapHandle {
        slot_idx: 0,
        generation: 1,
    };
    let (forged_res, _) = denied_rt.call_with_handle(
        forged,
        HostCallFrame::arena_alloc(ABI_CAP_ALL, 8, AllocKind::Normal),
        &[],
    );
    assert_eq!(forged_res.status, HostStatus::CapabilityDenied.code());

    // Attempting to issue OS capabilities when host is deny_all fails closed.
    assert_eq!(
        denied_rt.issue_capability(ABI_CAP_CLOCK_MONOTONIC),
        Err(HostStatus::CapabilityDenied)
    );
    assert_eq!(
        denied_rt.issue_capability(ABI_CAP_FS_READ | ABI_CAP_FS_WRITE),
        Err(HostStatus::CapabilityDenied)
    );

    // Host grants all OS caps, but caller only receives a narrow clock handle.
    let mut allowed_rt = NativeHostRuntime::with_sandbox(
        128,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::allow_all(),
    )
    .with_arena_enabled(false)
    .with_sched_enabled(false);

    let clock_only = allowed_rt
        .issue_capability(ABI_CAP_CLOCK_MONOTONIC)
        .expect("issue monotonic clock handle");

    // Self-reporting ABI_CAP_ALL in frame.cap_mask cannot elevate clock_only to FsRead.
    let (elev_res, _) = allowed_rt.call_with_handle(
        clock_only,
        HostCallFrame::fs_read(ABI_CAP_ALL),
        b"secret.txt",
    );
    assert_eq!(elev_res.status, HostStatus::CapabilityDenied.code());

    // Disabled host flags cannot be minted even when requested.
    assert_eq!(
        allowed_rt.issue_capability(ABI_CAP_ARENA),
        Err(HostStatus::CapabilityDenied)
    );
    assert_eq!(
        allowed_rt.issue_capability(ABI_CAP_SCHED),
        Err(HostStatus::CapabilityDenied)
    );

    // Monotonic attenuation narrows a parent handle and cannot exceed parent rights.
    let fs_parent = allowed_rt
        .issue_capability(ABI_CAP_FS_READ | ABI_CAP_FS_WRITE)
        .expect("issue fs parent");
    let fs_read_only = allowed_rt
        .attenuate_capability(fs_parent, ABI_CAP_FS_READ | ABI_CAP_NET_LOOPBACK)
        .expect("attenuate to fs read only");
    assert_eq!(
        allowed_rt.capability_mask(fs_read_only),
        Some(ABI_CAP_FS_READ)
    );

    let (path_len, payload) = encode_write_payload("blocked.txt", b"nope");
    let (attenuated_write, _) = allowed_rt.call_with_handle(
        fs_read_only,
        HostCallFrame::fs_write_atomic(ABI_CAP_ALL, path_len),
        &payload,
    );
    assert_eq!(attenuated_write.status, HostStatus::CapabilityDenied.code());

    // Revoking a handle invalidates it immediately and prevents ABA reuse.
    allowed_rt
        .revoke_capability(clock_only)
        .expect("revoke clock handle");
    let (revoked_res, _) =
        allowed_rt.call_with_handle(clock_only, HostCallFrame::clock_mono_ns(ABI_CAP_ALL), &[]);
    assert_eq!(revoked_res.status, HostStatus::CapabilityDenied.code());

    let reissued = allowed_rt
        .issue_capability(ABI_CAP_CLOCK_MONOTONIC)
        .expect("reissue slot");
    assert_eq!(reissued.slot_idx, clock_only.slot_idx);
    assert_eq!(reissued.generation, clock_only.generation + 1);
    let (stale_aba, _) =
        allowed_rt.call_with_handle(clock_only, HostCallFrame::clock_mono_ns(0), &[]);
    assert_eq!(stale_aba.status, HostStatus::CapabilityDenied.code());
}
