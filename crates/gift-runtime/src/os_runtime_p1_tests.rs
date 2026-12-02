// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `os_runtime` (part 1).

use super::*;

pub(super) struct TempSandbox {
    dir: PathBuf,
}

impl TempSandbox {
    pub(super) fn new(label: &str) -> Self {
        let id = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gift_os_runtime_{}_{}_{}",
            label,
            std::process::id(),
            id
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
fn default_capabilities_are_fail_closed() {
    let sandbox = TempSandbox::new("default_closed");
    let host = OsIoHost::new(sandbox.path());
    assert_eq!(host.capabilities(), OsCapabilities::deny_all());
    assert_eq!(host.capabilities().to_bits(), 0);
    assert!(!host.capabilities().net_loopback);
    assert!(!host.capabilities().fs_read);
    assert!(!host.capabilities().fs_write);
    assert!(!host.capabilities().clock_monotonic);
    assert!(!host.capabilities().clock_wall);
}

#[test]
fn capability_bitmask_roundtrip_and_gate_bridge() {
    let custom = OsCapabilities::deny_all()
        .with_net_loopback(true)
        .with_fs_read(true)
        .with_clock_monotonic(true);
    let bits = custom.to_bits();
    assert_eq!(
        bits,
        CAP_BIT_NET_LOOPBACK | CAP_BIT_FS_READ | CAP_BIT_CLOCK_MONOTONIC
    );
    assert_eq!(OsCapabilities::from_bits(bits), custom);

    let all = OsCapabilities::allow_all();
    assert_eq!(OsCapabilities::from_bits(all.to_bits()), all);

    let mut gate = CapabilityGate::deny_all();
    gate.grant(CapFlag::AllowNet);
    gate.grant(CapFlag::AllowClock);
    let from_gate = OsCapabilities::from_capability_gate(&gate);
    assert!(from_gate.net_loopback);
    assert!(!from_gate.fs_read);
    assert!(!from_gate.fs_write);
    assert!(from_gate.clock_monotonic);
    assert!(from_gate.clock_wall);

    let roundtrip_gate = from_gate.to_capability_gate();
    assert!(roundtrip_gate.check_module_access("std.net").is_ok());
    assert!(roundtrip_gate.check_module_access("std.time").is_ok());
    assert!(roundtrip_gate.check_module_access("std.fs").is_err());

    let vm_err = OsIoError::CapabilityDenied("fs_read").to_vm_error();
    assert!(matches!(vm_err, VmError::CapabilityDenied(_)));
}

#[test]
fn fail_closed_denies_net_fs_and_clock_and_records_audit() {
    let sandbox = TempSandbox::new("fail_closed");
    let mut host = OsIoHost::new(sandbox.path());
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 8080));

    assert!(matches!(
        host.tcp_bind_loopback(0),
        Err(OsIoError::CapabilityDenied("net_loopback"))
    ));
    assert!(matches!(
        host.tcp_connect_loopback(addr),
        Err(OsIoError::CapabilityDenied("net_loopback"))
    ));
    assert!(matches!(
        host.tcp_exchange(addr, b"ping"),
        Err(OsIoError::CapabilityDenied("net_loopback"))
    ));
    assert!(matches!(
        host.fs_read_file("hello.txt"),
        Err(OsIoError::CapabilityDenied("fs_read"))
    ));
    assert!(matches!(
        host.fs_write_file_atomic("hello.txt", b"data"),
        Err(OsIoError::CapabilityDenied("fs_write"))
    ));
    assert!(matches!(
        host.clock_monotonic_now(),
        Err(OsIoError::CapabilityDenied("clock_monotonic"))
    ));
    assert!(matches!(
        host.clock_wall_now(),
        Err(OsIoError::CapabilityDenied("clock_wall"))
    ));

    let log = host.audit_log();
    assert_eq!(log.len(), 7);
    for (i, entry) in log.iter().enumerate() {
        assert_eq!(entry.seq, (i as u64) + 1);
        assert_eq!(entry.decision, AuditDecision::Denied);
        assert!(entry.reason.is_some());
    }
    assert_eq!(log[0].effect, OsEffectKind::NetBindLoopback);
    assert_eq!(log[1].effect, OsEffectKind::NetConnectLoopback);
    assert_eq!(log[2].effect, OsEffectKind::NetExchange);
    assert_eq!(log[3].effect, OsEffectKind::FsReadFile);
    assert_eq!(log[4].effect, OsEffectKind::FsWriteFileAtomic);
    assert_eq!(log[5].effect, OsEffectKind::ClockMonotonic);
    assert_eq!(log[6].effect, OsEffectKind::ClockWall);
}

#[test]
fn atomic_file_write_and_read_roundtrip() {
    let sandbox = TempSandbox::new("atomic_rw");
    let mut host = OsIoHost::new(sandbox.path()).with_capabilities(
        OsCapabilities::deny_all()
            .with_fs_read(true)
            .with_fs_write(true),
    );

    let payload_v1 = b"gift-runtime atomic write v1";
    let written = host
        .fs_write_file_atomic("nested/state/config.bin", payload_v1)
        .expect("atomic write v1");
    assert_eq!(written, payload_v1.len());

    let read_v1 = host
        .fs_read_file("nested/state/config.bin")
        .expect("read v1");
    assert_eq!(read_v1, payload_v1);

    let payload_v2 = b"updated atomic payload v2!";
    let written2 = host
        .fs_write_file_atomic("nested/state/config.bin", payload_v2)
        .expect("atomic write v2");
    assert_eq!(written2, payload_v2.len());

    let read_v2 = host
        .fs_read_file("nested/state/config.bin")
        .expect("read v2");
    assert_eq!(read_v2, payload_v2);

    // Verify no leftover temp files remain in the target directory.
    let entries: Vec<String> = fs::read_dir(sandbox.path().join("nested/state"))
        .expect("read dir")
        .map(|e| {
            e.expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(entries, vec![String::from("config.bin")]);

    assert_eq!(host.audit_log().len(), 4);
    assert!(
        host.audit_log()
            .iter()
            .all(|e| e.decision == AuditDecision::Allowed)
    );
    assert_eq!(host.audit_log()[0].bytes, payload_v1.len());
    assert_eq!(host.audit_log()[3].bytes, payload_v2.len());
}
