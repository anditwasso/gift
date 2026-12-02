// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `os_runtime` (part 3).

use super::tests_p1::TempSandbox;
use super::*;

#[test]
fn clock_monotonic_and_wall_queries_are_independently_gated() {
    let sandbox = TempSandbox::new("clocks");
    let mut mono_only = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_clock_monotonic(true));
    let t0 = mono_only.clock_monotonic_now().expect("monotonic t0");
    let t1 = mono_only.clock_monotonic_now().expect("monotonic t1");
    assert!(t1 >= t0);
    let _elapsed = mono_only
        .clock_monotonic_elapsed()
        .expect("monotonic elapsed");
    assert!(matches!(
        mono_only.clock_wall_now(),
        Err(OsIoError::CapabilityDenied("clock_wall"))
    ));

    let mut wall_only = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_clock_wall(true));
    let wall = wall_only.clock_wall_now().expect("wall now");
    assert!(wall.duration_since(UNIX_EPOCH).is_ok());
    assert!(wall_only.clock_wall_unix_nanos().expect("unix nanos") > 0);
    assert!(matches!(
        wall_only.clock_monotonic_now(),
        Err(OsIoError::CapabilityDenied("clock_monotonic"))
    ));
}

#[test]
fn audit_ring_buffer_bounds_capacity_and_tracks_dropped() {
    let sandbox = TempSandbox::new("audit_ring");
    let limits = OsIoLimits {
        max_audit_entries: 3,
        ..OsIoLimits::default()
    };
    let mut host = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_clock_monotonic(true))
        .with_limits(limits);

    let _ = host.clock_monotonic_now(); // seq 1 (Allowed)
    let _ = host.clock_wall_now(); // seq 2 (Denied)
    let _ = host.fs_read_file("a.txt"); // seq 3 (Denied)
    let _ = host.clock_monotonic_now(); // seq 4 (Allowed) -> evicts seq 1
    let _ = host.tcp_bind_loopback(0); // seq 5 (Denied) -> evicts seq 2

    assert_eq!(host.audit_dropped_count(), 2);
    let seqs: Vec<u64> = host.audit_log().iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![3, 4, 5]);
    assert_eq!(host.audit_log()[0].decision, AuditDecision::Denied);
    assert_eq!(host.audit_log()[1].decision, AuditDecision::Allowed);
    assert_eq!(host.audit_log()[2].decision, AuditDecision::Denied);
}

#[test]
fn fs_read_and_fs_write_capabilities_are_independently_enforced() {
    let sandbox = TempSandbox::new("fs_rw_split");
    fs::write(sandbox.path().join("seed.txt"), b"seed").expect("write seed");

    let mut read_only = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_fs_read(true));
    assert_eq!(
        read_only.fs_read_file("seed.txt").expect("read ok"),
        b"seed"
    );
    assert!(matches!(
        read_only.fs_write_file_atomic("seed.txt", b"mutate"),
        Err(OsIoError::CapabilityDenied("fs_write"))
    ));

    let mut write_only = OsIoHost::new(sandbox.path())
        .with_capabilities(OsCapabilities::deny_all().with_fs_write(true));
    assert_eq!(
        write_only
            .fs_write_file_atomic("out.txt", b"written")
            .expect("write ok"),
        7
    );
    assert!(matches!(
        write_only.fs_read_file("out.txt"),
        Err(OsIoError::CapabilityDenied("fs_read"))
    ));
}

#[test]
fn directory_target_rejected_for_read_and_write() {
    let sandbox = TempSandbox::new("dir_target");
    fs::create_dir(sandbox.path().join("subdir")).expect("create subdir");
    let mut host = OsIoHost::new(sandbox.path()).with_capabilities(
        OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true),
    );
    assert!(matches!(
        host.fs_read_file("subdir"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert!(matches!(
        host.fs_write_file_atomic("subdir", b"bad"),
        Err(OsIoError::PathTraversal(_))
    ));
}

#[cfg(unix)]
#[test]
fn internal_symlink_and_hardlink_escapes_are_rejected() {
    use std::os::unix::fs::symlink;

    let outside = TempSandbox::new("outside_hl");
    let sandbox = TempSandbox::new("sandbox_hl");
    let real_dir = sandbox.path().join("real_sub");
    fs::create_dir(&real_dir).expect("create real_sub");
    fs::write(real_dir.join("ok.txt"), b"ok").expect("write ok");

    // Even an internal symlink inside sandbox is rejected to eliminate TOCTOU swap windows.
    symlink(&real_dir, sandbox.path().join("sym_sub")).expect("create internal dir symlink");

    // Hardlink pointing to an external file (nlink == 2) must be rejected on read and write.
    let outside_file = outside.path().join("secret.txt");
    fs::write(&outside_file, b"external-secret").expect("write outside");
    let hardlink_file = sandbox.path().join("linked.txt");
    fs::hard_link(&outside_file, &hardlink_file).expect("create hardlink");

    let mut host = OsIoHost::new(sandbox.path()).with_capabilities(
        OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true),
    );

    assert!(matches!(
        host.fs_read_file("sym_sub/ok.txt"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert!(matches!(
        host.fs_write_file_atomic("sym_sub/new.txt", b"x"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert!(matches!(
        host.fs_read_file("linked.txt"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert!(matches!(
        host.fs_write_file_atomic("linked.txt", b"overwrite"),
        Err(OsIoError::PathTraversal(_))
    ));
    assert_eq!(
        fs::read(&outside_file).expect("outside untouched"),
        b"external-secret"
    );
}
